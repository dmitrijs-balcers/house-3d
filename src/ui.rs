pub(crate) mod collapsible;
pub(crate) mod details;
pub(crate) mod icon;
pub(crate) mod link;
pub(crate) mod popover;
pub(crate) mod tabs;
pub(crate) mod tooltip;
pub(crate) mod widget;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        widget::plugin,
        icon::plugin,
        link::plugin,
        popover::plugin,
        tooltip::plugin,
        collapsible::plugin,
    ));
}
