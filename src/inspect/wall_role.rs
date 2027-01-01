use crate::{
    house::{roof::Roofs, wall::WallRole},
    view::camera::View,
};
use bevy::{input::common_conditions::input_just_pressed, prelude::*};

const WALL_TYPES_KEY: KeyCode = KeyCode::KeyW;

impl WallRole {
    pub(crate) const ALL: [Self; 4] = [
        Self::Exterior,
        Self::LoadBearing,
        Self::Partition,
        Self::Outdoor,
    ];

    // why: from the Okabe-Ito palette, which stays distinct for color-blind people
    pub(crate) fn color(self) -> Color {
        match self {
            Self::Exterior => Color::srgb_u8(0, 114, 178),
            Self::LoadBearing => Color::srgb_u8(213, 94, 0),
            Self::Partition => Color::srgb_u8(240, 228, 66),
            Self::Outdoor => Color::srgb_u8(204, 121, 167),
        }
    }
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum WallTypes {
    #[default]
    Hidden,
    Shown,
}

impl WallTypes {
    pub(crate) fn toggle(&mut self, roofs: &mut ResMut<Roofs>) {
        *self = match self {
            Self::Hidden => Self::Shown,
            Self::Shown => Self::Hidden,
        };
        if *self == Self::Shown {
            // why: roofs cover the interior walls
            roofs.set_if_neq(Roofs::Hidden);
        }
    }

    pub(crate) fn are_visible_in(self, view: View) -> bool {
        self == Self::Shown && view == View::Orbit
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<WallTypes>().add_systems(
        Update,
        toggle_wall_types
            .run_if(input_just_pressed(WALL_TYPES_KEY).and_then(resource_equals(View::Orbit))),
    );
}

fn toggle_wall_types(mut wall_types: ResMut<WallTypes>, mut roofs: ResMut<Roofs>) {
    wall_types.toggle(&mut roofs);
}
