use crate::outline::Outline;
use bevy::prelude::*;
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Placement {
    pub(crate) at: Vec2,
    // why: in degrees clockwise on the plan, where 0 puts the back towards the top of the drawing
    rotation: f32,
}

impl Placement {
    pub(crate) fn transform(&self, height: f32) -> Transform {
        on_plan(self.at, height, self.rotation.to_radians())
    }

    pub(crate) fn footprint(&self, size: Vec2) -> Outline {
        footprint(self.transform(0.0), size)
    }
}

pub(crate) fn footprint(middle: Transform, size: Vec2) -> Outline {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, z)| {
        let corner = Vec3::new(x * size.x, 0.0, z * size.y) / 2.0;
        middle.transform_point(corner).xz()
    });
    Outline::new(corners.to_vec())
}

pub(crate) fn on_plan(at: Vec2, height: f32, clockwise_radians: f32) -> Transform {
    // why: plan y becomes world z, which reverses the direction of a turn around Y
    Transform::from_xyz(at.x, height, at.y).with_rotation(Quat::from_rotation_y(-clockwise_radians))
}
