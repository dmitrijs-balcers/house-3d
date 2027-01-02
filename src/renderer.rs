use bevy::{
    prelude::*,
    render::{
        RenderPlugin,
        settings::{RenderCreation, WgpuFeatures, WgpuSettings},
    },
};

pub(crate) fn plugin() -> RenderPlugin {
    RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
            // why: with it Bevy 0.20.1 draws indirectly, which leaves stray triangles and locks up the GPU of a Mac
            disabled_features: Some(WgpuFeatures::INDIRECT_FIRST_INSTANCE),
            ..default()
        })),
        ..default()
    }
}
