use crate::geometry::{
    mesh::{grid_triangles, triangle_mesh},
    polygon::pairs,
};
use bevy::prelude::*;
use std::f32::consts::TAU;

const SHORTEST_STEP_METERS: f32 = 1e-4;

pub(crate) struct Tube {
    pub(crate) radius: f32,
    pub(crate) bend: f32,
    pub(crate) sides: u16,
}

impl Tube {
    pub(crate) fn mesh(&self, corners: &[Vec3]) -> Mesh {
        let path = rounded(corners, self.bend);
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut direction = Vec3::Y;
        let mut turn = Quat::IDENTITY;
        let directions: Vec<Vec3> = pairs(&path)
            .map(|(from, to)| (to - from).normalize())
            .collect();
        let befores = directions.first().into_iter().chain(&directions);
        let afters = directions.iter().chain(directions.last());
        for ((point, before), after) in path.iter().zip(befores).zip(afters) {
            let next = (before + after).normalize_or(*after);
            turn = Quat::from_rotation_arc(direction, next) * turn;
            direction = next;
            for side in 0..=self.sides {
                let angle = TAU * f32::from(side) / f32::from(self.sides);
                let outward = turn * Quat::from_rotation_y(angle) * Vec3::X;
                positions.push(point + outward * self.radius);
                normals.push(outward);
            }
        }
        let rings = u32::try_from(path.len()).unwrap_or_default();
        triangle_mesh(positions, grid_triangles(rings, u32::from(self.sides) + 1))
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    }
}

pub(crate) fn length(corners: &[Vec3]) -> f32 {
    pairs(corners).map(|(from, to)| from.distance(to)).sum()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Nearest {
    pub(crate) at: Vec3,
    pub(crate) distance: f32,
}

pub(crate) fn nearest(path: &[Vec3], other: &[Vec3]) -> Option<Nearest> {
    pairs(path)
        .flat_map(|step| pairs(other).map(move |other| nearest_of_steps(step, other)))
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

// why: two straight lines are nearest either where both pass each other or at one of the four ends
fn nearest_of_steps((from, to): (Vec3, Vec3), (start, end): (Vec3, Vec3)) -> Nearest {
    let on_step = |from: Vec3, to: Vec3, point: Vec3| {
        let along = to - from;
        let share = (point - from).dot(along) / along.length_squared();
        // why: a step without a length gives NaN, which max turns into its only point
        from + along * share.clamp(0.0, 1.0).max(0.0)
    };
    let ends = [
        (from, on_step(start, end, from)),
        (to, on_step(start, end, to)),
        (on_step(from, to, start), start),
        (on_step(from, to, end), end),
    ];
    let (along, other) = (to - from, end - start);
    let across = along.cross(other);
    let size = across.length_squared();
    let share = (start - from).cross(other).dot(across) / size;
    let other_share = (start - from).cross(along).dot(across) / size;
    let passing = [share, other_share]
        .into_iter()
        .all(|share| (0.0..=1.0).contains(&share))
        .then(|| (from + along * share, start + other * other_share));
    ends.into_iter()
        .chain(passing)
        .map(|(at, other)| Nearest {
            at,
            distance: at.distance(other),
        })
        .fold(
            Nearest {
                at: from,
                distance: f32::INFINITY,
            },
            |best, next| {
                if next.distance < best.distance {
                    next
                } else {
                    best
                }
            },
        )
}

pub(crate) fn first_inside(line: [Vec3; 2], low: Vec3, high: Vec3) -> Option<Vec3> {
    inside(line, low, high).map(|[enters, _]| enters)
}

pub(crate) fn inside([from, to]: [Vec3; 2], low: Vec3, high: Vec3) -> Option<[Vec3; 2]> {
    let along = to - from;
    let (mut enters, mut leaves) = (0.0_f32, 1.0_f32);
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        let (start, step) = (from.dot(axis), along.dot(axis));
        let (low, high) = (low.dot(axis), high.dot(axis));
        if step.abs() < f32::EPSILON {
            if start <= low || start >= high {
                return None;
            }
        } else {
            let [one, two] = [low, high].map(|side| (side - start) / step);
            enters = enters.max(one.min(two));
            leaves = leaves.min(one.max(two));
        }
    }
    (enters < leaves).then(|| [enters, leaves].map(|share| from + along * share))
}

#[cfg(test)]
pub(crate) fn sampled(path: &[Vec3]) -> Vec<Vec3> {
    path.windows(2)
        .flat_map(|step| (0_u8..=100).map(|n| step[0].lerp(step[1], f32::from(n) / 100.0)))
        .collect()
}

fn rounded(corners: &[Vec3], bend: f32) -> Vec<Vec3> {
    const STEPS: u8 = 6;
    let mut corners = corners.to_vec();
    corners.dedup_by(|a, b| a.distance(*b) < SHORTEST_STEP_METERS);
    let mut path: Vec<Vec3> = corners.first().copied().into_iter().collect();
    for corner in corners.windows(3) {
        let &[before, tip, after] = corner else {
            continue;
        };
        let reach = bend
            .min(before.distance(tip) * 0.49)
            .min(after.distance(tip) * 0.49);
        let start = tip.move_towards(before, reach);
        let end = tip.move_towards(after, reach);
        path.extend((0..=STEPS).map(|step| {
            let share = f32::from(step) / f32::from(STEPS);
            start.lerp(tip, share).lerp(tip.lerp(end, share), share)
        }));
    }
    path.extend(corners.last());
    path.dedup_by(|a, b| a.distance(*b) < SHORTEST_STEP_METERS);
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_places_of_lines_are_exact() {
        for (other, expected) in [
            ([Vec3::new(5.0, 1.0, -3.0), Vec3::new(5.0, 1.0, 3.0)], 1.0),
            ([Vec3::new(2.0, 0.0, 2.0), Vec3::new(8.0, 0.0, 2.0)], 2.0),
            ([Vec3::new(13.0, 4.0, 0.0), Vec3::new(20.0, 4.0, 0.0)], 5.0),
            ([Vec3::new(5.0, 3.0, 0.0), Vec3::new(5.0, 3.0, 0.0)], 3.0),
        ] {
            let found = nearest(&[Vec3::ZERO, Vec3::X * 10.0], &other).unwrap();
            assert!((found.distance - expected).abs() < 1e-5, "{found:?}");
        }
    }

    #[test]
    fn a_step_enters_a_box_only_when_it_crosses_it() {
        let inside = |from, to| first_inside([from, to], Vec3::ZERO, Vec3::ONE);
        let middle = Vec3::splat(0.5);
        let entered = inside(middle - Vec3::X, middle + Vec3::X).unwrap();
        assert!(entered.distance(Vec3::new(0.0, 0.5, 0.5)) < 1e-5);
        assert_eq!(inside(middle + Vec3::X, middle + Vec3::X * 2.0), None);
        assert_eq!(
            inside(middle + Vec3::Y * 2.0, middle + Vec3::new(9.0, 2.0, 0.0)),
            None
        );
    }

    #[test]
    fn a_line_keeps_only_its_part_in_the_box() {
        let at = |x: f32, y: f32| Vec3::new(x, y, 0.5);
        for (line, expected) in [
            (
                [at(0.2, 0.3), at(0.8, 0.9)],
                Some([at(0.2, 0.3), at(0.8, 0.9)]),
            ),
            (
                [at(0.5, -1.0), at(0.5, 2.0)],
                Some([at(0.5, 0.0), at(0.5, 1.0)]),
            ),
            (
                [at(3.0, 0.5), at(0.5, 0.5)],
                Some([at(1.0, 0.5), at(0.5, 0.5)]),
            ),
            ([at(2.0, 0.0), at(2.0, 1.0)], None),
            ([at(1.2, 0.0), at(3.0, 0.9)], None),
        ] {
            let found = inside(line, Vec3::ZERO, Vec3::ONE);
            let is_same = match (found, expected) {
                (Some(found), Some(expected)) => {
                    (found.into_iter().zip(expected)).all(|(a, b)| a.distance(b) < 1e-5)
                }
                (None, None) => true,
                (Some(_), None) | (None, Some(_)) => false,
            };
            assert!(is_same, "{line:?}: {found:?}");
        }
    }

    #[test]
    fn tube_keeps_its_radius_around_bends_and_faces_outwards() {
        let corners = [Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 1.0, 0.0), Vec3::ONE];
        let tube = Tube {
            radius: 0.02,
            bend: 0.1,
            sides: 12,
        };
        let path = rounded(&corners, tube.bend);
        let mesh = tube.mesh(&corners);
        let read = |attribute| -> Vec<Vec3> {
            let values = mesh.attribute(attribute).unwrap().as_float3().unwrap();
            values.iter().map(|&value| value.into()).collect()
        };
        let positions = read(Mesh::ATTRIBUTE_POSITION);
        let normals = read(Mesh::ATTRIBUTE_NORMAL);
        for position in &positions {
            let distance = path
                .iter()
                .map(|point| point.distance(*position))
                .reduce(f32::min)
                .unwrap();
            assert!((distance - tube.radius).abs() < 1e-3, "{distance}");
        }
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        assert!(indices.len() > 100);
        for triangle in indices.chunks(3) {
            let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(|i| positions[i]);
            assert!((b - a).cross(c - a).dot(normals[triangle[0]]) > 0.0);
        }
    }
}
