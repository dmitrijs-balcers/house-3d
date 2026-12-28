use crate::house::{House, HouseRoot};
use bevy::prelude::*;
use serde::Deserialize;

const WALL_COLOR: Color = Color::srgb(0.9, 0.87, 0.8);

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wall {
    start: Vec2,
    end: Vec2,
    thickness: f32,
    height: f32,
}

impl Wall {
    pub(crate) fn footprint(&self) -> [Vec2; 4] {
        let to_face = (self.end - self.start).normalize_or_zero().perp() * self.thickness / 2.0;
        [
            self.start + to_face,
            self.end + to_face,
            self.end - to_face,
            self.start - to_face,
        ]
    }

    fn size(&self) -> Vec3 {
        Vec3::new(self.start.distance(self.end), self.height, self.thickness)
    }

    fn transform(&self) -> Transform {
        let middle = self.start.midpoint(self.end);
        // why: plan y becomes world z, which reverses the direction of a turn around Y
        let turn = -(self.end - self.start).to_angle();
        Transform::from_xyz(middle.x, self.height / 2.0, middle.y)
            .with_rotation(Quat::from_rotation_y(turn))
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_walls);
}

fn spawn_walls(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(WALL_COLOR);
    for wall in &house.walls {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::from_size(wall.size()))),
            MeshMaterial3d(material.clone()),
            wall.transform(),
            ChildOf(root.entity),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE_METERS: f32 = 1e-4;

    fn wall(start: Vec2, end: Vec2) -> Wall {
        Wall {
            start,
            end,
            thickness: 0.2,
            height: 2.7,
        }
    }

    fn assert_mesh_spans_start_to_end(wall: Wall) {
        let half_length = Vec3::X * wall.size().x / 2.0;
        let bottom = Vec3::NEG_Y * wall.size().y / 2.0;
        for (local_end, plan) in [(-half_length, wall.start), (half_length, wall.end)] {
            let world = wall.transform().transform_point(local_end + bottom);
            let expected = Vec3::new(plan.x, 0.0, plan.y);
            assert!(
                world.abs_diff_eq(expected, TOLERANCE_METERS),
                "{wall:?}: {world} is not {expected}"
            );
        }
    }

    #[test]
    fn size_is_length_height_thickness() {
        let size = wall(Vec2::new(1.0, 2.0), Vec2::new(4.0, 6.0)).size();
        assert!(size.abs_diff_eq(Vec3::new(5.0, 2.7, 0.2), TOLERANCE_METERS));
    }

    #[test]
    fn center_is_the_middle_point_at_half_height() {
        let center = wall(Vec2::new(1.0, 2.0), Vec2::new(4.0, 6.0))
            .transform()
            .translation;
        assert!(center.abs_diff_eq(Vec3::new(2.5, 1.35, 4.0), TOLERANCE_METERS));
    }

    #[test]
    fn mesh_spans_start_to_end_in_any_direction() {
        let start = Vec2::new(1.0, 2.0);
        for direction in [
            Vec2::X,
            Vec2::Y,
            Vec2::NEG_X,
            Vec2::NEG_Y,
            Vec2::new(3.0, 4.0),
            Vec2::new(-3.0, 1.0),
        ] {
            assert_mesh_spans_start_to_end(wall(start, start + direction));
        }
    }

    #[test]
    fn diagonal_footprint_matches_the_mesh_corners() {
        let wall = wall(Vec2::new(1.0, 2.0), Vec2::new(4.0, 6.0));
        let expected = [
            Vec2::new(0.92, 2.06),
            Vec2::new(3.92, 6.06),
            Vec2::new(4.08, 5.94),
            Vec2::new(1.08, 1.94),
        ];
        let half = wall.size() / 2.0;
        let mesh_corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, z)| {
            wall.transform()
                .transform_point(half * Vec3::new(x, 0.0, z))
                .xz()
        });
        for ((corner, expected), mesh_corner) in
            wall.footprint().into_iter().zip(expected).zip(mesh_corners)
        {
            assert!(corner.abs_diff_eq(expected, TOLERANCE_METERS));
            assert!(corner.abs_diff_eq(mesh_corner, TOLERANCE_METERS));
        }
    }
}
