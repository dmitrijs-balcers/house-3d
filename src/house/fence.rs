use crate::{
    geometry::{
        outline::{Outline, strip_corners},
        placement::on_plan,
    },
    house::{House, HouseRoot, layer::is_positive},
    surfaces::surface::{Surface, Surfaces},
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
    pub(crate) fn validate(&self) -> Result<(), String> {
        if is_positive(self.length()) && is_positive(self.height) {
            Ok(())
        } else {
            Err(format!(
                "the fence from {} to {} has no size",
                self.start, self.end
            ))
        }
    }

    pub(crate) fn length(&self) -> f32 {
        self.start.distance(self.end)
    }

    pub(crate) fn footprint(&self) -> Outline {
        Outline::new(strip_corners(self.start, self.end, THICKNESS_METERS).to_vec())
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
        let direction = (fence.end - fence.start).to_angle();
        commands.spawn((
            Mesh3d(meshes.add(Surface::Timber.wrap(Cuboid::from_size(size).into())?)),
            surfaces.material(Surface::Timber),
            on_plan(middle, fence.height / 2.0, direction),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}
