use bevy::prelude::*;

pub(crate) fn pairs<T: Copy>(line: &[T]) -> impl Iterator<Item = (T, T)> {
    line.iter().copied().zip(line.iter().copied().skip(1))
}

pub(crate) fn sides(polygon: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> {
    let ends = polygon.iter().copied().cycle().skip(1);
    polygon.iter().copied().zip(ends)
}

pub(crate) fn contains(polygon: &[Vec2], point: Vec2) -> bool {
    let crossings_to_the_right = sides(polygon).filter(|(from, to)| {
        (from.y > point.y) != (to.y > point.y)
            && point.x < from.x + (point.y - from.y) / (to.y - from.y) * (to.x - from.x)
    });
    crossings_to_the_right.count() % 2 == 1
}

pub(crate) fn nearest_on_side(from: Vec2, to: Vec2, point: Vec2) -> Vec2 {
    let along = to - from;
    let share = (point - from).dot(along) / along.length_squared();
    // why: a side without a length gives NaN, which max turns into its only point
    from + along * share.clamp(0.0, 1.0).max(0.0)
}

pub(crate) fn area_around(points: impl IntoIterator<Item = Vec2>) -> Option<Rect> {
    points
        .into_iter()
        .map(|point| Rect::from_corners(point, point))
        .reduce(|area, point| area.union(point))
}

pub(crate) fn grid_points(area: Rect, spacing: f32) -> impl Iterator<Item = Vec2> {
    let count = (area.size() / spacing).as_uvec2();
    (0..=count.y).flat_map(move |y| {
        (0..=count.x).map(move |x| area.min + UVec2::new(x, y).as_vec2() * spacing)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_a_side_stops_at_its_ends() {
        let end = Vec2::new(4.0, 0.0);
        for (to, point, expected) in [
            (end, Vec2::new(7.0, 4.0), end),
            (end, Vec2::new(2.0, 4.0), Vec2::new(2.0, 0.0)),
            (Vec2::ZERO, Vec2::X, Vec2::ZERO),
        ] {
            let nearest = nearest_on_side(Vec2::ZERO, to, point);
            assert!(nearest.abs_diff_eq(expected, 1e-5), "{nearest}");
        }
    }
}
