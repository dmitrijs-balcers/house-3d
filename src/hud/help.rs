use crate::{
    history::SHORTCUT,
    ui::{
        popover::{Align, Anchor, Side, Trigger, popover},
        widget::{self, muted_text, strong_text},
    },
    view::camera::View,
};
use bevy::{prelude::*, ui::UiSystems, window::RequestRedraw};

const HELP_WIDTH_PIXELS: f32 = 248.0;
const ROW_PADDING_PIXELS: f32 = 8.0;

#[derive(Component)]
struct Help;

pub fn plugin(app: &mut App) {
    app.add_systems(
        // why: after Update, where a key switches the view
        PostUpdate,
        fill_help
            .run_if(resource_changed::<View>.or_eager(any_match_filter::<Added<Help>>))
            .before(widget::Style)
            .before(UiSystems::Prepare),
    );
}

pub(super) fn help_button() -> impl Bundle {
    (
        Anchor,
        Node::default(),
        children![
            (
                Trigger,
                // why: a question mark alone says little to a screen reader
                AccessibleLabel::new("Mouse and keys"),
                widget::bar_button(),
                children![strong_text("?")],
            ),
            (Help, popover(Side::Above, Align::Right, HELP_WIDTH_PIXELS)),
        ],
    )
}

fn inputs(view: View) -> &'static [(&'static str, &'static str)] {
    match view {
        View::Orbit => &[
            ("Pan", "Drag"),
            ("Turn", "Right-drag"),
            ("Zoom", "Scroll or pinch"),
            ("Look closer", "Double-click"),
            ("Whole house", "A"),
            ("One pipe or cable", "Click its row"),
            ("3D or plan", "P"),
            ("Move house: turn", "Q or R"),
            ("Move house: lift", "↑ or ↓"),
            ("Undo", SHORTCUT),
            ("Deselect, leave a tool", "Esc"),
        ],
        View::Plan => &[
            ("Pan", "Drag"),
            ("Zoom", "Scroll or pinch"),
            ("Look closer", "Double-click"),
            ("Whole house", "A"),
            ("One pipe or cable", "Click its row"),
            ("3D or plan", "P"),
            ("Undo", SHORTCUT),
            ("Deselect", "Esc"),
        ],
        View::Wall { .. } => &[
            ("Pan", "Drag"),
            ("Zoom", "Scroll or pinch"),
            ("Look closer", "Double-click"),
            ("Whole wall", "A"),
            ("One pipe or cable", "Click its row"),
            ("Back to 3D", "P"),
            ("Undo", SHORTCUT),
            ("Deselect, back to 3D", "Esc"),
        ],
    }
}

fn fill_help(
    view: Res<View>,
    help: Single<Entity, With<Help>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    commands
        .entity(*help)
        .despawn_children()
        .with_children(|help| {
            for (action, input) in inputs(*view) {
                help.spawn((
                    Node {
                        padding: UiRect::horizontal(px(ROW_PADDING_PIXELS)),
                        ..widget::spread_row()
                    },
                    children![muted_text(action), widget::key_cap(input)],
                ));
            }
        });
    // why: the backgrounds of new keys appear one frame late, and the app sleeps until input arrives
    redraw.write(RequestRedraw);
}
