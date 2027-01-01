use crate::{
    Result,
    geometry::{clip_line, distance_to_segment, inside_rings},
    polygon::{area_around, grid_points, pairs},
    street_map::Way,
    survey::Road,
};
use bevy::{math::DVec2, prelude::*};
use std::collections::BTreeSet;

const STREET_SAMPLE_METERS: f32 = 1.0;
// why: in Baltezers a private street has 24 % under its road, and a plot with a road across it 5 %
const MIN_STREET_SHARE: f32 = 0.15;

pub(crate) fn roads(
    ways: &[Way],
    built_streets: &[String],
    origin: DVec2,
    area: Rect,
) -> Result<Vec<Road>> {
    let planned = planned_streets(ways);
    if let Some(unknown) = (built_streets.iter()).find(|name| !planned.contains(name.as_str())) {
        return Err(format!(
            "OpenStreetMap has no planned street {unknown} here, only: {}",
            listed(&planned)
        )
        .into());
    }
    let left_out: BTreeSet<&str> = (planned.into_iter())
        .filter(|name| !built_streets.iter().any(|built| built == name))
        .collect();
    if !left_out.is_empty() {
        println!(
            "OpenStreetMap has these streets only as planned, so they are left out: {}. Add the names of those that exist to the command",
            listed(&left_out)
        );
    }
    Ok(ways
        .iter()
        .flat_map(|way| roads_along(way, built_streets, origin, area))
        .collect())
}

fn listed(names: &BTreeSet<&str>) -> String {
    names.iter().copied().collect::<Vec<_>>().join(", ")
}

fn is_planned(way: &Way) -> bool {
    matches!(way.tag("highway"), Some("proposed" | "construction"))
}

fn planned_streets(ways: &[Way]) -> BTreeSet<&str> {
    (ways.iter().filter(|way| is_planned(way)))
        .filter_map(|way| way.tag("name"))
        .collect()
}

// why: a planned road keeps its later kind in a tag of its own, which mappers often leave out
fn kind<'a>(way: &'a Way, built_streets: &[String]) -> &'a str {
    let kind = way.tag("highway").unwrap_or_default();
    let is_built = (way.tag("name")).is_some_and(|name| built_streets.iter().any(|b| b == name));
    if is_planned(way) && is_built {
        way.tag(kind).unwrap_or("residential")
    } else {
        kind
    }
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

fn roads_along(way: &Way, built_streets: &[String], origin: DVec2, area: Rect) -> Vec<Road> {
    let kind = kind(way, built_streets);
    let Some(usual_width) = usual_width(kind) else {
        return Vec::new();
    };
    let width = way.width().unwrap_or(usual_width);
    let name = way.tag("name").or_else(|| way.tag("ref")).unwrap_or(kind);
    clip_line(&way.line(origin), area)
        .into_iter()
        .map(|line| Road {
            name: name.to_owned(),
            width,
            line,
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        projection::{Degrees, to_grid},
        street_map,
    };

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
        let roads = roads(&street_map::parse(answer).unwrap(), &[], origin, area).unwrap();
        assert_eq!(roads.len(), 1);
        assert_eq!(roads[0].name, "Iela");
        assert!((roads[0].line[0].x + 100.0).abs() < 0.01);
    }

    #[test]
    fn a_planned_street_is_a_road_only_when_it_is_said_to_exist() {
        let answer = r#"{"elements": [
            {"tags": {"highway": "proposed", "name": "Upeņu iela"}, "geometry": [{"lat": 57.0, "lon": 24.0}, {"lat": 57.0, "lon": 24.001}]},
            {"tags": {"highway": "construction", "construction": "service", "name": "Vīnogu iela"}, "geometry": [{"lat": 57.0, "lon": 24.0}, {"lat": 57.0, "lon": 24.001}]}
        ]}"#;
        let ways = street_map::parse(answer).unwrap();
        let origin = to_grid(Degrees {
            latitude: 57.0,
            longitude: 24.0,
        });
        let area = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(100.0));
        let widths = |built: &[&str]| -> Result<Vec<f32>> {
            let built: Vec<String> = built.iter().map(|&name| name.to_owned()).collect();
            let roads = roads(&ways, &built, origin, area)?;
            Ok(roads.iter().map(|road| road.width).collect())
        };
        assert_eq!(widths(&[]).unwrap(), [] as [f32; 0]);
        assert_eq!(widths(&["Upeņu iela"]).unwrap(), [5.5]);
        assert_eq!(widths(&["Upeņu iela", "Vīnogu iela"]).unwrap(), [5.5, 3.5]);
        assert!(widths(&["Upenu iela"]).is_err());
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
