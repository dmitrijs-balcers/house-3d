use crate::{
    geometry::{
        outline::{Outline, merged},
        polygon::area_around,
    },
    house::{
        Finishes, House, HouseRoot,
        layer::{self, MaterialLayer},
        paintable::{Finish, Paintable, WithoutEdges},
        panel::Panel,
    },
    surfaces::surface::{Surface, Surfaces},
    view::camera::View,
};
use bevy::{
    camera::visibility::VisibilitySystems,
    input::common_conditions::input_just_pressed,
    mesh::{MeshMergeError, VertexAttributeValues},
    prelude::*,
};
use serde::Deserialize;
use std::iter;

const TILE_THICKNESS_METERS: f32 = 0.05;
// why: https://www.toode.lv/en/product/classic-roof-profile/ gives the width and height of the sheet
const SEAM_SPACING_METERS: f32 = 0.48;
const SEAM_HEIGHT_METERS: f32 = 0.035;
const SEAM_WIDTH_METERS: f32 = 0.02;
// why: thick enough not to flicker against the roof between them
const FLAT_FACING_METERS: f32 = 0.002;
// why: from the inside of the walls, the floor and the roof to where the light of the rooms ends
const DEPTH_INTO_WALLS_METERS: f32 = 0.3;
const DEPTH_INTO_ROOF_METERS: f32 = 0.2;
const ROOF_KEY: KeyCode = KeyCode::KeyH;
// why: wall ends and roof edges rarely match exactly in f32
const TOLERANCE_METERS: f32 = 0.001;

#[derive(Deserialize, Debug, Clone)]
pub(crate) enum Roof<Thickness = f32> {
    Gable(Gable<Thickness>),
    Flat(Flat<Thickness>),
    // why: roof trusses leave a cold attic above a level, insulated ceiling
    Ceiling(Ceiling<Thickness>),
}

// why: only a roof without layers gives its thickness, as layers add up to it otherwise
pub(crate) type RoofEntry = Roof<Option<f32>>;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gable<Thickness = f32> {
    ridge: (Vec2, Vec2),
    width: f32,
    eaves: f32,
    pitch: f32,
    overhang: f32,
    // why: across the slope, from the ceiling to the top of the covering
    thickness: Thickness,
    #[serde(default)]
    end: RidgeEnd,
    // why: the side seen from below, which has the color of the trim otherwise
    soffit: Option<Surface>,
}

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
enum RidgeEnd {
    #[default]
    Gable,
    // why: the slopes stop where they meet the equally steep roof of another wing
    Valley,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flat<Thickness = f32> {
    outline: Outline,
    // why: at the first point of the outline, because the roof may slope
    top: f32,
    thickness: Thickness,
    // why: in meters per meter along plan x and y
    #[serde(default)]
    fall: Vec2,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ceiling<Thickness = f32> {
    outline: Outline,
    bottom: f32,
    thickness: Thickness,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RoofProblem {
    NotFinite,
    NoRidge,
    NoWidth,
    NoThickness,
    PitchOutOfRange,
}

impl RoofEntry {
    pub(crate) fn resolve(
        self,
        gable_layers: &[MaterialLayer],
        flat_layers: &[MaterialLayer],
        ceiling_layers: &[MaterialLayer],
    ) -> Result<Roof, String> {
        let roof = match self {
            Self::Gable(gable) => Roof::Gable(Gable {
                thickness: layer::stack_thickness("a roof", gable_layers, gable.thickness)?,
                ridge: gable.ridge,
                width: gable.width,
                eaves: gable.eaves,
                pitch: gable.pitch,
                overhang: gable.overhang,
                end: gable.end,
                soffit: gable.soffit,
            }),
            Self::Flat(flat) => Roof::Flat(Flat {
                thickness: layer::stack_thickness("a roof", flat_layers, flat.thickness)?,
                outline: flat.outline,
                top: flat.top,
                fall: flat.fall,
            }),
            Self::Ceiling(ceiling) => Roof::Ceiling(Ceiling {
                thickness: layer::stack_thickness("a ceiling", ceiling_layers, ceiling.thickness)?,
                outline: ceiling.outline,
                bottom: ceiling.bottom,
            }),
        };
        match roof.check() {
            Ok(()) => Ok(roof),
            Err(problem) => Err(format!("a roof is wrong: {problem:?}")),
        }
    }
}

impl Roof {
    fn check(&self) -> Result<(), RoofProblem> {
        match self {
            Self::Gable(gable) => gable.check(),
            Self::Flat(flat) => flat.check(),
            Self::Ceiling(ceiling) => ceiling.check(),
        }
    }

    fn gable(&self) -> Option<&Gable> {
        match self {
            Self::Gable(gable) => Some(gable),
            Self::Flat(_) | Self::Ceiling(_) => None,
        }
    }

    fn flat(&self) -> Option<&Flat> {
        match self {
            Self::Flat(flat) => Some(flat),
            Self::Gable(_) | Self::Ceiling(_) => None,
        }
    }

    fn ceiling(&self) -> Option<&Ceiling> {
        match self {
            Self::Ceiling(ceiling) => Some(ceiling),
            Self::Gable(_) | Self::Flat(_) => None,
        }
    }

    pub(crate) fn is_ceiling(&self) -> bool {
        self.ceiling().is_some()
    }

    pub(crate) fn infill_above(
        &self,
        from: Vec2,
        to: Vec2,
        base: f32,
        wall_thickness: f32,
    ) -> Option<Outline> {
        match self {
            Self::Gable(gable) => gable
                .raised_to_close_wall(to - from, wall_thickness)
                .infill_above(from, to, base),
            Self::Flat(_) | Self::Ceiling(_) => None,
        }
    }

    pub(crate) fn tiled_area(&self) -> f32 {
        self.gable().map_or(0.0, Gable::tiled_area)
    }

    pub(crate) fn flat_area(&self) -> f32 {
        self.flat().map_or(0.0, |flat| flat.outline.area())
    }

    pub(crate) fn ceiling_area(&self) -> f32 {
        self.ceiling().map_or(0.0, |ceiling| ceiling.outline.area())
    }

    pub(crate) fn ridge_length(&self) -> f32 {
        self.gable().map_or(0.0, Gable::length)
    }

    pub(crate) fn trim_length(&self) -> f32 {
        self.gable().map_or(0.0, Gable::trim_length)
    }

    pub(crate) fn slope_panels(&self) -> Vec<Panel> {
        self.gable()
            .map_or_else(Vec::new, |gable| gable.slope_panels().into())
    }

    pub(crate) fn flat_panel(&self) -> Option<Panel> {
        self.flat().map(|flat| Panel {
            outlines: vec![flat.outline.clone()],
            frame: flat.transform(),
            below: Vec3::NEG_Y,
            steps_along: Vec2::Y,
        })
    }

    pub(crate) fn ceiling_panel(&self) -> Option<Panel> {
        self.ceiling().map(|ceiling| Panel {
            outlines: vec![ceiling.outline.clone()],
            frame: ceiling.transform(),
            below: Vec3::NEG_Y,
            steps_along: Vec2::Y,
        })
    }

    pub(crate) fn top(&self) -> f32 {
        match self {
            Self::Gable(gable) => gable.height_beside_ridge(0.0) + gable.vertical_thickness(),
            Self::Flat(flat) => flat.top,
            Self::Ceiling(ceiling) => ceiling.bottom + ceiling.thickness,
        }
    }

    // why: from the ceiling side to the top of the covering
    pub(crate) fn heights_at(&self, point: Vec2) -> Option<(f32, f32)> {
        let gable = self.gable()?;
        let underside = gable.underside_at(point)?;
        Some((underside, underside + gable.vertical_thickness()))
    }

    pub(crate) fn flat_top_at(&self, point: Vec2) -> Option<f32> {
        let flat = self.flat()?;
        let corner = flat.outline.points().first()?;
        let top = flat.top + flat.fall.dot(point - corner);
        flat.outline.contains(point).then_some(top)
    }

    // why: boxes of 1 m, scaled and turned to fill the rooms up to the slopes
    pub(crate) fn space_below(&self, rooms: Rect) -> Vec<Transform> {
        let rooms = rooms.inflate(DEPTH_INTO_WALLS_METERS);
        match self {
            Self::Gable(gable) => gable.space_below(rooms),
            Self::Flat(flat) => flat.space_below(rooms).into_iter().collect(),
            // why: a roof covers every ceiling
            Self::Ceiling(_) => Vec::new(),
        }
    }

    fn layers(&self, finishes: Finishes) -> Vec<(Finish, Surface, Mesh)> {
        match self {
            Self::Gable(gable) => gable.layers(finishes),
            Self::Flat(flat) => flat
                .layers(finishes)
                .map(|(surface, mesh)| (Finish::FlatRoof, surface, mesh))
                .to_vec(),
            Self::Ceiling(ceiling) => {
                let mesh = ceiling.outline.solid_mesh_below(ceiling.thickness);
                vec![(Finish::Ceiling, finishes.ceiling, mesh)]
            }
        }
    }

    fn seam_mesh(&self, finishes: Finishes) -> Result<Option<Mesh>, MeshMergeError> {
        let (Self::Gable(gable), Surface::StandingSeam) = (self, finishes.roof) else {
            return Ok(None);
        };
        merged(
            gable
                .seams()
                .into_iter()
                .map(|seam| Mesh::from(Cuboid::default()).transformed_by(seam)),
        )
    }

    fn transform(&self) -> Transform {
        match self {
            Self::Gable(gable) => gable.transform(),
            Self::Flat(flat) => flat.transform(),
            Self::Ceiling(ceiling) => ceiling.transform(),
        }
    }
}

impl Ceiling {
    fn check(&self) -> Result<(), RoofProblem> {
        if !(self.bottom.is_finite() && self.thickness.is_finite()) {
            Err(RoofProblem::NotFinite)
        } else if self.thickness <= 0.0 {
            Err(RoofProblem::NoThickness)
        } else {
            Ok(())
        }
    }

    fn transform(&self) -> Transform {
        Transform::from_xyz(0.0, self.bottom + self.thickness, 0.0)
    }
}

fn upright_box(area: Rect, top: f32) -> Transform {
    let size = area.size();
    let height = top + DEPTH_INTO_ROOF_METERS + DEPTH_INTO_WALLS_METERS;
    let middle = area.center();
    Transform::from_xyz(middle.x, height / 2.0 - DEPTH_INTO_WALLS_METERS, middle.y)
        .with_scale(Vec3::new(size.x, height, size.y))
}

impl Flat {
    fn space_below(&self, rooms: Rect) -> Option<Transform> {
        let covered = area_around(self.outline.points().iter().copied())?.intersect(rooms);
        (!covered.is_empty()).then(|| upright_box(covered, self.top - self.thickness))
    }

    fn layers(&self, finishes: Finishes) -> [(Surface, Mesh); 3] {
        let facing = FLAT_FACING_METERS.min(self.thickness / 4.0);
        let layer = |depth: f32, thickness: f32| {
            self.outline
                .solid_mesh_below(thickness)
                .translated_by(Vec3::NEG_Y * depth)
        };
        [
            (finishes.flat_roof, layer(0.0, facing)),
            (finishes.trim, layer(facing, self.thickness - 2.0 * facing)),
            (Surface::DarkTimber, layer(self.thickness - facing, facing)),
        ]
    }

    fn check(&self) -> Result<(), RoofProblem> {
        if !(self.top.is_finite() && self.thickness.is_finite() && self.fall.is_finite()) {
            Err(RoofProblem::NotFinite)
        } else if self.thickness <= 0.0 {
            Err(RoofProblem::NoThickness)
        } else {
            Ok(())
        }
    }

    fn transform(&self) -> Transform {
        let pivot = self.outline.points().first().copied().unwrap_or_default();
        let pivot = Vec3::new(pivot.x, 0.0, pivot.y);
        let upwards = Vec3::new(self.fall.x, 1.0, self.fall.y).normalize();
        let tilt = Quat::from_rotation_arc(Vec3::Y, upwards);
        Transform::from_translation(pivot + Vec3::Y * self.top - tilt * pivot).with_rotation(tilt)
    }
}

impl Gable {
    fn check(&self) -> Result<(), RoofProblem> {
        let (start, end) = self.ridge;
        let numbers = [
            self.width,
            self.eaves,
            self.pitch,
            self.overhang,
            self.thickness,
        ];
        if !(start.is_finite() && end.is_finite() && numbers.iter().all(|n| n.is_finite())) {
            Err(RoofProblem::NotFinite)
        } else if self.length() < TOLERANCE_METERS {
            Err(RoofProblem::NoRidge)
        } else if self.width <= 0.0 {
            Err(RoofProblem::NoWidth)
        } else if self.thickness <= 0.0 {
            Err(RoofProblem::NoThickness)
        } else if self.pitch <= 0.0 || self.pitch >= 90.0 {
            Err(RoofProblem::PitchOutOfRange)
        } else {
            Ok(())
        }
    }

    fn length(&self) -> f32 {
        self.ridge.0.distance(self.ridge.1)
    }

    fn direction(&self) -> Vec2 {
        (self.ridge.1 - self.ridge.0).normalize_or_zero()
    }

    fn rise_per_meter(&self) -> f32 {
        self.pitch.to_radians().tan()
    }

    fn height_beside_ridge(&self, distance: f32) -> f32 {
        self.eaves + (self.width / 2.0 - distance.abs()) * self.rise_per_meter()
    }

    fn vertical_thickness(&self) -> f32 {
        self.thickness / self.pitch.to_radians().cos()
    }

    fn vertical_covering(&self) -> f32 {
        TILE_THICKNESS_METERS.min(self.vertical_thickness() / 2.0)
    }

    fn vertical_structure(&self) -> f32 {
        self.vertical_thickness() - self.vertical_covering()
    }

    // why: a flat wall top cut at the wall's middle would leave a gap under the slope at one face
    fn raised_to_close_wall(&self, wall: Vec2, wall_thickness: f32) -> Self {
        let slope_across_wall = self.direction().dot(wall.normalize_or_zero()).abs();
        let missing = wall_thickness / 2.0 * slope_across_wall * self.rise_per_meter();
        // why: the other face rises above the underside by twice as much and must stay inside the roof
        let hidden_limit = self.vertical_structure() / 2.0;
        Self {
            eaves: self.eaves + missing.min(hidden_limit),
            ..*self
        }
    }

    fn space_below(&self, rooms: Rect) -> Vec<Transform> {
        let frame = self.transform();
        let to_frame = frame.to_matrix().inverse();
        let [first, second] = [rooms.min, rooms.max].map(|corner| {
            to_frame
                .transform_point3(Vec3::new(corner.x, 0.0, corner.y))
                .xz()
        });
        let footprint = Rect::from_center_size(Vec2::ZERO, Vec2::new(self.width, self.length()));
        let covered = Rect::from_corners(first, second).intersect(footprint);
        if covered.is_empty() {
            return Vec::new();
        }
        let pitch = self.pitch.to_radians();
        let below_eaves = upright_box(covered, self.eaves);
        let below_slope = |side: f32, reach: f32| {
            // why: down to the level of the eaves, and on into the box below it
            let depth = reach * pitch.sin() + 2.0 * DEPTH_INTO_ROOF_METERS;
            let length = reach / pitch.cos() + DEPTH_INTO_ROOF_METERS;
            let rotation = Quat::from_rotation_z(-side * pitch);
            let ridge = Vec3::new(0.0, self.height_beside_ridge(0.0), covered.center().y);
            let from_ridge = Vec3::new(
                side * (length / 2.0 - DEPTH_INTO_ROOF_METERS),
                DEPTH_INTO_ROOF_METERS - depth / 2.0,
                0.0,
            );
            Transform::from_translation(ridge + rotation * from_ridge)
                .with_rotation(rotation)
                .with_scale(Vec3::new(length, depth, covered.height()))
        };
        let slopes = [(-1.0, -covered.min.x), (1.0, covered.max.x)]
            .into_iter()
            .filter(|(_, reach)| *reach > 0.0)
            .map(|(side, reach)| below_slope(side, reach));
        iter::once(below_eaves)
            .chain(slopes)
            .map(|space| frame * space)
            .collect()
    }

    fn underside_at(&self, point: Vec2) -> Option<f32> {
        let from_start = point - self.ridge.0;
        let along = self.direction().dot(from_start);
        let beside = self.direction().perp_dot(from_start);
        let covered = (-TOLERANCE_METERS..=self.length() + TOLERANCE_METERS).contains(&along)
            && beside.abs() <= self.width / 2.0 + TOLERANCE_METERS;
        covered.then(|| self.height_beside_ridge(beside))
    }

    fn infill_above(&self, from: Vec2, to: Vec2, base: f32) -> Option<Outline> {
        let line_length = from.distance(to);
        let line_direction = (to - from).normalize_or_zero();
        let along_at_from = self.direction().dot(from - self.ridge.0);
        let along_per_meter = self.direction().dot(line_direction);
        let beside_at_from = self.direction().perp_dot(from - self.ridge.0);
        let beside_per_meter = self.direction().perp_dot(line_direction);

        let below_base = ((base - self.eaves) / self.rise_per_meter()).max(0.0);
        let half_width_above_base = self.width / 2.0 - below_base;
        let part = clip(
            (0.0, line_length),
            along_at_from,
            along_per_meter,
            (0.0, self.length()),
        )?;
        let (first, last) = clip(
            part,
            beside_at_from,
            beside_per_meter,
            (-half_width_above_base, half_width_above_base),
        )?;

        let top = |distance: f32| {
            let height = self.underside_at(from + line_direction * distance)?;
            (height - base > TOLERANCE_METERS).then_some(Vec2::new(distance, height))
        };
        let under_ridge = (beside_per_meter.abs() > f32::EPSILON)
            .then_some(-beside_at_from / beside_per_meter)
            .filter(|&at| at > first + TOLERANCE_METERS && at < last - TOLERANCE_METERS);
        let mut points = vec![Vec2::new(first, base), Vec2::new(last, base)];
        points.extend(
            [Some(last), under_ridge, Some(first)]
                .into_iter()
                .flatten()
                .filter_map(top),
        );
        Outline::try_from(points).ok()
    }

    fn tiled_area(&self) -> f32 {
        let half_width = self.half_width_with_overhang();
        let whole = 2.0 * half_width * self.length_with_overhangs();
        let seen_from_above = match self.end {
            RidgeEnd::Gable => whole,
            // why: the valley cuts off two corners, and covers an equal part of the other wing's roof
            RidgeEnd::Valley => whole - 2.0 * half_width.powi(2),
        };
        seen_from_above / self.pitch.to_radians().cos()
    }

    fn trim_length(&self) -> f32 {
        let half_width = self.half_width_with_overhang();
        let sloped_edge = half_width / self.pitch.to_radians().cos();
        let (gable_ends, eaves) = match self.end {
            RidgeEnd::Gable => (2.0, self.length_with_overhangs()),
            RidgeEnd::Valley => (1.0, self.length_with_overhangs() - half_width),
        };
        2.0 * (gable_ends * sloped_edge + eaves)
    }

    fn cross_section(&self, above_underside: f32, up: f32) -> Outline {
        let half = self.half_width_with_overhang();
        let edge = self.height_beside_ridge(half) + above_underside;
        let ridge = self.height_beside_ridge(0.0) + above_underside;
        Outline::new(vec![
            Vec2::new(-half, edge),
            Vec2::new(0.0, ridge),
            Vec2::new(half, edge),
            Vec2::new(half, edge + up),
            Vec2::new(0.0, ridge + up),
            Vec2::new(-half, edge + up),
        ])
    }

    fn half_width_with_overhang(&self) -> f32 {
        self.width / 2.0 + self.overhang
    }

    fn length_with_overhangs(&self) -> f32 {
        self.length() + 2.0 * self.overhang
    }

    fn layers(&self, finishes: Finishes) -> Vec<(Finish, Surface, Mesh)> {
        let structure = self.vertical_structure();
        let mut layers = vec![
            (Finish::Trim, finishes.trim, self.layer_mesh(0.0, structure)),
            (
                Finish::Roof,
                finishes.roof,
                self.layer_mesh(structure, self.vertical_covering()),
            ),
        ];
        if let Some(soffit) = self.soffit {
            let facing = self.layer_mesh(-FLAT_FACING_METERS, FLAT_FACING_METERS);
            layers.push((Finish::Trim, soffit, facing));
        }
        layers
    }

    fn layer_mesh(&self, above_underside: f32, up: f32) -> Mesh {
        let section = self.cross_section(above_underside, up);
        let mesh = section.upright_solid_mesh(self.length_with_overhangs());
        match self.end {
            RidgeEnd::Gable => mesh,
            RidgeEnd::Valley => cut_to_valley(mesh),
        }
    }

    fn slope_panels(&self) -> [Panel; 2] {
        let pitch = self.pitch.to_radians();
        let half_width = self.half_width_with_overhang();
        let half_length = self.length_with_overhangs() / 2.0;
        let length_at_eaves = match self.end {
            RidgeEnd::Gable => half_length,
            RidgeEnd::Valley => half_length - half_width,
        };
        let slope = half_width / pitch.cos();
        let ridge = self.height_beside_ridge(0.0) + self.vertical_thickness();
        [-1.0, 1.0].map(|side: f32| {
            let downhill = Vec3::new(side * pitch.cos(), -pitch.sin(), 0.0);
            let upwards = Vec3::new(side * pitch.sin(), pitch.cos(), 0.0);
            let along = upwards.cross(downhill);
            let rotation = Quat::from_mat3(&Mat3::from_cols(along, upwards, downhill));
            let outline = [
                (-half_length, 0.0),
                (half_length, 0.0),
                (length_at_eaves, slope),
                (-half_length, slope),
            ]
            .map(|(from_middle, down)| Vec2::new(from_middle * along.z, down));
            Panel {
                outlines: vec![Outline::new(outline.into())],
                frame: self.transform()
                    * Transform::from_xyz(0.0, ridge, 0.0).with_rotation(rotation),
                // why: straight down keeps the layers of both slopes meeting under the ridge
                below: rotation.inverse() * Vec3::NEG_Y / pitch.cos(),
                steps_along: Vec2::X,
            }
        })
    }

    // why: each seam is a box of 1 m, scaled and with its lower half sunk into the roof
    fn seams(&self) -> Vec<Transform> {
        let half_width = self.half_width_with_overhang();
        let half_length = self.length_with_overhangs() / 2.0;
        let above_underside = self.vertical_thickness();
        let pitch = self.pitch.to_radians();
        (0..u16::MAX)
            .map(|number| f32::from(number) * SEAM_SPACING_METERS + SEAM_WIDTH_METERS / 2.0)
            .map(|from_end| from_end - half_length)
            .take_while(|along| *along < half_length)
            .flat_map(|along| {
                let reach = match self.end {
                    RidgeEnd::Gable => half_width,
                    RidgeEnd::Valley => half_width.min(half_length - along),
                };
                let height = self.height_beside_ridge(reach / 2.0) + above_underside;
                let size = Vec3::new(
                    reach / pitch.cos(),
                    2.0 * SEAM_HEIGHT_METERS,
                    SEAM_WIDTH_METERS,
                );
                [-1.0, 1.0].map(|side| {
                    Transform::from_xyz(side * reach / 2.0, height, along)
                        .with_rotation(Quat::from_rotation_z(-side * pitch))
                        .with_scale(size)
                })
            })
            .collect()
    }

    fn transform(&self) -> Transform {
        let middle = self.ridge.0.midpoint(self.ridge.1);
        let direction = self.direction();
        Transform::from_xyz(middle.x, 0.0, middle.y)
            .with_rotation(Quat::from_rotation_y(direction.x.atan2(direction.y)))
    }
}

fn cut_to_valley(mut mesh: Mesh) -> Mesh {
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for [beside_ridge, _, along] in positions {
            if *along > 0.0 {
                *along -= beside_ridge.abs();
            }
        }
    }
    mesh
}

fn clip(
    (first, last): (f32, f32),
    value_at_zero: f32,
    value_per_meter: f32,
    (min, max): (f32, f32),
) -> Option<(f32, f32)> {
    let (first, last) = if value_per_meter.abs() > f32::EPSILON {
        let at_min = (min - value_at_zero) / value_per_meter;
        let at_max = (max - value_at_zero) / value_per_meter;
        (first.max(at_min.min(at_max)), last.min(at_min.max(at_max)))
    } else if (min - TOLERANCE_METERS..=max + TOLERANCE_METERS).contains(&value_at_zero) {
        (first, last)
    } else {
        return None;
    };
    (last - first > TOLERANCE_METERS).then_some((first, last))
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum Roofs {
    #[default]
    Shown,
    Hidden,
}

impl Roofs {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }

    pub(crate) fn visibility_in(self, view: View) -> Visibility {
        match (self, view) {
            (Self::Shown, View::Orbit) => Visibility::Inherited,
            (Self::Hidden, View::Orbit)
            | (Self::Shown | Self::Hidden, View::Plan | View::Wall { .. }) => Visibility::Hidden,
        }
    }
}

#[derive(Component, Default)]
#[require(Visibility)]
pub(crate) struct RoofPart;

pub fn plugin(app: &mut App) {
    app.init_resource::<Roofs>()
        .add_observer(spawn_roofs)
        .add_systems(Update, toggle_roofs.run_if(input_just_pressed(ROOF_KEY)))
        .add_systems(
            PostUpdate,
            show_parts.before(VisibilitySystems::VisibilityPropagate),
        );
}

fn spawn_roofs(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    surfaces: Res<Surfaces>,
) -> Result {
    for roof in &house.roofs {
        for (finish, surface, mesh) in roof.layers(house.finishes) {
            commands.spawn((
                RoofPart,
                Paintable::Finish(finish),
                Mesh3d(meshes.add(surface.wrap(mesh)?)),
                surfaces.material(surface),
                roof.transform(),
                ChildOf(root.entity),
            ));
        }
        if let Some(seams) = roof.seam_mesh(house.finishes)? {
            commands.spawn((
                RoofPart,
                WithoutEdges,
                Paintable::Finish(Finish::Roof),
                Mesh3d(meshes.add(seams)),
                surfaces.material(house.finishes.roof),
                roof.transform(),
                ChildOf(root.entity),
            ));
        }
    }
    Ok(())
}

fn toggle_roofs(mut roofs: ResMut<Roofs>) {
    *roofs = roofs.toggled();
}

// why: runs on every update so parts spawned by a reload also follow the current state
pub(crate) fn show_parts(
    roofs: Res<Roofs>,
    view: Res<View>,
    mut parts: Query<&mut Visibility, With<RoofPart>>,
) {
    for mut visibility in &mut parts {
        visibility.set_if_neq(roofs.visibility_in(*view));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    const GABLE: Gable = Gable {
        ridge: (Vec2::ZERO, Vec2::new(10.0, 0.0)),
        width: 8.0,
        eaves: 2.7,
        pitch: 45.0,
        overhang: 0.5,
        thickness: 0.2,
        end: RidgeEnd::Gable,
        soffit: None,
    };

    #[test]
    fn tiled_area_follows_the_slope_and_ends_at_the_valley() {
        let slope = 2.0_f32.sqrt();
        for (end, seen_from_above) in [
            (RidgeEnd::Gable, 9.0 * 11.0),
            (RidgeEnd::Valley, 9.0 * 11.0 - 2.0 * 4.5 * 4.5),
        ] {
            let area = Gable { end, ..GABLE }.tiled_area();
            assert!((area - seen_from_above * slope).abs() < 1e-3, "{area}");
        }
    }

    #[test]
    fn trim_runs_along_the_eaves_and_open_gable_ends() {
        let sloped_edge = 4.5 * 2.0_f32.sqrt();
        for (end, expected) in [
            (RidgeEnd::Gable, 4.0 * sloped_edge + 2.0 * 11.0),
            (RidgeEnd::Valley, 2.0 * sloped_edge + 2.0 * 6.5),
        ] {
            let length = Gable { end, ..GABLE }.trim_length();
            assert!((length - expected).abs() < 1e-3, "{length}");
        }
    }

    #[test]
    fn seams_run_from_the_ridge_to_the_eaves_or_the_valley() {
        let above_underside = GABLE.vertical_thickness();
        for end in [RidgeEnd::Gable, RidgeEnd::Valley] {
            let seams = Gable { end, ..GABLE }.seams();
            assert_eq!(seams.len(), 2 * 23);
            for seam in seams {
                let along = seam.translation.z;
                let lowest = match end {
                    RidgeEnd::Gable => 4.5,
                    RidgeEnd::Valley => (5.5 - along).min(4.5),
                };
                let mut ends = [-0.5, 0.5].map(|x| seam.transform_point(Vec3::X * x));
                ends.sort_by(|a, b| a.x.abs().total_cmp(&b.x.abs()));
                for (point, beside) in ends.into_iter().zip([0.0, lowest]) {
                    let height = GABLE.height_beside_ridge(beside) + above_underside;
                    assert!((point.x.abs() - beside).abs() < 1e-4, "{point}");
                    assert!((point.y - height).abs() < 1e-4, "{point}");
                }
            }
        }
    }

    #[test]
    fn space_below_a_roof_reaches_the_slopes_but_not_the_outside() {
        let rooms = Rect::new(0.3, -3.7, 9.7, 3.7);
        let spaces = Roof::Gable(GABLE).space_below(rooms);
        let is_inside = |x: f32, height: f32, y: f32| {
            spaces.iter().any(|space| {
                let point = space.to_matrix().inverse();
                let point = point.transform_point3(Vec3::new(x, height, y));
                point.abs().max_element() < 0.5
            })
        };
        for beside in [-3.7, -2.0, 0.0, 2.0, 3.7] {
            let underside = GABLE.height_beside_ridge(beside);
            for height in [0.0, 1.5, 2.7, underside - 0.01] {
                assert!(is_inside(5.0, height, beside), "{beside} {height}");
            }
            let covering = underside + GABLE.vertical_thickness();
            assert!(!is_inside(5.0, covering + 0.1, beside), "{beside}");
        }
        assert!(!is_inside(5.0, 1.0, 4.1));
        assert!(!is_inside(-0.1, 1.0, 0.0));
        assert!(!is_inside(-0.1, 4.0, 0.0));
    }

    fn heights(mesh: &Mesh) -> (f32, f32) {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        positions
            .iter()
            .fold((f32::MAX, f32::MIN), |(min, max), [_, y, _]| {
                (min.min(*y), max.max(*y))
            })
    }

    #[test]
    fn structure_and_covering_together_are_as_thick_as_the_roof() {
        for thickness in [0.01, 0.2, 0.5] {
            let gable = Gable { thickness, ..GABLE };
            let layers = gable.layers(Finishes::default());
            let [(_, _, structure), (_, _, covering)] = layers.as_slice() else {
                panic!("not two layers");
            };
            let eaves = GABLE.height_beside_ridge(4.5);
            let ridge = GABLE.height_beside_ridge(0.0);
            let top = ridge + thickness * 2.0_f32.sqrt();
            assert!((heights(structure).0 - eaves).abs() < 1e-4);
            assert!((heights(covering).1 - top).abs() < 1e-4);

            let flat = Flat {
                outline: Outline::new(vec![Vec2::ZERO, Vec2::X, Vec2::ONE]),
                top: 2.4,
                thickness,
                fall: Vec2::ZERO,
            };
            let [(_, felt), _, (_, ceiling)] = flat.layers(Finishes::default());
            assert!(heights(&felt).1.abs() < 1e-5);
            assert!((heights(&ceiling).0 + thickness).abs() < 1e-5);
        }
    }

    #[test]
    fn layers_under_the_chosen_texture_give_the_thickness() {
        let thickness = |finish: &str, given: &str, layers: &str| {
            house::parse(&format!(
                r#"House(
                    name: "Test",
                    finishes: Finishes(roof: {finish}),
                    materials: {{ "board": Material(name: "Board", fill: Board(1)) }},
                    walls: [],
                    roofs: [Gable(ridge: ((0, 0), (10, 0)), width: 8, eaves: 3, pitch: 28, overhang: 0, {given})],
                    roof_layers: RoofLayers({layers}),
                )"#
            ))
            .map(|house| match house.roofs[0] {
                Roof::Gable(gable) => gable.thickness,
                Roof::Flat(_) | Roof::Ceiling(_) => panic!("not a gable roof"),
            })
            .map_err(|error| error.to_string())
        };
        let layers = r#"gable: [Layer(material: "board", thickness: 0.5)], metal: [Layer(material: "board", thickness: 0.4)]"#;
        assert_eq!(thickness("RoofTiles", "", layers), Ok(0.5));
        assert_eq!(thickness("StandingSeam", "", layers), Ok(0.4));
        assert_eq!(thickness("RoofTiles", "thickness: 0.3", ""), Ok(0.3));
        let error = thickness("RoofTiles", "", "").unwrap_err();
        assert!(error.contains("thickness"), "{error}");
    }

    fn assert_infill(from: (f32, f32), to: (f32, f32), base: f32, expected: &[(f32, f32)]) {
        let profile = GABLE.infill_above(from.into(), to.into(), base).unwrap();
        let points = profile.points();
        assert_eq!(points.len(), expected.len(), "{points:?}");
        for (point, &expected) in points.iter().zip(expected) {
            assert!(point.abs_diff_eq(expected.into(), 1e-4), "{points:?}");
        }
    }

    #[test]
    fn ridge_height_follows_width_and_pitch() {
        assert!((GABLE.height_beside_ridge(0.0) - 6.7).abs() < 1e-4);
        let shallow = Gable {
            pitch: 28.0,
            width: 8.2,
            ..GABLE
        };
        assert!((shallow.height_beside_ridge(0.0) - 4.88).abs() < 1e-3);
    }

    #[test]
    fn underside_slopes_down_to_the_eaves_at_the_wall_faces() {
        for (point, expected) in [
            ((5.0, 0.0), Some(6.7)),
            ((5.0, 1.0), Some(5.7)),
            ((5.0, -1.0), Some(5.7)),
            ((0.0, 4.0), Some(2.7)),
            ((10.0, -4.0), Some(2.7)),
            ((5.0, 4.1), None),
            ((-0.1, 0.0), None),
            ((10.1, 0.0), None),
        ] {
            let height = GABLE.underside_at(point.into());
            assert_eq!(height.is_some(), expected.is_some(), "{point:?}");
            let difference = height.unwrap_or_default() - expected.unwrap_or_default();
            assert!(difference.abs() < 1e-4, "{point:?}: {height:?}");
        }
    }

    #[test]
    fn wall_across_the_ridge_peaks_under_it() {
        let (from, to) = ((2.0, -4.0), (2.0, 4.0));
        assert_infill(from, to, 2.7, &[(0.0, 2.7), (8.0, 2.7), (4.0, 6.7)]);
        assert_infill(from, to, 3.7, &[(1.0, 3.7), (7.0, 3.7), (4.0, 6.7)]);
        assert_infill(
            from,
            to,
            2.0,
            &[(0.0, 2.0), (8.0, 2.0), (8.0, 2.7), (4.0, 6.7), (0.0, 2.7)],
        );
    }

    #[test]
    fn wall_along_the_ridge_gets_a_flat_top_under_the_covered_part() {
        assert_infill(
            (-2.0, 1.0),
            (12.0, 1.0),
            2.7,
            &[(2.0, 2.7), (12.0, 2.7), (12.0, 5.7), (2.0, 5.7)],
        );
    }

    #[test]
    fn wall_top_reaches_the_slope_at_both_faces_but_stays_inside_the_roof() {
        for (wall, thickness, expected_rise) in [
            (Vec2::X, 0.2, 0.1),
            (Vec2::NEG_X, 0.2, 0.1),
            (Vec2::Y, 0.2, 0.0),
            (Vec2::X, 5.0, GABLE.vertical_structure() / 2.0),
        ] {
            let raised = GABLE.raised_to_close_wall(wall, thickness);
            let rise = raised.eaves - GABLE.eaves;
            assert!((rise - expected_rise).abs() < 1e-4, "{wall}: {rise}");
        }
    }

    #[test]
    fn diagonal_wall_is_cut_where_the_roof_ends() {
        let step = std::f32::consts::SQRT_2;
        assert_infill(
            (-1.0, -3.0),
            (3.0, 1.0),
            2.7,
            &[
                (step, 2.7),
                (4.0 * step, 2.7),
                (4.0 * step, 5.7),
                (3.0 * step, 6.7),
                (step, 4.7),
            ],
        );
    }

    #[test]
    fn wall_reaching_the_roof_needs_no_infill() {
        for (from, to, base) in [
            ((2.0, -4.0), (2.0, 4.0), 6.7),
            ((2.0, -4.0), (2.0, 4.0), 9.0),
            ((0.0, 4.0), (10.0, 4.0), 2.7),
            ((0.0, 5.0), (10.0, 5.0), 2.0),
            ((11.0, -4.0), (11.0, 4.0), 2.0),
        ] {
            let profile = GABLE.infill_above(from.into(), to.into(), base);
            assert!(profile.is_none(), "{from:?} {to:?} {base}: {profile:?}");
        }
    }

    #[test]
    fn sloping_flat_roof_keeps_its_first_point_and_falls_as_given() {
        let roof = Flat {
            outline: Outline::new(vec![
                Vec2::new(10.0, 6.0),
                Vec2::new(14.0, 6.0),
                Vec2::new(14.0, 12.0),
            ]),
            top: 2.4,
            thickness: 0.2,
            fall: Vec2::new(0.0, -0.05),
        };
        for (plan, expected) in [((10.0, 6.0), 2.4), ((14.0, 6.0), 2.4), ((14.0, 12.0), 2.7)] {
            let (x, z) = plan;
            let world = roof.transform().transform_point(Vec3::new(x, 0.0, z));
            assert!(
                world.abs_diff_eq(Vec3::new(x, expected, z), 0.01),
                "{world}"
            );
        }
    }

    #[test]
    fn valley_shortens_the_eaves_but_not_the_ridge() {
        let wing = Gable {
            end: RidgeEnd::Valley,
            ..GABLE
        };
        let half_length = wing.length() / 2.0 + wing.overhang;
        for (_, _, mesh) in wing.layers(Finishes::default()) {
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing positions");
            };
            for [x, _, z] in positions.iter().filter(|[_, _, z]| *z > 0.0) {
                assert!((z - (half_length - x.abs())).abs() < 1e-4, "{x}: {z}");
            }
        }
    }

    #[test]
    fn impossible_gables_are_rejected() {
        for (gable, problem) in [
            (
                Gable {
                    ridge: (Vec2::ONE, Vec2::ONE),
                    ..GABLE
                },
                RoofProblem::NoRidge,
            ),
            (
                Gable {
                    width: 0.0,
                    ..GABLE
                },
                RoofProblem::NoWidth,
            ),
            (
                Gable {
                    thickness: -0.1,
                    ..GABLE
                },
                RoofProblem::NoThickness,
            ),
            (
                Gable {
                    pitch: 0.0,
                    ..GABLE
                },
                RoofProblem::PitchOutOfRange,
            ),
            (
                Gable {
                    pitch: 90.0,
                    ..GABLE
                },
                RoofProblem::PitchOutOfRange,
            ),
            (
                Gable {
                    eaves: f32::NAN,
                    ..GABLE
                },
                RoofProblem::NotFinite,
            ),
        ] {
            assert_eq!(gable.check(), Err(problem), "{gable:?}");
        }
        assert_eq!(GABLE.check(), Ok(()));
    }
}
