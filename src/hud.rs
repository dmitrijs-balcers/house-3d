use crate::{
    camera::View,
    door::Doors,
    house::{House, HouseRoot},
    plan::PlanStyle,
    roof::Roofs,
    wall_role::WallTypes,
    widget::{self, ButtonColors, label, muted_text},
};
use bevy::{prelude::*, ui::UiSystems, ui_widgets::Activate};

pub(crate) const CARD_WIDTH_PIXELS: f32 = 208.0;

#[derive(Component, Clone, Copy)]
enum Control {
    Show(View),
    Toggle(Setting),
}

#[derive(Clone, Copy)]
enum Setting {
    Roofs,
    Doors,
    WallTypes,
    Textures,
}

impl Setting {
    fn is_on(self, roofs: Roofs, doors: Doors, wall_types: WallTypes, style: PlanStyle) -> bool {
        match self {
            Self::Roofs => roofs == Roofs::Shown,
            Self::Doors => doors == Doors::Open,
            Self::WallTypes => wall_types == WallTypes::Shown,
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
                (show_controls_of_view, color_tabs, color_tab_labels)
                    .run_if(resource_changed::<View>),
                move_switches.run_if(
                    resource_changed::<Roofs>
                        .or_else(resource_changed::<Doors>)
                        .or_else(resource_changed::<WallTypes>)
                        .or_else(resource_changed::<PlanStyle>),
                ),
            )
                .before(widget::color_buttons)
                .before(UiSystems::Prepare),
        );
}

pub(crate) fn spawn(mut commands: Commands) {
    commands.spawn((
        Hud,
        Node {
            padding: UiRect::all(px(widget::SCREEN_EDGE_PIXELS)),
            ..default()
        },
        children![(
            widget::card(CARD_WIDTH_PIXELS),
            children![
                header(),
                widget::separator(),
                view_tabs(),
                switch(View::Orbit, Setting::Roofs, "Roofs", "H"),
                switch(View::Orbit, Setting::Doors, "Open doors", "O"),
                switch(View::Orbit, Setting::WallTypes, "Wall types", "W"),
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
        children![(HouseName, widget::title("")), (HouseArea, muted_text("")),],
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
        widget::tab(ButtonColors::TAB),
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
    mut doors: ResMut<Doors>,
    mut wall_types: ResMut<WallTypes>,
    mut style: ResMut<PlanStyle>,
) {
    let Ok(control) = controls.get(activated.entity) else {
        return;
    };
    match *control {
        Control::Show(shown) => *view = shown,
        Control::Toggle(Setting::Roofs) => *roofs = roofs.toggled(),
        Control::Toggle(Setting::Doors) => *doors = doors.toggled(),
        Control::Toggle(Setting::WallTypes) => wall_types.toggle(&mut roofs),
        Control::Toggle(Setting::Textures) => *style = style.toggled(),
    }
}

fn color_tabs(view: Res<View>, mut tabs: Query<(&Control, &mut ButtonColors)>) {
    for (control, mut colors) in &mut tabs {
        if let Control::Show(shown) = control {
            *colors = if *shown == *view {
                ButtonColors::CHOSEN_TAB
            } else {
                ButtonColors::TAB
            };
        }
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
    doors: Res<Doors>,
    wall_types: Res<WallTypes>,
    style: Res<PlanStyle>,
    mut tracks: Query<(&SwitchTrack, &mut Node, &mut BackgroundColor)>,
) {
    for (track, mut node, mut background) in &mut tracks {
        (node.justify_content, *background) =
            widget::switch_look(track.0.is_on(*roofs, *doors, *wall_types, *style));
    }
}
