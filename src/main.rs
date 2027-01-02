#[cfg(feature = "hotpatching")]
mod code_reload;
mod debug_info;
mod drawing;
mod elevation;
mod files;
mod geometry;
mod history;
mod house;
mod hud;
mod inspect;
mod installations;
mod land;
mod panel;
mod plan;
mod renderer;
mod sky;
mod surfaces;
mod ui;
mod view;
#[cfg(feature = "visual-check")]
mod visual_check;

#[cfg(not(feature = "visual-check"))]
use bevy::{asset::AssetMetaCheck, winit::WinitSettings};
use bevy::{ecs::error, prelude::*};

#[cfg(feature = "visual-check")]
fn main() -> std::process::ExitCode {
    visual_check::run()
}

#[cfg(not(feature = "visual-check"))]
fn main() -> AppExit {
    // why: must match the id of the canvas in the web page
    const CANVAS: &str = "#house-3d";

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "House 3D".into(),
                    canvas: Some(CANVAS.into()),
                    fit_canvas_to_parent: true,
                    ..default()
                }),
                ..default()
            })
            .set(renderer::plugin())
            .set(AssetPlugin {
                // why: there are no meta files, and a web server would be asked for each of them
                meta_check: AssetMetaCheck::Never,
                ..default()
            }),
    )
    // why: redrawing only on input keeps an idle window near zero CPU and GPU use
    .insert_resource(WinitSettings::desktop_app());
    add_features(&mut app);
    app.run()
}

fn add_features(app: &mut App) {
    // why: Bevy closes the app by default when a system returns an error
    app.set_error_handler(error::error).add_plugins((
        surfaces::plugin,
        view::plugin,
        house::plugin,
        plan::plugin,
        elevation::plugin,
        installations::plugin,
        ui::plugin,
        hud::plugin,
        debug_info::plugin,
        panel::plugin,
        inspect::plugin,
        land::plugin,
        history::plugin,
        sky::plugin,
        #[cfg(feature = "hotpatching")]
        code_reload::plugin,
    ));
}
