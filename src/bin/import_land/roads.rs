use crate::{
    geometry::{clip_line, distance_to_segment, inside_rings},
    polygon::{area_around, grid_points, pairs},
    street_map::Way,
    survey::Road,
};
use bevy::{math::DVec2, prelude::*};

const STREET_SAMPLE_METERS: f32 = 1.0;
// why: in Baltezers a private street has 24 % under its road, and a plot with a road across it 5 %
const MIN_STREET_SHARE: f32 = 0.15;

pub(crate) fn roads(ways: &[Way], origin: DVec2, area: Rect) -> Vec<Road> {
    ways.iter()
        .flat_map(|way| roads_along(way, origin, area))
        .collect()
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

fn roads_along(way: &Way, origin: DVec2, area: Rect) -> Vec<Road> {
    let kind = way.tag("highway").unwrap_or_default();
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
        let roads = roads(&street_map::parse(answer).unwrap(), origin, area);
        assert_eq!(roads.len(), 1);
        assert_eq!(roads[0].name, "Iela");
        assert!((roads[0].line[0].x + 100.0).abs() < 0.01);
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
