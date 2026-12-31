mod frame_chart;
mod panel;
mod scene;
mod timing;

use bevy::{input::common_conditions::input_just_pressed, prelude::*};

const DEBUG_KEY: KeyCode = KeyCode::KeyM;

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DebugInfo {
    #[default]
    Hidden,
    Shown,
}

impl DebugInfo {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Hidden => Self::Shown,
            Self::Shown => Self::Hidden,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<DebugInfo>()
        .add_plugins((timing::plugin, scene::plugin, panel::plugin))
        .add_systems(Update, toggle.run_if(input_just_pressed(DEBUG_KEY)));
}

fn toggle(mut debug_info: ResMut<DebugInfo>) {
    *debug_info = debug_info.toggled();
}
