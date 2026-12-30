use crate::{
    inspect::selection::ClickMode,
    land::{
        LandSystems,
        edit::TreeEdits,
        site::{FLOOR_STEP_METERS, HousePlace, Site, TOOLS, TURN_DEGREES},
    },
    ui::{
        tooltip,
        widget::{self, shown_if},
    },
};
use bevy::{prelude::*, ui::UiSystems, ui_widgets::Activate, window::RequestRedraw};

const ABOVE_TOOLBAR_PIXELS: f32 = 62.0;
const HEIGHT_PIXELS: f32 = 40.0;
const FLOOR_WIDTH_PIXELS: f32 = 44.0;
const SPACING_PIXELS: f32 = 8.0;

#[derive(Component)]
struct ToolOptions;

#[derive(Component)]
struct FloorText;

#[derive(Component, Clone, Copy, PartialEq)]
enum Control {
    Turn(f32),
    RaiseFloor(f32),
    FollowGround,
    Undo,
}

pub fn plugin(app: &mut App) {
    app.add_observer(activate).add_systems(
        PostUpdate,
        (
            // why: leaving the 3D view or the land also leaves the tool
            rebuild.run_if(resource_changed::<ClickMode>),
            (
                state_floor.run_if(
                    resource_exists_and_changed::<HousePlace>
                        .or_eager(any_match_filter::<Added<FloorText>>),
                ),
                check_follow_ground.run_if(
                    resource_exists_and_changed::<Site>
                        .or_eager(any_match_filter::<Added<Control>>),
                ),
            )
                .run_if(resource_exists::<HousePlace>),
            show_undo
                .run_if(resource_changed::<TreeEdits>.or_eager(any_match_filter::<Added<Control>>)),
        )
            .chain()
            .after(LandSystems::Drape)
            .before(widget::Style)
            .before(UiSystems::Prepare),
    );
}

fn rebuild(
    mode: Res<ClickMode>,
    previous: Query<Entity, With<ToolOptions>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    widget::clear(&previous, &mut commands, &mut redraw);
    let Some(hint) = TOOLS
        .iter()
        .find(|tool| tool.mode == *mode)
        .and_then(|tool| tool.hint)
    else {
        return;
    };
    let place = Node {
        left: percent(50),
        bottom: px(ABOVE_TOOLBAR_PIXELS),
        height: px(HEIGHT_PIXELS),
        ..default()
    };
    let marker = (ToolOptions, widget::centered());
    widget::spawn_bar(&mut commands, marker, place, |strip| {
        strip.spawn((spaced(), children![widget::muted_text(hint)]));
        match *mode {
            ClickMode::Look | ClickMode::ChooseEntry => {}
            ClickMode::MoveHouse => fill_with_place(strip),
            ClickMode::EditTrees => {
                strip.spawn((
                    Control::Undo,
                    widget::bar_button(),
                    children![widget::label("Undo"), widget::key_cap("Z"),],
                ));
            }
        }
    });
}

fn spaced() -> Node {
    Node {
        margin: UiRect::horizontal(px(SPACING_PIXELS)),
        ..default()
    }
}

fn fill_with_place(strip: &mut ChildSpawnerCommands) {
    strip.spawn(widget::bar_separator());
    strip.spawn((spaced(), children![widget::label("Turn")]));
    strip.spawn(widget::button_group()).with_children(|group| {
        spawn_button(group, Control::Turn(-TURN_DEGREES), "−5°", "Turn left", "Q");
        spawn_button(group, Control::Turn(TURN_DEGREES), "+5°", "Turn right", "R");
    });
    strip.spawn((spaced(), children![widget::label("Floor")]));
    strip
        .spawn(Node {
            align_items: AlignItems::Center,
            ..widget::button_group()
        })
        .with_children(|group| {
            let lower = Control::RaiseFloor(-FLOOR_STEP_METERS);
            spawn_button(group, lower, "−", "Lower the floor", "↓");
            group.spawn((
                Node {
                    width: px(FLOOR_WIDTH_PIXELS),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                children![(FloorText, widget::label(""))],
            ));
            let raise = Control::RaiseFloor(FLOOR_STEP_METERS);
            spawn_button(group, raise, "+", "Raise the floor", "↑");
            group
                .spawn((Control::FollowGround, widget::small_button("Auto")))
                .with_children(|button| {
                    tooltip::spawn_tooltip_above(button, "Follow the ground", None);
                });
        });
}

fn spawn_button(
    group: &mut ChildSpawnerCommands,
    control: Control,
    text: &str,
    name: &str,
    key: &str,
) {
    group
        .spawn((
            control,
            AccessibleLabel::new(name),
            widget::small_button(text),
        ))
        .with_children(|button| tooltip::spawn_tooltip_above(button, name, Some(key)));
}

fn activate(
    activated: On<Activate>,
    controls: Query<&Control>,
    place: Option<Res<HousePlace>>,
    site: Option<ResMut<Site>>,
    mut edits: ResMut<TreeEdits>,
) {
    let Ok(control) = controls.get(activated.entity) else {
        return;
    };
    let Some((place, mut site)) = place.zip(site) else {
        return;
    };
    match *control {
        Control::Turn(degrees) => site.turn(degrees),
        Control::RaiseFloor(meters) => site.raise_floor(&place, meters),
        Control::FollowGround => site.floor = None,
        Control::Undo => edits.undo_last(&mut site),
    }
}

fn state_floor(place: Res<HousePlace>, mut texts: Query<&mut Text, With<FloorText>>) {
    for mut text in &mut texts {
        text.set_if_neq(Text(format!("{:.1} m", place.floor())));
    }
}

fn check_follow_ground(
    site: Res<Site>,
    controls: Query<(Entity, &Control)>,
    mut commands: Commands,
) {
    for (entity, control) in &controls {
        if *control == Control::FollowGround {
            widget::check(&mut commands, entity, site.floor.is_none());
        }
    }
}

fn show_undo(edits: Res<TreeEdits>, mut controls: Query<(&Control, &mut Node)>) {
    for (control, mut node) in &mut controls {
        if *control == Control::Undo {
            node.display = shown_if(!edits.is_empty());
        }
    }
}
