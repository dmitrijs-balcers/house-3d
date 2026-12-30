use crate::{
    Result, fetch,
    geometry::{grid_box, on_survey},
    projection::{Degrees, to_degrees, to_grid},
    save,
};
use bevy::{math::DVec2, prelude::*};
use serde::Deserialize;
use std::{collections::HashMap, fs, ops::RangeInclusive};

const OVERPASS: &str = "https://overpass-api.de/api/interpreter";
const WIDTHS_METERS: RangeInclusive<f32> = 1.0..=40.0;

#[derive(Deserialize)]
struct Answer {
    remark: Option<String>,
    elements: Vec<Way>,
}

#[derive(Deserialize)]
pub(crate) struct Way {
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

impl Way {
    pub(crate) fn tag(&self, name: &str) -> Option<&str> {
        self.tags.get(name).map(String::as_str)
    }

    pub(crate) fn width(&self) -> Option<f32> {
        self.tag("width").and_then(tagged_width)
    }

    pub(crate) fn line(&self, origin: DVec2) -> Vec<Vec2> {
        self.geometry
            .iter()
            .map(|place| {
                let grid = to_grid(Degrees {
                    latitude: place.lat,
                    longitude: place.lon,
                });
                on_survey(origin, grid)
            })
            .filter(|point| point.is_finite())
            .collect()
    }
}

pub(crate) fn ways(origin: DVec2, area: Rect) -> Result<Vec<Way>> {
    let (low, high) = grid_box(origin, area);
    let (low, high) = (to_degrees(low), to_degrees(high));
    let bounds = format!(
        "{:.5},{:.5},{:.5},{:.5}",
        low.latitude, low.longitude, high.latitude, high.longitude
    );
    let cache = fetch::cached(&format!("roads_and_streams_{bounds}.json"));
    let answer = if cache.exists() {
        fs::read_to_string(&cache)?
    } else {
        println!("asking OpenStreetMap for roads and streams");
        let query = format!(
            "data=[out:json][timeout:60];(way[highway]({bounds});way[waterway]({bounds}););out geom;"
        );
        fetch::text(OVERPASS, Some(&query))?
    };
    let ways = parse(&answer)?;
    save::replace_file(&cache, &answer)?;
    Ok(ways)
}

pub(crate) fn parse(answer: &str) -> Result<Vec<Way>> {
    let answer: Answer = serde_json::from_str(answer)?;
    match answer.remark {
        Some(remark) => Err(format!("OpenStreetMap could not answer: {remark}").into()),
        None => Ok(answer.elements),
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
    fn a_failed_answer_is_an_error() {
        assert!(parse(r#"{"remark": "timed out", "elements": []}"#).is_err());
        assert!(parse("<html>").is_err());
    }
}
