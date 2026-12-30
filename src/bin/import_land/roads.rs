use crate::{
    Result, fetch,
    geometry::{clip_line, distance_to_segment, grid_box, inside_rings, on_survey},
    polygon::{area_around, grid_points, pairs},
    projection::{Degrees, to_degrees, to_grid},
    save,
    survey::Road,
};
use bevy::{math::DVec2, prelude::*};
use serde::Deserialize;
use std::{collections::HashMap, fs};

const OVERPASS: &str = "https://overpass-api.de/api/interpreter";
const STREET_SAMPLE_METERS: f32 = 1.0;
// why: in Baltezers a private street has 24 % under its road, and a plot with a road across it 5 %
const MIN_STREET_SHARE: f32 = 0.15;
const WIDTHS_METERS: std::ops::RangeInclusive<f32> = 1.0..=40.0;

#[derive(Deserialize)]
struct Answer {
    remark: Option<String>,
    elements: Vec<Way>,
}

#[derive(Deserialize)]
struct Way {
    #[serde(default)]
    tags: HashMap<String, String>,
    #[serde(default)]
    geometry: Vec<Place>,
}

#[derive(Deserialize)]
struct Place {
    lat: f64,
    lon: f64,
}

pub(crate) fn roads(origin: DVec2, area: Rect) -> Result<Vec<Road>> {
    let (low, high) = grid_box(origin, area);
    let (low, high) = (to_degrees(low), to_degrees(high));
    let bounds = format!(
        "{:.5},{:.5},{:.5},{:.5}",
        low.latitude, low.longitude, high.latitude, high.longitude
    );
    let cache = fetch::cached(&format!("roads_{bounds}.json"));
    let answer = if cache.exists() {
        fs::read_to_string(&cache)?
    } else {
        println!("asking OpenStreetMap for roads");
        let query = format!("data=[out:json][timeout:60];way[highway]({bounds});out geom;");
        fetch::text(OVERPASS, Some(&query))?
    };
    let roads = parse(&answer, origin, area)?;
    save::replace_file(&cache, &answer)?;
    Ok(roads)
}

pub(crate) fn road_at(roads: &[Road], point: Vec2) -> bool {
    roads.iter().any(|road| {
        pairs(&road.line).any(|side| distance_to_segment(point, side) < road.width / 2.0)
    })
}

// why: the cadastre lists private streets as ordinary land, but a road covers much of such a parcel
pub(crate) fn is_street(parcel: &[Vec<Vec2>], roads: &[Road], area: Rect) -> bool {
    let Some(parcel_box) = area_around(parcel.iter().flatten().copied()) else {
        return false;
    };
    let (mut covered, mut all) = (0.0, 0.0);
    for point in grid_points(parcel_box.intersect(area), STREET_SAMPLE_METERS) {
        if inside_rings(parcel, point) {
            all += 1.0;
            covered += if road_at(roads, point) { 1.0 } else { 0.0 };
        }
    }
    covered > all * MIN_STREET_SHARE
}

fn parse(answer: &str, origin: DVec2, area: Rect) -> Result<Vec<Road>> {
    let answer: Answer = serde_json::from_str(answer)?;
    if let Some(remark) = answer.remark {
        return Err(format!("OpenStreetMap could not answer: {remark}").into());
    }
    Ok(answer
        .elements
        .iter()
        .flat_map(|way| way.roads(origin, area))
        .collect())
}

impl Way {
    fn roads(&self, origin: DVec2, area: Rect) -> Vec<Road> {
        let tag = |name: &str| self.tags.get(name).map(String::as_str);
        let kind = tag("highway").unwrap_or_default();
        let Some(usual_width) = usual_width(kind) else {
            return Vec::new();
        };
        let width = tag("width").and_then(tagged_width).unwrap_or(usual_width);
        let name = tag("name").or_else(|| tag("ref")).unwrap_or(kind);
        let line: Vec<Vec2> = self
            .geometry
            .iter()
            .map(|place| {
                let grid = to_grid(Degrees {
                    latitude: place.lat,
                    longitude: place.lon,
                });
                on_survey(origin, grid)
            })
            .filter(|point| point.is_finite())
            .collect();
        clip_line(&line, area)
            .into_iter()
            .map(|line| Road {
                name: name.to_owned(),
                width,
                line,
            })
            .collect()
    }
}

// why: an unlisted kind is a path for walking or riding, or a road that is not there yet
fn usual_width(kind: &str) -> Option<f32> {
    match kind.trim_end_matches("_link") {
        "motorway" => Some(11.0),
        "trunk" => Some(9.0),
        "primary" => Some(8.0),
        "secondary" => Some(7.0),
        "tertiary" => Some(6.5),
        "unclassified" | "residential" => Some(5.5),
        "living_street" => Some(5.0),
        "service" => Some(3.5),
        "track" => Some(3.0),
        _ => None,
    }
}

fn tagged_width(tag: &str) -> Option<f32> {
    let width = tag.trim_end_matches('m').trim().replace(',', ".");
    let width = width.parse().ok()?;
    WIDTHS_METERS.contains(&width).then_some(width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_are_read_with_their_unit() {
        assert_eq!(tagged_width("5.5 m"), Some(5.5));
        assert_eq!(tagged_width("6,5"), Some(6.5));
        assert_eq!(tagged_width("wide"), None);
        assert_eq!(tagged_width("5000"), None);
    }

    #[test]
    fn answers_become_roads_without_paths() {
        let answer = r#"{"elements": [
            {"tags": {"highway": "footway"}, "geometry": [{"lat": 57.0, "lon": 24.0}, {"lat": 57.0, "lon": 24.001}]},
            {"tags": {"highway": "residential", "name": "Iela"}, "geometry": [{"lat": 57.0, "lon": 23.99}, {"lat": 57.0, "lon": 24.01}]}
        ]}"#;
        let origin = to_grid(Degrees {
            latitude: 57.0,
            longitude: 24.0,
        });
        let area = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(100.0));
        let roads = parse(answer, origin, area).unwrap();
        assert_eq!(roads.len(), 1);
        assert_eq!(roads[0].name, "Iela");
        assert!((roads[0].line[0].x + 100.0).abs() < 0.01);
        assert!(parse(r#"{"remark": "timed out", "elements": []}"#, origin, area).is_err());
        assert!(parse("<html>", origin, area).is_err());
    }
    #[test]
    fn a_street_is_told_from_a_plot_with_a_road_across_it() {
        let roads = [Road {
            name: String::new(),
            width: 5.0,
            line: vec![Vec2::new(-80.0, 0.0), Vec2::new(80.0, 0.0)],
        }];
        let area = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(50.0));
        let strip = |half_width: f32| {
            let half = Vec2::new(80.0, half_width);
            vec![vec![
                -half,
                Vec2::new(half.x, -half.y),
                half,
                Vec2::new(-half.x, half.y),
            ]]
        };
        assert!(is_street(&strip(6.0), &roads, area));
        assert!(!is_street(&strip(40.0), &roads, area));
        assert!(!is_street(&strip(6.0), &[], area));
    }
}
