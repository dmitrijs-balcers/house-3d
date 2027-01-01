use crate::{
    history::{History, SHORTCUT, Undo},
    land::LandSystems,
    ui::widget::{self, shown_if},
};
use bevy::{prelude::*, ui::UiSystems, ui_widgets::Activate, window::RequestRedraw};

#[derive(Component)]
struct UndoButton;

pub fn plugin(app: &mut App) {
    app.add_observer(undo).add_systems(
        PostUpdate,
        show_button
            .run_if(resource_changed::<History>.or_eager(any_match_filter::<Added<UndoButton>>))
            // why: an edit of the land is noted there
            .after(LandSystems::Drape)
            .before(widget::Style)
            .before(UiSystems::Prepare),
    );
}

pub(super) fn undo_button() -> impl Bundle {
    (
        UndoButton,
        widget::bar_button(),
        children![widget::label("Undo"), widget::key_cap(SHORTCUT)],
    )
}

fn undo(activated: On<Activate>, buttons: Query<(), With<UndoButton>>, mut commands: Commands) {
    if buttons.contains(activated.entity) {
        commands.trigger(Undo);
    }
}

fn show_button(
    history: Res<History>,
    mut button: Single<&mut Node, With<UndoButton>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let display = shown_if(!history.is_empty());
    if button.display != display {
        button.display = display;
        // why: the background of its key appears one frame late, and the app sleeps until input arrives
        redraw.write(RequestRedraw);
    }
}
