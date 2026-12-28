use crate::{
    camera::View,
    house::House,
    hud::{self, Hud},
    roof::Roofs,
};
use bevy::{
    ecs::HotPatched,
    prelude::*,
    winit::{UpdateMode, WinitSettings},
};
use std::time::Duration;

const PATCH_CHECK_INTERVAL: Duration = Duration::from_millis(300);

pub fn plugin(app: &mut App) {
    // why: an idle app would not notice new code until the next input
    app.insert_resource(WinitSettings {
        focused_mode: UpdateMode::reactive(PATCH_CHECK_INTERVAL),
        unfocused_mode: UpdateMode::reactive_low_power(PATCH_CHECK_INTERVAL),
    })
    .add_systems(
        PreUpdate,
        (remove_hud, hud::spawn, rebuild_house)
            .chain()
            .run_if(on_message::<HotPatched>.and_then(resource_exists::<House>)),
    );
}

fn remove_hud(
    huds: Query<Entity, With<Hud>>,
    mut commands: Commands,
    mut view: ResMut<View>,
    mut roofs: ResMut<Roofs>,
) {
    for hud in &huds {
        commands.entity(hud).despawn();
    }
    // why: the new HUD shows the current view and switches only after these change
    view.set_changed();
    roofs.set_changed();
}

fn rebuild_house(mut house: ResMut<House>) {
    info!("Code changed, rebuilding the house");
    house.set_changed();
}
