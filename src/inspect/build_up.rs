use crate::{
    house::{
        House,
        layer::{MaterialLayer, Part, is_insulated, millimeters, total_thickness, u_value},
        paintable::{Finish, Paintable},
        price::{self, Estimate},
    },
    inspect::section_title,
    panel::{Page, PanelBody, PanelSystems},
    ui::{
        link,
        widget::{self, grouped},
    },
};
use bevy::{picking::hover::Hovered, prelude::*, ui::UiSystems};

const COST_WIDTH_PIXELS: f32 = 42.0;
const LAYER_ROW_PIXELS: f32 = 23.0;
const SECTION_HEIGHT_PIXELS: f32 = 26.0;
const SECTION_GAP_PIXELS: f32 = 1.0;
const MEMBRANE_PIXELS: f32 = 2.0;
const FADED_OPACITY: f32 = 0.3;

struct Section<'a> {
    title: &'static str,
    layers: &'a [MaterialLayer],
    costs: Vec<Estimate>,
    u_value: Option<f32>,
}

impl<'a> Section<'a> {
    fn of(part: Paintable, house: &'a House) -> Option<Self> {
        let layers = part.layers(house);
        let faces = match part {
            Paintable::Wall(number) | Paintable::Lining(number) => {
                if house.walls.get(number)?.lining.is_some() {
                    Faces::OutdoorsAndRoom
                } else {
                    Faces::Rooms
                }
            }
            Paintable::Finish(Finish::FlatRoof) | Paintable::Slab(_) => Faces::Outdoors,
            Paintable::Floor(_)
            | Paintable::Finish(_)
            | Paintable::Installation(_)
            | Paintable::Fixture(_) => Faces::OutdoorsAndRoom,
        };
        (!layers.is_empty()).then(|| Self {
            title: match faces {
                Faces::OutdoorsAndRoom => "Layers, outside to inside",
                Faces::Outdoors => "Layers, top to bottom",
                Faces::Rooms => "Layers",
            },
            layers,
            costs: price::of_layers(part, house),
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
            show_layers
                .in_set(PanelSystems::Details)
                .run_if(resource_exists::<House>),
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

fn show_layers(page: Res<Page>, house: Res<House>, mut body: PanelBody) {
    let Page::Part(part) = *page else {
        return;
    };
    if let Some(section) = Section::of(part, &house) {
        body.fill(|panel| fill_with_section(panel, &section));
    }
    let has_window_parts = matches!(part, Paintable::Finish(Finish::Frames | Finish::Entrance));
    if has_window_parts && !house.window_parts.is_empty() {
        body.fill(|panel| fill_with_window_parts(panel, &house.window_parts));
    }
}

fn fill_with_window_parts(panel: &mut ChildSpawnerCommands, parts: &[Part]) {
    panel.spawn(section_title("Windows and front doors"));
    for part in parts {
        panel.spawn(layer_row()).with_children(|row| {
            row.spawn(clipped_name(&part.name));
            link::spawn_link(row, &part.name, part.link.as_ref());
        });
    }
}

fn fill_with_section(panel: &mut ChildSpawnerCommands, section: &Section) {
    panel.spawn(section_title(section.title));
    panel.spawn(section_strip()).with_children(|strip| {
        for (number, layer) in section.layers.iter().enumerate() {
            strip.spawn(section_piece(number, layer));
        }
    });
    for (number, (layer, cost)) in section.layers.iter().zip(&section.costs).enumerate() {
        panel
            .spawn((layer_row(), highlighted_row(number)))
            .with_children(|row| {
                row.spawn(widget::dot(layer.color));
                row.spawn(clipped_name(&layer.name));
                if layer.adds_thickness() {
                    row.spawn(widget::small_text(&millimeters(layer.thickness)));
                }
                row.spawn(cost_text(*cost));
                link::spawn_link(row, &layer.name, layer.link.as_ref());
            });
    }
    panel.spawn(widget::separator());
    let total = total_thickness(section.layers);
    panel.spawn(widget::value_row("Thickness", &millimeters(total)));
    if let Some(u_value) = section.u_value {
        let value = format!("{u_value:.2} W/m²K");
        panel.spawn(widget::value_row("U-value, estimated", &value));
    }
}

fn section_strip() -> Node {
    Node {
        height: px(SECTION_HEIGHT_PIXELS),
        margin: UiRect::bottom(px(4)),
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

fn layer_row() -> Node {
    widget::bleeding(Node {
        height: px(LAYER_ROW_PIXELS),
        column_gap: px(6),
        ..widget::inline_row()
    })
}

fn highlighted_row(number: usize) -> impl Bundle {
    (
        LayerNumber(number),
        BackgroundColor(Color::NONE),
        LayerPart {
            idle: Color::NONE,
            highlighted: widget::ACCENT,
            faded: Color::NONE,
        },
    )
}

fn clipped_name(name: &str) -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        children![widget::small_muted_text(name)],
    )
}

// why: the exact text of an estimate is too wide here, and the total says that it is approximate
fn cost_text(cost: Estimate) -> impl Bundle {
    let text = if cost.is_known() {
        format!("€{}", grouped(cost.euros))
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
        children![widget::small_text(&text)],
    )
}
