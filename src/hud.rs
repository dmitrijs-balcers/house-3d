use crate::{
    camera::View,
    house::{House, HouseRoot},
    plan::PlanStyle,
    roof::Roofs,
    widget::{self, label, text},
};
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{Pressed, UiSystems},
    ui_widgets::Activate,
};

const EDGE_PIXELS: f32 = 12.0;
const CARD_WIDTH_PIXELS: f32 = 208.0;

#[derive(Component, Clone, Copy)]
enum Control {
    Show(View),
    Toggle(Setting),
}

#[derive(Clone, Copy)]
enum Setting {
    Roofs,
    Textures,
}

impl Setting {
    fn is_on(self, roofs: Roofs, style: PlanStyle) -> bool {
        match self {
            Self::Roofs => roofs == Roofs::Shown,
            Self::Textures => style == PlanStyle::Textured,
        }
    }
}

#[derive(Component)]
pub(crate) struct Hud;

#[derive(Component)]
struct TabLabel(View);

#[derive(Component)]
struct SwitchTrack(Setting);

#[derive(Component)]
struct OnlyIn(View);

#[derive(Component)]
struct HouseName;

#[derive(Component)]
struct HouseArea;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_observer(describe_house)
        .add_observer(activate)
        .add_systems(
            // why: after Update, where keys switch the same states as the buttons
            PostUpdate,
            (
                color_buttons,
                (show_controls_of_view, color_tab_labels).run_if(resource_changed::<View>),
                move_switches
                    .run_if(resource_changed::<Roofs>.or_else(resource_changed::<PlanStyle>)),
            )
                .before(UiSystems::Prepare),
        );
}

pub(crate) fn spawn(mut commands: Commands) {
    commands.spawn((
        Hud,
        Node {
            padding: UiRect::all(px(EDGE_PIXELS)),
            ..default()
        },
        children![(
            widget::card(CARD_WIDTH_PIXELS),
            children![
                header(),
                widget::separator(),
                view_tabs(),
                switch(View::Orbit, Setting::Roofs, "Roofs", "H"),
                switch(View::Plan, Setting::Textures, "Textures", "T"),
                widget::separator(),
                hint(View::Orbit, "Orbit", "Right-drag"),
                hint(View::Orbit, "Pan", "Shift + right-drag"),
                hint(View::Plan, "Pan", "Right-drag"),
                gesture("Zoom", "Scroll"),
            ],
        )],
    ));
}

fn header() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            ..default()
        },
        children![
            (
                HouseName,
                text(
                    "",
                    widget::TITLE_PIXELS,
                    FontWeight::SEMIBOLD,
                    widget::TEXT_COLOR
                )
            ),
            (HouseArea, muted_text("")),
        ],
    )
}

fn muted_text(content: &str) -> impl Bundle {
    text(
        content,
        widget::TEXT_PIXELS,
        FontWeight::NORMAL,
        widget::MUTED_TEXT_COLOR,
    )
}

fn view_tabs() -> impl Bundle {
    (
        widget::row(),
        children![
            widget::key_label("View", "P"),
            (
                widget::tab_list(),
                children![tab(View::Orbit, "3D"), tab(View::Plan, "Plan")],
            ),
        ],
    )
}

fn tab(view: View, name: &str) -> impl Bundle {
    (
        Control::Show(view),
        widget::tab(),
        children![(TabLabel(view), label(name))],
    )
}

fn switch(view: View, setting: Setting, name: &str, key: &str) -> impl Bundle {
    (
        OnlyIn(view),
        Control::Toggle(setting),
        widget::switch_row(),
        children![
            widget::key_label(name, key),
            (SwitchTrack(setting), widget::switch_track()),
        ],
    )
}

fn hint(view: View, action: &str, input: &str) -> impl Bundle {
    (OnlyIn(view), gesture(action, input))
}

fn gesture(action: &str, input: &str) -> impl Bundle {
    (
        Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        },
        children![muted_text(action), widget::key_cap(input)],
    )
}

fn describe_house(
    _: On<Add<HouseRoot>>,
    house: Res<House>,
    mut name: Single<&mut Text, (With<HouseName>, Without<HouseArea>)>,
    mut area: Single<&mut Text, (With<HouseArea>, Without<HouseName>)>,
) {
    name.0.clone_from(&house.name);
    area.0 = format!("{:.1} m² of rooms", house.floor_area());
}

fn activate(
    activated: On<Activate>,
    controls: Query<&Control>,
    mut view: ResMut<View>,
    mut roofs: ResMut<Roofs>,
    mut style: ResMut<PlanStyle>,
) -> Result {
    match *controls.get(activated.entity)? {
        Control::Show(shown) => *view = shown,
        Control::Toggle(Setting::Roofs) => *roofs = roofs.toggled(),
        Control::Toggle(Setting::Textures) => *style = style.toggled(),
    }
    Ok(())
}

fn color_buttons(
    view: Res<View>,
    mut buttons: Query<(&Control, &Hovered, Has<Pressed>, &mut BackgroundColor)>,
) {
    for (control, hovered, pressed, mut background) in &mut buttons {
        let color = match control {
            Control::Show(shown) if *shown == *view => widget::CARD_COLOR,
            _ if pressed => widget::PRESSED_COLOR,
            Control::Toggle(_) if hovered.get() => widget::HOVERED_COLOR,
            _ => Color::NONE,
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

fn color_tab_labels(view: Res<View>, mut labels: Query<(&TabLabel, &mut TextColor)>) {
    for (label, mut color) in &mut labels {
        color.0 = if label.0 == *view {
            widget::TEXT_COLOR
        } else {
            widget::MUTED_TEXT_COLOR
        };
    }
}

fn show_controls_of_view(view: Res<View>, mut parts: Query<(&OnlyIn, &mut Node)>) {
    for (only_in, mut node) in &mut parts {
        node.display = if only_in.0 == *view {
            Display::Flex
        } else {
            Display::None
        };
    }
}

fn move_switches(
    roofs: Res<Roofs>,
    style: Res<PlanStyle>,
    mut tracks: Query<(&SwitchTrack, &mut Node, &mut BackgroundColor)>,
) {
    for (track, mut node, mut background) in &mut tracks {
        (node.justify_content, *background) = widget::switch_look(track.0.is_on(*roofs, *style));
    }
}
