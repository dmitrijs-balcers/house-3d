use crate::{
    house::House,
    layer::{MaterialLayer, is_insulated, millimeters, total_thickness, u_value},
    link::{self, Link},
    paintable::{Finish, Paintable},
    price::{self, Estimate},
    reveal::{Reveal, Revealed},
    selection::Selection,
    widget,
};
use bevy::{picking::hover::Hovered, prelude::*, ui::UiSystems};
use serde::Deserialize;

const CARD_WIDTH_PIXELS: f32 = 380.0;
const COST_WIDTH_PIXELS: f32 = 60.0;
const SECTION_HEIGHT_PIXELS: f32 = 28.0;
const SECTION_GAP_PIXELS: f32 = 1.0;
const MEMBRANE_PIXELS: f32 = 2.0;
const SWATCH_PIXELS: f32 = 10.0;
const FADED_OPACITY: f32 = 0.3;
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    name: String,
    link: Option<Link>,
}

struct Section<'a> {
    title: &'static str,
    layers: &'a [MaterialLayer],
    costs: Vec<Estimate>,
    ends: Option<[&'static str; 2]>,
    u_value: Option<f32>,
}

impl<'a> Section<'a> {
    fn of(part: Paintable, house: &'a House) -> Option<Self> {
        let layers = part.layers(house);
        let (title, faces) = match part {
            Paintable::Wall(number) | Paintable::Lining(number) => {
                let faces = if house.walls.get(number)?.lining.is_some() {
                    Faces::OutdoorsAndRoom
                } else {
                    Faces::Rooms
                };
                ("Layers", faces)
            }
            Paintable::Finish(Finish::FlatRoof) => ("Flat roof layers", Faces::Outdoors),
            Paintable::Slab(_) => ("Layers", Faces::Outdoors),
            _ => ("Layers", Faces::OutdoorsAndRoom),
        };
        (!layers.is_empty()).then(|| Self {
            title,
            layers,
            costs: price::of_layers(part, house),
            ends: match faces {
                Faces::OutdoorsAndRoom => Some(["Outside", "Inside"]),
                Faces::Outdoors => Some(["Top", "Bottom"]),
                Faces::Rooms => None,
            },
            u_value: (matches!(faces, Faces::OutdoorsAndRoom) && is_insulated(layers))
                .then(|| u_value(layers)),
        })
    }
}

enum Faces {
    OutdoorsAndRoom,
    Outdoors,
    Rooms,
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
#[require(Hovered)]
pub(crate) struct LayerNumber(pub(crate) usize);

#[derive(Resource, Default, PartialEq)]
pub(crate) struct HoveredLayer(pub(crate) Option<LayerNumber>);

#[derive(Component)]
struct LayerPart {
    idle: Color,
    highlighted: Color,
    faded: Color,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<HoveredLayer>().add_systems(
        PostUpdate,
        (
            show_layers.in_set(Reveal),
            find_hovered_layer,
            highlight_layer,
        )
            .chain()
            .before(UiSystems::Prepare),
    );
}

fn find_hovered_layer(
    layers: Query<(&LayerNumber, &Hovered)>,
    mut hovered_layer: ResMut<HoveredLayer>,
) {
    let number = layers
        .iter()
        .find_map(|(number, hovered)| hovered.get().then_some(*number));
    hovered_layer.set_if_neq(HoveredLayer(number));
}

fn highlight_layer(
    hovered: Res<HoveredLayer>,
    mut parts: Query<(&LayerPart, &LayerNumber, &mut BackgroundColor)>,
) {
    for (part, number, mut background) in &mut parts {
        let color = match hovered.0 {
            None => part.idle,
            Some(hovered) if hovered == *number => part.highlighted,
            Some(_) => part.faded,
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

fn show_layers(selection: Res<Selection>, house: Option<Res<House>>, mut commands: Commands) {
    let Some((house, part)) = house.zip(selection.0) else {
        return;
    };
    let section = Section::of(part, &house);
    let window_parts = match part {
        Paintable::Finish(Finish::Frames | Finish::Entrance) => house.window_parts.as_slice(),
        _ => &[],
    };
    if section.is_none() && window_parts.is_empty() {
        return;
    }
    widget::spawn_card(
        &mut commands,
        Revealed,
        Node {
            bottom: px(widget::SCREEN_EDGE_PIXELS),
            left: px(widget::SCREEN_EDGE_PIXELS),
            ..default()
        },
        CARD_WIDTH_PIXELS,
        |card| match section {
            Some(section) => fill_with_section(card, &section),
            None => fill_with_window_parts(card, window_parts),
        },
    );
}

fn fill_with_window_parts(card: &mut ChildSpawnerCommands, parts: &[Part]) {
    card.spawn(widget::title("Windows and front doors"));
    for part in parts {
        card.spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            row.spawn(widget::muted_text(&part.name));
            link::spawn_link(row, &part.name, part.link.as_ref());
        });
    }
}

fn fill_with_section(card: &mut ChildSpawnerCommands, section: &Section) {
    card.spawn(widget::title(section.title));
    card.spawn(section_strip()).with_children(|strip| {
        for (number, layer) in section.layers.iter().enumerate() {
            strip.spawn(section_piece(number, layer));
        }
    });
    if let Some(ends) = section.ends {
        card.spawn((
            widget::spread_row(),
            Children::spawn(SpawnIter(ends.into_iter().map(widget::muted_text))),
        ));
    }
    for (number, (layer, cost)) in section.layers.iter().zip(&section.costs).enumerate() {
        card.spawn(layer_row(number)).with_children(|row| {
            row.spawn(layer_text(layer));
            row.spawn(cost_text(*cost));
            link::spawn_link(row, &layer.name, layer.link.as_ref());
        });
    }
    card.spawn(widget::separator());
    let total = total_thickness(section.layers);
    card.spawn(widget::value_row("Total", &millimeters(total)));
    let cost: Estimate = section.costs.iter().copied().sum();
    if cost.euros > 0.0 {
        card.spawn(widget::value_row("Cost of layers", &cost.text()));
    }
    if let Some(u_value) = section.u_value {
        let value = format!("{u_value:.2} W/m²K");
        card.spawn(widget::value_row("U-value, estimated", &value));
    }
}

fn section_strip() -> Node {
    Node {
        height: px(SECTION_HEIGHT_PIXELS),
        margin: UiRect::vertical(px(4)),
        column_gap: px(SECTION_GAP_PIXELS),
        flex_shrink: 0.0,
        ..default()
    }
}

fn section_piece(number: usize, layer: &MaterialLayer) -> impl Bundle + use<> {
    let node = if layer.adds_thickness() {
        Node {
            flex_basis: px(0),
            // why: shares that add up to less than 1, as meters do, would not fill the strip
            flex_grow: layer.thickness * 1000.0,
            ..default()
        }
    } else {
        Node {
            width: px(MEMBRANE_PIXELS),
            flex_shrink: 0.0,
            ..default()
        }
    };
    let color = layer.color;
    (
        node,
        LayerNumber(number),
        BackgroundColor(color),
        LayerPart {
            idle: color,
            highlighted: color,
            faded: color.with_alpha(FADED_OPACITY),
        },
    )
}

fn layer_row(number: usize) -> impl Bundle {
    (
        widget::row_reaching_past_text(Node {
            align_items: AlignItems::Center,
            column_gap: px(4),
            ..default()
        }),
        LayerNumber(number),
        BackgroundColor(Color::NONE),
        LayerPart {
            idle: Color::NONE,
            highlighted: widget::MUTED_COLOR,
            faded: Color::NONE,
        },
    )
}

fn layer_text(layer: &MaterialLayer) -> impl Bundle {
    let thickness = if layer.adds_thickness() {
        millimeters(layer.thickness)
    } else {
        String::new()
    };
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(8),
            flex_grow: 1.0,
            ..default()
        },
        children![
            (
                Node {
                    width: px(SWATCH_PIXELS),
                    height: px(SWATCH_PIXELS),
                    flex_shrink: 0.0,
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(layer.color),
            ),
            (
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                children![widget::muted_text(&layer.name)],
            ),
            widget::label(&thickness),
        ],
    )
}

fn cost_text(cost: Estimate) -> impl Bundle {
    let text = if cost.euros > 0.0 {
        cost.text()
    } else {
        String::new()
    };
    (
        Node {
            min_width: px(COST_WIDTH_PIXELS),
            justify_content: JustifyContent::FlexEnd,
            flex_shrink: 0.0,
            ..default()
        },
        children![widget::label(&text)],
    )
}
