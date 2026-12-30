use crate::{geometry::clip_line, polygon::pairs, raster::Raster, street_map::Way, survey::Stream};
use bevy::{math::DVec2, prelude::*};

const SPACING_METERS: f32 = 2.0;
// why: OpenStreetMap lines are drawn from aerial photos, where trees hide the water
const CHANNEL_REACH_STEPS: i16 = 14;
const CHANNEL_STEP_METERS: f32 = 0.5;
const SMOOTHING_POINTS: usize = 5;

pub(crate) fn streams(
    ways: &[Way],
    origin: DVec2,
    area: Rect,
    ground: &Raster<f32>,
) -> Vec<Stream> {
    ways.iter()
        // why: water in a pipe under a road cannot be seen
        .filter(|way| way.tag("tunnel").is_none_or(|tunnel| tunnel == "no"))
        .filter_map(|way| {
            let usual_width = usual_width(way.tag("waterway")?)?;
            Some((way, way.width().unwrap_or(usual_width)))
        })
        .flat_map(|(way, width)| {
            clip_line(&way.line(origin), area)
                .into_iter()
                .map(move |line| Stream {
                    width,
                    line: in_channel(&evenly_spaced(&line), ground),
                })
        })
        .collect()
}

// why: an unlisted kind is a dam or a waterfall, or has no open water
fn usual_width(kind: &str) -> Option<f32> {
    match kind {
        "river" | "canal" => Some(8.0),
        "stream" => Some(2.5),
        "ditch" | "drain" => Some(1.0),
        _ => None,
    }
}

fn evenly_spaced(line: &[Vec2]) -> Vec<Vec2> {
    let between = pairs(line).flat_map(|(from, to)| {
        let length = from.distance(to);
        (0..u16::MAX)
            .map(|number| f32::from(number) * SPACING_METERS)
            .take_while(move |&place| place < length)
            .map(move |place| from.move_towards(to, place))
    });
    between.chain(line.last().copied()).collect()
}

fn in_channel(line: &[Vec2], ground: &Raster<f32>) -> Vec<Vec2> {
    let before = line.first().into_iter().chain(line);
    let after = line.iter().skip(1).chain(line.last());
    let across: Vec<Vec2> = before
        .zip(after)
        .map(|(&before, &after)| (after - before).normalize_or_zero().perp())
        .collect();
    let to_lowest: Vec<f32> = line
        .iter()
        .zip(&across)
        .map(|(&point, &across)| to_lowest(point, across, ground))
        .collect();
    let to_channel = around(&around(&to_lowest, median), mean);
    line.iter()
        .zip(across)
        .zip(to_channel)
        .map(|((&point, across), distance)| point + across * distance)
        .collect()
}

fn to_lowest(point: Vec2, across: Vec2, ground: &Raster<f32>) -> f32 {
    (-CHANNEL_REACH_STEPS..=CHANNEL_REACH_STEPS)
        .map(|step| f32::from(step) * CHANNEL_STEP_METERS)
        .map(|distance| (distance, ground.between(point + across * distance)))
        .min_by(|(near, low), (far, other)| {
            low.total_cmp(other).then(near.abs().total_cmp(&far.abs()))
        })
        .map_or(0.0, |(distance, _)| distance)
}

fn around(values: &[f32], summary: impl Fn(&[f32]) -> f32) -> Vec<f32> {
    let reach = SMOOTHING_POINTS / 2;
    (0..values.len())
        .map(|index| {
            let end = (index + reach + 1).min(values.len());
            let near = values.get(index.saturating_sub(reach)..end);
            summary(near.unwrap_or_default())
        })
        .collect()
}

fn median(values: &[f32]) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or_default()
}

fn mean(values: &[f32]) -> f32 {
    let (sum, count) =
        (values.iter()).fold((0.0, 0.0), |(sum, count), value| (sum + value, count + 1.0));
    sum / f32::max(count, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        projection::{Degrees, to_grid},
        street_map,
    };

    #[test]
    fn streams_move_into_the_channel_beside_their_line() {
        let area = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(30.0));
        let flat = Raster::new(area, 1.0, 0.0_f32);
        let channel_at_4_south = flat.map(|cell, _| (flat.point(cell).y - 4.0).abs().min(3.0));
        let line = evenly_spaced(&[Vec2::new(-20.0, 0.0), Vec2::new(20.0, 0.0)]);
        assert_eq!(line.len(), 21);
        for point in in_channel(&line, &channel_at_4_south) {
            assert!((point.y - 4.0).abs() < 1e-3, "{point}");
        }
        assert_eq!(in_channel(&line, &flat), line);
    }

    #[test]
    fn only_open_water_becomes_a_stream() {
        let geometry =
            r#""geometry": [{"lat": 57.0, "lon": 23.9999}, {"lat": 57.0, "lon": 24.0001}]"#;
        let ways = street_map::parse(&format!(
            r#"{{"elements": [
                {{"tags": {{"waterway": "stream"}}, {geometry}}},
                {{"tags": {{"waterway": "stream", "tunnel": "culvert"}}, {geometry}}},
                {{"tags": {{"waterway": "dam"}}, {geometry}}},
                {{"tags": {{"highway": "residential"}}, {geometry}}}
            ]}}"#
        ))
        .unwrap();
        let origin = to_grid(Degrees {
            latitude: 57.0,
            longitude: 24.0,
        });
        let area = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(100.0));
        let flat = Raster::new(area, 1.0, 0.0);
        assert_eq!(streams(&ways, origin, area, &flat).len(), 1);
    }
}
