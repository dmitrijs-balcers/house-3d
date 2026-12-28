use crate::{
    camera::View,
    house::{self, House, HouseRoot},
    plan::PlanStyle,
    roof::Roofs,
};
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{Pressed, UiSystems},
    ui_widgets::{Activate, Button},
};

const EDGE_PIXELS: f32 = 16.0;
const GAP_PIXELS: f32 = 4.0;
const TEXT_PIXELS: f32 = 13.0;
const TITLE_PIXELS: f32 = 20.0;
const INK_COLOR: Color = Color::srgb(0.12, 0.12, 0.14);
const MUTED_COLOR: Color = Color::srgb(0.4, 0.42, 0.46);
const PANEL_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.85);
const ON_COLOR: Color = Color::srgb(0.76, 0.85, 0.96);
const HOVERED_COLOR: Color = Color::srgb(0.9, 0.91, 0.93);
const PRESSED_COLOR: Color = Color::srgb(0.66, 0.77, 0.9);

#[derive(Component, Clone, Copy)]
enum Control {
    Plan,
    Textures,
    Roofs,
    Reload,
}

impl Control {
    fn is_on(self, view: View, roofs: Roofs, style: PlanStyle) -> bool {
        match self {
            Self::Plan => view == View::Plan,
            Self::Textures => view == View::Plan && style == PlanStyle::Textured,
            Self::Roofs => roofs.visibility_in(view) != Visibility::Hidden,
            Self::Reload => false,
        }
    }
}

#[derive(Component)]
struct HouseName;

#[derive(Component)]
struct HouseArea;

#[derive(Component)]
struct MouseHint;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_observer(describe_house)
        .add_observer(activate)
        .add_systems(
            // why: after Update, where keys switch the same states as the buttons
            PostUpdate,
            (color_buttons, show_hint.run_if(resource_changed::<View>)).before(UiSystems::Prepare),
        );
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Node {
            width: percent(100),
            height: percent(100),
            padding: UiRect::all(px(EDGE_PIXELS)),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        children![
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(GAP_PIXELS),
                    ..panel()
                },
                BackgroundColor(PANEL_COLOR),
                children![
                    (HouseName, text("", TITLE_PIXELS, INK_COLOR)),
                    (HouseArea, text("", TEXT_PIXELS, MUTED_COLOR)),
                ],
            ),
            (
                Node {
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    row_gap: px(GAP_PIXELS),
                    ..default()
                },
                children![
                    (
                        panel(),
                        BackgroundColor(PANEL_COLOR),
                        children![(MouseHint, text("", TEXT_PIXELS, MUTED_COLOR))],
                    ),
                    (
                        Node {
                            padding: UiRect::all(px(GAP_PIXELS)),
                            column_gap: px(GAP_PIXELS),
                            border_radius: BorderRadius::all(px(8)),
                            ..default()
                        },
                        BackgroundColor(PANEL_COLOR),
                        children![
                            button(Control::Plan, "Plan", "P"),
                            button(Control::Textures, "Plan textures", "T"),
                            button(Control::Roofs, "Roofs", "H"),
                            button(Control::Reload, "Reload", "R"),
                        ],
                    ),
                ],
            ),
        ],
    ));
}

fn panel() -> Node {
    Node {
        align_self: AlignSelf::Start,
        padding: UiRect::axes(px(2.0 * GAP_PIXELS), px(GAP_PIXELS)),
        border_radius: BorderRadius::all(px(8)),
        ..default()
    }
}

fn text(content: &str, pixels: f32, color: Color) -> impl Bundle {
    (
        Text::new(content),
        TextFont::from_font_size(pixels),
        TextColor(color),
    )
}

fn button(control: Control, label: &str, key: &str) -> impl Bundle {
    (
        control,
        Button,
        Hovered::default(),
        Node {
            padding: UiRect::axes(px(12), px(6)),
            column_gap: px(8),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        children![
            text(label, TEXT_PIXELS, INK_COLOR),
            text(key, TEXT_PIXELS, MUTED_COLOR),
        ],
    )
}

fn describe_house(
    _: On<Add<HouseRoot>>,
    house: Res<House>,
    mut name: Single<&mut Text, (With<HouseName>, Without<HouseArea>)>,
    mut area: Single<&mut Text, (With<HouseArea>, Without<HouseName>)>,
) {
    name.0.clone_from(&house.name);
    area.0 = format!("{:.1} m2", house.floor_area());
}

fn activate(
    activated: On<Activate>,
    controls: Query<&Control>,
    mut view: ResMut<View>,
    mut roofs: ResMut<Roofs>,
    mut style: ResMut<PlanStyle>,
    mut commands: Commands,
) -> Result {
    match controls.get(activated.entity)? {
        Control::Plan => *view = view.toggled(),
        Control::Textures => *style = style.toggled(),
        Control::Roofs => *roofs = roofs.toggled(),
        Control::Reload => commands.run_system_cached(house::load),
    }
    Ok(())
}

fn color_buttons(
    view: Res<View>,
    roofs: Res<Roofs>,
    style: Res<PlanStyle>,
    mut buttons: Query<(&Control, &Hovered, Has<Pressed>, &mut BackgroundColor)>,
) {
    for (control, hovered, pressed, mut background) in &mut buttons {
        let color = if pressed {
            PRESSED_COLOR
        } else if control.is_on(*view, *roofs, *style) {
            ON_COLOR
        } else if hovered.get() {
            HOVERED_COLOR
        } else {
            Color::NONE
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

fn show_hint(view: Res<View>, mut hint: Single<&mut Text, With<MouseHint>>) {
    hint.0 = match *view {
        View::Orbit => "Right-drag: orbit   Shift + right-drag: pan   Scroll: zoom",
        View::Plan => "Right-drag: pan   Scroll: zoom",
    }
    .into();
}
