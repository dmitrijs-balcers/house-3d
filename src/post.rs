use crate::{
    house::{House, HouseRoot},
    roof::matte_anthracite,
};
use bevy::prelude::*;
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Post {
    at: Vec2,
    bottom: f32,
    top: f32,
    size: f32,
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_posts);
}

fn spawn_posts(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(matte_anthracite());
    for post in &house.posts {
        let size = Vec3::new(post.size, post.top - post.bottom, post.size);
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(post.at.x, post.bottom.midpoint(post.top), post.at.y),
            ChildOf(root.entity),
        ));
    }
}
