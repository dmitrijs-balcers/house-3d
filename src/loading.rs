use bevy::{prelude::*, window::RequestRedraw};

const FRAMES_AFTER_LOADING: u8 = 5;

pub fn plugin(app: &mut App) {
    app.add_systems(Update, redraw_while_loading);
}

// why: the app sleeps until input arrives, so finished textures and models would stay unseen
fn redraw_while_loading(
    assets: Res<AssetServer>,
    materials: Res<Assets<StandardMaterial>>,
    models: Query<&WorldAssetRoot>,
    mut frames_left: Local<u8>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let mut textures = materials
        .iter()
        .filter_map(|(_, material)| material.base_color_texture.as_ref());
    let is_loading = textures.any(|texture| assets.load_state(texture).is_loading())
        || models.iter().any(|model| {
            assets
                .recursive_dependency_load_state(&model.0)
                .is_loading()
        });
    *frames_left = if is_loading {
        FRAMES_AFTER_LOADING
    } else {
        frames_left.saturating_sub(1)
    };
    if *frames_left > 0 {
        redraw.write(RequestRedraw);
    }
}
