use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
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
        let mut indices = Vec::new();
        let mut direction = Vec3::Y;
        let mut turn = Quat::IDENTITY;
        let steps = path.iter().zip(path.iter().skip(1));
        let directions: Vec<Vec3> = steps.map(|(from, to)| (to - from).normalize()).collect();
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
        let ring = u32::from(self.sides) + 1;
        for (start, _) in (0_u32..)
            .step_by(usize::from(self.sides) + 1)
            .zip(&directions)
        {
            for corner in start..start + ring - 1 {
                let above = corner + ring;
                indices.extend([corner, corner + 1, above, corner + 1, above + 1, above]);
            }
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices))
    }
}

pub(crate) fn length(corners: &[Vec3]) -> f32 {
    corners
        .iter()
        .zip(corners.iter().skip(1))
        .map(|(from, to)| from.distance(*to))
        .sum()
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
