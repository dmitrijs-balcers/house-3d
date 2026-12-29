use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{Pressed, UiSystems},
    ui_widgets::{Button, ControlOrientation, ScrollArea, Scrollbar, ScrollbarThumb},
    window::RequestRedraw,
};

const FONT: &[u8] = include_bytes!("../assets/fonts/geist/Geist.ttf");

const CARD_COLOR: Color = Color::WHITE;
pub(crate) const MUTED_COLOR: Color = Color::srgb(0.957, 0.957, 0.961);
const HOVERED_COLOR: Color = Color::srgb(0.98, 0.98, 0.98);
const PRESSED_COLOR: Color = BORDER_COLOR;
pub(crate) const TEXT_COLOR: Color = Color::srgb(0.035, 0.035, 0.043);
pub(crate) const MUTED_TEXT_COLOR: Color = Color::srgb(0.443, 0.443, 0.478);
const BORDER_COLOR: Color = Color::srgb(0.894, 0.894, 0.906);
const SWITCH_ON_COLOR: Color = Color::srgb(0.094, 0.094, 0.106);
const SWITCH_OFF_COLOR: Color = Color::srgb(0.831, 0.831, 0.847);
const SHADOW_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.12);

pub(crate) const SCREEN_EDGE_PIXELS: f32 = 12.0;
const TITLE_PIXELS: f32 = 14.0;
const TEXT_PIXELS: f32 = 12.0;
const SMALL_TEXT_PIXELS: f32 = 10.0;
const CONTROL_HEIGHT_PIXELS: f32 = 26.0;
const CARD_PADDING_PIXELS: f32 = 12.0;
const CARD_BORDER_PIXELS: f32 = 1.0;
const CARD_RADIUS_PIXELS: f32 = 10.0;
const CONTROL_RADIUS_PIXELS: f32 = 6.0;
const SMALL_RADIUS_PIXELS: f32 = 4.0;
const TAB_INSET_PIXELS: f32 = 2.0;
const KEY_PIXELS: f32 = 16.0;
const SWITCH_WIDTH_PIXELS: f32 = 26.0;
const THUMB_PIXELS: f32 = 12.0;
const THUMB_INSET_PIXELS: f32 = 1.0;
pub(crate) const SMALL_SWATCH_PIXELS: f32 = 18.0;
const ICON_RING_PIXELS: f32 = 2.0;
const SCROLLBAR_PIXELS: f32 = 4.0;
const SHORTEST_THUMB_PIXELS: f32 = 16.0;
const GRIP_PIXELS: f32 = 20.0;
const GRIP_INSET_PIXELS: f32 = 4.0;
const GRIP_DOT_PIXELS: f32 = 2.0;
const GRIP_DOT_GAP_PIXELS: f32 = 1.0;
const PICTOGRAM_PIXELS: f32 = 14.0;
const PICTOGRAM_GAP_PIXELS: f32 = 2.0;

#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) struct ButtonColors {
    idle: Color,
    hovered: Color,
    pressed: Color,
}

impl ButtonColors {
    pub(crate) const TAB: Self = Self {
        idle: Color::NONE,
        hovered: Color::NONE,
        pressed: PRESSED_COLOR,
    };
    pub(crate) const CHOSEN_TAB: Self = Self::fixed(CARD_COLOR);
    pub(crate) const ROW: Self = Self {
        hovered: HOVERED_COLOR,
        ..Self::TAB
    };
    pub(crate) const CHOSEN_ROW: Self = Self::fixed(MUTED_COLOR);
    pub(crate) const ICON: Self = Self {
        hovered: BORDER_COLOR,
        ..Self::TAB
    };
    pub(crate) const CHOSEN_ICON: Self = Self::fixed(SWITCH_ON_COLOR);

    const INVISIBLE: Self = Self::fixed(Color::NONE);

    const fn fixed(color: Color) -> Self {
        Self {
            idle: color,
            hovered: color,
            pressed: color,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Pictogram {
    Lines,
    Squares,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, set_default_font).add_systems(
        PostUpdate,
        (
            color_buttons.before(UiSystems::Prepare),
            color_scrollbars.after(UiSystems::Layout),
        ),
    );
}

fn set_default_font(mut fonts: ResMut<Assets<Font>>) -> Result {
    fonts.insert(AssetId::default(), Font::from_bytes(FONT.to_vec()))?;
    Ok(())
}

// why: a scrollbar beside content that fits would suggest there is more to see
fn color_scrollbars(
    scrollbars: Query<(&Scrollbar, &Children)>,
    areas: Query<&ComputedNode>,
    mut thumbs: Query<&mut BackgroundColor, With<ScrollbarThumb>>,
) {
    for (scrollbar, children) in &scrollbars {
        let is_needed = areas
            .get(scrollbar.target)
            .is_ok_and(|area| area.content_size.y > area.size.y + 1.0);
        let color = if is_needed {
            SWITCH_OFF_COLOR
        } else {
            Color::NONE
        };
        for &child in children {
            if let Ok(mut thumb) = thumbs.get_mut(child) {
                thumb.set_if_neq(BackgroundColor(color));
            }
        }
    }
}

pub(crate) fn color_buttons(
    mut buttons: Query<(&ButtonColors, &Hovered, Has<Pressed>, &mut BackgroundColor)>,
) {
    for (colors, hovered, pressed, mut background) in &mut buttons {
        let color = if pressed {
            colors.pressed
        } else if hovered.get() {
            colors.hovered
        } else {
            colors.idle
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

fn text(content: &str, pixels: f32, weight: FontWeight, color: Color) -> impl Bundle + use<> {
    (
        Text::new(content),
        TextFont {
            font_size: pixels.into(),
            weight,
            ..default()
        },
        TextLayout::no_wrap(),
        TextColor(color),
    )
}

pub(crate) fn title(content: &str) -> impl Bundle {
    text(content, TITLE_PIXELS, FontWeight::SEMIBOLD, TEXT_COLOR)
}

pub(crate) fn muted_text(content: &str) -> impl Bundle {
    text(content, TEXT_PIXELS, FontWeight::NORMAL, MUTED_TEXT_COLOR)
}

pub(crate) fn label(content: &str) -> impl Bundle + use<> {
    text(content, TEXT_PIXELS, FontWeight::MEDIUM, TEXT_COLOR)
}

pub(crate) fn card(width_pixels: f32) -> impl Bundle {
    (
        Node {
            width: px(width_pixels),
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            padding: UiRect::all(px(CARD_PADDING_PIXELS)),
            border: UiRect::all(px(CARD_BORDER_PIXELS)),
            border_radius: BorderRadius::all(px(CARD_RADIUS_PIXELS)),
            ..default()
        },
        BackgroundColor(CARD_COLOR),
        BorderColor::all(BORDER_COLOR),
        BoxShadow::new(SHADOW_COLOR, px(0), px(4), px(-1), px(12)),
    )
}

pub(crate) fn separator() -> impl Bundle {
    (
        Node {
            height: px(1),
            flex_shrink: 0.0,
            margin: UiRect::vertical(px(6)),
            ..default()
        },
        BackgroundColor(BORDER_COLOR),
    )
}

pub(crate) fn row() -> Node {
    Node {
        min_height: px(CONTROL_HEIGHT_PIXELS),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

pub(crate) fn value_row(name: &str, value: &str) -> impl Bundle {
    (spread_row(), children![muted_text(name), label(value)])
}

pub(crate) fn tall_value_row(name: &str, value: &str) -> impl Bundle {
    (row(), children![muted_text(name), label(value)])
}

pub(crate) fn spread_row() -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

pub(crate) fn clear<T: Component>(
    shown: &Query<Entity, With<T>>,
    commands: &mut Commands,
    redraw: &mut MessageWriter<RequestRedraw>,
) {
    // why: the backgrounds of a new card appear one frame late, and the app sleeps until input arrives
    redraw.write(RequestRedraw);
    for entity in shown {
        commands.entity(entity).despawn();
    }
}

pub(crate) fn top_right() -> Node {
    Node {
        top: px(SCREEN_EDGE_PIXELS),
        right: px(SCREEN_EDGE_PIXELS),
        ..default()
    }
}

pub(crate) fn bottom_left() -> Node {
    Node {
        bottom: px(SCREEN_EDGE_PIXELS),
        left: px(SCREEN_EDGE_PIXELS),
        ..default()
    }
}

pub(crate) fn bottom_right() -> Node {
    Node {
        bottom: px(SCREEN_EDGE_PIXELS),
        right: px(SCREEN_EDGE_PIXELS),
        ..default()
    }
}

pub(crate) fn spawn_card(
    commands: &mut Commands,
    marker: impl Component,
    corner: Node,
    width: f32,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let place = Node {
        position_type: PositionType::Absolute,
        ..corner
    };
    commands.spawn((marker, place)).with_children(|corner| {
        corner.spawn(card(width)).with_children(fill);
    });
}

pub(crate) fn key_label(content: &str, key: &str) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            ..default()
        },
        children![label(content), key_cap(key)],
    )
}

pub(crate) fn key_cap(key: &str) -> impl Bundle {
    (
        Node {
            height: px(KEY_PIXELS),
            min_width: px(KEY_PIXELS),
            padding: UiRect::horizontal(px(4)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
            ..default()
        },
        BackgroundColor(MUTED_COLOR),
        children![text(
            key,
            SMALL_TEXT_PIXELS,
            FontWeight::MEDIUM,
            MUTED_TEXT_COLOR
        )],
    )
}

pub(crate) fn tab_list() -> impl Bundle {
    (
        Node {
            height: px(CONTROL_HEIGHT_PIXELS),
            padding: UiRect::all(px(TAB_INSET_PIXELS)),
            border_radius: BorderRadius::all(px(CONTROL_RADIUS_PIXELS)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(MUTED_COLOR),
    )
}

pub(crate) fn tab(colors: ButtonColors) -> impl Bundle {
    button(
        colors,
        Node {
            padding: UiRect::horizontal(px(10)),
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(CONTROL_RADIUS_PIXELS - TAB_INSET_PIXELS)),
            ..default()
        },
    )
}

pub(crate) fn pictogram_tab(
    name: &str,
    pictogram: Pictogram,
    colors: ButtonColors,
    color: Color,
) -> impl Bundle {
    (
        // why: a screen reader cannot read a pictogram
        AccessibleLabel::new(name),
        tab(colors),
        children![drawn(pictogram, color)],
    )
}

fn drawn(pictogram: Pictogram, color: Color) -> impl Bundle {
    let half = (PICTOGRAM_PIXELS - PICTOGRAM_GAP_PIXELS) / 2.0;
    let (pieces, size) = match pictogram {
        Pictogram::Lines => (3, Vec2::new(PICTOGRAM_PIXELS, 2.0)),
        Pictogram::Squares => (4, Vec2::splat(half)),
    };
    (
        Node {
            width: px(PICTOGRAM_PIXELS),
            height: px(PICTOGRAM_PIXELS),
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(PICTOGRAM_GAP_PIXELS),
            align_content: AlignContent::SpaceBetween,
            ..default()
        },
        Children::spawn(SpawnIter((0..pieces).map(move |_| {
            (
                Node {
                    width: px(size.x),
                    height: px(size.y),
                    border_radius: BorderRadius::all(px(1)),
                    ..default()
                },
                BackgroundColor(color),
            )
        }))),
    )
}

pub(crate) fn switch_row() -> impl Bundle {
    button(ButtonColors::ROW, row_reaching_past_text(row()))
}

pub(crate) fn choice_row(colors: ButtonColors) -> impl Bundle {
    button(
        colors,
        row_reaching_past_text(Node {
            justify_content: JustifyContent::Start,
            column_gap: px(8),
            ..row()
        }),
    )
}

pub(crate) fn row_reaching_past_text(row: Node) -> Node {
    Node {
        // why: the hover color reaches past the text, which stays in line with the rest of the card
        margin: UiRect::horizontal(px(-SMALL_RADIUS_PIXELS)),
        padding: UiRect::horizontal(px(SMALL_RADIUS_PIXELS)),
        border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
        ..row
    }
}

pub(crate) fn scroll_frame() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        min_height: px(0),
        // why: the hover color of a row reaches past the text and would be cut off
        margin: UiRect::horizontal(px(-SMALL_RADIUS_PIXELS)),
        ..default()
    }
}

pub(crate) fn scroll_area(position: ScrollPosition) -> impl Bundle {
    (
        ScrollArea,
        position,
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            min_height: px(0),
            padding: UiRect::horizontal(px(SMALL_RADIUS_PIXELS)),
            overflow: Overflow::scroll_y(),
            ..default()
        },
    )
}

pub(crate) fn scrollbar(area: Entity) -> impl Bundle {
    (
        Scrollbar::new(area, ControlOrientation::Vertical, SHORTEST_THUMB_PIXELS),
        Node {
            position_type: PositionType::Absolute,
            top: px(0),
            bottom: px(0),
            right: px(-SCROLLBAR_PIXELS - 1.0),
            width: px(SCROLLBAR_PIXELS),
            ..default()
        },
        children![(
            ScrollbarThumb {
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(Color::NONE),
        )],
    )
}

pub(crate) fn corner_grip() -> impl Bundle {
    (
        button(
            ButtonColors::INVISIBLE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                bottom: px(0),
                width: px(GRIP_PIXELS),
                height: px(GRIP_PIXELS),
                padding: UiRect::all(px(GRIP_INSET_PIXELS)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::End,
                row_gap: px(GRIP_DOT_GAP_PIXELS),
                ..default()
            },
        ),
        children![grip_dots(1), grip_dots(2), grip_dots(3)],
    )
}

fn grip_dots(count: u8) -> impl Bundle {
    (
        Node {
            column_gap: px(GRIP_DOT_GAP_PIXELS),
            ..default()
        },
        Children::spawn(SpawnIter((0..count).map(|_| {
            (
                Node {
                    width: px(GRIP_DOT_PIXELS),
                    height: px(GRIP_DOT_PIXELS),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(MUTED_TEXT_COLOR),
            )
        }))),
    )
}

pub(crate) fn icon_grid() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        flex_shrink: 0.0,
        margin: UiRect::vertical(px(4)),
        ..default()
    }
}

pub(crate) fn choice_icon(colors: ButtonColors) -> impl Bundle {
    button(
        colors,
        Node {
            padding: UiRect::all(px(ICON_RING_PIXELS)),
            border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS + ICON_RING_PIXELS)),
            ..default()
        },
    )
}

pub(crate) fn link_icon_space() -> Node {
    Node {
        width: px(KEY_PIXELS),
        height: px(KEY_PIXELS),
        flex_shrink: 0.0,
        ..default()
    }
}

pub(crate) fn link_icon(name: &str) -> impl Bundle + use<> {
    (
        // why: a screen reader cannot read an arrow
        AccessibleLabel::new(name),
        button(
            ButtonColors::ICON,
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
                ..link_icon_space()
            },
        ),
        children![label("↗")],
    )
}

pub(crate) fn swatch(pixels: f32, image: ImageNode) -> impl Bundle {
    (
        Node {
            width: px(pixels),
            height: px(pixels),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
            ..default()
        },
        BorderColor::all(BORDER_COLOR),
        image.with_mode(NodeImageMode::Stretch),
    )
}

fn button(colors: ButtonColors, node: Node) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        node,
        BackgroundColor(colors.idle),
        colors,
    )
}

pub(crate) fn switch_track() -> impl Bundle {
    (
        Node {
            width: px(SWITCH_WIDTH_PIXELS),
            padding: UiRect::all(px(THUMB_INSET_PIXELS)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(SWITCH_OFF_COLOR),
        children![(
            Node {
                width: px(THUMB_PIXELS),
                height: px(THUMB_PIXELS),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(CARD_COLOR),
        )],
    )
}

pub(crate) fn switch_look(is_on: bool) -> (JustifyContent, BackgroundColor) {
    if is_on {
        (JustifyContent::End, BackgroundColor(SWITCH_ON_COLOR))
    } else {
        (JustifyContent::Start, BackgroundColor(SWITCH_OFF_COLOR))
    }
}
