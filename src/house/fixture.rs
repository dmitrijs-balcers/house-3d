use crate::{
    geometry::{
        outline::Outline,
        placement::{self, on_plan},
        rounded::rounded_block,
    },
    house::{House, HouseRoot, paintable::Paintable},
    installations::{drains::DrainSize, fixture_runs},
    surfaces::surface::{Surface, Surfaces},
};
use bevy::{
    asset::RenderAssetUsages, gltf::GltfLoaderSettings, mesh::GenerateTangentsError,
    platform::collections::HashMap, prelude::*,
};
use serde::Deserialize;
use std::{
    f32::consts::{FRAC_PI_2, FRAC_PI_4},
    iter,
};

const MAX_SIZE_METERS: f32 = 20.0;
const COUNTER_HEIGHT_METERS: f32 = 0.9;
const PANEL_METERS: f32 = 0.02;
const PANEL_GAP_METERS: f32 = 0.01;
const LEG_METERS: f32 = 0.035;
const PLINTH_HEIGHT_METERS: f32 = 0.08;
pub(crate) const PENDANT_BOTTOM_METERS: f32 = 1.75;
const CORD_METERS: f32 = 0.01;
// why: door panels seen from above would only double the edge of their cabinet
const THINNEST_DRAWN_METERS: f32 = PANEL_METERS + 0.001;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fixture {
    kind: FixtureKind,
    at: Vec2,
    size: Option<Vec2>,
    // why: in degrees clockwise on the plan, where 0 puts the back towards the top of the drawing
    #[serde(default)]
    rotation: f32,
    // why: only a hanging fixture needs this
    ceiling: Option<f32>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
enum FixtureKind {
    Armchair,
    Bathtub,
    Bed,
    Chair,
    CoffeeTable,
    Counter,
    Dresser,
    Fridge,
    Hob,
    LaundryTower,
    LoungeChair,
    MediaUnit,
    PendantLamp,
    Plant,
    Shower,
    Sink,
    Sofa,
    Table,
    Television,
    Toilet,
    Wardrobe,
}

pub(crate) struct WaterUse {
    pub(crate) name: &'static str,
    pub(crate) taps: Taps,
    pub(crate) drain: DrainSize,
    // why: where the water pipes end, above the floor
    pub(crate) tap_height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Taps {
    Cold,
    ColdAndHot { hot_liters_per_second: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FixtureProblem {
    NotFinite,
    TooSmall,
    TooLarge,
    FixedSize,
    CeilingMissing,
    CeilingNotUsed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Finish {
    Textured(Surface),
    Plain(Paint),
}

const OAK: Finish = Finish::Textured(Surface::Wood);
const FABRIC: Finish = Finish::Textured(Surface::Fabric);
const STONE: Finish = Finish::Textured(Surface::Concrete);
const DARK_METAL: Finish = Finish::Textured(Surface::Anthracite);
const WHITE: Finish = Finish::Plain(Paint::White);
const PALE_METAL: Finish = Finish::Plain(Paint::PaleMetal);
const BLACK_GLASS: Finish = Finish::Plain(Paint::BlackGlass);
const WATER: Finish = Finish::Plain(Paint::Water);
const LINEN: Finish = Finish::Plain(Paint::Linen);
const SAGE: Finish = Finish::Plain(Paint::Sage);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Paint {
    White,
    PaleMetal,
    BlackGlass,
    Water,
    Linen,
    Sage,
}

impl Paint {
    fn material(self) -> StandardMaterial {
        let (base_color, perceptual_roughness) = match self {
            Self::White => (Color::srgb(0.93, 0.93, 0.92), 0.7),
            Self::PaleMetal => (Color::srgb(0.72, 0.73, 0.74), 0.35),
            Self::BlackGlass => (Color::srgb(0.03, 0.03, 0.035), 0.15),
            Self::Water => (Color::srgb(0.72, 0.84, 0.88), 0.1),
            Self::Linen => (Color::srgb(0.88, 0.86, 0.81), 0.95),
            Self::Sage => (Color::srgb(0.5, 0.54, 0.5), 0.95),
        };
        StandardMaterial {
            base_color,
            perceptual_roughness,
            ..default()
        }
    }
}

pub(crate) struct TopView {
    pub(crate) faces: Vec<(f32, Outline)>,
    pub(crate) strokes: Vec<(Vec2, Vec2)>,
}

enum Shape {
    Parts(Vec<Part>),
    Model(Model),
}

struct Model {
    file: &'static str,
    footprint_center: Vec2,
    bottom: f32,
    cord: Option<Part>,
    from_above: Vec<Part>,
}

impl Model {
    fn transform(&self) -> Transform {
        let center = self.footprint_center;
        Transform::from_xyz(-center.x, self.bottom, -center.y)
    }
}

type MeshKey = ([u32; 3], u32, Finish);

#[derive(Debug, Clone, Copy)]
struct Part {
    min: Vec3,
    max: Vec3,
    finish: Finish,
    rounding: f32,
}

impl Part {
    fn new(footprint: Rect, bottom: f32, top: f32, finish: Finish) -> Self {
        Self {
            min: Vec3::new(footprint.min.x, bottom, footprint.min.y),
            max: Vec3::new(footprint.max.x, top, footprint.max.y),
            finish,
            rounding: 0.0,
        }
    }

    fn rounded(self, rounding: f32) -> Self {
        Self { rounding, ..self }
    }

    fn size(&self) -> Vec3 {
        self.max - self.min
    }

    fn transform(&self) -> Transform {
        Transform::from_translation(self.min.midpoint(self.max))
    }

    fn corners_from_above(&self) -> Vec<Vec2> {
        const STEPS: u8 = 8;
        let half_size = self.size().xz() / 2.0;
        let middle = self.min.midpoint(self.max).xz();
        let corners = [
            Vec2::NEG_ONE,
            Vec2::new(1.0, -1.0),
            Vec2::ONE,
            Vec2::new(-1.0, 1.0),
        ];
        if self.rounding <= 0.0 {
            return corners.map(|corner| middle + corner * half_size).to_vec();
        }
        let radius = self.rounding.min(half_size.min_element() * 0.99);
        let core = half_size - radius;
        corners
            .into_iter()
            .flat_map(|corner| {
                let first = Vec2::from_angle(corner.to_angle() - FRAC_PI_4);
                (0..=STEPS).map(move |step| {
                    let turn = FRAC_PI_2 * f32::from(step) / f32::from(STEPS);
                    middle + corner * core + Vec2::from_angle(turn).rotate(first) * radius
                })
            })
            .collect()
    }

    fn mesh_key(&self) -> MeshKey {
        let size = self.size().to_array().map(f32::to_bits);
        (size, self.rounding.to_bits(), self.finish)
    }

    fn mesh(&self) -> Result<Mesh, GenerateTangentsError> {
        let wrap = |mesh| match self.finish {
            Finish::Textured(surface) => surface.wrap(mesh),
            Finish::Plain(_) => Ok(mesh),
        };
        if self.rounding > 0.0 {
            let (mesh, rounded_normals) = rounded_block(self.size() / 2.0, self.rounding);
            // why: wrapping with the flat side normals keeps the texture continuous around the edges
            Ok(wrap(mesh)?.with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, rounded_normals))
        } else {
            wrap(Cuboid::from_size(self.size()).into())
        }
    }
}

impl Fixture {
    pub(crate) fn water_use(&self) -> Option<WaterUse> {
        self.kind.water_use()
    }

    // why: pipes come out of the floor behind a fixture, beside its back
    pub(crate) fn place_behind(&self, to_right: f32, from_back: f32) -> Vec2 {
        let back = -self.size().y / 2.0;
        placement::placed(&self.transform(), Vec2::new(to_right, back + from_back))
    }

    // why: a lamp above a table or a socket behind a bench does not feed them
    pub(crate) fn uses_electricity(&self) -> bool {
        self.appliance_name().is_some()
    }

    fn appliance_name(&self) -> Option<&'static str> {
        match self.kind {
            FixtureKind::Counter => Some("Kitchen counter"),
            FixtureKind::Fridge => Some("Fridge"),
            FixtureKind::Hob => Some("Hob"),
            FixtureKind::LaundryTower => Some("Washing machine and dryer"),
            FixtureKind::PendantLamp => Some("Pendant lamp"),
            FixtureKind::Television => Some("Television"),
            FixtureKind::Armchair
            | FixtureKind::Bathtub
            | FixtureKind::Bed
            | FixtureKind::Chair
            | FixtureKind::CoffeeTable
            | FixtureKind::Dresser
            | FixtureKind::LoungeChair
            | FixtureKind::MediaUnit
            | FixtureKind::Plant
            | FixtureKind::Shower
            | FixtureKind::Sink
            | FixtureKind::Sofa
            | FixtureKind::Table
            | FixtureKind::Toilet
            | FixtureKind::Wardrobe => None,
        }
    }

    pub(crate) fn name(&self) -> Option<&'static str> {
        let water_user = || self.water_use().map(|water| water.name);
        self.appliance_name().or_else(water_user)
    }

    pub(crate) fn outline(&self) -> Outline {
        placement::footprint(self.transform(), self.size())
    }

    pub(crate) fn bathing_place(&self) -> Option<Outline> {
        matches!(self.kind, FixtureKind::Bathtub | FixtureKind::Shower).then(|| self.outline())
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        self.check()
            .map_err(|problem| format!("{:?} at {} is wrong: {problem:?}", self.kind, self.at))
    }

    fn check(&self) -> Result<(), FixtureProblem> {
        let numbers = [self.at.x, self.at.y, self.rotation];
        if !numbers.into_iter().chain(self.ceiling).all(f32::is_finite) {
            return Err(FixtureProblem::NotFinite);
        }
        let size = self.size();
        if !size.cmple(Vec2::splat(MAX_SIZE_METERS)).all() {
            return Err(FixtureProblem::TooLarge);
        }
        if size.min_element() <= 0.0 {
            return Err(FixtureProblem::TooSmall);
        }
        let hangs = self.kind == FixtureKind::PendantLamp;
        match self.ceiling {
            None if hangs => return Err(FixtureProblem::CeilingMissing),
            Some(_) if !hangs => return Err(FixtureProblem::CeilingNotUsed),
            _ => {}
        }
        let is_solid = |part: &Part| part.size().min_element() > 0.0;
        match self.shape() {
            Shape::Model(_) if self.size.is_some() => Err(FixtureProblem::FixedSize),
            Shape::Parts(parts) if !parts.iter().all(is_solid) => Err(FixtureProblem::TooSmall),
            Shape::Model(_) | Shape::Parts(_) => Ok(()),
        }
    }

    fn size(&self) -> Vec2 {
        self.size.unwrap_or_else(|| self.kind.usual_size())
    }

    fn transform(&self) -> Transform {
        on_plan(self.at, 0.0, self.rotation.to_radians())
    }

    fn footprint(&self) -> Rect {
        centered(Vec2::ZERO, self.size())
    }

    pub(crate) fn top_view(&self) -> TopView {
        let footprint = self.footprint();
        let parts = match self.shape() {
            Shape::Parts(parts) => parts,
            Shape::Model(model) => model.from_above,
        };
        let strokes = if self.kind == FixtureKind::Wardrobe {
            rail_with_hangers(footprint)
        } else {
            Vec::new()
        };
        let transform = self.transform();
        let on_plan =
            |point: Vec2| (transform.transform_point(Vec3::new(point.x, 0.0, point.y))).xz();
        TopView {
            faces: parts
                .iter()
                .filter(|part| part.size().xz().min_element() > THINNEST_DRAWN_METERS)
                .map(|part| {
                    let corners = part.corners_from_above().into_iter().map(on_plan);
                    (part.max.y, Outline::new(corners.collect()))
                })
                .collect(),
            strokes: strokes
                .into_iter()
                .map(|(from, to)| (on_plan(from), on_plan(to)))
                .collect(),
        }
    }

    fn shape(&self) -> Shape {
        let footprint = self.footprint();
        Shape::Parts(match self.kind {
            FixtureKind::Bathtub => bathtub(footprint),
            FixtureKind::Bed => bed(footprint),
            FixtureKind::Chair => chair(footprint),
            FixtureKind::Counter => counter(footprint),
            FixtureKind::Dresser => dresser(footprint),
            FixtureKind::Fridge => fridge(footprint),
            FixtureKind::Hob => hob(footprint),
            FixtureKind::LaundryTower => laundry_tower(footprint),
            FixtureKind::LoungeChair => lounge_chair(footprint),
            FixtureKind::MediaUnit => oak_cabinet(footprint, 0.45, OAK),
            FixtureKind::Shower => shower(footprint),
            FixtureKind::Sink => sink(footprint),
            FixtureKind::Sofa => sofa(footprint),
            FixtureKind::Table => table(footprint),
            FixtureKind::Television => vec![Part::new(footprint, 1.0, 1.66, BLACK_GLASS)],
            FixtureKind::Toilet => toilet(footprint),
            FixtureKind::Wardrobe => oak_cabinet(footprint, 2.1, WHITE),
            FixtureKind::Armchair => {
                return Shape::Model(Model {
                    file: "models/armchair/armchair.gltf",
                    footprint_center: Vec2::new(0.0035, -0.082),
                    bottom: 0.0,
                    cord: None,
                    from_above: lounge_chair(footprint),
                });
            }
            FixtureKind::CoffeeTable => {
                return Shape::Model(Model {
                    file: "models/coffee_table/coffee_table.gltf",
                    footprint_center: Vec2::ZERO,
                    bottom: 0.0,
                    cord: None,
                    from_above: table(footprint),
                });
            }
            FixtureKind::PendantLamp => {
                return Shape::Model(pendant_lamp(self.ceiling.unwrap_or_default()));
            }
            FixtureKind::Plant => {
                return Shape::Model(Model {
                    file: "models/plant_large/plant_large.gltf",
                    footprint_center: Vec2::new(-0.0465, -0.0915),
                    bottom: 0.0,
                    cord: None,
                    from_above: potted_plant_from_above(footprint),
                });
            }
        })
    }
}

impl FixtureKind {
    fn water_use(self) -> Option<WaterUse> {
        let water_use = |name, taps, drain, tap_height| {
            Some(WaterUse {
                name,
                taps,
                drain,
                tap_height,
            })
        };
        // why: flows are from annex 3 of LBN 221-15, rows 2, 4, 6 and 10
        let mixer = |hot_liters_per_second| Taps::ColdAndHot {
            hot_liters_per_second,
        };
        match self {
            Self::Bathtub => water_use("Bathtub", mixer(0.18), DrainSize::Mm50, 0.6),
            Self::LaundryTower => water_use("Washing machine", Taps::Cold, DrainSize::Mm50, 0.6),
            Self::Shower => water_use("Shower", mixer(0.09), DrainSize::Mm50, 1.1),
            Self::Sink => water_use("Sink", mixer(0.09), DrainSize::Mm50, 0.55),
            Self::Toilet => water_use("Toilet", Taps::Cold, DrainSize::Mm110, 0.2),
            Self::Armchair
            | Self::Bed
            | Self::Chair
            | Self::CoffeeTable
            | Self::Counter
            | Self::Dresser
            | Self::Fridge
            | Self::Hob
            | Self::LoungeChair
            | Self::MediaUnit
            | Self::PendantLamp
            | Self::Plant
            | Self::Sofa
            | Self::Table
            | Self::Television
            | Self::Wardrobe => None,
        }
    }

    fn usual_size(self) -> Vec2 {
        let (width, depth) = match self {
            Self::Armchair => (0.821, 0.986),
            Self::Bathtub => (1.7, 0.7),
            Self::Bed => (1.0, 2.15),
            Self::Chair => (0.48, 0.52),
            Self::CoffeeTable => (0.6, 1.202),
            Self::Counter | Self::Fridge | Self::LaundryTower => (0.6, 0.6),
            Self::Dresser => (1.5, 0.5),
            Self::Hob => (0.58, 0.5),
            Self::LoungeChair => (0.75, 0.8),
            Self::MediaUnit => (1.7, 0.4),
            Self::PendantLamp => (0.432, 0.431),
            Self::Plant => (0.701, 0.657),
            Self::Shower => (0.9, 0.9),
            Self::Sink => (0.5, 0.36),
            Self::Sofa => (3.0, 1.88),
            Self::Table => (1.4, 0.6),
            Self::Television => (1.17, 0.05),
            Self::Toilet => (0.38, 0.6),
            Self::Wardrobe => (1.5, 0.6),
        };
        Vec2::new(width, depth)
    }
}

fn split_depth(footprint: Rect, back_depth: f32) -> (Rect, Rect) {
    let border = footprint.min.y + back_depth;
    let back = Rect {
        max: Vec2::new(footprint.max.x, border),
        ..footprint
    };
    let front = Rect {
        min: Vec2::new(footprint.min.x, border),
        ..footprint
    };
    (back, front)
}

fn split_front(footprint: Rect, front_depth: f32) -> (Rect, Rect) {
    split_depth(footprint, footprint.height() - front_depth)
}

fn inset(footprint: Rect, margin: Vec2) -> Rect {
    Rect {
        min: footprint.min + margin,
        max: footprint.max - margin,
    }
}

fn centered(middle: Vec2, size: Vec2) -> Rect {
    Rect {
        min: middle - size / 2.0,
        max: middle + size / 2.0,
    }
}

fn columns(footprint: Rect, max_width: f32) -> Vec<Rect> {
    let count = (1..=u16::MAX)
        .find(|&count| footprint.width() / f32::from(count) <= max_width)
        .unwrap_or(1);
    let width = footprint.width() / f32::from(count);
    (0..count)
        .map(|index| {
            let left = footprint.min.x + width * f32::from(index);
            Rect {
                min: Vec2::new(left, footprint.min.y),
                max: Vec2::new(left + width, footprint.max.y),
            }
        })
        .collect()
}

fn legs(
    footprint: Rect,
    [back_height, front_height]: [f32; 2],
    finish: Finish,
) -> impl Iterator<Item = Part> {
    let Rect { min, max } = inset(footprint, Vec2::splat(LEG_METERS / 2.0));
    [
        (min, back_height),
        (Vec2::new(max.x, min.y), back_height),
        (Vec2::new(min.x, max.y), front_height),
        (max, front_height),
    ]
    .into_iter()
    .map(move |(corner, height)| {
        let leg = centered(corner, Vec2::splat(LEG_METERS));
        Part::new(leg, 0.0, height, finish)
    })
}

fn plinth(footprint: Rect) -> Part {
    const RECESS_METERS: f32 = 0.05;
    let (base, _) = split_front(footprint, RECESS_METERS);
    Part::new(base, 0.0, PLINTH_HEIGHT_METERS, DARK_METAL)
}

fn basin(
    footprint: Rect,
    [bottom, floor, top]: [f32; 3],
    rim: f32,
    [shell, inside]: [Finish; 2],
) -> Vec<Part> {
    let (back, rest) = split_depth(footprint, rim);
    let (middle, front) = split_front(rest, rim);
    let left = Rect {
        max: Vec2::new(middle.min.x + rim, middle.max.y),
        ..middle
    };
    let right = Rect {
        min: Vec2::new(middle.max.x - rim, middle.min.y),
        ..middle
    };
    let mut parts = [back, front, left, right]
        .map(|side| Part::new(side, bottom, top, shell))
        .to_vec();
    parts.push(Part::new(
        inset(middle, Vec2::new(rim, 0.0)),
        bottom,
        floor,
        inside,
    ));
    parts
}

fn front_panels(front: Rect, max_width: f32, rows: &[(f32, f32)], finish: Finish) -> Vec<Part> {
    columns(front, max_width)
        .into_iter()
        .map(|column| inset(column, Vec2::new(PANEL_GAP_METERS / 2.0, 0.0)))
        .flat_map(|panel| {
            rows.iter()
                .map(move |&(bottom, top)| Part::new(panel, bottom, top, finish))
        })
        .collect()
}

fn bathtub(footprint: Rect) -> Vec<Part> {
    basin(footprint, [0.0, 0.42, 0.56], 0.07, [WHITE, WATER])
}

fn bed(footprint: Rect) -> Vec<Part> {
    const HEADBOARD_METERS: f32 = 0.09;
    const PILLOW_ZONE_METERS: f32 = 0.5;
    const THROW_METERS: f32 = 0.5;
    const MAX_PILLOW_ZONE_WIDTH_METERS: f32 = 1.2;
    let (headboard, platform) = split_depth(footprint, HEADBOARD_METERS);
    let mattress = inset(platform, Vec2::splat(0.03));
    let (pillow_zone, duvet) = split_depth(mattress, PILLOW_ZONE_METERS);
    let (_, foot) = split_front(duvet, THROW_METERS + 0.1);
    let (throw, _) = split_depth(foot, THROW_METERS);
    let mut parts = vec![
        Part::new(headboard, 0.0, 0.95, FABRIC).rounded(0.03),
        Part::new(inset(platform, Vec2::splat(0.12)), 0.0, 0.12, DARK_METAL),
        Part::new(platform, 0.12, 0.24, OAK),
        Part::new(mattress, 0.24, 0.44, WHITE).rounded(0.05),
        Part::new(inset(duvet, Vec2::new(-0.02, 0.0)), 0.3, 0.5, LINEN).rounded(0.06),
        Part::new(inset(throw, Vec2::new(-0.025, 0.0)), 0.29, 0.51, SAGE).rounded(0.06),
    ];
    parts.extend(
        columns(pillow_zone, MAX_PILLOW_ZONE_WIDTH_METERS)
            .into_iter()
            .map(|side| Part::new(inset(side, Vec2::splat(0.06)), 0.42, 0.58, WHITE).rounded(0.07)),
    );
    parts
}

fn chair(footprint: Rect) -> Vec<Part> {
    const SEAT_BOTTOM_METERS: f32 = 0.42;
    let (back, _) = split_depth(footprint, LEG_METERS);
    let seat = inset(footprint, Vec2::splat(0.005));
    let mut parts = vec![
        Part::new(seat, SEAT_BOTTOM_METERS, 0.47, FABRIC).rounded(0.02),
        Part::new(back, 0.56, 0.84, FABRIC).rounded(0.015),
    ];
    parts.extend(legs(footprint, [0.6, SEAT_BOTTOM_METERS], DARK_METAL));
    parts
}

fn counter(footprint: Rect) -> Vec<Part> {
    const WORKTOP_BOTTOM_METERS: f32 = COUNTER_HEIGHT_METERS - 0.03;
    const GRIP_METERS: f32 = 0.03;
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![
        plinth(footprint),
        Part::new(body, PLINTH_HEIGHT_METERS, WORKTOP_BOTTOM_METERS, WHITE),
        Part::new(
            footprint,
            WORKTOP_BOTTOM_METERS,
            COUNTER_HEIGHT_METERS,
            STONE,
        ),
    ];
    let doors = [(PLINTH_HEIGHT_METERS, WORKTOP_BOTTOM_METERS - GRIP_METERS)];
    parts.extend(front_panels(front, 0.6, &doors, WHITE));
    parts
}

fn dresser(footprint: Rect) -> Vec<Part> {
    const BODY_BOTTOM_METERS: f32 = 0.14;
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![Part::new(body, BODY_BOTTOM_METERS, 0.8, WHITE)];
    parts.extend(legs(footprint, [BODY_BOTTOM_METERS; 2], DARK_METAL));
    let drawers = [(BODY_BOTTOM_METERS, 0.35), (0.36, 0.57), (0.58, 0.79)];
    parts.extend(front_panels(front, 0.8, &drawers, OAK));
    parts
}

fn fridge(footprint: Rect) -> Vec<Part> {
    const HEIGHT_METERS: f32 = 2.0;
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![
        plinth(footprint),
        Part::new(body, PLINTH_HEIGHT_METERS, HEIGHT_METERS, WHITE),
    ];
    let doors = [(PLINTH_HEIGHT_METERS, 0.7), (0.71, HEIGHT_METERS)];
    parts.extend(front_panels(front, footprint.width(), &doors, WHITE));
    parts
}

fn hob(footprint: Rect) -> Vec<Part> {
    const GLASS_TOP_METERS: f32 = COUNTER_HEIGHT_METERS + 0.01;
    let burner_size = Vec2::splat(footprint.size().min_element() * 0.3);
    let quarter = footprint.size() / 4.0;
    let mut parts = vec![Part::new(
        footprint,
        COUNTER_HEIGHT_METERS,
        GLASS_TOP_METERS,
        BLACK_GLASS,
    )];
    parts.extend(
        [
            quarter,
            -quarter,
            Vec2::new(quarter.x, -quarter.y),
            Vec2::new(-quarter.x, quarter.y),
        ]
        .map(|middle| {
            Part::new(
                centered(middle, burner_size),
                GLASS_TOP_METERS,
                GLASS_TOP_METERS + 0.005,
                PALE_METAL,
            )
        }),
    );
    parts
}

fn laundry_tower(footprint: Rect) -> Vec<Part> {
    const MACHINE_HEIGHT_METERS: f32 = 0.85;
    let (body, front) = split_front(footprint, PANEL_METERS);
    let door = centered(front.center(), Vec2::new(0.34, front.height()));
    [0.0, MACHINE_HEIGHT_METERS + PANEL_GAP_METERS]
        .into_iter()
        .flat_map(|bottom| {
            [
                Part::new(body, bottom, bottom + MACHINE_HEIGHT_METERS, WHITE),
                Part::new(door, bottom + 0.25, bottom + 0.59, BLACK_GLASS),
            ]
        })
        .collect()
}

fn shower(footprint: Rect) -> Vec<Part> {
    const HEAD_HEIGHT_METERS: f32 = 2.05;
    let mut parts = basin(footprint, [0.0, 0.03, 0.06], 0.04, [WHITE, WATER]);
    let (back, _) = split_depth(footprint, 0.4);
    let pipe = Rect {
        min: Vec2::new(-0.015, back.min.y),
        max: Vec2::new(0.015, back.min.y + 0.03),
    };
    let arm = Rect {
        max: Vec2::new(pipe.max.x, back.max.y),
        ..pipe
    };
    let head = centered(Vec2::new(0.0, back.max.y), Vec2::splat(0.25));
    parts.extend([
        Part::new(pipe, 0.06, HEAD_HEIGHT_METERS, PALE_METAL),
        Part::new(
            arm,
            HEAD_HEIGHT_METERS,
            HEAD_HEIGHT_METERS + 0.03,
            PALE_METAL,
        ),
        Part::new(
            head,
            HEAD_HEIGHT_METERS - 0.02,
            HEAD_HEIGHT_METERS,
            PALE_METAL,
        ),
    ]);
    parts
}

fn sink(footprint: Rect) -> Vec<Part> {
    const RIM_METERS: f32 = 0.03;
    const SPOUT_TOP_METERS: f32 = COUNTER_HEIGHT_METERS + 0.25;
    let mut parts = basin(
        footprint,
        [
            COUNTER_HEIGHT_METERS,
            COUNTER_HEIGHT_METERS + 0.01,
            COUNTER_HEIGHT_METERS + 0.05,
        ],
        RIM_METERS,
        [WHITE, PALE_METAL],
    );
    let half_width = RIM_METERS / 2.0;
    let tap = Rect {
        min: Vec2::new(-half_width, footprint.min.y),
        max: Vec2::new(half_width, footprint.min.y + RIM_METERS),
    };
    let spout = Rect {
        max: Vec2::new(half_width, footprint.center().y),
        ..tap
    };
    parts.extend([
        Part::new(
            tap,
            COUNTER_HEIGHT_METERS + 0.05,
            SPOUT_TOP_METERS - RIM_METERS,
            PALE_METAL,
        ),
        Part::new(
            spout,
            SPOUT_TOP_METERS - RIM_METERS,
            SPOUT_TOP_METERS,
            PALE_METAL,
        ),
    ]);
    parts
}

fn lounge_chair(footprint: Rect) -> Vec<Part> {
    const ARM_HEIGHT_METERS: f32 = 0.56;
    const SEAT_BOTTOM_METERS: f32 = 0.26;
    const SEAT_TOP_METERS: f32 = 0.42;
    const RAIL_METERS: f32 = 0.03;
    let Rect { min, max } = footprint;
    let inside = inset(footprint, Vec2::new(LEG_METERS, 0.0));
    let (back, seat) = split_depth(inside, 0.2);
    let left_arm = Rect::new(min.x, min.y, inside.min.x, max.y);
    let right_arm = Rect::new(inside.max.x, min.y, max.x, max.y);
    let mut parts = vec![
        Part::new(
            inside,
            SEAT_BOTTOM_METERS - RAIL_METERS,
            SEAT_BOTTOM_METERS,
            PALE_METAL,
        ),
        Part::new(seat, SEAT_BOTTOM_METERS, SEAT_TOP_METERS, FABRIC).rounded(0.05),
        Part::new(back, SEAT_BOTTOM_METERS, 0.78, FABRIC).rounded(0.06),
    ];
    parts.extend([left_arm, right_arm].map(|arm| {
        Part::new(
            arm,
            ARM_HEIGHT_METERS,
            ARM_HEIGHT_METERS + RAIL_METERS,
            PALE_METAL,
        )
    }));
    parts.extend(legs(footprint, [ARM_HEIGHT_METERS; 2], PALE_METAL));
    parts
}

fn oak_cabinet(footprint: Rect, height: f32, door_finish: Finish) -> Vec<Part> {
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![
        plinth(footprint),
        Part::new(body, PLINTH_HEIGHT_METERS, height, OAK),
    ];
    let doors = [(PLINTH_HEIGHT_METERS, height - PANEL_GAP_METERS)];
    parts.extend(front_panels(front, 0.6, &doors, door_finish));
    parts
}

fn sofa(footprint: Rect) -> Vec<Part> {
    const SEAT_ROW_METERS: f32 = 0.95;
    const BACKREST_METERS: f32 = 0.16;
    const ARM_METERS: f32 = 0.14;
    const BACK_CUSHION_METERS: f32 = 0.2;
    const BASE_METERS: [f32; 2] = [0.06, 0.2];
    const SEAT_TOP_METERS: f32 = 0.42;
    const CUSHION_ROUNDING_METERS: f32 = 0.05;
    let [base_bottom, base_top] = BASE_METERS;
    let Rect { min, max } = footprint;
    let corner = min + SEAT_ROW_METERS;
    let seats = min + BACKREST_METERS;
    let ends = max - ARM_METERS;
    let bases = [
        Rect::new(min.x, min.y, max.x, corner.y),
        Rect::new(min.x, corner.y, corner.x, max.y),
    ];
    let long_seat = Rect::new(seats.x, seats.y, ends.x, corner.y);
    let short_seat = Rect::new(seats.x, corner.y, corner.x, ends.y);
    let long_seats = columns(long_seat, SEAT_ROW_METERS);

    let mut parts = Vec::new();
    for base in bases {
        let feet = inset(base, Vec2::splat(0.08));
        parts.push(Part::new(feet, 0.0, base_bottom, DARK_METAL));
        parts.push(Part::new(base, base_bottom, base_top, FABRIC));
    }
    parts.extend(
        [
            (Rect::new(min.x, min.y, max.x, seats.y), 0.62),
            (Rect::new(min.x, seats.y, seats.x, max.y), 0.62),
            (Rect::new(ends.x, seats.y, max.x, corner.y), 0.54),
            (Rect::new(seats.x, ends.y, corner.x, max.y), 0.54),
        ]
        .map(|(side, top)| Part::new(side, base_top, top, FABRIC).rounded(0.03)),
    );
    parts.extend(long_seats.iter().chain([&short_seat]).map(|&seat| {
        Part::new(seat, base_top, SEAT_TOP_METERS, FABRIC).rounded(CUSHION_ROUNDING_METERS)
    }));
    let long_cushions = long_seats
        .iter()
        .map(|&seat| split_depth(seat, BACK_CUSHION_METERS).0);
    let short_cushion = Rect {
        max: Vec2::new(seats.x + BACK_CUSHION_METERS, short_seat.max.y),
        ..short_seat
    };
    parts.extend(long_cushions.chain([short_cushion]).map(|cushion| {
        Part::new(cushion, SEAT_TOP_METERS, 0.78, FABRIC).rounded(CUSHION_ROUNDING_METERS)
    }));
    let loose_cushion = Vec2::new(0.44, 0.14);
    let front_of_backs = seats.y + BACK_CUSHION_METERS + loose_cushion.y / 2.0;
    parts.extend([(0.26, SAGE), (0.62, LINEN)].map(|(from_arm, finish)| {
        let middle = Vec2::new(ends.x - from_arm, front_of_backs);
        let cushion = centered(middle, loose_cushion * Vec2::new(0.8, 1.0));
        Part::new(cushion, SEAT_TOP_METERS, 0.76, finish).rounded(0.06)
    }));
    parts
}

fn table(footprint: Rect) -> Vec<Part> {
    const TOP_BOTTOM_METERS: f32 = 0.715;
    let mut parts = vec![Part::new(footprint, TOP_BOTTOM_METERS, 0.74, OAK)];
    let frame = inset(footprint, Vec2::splat(0.03));
    parts.extend(legs(frame, [TOP_BOTTOM_METERS; 2], DARK_METAL));
    parts
}

fn toilet(footprint: Rect) -> Vec<Part> {
    let (tank, front) = split_depth(footprint, 0.17);
    let bowl = inset(front, Vec2::new(0.01, 0.0));
    let foot = inset(front, Vec2::new(0.07, 0.05));
    let opening = inset(bowl, Vec2::splat(0.08));
    vec![
        Part::new(tank, 0.0, 0.8, WHITE).rounded(0.02),
        Part::new(foot, 0.0, 0.25, WHITE).rounded(0.05),
        Part::new(bowl, 0.22, 0.42, WHITE).rounded(0.07),
        Part::new(opening, 0.42, 0.425, WATER),
    ]
}

fn potted_plant_from_above(footprint: Rect) -> Vec<Part> {
    let circle = |diameter: f32, top| {
        let square = centered(footprint.center(), Vec2::splat(diameter));
        Part::new(square, 0.0, top, WHITE).rounded(diameter / 2.0)
    };
    let width = footprint.size().min_element();
    vec![
        circle(width, 1.0),
        circle(width * 0.6, 1.1),
        circle(width * 0.2, 1.2),
    ]
}

fn rail_with_hangers(footprint: Rect) -> Vec<(Vec2, Vec2)> {
    const HANGER_SPACING_METERS: f32 = 0.12;
    const HANGER_LENGTH: f32 = 0.6;
    const LEAN_METERS: f32 = 0.02;
    let Rect { min, max } = inset(footprint, Vec2::splat(0.06));
    let middle = footprint.center().y;
    let half_hanger = Vec2::new(LEAN_METERS, footprint.height() * HANGER_LENGTH / 2.0);
    let rail = (Vec2::new(min.x, middle), Vec2::new(max.x, middle));
    let hangers = columns(Rect { min, max }, HANGER_SPACING_METERS)
        .into_iter()
        .map(|column| {
            let hook = Vec2::new(column.center().x, middle);
            (hook - half_hanger, hook + half_hanger)
        });
    iter::once(rail).chain(hangers).collect()
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_fixtures);
}

fn pendant_lamp(ceiling: f32) -> Model {
    const MODEL_BOTTOM_METERS: f32 = 0.221;
    const MODEL_TOP_METERS: f32 = 1.173;
    let lowest_origin = PENDANT_BOTTOM_METERS - MODEL_BOTTOM_METERS;
    let origin = lowest_origin.min(ceiling - MODEL_TOP_METERS);
    let top = origin + MODEL_TOP_METERS;
    let cord = centered(Vec2::ZERO, Vec2::splat(CORD_METERS));
    Model {
        file: "models/pendant_lamp/pendant_lamp.gltf",
        footprint_center: Vec2::ZERO,
        bottom: origin,
        cord: (ceiling - top > CORD_METERS).then(|| Part::new(cord, top, ceiling, DARK_METAL)),
        from_above: Vec::new(),
    }
}

fn spawn_fixtures(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    assets: Res<AssetServer>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let mut shared_meshes = HashMap::<MeshKey, Handle<Mesh>>::new();
    let mut paints = HashMap::new();
    for (number, fixture) in house.fixtures.iter().enumerate() {
        let has_runs = !fixture_runs::of_fixture(number, &house).is_empty();
        let clickable = has_runs.then_some(Paintable::Fixture(number));
        let parts = match fixture.shape() {
            Shape::Parts(parts) => parts,
            Shape::Model(model) => {
                let scene = assets
                    .load_builder()
                    .with_settings(|settings: &mut GltfLoaderSettings| {
                        settings.load_materials = RenderAssetUsages::RENDER_WORLD;
                    })
                    .load(GltfAssetLabel::Scene(0).from_asset(model.file));
                let mut furniture = commands.spawn((
                    WorldAssetRoot(scene),
                    fixture.transform() * model.transform(),
                    ChildOf(root.entity),
                ));
                if let Some(part) = clickable {
                    furniture.insert(part);
                }
                model.cord.into_iter().collect()
            }
        };
        for part in parts {
            let key = part.mesh_key();
            let mesh = if let Some(mesh) = shared_meshes.get(&key) {
                mesh.clone()
            } else {
                let mesh = meshes.add(part.mesh()?);
                shared_meshes.insert(key, mesh.clone());
                mesh
            };
            let material = match part.finish {
                Finish::Textured(surface) => surfaces.material(surface),
                Finish::Plain(paint) => MeshMaterial3d(
                    paints
                        .entry(paint)
                        .or_insert_with(|| materials.add(paint.material()))
                        .clone(),
                ),
            };
            let mut piece = commands.spawn((
                Mesh3d(mesh),
                material,
                fixture.transform() * part.transform(),
                ChildOf(root.entity),
            ));
            if let Some(part) = clickable {
                piece.insert(part);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE_METERS: f32 = 1e-4;

    const PART_KINDS: [FixtureKind; 17] = [
        FixtureKind::Bathtub,
        FixtureKind::Bed,
        FixtureKind::Chair,
        FixtureKind::Counter,
        FixtureKind::Dresser,
        FixtureKind::Fridge,
        FixtureKind::Hob,
        FixtureKind::LaundryTower,
        FixtureKind::LoungeChair,
        FixtureKind::MediaUnit,
        FixtureKind::Shower,
        FixtureKind::Sink,
        FixtureKind::Sofa,
        FixtureKind::Table,
        FixtureKind::Television,
        FixtureKind::Toilet,
        FixtureKind::Wardrobe,
    ];

    const MODEL_KINDS: [FixtureKind; 4] = [
        FixtureKind::Armchair,
        FixtureKind::CoffeeTable,
        FixtureKind::PendantLamp,
        FixtureKind::Plant,
    ];

    fn fixture(kind: FixtureKind, size: Option<Vec2>) -> Fixture {
        Fixture {
            kind,
            at: Vec2::new(2.0, 3.0),
            size,
            rotation: 0.0,
            ceiling: (kind == FixtureKind::PendantLamp).then_some(2.7),
        }
    }

    #[test]
    fn parts_fill_the_footprint_without_leaving_it() {
        for kind in PART_KINDS {
            for scale in [1.0, 1.7] {
                let size = kind.usual_size() * scale;
                let fixture = fixture(kind, Some(size));
                assert_eq!(fixture.check(), Ok(()), "{kind:?}");

                let Shape::Parts(parts) = fixture.shape() else {
                    panic!("{kind:?} is a model");
                };
                let min = parts.iter().map(|part| part.min).reduce(Vec3::min).unwrap();
                let max = parts.iter().map(|part| part.max).reduce(Vec3::max).unwrap();
                assert!(min.y >= 0.0, "{kind:?}");
                assert!(
                    min.xz().abs_diff_eq(-size / 2.0, TOLERANCE_METERS)
                        && max.xz().abs_diff_eq(size / 2.0, TOLERANCE_METERS),
                    "{kind:?}: {min} to {max}"
                );
            }
        }
    }

    #[test]
    fn rotation_turns_the_back_clockwise_on_the_plan() {
        for (rotation, back) in [
            (0.0, Vec2::NEG_Y),
            (90.0, Vec2::X),
            (180.0, Vec2::Y),
            (270.0, Vec2::NEG_X),
        ] {
            let bed = Fixture {
                rotation,
                ..fixture(FixtureKind::Bed, None)
            };
            let world = bed.transform().transform_point(Vec3::NEG_Z).xz();
            assert!(
                world.abs_diff_eq(bed.at + back, TOLERANCE_METERS),
                "{rotation}: {world}"
            );
        }
    }

    #[test]
    fn impossible_sizes_are_rejected() {
        for (size, problem) in [
            (Vec2::new(0.0, 0.6), FixtureProblem::TooSmall),
            (Vec2::new(-1.0, 0.6), FixtureProblem::TooSmall),
            (Vec2::new(1.5, 0.01), FixtureProblem::TooSmall),
            (Vec2::new(f32::INFINITY, 0.6), FixtureProblem::TooLarge),
            (Vec2::new(f32::NAN, 0.6), FixtureProblem::TooLarge),
        ] {
            let wardrobe = fixture(FixtureKind::Wardrobe, Some(size));
            assert_eq!(wardrobe.check(), Err(problem), "{size}");
        }
    }

    #[test]
    fn model_files_exist() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for kind in MODEL_KINDS {
            let fixture = fixture(kind, None);
            assert_eq!(fixture.check(), Ok(()), "{kind:?}");
            let Shape::Model(model) = fixture.shape() else {
                panic!("{kind:?} has parts");
            };
            assert!(assets.join(model.file).is_file(), "{}", model.file);
        }
    }

    #[test]
    fn models_cannot_be_resized() {
        let plant = fixture(FixtureKind::Plant, Some(Vec2::ONE));
        assert_eq!(plant.check(), Err(FixtureProblem::FixedSize));
    }

    #[test]
    fn lamp_cord_reaches_a_high_ceiling_and_a_low_one_needs_no_cord() {
        let high = pendant_lamp(4.0);
        let cord = high.cord.unwrap();
        assert!((cord.max.y - 4.0).abs() < TOLERANCE_METERS);
        assert!(cord.min.y > high.bottom);

        let low = pendant_lamp(2.4);
        assert!(low.cord.is_none());
        assert!(low.bottom < high.bottom, "{} {}", low.bottom, high.bottom);
    }

    #[test]
    fn only_hanging_fixtures_take_a_ceiling() {
        for (kind, ceiling, problem) in [
            (
                FixtureKind::PendantLamp,
                None,
                FixtureProblem::CeilingMissing,
            ),
            (
                FixtureKind::Plant,
                Some(2.7),
                FixtureProblem::CeilingNotUsed,
            ),
        ] {
            let fixture = Fixture {
                ceiling,
                ..fixture(kind, None)
            };
            assert_eq!(fixture.check(), Err(problem), "{kind:?}");
        }
    }

    #[test]
    fn rounded_block_fills_its_size_and_faces_outwards() {
        let half_size = Vec3::new(0.4, 0.1, 0.3);
        for rounding in [0.05, 0.5] {
            let (mesh, normals) = rounded_block(half_size, rounding);
            let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            let positions: Vec<Vec3> = positions
                .as_float3()
                .unwrap()
                .iter()
                .map(|&position| position.into())
                .collect();
            let max = positions.iter().copied().reduce(Vec3::max).unwrap();
            let min = positions.iter().copied().reduce(Vec3::min).unwrap();
            assert!(max.abs_diff_eq(half_size, TOLERANCE_METERS), "{max}");
            assert!(min.abs_diff_eq(-half_size, TOLERANCE_METERS), "{min}");

            let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
            for corners in indices.chunks(3) {
                let [a, b, c] = [corners[0], corners[1], corners[2]].map(|i| positions[i]);
                let facing = (b - a).cross(c - a);
                assert!(facing.dot(normals[corners[0]]) > -1e-6, "{a} {b} {c}");
            }
        }
    }
}
