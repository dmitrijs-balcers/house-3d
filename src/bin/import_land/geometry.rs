use crate::polygon::{contains, nearest_on_side, pairs, sides};
use bevy::{math::DVec2, prelude::*};

const TOUCH_METERS: f32 = 0.2;
const MIN_EDGE_METERS: f32 = 0.5;

pub(crate) type Segment = (Vec2, Vec2);

pub(crate) fn middle(ring: &[Vec2]) -> Option<Vec2> {
    let (double_area, sum) = sides(ring).fold((0.0, Vec2::ZERO), |(area, sum), (from, to)| {
        let cross = from.perp_dot(to);
        (area + cross, sum + cross * (from + to))
    });
    let middle = sum / (3.0 * double_area);
    middle.is_finite().then_some(middle)
}

// why: a point in a hole is inside two rings
pub(crate) fn inside_rings(rings: &[Vec<Vec2>], point: Vec2) -> bool {
    rings.iter().filter(|ring| contains(ring, point)).count() % 2 == 1
}

// why: y runs to the south in the survey and to the north in the grid
pub(crate) fn on_survey(origin: DVec2, grid: DVec2) -> Vec2 {
    ((grid - origin) * DVec2::new(1.0, -1.0)).as_vec2()
}

pub(crate) fn grid_box(origin: DVec2, area: Rect) -> (DVec2, DVec2) {
    let (low, high) = (area.min.as_dvec2(), area.max.as_dvec2());
    (
        origin + DVec2::new(low.x, -high.y),
        origin + DVec2::new(high.x, -low.y),
    )
}

pub(crate) fn overlap(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

pub(crate) fn distance_to_segment(point: Vec2, (from, to): Segment) -> f32 {
    point.distance(nearest_on_side(from, to, point))
}

pub(crate) fn shared_edges(rings: &[Vec<Vec2>], neighbors: &[Vec<Vec2>]) -> Vec<Segment> {
    rings
        .iter()
        .flat_map(|ring| sides(ring))
        .flat_map(|side| {
            let touching = neighbors
                .iter()
                .flat_map(|neighbor| sides(neighbor))
                .filter_map(|other| shared_range(side, other))
                .collect();
            let (from, to) = side;
            let direction = (to - from).normalize_or_zero();
            joined(touching)
                .into_iter()
                .filter(|(start, end)| end - start >= MIN_EDGE_METERS)
                .map(move |(start, end)| (from + direction * start, from + direction * end))
        })
        .collect()
}

fn shared_range((from, to): Segment, (a, b): Segment) -> Option<(f32, f32)> {
    let direction = (to - from).try_normalize()?;
    let along = |point: Vec2| (point - from).dot(direction);
    let (near, far) = if along(a) < along(b) { (a, b) } else { (b, a) };
    let start = along(near).max(0.0);
    let end = along(far).min(from.distance(to));
    let touches = |at: f32| {
        let part = (at - along(near)) / (along(far) - along(near));
        near.lerp(far, part).distance(from + direction * at) < TOUCH_METERS
    };
    (start < end && touches(start) && touches(end)).then_some((start, end))
}

fn joined(mut ranges: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut joined: Vec<(f32, f32)> = Vec::new();
    for (start, end) in ranges {
        match joined.last_mut() {
            Some(last) if start < last.1 + TOUCH_METERS => last.1 = last.1.max(end),
            _ => joined.push((start, end)),
        }
    }
    joined
}

pub(crate) fn clip_line(line: &[Vec2], area: Rect) -> Vec<Vec<Vec2>> {
    let mut pieces: Vec<Vec<Vec2>> = Vec::new();
    for (from, to) in pairs(line) {
        let Some((from, to)) = clip_segment((from, to), area) else {
            continue;
        };
        match pieces.last_mut() {
            Some(piece) if piece.last() == Some(&from) => piece.push(to),
            _ => pieces.push(vec![from, to]),
        }
    }
    pieces
}

fn clip_segment((from, to): Segment, area: Rect) -> Option<Segment> {
    let along = to - from;
    let (mut start, mut end) = (0.0_f32, 1.0_f32);
    for (origin, step, low, high) in [
        (from.x, along.x, area.min.x, area.max.x),
        (from.y, along.y, area.min.y, area.max.y),
    ] {
        if step == 0.0 {
            if origin < low || origin > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - origin) / step, (high - origin) / step);
        start = start.max(a.min(b));
        end = end.min(a.max(b));
    }
    let at = |part: f32| {
        if part >= 1.0 { to } else { from + along * part }
    };
    (start < end).then(|| (at(start), at(end)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [Vec2; 4] = [
        Vec2::ZERO,
        Vec2::new(10.0, 0.0),
        Vec2::new(10.0, 10.0),
        Vec2::new(0.0, 10.0),
    ];

    #[test]
    fn squares_have_a_middle_and_an_inside() {
        assert_eq!(middle(&SQUARE), Some(Vec2::splat(5.0)));
        assert!(contains(&SQUARE, Vec2::new(9.0, 1.0)));
        assert!(!contains(&SQUARE, Vec2::new(11.0, 1.0)));
        assert_eq!(middle(&[]), None);
        let hole = SQUARE.map(|corner| corner * 0.5 + 2.5).to_vec();
        let with_hole = [SQUARE.to_vec(), hole];
        assert!(inside_rings(&with_hole, Vec2::splat(1.0)));
        assert!(!inside_rings(&with_hole, Vec2::splat(5.0)));
    }

    #[test]
    fn only_the_common_part_of_a_border_is_shared() {
        let road = vec![
            Vec2::new(-5.0, 0.05),
            Vec2::new(4.0, 0.0),
            Vec2::new(8.0, -0.05),
            Vec2::new(8.0, -6.0),
            Vec2::new(-5.0, -6.0),
        ];
        let edges = shared_edges(&[SQUARE.to_vec()], &[road]);
        assert_eq!(edges.len(), 1);
        assert!(edges[0].0.distance(Vec2::ZERO) < 0.01);
        assert!(edges[0].1.distance(Vec2::new(8.0, 0.0)) < 0.01);
    }

    #[test]
    fn lines_are_cut_at_the_area() {
        let area = Rect::from_corners(Vec2::ZERO, Vec2::splat(10.0));
        let line = [
            Vec2::new(-5.0, 5.0),
            Vec2::new(5.0, 5.0),
            Vec2::new(5.0, 15.0),
            Vec2::new(8.0, 15.0),
            Vec2::new(8.0, 5.0),
        ];
        let pieces = clip_line(&line, area);
        assert_eq!(
            pieces,
            [
                vec![
                    Vec2::new(0.0, 5.0),
                    Vec2::new(5.0, 5.0),
                    Vec2::new(5.0, 10.0)
                ],
                vec![Vec2::new(8.0, 10.0), Vec2::new(8.0, 5.0)],
            ]
        );
    }
}
