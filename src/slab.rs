use crate::{
    house::{House, HouseRoot},
    outline::Outline,
};
use bevy::prelude::*;
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Slab {
    pub(crate) outline: Outline,
    #[serde(default)]
    top: f32,
    thickness: f32,
    material: SlabMaterial,
}

#[derive(Deserialize, Debug, Clone, Copy)]
enum SlabMaterial {
    Wood,
    Concrete,
    Stone,
}

impl SlabMaterial {
    fn color(self) -> Color {
        match self {
            Self::Wood => Color::srgb(0.62, 0.47, 0.33),
            Self::Concrete => Color::srgb(0.68, 0.68, 0.67),
            Self::Stone => Color::srgb(0.5, 0.49, 0.47),
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_slabs);
}

fn spawn_slabs(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (number, slab) in (1..).zip(&house.slabs) {
        if let Err(problem) = slab.outline.check() {
            warn!("Skipping slab {number} ({:?}): {problem:?}", slab.material);
            continue;
        }
        commands.spawn((
            Mesh3d(meshes.add(slab.outline.solid_mesh_below(slab.thickness))),
            MeshMaterial3d(materials.add(slab.material.color())),
            Transform::from_xyz(0.0, slab.top, 0.0),
            ChildOf(root.entity),
        ));
    }
}
