pub(crate) mod details;
pub(crate) mod icon;
pub(crate) mod link;
pub(crate) mod widget;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((widget::plugin, link::plugin));
}
