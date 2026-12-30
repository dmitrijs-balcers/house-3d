#[cfg(feature = "hotpatching")]
mod code_reload;
mod geometry;
mod house;
mod hud;
mod inspect;
mod installations;
mod land;
mod panel;
mod plan;
mod save;
mod sky;
mod surfaces;
mod ui;
mod view;

use bevy::{ecs::error, prelude::*, winit::WinitSettings};

fn main() -> AppExit {
    App::new()
        // why: Bevy closes the app by default when a system returns an error
        .set_error_handler(error::error)
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "House 3D".into(),
                ..default()
            }),
            ..default()
        }))
        // why: redrawing only on input keeps an idle window near zero CPU and GPU use
        .insert_resource(WinitSettings::desktop_app())
        .add_plugins((
            surfaces::plugin,
            view::plugin,
            house::plugin,
            plan::plugin,
            installations::plugin,
            ui::plugin,
            hud::plugin,
            panel::plugin,
            inspect::plugin,
            land::plugin,
            sky::plugin,
            #[cfg(feature = "hotpatching")]
            code_reload::plugin,
        ))
        .run()
}
