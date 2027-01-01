pub(crate) mod camera;
pub(crate) mod layers;
pub(crate) mod orbit;
pub(crate) mod shading;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((camera::plugin, shading::plugin));
}
