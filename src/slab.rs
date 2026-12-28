use crate::{
    build_up::{self, LayerEntry, Material, MaterialLayer},
    house::{House, HouseRoot},
    outline::Outline,
    paintable::Paintable,
    price::Euros,
    surface::{Surface, Surfaces},
};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(rename = "Slab", deny_unknown_fields)]
pub(crate) struct SlabEntry {
    outline: Outline,
    #[serde(default)]
    top: f32,
    thickness: f32,
    surface: Surface,
    #[serde(rename = "type")]
    type_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SlabType {
    // why: from top to bottom, and with the ground works that the drawn slab does not show
    layers: Vec<LayerEntry>,
    edge_meter: Option<Euros>,
}

#[derive(Debug, Clone)]
pub(crate) struct Slab {
    pub(crate) outline: Outline,
    pub(crate) top: f32,
    thickness: f32,
    pub(crate) surface: Surface,
    pub(crate) layers: Vec<MaterialLayer>,
    pub(crate) edge_meter: Option<Euros>,
}

impl SlabEntry {
    pub(crate) fn resolve(
        self,
        types: &HashMap<String, SlabType>,
        materials: &HashMap<String, Material>,
    ) -> Result<Slab, String> {
        let slab_type = self
            .type_name
            .map(|name| {
                types
                    .get(&name)
                    .ok_or_else(|| format!("a slab has unknown type \"{name}\""))
            })
            .transpose()?;
        let layers = slab_type.map_or(&[][..], |slab_type| &slab_type.layers);
        Ok(Slab {
            outline: self.outline,
            top: self.top,
            thickness: self.thickness,
            surface: self.surface,
            layers: build_up::resolve_stack("a slab", layers, materials)?,
            edge_meter: slab_type.and_then(|slab_type| slab_type.edge_meter),
        })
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
    surfaces: Res<Surfaces>,
) -> Result {
    for (number, slab) in house.slabs.iter().enumerate() {
        if let Err(problem) = slab.outline.check() {
            warn!(
                "Skipping slab {} ({:?}): {problem:?}",
                number + 1,
                slab.surface
            );
            continue;
        }
        let mesh = slab.outline.solid_mesh_below(slab.thickness);
        commands.spawn((
            Paintable::Slab(number),
            Mesh3d(meshes.add(slab.surface.wrap(mesh)?)),
            surfaces.material(slab.surface),
            Transform::from_xyz(0.0, slab.top, 0.0),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}
