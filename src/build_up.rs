use crate::{
    house::House,
    paintable::{Finish, Paintable},
    price::{self, Estimate, UnitPrice},
    selection::{Deselect, Selection},
    widget,
};
use bevy::{
    camera::visibility::VisibilitySystems, picking::hover::Hovered, prelude::*, ui::UiSystems,
    ui_widgets::Activate, window::RequestRedraw,
};
use serde::Deserialize;
use std::{collections::HashMap, process::Command};

// why: the manufacturer's layers and the printed drawing differ by up to 2 mm, and f32 sums are not exact
const LARGEST_MISMATCH_METERS: f32 = 0.0021;

const TIMBER_CONDUCTIVITY: f32 = 0.13;
const STEEL_CONDUCTIVITY: f32 = 50.0;
const INNER_SURFACE_RESISTANCE: f32 = 0.13;
const OUTER_SURFACE_RESISTANCE: f32 = 0.04;
// why: air behind a ventilated facade is as still as the air in a room
const VENTILATED_SURFACE_RESISTANCE: f32 = 0.13;

const STEEL_COLOR: Color = Color::srgb(0.27, 0.275, 0.29);
pub(crate) const STUD_COLOR: Color = Color::srgb(0.80, 0.62, 0.40);

const CARD_WIDTH_PIXELS: f32 = 380.0;
const COST_WIDTH_PIXELS: f32 = 60.0;
const SECTION_HEIGHT_PIXELS: f32 = 28.0;
const SECTION_GAP_PIXELS: f32 = 1.0;
const MEMBRANE_PIXELS: f32 = 2.0;
const SWATCH_PIXELS: f32 = 10.0;
const FADED_OPACITY: f32 = 0.3;
const LINK_START: &str = "https://";

#[derive(Component, Deserialize, Debug, Clone)]
#[serde(try_from = "String")]
pub(crate) struct Link(String);

impl TryFrom<String> for Link {
    type Error = String;

    // why: macOS would also open files and apps named in a house file
    fn try_from(address: String) -> Result<Self, String> {
        if address.starts_with(LINK_START) {
            Ok(Self(address))
        } else {
            Err(format!("link {address:?} does not start with {LINK_START}"))
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    name: String,
    link: Option<Link>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RoofLayers {
    pub(crate) gable: Vec<LayerEntry>,
    // why: metal sheets lie on boards and underlay, not on the battens that tiles need
    pub(crate) metal: Vec<LayerEntry>,
    pub(crate) flat: Vec<LayerEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Material {
    name: String,
    fill: Fill,
    link: Option<Link>,
    price: Option<UnitPrice>,
    color: Option<(f32, f32, f32)>,
}

impl Material {
    fn color(&self) -> Color {
        self.color.map_or_else(
            || self.fill.color(),
            |(red, green, blue)| Color::srgb(red, green, blue),
        )
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
enum Fill {
    Wood(f32),
    Board(f32),
    Insulation(f32),
    Ventilated,
    Membrane,
    HeatingPipe,
}

impl Fill {
    // why: a membrane is too thin to count, and pipes lie inside the concrete around them
    fn adds_thickness(self) -> bool {
        !matches!(self, Self::Membrane | Self::HeatingPipe)
    }

    fn conductivity(self) -> Option<f32> {
        match self {
            Self::Wood(conductivity)
            | Self::Board(conductivity)
            | Self::Insulation(conductivity) => Some(conductivity),
            Self::Ventilated | Self::Membrane | Self::HeatingPipe => None,
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Wood(_) => STUD_COLOR,
            Self::Board(_) => Color::srgb(0.71, 0.71, 0.74),
            Self::Insulation(_) => Color::srgb(0.96, 0.84, 0.45),
            Self::Ventilated => Color::srgb(0.76, 0.88, 0.96),
            Self::Membrane => Color::srgb(0.20, 0.20, 0.23),
            Self::HeatingPipe => Color::srgb(0.85, 0.25, 0.20),
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct Studs {
    width: f32,
    spacing: f32,
}

// why: in walls level means horizontal, in roofs along the ridge, and in slabs along plan x
#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum Run {
    #[default]
    Upright,
    Level,
    Both,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Bars {
    pub(crate) width: f32,
    pub(crate) spacing: f32,
    pub(crate) run: Run,
}

#[derive(Deserialize)]
#[serde(rename = "Layer", deny_unknown_fields)]
pub(crate) struct LayerEntry {
    material: String,
    thickness: Option<f32>,
    studs: Option<Studs>,
    // why: battens lie apart, so their price per meter needs the distance between them
    spacing: Option<f32>,
    // why: battens that are as wide as thick need no width
    width: Option<f32>,
    #[serde(default)]
    run: Run,
}

#[derive(Debug, Clone)]
pub(crate) struct MaterialLayer {
    name: String,
    fill: Fill,
    pub(crate) color: Color,
    link: Option<Link>,
    pub(crate) thickness: f32,
    studs: Option<Studs>,
    pub(crate) spacing: Option<f32>,
    width: Option<f32>,
    run: Run,
    pub(crate) price: Option<UnitPrice>,
}

impl LayerEntry {
    fn resolve(
        &self,
        materials: &HashMap<String, Material>,
        leftover: f32,
    ) -> Result<MaterialLayer, String> {
        let key = &self.material;
        let material = materials
            .get(key)
            .ok_or_else(|| format!("has unknown material \"{key}\""))?;
        let Material {
            name,
            fill,
            link,
            price,
            ..
        } = material;
        if fill
            .conductivity()
            .is_some_and(|conductivity| !is_positive(conductivity))
        {
            return Err(format!(
                "has material \"{key}\" with a conductivity that is not positive"
            ));
        }
        if self
            .thickness
            .is_some_and(|thickness| thickness != 0.0 && !is_positive(thickness))
        {
            return Err(format!("has a layer of \"{key}\" with a wrong thickness"));
        }
        if !fill.adds_thickness() && self.thickness != Some(0.0) {
            return Err(format!(
                "has a membrane or pipe \"{key}\" whose thickness is not 0.0"
            ));
        }
        if self.studs.is_some_and(|studs| {
            !is_positive(studs.width) || !is_positive(studs.spacing) || studs.width > studs.spacing
        }) {
            return Err(format!(
                "has a layer of \"{key}\" with studs that do not fit their spacing"
            ));
        }
        if self.spacing.is_some_and(|spacing| !is_positive(spacing)) {
            return Err(format!("has a layer of \"{key}\" with a wrong spacing"));
        }
        if self.width.is_some_and(|width| !is_positive(width)) {
            return Err(format!("has a layer of \"{key}\" with a wrong width"));
        }
        if matches!(price, Some(UnitPrice::Length(_))) && self.spacing.is_none() {
            return Err(format!(
                "has a layer of \"{key}\" with a price per meter but no spacing"
            ));
        }
        Ok(MaterialLayer {
            name: name.clone(),
            fill: *fill,
            color: material.color(),
            link: link.clone(),
            thickness: self.thickness.unwrap_or(leftover),
            studs: self.studs,
            spacing: self.spacing,
            width: self.width,
            run: self.run,
            price: *price,
        })
    }
}

impl MaterialLayer {
    // why: battens and pipes lie apart with nothing between them
    pub(crate) fn is_sheet(&self) -> bool {
        self.spacing.is_none()
    }

    pub(crate) fn bars(&self) -> Option<Bars> {
        let (width, spacing) = match (self.studs, self.spacing) {
            (Some(studs), _) => (studs.width, studs.spacing),
            (None, Some(spacing)) => (self.width.unwrap_or(self.thickness), spacing),
            (None, None) => return None,
        };
        (width > 0.0).then_some(Bars {
            width,
            spacing,
            run: self.run,
        })
    }

    pub(crate) fn stud_share(&self) -> f32 {
        self.studs.map_or(0.0, |studs| studs.width / studs.spacing)
    }

    fn resistance(&self) -> f32 {
        let Some(conductivity) = self.fill.conductivity() else {
            return 0.0;
        };
        self.thickness / conductivity.lerp(TIMBER_CONDUCTIVITY, self.stud_share())
    }
}

fn is_positive(number: f32) -> bool {
    number.is_finite() && number > 0.0
}

pub(crate) fn resolve_layers(
    entries: &[LayerEntry],
    materials: &HashMap<String, Material>,
    wall_thickness: f32,
) -> Result<Vec<MaterialLayer>, String> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let given: f32 = entries.iter().filter_map(|entry| entry.thickness).sum();
    let leftover = wall_thickness - given;
    let layers = entries
        .iter()
        .map(|entry| entry.resolve(materials, leftover))
        .collect::<Result<_, _>>()?;
    let fits = match entries
        .iter()
        .filter(|entry| entry.thickness.is_none())
        .count()
    {
        0 => leftover.abs() <= LARGEST_MISMATCH_METERS,
        1 => is_positive(leftover),
        _ => return Err("has more than one layer without a thickness".into()),
    };
    if fits {
        Ok(layers)
    } else {
        Err(format!(
            "is {} thick, but the given layers add up to {}",
            millimeters(wall_thickness),
            millimeters(given)
        ))
    }
}

// why: only its layers say how thick a roof or slab is, so none can take what the others leave
pub(crate) fn resolve_stack(
    place: &str,
    entries: &[LayerEntry],
    materials: &HashMap<String, Material>,
) -> Result<Vec<MaterialLayer>, String> {
    if entries.iter().any(|entry| entry.thickness.is_none()) {
        return Err(format!("{place} has a layer without a thickness"));
    }
    entries
        .iter()
        .map(|entry| entry.resolve(materials, 0.0))
        .collect::<Result<_, _>>()
        .map_err(|error| format!("{place} {error}"))
}

pub(crate) fn stack_thickness(
    place: &str,
    layers: &[MaterialLayer],
    without_layers: Option<f32>,
) -> Result<f32, String> {
    if layers.is_empty() {
        without_layers.ok_or_else(|| format!("{place} has neither layers nor a thickness"))
    } else {
        Ok(total_thickness(layers))
    }
}

pub(crate) fn heating_pipe_depth(layers: &[MaterialLayer]) -> Option<f32> {
    let pipes = layers
        .iter()
        .position(|layer| layer.fill == Fill::HeatingPipe)?;
    layers.get(..pipes).map(total_thickness)
}

fn total_thickness(layers: &[MaterialLayer]) -> f32 {
    layers.iter().map(|layer| layer.thickness).sum()
}

// why: metal sheets take the place of the boards that a wall type lists as the outermost
pub(crate) fn clad_in_metal(layers: &mut [MaterialLayer]) {
    if let Some(outermost) = layers.first_mut() {
        *outermost = MaterialLayer {
            name: "Standing seam metal".into(),
            fill: Fill::Board(STEEL_CONDUCTIVITY),
            color: STEEL_COLOR,
            link: None,
            studs: None,
            spacing: None,
            price: None,
            ..outermost.clone()
        };
    }
}

// why: the lower limit method of ISO 6946, where heat spreads evenly between studs and insulation
fn u_value(layers: &[MaterialLayer]) -> f32 {
    let is_ventilated = |layer: &MaterialLayer| layer.fill == Fill::Ventilated;
    let outer_surface = if layers.iter().any(is_ventilated) {
        VENTILATED_SURFACE_RESISTANCE
    } else {
        OUTER_SURFACE_RESISTANCE
    };
    let sheltered: f32 = layers
        .iter()
        .rev()
        .take_while(|layer| !is_ventilated(layer))
        .map(MaterialLayer::resistance)
        .sum();
    1.0 / (INNER_SURFACE_RESISTANCE + sheltered + outer_surface)
}

fn is_insulated(layers: &[MaterialLayer]) -> bool {
    layers
        .iter()
        .any(|layer| matches!(layer.fill, Fill::Insulation(_)))
}

fn millimeters(meters: f32) -> String {
    format!("{} mm", (meters * 10_000.0).round() / 10.0)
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
        let (title, layers, faces) = match part {
            Paintable::Wall(number) | Paintable::Lining(number) => {
                let wall = house.walls.get(number)?;
                let faces = if wall.lining.is_some() {
                    Faces::OutdoorsAndRoom
                } else {
                    Faces::Rooms
                };
                ("Layers", wall.layers.as_slice(), faces)
            }
            Paintable::Finish(Finish::Roof | Finish::Trim) => {
                ("Layers", house.gable_layers(), Faces::OutdoorsAndRoom)
            }
            Paintable::Finish(Finish::FlatRoof) => (
                "Flat roof layers",
                house.flat_layers.as_slice(),
                Faces::Outdoors,
            ),
            Paintable::Slab(number) => {
                let slab = house.slabs.get(number)?;
                ("Layers", slab.layers.as_slice(), Faces::Outdoors)
            }
            _ => return None,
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

#[derive(Component)]
struct LayersCard;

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
    app.init_resource::<HoveredLayer>()
        .add_observer(open_link)
        .add_systems(
            PostUpdate,
            (
                show_layers
                    .run_if(
                        resource_changed::<Selection>.or_else(resource_exists_and_changed::<House>),
                    )
                    .after(Deselect)
                    .before(widget::color_buttons)
                    .before(VisibilitySystems::VisibilityPropagate),
                find_hovered_layer,
                highlight_layer,
            )
                .chain()
                .before(UiSystems::Prepare),
        );
}

fn open_link(activated: On<Activate>, links: Query<&Link>) -> Result {
    if let Ok(Link(address)) = links.get(activated.entity) {
        let status = Command::new("open").arg(address).status()?;
        if !status.success() {
            error!("Cannot open {address}: {status}");
        }
    }
    Ok(())
}

pub(crate) fn find_hovered_layer(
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

fn show_layers(
    selection: Res<Selection>,
    house: Option<Res<House>>,
    previous: Query<Entity, With<LayersCard>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // why: the backgrounds of a new card appear one frame late, and the app sleeps until input arrives
    redraw.write(RequestRedraw);
    for card in &previous {
        commands.entity(card).despawn();
    }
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
    commands
        .spawn((
            LayersCard,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(widget::SCREEN_EDGE_PIXELS),
                left: px(widget::SCREEN_EDGE_PIXELS),
                ..default()
            },
        ))
        .with_children(|corner| {
            corner
                .spawn(widget::card(CARD_WIDTH_PIXELS))
                .with_children(|card| match section {
                    Some(section) => fill_with_section(card, &section),
                    None => fill_with_window_parts(card, window_parts),
                });
        });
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
            spawn_link(row, &part.name, part.link.as_ref());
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
            spread_row(),
            Children::spawn(SpawnIter(ends.into_iter().map(widget::muted_text))),
        ));
    }
    for (number, (layer, cost)) in section.layers.iter().zip(&section.costs).enumerate() {
        card.spawn(layer_row(number)).with_children(|row| {
            row.spawn(layer_text(layer));
            row.spawn(cost_text(*cost));
            spawn_link(row, &layer.name, layer.link.as_ref());
        });
    }
    card.spawn(widget::separator());
    let total = total_thickness(section.layers);
    card.spawn(value_row("Total", &millimeters(total)));
    let cost: Estimate = section.costs.iter().copied().sum();
    if cost.euros > 0.0 {
        card.spawn(value_row("Cost of layers", &cost.text()));
    }
    if let Some(u_value) = section.u_value {
        let value = format!("{u_value:.2} W/m²K");
        card.spawn(value_row("U-value, estimated", &value));
    }
}

pub(crate) fn spawn_link(row: &mut ChildSpawnerCommands, name: &str, link: Option<&Link>) {
    if let Some(link) = link {
        row.spawn((
            link.clone(),
            widget::link_icon(&format!("Open {name} in browser")),
        ));
    } else {
        row.spawn(widget::link_icon_space());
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
    let node = if layer.fill.adds_thickness() {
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
    let thickness = if layer.fill.adds_thickness() {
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

pub(crate) fn value_row(name: &str, value: &str) -> impl Bundle {
    (
        spread_row(),
        children![widget::muted_text(name), widget::label(value)],
    )
}

fn spread_row() -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    fn resolve(wall_thickness: f32, layers: &str) -> Result<Vec<MaterialLayer>, String> {
        let options = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let materials = options
            .from_str(
                r#"{
                    "board": Material(name: "Board", fill: Board(0.25)),
                    "wool": Material(name: "Wool", fill: Insulation(0.035)),
                    "air": Material(name: "Air", fill: Ventilated),
                    "film": Material(name: "Film", fill: Membrane),
                    "broken": Material(name: "Broken", fill: Wood(0.0)),
                }"#,
            )
            .unwrap();
        let entries: Vec<LayerEntry> = options.from_str(layers).unwrap();
        resolve_layers(&entries, &materials, wall_thickness)
    }

    #[test]
    fn layer_without_a_thickness_takes_what_is_left() {
        let layers = resolve(
            0.17,
            r#"[(material: "board", thickness: 0.02), (material: "wool"), (material: "board", thickness: 0.03)]"#,
        )
        .unwrap();
        assert!((layers[1].thickness - 0.12).abs() < 1e-5);
    }

    #[test]
    fn layers_may_miss_the_wall_thickness_by_two_millimeters() {
        let layers = r#"[(material: "board", thickness: 0.1)]"#;
        for thickness in [0.098, 0.1, 0.102] {
            assert!(resolve(thickness, layers).is_ok(), "{thickness}");
        }
        let error = resolve(0.103, layers).unwrap_err();
        assert!(
            error.contains("103 mm") && error.contains("100 mm"),
            "{error}"
        );
    }

    #[test]
    fn wrong_layers_are_errors() {
        for (layers, reason) in [
            (r#"[(material: "bord", thickness: 0.1)]"#, "\"bord\""),
            (r#"[(material: "broken", thickness: 0.1)]"#, "conductivity"),
            (r#"[(material: "board", thickness: -0.1)]"#, "thickness"),
            (r#"[(material: "board", thickness: NaN)]"#, "thickness"),
            (
                r#"[(material: "board", thickness: 0.06), (material: "film")]"#,
                "membrane",
            ),
            (r#"[(material: "film", thickness: 0.1)]"#, "membrane"),
            (
                r#"[(material: "board"), (material: "wool")]"#,
                "more than one",
            ),
            (
                r#"[(material: "board", thickness: 0.1), (material: "wool")]"#,
                "100 mm",
            ),
            (
                r#"[(material: "wool", studs: (width: 0.7, spacing: 0.6))]"#,
                "studs",
            ),
        ] {
            let error = resolve(0.1, layers).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn only_web_pages_can_be_linked() {
        assert!(Link::try_from("https://example.com".to_owned()).is_ok());
        for address in ["file:///Applications", "/Applications", "-a Calculator"] {
            assert!(Link::try_from(address.to_owned()).is_err(), "{address}");
        }
    }

    #[test]
    fn ventilated_layer_and_all_outside_it_do_not_insulate() {
        let ventilated = resolve(
            0.3,
            r#"[(material: "wool", thickness: 0.15), (material: "air", thickness: 0.05), (material: "film", thickness: 0), (material: "board", thickness: 0.1)]"#,
        )
        .unwrap();
        assert!((u_value(&ventilated) - 1.0 / (0.13 + 0.4 + 0.13)).abs() < 1e-5);
        let board = resolve(0.1, r#"[(material: "board")]"#).unwrap();
        assert!((u_value(&board) - 1.0 / (0.13 + 0.4 + 0.04)).abs() < 1e-5);
    }

    #[test]
    fn askersund_outer_walls_have_the_expected_u_value() {
        let house = house::parse(include_str!("../houses/askersund.ron")).unwrap();
        let outer: Vec<_> = house
            .walls
            .iter()
            .filter(|wall| wall.lining.is_some() && is_insulated(&wall.layers))
            .collect();
        assert!(!outer.is_empty());
        for wall in outer {
            let value = u_value(&wall.layers);
            assert!((value - 0.163).abs() < 0.001, "{value}");
        }
    }
}
