mod build_up;
mod camera;
mod circuit;
mod circuit_hover;
#[cfg(feature = "hotpatching")]
mod code_reload;
mod cutaway;
mod details;
mod door;
mod electrics;
mod electrics_card;
mod electrics_model;
mod electrics_plan;
mod equipment;
mod fence;
mod fixture;
mod floor_heating;
mod heat_pump;
mod heat_pump_model;
mod house;
mod hud;
mod layer;
mod link;
mod loading;
mod measure;
mod mipmap;
mod opening;
mod outline;
mod paintable;
mod picker;
mod placement;
mod plan;
mod post;
mod price;
mod reveal;
mod roof;
mod room;
mod rounded;
mod scene;
mod selection;
mod slab;
mod surface;
mod tube;
mod ventilation;
mod ventilation_model;
mod wall;
mod wall_role;
mod widget;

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
            surface::plugin,
            (mipmap::plugin, loading::plugin),
            camera::plugin,
            scene::plugin,
            house::plugin,
            wall::plugin,
            (opening::plugin, door::plugin),
            slab::plugin,
            room::plugin,
            plan::plugin,
            roof::plugin,
            (post::plugin, fence::plugin),
            (
                fixture::plugin,
                heat_pump::plugin,
                floor_heating::plugin,
                ventilation::plugin,
                (
                    electrics::plugin,
                    electrics_card::plugin,
                    electrics_plan::plugin,
                    circuit_hover::plugin,
                ),
            ),
            (
                (widget::plugin, link::plugin),
                (hud::plugin, wall_role::plugin),
                (selection::plugin, reveal::plugin),
                picker::plugin,
                measure::plugin,
                build_up::plugin,
                cutaway::plugin,
            ),
            #[cfg(feature = "hotpatching")]
            code_reload::plugin,
        ))
        .run()
}
