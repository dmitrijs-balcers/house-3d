use crate::{
    house::{House, HouseRoot},
    outline::Outline,
    surface::{Surface, Surfaces},
};
use bevy::prelude::*;
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Slab {
    pub(crate) outline: Outline,
    #[serde(default)]
    pub(crate) top: f32,
    thickness: f32,
    pub(crate) surface: Surface,
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_slabs);
}

fn spawn_slabs(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    surfaces: Res<Surfaces>,
) -> Result {
    for (number, slab) in (1..).zip(&house.slabs) {
        if let Err(problem) = slab.outline.check() {
            warn!("Skipping slab {number} ({:?}): {problem:?}", slab.surface);
            continue;
        }
        let mesh = slab.outline.solid_mesh_below(slab.thickness);
        commands.spawn((
            Mesh3d(meshes.add(slab.surface.wrap(mesh)?)),
            surfaces.material(slab.surface),
            Transform::from_xyz(0.0, slab.top, 0.0),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}
