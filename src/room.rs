use crate::{
    house::{House, HouseRoot},
    outline::Outline,
};
use bevy::prelude::*;
use serde::Deserialize;

const FLOOR_COLOR: Color = Color::srgb(0.78, 0.66, 0.5);
// why: a floor level with the slab below it would flicker
const FLOOR_HEIGHT_METERS: f32 = 0.005;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Room {
    pub(crate) name: String,
    pub(crate) outline: Outline,
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_floors);
}

fn spawn_floors(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(FLOOR_COLOR);
    for room in &house.rooms {
        if let Err(problem) = room.outline.check() {
            warn!("Skipping room {}: {problem:?}", room.name);
            continue;
        }
        info!("{}: {:.1} m²", room.name, room.outline.area());
        commands.spawn((
            Mesh3d(meshes.add(room.outline.surface_mesh())),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(0.0, FLOOR_HEIGHT_METERS, 0.0),
            ChildOf(root.entity),
        ));
    }
}
