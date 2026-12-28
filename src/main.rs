//! House planner. World units are meters, Y is up, the floor lies on the XZ plane.

mod camera;
mod scene;

use bevy::{prelude::*, winit::WinitSettings};

fn main() -> AppExit {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "House 3D".into(),
                ..default()
            }),
            ..default()
        }))
        // Redraw on input only, so an idle window uses almost no CPU or GPU.
        .insert_resource(WinitSettings::desktop_app())
        .add_plugins((camera::plugin, scene::plugin))
        .run()
}
