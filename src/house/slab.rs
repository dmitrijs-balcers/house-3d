use crate::{
    geometry::outline::Outline,
    house::{
        House, HouseRoot,
        layer::{self, LayerEntry, Material, MaterialLayer},
        paintable::Paintable,
        panel::Panel,
        price::Euros,
    },
    surfaces::surface::{Surface, Surfaces},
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
    // why: only for a slab without layers, which give the thickness otherwise
    thickness: Option<f32>,
    surface: Surface,
    #[serde(rename = "type")]
    type_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SlabType {
    name: Option<String>,
    // why: from top to bottom, down to the ground works
    layers: Vec<LayerEntry>,
    edge_meter: Option<Euros>,
}

#[derive(Debug, Clone)]
pub(crate) struct Slab {
    pub(crate) name: String,
    pub(crate) outline: Outline,
    pub(crate) top: f32,
    pub(crate) thickness: f32,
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
        if !self.top.is_finite() {
            return Err("a slab has no height".into());
        }
        let slab_type = self
            .type_name
            .map(|name| {
                types
                    .get(&name)
                    .ok_or_else(|| format!("a slab has unknown type \"{name}\""))
            })
            .transpose()?;
        let layers = slab_type.map_or(&[][..], |slab_type| &slab_type.layers);
        let layers = layer::resolve_stack("a slab", layers, materials)?;
        Ok(Slab {
            name: slab_type
                .and_then(|slab_type| slab_type.name.clone())
                .unwrap_or_else(|| "Slab".into()),
            outline: self.outline,
            top: self.top,
            thickness: layer::stack_thickness("a slab", &layers, self.thickness)?,
            surface: self.surface,
            layers,
            edge_meter: slab_type.and_then(|slab_type| slab_type.edge_meter),
        })
    }
}

impl Slab {
    pub(crate) fn heating_pipe_depth(&self) -> Option<f32> {
        layer::heating_pipe_depth(&self.layers)
    }

    // why: pipes that fall towards the sewer do not fit into the concrete, but can lie in the insulation and the ground below
    pub(crate) fn concrete_bottom(&self) -> f32 {
        let concrete = if self.layers.is_empty() {
            self.thickness
        } else {
            layer::thickness_above_insulation(&self.layers)
        };
        self.top - concrete
    }

    pub(crate) fn panel(&self) -> Panel {
        let sides = [&self.outline, &self.outline.transposed()]
            .map(|outline| outline.widest_strip().map_or(0.0, |strip| strip.width()));
        let steps_along = if sides.first() >= sides.last() {
            Vec2::X
        } else {
            Vec2::Y
        };
        Panel {
            outlines: vec![self.outline.clone()],
            frame: Transform::from_xyz(0.0, self.top, 0.0),
            below: Vec3::NEG_Y,
            steps_along,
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
    surfaces: Res<Surfaces>,
) -> Result {
    for (number, slab) in house.slabs.iter().enumerate() {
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

#[cfg(test)]
mod tests {
    use crate::house;

    fn thickness(fields: &str) -> Result<f32, String> {
        house::parse(&format!(
            r#"House(
                name: "Test",
                materials: {{ "sand": Material(name: "Sand", fill: Board(2)) }},
                slab_types: {{ "base": SlabType(layers: [
                    Layer(material: "sand", thickness: 0.2),
                    Layer(material: "sand", thickness: 0.4),
                ]) }},
                walls: [],
                slabs: [Slab(outline: [(0, 0), (5, 0), (5, 2)], surface: Concrete, {fields})],
            )"#
        ))
        .map(|house| house.slabs[0].thickness)
        .map_err(|error| error.to_string())
    }

    #[test]
    fn layers_give_the_thickness_and_a_slab_without_them_needs_one() {
        assert!((thickness("type: \"base\"").unwrap() - 0.6).abs() < 1e-5);
        assert_eq!(thickness("thickness: 0.3"), Ok(0.3));
        for wrong in ["", "thickness: 0", "thickness: -1", "thickness: NaN"] {
            assert!(thickness(wrong).unwrap_err().contains("thickness"));
        }
    }
}
