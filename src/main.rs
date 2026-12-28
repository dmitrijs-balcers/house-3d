mod camera;
#[cfg(feature = "hotpatching")]
mod code_reload;
mod fixture;
mod house;
mod hud;
mod opening;
mod outline;
mod plan;
mod post;
mod roof;
mod room;
mod scene;
mod slab;
mod wall;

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
        // why: redrawing only on input keeps an idle window near zero CPU and GPU use
        .insert_resource(WinitSettings::desktop_app())
        .add_plugins((
            camera::plugin,
            scene::plugin,
            house::plugin,
            wall::plugin,
            opening::plugin,
            slab::plugin,
            room::plugin,
            plan::plugin,
            roof::plugin,
            post::plugin,
            fixture::plugin,
            hud::plugin,
            #[cfg(feature = "hotpatching")]
            code_reload::plugin,
        ))
        .run()
}
