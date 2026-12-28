use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Button};

const FONT: &[u8] = include_bytes!("../assets/fonts/geist/Geist.ttf");

pub(crate) const CARD_COLOR: Color = Color::WHITE;
const MUTED_COLOR: Color = Color::srgb(0.957, 0.957, 0.961);
pub(crate) const HOVERED_COLOR: Color = Color::srgb(0.98, 0.98, 0.98);
pub(crate) const PRESSED_COLOR: Color = BORDER_COLOR;
pub(crate) const TEXT_COLOR: Color = Color::srgb(0.035, 0.035, 0.043);
pub(crate) const MUTED_TEXT_COLOR: Color = Color::srgb(0.443, 0.443, 0.478);
const BORDER_COLOR: Color = Color::srgb(0.894, 0.894, 0.906);
const SWITCH_ON_COLOR: Color = Color::srgb(0.094, 0.094, 0.106);
const SWITCH_OFF_COLOR: Color = Color::srgb(0.831, 0.831, 0.847);
const SHADOW_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.12);

pub(crate) const TITLE_PIXELS: f32 = 14.0;
pub(crate) const TEXT_PIXELS: f32 = 12.0;
pub(crate) const SMALL_TEXT_PIXELS: f32 = 10.0;
pub(crate) const CONTROL_HEIGHT_PIXELS: f32 = 26.0;
const CARD_PADDING_PIXELS: f32 = 12.0;
const CARD_RADIUS_PIXELS: f32 = 10.0;
const CONTROL_RADIUS_PIXELS: f32 = 6.0;
const SMALL_RADIUS_PIXELS: f32 = 4.0;
const TAB_INSET_PIXELS: f32 = 2.0;
const KEY_PIXELS: f32 = 16.0;
const SWITCH_WIDTH_PIXELS: f32 = 26.0;
const THUMB_PIXELS: f32 = 12.0;
const THUMB_INSET_PIXELS: f32 = 1.0;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, set_default_font);
}

fn set_default_font(mut fonts: ResMut<Assets<Font>>) -> Result {
    fonts.insert(AssetId::default(), Font::from_bytes(FONT.to_vec()))?;
    Ok(())
}

pub(crate) fn text(content: &str, pixels: f32, weight: FontWeight, color: Color) -> impl Bundle {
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

pub(crate) fn label(content: &str) -> impl Bundle {
    text(content, TEXT_PIXELS, FontWeight::MEDIUM, TEXT_COLOR)
}

pub(crate) fn card(width_pixels: f32) -> impl Bundle {
    (
        Node {
            width: px(width_pixels),
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            padding: UiRect::all(px(CARD_PADDING_PIXELS)),
            border: UiRect::all(px(1)),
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
        badge_node(),
        BackgroundColor(MUTED_COLOR),
        children![text(
            key,
            SMALL_TEXT_PIXELS,
            FontWeight::MEDIUM,
            MUTED_TEXT_COLOR
        )],
    )
}

fn badge_node() -> Node {
    Node {
        height: px(KEY_PIXELS),
        min_width: px(KEY_PIXELS),
        padding: UiRect::horizontal(px(4)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
        ..default()
    }
}

pub(crate) fn tab_list() -> impl Bundle {
    (
        Node {
            height: px(CONTROL_HEIGHT_PIXELS),
            padding: UiRect::all(px(TAB_INSET_PIXELS)),
            border_radius: BorderRadius::all(px(CONTROL_RADIUS_PIXELS)),
            ..default()
        },
        BackgroundColor(MUTED_COLOR),
    )
}

pub(crate) fn tab() -> impl Bundle {
    button(Node {
        padding: UiRect::horizontal(px(10)),
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(px(CONTROL_RADIUS_PIXELS - TAB_INSET_PIXELS)),
        ..default()
    })
}

pub(crate) fn switch_row() -> impl Bundle {
    button(Node {
        // why: the hover color reaches past the text, which stays in line with the rest of the card
        margin: UiRect::horizontal(px(-SMALL_RADIUS_PIXELS)),
        padding: UiRect::horizontal(px(SMALL_RADIUS_PIXELS)),
        border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
        ..row()
    })
}

fn button(node: Node) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        node,
        BackgroundColor(Color::NONE),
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
