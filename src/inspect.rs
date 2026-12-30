pub(crate) mod build_up;
pub(crate) mod cutaway;
pub(crate) mod measure;
pub(crate) mod picker;
pub(crate) mod reveal;
pub(crate) mod selection;
pub(crate) mod wall_role;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        wall_role::plugin,
        selection::plugin,
        reveal::plugin,
        picker::plugin,
        measure::plugin,
        build_up::plugin,
        cutaway::plugin,
    ));
}
