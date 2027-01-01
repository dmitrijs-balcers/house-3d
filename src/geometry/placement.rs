use crate::geometry::outline::Outline;
use bevy::prelude::*;
use serde::Deserialize;

// why: a typing mistake in a house file must not lead to endless pipes and a search that never ends
const FARTHEST_METERS: f32 = 200.0;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(try_from = "PlacementEntry")]
pub(crate) struct Placement {
    pub(crate) at: Vec2,
    rotation: f32,
}

#[derive(Deserialize)]
#[serde(rename = "Placement", deny_unknown_fields)]
struct PlacementEntry {
    at: Vec2,
    // why: in degrees clockwise on the plan, where 0 puts the back towards the top of the drawing
    rotation: f32,
}

impl TryFrom<PlacementEntry> for Placement {
    type Error = String;

    fn try_from(entry: PlacementEntry) -> Result<Self, String> {
        check_place(entry.at.extend(0.0))?;
        if !entry.rotation.is_finite() {
            return Err("the rotation is not a number".into());
        }
        Ok(Self {
            at: entry.at,
            rotation: entry.rotation,
        })
    }
}

// why: a house file gives plan x, plan y and height, while height is y in the world
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(try_from = "Vec3")]
pub(crate) struct Spot(pub(crate) Vec3);

impl TryFrom<Vec3> for Spot {
    type Error = String;

    fn try_from(place: Vec3) -> Result<Self, String> {
        check_place(place)?;
        Ok(Self(place.xzy()))
    }
}

pub(crate) fn check_place(place: Vec3) -> Result<(), String> {
    if place.is_finite() && place.abs().max_element() <= FARTHEST_METERS {
        Ok(())
    } else {
        Err(format!("{place} is not a place at the house"))
    }
}

impl Placement {
    pub(crate) fn transform(&self, height: f32) -> Transform {
        on_plan(self.at, height, self.rotation.to_radians())
    }

    pub(crate) fn footprint(&self, size: Vec2) -> Outline {
        footprint(self.transform(0.0), size)
    }
}

pub(crate) fn placed(place: &Transform, point: Vec2) -> Vec2 {
    place.transform_point(at_level(point, 0.0)).xz()
}

pub(crate) fn footprint(middle: Transform, size: Vec2) -> Outline {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, z)| placed(&middle, Vec2::new(x, z) * size / 2.0));
    Outline::new(corners.to_vec())
}

pub(crate) fn at_level(point: Vec2, level: f32) -> Vec3 {
    Vec3::new(point.x, level, point.y)
}

pub(crate) fn on_plan(at: Vec2, height: f32, clockwise_radians: f32) -> Transform {
    // why: plan y becomes world z, which reverses the direction of a turn around Y
    Transform::from_xyz(at.x, height, at.y).with_rotation(Quat::from_rotation_y(-clockwise_radians))
}
