use crate::{
    house::{House, HouseRoot},
    outline::Outline,
    surface::{Surface, Surfaces},
};
use bevy::prelude::*;
use serde::Deserialize;

const THICKNESS_METERS: f32 = 0.05;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fence {
    start: Vec2,
    end: Vec2,
    height: f32,
}

impl Fence {
    pub(crate) fn length(&self) -> f32 {
        self.start.distance(self.end)
    }

    pub(crate) fn footprint(&self) -> Outline {
        let to_face = (self.end - self.start).normalize_or_zero().perp() * THICKNESS_METERS / 2.0;
        Outline::new(vec![
            self.start + to_face,
            self.end + to_face,
            self.end - to_face,
            self.start - to_face,
        ])
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_fences);
}

fn spawn_fences(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    for fence in &house.fences {
        let size = Vec3::new(fence.length(), fence.height, THICKNESS_METERS);
        let middle = fence.start.midpoint(fence.end);
        // why: plan y becomes world z, which reverses the direction of a turn around Y
        let turn = -(fence.end - fence.start).to_angle();
        commands.spawn((
            Mesh3d(meshes.add(Surface::Timber.wrap(Cuboid::from_size(size).into())?)),
            surfaces.material(Surface::Timber),
            Transform::from_xyz(middle.x, fence.height / 2.0, middle.y)
                .with_rotation(Quat::from_rotation_y(turn)),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}
