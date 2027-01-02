use crate::{
    geometry::{outline::Outline, polygon::area_around, polygon::pairs},
    house::{
        House,
        opening::Side,
        wall::{Seen, Wall},
    },
};
use bevy::prelude::*;

const FARTHEST_IN_FRONT_METERS: f32 = 0.15;
const TOLERANCE_METERS: f32 = 0.005;
const SHORTEST_LINE_METERS: f32 = 0.001;
// why: a wall that stands against the side reaches farther out than a wall that goes on in line with it
const LEAST_REACH_METERS: f32 = 0.05;

// why: one side of a wall on paper, around the middle of its face and with the floor below
pub(super) struct Front<'a> {
    house: &'a House,
    number: usize,
    wall: &'a Wall,
    side: Side,
    outline: Outline,
    face: Rect,
}

impl<'a> Front<'a> {
    pub(super) fn of(house: &'a House, number: usize, side: Side) -> Option<Self> {
        let wall = house.walls.get(number)?;
        let outline = wall.outline_with_gables(&house.roofs);
        let face = area_around(outline.points().iter().copied())?;
        Some(Self {
            house,
            number,
            wall,
            side,
            outline,
            face,
        })
    }

    pub(super) fn wall(&self) -> &'a Wall {
        self.wall
    }

    pub(super) fn outline(&self) -> Outline {
        self.shape(&self.outline)
    }

    pub(super) fn size(&self) -> Vec2 {
        self.face.size()
    }

    pub(super) fn point(&self, from_left: f32, height: f32) -> Vec2 {
        let middle = self.face.center();
        Vec2::new(from_left - middle.x, middle.y - height)
    }

    // why: a place on the wall counts from its start, which lies on the right of one of its sides
    pub(super) fn point_on_wall(&self, on_wall: Vec2) -> Vec2 {
        self.point(self.wall.meters_from_left(self.side, on_wall.x), on_wall.y)
    }

    pub(super) fn shape(&self, on_wall: &Outline) -> Outline {
        let points = on_wall.points().iter();
        Outline::new(points.map(|point| self.point_on_wall(*point)).collect())
    }

    // why: a piece that runs straight through the wall leaves no line, as a drop leaves none on a plan
    pub(super) fn lines(&self, run: &[Vec3]) -> impl Iterator<Item = (Vec2, Vec2)> {
        pairs(run)
            .filter_map(|(from, to)| {
                let top = self.face.max.y;
                let line = [from, to];
                (self.wall).part_seen_from(self.side, line, top, FARTHEST_IN_FRONT_METERS)
            })
            .flat_map(|part| self.below_top(part))
            .map(|ends| ends.map(|end| self.point(end.from_left, end.height)))
            .filter(|[from, to]| from.distance(*to) > SHORTEST_LINE_METERS)
            .map(|[from, to]| (from, to))
    }

    fn is_below_top(&self, seen: &Seen) -> bool {
        seen.height <= self.top_at(seen.from_left) + TOLERANCE_METERS
    }

    // why: a line may rise above the top and come back below it, as under the ridge of a gable
    fn below_top(&self, [from, to]: [Seen; 2]) -> Vec<[Seen; 2]> {
        let length = to.from_left - from.from_left;
        let corners = self.outline.points().iter();
        let mut shares: Vec<f32> = corners
            .map(|corner| self.wall.meters_from_left(self.side, corner.x))
            .map(|corner| (corner - from.from_left) / length)
            .filter(|share| *share > 0.0 && *share < 1.0)
            .chain([0.0, 1.0])
            .collect();
        shares.sort_by(f32::total_cmp);
        let mut below: Vec<[Seen; 2]> = Vec::new();
        for (start, end) in pairs(&shares) {
            let piece = [start, end].map(|share| from.lerp(to, share));
            let Some([start, end]) = self.below_slope(piece) else {
                continue;
            };
            match below.last_mut() {
                Some([_, last]) if *last == start => *last = end,
                Some(_) | None => below.push([start, end]),
            }
        }
        below
    }

    // why: the top is straight above this line, so its ends tell where it crosses the top
    fn below_slope(&self, [from, to]: [Seen; 2]) -> Option<[Seen; 2]> {
        const HALVINGS: u8 = 16;
        let last_below = |below: Seen, above: Seen| {
            let halvings = (0..HALVINGS).fold((below, above), |(below, above), _| {
                let middle = below.lerp(above, 0.5);
                if self.is_below_top(&middle) {
                    (middle, above)
                } else {
                    (below, middle)
                }
            });
            halvings.0
        };
        match (self.is_below_top(&from), self.is_below_top(&to)) {
            (true, true) => Some([from, to]),
            (true, false) => Some([from, last_below(from, to)]),
            (false, true) => Some([last_below(to, from), to]),
            (false, false) => None,
        }
    }

    fn near(&self, place: Vec3) -> Option<Seen> {
        let seen = self.wall.seen_from(self.side, place);
        let is_on_face = (-TOLERANCE_METERS..=self.size().x + TOLERANCE_METERS)
            .contains(&seen.from_left)
            && seen.height >= -TOLERANCE_METERS
            && self.is_below_top(&seen);
        (is_on_face && seen.in_front <= FARTHEST_IN_FRONT_METERS).then_some(seen)
    }

    pub(super) fn device(&self, place: Vec3, facing: Vec3) -> Option<Seen> {
        const SAME_WAY: f32 = 0.9;
        let is_on_this_side = facing.dot(self.wall.outwards(self.side)) > SAME_WAY;
        self.near(place)
            .filter(|seen| is_on_this_side && seen.in_front >= -FARTHEST_IN_FRONT_METERS)
    }

    // why: a pipe that ends at the floor goes on in the concrete, and its place is measured on the plan
    pub(super) fn pipe_ends(&self, run: &[Vec3]) -> impl Iterator<Item = Seen> {
        let ends = [run.first(), run.last()].into_iter().flatten();
        ends.filter_map(|end| self.pipe_end(*end))
    }

    pub(super) fn pipe_end(&self, place: Vec3) -> Option<Seen> {
        self.near(place).filter(|seen| {
            seen.height > TOLERANCE_METERS
                && seen.in_front >= -self.wall.thickness() - TOLERANCE_METERS
        })
    }

    pub(super) fn top_at(&self, from_left: f32) -> f32 {
        let along = self.wall.meters_from_left(self.side, from_left);
        self.outline.top_at(along).unwrap_or(self.wall.height())
    }

    fn others(&self) -> impl Iterator<Item = &'a Wall> {
        let number = self.number;
        let walls = self.house.walls.iter().enumerate();
        walls
            .filter(move |(other, _)| *other != number)
            .map(|(_, wall)| wall)
    }

    fn footprint_of(&self, other: &Wall) -> [Seen; 4] {
        other.footprint().map(|corner| {
            let place = Vec3::new(corner.x, 0.0, corner.y);
            self.wall.seen_from(self.side, place)
        })
    }

    fn faces_against(&self) -> impl Iterator<Item = f32> {
        self.others()
            .flat_map(|other| {
                let [a, b, c, d] = self.footprint_of(other);
                [[a, b], [d, c]]
            })
            .filter_map(|[a, b]| {
                let (near, far) = if a.in_front < b.in_front {
                    (a, b)
                } else {
                    (b, a)
                };
                let stands_against =
                    near.in_front < TOLERANCE_METERS && far.in_front > LEAST_REACH_METERS;
                let share = -near.in_front.min(0.0) / (far.in_front - near.in_front);
                stands_against.then(|| near.from_left.lerp(far.from_left, share))
            })
    }

    // why: the faces of walls that stand against this side, which hide the wall between them
    pub(super) fn faces_of_others(&self) -> Vec<f32> {
        let length = self.size().x;
        let mut faces: Vec<f32> = self
            .faces_against()
            .filter(|x| (TOLERANCE_METERS..=length - TOLERANCE_METERS).contains(x))
            .collect();
        faces.sort_by(f32::total_cmp);
        faces.dedup_by(|a, b| (*a - *b).abs() < TOLERANCE_METERS);
        faces
    }

    // why: a long wall may be several in the house file, and nobody can measure from a border that cannot be seen
    fn goes_on_beyond(&self, end: f32) -> bool {
        let outwards = self.wall.outwards(self.side);
        self.others().any(|other| {
            let footprint = self.footprint_of(other);
            let is_flush = |seen: &Seen| seen.in_front.abs() < TOLERANCE_METERS;
            let touches = |seen: &Seen| (seen.from_left - end).abs() < TOLERANCE_METERS;
            let is_beyond = |seen: &Seen| {
                let middle = self.size().x / 2.0;
                (seen.from_left - end) * (end - middle) > 0.0 && !touches(seen)
            };
            let side = [Side::Left, Side::Right]
                .into_iter()
                .find(|side| other.outwards(*side).dot(outwards) > 0.99);
            let surface = side.map_or(other.surface, |side| other.surface_on(side));
            let has_same_face = surface == self.wall.surface_on(self.side);
            let in_front = footprint
                .iter()
                .any(|seen| seen.in_front > TOLERANCE_METERS);
            let mut flush = footprint.iter().filter(|seen| is_flush(seen));
            let starts_here = flush.clone().any(touches);
            has_same_face && !in_front && starts_here && flush.any(is_beyond)
        })
    }

    // why: where a tape measure can start
    pub(super) fn corners(&self) -> Vec<f32> {
        let ends = [0.0, self.size().x];
        let mut corners = self.faces_of_others();
        corners.extend(ends.into_iter().filter(|end| {
            let is_at_end = |face: f32| (face - end).abs() < TOLERANCE_METERS;
            !self.goes_on_beyond(*end) || self.faces_against().any(is_at_end)
        }));
        if corners.is_empty() {
            corners.extend(ends);
        }
        corners.sort_by(f32::total_cmp);
        corners
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    fn three_walls_and_one_in_line() -> House {
        house::parse(
            r#"House(
                name: "Test",
                walls: [
                    Wall(start: (0, 0), end: (6, 0), thickness: 0.2, height: 2.7),
                    Wall(start: (2, 0.1), end: (2, 3), thickness: 0.1, height: 2.7),
                    Wall(start: (4, 3), end: (4, 0.1), thickness: 0.3, height: 2.7),
                    Wall(start: (6, 0), end: (9, 0), thickness: 0.2, height: 2.7),
                ],
            )"#,
        )
        .unwrap()
    }

    fn assert_near(found: &[f32], expected: &[f32]) {
        assert_eq!(found.len(), expected.len(), "{found:?} {expected:?}");
        for (found, expected) in found.iter().zip(expected) {
            assert!((found - expected).abs() < 1e-4, "{found} {expected}");
        }
    }

    #[test]
    fn corners_are_the_ends_of_a_wall_and_the_faces_of_walls_against_its_side() {
        let house = three_walls_and_one_in_line();
        let corners = |wall, side| Front::of(&house, wall, side).unwrap().corners();
        assert_near(&corners(0, Side::Right), &[0.0, 1.95, 2.05, 3.85, 4.15]);
        assert_near(&corners(0, Side::Left), &[6.0]);
        assert_near(&corners(3, Side::Right), &[3.0]);
        assert_near(&corners(1, Side::Left), &[0.0, 2.9]);
    }

    #[test]
    fn a_wall_at_the_joint_of_two_walls_in_line_is_a_corner_of_both() {
        let house = house::parse(
            r#"House(
                name: "Test",
                walls: [
                    Wall(start: (0, 0), end: (6, 0), thickness: 0.2, height: 2.7),
                    Wall(start: (6, 0), end: (9, 0), thickness: 0.2, height: 2.7),
                    Wall(start: (6.05, 0.1), end: (6.05, 3), thickness: 0.1, height: 2.7),
                ],
            )"#,
        )
        .unwrap();
        let corners = |wall, side| Front::of(&house, wall, side).unwrap().corners();
        assert_near(&corners(0, Side::Right), &[0.0, 6.0]);
        assert_near(&corners(1, Side::Right), &[0.0, 0.1, 3.0]);
        assert_near(&corners(0, Side::Left), &[6.0]);
    }

    #[test]
    fn a_level_run_across_a_gable_shows_where_it_is_below_the_slopes() {
        const ALONG: [f32; 2] = [0.0, 6.0];
        let house = three_walls_and_one_in_line();
        for (tops, level, expected) in [
            ([2.7, 4.7, 2.7], 3.7, &[(1.5, 4.5)][..]),
            ([4.7, 2.7, 4.7], 3.7, &[(0.0, 1.5), (4.5, 6.0)]),
            ([2.7, 4.7, 2.7], 2.5, &[(0.0, 6.0)]),
            ([2.7, 4.7, 2.7], 4.9, &[]),
        ] {
            let mut front = Front::of(&house, 0, Side::Right).unwrap();
            let [left, middle, right] = tops;
            front.outline = Outline::new(vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(0.0, left),
                Vec2::new(3.0, middle),
                Vec2::new(6.0, right),
                Vec2::new(6.0, 0.0),
            ]);
            front.face = area_around(front.outline.points().iter().copied()).unwrap();
            let run = ALONG.map(|along| front.wall.transform() * Vec3::new(along, level, 0.0));
            let found: Vec<f32> = (front.lines(&run))
                .flat_map(|(from, to)| [from.x + 3.0, to.x + 3.0])
                .collect();
            let expected: Vec<f32> = expected.iter().flat_map(|(a, b)| [*a, *b]).collect();
            assert_eq!(found.len(), expected.len(), "{tops:?} {level} {found:?}");
            for (found, expected) in found.iter().zip(&expected) {
                assert!((found - expected).abs() < 0.02, "{found} {expected}");
            }
        }
    }

    #[test]
    fn a_border_between_two_claddings_is_a_corner_outdoors_but_not_behind_the_same_plaster() {
        const STANDING_SEAM: usize = 1;
        const TIMBER: usize = 2;
        let house = house::askersund();
        let corners = |wall, side| Front::of(&house, wall, side).unwrap().corners();
        assert_near(&corners(STANDING_SEAM, Side::Left), &[0.0, 2.21]);
        assert_near(&corners(STANDING_SEAM, Side::Right), &[0.0]);
        let inside = corners(TIMBER, Side::Right);
        assert!(!inside.is_empty() && inside.iter().all(|x| (0.1..12.7).contains(x)));
    }

    #[test]
    fn a_run_ends_at_the_sloping_top_of_its_wall() {
        // why: the vent of the sewage in houses/askersund.ron goes on through the roof there
        const WALL: usize = 25;
        let house = house::askersund();
        let front = Front::of(&house, WALL, Side::Left).unwrap();
        let wall = front.wall();
        for along in [0.3, 1.0, 2.0] {
            let [low, high] = [0.5, 9.0].map(|y| wall.transform() * Vec3::new(along, y, 0.0));
            let expected =
                front.point_on_wall(Vec2::new(along, front.outline.top_at(along).unwrap()));
            for run in [[low, high], [high, low]] {
                let lines: Vec<_> = front.lines(&run).collect();
                let [(from, to)] = lines[..] else {
                    panic!("{lines:?}");
                };
                let top = if from.y < to.y { from } else { to };
                assert!(top.distance(expected) < 0.01, "{top} {expected}");
            }
        }
    }

    #[test]
    fn a_wall_that_is_missing_has_no_front() {
        let house = house::askersund();
        assert!(Front::of(&house, house.walls.len(), Side::Left).is_none());
    }
}
