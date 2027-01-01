use crate::{
    geometry::{
        outline::{Outline, distance_to_any, points_along},
        polygon::{nearest_on_side, pairs},
    },
    land::parcel::Parcel,
};
use bevy::prelude::*;

pub(super) const SAMPLE_METERS: f32 = 0.25;
const TOLERANCE_METERS: f32 = 0.01;
// why: a detour on the own land is better than digging at the neighbors
const OUTSIDE_COST: f32 = 10.0;

pub(super) struct Obstacles<'a> {
    pub(super) walls: &'a [Outline],
    pub(super) parcel: &'a Parcel,
}

struct Stop {
    at: Vec2,
    cost: f32,
    route: Vec<Vec2>,
}

impl Obstacles<'_> {
    pub(super) fn distance_to_walls(&self, point: Vec2) -> f32 {
        distance_to_any(self.walls, point)
    }

    // why: a pipe leaves the house at a right angle, so that it crosses the strip along the wall on the shortest way
    pub(super) fn route_from_house(
        &self,
        exit: Vec2,
        to: Vec2,
        clearance: f32,
    ) -> Option<Vec<Vec2>> {
        let outside = self.in_front_of(exit, clearance)?;
        let mut route = vec![exit];
        route.extend(self.route(outside, to, clearance)?);
        Some(route)
    }

    fn in_front_of(&self, exit: Vec2, clearance: f32) -> Option<Vec2> {
        let (from, to) = (self.walls.iter().flat_map(Outline::sides))
            .filter(|(from, to)| from != to)
            .min_by(|a, b| {
                let distance = |side: &(Vec2, Vec2)| {
                    exit.distance_squared(nearest_on_side(side.0, side.1, exit))
                };
                distance(a).total_cmp(&distance(b))
            })?;
        let along = (to - from).normalize();
        [along.perp(), -along.perp(), along, -along]
            .map(|away| exit + away * clearance)
            .into_iter()
            .map(|point| (point, self.distance_to_walls(point)))
            .filter(|&(_, distance)| distance >= clearance - TOLERANCE_METERS)
            .reduce(|best, other| {
                if other.1 > best.1 + TOLERANCE_METERS {
                    other
                } else {
                    best
                }
            })
            .map(|(point, _)| point)
    }

    // why: the shortest way around walls only bends at their corners
    pub(super) fn route(&self, from: Vec2, to: Vec2, clearance: f32) -> Option<Vec<Vec2>> {
        let limit = clearance.min(self.distance_to_walls(to)) - TOLERANCE_METERS;
        if limit <= 0.0 {
            return None;
        }
        let mut open: Vec<Stop> = (self.corners(clearance))
            .filter(|&corner| self.distance_to_walls(corner) >= limit)
            .chain([to])
            .map(|at| Stop {
                at,
                cost: f32::INFINITY,
                route: Vec::new(),
            })
            .collect();
        let mut nearest = Stop {
            at: from,
            cost: 0.0,
            route: vec![from],
        };
        while nearest.cost.is_finite() {
            if nearest.at == to {
                return Some(nearest.route);
            }
            for stop in &mut open {
                // why: measuring a way is slow, so ways that cannot be shorter are left out
                if nearest.cost + nearest.at.distance(stop.at) < stop.cost
                    && let Some(way) = self.cost(nearest.at, stop.at, limit)
                    && nearest.cost + way < stop.cost
                {
                    stop.cost = nearest.cost + way;
                    stop.route.clone_from(&nearest.route);
                    stop.route.push(stop.at);
                }
            }
            let (next, _) = (open.iter().enumerate())
                .min_by(|(_, stop), (_, other)| stop.cost.total_cmp(&other.cost))?;
            nearest = open.swap_remove(next);
        }
        None
    }

    fn corners(&self, clearance: f32) -> impl Iterator<Item = Vec2> {
        self.walls.iter().flat_map(move |wall| {
            let points = wall.points();
            let before = points.iter().cycle().skip(points.len().saturating_sub(1));
            let after = points.iter().cycle().skip(1);
            (points.iter().zip(before).zip(after)).map(move |((&corner, &before), &after)| {
                let away =
                    (corner - before).normalize_or_zero() + (corner - after).normalize_or_zero();
                corner + away * clearance
            })
        })
    }

    fn cost(&self, from: Vec2, to: Vec2, limit: f32) -> Option<f32> {
        let mut outside = 0.0;
        for point in points_along(from, to, SAMPLE_METERS) {
            if self.distance_to_walls(point) < limit - TOLERANCE_METERS {
                return None;
            }
            if !self.parcel.contains(point) {
                outside += SAMPLE_METERS;
            }
        }
        Some(from.distance(to) + outside * OUTSIDE_COST)
    }

    // why: a connection lies on the boundary itself, where a point counts as outside by chance
    pub(super) fn leaves_parcel(&self, route: &[Vec2]) -> bool {
        const EDGE_METERS: f32 = 0.3;
        samples(route).any(|point| {
            !self.parcel.contains(point) && self.parcel.distance_to(point) > EDGE_METERS
        })
    }
}

pub(super) fn samples(route: &[Vec2]) -> impl Iterator<Item = Vec2> {
    pairs(route).flat_map(|(from, to)| points_along(from, to, SAMPLE_METERS))
}

pub(super) fn length(route: &[Vec2]) -> f32 {
    pairs(route).map(|(from, to)| from.distance(to)).sum()
}

pub(super) fn distance_to(route: &[Vec2], point: Vec2) -> f32 {
    pairs(route)
        .map(|(from, to)| point.distance(nearest_on_side(from, to, point)))
        .fold(f32::INFINITY, f32::min)
}

pub(super) fn crossings(route: &[Vec2], other: &[Vec2]) -> usize {
    (pairs(route).flat_map(|side| pairs(other).map(move |other| (side, other))))
        .filter(|&((a, b), (c, d))| {
            let side = |from: Vec2, to: Vec2, point: Vec2| (to - from).perp_dot(point - from) > 0.0;
            side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::outline::rectangle;

    fn parcel() -> Parcel {
        Parcel::try_from(vec![
            rectangle(Vec2::splat(-20.0), Vec2::splat(20.0))
                .points()
                .to_vec(),
        ])
        .unwrap()
    }

    fn walls() -> Vec<Outline> {
        vec![
            rectangle(Vec2::new(-5.0, -5.0), Vec2::new(5.0, -4.7)),
            rectangle(Vec2::new(-5.0, 4.7), Vec2::new(5.0, 5.0)),
            rectangle(Vec2::new(-5.0, -5.0), Vec2::new(-4.7, 5.0)),
            rectangle(Vec2::new(4.7, -5.0), Vec2::new(5.0, 5.0)),
        ]
    }

    #[test]
    fn a_pipe_goes_around_the_house_and_never_under_it() {
        let (walls, parcel) = (walls(), parcel());
        let obstacles = Obstacles {
            walls: &walls,
            parcel: &parcel,
        };
        let exit = Vec2::new(5.0, 1.0);
        let route = (obstacles.route_from_house(exit, Vec2::new(-20.0, 0.0), 3.0)).unwrap();
        assert!(route[1].abs_diff_eq(Vec2::new(8.0, 1.0), 1e-3), "{route:?}");
        let house = rectangle(Vec2::splat(-5.0), Vec2::splat(5.0));
        for point in samples(&route[1..]) {
            assert!(!house.contains(point) && house.distance_to(point) > 2.9);
        }
        let shortest = 3.0 + 7.0 + 16.0 + 12.0_f32.hypot(8.0);
        assert!((length(&route) - shortest).abs() < 0.1, "{route:?}");
        assert!(!obstacles.leaves_parcel(&route));
    }

    #[test]
    fn there_is_no_way_to_a_point_inside_a_wall() {
        let (walls, parcel) = (walls(), parcel());
        let obstacles = Obstacles {
            walls: &walls,
            parcel: &parcel,
        };
        let inside = Vec2::new(-4.9, 0.0);
        assert!(
            obstacles
                .route_from_house(Vec2::X * 5.0, inside, 3.0)
                .is_none()
        );
    }

    #[test]
    fn crossings_are_counted_once() {
        let east = [Vec2::ZERO, Vec2::X * 10.0];
        let south = [
            Vec2::new(4.0, -3.0),
            Vec2::new(4.0, 3.0),
            Vec2::new(9.0, 3.0),
        ];
        assert_eq!(crossings(&east, &south), 1);
        assert_eq!(crossings(&east, &[Vec2::Y, Vec2::new(10.0, 1.0)]), 0);
    }
}
