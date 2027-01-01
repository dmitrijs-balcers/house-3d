mod choice;
pub(crate) mod fit;
mod help;
mod project;
mod show_menu;
mod undo;
mod view_tabs;

use crate::ui::widget;
use bevy::prelude::*;

#[derive(Component)]
pub(crate) struct Hud;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        project::plugin,
        view_tabs::plugin,
        show_menu::plugin,
        undo::plugin,
        help::plugin,
        fit::plugin,
    ))
    .add_systems(Startup, spawn);
}

pub(crate) fn spawn(mut commands: Commands) {
    widget::spawn_bar(&mut commands, Hud, widget::top_left(), |bar| {
        bar.spawn(project::project_button());
        bar.spawn(widget::bar_separator());
        bar.spawn(view_tabs::view_tabs());
        bar.spawn(show_menu::show_button());
        bar.spawn(undo::undo_button());
    });
    widget::spawn_bar(&mut commands, Hud, widget::bottom_right(), |bar| {
        bar.spawn(help::help_button());
    });
}
