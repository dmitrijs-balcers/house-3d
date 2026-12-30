use bevy::{asset::VisitAssetDependencies, prelude::*, window::RequestRedraw};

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
    let is_loading = materials
        .iter()
        .any(|(_, material)| has_loading_texture(material, &assets))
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

// why: Bevy draws nothing with a material until all its textures are loaded, not only the color
fn has_loading_texture(material: &StandardMaterial, assets: &AssetServer) -> bool {
    let mut is_loading = false;
    material.visit_dependencies(&mut |texture| {
        is_loading |= assets.load_state(texture).is_loading();
    });
    is_loading
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redraws_while_any_texture_of_a_material_loads() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), plugin))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .add_message::<RequestRedraw>();
        let normal_map = app.world().resource::<AssetServer>().load("normal.jpg");
        app.world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                normal_map_texture: Some(normal_map),
                ..default()
            });
        app.world_mut()
            .run_system_cached(redraw_while_loading)
            .unwrap();
        assert!(!app.world().resource::<Messages<RequestRedraw>>().is_empty());
    }
}
