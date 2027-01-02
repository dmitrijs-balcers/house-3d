pub(crate) mod bodies;
pub(crate) mod clock;
pub(crate) mod clock_bar;
pub(crate) mod clock_menu;
pub(crate) mod clock_text;
pub(crate) mod compass;
pub(crate) mod daylight;
mod indoors;
pub(crate) mod lamps;
pub(crate) mod orbits;
pub(crate) mod playback;
mod shadows;

pub(crate) use shadows::MOST_SHADOW_CASCADES;

use crate::{
    geometry::projection::{Degrees, to_degrees},
    land::{Land, LandSystems, site::HousePlace},
    sky::{clock::Clock, orbits::Horizon},
    ui::widget,
    view::camera::CameraSystems,
};
use bevy::{camera::visibility::VisibilitySystems, math::DVec2, prelude::*, ui::UiSystems};

const RIGA: Degrees = Degrees {
    latitude: 56.95,
    longitude: 24.11,
};

// why: the sun is as wide as this, so its last edge sets here
const SUN_GONE_DEGREES: f32 = -0.5;

// why: directions in the 3D view, where the house stands still and the land turns under it
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sky {
    pub(crate) sun: Vec3,
    pub(crate) moon: Vec3,
    pub(crate) north: Vec3,
}

impl Sky {
    fn above(horizon: Horizon, land_to_view: Quat) -> Self {
        Self {
            sun: land_to_view * horizon.sun,
            moon: land_to_view * horizon.moon,
            north: land_to_view * Vec3::NEG_Z,
        }
    }

    pub(crate) fn sun_height_degrees(&self) -> f32 {
        height_degrees(self.sun)
    }

    fn is_dark(&self) -> bool {
        self.sun_height_degrees() < SUN_GONE_DEGREES
    }

    fn lit_part_of_moon(&self) -> f32 {
        (1.0 - self.sun.dot(self.moon)) / 2.0
    }

    fn degrees_from_north(&self, direction: Vec3) -> f32 {
        clockwise_radians(self.north, direction)
            .to_degrees()
            .rem_euclid(360.0)
    }
}

fn height_degrees(direction: Vec3) -> f32 {
    direction.y.clamp(-1.0, 1.0).asin().to_degrees()
}

// why: seen from above, where x points to the right and z points down
fn clockwise_radians(from: Vec3, to: Vec3) -> f32 {
    from.xz().angle_to(to.xz())
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct SkySystems;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Turn;

pub fn plugin(app: &mut App) {
    app.insert_resource(Clock::start())
        .insert_resource(Sky::above(
            Horizon::at(RIGA, Clock::start().days_since_2000()),
            Quat::IDENTITY,
        ))
        .configure_sets(
            PostUpdate,
            SkySystems
                .after(Turn)
                .after(CameraSystems::Place)
                .before(widget::Style)
                .before(UiSystems::Prepare)
                .before(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        )
        .add_systems(PostUpdate, turn.in_set(Turn).after(LandSystems::Drape))
        .add_plugins((
            bodies::plugin,
            clock_bar::plugin,
            clock_menu::plugin,
            clock_text::plugin,
            compass::plugin,
            daylight::plugin,
            indoors::plugin,
            lamps::plugin,
            playback::plugin,
            shadows::plugin,
        ));
}

fn turn(
    clock: Res<Clock>,
    land: Option<Res<Land>>,
    place: Option<Res<HousePlace>>,
    mut sky: ResMut<Sky>,
) {
    let observer = land.map_or(RIGA, |land| {
        let (easting, northing) = land.survey.origin;
        to_degrees(DVec2::new(easting, northing))
    });
    let land_to_view = place.map_or(Quat::IDENTITY, |place| place.to_house().rotation);
    let horizon = Horizon::at(observer, clock.days_since_2000());
    sky.set_if_neq(Sky::above(horizon, land_to_view));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degrees_run_clockwise_from_north_on_a_turned_land() {
        let horizon = Horizon {
            sun: Vec3::X,
            moon: Vec3::NEG_X,
        };
        for turn in [0.0, 1.0, -2.5] {
            let sky = Sky::above(horizon, Quat::from_rotation_y(turn));
            assert!((sky.degrees_from_north(sky.sun) - 90.0).abs() < 1e-3);
            assert!((sky.degrees_from_north(sky.moon) - 270.0).abs() < 1e-3);
        }
    }
}
