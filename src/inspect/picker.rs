use crate::{
    house::{House, HouseFile, paintable::Description},
    inspect::selection::{Deselect, Selection},
    surfaces::surface::{Surface, Surfaces},
    ui::widget,
};
use bevy::{
    camera::visibility::VisibilitySystems,
    picking::hover::Hovered,
    prelude::*,
    ui::{Checked, Pressed, UiSystems},
    ui_widgets::{Activate, ScrollArea},
    window::{CursorIcon, PrimaryWindow, RequestRedraw, SystemCursorIcon},
};

// why: the longest name of a wall must fit beside the tabs
const SMALLEST_CARD_PIXELS: Vec2 = Vec2::new(320.0, 130.0);
const SMALLEST_THUMBNAIL_PIXELS: f32 = 40.0;
const LARGEST_THUMBNAIL_PIXELS: f32 = 100.0;
const THUMBNAIL_STEP_PIXELS: f32 = 10.0;
const TEXTURE_ZOOM: f32 = 3.0;

#[derive(Component)]
struct Picker;

#[derive(Component)]
struct Choice(Surface);

#[derive(Resource, Default, Clone, Copy, PartialEq)]
enum Layout {
    #[default]
    List,
    Icons,
}

#[derive(Component)]
struct LayoutTab(Layout);

#[derive(Resource)]
struct ThumbnailSize {
    pixels: f32,
}

impl Default for ThumbnailSize {
    fn default() -> Self {
        Self {
            pixels: f32::midpoint(SMALLEST_THUMBNAIL_PIXELS, LARGEST_THUMBNAIL_PIXELS),
        }
    }
}

impl ThumbnailSize {
    fn grow(&mut self, pixels: f32) {
        self.pixels =
            (self.pixels + pixels).clamp(SMALLEST_THUMBNAIL_PIXELS, LARGEST_THUMBNAIL_PIXELS);
    }
}

#[derive(Component)]
struct Thumbnail;

#[derive(Resource, Default)]
enum CardSize {
    #[default]
    FitsContent,
    Chosen(Vec2),
}

#[derive(Component, Default)]
struct Grip {
    card_at_drag_start: Vec2,
}

#[derive(Component, Clone, Copy)]
enum SizeButton {
    Smaller,
    Larger,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Layout>()
        .init_resource::<ThumbnailSize>()
        .init_resource::<CardSize>()
        .add_observer(repaint)
        .add_observer(switch_layout)
        .add_observer(step_size)
        .add_observer(start_resizing)
        .add_observer(resize)
        .add_systems(
            PostUpdate,
            show_picker
                .run_if(
                    resource_changed::<Selection>
                        .or_else(resource_changed::<Layout>)
                        .or_else(resource_exists_and_changed::<House>),
                )
                .after(Deselect)
                .before(widget::Style)
                .before(VisibilitySystems::VisibilityPropagate)
                .before(UiSystems::Prepare),
        )
        .add_systems(
            PostUpdate,
            (
                resize_thumbnails.run_if(resource_changed::<ThumbnailSize>),
                fit_card,
            )
                .after(show_picker)
                .before(UiSystems::Prepare),
        )
        .add_systems(Update, show_resize_cursor);
}

fn show_picker(
    selection: Res<Selection>,
    layout: Res<Layout>,
    size: Res<ThumbnailSize>,
    house: Option<Res<House>>,
    surfaces: Res<Surfaces>,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    previous: Query<Entity, With<Picker>>,
    scrolled: Query<&ScrollPosition, With<ScrollArea>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    widget::clear(&previous, &mut commands, &mut redraw);
    let Some((house, part)) = house.zip(selection.0) else {
        return;
    };
    let Some((description, current)) = part.describe(&house).zip(part.surface(&house)) else {
        return;
    };
    // why: picking a texture rebuilds the card, which must not lose its place in the list
    let position = scrolled
        .iter()
        .next()
        .filter(|_| !selection.is_changed() && !layout.is_changed())
        .cloned()
        .unwrap_or_default();
    widget::spawn_card(
        &mut commands,
        Picker,
        widget::top_right(),
        SMALLEST_CARD_PIXELS.x,
        |card| {
            spawn_header(card, &description, *layout);
            card.spawn(widget::separator());
            if *layout == Layout::Icons {
                // why: above the icons, the buttons stay under the cursor while the icons grow
                card.spawn(size_row(current.name()));
            }
            widget::spawn_scroll_area(card, auto(), position, |area| {
                let mut choices = area.spawn(match *layout {
                    Layout::List => Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(2),
                        ..default()
                    },
                    Layout::Icons => Node {
                        flex_wrap: FlexWrap::Wrap,
                        flex_shrink: 0.0,
                        ..default()
                    },
                });
                choices.with_children(|choices| {
                    for surface in part.choices(&house) {
                        let look = materials
                            .get(&surfaces.material(surface).0)
                            .map_or_else(Look::default, |material| {
                                look_of(surface, material, &images)
                            });
                        let mut choice = match *layout {
                            Layout::List => choices.spawn(named_choice(surface, look)),
                            Layout::Icons => choices.spawn(icon_choice(surface, look, &size)),
                        };
                        choice.insert_if(Checked, || surface == current);
                    }
                });
            });
            card.spawn((Grip::default(), widget::corner_grip()));
        },
    );
}

#[derive(Default)]
struct Look {
    image: ImageNode,
    stripes: BackgroundGradient,
}

fn look_of(surface: Surface, material: &StandardMaterial, images: &Assets<Image>) -> Look {
    if surface == Surface::StandingSeam {
        return Look {
            image: ImageNode::solid_color(Color::NONE),
            stripes: seam_stripes(material.base_color),
        };
    }
    let image = match &material.base_color_texture {
        None => ImageNode::solid_color(material.base_color),
        Some(texture) => {
            let image = ImageNode::new(texture.clone()).with_color(material.base_color);
            match images.get(texture) {
                Some(size) => image.with_rect(middle_square(size.size_f32())),
                None => image,
            }
        }
    };
    Look { image, ..default() }
}

// why: seams are shapes on the house, so there is no texture to show
fn seam_stripes(sheet: Color) -> BackgroundGradient {
    let bands = [
        (sheet, 0.0, 22.0),
        (sheet.lighter(0.25), 22.0, 28.0),
        (sheet.darker(0.15), 28.0, 34.0),
        (sheet, 34.0, 72.0),
        (sheet.lighter(0.25), 72.0, 78.0),
        (sheet.darker(0.15), 78.0, 84.0),
        (sheet, 84.0, 100.0),
    ];
    let stops = bands
        .into_iter()
        .flat_map(|(color, from, to)| [from, to].map(|at| ColorStop::percent(color, at)))
        .collect();
    BackgroundGradient::from(LinearGradient::to_right(stops))
}

// why: a whole texture in a small square is too fine to show boards, tiles or grain
fn middle_square(texture: Vec2) -> Rect {
    Rect::from_center_size(
        texture / 2.0,
        Vec2::splat(texture.min_element() / TEXTURE_ZOOM),
    )
}

fn spawn_header(card: &mut ChildSpawnerCommands, description: &Description, current: Layout) {
    card.spawn(widget::spread_row()).with_children(|row| {
        row.spawn(widget::header(description.name, description.extent));
        row.spawn(widget::tab_list()).with_children(|tabs| {
            for (layout, name) in [(Layout::List, "List"), (Layout::Icons, "Icons")] {
                tabs.spawn((LayoutTab(layout), widget::tab(name)))
                    .insert_if(Checked, || layout == current);
            }
        });
    });
}

fn named_choice(surface: Surface, look: Look) -> impl Bundle {
    (
        Choice(surface),
        widget::item(),
        children![
            (
                widget::swatch(widget::SWATCH_PIXELS, look.image),
                look.stripes
            ),
            widget::label(surface.name())
        ],
    )
}

fn icon_choice(surface: Surface, look: Look, size: &ThumbnailSize) -> impl Bundle {
    (
        Choice(surface),
        widget::thumbnail(surface.name()),
        children![(
            Thumbnail,
            widget::swatch(size.pixels.round(), look.image),
            look.stripes
        )],
    )
}

fn size_row(surface_name: &str) -> impl Bundle {
    (
        widget::spread_row(),
        children![
            widget::muted_text(surface_name),
            (
                widget::button_group(),
                children![
                    size_button(SizeButton::Smaller),
                    size_button(SizeButton::Larger),
                ],
            ),
        ],
    )
}

fn size_button(button: SizeButton) -> impl Bundle {
    let (name, sign) = match button {
        SizeButton::Smaller => ("Smaller icons", "−"),
        SizeButton::Larger => ("Larger icons", "+"),
    };
    (
        button,
        AccessibleLabel::new(name),
        widget::small_button(sign),
    )
}

fn step_size(
    activated: On<Activate>,
    buttons: Query<&SizeButton>,
    mut size: ResMut<ThumbnailSize>,
) {
    match buttons.get(activated.entity) {
        Ok(SizeButton::Smaller) => size.grow(-THUMBNAIL_STEP_PIXELS),
        Ok(SizeButton::Larger) => size.grow(THUMBNAIL_STEP_PIXELS),
        Err(_) => {}
    }
}

fn start_resizing(
    start: On<PointerDragStart>,
    mut grips: Query<&mut Grip>,
    card: Single<&ComputedNode, With<Picker>>,
) {
    if let Ok(mut grip) = grips.get_mut(start.entity) {
        grip.card_at_drag_start = card.size * card.inverse_scale_factor;
    }
}

fn resize(
    drag: On<PointerDrag>,
    grips: Query<&Grip>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut size: ResMut<CardSize>,
) {
    if let Ok(grip) = grips.get(drag.entity)
        && drag.button == PointerButton::Primary
    {
        let largest = window.size() - 2.0 * widget::SCREEN_EDGE_PIXELS;
        *size = CardSize::Chosen(resized(grip.card_at_drag_start, drag.distance, largest));
    }
}

// why: the card is held at its top right corner, so it grows when the grip moves left or down
fn resized(card: Vec2, dragged: Vec2, largest: Vec2) -> Vec2 {
    (card + Vec2::new(-dragged.x, dragged.y))
        .min(largest)
        .max(SMALLEST_CARD_PIXELS)
        .round()
}

fn show_resize_cursor(
    grips: Query<(&Hovered, Has<Pressed>), With<Grip>>,
    window: Single<(Entity, Option<&CursorIcon>), With<PrimaryWindow>>,
    mut commands: Commands,
) {
    let is_resizing = grips
        .iter()
        .any(|(hovered, pressed)| hovered.get() || pressed);
    let cursor = CursorIcon::System(if is_resizing {
        SystemCursorIcon::NeswResize
    } else {
        SystemCursorIcon::Default
    });
    let (window, current) = *window;
    if current != Some(&cursor) {
        commands.entity(window).insert(cursor);
    }
}

// why: a rebuilt card would lose the grip that is being dragged
fn fit_card(size: Res<CardSize>, mut cards: Query<&mut Node, With<Picker>>) {
    let (width, height) = match *size {
        CardSize::FitsContent => (px(SMALLEST_CARD_PIXELS.x), auto()),
        CardSize::Chosen(size) => (px(size.x), px(size.y)),
    };
    for mut node in &mut cards {
        if (node.width, node.height) != (width, height) {
            (node.width, node.height) = (width, height);
        }
    }
}

fn resize_thumbnails(size: Res<ThumbnailSize>, mut thumbnails: Query<&mut Node, With<Thumbnail>>) {
    for mut node in &mut thumbnails {
        node.width = px(size.pixels.round());
        node.height = px(size.pixels.round());
    }
}

fn switch_layout(activated: On<Activate>, tabs: Query<&LayoutTab>, mut layout: ResMut<Layout>) {
    if let Ok(tab) = tabs.get(activated.entity) {
        layout.set_if_neq(tab.0);
    }
}

fn repaint(
    activated: On<Activate>,
    choices: Query<&Choice>,
    selection: Res<Selection>,
    file: Res<HouseFile>,
) {
    let Some((choice, part)) = choices.get(activated.entity).ok().zip(selection.0) else {
        return;
    };
    // why: the saved file reloads by itself, so the house always shows what the file says
    if let Err(error) = file.repaint(part, choice.0) {
        error!("Cannot save the new surface: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_grows_towards_the_grip_within_its_limits() {
        let (card, largest) = (Vec2::new(300.0, 200.0), Vec2::new(900.0, 600.0));
        for (dragged, expected) in [
            (Vec2::new(-50.0, 40.0), Vec2::new(350.0, 240.0)),
            (Vec2::new(500.0, -500.0), SMALLEST_CARD_PIXELS),
            (Vec2::new(-5000.0, 5000.0), largest),
        ] {
            assert_eq!(resized(card, dragged, largest), expected);
        }
    }
}
