use bevy::{
    input_focus::{
        InputFocus, InputFocusVisible,
        tab_navigation::{TabGroup, TabIndex, TabNavigationPlugin},
    },
    picking::hover::{HoverMap, Hovered},
    prelude::*,
    ui::{Checkable, Checked, UiSystems},
    ui_widgets::{
        Button, ControlOrientation, ScrollArea, Scrollbar, ScrollbarThumb, Slider,
        SliderOrientation, SliderPrecision, SliderRange, SliderStep, SliderThumb, SliderValue,
        TrackClick,
    },
    window::RequestRedraw,
};

const FONT: &[u8] = include_bytes!("../../assets/fonts/geist/Geist.ttf");

// why: these are the color roles and the neutral palette of shadcn/ui
const CARD: Color = Color::WHITE;
const FOREGROUND: Color = Color::srgb(0.039, 0.039, 0.039);
const PRIMARY: Color = Color::srgb(0.09, 0.09, 0.09);
const MUTED: Color = Color::srgb(0.961, 0.961, 0.961);
const MUTED_FOREGROUND: Color = Color::srgb(0.451, 0.451, 0.451);
pub(crate) const ACCENT: Color = MUTED;
const BORDER: Color = Color::srgb(0.898, 0.898, 0.898);
const INPUT: Color = Color::srgb(0.831, 0.831, 0.831);
const RING: Color = Color::srgb(0.631, 0.631, 0.631);
const DESTRUCTIVE: Color = Color::srgb(0.906, 0.0, 0.043);
const SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.1);

pub(crate) const SCREEN_EDGE_PIXELS: f32 = 12.0;
pub(crate) const GAP_PIXELS: f32 = 8.0;
pub(crate) const NARROW_CARD_PIXELS: f32 = 208.0;
const TITLE_PIXELS: f32 = 14.0;
const TEXT_PIXELS: f32 = 12.0;
const KEY_TEXT_PIXELS: f32 = 10.0;
const CARD_PADDING_PIXELS: f32 = 14.0;
const POPOVER_PADDING_PIXELS: f32 = 4.0;
const CONTROL_PIXELS: f32 = 28.0;
const SMALL_CONTROL_PIXELS: f32 = 22.0;
const VALUE_PIXELS: f32 = 17.0;
const KEY_PIXELS: f32 = 16.0;
const LARGE_RADIUS_PIXELS: f32 = 12.0;
const RADIUS_PIXELS: f32 = 8.0;
const SMALL_RADIUS_PIXELS: f32 = 5.0;
const TAB_INSET_PIXELS: f32 = 3.0;
const BLEED_PIXELS: f32 = 6.0;
const RING_PIXELS: f32 = 2.0;
const SWITCH_WIDTH_PIXELS: f32 = 26.0;
const THUMB_PIXELS: f32 = 12.0;
const SLIDER_PIXELS: f32 = 16.0;
const SLIDER_TRACK_PIXELS: f32 = 4.0;
const SCROLLBAR_PIXELS: f32 = 4.0;
const SHORTEST_SCROLL_THUMB_PIXELS: f32 = 16.0;
const GRIP_PIXELS: f32 = 16.0;
const GRIP_MARK_PIXELS: f32 = 7.0;
pub(crate) const SWATCH_PIXELS: f32 = 18.0;
const DOT_PIXELS: f32 = 10.0;
const ICON_PIXELS: f32 = 14.0;

#[derive(Component, Clone, Copy, PartialEq)]
enum Variant {
    Ghost,
    Outline,
    Item,
    Tab,
    Thumbnail,
    Slider,
}

impl Variant {
    fn background(self, is_checked: bool, is_hovered: bool) -> Color {
        match (self, is_checked, is_hovered) {
            (Self::Tab, true, _) => CARD,
            (Self::Thumbnail, true, _) => PRIMARY,
            (Self::Thumbnail, false, true) => INPUT,
            (Self::Item | Self::Outline, true, _)
            | (Self::Ghost | Self::Outline | Self::Item, _, true) => ACCENT,
            _ => Color::NONE,
        }
    }
}

#[derive(Component)]
struct SwitchTrack;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Style;

pub fn plugin(app: &mut App) {
    app.add_plugins(TabNavigationPlugin)
        .add_systems(Startup, set_default_font)
        .add_systems(
            PostUpdate,
            (
                (
                    style_controls,
                    style_tab_labels,
                    style_switches,
                    place_slider_thumbs,
                )
                    .in_set(Style)
                    .before(UiSystems::Prepare),
                color_scrollbars.after(UiSystems::Layout),
            ),
        );
}

fn set_default_font(mut fonts: ResMut<Assets<Font>>) -> Result {
    fonts.insert(AssetId::default(), Font::from_bytes(FONT.to_vec()))?;
    Ok(())
}

fn style_controls(
    focus: Res<InputFocus>,
    is_focus_visible: Res<InputFocusVisible>,
    mut controls: Query<(
        Entity,
        &Variant,
        &Hovered,
        Has<Checked>,
        &mut BackgroundColor,
        Option<&mut Outline>,
    )>,
) {
    for (control, variant, hovered, is_checked, mut background, outline) in &mut controls {
        let color = variant.background(is_checked, hovered.get());
        background.set_if_neq(BackgroundColor(color));
        if let Some(mut outline) = outline {
            let is_focused = is_focus_visible.0 && focus.get() == Some(control);
            outline.set_if_neq(focus_ring(if is_focused { RING } else { Color::NONE }));
        }
    }
}

fn focus_ring(color: Color) -> Outline {
    Outline::new(px(RING_PIXELS), px(0), color)
}

fn style_tab_labels(
    tabs: Query<(&Variant, Has<Checked>, &Children)>,
    mut labels: Query<&mut TextColor>,
) {
    for (variant, is_checked, children) in &tabs {
        if *variant != Variant::Tab {
            continue;
        }
        let color = if is_checked {
            FOREGROUND
        } else {
            MUTED_FOREGROUND
        };
        for &child in children {
            if let Ok(mut label) = labels.get_mut(child) {
                label.set_if_neq(TextColor(color));
            }
        }
    }
}

fn style_switches(
    checked: Query<(), With<Checked>>,
    mut tracks: Query<(&ChildOf, &mut Node, &mut BackgroundColor), With<SwitchTrack>>,
) {
    for (control, mut track, mut background) in &mut tracks {
        let (side, color) = if checked.contains(control.parent()) {
            (JustifyContent::End, PRIMARY)
        } else {
            (JustifyContent::Start, INPUT)
        };
        if track.justify_content != side {
            track.justify_content = side;
        }
        background.set_if_neq(BackgroundColor(color));
    }
}

fn place_slider_thumbs(
    sliders: Query<(Entity, &SliderValue, &SliderRange), Changed<SliderValue>>,
    children: Query<&Children>,
    mut thumbs: Query<&mut Node, With<SliderThumb>>,
) {
    for (slider, value, range) in &sliders {
        for child in children.iter_descendants(slider) {
            if let Ok(mut thumb) = thumbs.get_mut(child) {
                thumb.left = percent(range.thumb_position(value.0) * 100.0);
            }
        }
    }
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
        let color = if is_needed { INPUT } else { Color::NONE };
        for &child in children {
            if let Ok(mut thumb) = thumbs.get_mut(child) {
                thumb.set_if_neq(BackgroundColor(color));
            }
        }
    }
}

pub(crate) fn check(commands: &mut Commands, control: Entity, is_checked: bool) {
    if is_checked {
        commands.entity(control).insert(Checked);
    } else {
        commands.entity(control).remove::<Checked>();
    }
}

pub(crate) fn grouped(number: f32) -> String {
    let digits = format!("{number:.0}");
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if text.ends_with(|before: char| before.is_ascii_digit())
            && (digits.len() - index).is_multiple_of(3)
        {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

pub(crate) fn is_over_card(hovered: &HoverMap, interface: &Query<(), With<Node>>) -> bool {
    hovered
        .values()
        .flat_map(|entities| entities.keys())
        .any(|&entity| interface.contains(entity))
}

pub(crate) fn shown_if(is_shown: bool) -> Display {
    if is_shown {
        Display::Flex
    } else {
        Display::None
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

pub(crate) fn title(content: &str) -> impl Bundle + use<> {
    text(content, TITLE_PIXELS, FontWeight::SEMIBOLD, FOREGROUND)
}

pub(crate) fn label(content: &str) -> impl Bundle + use<> {
    text(content, TEXT_PIXELS, FontWeight::MEDIUM, FOREGROUND)
}

pub(crate) fn muted_text(content: &str) -> impl Bundle + use<> {
    text(content, TEXT_PIXELS, FontWeight::NORMAL, MUTED_FOREGROUND)
}

pub(crate) fn warning(content: &str) -> impl Bundle + use<> {
    text(content, TEXT_PIXELS, FontWeight::MEDIUM, DESTRUCTIVE)
}

pub(crate) fn top_left() -> Node {
    Node {
        top: px(SCREEN_EDGE_PIXELS),
        left: px(SCREEN_EDGE_PIXELS),
        ..default()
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
    marker: impl Bundle,
    place: Node,
    width_pixels: f32,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let node = Node {
        position_type: PositionType::Absolute,
        width: px(width_pixels),
        ..place
    };
    commands
        .spawn((
            marker,
            surface(node, CARD_PADDING_PIXELS, LARGE_RADIUS_PIXELS),
        ))
        .with_children(fill);
}

pub(crate) fn popover_beside_card(width_pixels: f32) -> impl Bundle {
    let node = Node {
        position_type: PositionType::Absolute,
        top: px(0),
        left: percent(100),
        width: px(width_pixels),
        margin: UiRect::left(px(CARD_PADDING_PIXELS + GAP_PIXELS)),
        ..default()
    };
    (
        // why: otherwise cards that are spawned later would cover it
        GlobalZIndex(1),
        surface(node, POPOVER_PADDING_PIXELS, RADIUS_PIXELS),
    )
}

fn surface(node: Node, padding_pixels: f32, radius_pixels: f32) -> impl Bundle {
    (
        TabGroup::new(0),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            padding: UiRect::all(px(padding_pixels)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(radius_pixels)),
            ..node
        },
        BackgroundColor(CARD),
        BorderColor::all(BORDER),
        BoxShadow::new(SHADOW, px(0), px(2), px(-1), px(8)),
    )
}

pub(crate) fn header(name: &str, description: &str) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            // why: a long name must not push away what stands beside it
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        children![title(name), muted_text(description)],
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
        BackgroundColor(BORDER),
    )
}

pub(crate) fn spawn_section(card: &mut ChildSpawnerCommands, name: &str) {
    card.spawn(separator());
    card.spawn(label(name));
}

pub(crate) fn spread_row() -> Node {
    Node {
        min_height: px(VALUE_PIXELS),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        column_gap: px(GAP_PIXELS),
        ..default()
    }
}

pub(crate) fn inline_row() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(GAP_PIXELS),
        ..default()
    }
}

pub(crate) fn value_row(name: &str, value: &str) -> impl Bundle {
    (spread_row(), children![muted_text(name), label(value)])
}

pub(crate) fn field(name: &str, key: &str, control: impl Bundle) -> impl Bundle {
    (
        Node {
            min_height: px(CONTROL_PIXELS),
            ..spread_row()
        },
        children![key_label(name, key), control],
    )
}

fn key_label(name: &str, key: &str) -> impl Bundle {
    (inline_row(), children![label(name), key_cap(key)])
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
        BackgroundColor(MUTED),
        children![text(
            key,
            KEY_TEXT_PIXELS,
            FontWeight::MEDIUM,
            MUTED_FOREGROUND
        )],
    )
}

// why: the hover color reaches past the text, which stays in line with the rest of the card
pub(crate) fn bleeding(row: Node) -> Node {
    Node {
        margin: UiRect::horizontal(px(-BLEED_PIXELS)),
        padding: UiRect::horizontal(px(BLEED_PIXELS)),
        border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
        flex_shrink: 0.0,
        ..row
    }
}

pub(crate) fn hover_row(row: Node) -> impl Bundle {
    (
        Variant::Ghost,
        Hovered::default(),
        bleeding(row),
        BackgroundColor(Color::NONE),
    )
}

fn control(variant: Variant, node: Node) -> impl Bundle {
    (
        Button,
        TabIndex(0),
        Hovered::default(),
        variant,
        node,
        BackgroundColor(Color::NONE),
        focus_ring(Color::NONE),
    )
}

fn control_row() -> Node {
    bleeding(Node {
        min_height: px(CONTROL_PIXELS),
        ..spread_row()
    })
}

pub(crate) fn switch(name: &str, key: &str) -> impl Bundle {
    (
        Checkable,
        control(Variant::Ghost, control_row()),
        children![
            key_label(name, key),
            (
                SwitchTrack,
                Node {
                    width: px(SWITCH_WIDTH_PIXELS),
                    padding: UiRect::all(px(1)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(INPUT),
                children![(
                    Node {
                        width: px(THUMB_PIXELS),
                        height: px(THUMB_PIXELS),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(CARD),
                )],
            ),
        ],
    )
}

pub(crate) fn key_button(name: &str, key: &str) -> impl Bundle {
    (
        control(Variant::Ghost, control_row()),
        children![key_label(name, key)],
    )
}

pub(crate) fn switcher_button() -> impl Bundle {
    control(Variant::Ghost, control_row())
}

pub(crate) fn item() -> impl Bundle {
    (
        Checkable,
        control(
            Variant::Item,
            Node {
                min_height: px(CONTROL_PIXELS),
                padding: UiRect::horizontal(px(BLEED_PIXELS)),
                border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
                flex_shrink: 0.0,
                ..inline_row()
            },
        ),
    )
}

pub(crate) fn thumbnail(name: &str) -> impl Bundle + use<> {
    (
        Checkable,
        // why: a screen reader cannot read a picture
        AccessibleLabel::new(name),
        control(
            Variant::Thumbnail,
            Node {
                padding: UiRect::all(px(RING_PIXELS)),
                border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS + RING_PIXELS)),
                ..default()
            },
        ),
    )
}

pub(crate) fn tab_list() -> impl Bundle {
    (
        Node {
            height: px(CONTROL_PIXELS),
            padding: UiRect::all(px(TAB_INSET_PIXELS)),
            border_radius: BorderRadius::all(px(RADIUS_PIXELS)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(MUTED),
    )
}

fn tab_control() -> impl Bundle {
    (
        Checkable,
        control(
            Variant::Tab,
            Node {
                padding: UiRect::horizontal(px(10)),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(RADIUS_PIXELS - TAB_INSET_PIXELS)),
                ..default()
            },
        ),
    )
}

pub(crate) fn tab(name: &str) -> impl Bundle {
    (tab_control(), children![label(name)])
}

pub(crate) fn icon_tab(name: &str, image: Handle<Image>) -> impl Bundle + use<> {
    (
        // why: a screen reader cannot read a picture
        AccessibleLabel::new(name),
        tab_control(),
        children![(
            Node {
                width: px(ICON_PIXELS),
                height: px(ICON_PIXELS),
                ..default()
            },
            ImageNode::new(image).with_color(FOREGROUND),
        )],
    )
}

pub(crate) fn button_group() -> Node {
    Node {
        column_gap: px(4),
        flex_shrink: 0.0,
        ..default()
    }
}

pub(crate) fn small_button(name: &str) -> impl Bundle {
    (
        control(
            Variant::Outline,
            Node {
                height: px(SMALL_CONTROL_PIXELS),
                min_width: px(SMALL_CONTROL_PIXELS),
                padding: UiRect::horizontal(px(6)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
                ..default()
            },
        ),
        BorderColor::all(BORDER),
        children![label(name)],
    )
}

pub(crate) fn slider(name: &str, largest: f32, step: f32) -> impl Bundle {
    let line = |right_pixels, height_pixels| Node {
        position_type: PositionType::Absolute,
        left: px(0),
        right: px(right_pixels),
        height: px(height_pixels),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    (
        // why: a screen reader cannot tell what the slider changes
        AccessibleLabel::new(name),
        Slider {
            track_click: TrackClick::Snap,
            orientation: SliderOrientation::Horizontal,
        },
        SliderRange::new(0.0, largest),
        SliderStep(step),
        SliderPrecision(0),
        TabIndex(0),
        Hovered::default(),
        Variant::Slider,
        Node {
            height: px(SLIDER_PIXELS),
            align_items: AlignItems::Center,
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::NONE),
        focus_ring(Color::NONE),
        children![
            (line(0.0, SLIDER_TRACK_PIXELS), BackgroundColor(INPUT)),
            // why: the thumb travels its own width less than the track
            (
                line(THUMB_PIXELS, THUMB_PIXELS),
                children![(
                    SliderThumb,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(THUMB_PIXELS),
                        height: px(THUMB_PIXELS),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(PRIMARY),
                )],
            ),
        ],
    )
}

pub(crate) fn dial(name: &str, pixels: f32) -> impl Bundle {
    (
        // why: a screen reader cannot read a needle
        AccessibleLabel::new(name),
        control(
            Variant::Ghost,
            Node {
                width: px(pixels),
                height: px(pixels),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
        ),
        BorderColor::all(INPUT),
    )
}

pub(crate) fn icon_space() -> Node {
    Node {
        width: px(KEY_PIXELS),
        height: px(KEY_PIXELS),
        flex_shrink: 0.0,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
        ..default()
    }
}

pub(crate) fn link_button(name: &str) -> impl Bundle + use<> {
    (
        // why: a screen reader cannot read an arrow
        AccessibleLabel::new(name),
        control(Variant::Ghost, icon_space()),
        children![muted_text("↗")],
    )
}

// why: the font has no check mark, so this one is two borders of a turned box
pub(crate) fn check_mark(is_shown: bool) -> impl Bundle {
    let color = if is_shown { FOREGROUND } else { Color::NONE };
    (
        Node {
            width: px(9),
            height: px(5),
            margin: UiRect::horizontal(px(3)),
            border: UiRect {
                left: px(1.5),
                bottom: px(1.5),
                ..default()
            },
            ..default()
        },
        BorderColor::all(color),
        UiTransform::from_rotation(Rot2::degrees(-45.0)),
    )
}

pub(crate) fn swatch(pixels: f32, image: ImageNode) -> impl Bundle {
    (
        Node {
            width: px(pixels),
            height: px(pixels),
            flex_shrink: 0.0,
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(SMALL_RADIUS_PIXELS)),
            ..default()
        },
        BorderColor::all(BORDER),
        image.with_mode(NodeImageMode::Stretch),
    )
}

pub(crate) fn dot(color: Color) -> impl Bundle {
    (
        Node {
            width: px(DOT_PIXELS),
            height: px(DOT_PIXELS),
            flex_shrink: 0.0,
            border_radius: BorderRadius::all(px(3)),
            ..default()
        },
        BackgroundColor(color),
    )
}

pub(crate) fn spawn_scroll_area(
    card: &mut ChildSpawnerCommands,
    max_height: Val,
    position: ScrollPosition,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let frame = Node {
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        min_height: px(0),
        max_height,
        // why: the hover color of a row reaches past the text and would be cut off
        margin: UiRect::horizontal(px(-BLEED_PIXELS)),
        ..default()
    };
    let content = Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(2),
        min_height: px(0),
        padding: UiRect::horizontal(px(BLEED_PIXELS)),
        overflow: Overflow::scroll_y(),
        ..default()
    };
    card.spawn(frame).with_children(|frame| {
        let area = frame
            .spawn((ScrollArea, position, content))
            .with_children(fill)
            .id();
        frame.spawn(scrollbar(area));
    });
}

fn scrollbar(area: Entity) -> impl Bundle {
    (
        Scrollbar::new(
            area,
            ControlOrientation::Vertical,
            SHORTEST_SCROLL_THUMB_PIXELS,
        ),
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
        Button,
        Hovered::default(),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            bottom: px(0),
            width: px(GRIP_PIXELS),
            height: px(GRIP_PIXELS),
            padding: UiRect::all(px(4)),
            align_items: AlignItems::End,
            ..default()
        },
        children![(
            Node {
                width: px(GRIP_MARK_PIXELS),
                height: px(GRIP_MARK_PIXELS),
                border: UiRect {
                    left: px(1.5),
                    bottom: px(1.5),
                    ..default()
                },
                border_radius: BorderRadius::bottom_left(px(SMALL_RADIUS_PIXELS)),
                ..default()
            },
            BorderColor::all(RING),
        )],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_grouped() {
        for (number, text) in [
            (7.4, "7"),
            (999.0, "999"),
            (1234.0, "1,234"),
            (123_456.0, "123,456"),
            (-500.0, "-500"),
            (-4500.0, "-4,500"),
        ] {
            assert_eq!(grouped(number), text);
        }
    }
}
