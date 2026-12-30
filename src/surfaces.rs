pub(crate) mod loading;
pub(crate) mod mipmap;
pub(crate) mod surface;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((surface::plugin, mipmap::plugin, loading::plugin));
}
