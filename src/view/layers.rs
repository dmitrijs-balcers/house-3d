use bevy::{camera::visibility::RenderLayers, prelude::*};

pub(crate) const DRAWING_LAYER: RenderLayers = RenderLayers::layer(1);
pub(crate) const NOTES_LAYER: RenderLayers = RenderLayers::layer(2);
// why: dark notes around the plan cannot be read on grass
pub(crate) const LAWN_LAYER: RenderLayers = RenderLayers::layer(3);
// why: the sun sees this layer and no camera does, so it holds simple shapes that only cast shadows
pub(crate) const SHADOW_LAYER: RenderLayers = RenderLayers::layer(4);
pub(crate) const ELEVATION_LAYER: RenderLayers = RenderLayers::layer(5);

pub(crate) const IN_FRONT_OF_EVERYTHING: f32 = -1.0;

// why: everything around the house, which hides while the layers of a slab are open
#[derive(Component, Default)]
#[require(Visibility)]
pub(crate) struct Scenery;
