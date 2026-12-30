use crate::{
    geometry::outline::Outline,
    house::{House, HouseRoot, paintable::Paintable},
    surfaces::surface::{Surface, Surfaces},
};
use bevy::prelude::*;
use serde::Deserialize;

pub(crate) const CEILING_METERS: f32 = 2.7;
// why: a floor level with the slab below it would flicker
const FLOOR_HEIGHT_METERS: f32 = 0.005;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Room {
    pub(crate) name: String,
    pub(crate) outline: Outline,
    #[serde(default = "usual_floor")]
    pub(crate) floor: Surface,
}

fn usual_floor() -> Surface {
    Surface::OakFloor
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_floors);
}

fn spawn_floors(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    surfaces: Res<Surfaces>,
) -> Result {
    for (number, room) in house.rooms.iter().enumerate() {
        info!("{}: {:.1} m²", room.name, room.outline.area());
        commands.spawn((
            Paintable::Floor(number),
            Mesh3d(meshes.add(room.floor.wrap(room.outline.surface_mesh())?)),
            surfaces.material(room.floor),
            Transform::from_xyz(0.0, FLOOR_HEIGHT_METERS, 0.0),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}
