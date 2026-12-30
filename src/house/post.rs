use crate::{
    geometry::outline::Outline,
    house::{
        House, HouseRoot,
        layer::is_positive,
        paintable::{Finish, Paintable},
    },
    surfaces::surface::Surfaces,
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

impl Post {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.at.is_finite() && is_positive(self.size) && is_positive(self.height()) {
            Ok(())
        } else {
            Err(format!("the post at {} has no size", self.at))
        }
    }

    pub(crate) fn height(&self) -> f32 {
        self.top - self.bottom
    }

    pub(crate) fn footprint(&self) -> Outline {
        let half = self.size / 2.0;
        Outline::new(vec![
            self.at + Vec2::new(-half, -half),
            self.at + Vec2::new(half, -half),
            self.at + Vec2::new(half, half),
            self.at + Vec2::new(-half, half),
        ])
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_posts);
}

fn spawn_posts(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    surfaces: Res<Surfaces>,
) -> Result {
    let surface = house.finishes.posts;
    for post in &house.posts {
        let size = Vec3::new(post.size, post.height(), post.size);
        commands.spawn((
            Paintable::Finish(Finish::Posts),
            Mesh3d(meshes.add(surface.wrap(Cuboid::from_size(size).into())?)),
            surfaces.material(surface),
            Transform::from_xyz(post.at.x, post.bottom.midpoint(post.top), post.at.y),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}
