use crate::{
    house::price::{Euros, UnitPrice},
    surfaces::surface::STANDING_SEAM_COLOR,
    ui::link::Link,
};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

// why: the manufacturer's layers and the printed drawing differ by up to 2 mm, and f32 sums are not exact
const LARGEST_MISMATCH_METERS: f32 = 0.0021;

const TIMBER_CONDUCTIVITY: f32 = 0.13;
const STEEL_CONDUCTIVITY: f32 = 50.0;
const INNER_SURFACE_RESISTANCE: f32 = 0.13;
const OUTER_SURFACE_RESISTANCE: f32 = 0.04;
// why: air behind a ventilated facade is as still as the air in a room
const VENTILATED_SURFACE_RESISTANCE: f32 = 0.13;

pub(crate) const STUD_COLOR: Color = Color::srgb(0.80, 0.62, 0.40);

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    pub(crate) name: String,
    pub(crate) link: Option<Link>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RoofLayers {
    pub(crate) gable: Vec<LayerEntry>,
    // why: metal sheets lie on boards and underlay, not on the battens that tiles need
    pub(crate) metal: Vec<LayerEntry>,
    pub(crate) flat: Vec<LayerEntry>,
    pub(crate) ceiling: Vec<LayerEntry>,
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
    pub(crate) name: String,
    fill: Fill,
    pub(crate) color: Color,
    pub(crate) link: Option<Link>,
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
    pub(crate) fn adds_thickness(&self) -> bool {
        self.fill.adds_thickness()
    }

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

pub(crate) fn is_positive(number: f32) -> bool {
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
    let thickness = if layers.is_empty() {
        without_layers.ok_or_else(|| format!("{place} has neither layers nor a thickness"))?
    } else {
        total_thickness(layers)
    };
    if is_positive(thickness) {
        Ok(thickness)
    } else {
        Err(format!("{place} has no possible thickness"))
    }
}

pub(crate) fn heating_pipe_depth(layers: &[MaterialLayer]) -> Option<f32> {
    let pipes = layers
        .iter()
        .position(|layer| layer.fill == Fill::HeatingPipe)?;
    layers.get(..pipes).map(total_thickness)
}

pub(crate) fn thickness_above_insulation(layers: &[MaterialLayer]) -> f32 {
    let above = layers
        .iter()
        .take_while(|layer| !matches!(layer.fill, Fill::Insulation(_)));
    above.map(|layer| layer.thickness).sum()
}

pub(crate) fn total_thickness(layers: &[MaterialLayer]) -> f32 {
    layers.iter().map(|layer| layer.thickness).sum()
}

// why: metal sheets take the place of the boards that a wall type lists as the outermost
pub(crate) fn clad_in_metal(layers: &mut [MaterialLayer], price: Option<Euros>) {
    if let Some(outermost) = layers.first_mut() {
        *outermost = MaterialLayer {
            name: "Standing seam metal".into(),
            fill: Fill::Board(STEEL_CONDUCTIVITY),
            color: STANDING_SEAM_COLOR,
            link: None,
            studs: None,
            spacing: None,
            price: price.map(UnitPrice::Area),
            ..outermost.clone()
        };
    }
}

// why: the lower limit method of ISO 6946, where heat spreads evenly between studs and insulation
pub(crate) fn u_value(layers: &[MaterialLayer]) -> f32 {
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

pub(crate) fn is_insulated(layers: &[MaterialLayer]) -> bool {
    layers
        .iter()
        .any(|layer| matches!(layer.fill, Fill::Insulation(_)))
}

pub(crate) fn millimeters(meters: f32) -> String {
    format!("{} mm", (meters * 10_000.0).round() / 10.0)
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
        let house = house::askersund();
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
