pub(crate) mod build_up;
mod costs;
pub(crate) mod cutaway;
mod dress;
mod exposure;
mod hover;
mod measure;
mod picker;
pub(crate) mod reveal;
pub(crate) mod selection;
mod wall_legend;
pub(crate) mod wall_role;

use crate::ui::widget;
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        wall_role::plugin,
        dress::plugin,
        wall_legend::plugin,
        selection::plugin,
        hover::plugin,
        reveal::plugin,
        costs::plugin,
        picker::plugin,
        measure::plugin,
        build_up::plugin,
        cutaway::plugin,
    ));
}

fn section_title(name: &str) -> impl Bundle {
    (
        Node {
            margin: UiRect::top(px(12)).with_bottom(px(4)),
            flex_shrink: 0.0,
            ..default()
        },
        children![widget::label(name)],
    )
}
