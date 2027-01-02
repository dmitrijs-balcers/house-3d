use crate::ui::widget::{self, shown_if};
use bevy::{
    input::common_conditions::input_just_pressed, picking::hover::Hovered, prelude::*,
    ui_widgets::Activate, window::RequestRedraw,
};

const CLOSE_KEY: KeyCode = KeyCode::Escape;
const FROM_BAR_PIXELS: f32 = 10.0;

// why: holds a trigger and its popover, so that a click on either does not count as outside
#[derive(Component, Default)]
#[require(Hovered)]
pub(crate) struct Anchor;

#[derive(Component)]
pub(crate) struct Trigger;

#[derive(Component)]
pub(crate) struct Popover;

#[derive(EntityEvent)]
pub(crate) struct Opened {
    #[event_target]
    pub(crate) popover: Entity,
}

#[derive(Event)]
pub(crate) struct ClosePopovers;

#[derive(Clone, Copy)]
pub(crate) enum Side {
    Above,
    Below,
}

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Right,
}

pub fn plugin(app: &mut App) {
    app.add_observer(toggle)
        .add_observer(close_all)
        .add_systems(
            Update,
            close_on_outside_click.run_if(
                input_just_pressed(MouseButton::Left)
                    .or_eager(input_just_pressed(MouseButton::Right))
                    .or_eager(input_just_pressed(CLOSE_KEY)),
            ),
        );
}

pub(crate) fn popover(side: Side, align: Align, width_pixels: f32) -> impl Bundle {
    let from_bar = px(FROM_BAR_PIXELS);
    let (top, bottom, margin) = match side {
        Side::Above => (auto(), percent(100), UiRect::bottom(from_bar)),
        Side::Below => (percent(100), auto(), UiRect::top(from_bar)),
    };
    let (left, right) = match align {
        Align::Left => (px(0), auto()),
        Align::Right => (auto(), px(0)),
    };
    (
        Popover,
        widget::floating_surface(Node {
            display: Display::None,
            width: px(width_pixels),
            margin,
            left,
            right,
            top,
            bottom,
            ..default()
        }),
    )
}

fn toggle(
    activated: On<Activate>,
    triggers: Query<(), With<Trigger>>,
    parents: Query<&ChildOf>,
    anchors: Query<(), With<Anchor>>,
    mut popovers: Query<(Entity, &ChildOf, &mut Node), With<Popover>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if !triggers.contains(activated.entity) {
        return;
    }
    let anchor = parents
        .iter_ancestors(activated.entity)
        .find(|&ancestor| anchors.contains(ancestor));
    for (popover, parent, mut node) in &mut popovers {
        let opens = Some(parent.parent()) == anchor && node.display == Display::None;
        node.display = shown_if(opens);
        if opens {
            commands.trigger(Opened { popover });
        }
    }
    redraw.write(RequestRedraw);
}

fn close_all(
    _: On<ClosePopovers>,
    mut popovers: Query<&mut Node, With<Popover>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    for mut node in &mut popovers {
        node.display = Display::None;
    }
    redraw.write(RequestRedraw);
}

pub(crate) fn is_any_open(popovers: Query<&Node, With<Popover>>) -> bool {
    popovers.iter().any(|node| node.display != Display::None)
}

pub(crate) fn close_on_outside_click(
    anchors: Query<&Hovered, With<Anchor>>,
    mut popovers: Query<(&ChildOf, &mut Node), With<Popover>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    for (parent, mut node) in &mut popovers {
        let is_hovered = anchors.get(parent.parent()).is_ok_and(Hovered::get);
        if (!is_hovered || keys.just_pressed(CLOSE_KEY)) && node.display != Display::None {
            node.display = Display::None;
        }
    }
}
