use crate::{
    Result, fetch,
    geometry::overlap,
    shapefile::{self, Feature, Ring},
};
use bevy::math::DVec2;
use serde::Deserialize;
use std::{collections::BTreeSet, path::PathBuf};

const DATASET: &str = "https://data.gov.lv/dati/api/3/action/package_show?id=kadastra-informacijas-sistemas-atverti-telpiskie-dati";
const DOWNLOADS: &str = "https://data.gov.lv/dati/dataset/";
const ZIP_ENDING: &str = "_kk_shp.zip";
const NUMBER_DIGITS: usize = 11;
const GROUP_DIGITS: usize = 7;
const PARCELS: &str = "KKParcel";
const ROAD_PARCEL: &str = "7201060310";

#[derive(Deserialize)]
struct Answer {
    result: Dataset,
}

#[derive(Deserialize)]
struct Dataset {
    resources: Vec<Download>,
}

#[derive(Deserialize)]
struct Download {
    url: String,
}

pub(crate) struct Municipality {
    zip: PathBuf,
    members: BTreeSet<String>,
}

#[derive(Default)]
pub(crate) struct Surroundings {
    pub(crate) road_parcels: Vec<Vec<Ring>>,
    pub(crate) other_parcels: Vec<Vec<Ring>>,
    pub(crate) buildings: Vec<Ring>,
}

impl Municipality {
    pub(crate) fn with_parcel(number: &str) -> Result<Self> {
        let folder = group_folder(number)?;
        for name in fetch::cached_names()? {
            if name.ends_with(ZIP_ENDING) {
                let municipality = Self::open(fetch::cached(&name))?;
                if municipality.members.contains(&member(&folder, PARCELS)) {
                    return Ok(municipality);
                }
            }
        }
        println!("looking for the municipality of {number}");
        let answer: Answer = serde_json::from_str(&fetch::text(DATASET, None)?)?;
        for Download { url } in answer.result.resources {
            let Some(name) = zip_name(&url) else {
                continue;
            };
            if fetch::distant_zip_has(&url, &format!("{folder}/"))? {
                return Self::open(fetch::download(&url, name)?);
            }
        }
        Err(format!("no municipality has the cadastral group of {number}").into())
    }

    fn open(zip: PathBuf) -> Result<Self> {
        let names = fetch::zip_names(&zip)?;
        let members = names.lines().map(str::to_owned).collect();
        Ok(Self { zip, members })
    }

    fn groups(&self) -> impl Iterator<Item = &str> {
        let parcels = member("", PARCELS);
        (self.members.iter()).filter_map(move |name| name.strip_suffix(&parcels))
    }

    pub(crate) fn parcel(&self, number: &str) -> Result<Vec<Ring>> {
        self.layer(&group_folder(number)?, PARCELS)?
            .into_iter()
            .find(|parcel| parcel.field("CODE") == number)
            .map(|parcel| largest_first(parcel.rings))
            .filter(|rings| !rings.is_empty())
            .ok_or_else(|| format!("the cadastre has no parcel {number}").into())
    }

    pub(crate) fn around(&self, number: &str, area: (DVec2, DVec2)) -> Result<Surroundings> {
        let near = |ring: &Ring| ring_bounds(ring).is_some_and(|bounds| overlap(bounds, area));
        let mut found = Surroundings::default();
        for folder in self.groups() {
            let shapes = fetch::zip_member(&self.zip, &member(folder, PARCELS))?;
            if !overlap(shapefile::bounds(&shapes)?, area) {
                continue;
            }
            for parcel in self.layer(folder, PARCELS)? {
                if parcel.field("CODE") == number || !parcel.rings.iter().any(near) {
                    continue;
                }
                if parcel.field("OBJECTCODE") == ROAD_PARCEL {
                    found.road_parcels.push(parcel.rings);
                } else {
                    found.other_parcels.push(parcel.rings);
                }
            }
            found.buildings.extend(
                self.layer(folder, "KKBuilding")?
                    .into_iter()
                    .filter_map(|building| largest_first(building.rings).into_iter().next())
                    .filter(near),
            );
        }
        Ok(found)
    }

    // why: a group without buildings has no building file at all
    fn layer(&self, folder: &str, name: &str) -> Result<Vec<Feature>> {
        let member = member(folder, name);
        if !self.members.contains(&member) {
            return Ok(Vec::new());
        }
        let shapes = fetch::zip_member(&self.zip, &member)?;
        let table = fetch::zip_member(&self.zip, &format!("{folder}/{name}.dbf"))?;
        shapefile::features(&shapes, &table)
    }
}

fn member(folder: &str, layer: &str) -> String {
    format!("{folder}/{layer}.shp")
}

fn group_folder(number: &str) -> Result<String> {
    let valid = number.len() == NUMBER_DIGITS && number.bytes().all(|byte| byte.is_ascii_digit());
    let group = number.get(..GROUP_DIGITS).filter(|_| valid);
    group
        .map(|group| format!("ExportCadGroup_{group}"))
        .ok_or_else(|| {
            format!("a cadastral number has {NUMBER_DIGITS} digits, not {number}").into()
        })
}

fn zip_name(url: &str) -> Option<&str> {
    let name = url.strip_prefix(DOWNLOADS)?.rsplit('/').next()?;
    let code = name.strip_suffix(ZIP_ENDING)?;
    let plain = !code.is_empty() && code.bytes().all(|byte| byte.is_ascii_digit());
    plain.then_some(name)
}

fn largest_first(mut rings: Vec<Ring>) -> Vec<Ring> {
    rings.retain(|ring| ring.len() > 2);
    rings.sort_by(|a, b| area(b).total_cmp(&area(a)));
    rings
}

fn area(ring: &Ring) -> f64 {
    let first = ring.first().copied().unwrap_or_default();
    let next = ring.iter().cycle().skip(1);
    let double: f64 = ring
        .iter()
        .zip(next)
        .map(|(&from, &to)| (from - first).perp_dot(to - first))
        .sum();
    double.abs() / 2.0
}

fn ring_bounds(ring: &Ring) -> Option<(DVec2, DVec2)> {
    let low = ring.iter().copied().reduce(DVec2::min)?;
    let high = ring.iter().copied().reduce(DVec2::max)?;
    Some((low, high))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_name_their_group() {
        assert_eq!(
            group_folder("80440130409").unwrap(),
            "ExportCadGroup_8044013"
        );
        assert!(group_folder("8044013040").is_err());
        assert!(group_folder("8044013/../").is_err());
    }

    #[test]
    fn only_expected_downloads_are_accepted() {
        let url = "https://data.gov.lv/dati/dataset/a/resource/b/download/0023000_kk_shp.zip";
        assert_eq!(zip_name(url), Some("0023000_kk_shp.zip"));
        assert_eq!(zip_name("https://example.com/0023000_kk_shp.zip"), None);
        assert_eq!(
            zip_name("https://data.gov.lv/dati/dataset/.._kk_shp.zip"),
            None
        );
    }
}
