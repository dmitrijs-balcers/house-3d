use crate::{
    geometry::{
        outline::{Outline, merged, strip_corners},
        placement::on_plan,
        polygon::pairs,
        tube,
    },
    house::{
        House, HouseRoot,
        layer::{self, LayerEntry, Material, MaterialLayer, is_positive},
        opening::{Hole, Opening, Side},
        paintable::{Paintable, WithoutEdges},
        panel::Panel,
        price::Euros,
        roof::{Roof, RoofPart},
    },
    surfaces::surface::{Surface, Surfaces},
};
use bevy::{
    mesh::{GenerateTangentsError, MeshMergeError},
    prelude::*,
};
use serde::Deserialize;
use std::{
    cmp::Ordering,
    collections::HashMap,
    f32::consts::{FRAC_PI_2, PI},
    iter,
};

const LINING_METERS: f32 = 0.015;
const SEAM_SPACING_METERS: f32 = 0.45;
const SEAM_SIZE_METERS: f32 = 0.025;
// why: touching openings and wall ends rarely match exactly in f32
const FIT_TOLERANCE_METERS: f32 = 0.001;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WallRole {
    Exterior,
    LoadBearing,
    Partition,
    // why: a wall that stands outdoors on both sides, such as a porch wall
    Outdoor,
}

impl WallRole {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Exterior => "Exterior wall",
            Self::LoadBearing => "Load-bearing interior wall",
            Self::Partition => "Non-load-bearing interior wall",
            Self::Outdoor => "Outdoor wall",
        }
    }

    pub(crate) fn is_between_rooms(self) -> bool {
        match self {
            Self::LoadBearing | Self::Partition => true,
            Self::Exterior | Self::Outdoor => false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Wall {
    pub(crate) role: Option<WallRole>,
    start: Vec2,
    end: Vec2,
    thickness: f32,
    height: f32,
    pub(crate) surface: Surface,
    pub(crate) lining: Option<Side>,
    pub(crate) lining_surface: Surface,
    pub(crate) layers: Vec<MaterialLayer>,
    openings: Vec<Opening>,
}

#[derive(Deserialize)]
#[serde(rename = "Wall", deny_unknown_fields)]
pub(crate) struct WallEntry {
    start: Vec2,
    end: Vec2,
    #[serde(rename = "type")]
    type_name: Option<String>,
    thickness: Option<f32>,
    height: Option<f32>,
    surface: Option<Surface>,
    // why: the side that shows the surface of the room instead of the wall's own surface
    lining: Option<Side>,
    lining_surface: Option<Surface>,
    #[serde(default)]
    openings: Vec<Opening>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct WallType {
    role: Option<WallRole>,
    thickness: Option<f32>,
    height: Option<f32>,
    surface: Option<Surface>,
    // why: from outside to inside, the order in which manufacturers list them
    #[serde(default)]
    layers: Vec<LayerEntry>,
}

impl WallEntry {
    pub(crate) fn resolve(
        self,
        types: &HashMap<String, WallType>,
        materials: &HashMap<String, Material>,
        house_height: Option<f32>,
        metal_price: Option<Euros>,
    ) -> Result<Wall, String> {
        let place = format!("the wall from {} to {}", self.start, self.end);
        let untyped = WallType::default();
        let wall_type = match self.type_name {
            None => &untyped,
            Some(name) => types
                .get(&name)
                .ok_or_else(|| format!("{place} has unknown type \"{name}\""))?,
        };
        let thickness = self
            .thickness
            .or(wall_type.thickness)
            .ok_or_else(|| format!("{place} has no thickness"))?;
        let height = self
            .height
            .or(wall_type.height)
            .or(house_height)
            .ok_or_else(|| format!("{place} has no height"))?;
        let thinnest = self.lining.map_or(0.0, |_| LINING_METERS);
        if ![self.start.distance(self.end), height, thickness - thinnest]
            .into_iter()
            .all(is_positive)
        {
            return Err(format!("{place} has no size"));
        }
        let surface = self
            .surface
            .or(wall_type.surface)
            .unwrap_or(Surface::Plaster);
        let mut layers = layer::resolve_layers(&wall_type.layers, materials, thickness)
            .map_err(|error| format!("{place} {error}"))?;
        if surface == Surface::StandingSeam {
            layer::clad_in_metal(&mut layers, metal_price);
        }
        Ok(Wall {
            role: wall_type.role,
            start: self.start,
            end: self.end,
            thickness,
            height,
            surface,
            lining: self.lining,
            lining_surface: self.lining_surface.unwrap_or(Surface::Plaster),
            layers,
            openings: self.openings,
        })
    }
}

#[derive(Clone, Copy)]
struct Layer {
    part: Paintable,
    surface: Surface,
    thickness: f32,
    offset: f32,
}

struct SolidOutlines {
    parts: Vec<Outline>,
    gables: Vec<Outline>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Misfit {
    OutsideWall,
    CrossesWallTop,
    OverlapsAnother,
}

// why: as a viewer in front of one side sees a place, from the left end of the wall, the floor and the face
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Seen {
    pub(crate) from_left: f32,
    pub(crate) height: f32,
    pub(crate) in_front: f32,
}

impl Seen {
    pub(crate) fn lerp(self, other: Self, share: f32) -> Self {
        Self {
            from_left: self.from_left.lerp(other.from_left, share),
            height: self.height.lerp(other.height, share),
            in_front: self.in_front.lerp(other.in_front, share),
        }
    }
}

#[derive(Default)]
pub(crate) struct CheckedOpenings {
    pub(crate) fitting: Vec<Opening>,
    pub(crate) rejected: Vec<(Opening, Misfit)>,
}

impl Wall {
    pub(crate) fn name(&self) -> &'static str {
        self.role.map_or("Wall", WallRole::name)
    }

    pub(crate) fn thickness(&self) -> f32 {
        self.thickness
    }

    pub(crate) fn height(&self) -> f32 {
        self.height
    }

    // why: along the wall, up, and to its right from its middle
    pub(crate) fn face_point(&self, place: Vec3) -> Vec3 {
        self.transform()
            .compute_affine()
            .inverse()
            .transform_point3(place)
    }

    pub(crate) fn footprint(&self) -> [Vec2; 4] {
        strip_corners(self.start, self.end, self.thickness)
    }

    pub(crate) fn plan_point(&self, along: f32, to_right: f32) -> Vec2 {
        let direction = (self.end - self.start).normalize_or_zero();
        self.start + direction * along + direction.perp() * to_right
    }

    pub(crate) fn footprint_between(&self, left: f32, right: f32) -> Outline {
        let half = self.thickness / 2.0;
        Outline::new(vec![
            self.plan_point(left, -half),
            self.plan_point(right, -half),
            self.plan_point(right, half),
            self.plan_point(left, half),
        ])
    }

    pub(crate) fn solid_footprints(&self, openings: &[Opening]) -> Vec<Outline> {
        let holes = sorted_holes(openings);
        let starts = iter::once(0.0).chain(holes.iter().map(|hole| hole.right));
        let ends = holes.iter().map(|hole| hole.left);
        starts
            .zip(ends.chain([self.face().max.x]))
            .filter(|(from, to)| to - from > FIT_TOLERANCE_METERS)
            .map(|(from, to)| self.footprint_between(from, to))
            .collect()
    }

    pub(crate) fn transform(&self) -> Transform {
        on_plan(self.start, 0.0, (self.end - self.start).to_angle())
    }

    fn face(&self) -> Rect {
        Rect {
            min: Vec2::ZERO,
            max: Vec2::new(self.length(), self.height),
        }
    }

    fn gables<'a>(&self, roofs: &'a [Roof]) -> impl Iterator<Item = Outline> + use<'a> {
        let (start, end, height, thickness) = (self.start, self.end, self.height, self.thickness);
        roofs
            .iter()
            .filter_map(move |roof| roof.infill_above(start, end, height, thickness))
    }

    fn solid_outlines(&self, openings: &[Opening], roofs: &[Roof]) -> SolidOutlines {
        let holes = sorted_holes(openings);
        SolidOutlines {
            gables: self
                .gables(roofs)
                .map(|gable| cut_from_below(&gable, &holes))
                .collect(),
            parts: solid_parts(self.face(), &holes),
        }
    }

    pub(crate) fn length(&self) -> f32 {
        self.start.distance(self.end)
    }

    pub(crate) fn side_area(&self, roofs: &[Roof]) -> f32 {
        let openings = self.check_openings(roofs).fitting;
        let SolidOutlines { parts, gables } = self.solid_outlines(&openings, roofs);
        parts.iter().chain(&gables).map(Outline::area).sum()
    }

    pub(crate) fn meters_from_left(&self, side: Side, along: f32) -> f32 {
        match side {
            Side::Left => self.length() - along,
            Side::Right => along,
        }
    }

    fn seen(&self, side: Side, on_wall: Vec3) -> Seen {
        Seen {
            from_left: self.meters_from_left(side, on_wall.x),
            height: on_wall.y,
            in_front: on_wall.z * side.sign() - self.thickness / 2.0,
        }
    }

    pub(crate) fn seen_from(&self, side: Side, place: Vec3) -> Seen {
        self.seen(side, self.face_point(place))
    }

    // why: only the part of a line in the wall, or up to this far in front of the side
    pub(crate) fn part_seen_from(
        &self,
        side: Side,
        line: [Vec3; 2],
        top: f32,
        farthest_in_front: f32,
    ) -> Option<[Seen; 2]> {
        let half = self.thickness / 2.0;
        let [behind, in_front] = [-half, half + farthest_in_front].map(|z| z * side.sign());
        let low = Vec3::new(0.0, 0.0, behind.min(in_front));
        let high = Vec3::new(self.length(), top, behind.max(in_front));
        let part = tube::inside(line.map(|end| self.face_point(end)), low, high)?;
        Some(part.map(|end| self.seen(side, end)))
    }

    pub(crate) fn outwards(&self, side: Side) -> Vec3 {
        self.transform().local_z() * side.sign()
    }

    pub(crate) fn surface_on(&self, side: Side) -> Surface {
        if self.lining == Some(side) {
            self.lining_surface
        } else {
            self.surface
        }
    }

    // why: along the wall from its start and up from the floor
    pub(crate) fn outline_with_gables(&self, roofs: &[Roof]) -> Outline {
        let Rect { min, max } = self.face();
        let gables: Vec<Outline> = self.gables(roofs).collect();
        let ends = gables.iter().flat_map(Outline::points).map(|point| point.x);
        // why: two roofs may cover the same part of a wall, and between these places one gable is the highest
        let mut borders: Vec<f32> = ends
            .chain(crossings(&gables))
            .filter(|x| (min.x..=max.x).contains(x))
            .chain([min.x, max.x])
            .collect();
        borders.sort_by(f32::total_cmp);
        let tops = pairs(&borders)
            .filter(|(from, to)| to - from > FIT_TOLERANCE_METERS)
            .flat_map(|(from, to)| {
                let middle_top = |gable: &&Outline| gable.top_at(from.midpoint(to));
                let highest = gables
                    .iter()
                    .filter(|gable| middle_top(gable).is_some())
                    .max_by(|a, b| {
                        let tops = middle_top(a).zip(middle_top(b));
                        tops.map_or(Ordering::Equal, |(a, b)| a.total_cmp(&b))
                    });
                let top_at = |x| highest.and_then(|gable| gable.top_at(x)).unwrap_or(max.y);
                [from, to].map(|x| Vec2::new(x, top_at(x)))
            });
        let mut points: Vec<Vec2> = [min, min.with_y(max.y)]
            .into_iter()
            .chain(tops)
            .chain([max, max.with_y(min.y)])
            .collect();
        points.dedup_by(|a, b| a.distance(*b) < FIT_TOLERANCE_METERS);
        Outline::new(points)
    }

    pub(crate) fn outer_side(&self) -> Side {
        self.lining.map_or(Side::Left, Side::opposite)
    }

    pub(crate) fn side_facing(&self, viewer: Vec3) -> Side {
        let to_wall = self.transform().compute_affine().inverse();
        if to_wall.transform_point3(viewer).z < 0.0 {
            Side::Left
        } else {
            Side::Right
        }
    }

    pub(crate) fn panel(&self, side: Side, roofs: &[Roof], shown_gables: &[Roof]) -> Panel {
        let openings = self.check_openings(roofs).fitting;
        let outlines = self.solid_outlines(&openings, shown_gables);
        let solids = outlines.parts.into_iter().chain(outlines.gables);
        let half_thickness = Vec3::NEG_Z * self.thickness / 2.0;
        let from_left = Transform::from_translation(half_thickness)
            .with_rotation(Quat::from_rotation_x(-FRAC_PI_2));
        let (outlines, facing) = match side {
            Side::Left => (solids.collect(), from_left),
            // why: seen from the other side, the wall runs the other way
            Side::Right => (
                solids.map(|solid| solid.mirrored(self.length())).collect(),
                Transform::from_xyz(self.length(), 0.0, 0.0)
                    .with_rotation(Quat::from_rotation_y(PI))
                    * from_left,
            ),
        };
        Panel {
            outlines,
            frame: self.transform() * facing,
            below: Vec3::NEG_Y,
            steps_along: Vec2::X,
        }
    }

    fn layers(&self, number: usize) -> Vec<Layer> {
        let body = Layer {
            part: Paintable::Wall(number),
            surface: self.surface,
            thickness: self.thickness,
            offset: 0.0,
        };
        let Some(lining) = self.lining else {
            return vec![body];
        };
        let towards_lining = lining.sign();
        vec![
            Layer {
                thickness: self.thickness - LINING_METERS,
                offset: -towards_lining * LINING_METERS / 2.0,
                ..body
            },
            Layer {
                part: Paintable::Lining(number),
                surface: self.lining_surface,
                thickness: LINING_METERS,
                offset: towards_lining * (self.thickness - LINING_METERS) / 2.0,
            },
        ]
    }

    fn seam_mesh(&self, solid: &Outline) -> Result<Option<Mesh>, MeshMergeError> {
        let (Surface::StandingSeam, Some(lining)) = (self.surface, self.lining) else {
            return Ok(None);
        };
        let outer_face = -lining.sign() * self.thickness / 2.0;
        merged(seams(solid).into_iter().map(|(bottom, top)| {
            let size = Vec3::new(SEAM_SIZE_METERS, top.y - bottom.y, 2.0 * SEAM_SIZE_METERS);
            Mesh::from(Cuboid::from_size(size))
                .translated_by(bottom.midpoint(top).extend(outer_face))
        }))
    }

    pub(crate) fn check_openings(&self, roofs: &[Roof]) -> CheckedOpenings {
        let gables: Vec<Outline> = self.gables(roofs).collect();
        let mut checked = CheckedOpenings::default();
        for &opening in &self.openings {
            let hole = opening.hole();
            let face = self.face();
            let fits = if rises_above(hole, face) {
                fits_under_gable(hole, face, &gables)
            } else {
                fits_inside(hole.bounds(), face)
            };
            if crosses_top(hole, face) {
                checked.rejected.push((opening, Misfit::CrossesWallTop));
            } else if !fits {
                checked.rejected.push((opening, Misfit::OutsideWall));
            } else if checked
                .fitting
                .iter()
                .any(|other| share_wall_length(hole.bounds(), other.hole().bounds()))
            {
                checked.rejected.push((opening, Misfit::OverlapsAnother));
            } else {
                checked.fitting.push(opening);
            }
        }
        checked
    }
}

fn seams(solid: &Outline) -> Vec<(Vec2, Vec2)> {
    solid.upright_lines(SEAM_SPACING_METERS)
}

fn fits_inside(hole: Rect, face: Rect) -> bool {
    hole.size().min_element() > FIT_TOLERANCE_METERS
        && hole.min.cmpge(face.min - FIT_TOLERANCE_METERS).all()
        && hole.max.cmple(face.max + FIT_TOLERANCE_METERS).all()
}

fn share_wall_length(a: Rect, b: Rect) -> bool {
    a.max.x.min(b.max.x) - a.min.x.max(b.min.x) > FIT_TOLERANCE_METERS
}

fn rises_above(hole: Hole, face: Rect) -> bool {
    hole.lowest_top() > face.max.y + FIT_TOLERANCE_METERS
}

fn crosses_top(hole: Hole, face: Rect) -> bool {
    hole.bounds().max.y > face.max.y + FIT_TOLERANCE_METERS
        && hole.lowest_top() < face.max.y - FIT_TOLERANCE_METERS
}

fn fits_under_gable(hole: Hole, face: Rect, gables: &[Outline]) -> bool {
    let below = Rect {
        max: Vec2::new(hole.right, face.max.y),
        ..hole.bounds()
    };
    let covers = |gable: &Outline| {
        [(hole.left, hole.left_top), (hole.right, hole.right_top)]
            .into_iter()
            .all(|(x, top)| gable.top_at(x).is_some_and(|roof| top < roof))
    };
    fits_inside(below, face) && gables.iter().any(covers)
}

fn crossings(gables: &[Outline]) -> Vec<f32> {
    let slopes: Vec<(Vec2, f32)> = gables
        .iter()
        .flat_map(Outline::sides)
        .map(|(from, to)| (from, (to.y - from.y) / (to.x - from.x)))
        .filter(|(_, rise)| rise.is_finite())
        .collect();
    let crossing = |&(a, a_rise): &(Vec2, f32), &(b, b_rise): &(Vec2, f32)| {
        (b.y - a.y + a_rise * a.x - b_rise * b.x) / (a_rise - b_rise)
    };
    (slopes.iter().enumerate())
        .flat_map(|(number, slope)| {
            let others = slopes.iter().skip(number + 1);
            others.map(move |other| crossing(slope, other))
        })
        .filter(|x| x.is_finite())
        .collect()
}

fn sorted_holes(openings: &[Opening]) -> Vec<Hole> {
    let mut holes: Vec<Hole> = openings.iter().map(Opening::hole).collect();
    holes.sort_by(|a, b| a.left.total_cmp(&b.left));
    holes
}

fn solid_parts(face: Rect, sorted_holes: &[Hole]) -> Vec<Outline> {
    let block = |left, right, bottom, left_top, right_top| {
        Outline::new(vec![
            Vec2::new(left, bottom),
            Vec2::new(right, bottom),
            Vec2::new(right, right_top),
            Vec2::new(left, left_top),
        ])
    };
    let Rect { min, max } = face;
    let mut parts = Vec::new();
    let mut solid_from = min.x;
    for hole in sorted_holes {
        let &Hole { left, right, .. } = hole;
        if left - solid_from > FIT_TOLERANCE_METERS {
            parts.push(block(solid_from, left, min.y, max.y, max.y));
        }
        if hole.bottom - min.y > FIT_TOLERANCE_METERS {
            parts.push(block(left, right, min.y, hole.bottom, hole.bottom));
        }
        if max.y - hole.lowest_top() > FIT_TOLERANCE_METERS {
            parts.push(Outline::new(vec![
                Vec2::new(left, hole.left_top),
                Vec2::new(right, hole.right_top),
                max.with_x(right),
                max.with_x(left),
            ]));
        }
        solid_from = right;
    }
    if max.x - solid_from > FIT_TOLERANCE_METERS {
        parts.push(block(solid_from, max.x, min.y, max.y, max.y));
    }
    parts
}

fn cut_from_below(gable: &Outline, sorted_holes: &[Hole]) -> Outline {
    // why: a gable's first two points are its level bottom edge
    let (bottom, slopes) = gable.points().split_at(gable.points().len().min(2));
    let base = bottom.first().map_or(0.0, |point| point.y);
    let notches = sorted_holes
        .iter()
        .filter(|hole| {
            hole.lowest_top() > base
                && gable.top_at(hole.left).is_some()
                && gable.top_at(hole.right).is_some()
        })
        .flat_map(|hole| {
            [
                Vec2::new(hole.left, base),
                Vec2::new(hole.left, hole.left_top),
                Vec2::new(hole.right, hole.right_top),
                Vec2::new(hole.right, base),
            ]
        });
    Outline::new(
        bottom
            .iter()
            .take(1)
            .copied()
            .chain(notches)
            .chain(bottom.iter().skip(1).copied())
            .chain(slopes.iter().copied())
            .collect(),
    )
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_walls);
}

fn spawn_walls(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    for (number, wall) in house.walls.iter().enumerate() {
        let checked = wall.check_openings(&house.roofs);
        for (opening, misfit) in checked.rejected {
            warn!(
                "Skipping {opening:?} in the wall from {} to {}: {misfit:?}",
                wall.start, wall.end
            );
        }
        let SolidOutlines { parts, gables } = wall.solid_outlines(&checked.fitting, &house.roofs);
        for layer in wall.layers(number) {
            let mut look = |part: &Outline| -> Result<_, GenerateTangentsError> {
                let mesh = layer
                    .surface
                    .wrap(part.upright_solid_mesh(layer.thickness))?;
                Ok((
                    layer.part,
                    Mesh3d(meshes.add(mesh)),
                    surfaces.material(layer.surface),
                    wall.transform() * Transform::from_xyz(0.0, 0.0, layer.offset),
                    ChildOf(root.entity),
                ))
            };
            for part in &parts {
                commands.spawn(look(part)?);
            }
            for gable in &gables {
                commands.spawn((RoofPart, look(gable)?));
            }
        }
        let mut look_of_seams = |solid: &Outline| -> Result<_, MeshMergeError> {
            Ok(wall.seam_mesh(solid)?.map(|mesh| {
                (
                    WithoutEdges,
                    Paintable::Wall(number),
                    Mesh3d(meshes.add(mesh)),
                    surfaces.material(wall.surface),
                    wall.transform(),
                    ChildOf(root.entity),
                )
            }))
        };
        for part in &parts {
            if let Some(look) = look_of_seams(part)? {
                commands.spawn(look);
            }
        }
        for gable in &gables {
            if let Some(look) = look_of_seams(gable)? {
                commands.spawn((RoofPart, look));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE_METERS: f32 = 1e-4;

    fn wall(start: Vec2, end: Vec2) -> Wall {
        Wall {
            role: None,
            start,
            end,
            thickness: 0.2,
            height: 2.7,
            surface: Surface::Plaster,
            lining: None,
            lining_surface: Surface::Plaster,
            layers: Vec::new(),
            openings: Vec::new(),
        }
    }

    fn window(at: f32, width: f32) -> Opening {
        Opening::Window {
            at,
            width,
            sill: 0.9,
            height: 1.2,
            end_height: None,
            columns: 1,
            transom: None,
        }
    }

    fn gap(at: f32, width: f32, height: f32) -> Opening {
        Opening::Gap { at, width, height }
    }

    fn five_meter_wall(openings: Vec<Opening>) -> Wall {
        Wall {
            openings,
            ..wall(Vec2::ZERO, Vec2::new(5.0, 0.0))
        }
    }

    #[test]
    fn plan_shows_solid_wall_only_beside_openings() {
        let openings = [window(3.0, 1.0), gap(0.0, 1.0, 2.1)];
        let wall = Wall {
            end: Vec2::new(0.0, 5.0),
            ..five_meter_wall(Vec::new())
        };
        let solid: Vec<Rect> = wall
            .solid_footprints(&openings)
            .iter()
            .map(bounds)
            .collect();
        let expected = [
            Rect::new(-0.1, 1.0, 0.1, 3.0),
            Rect::new(-0.1, 4.0, 0.1, 5.0),
        ];
        assert_eq!(solid.len(), expected.len());
        for (part, expected) in solid.iter().zip(expected) {
            assert!(part.min.abs_diff_eq(expected.min, TOLERANCE_METERS));
            assert!(part.max.abs_diff_eq(expected.max, TOLERANCE_METERS));
        }
    }

    fn bounds(part: &Outline) -> Rect {
        let corners = || part.points().iter().copied();
        Rect {
            min: corners().reduce(Vec2::min).unwrap(),
            max: corners().reduce(Vec2::max).unwrap(),
        }
    }

    fn sloped_window(height: f32, end_height: f32) -> Opening {
        Opening::Window {
            at: 1.0,
            width: 1.0,
            sill: 0.0,
            height,
            end_height: Some(end_height),
            columns: 1,
            transom: None,
        }
    }

    fn area(rect: &Rect) -> f32 {
        rect.size().element_product()
    }

    fn assert_parts_and_holes_fill_the_wall(openings: Vec<Opening>, expected_parts: usize) {
        let wall = five_meter_wall(openings);
        let checked = wall.check_openings(&[]);
        assert!(checked.rejected.is_empty(), "{:?}", checked.rejected);

        let holes = sorted_holes(&checked.fitting);
        let parts = solid_parts(wall.face(), &holes);
        assert_eq!(parts.len(), expected_parts, "{parts:?}");

        let pieces: Vec<Rect> = parts
            .iter()
            .map(bounds)
            .chain(holes.iter().map(Hole::bounds))
            .collect();
        for (index, piece) in pieces.iter().enumerate() {
            assert!(fits_inside(*piece, wall.face()), "{piece:?}");
            for other in &pieces[index + 1..] {
                assert!(area(&piece.intersect(*other)) < TOLERANCE_METERS);
            }
        }
        let filled: f32 = pieces.iter().map(area).sum();
        assert!((filled - area(&wall.face())).abs() < TOLERANCE_METERS);
    }

    fn assert_rejected(openings: Vec<Opening>, opening: Opening, misfit: Misfit) {
        let checked = five_meter_wall(openings).check_openings(&[]);
        assert_eq!(checked.rejected, [(opening, misfit)]);
    }

    fn resolve(fields: &str) -> Result<Wall, String> {
        let types = HashMap::from([
            (
                "low".to_owned(),
                WallType {
                    thickness: Some(0.3),
                    height: Some(1.0),
                    ..default()
                },
            ),
            (
                "thin".to_owned(),
                WallType {
                    thickness: Some(0.1),
                    ..default()
                },
            ),
        ]);
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str::<WallEntry>(&format!("Wall(start: (0, 0), end: (5, 0), {fields})"))
            .unwrap()
            .resolve(&types, &HashMap::new(), Some(2.7), None)
    }

    #[test]
    fn wall_values_win_over_its_type_and_its_type_over_the_house() {
        for (fields, thickness, height) in [
            ("thickness: 0.2", 0.2, 2.7),
            ("type: \"thin\"", 0.1, 2.7),
            ("type: \"low\"", 0.3, 1.0),
            ("type: \"low\", thickness: 0.2, height: 2.0", 0.2, 2.0),
        ] {
            let wall = resolve(fields).unwrap();
            assert_eq!((wall.thickness, wall.height), (thickness, height));
        }
    }

    #[test]
    fn unknown_type_and_missing_thickness_are_errors() {
        assert!(resolve("type: \"tihn\"").unwrap_err().contains("\"tihn\""));
        assert!(resolve("height: 2.0").unwrap_err().contains("thickness"));
    }

    #[test]
    fn parts_and_holes_fill_the_wall() {
        for (openings, expected_parts) in [
            (vec![], 1),
            (vec![window(1.0, 1.0)], 4),
            (vec![gap(1.0, 1.0, 2.1)], 3),
            (vec![gap(1.0, 1.0, 2.7)], 2),
            (vec![window(0.0, 1.0)], 3),
            (vec![window(4.0, 1.0)], 3),
            (vec![gap(0.0, 5.0, 2.7)], 0),
            (vec![window(3.0, 1.0), gap(0.5, 0.9, 2.1)], 6),
            (vec![window(1.1, 0.7), gap(1.8, 0.9, 2.1)], 5),
        ] {
            assert_parts_and_holes_fill_the_wall(openings, expected_parts);
        }
    }

    #[test]
    fn openings_that_do_not_fit_are_rejected() {
        for opening in [
            window(-0.1, 1.0),
            window(4.5, 1.0),
            window(1.0, 0.0),
            window(1.0, -0.5),
            window(f32::NAN, 1.0),
            gap(1.0, 1.0, 2.8),
        ] {
            let checked = five_meter_wall(vec![opening]).check_openings(&[]);
            assert!(checked.fitting.is_empty(), "{opening:?}");
            assert!(matches!(checked.rejected[..], [(_, Misfit::OutsideWall)]));
        }
    }

    #[test]
    fn overlapping_opening_is_rejected_and_the_first_one_stays() {
        let first = window(1.0, 1.0);
        let second = gap(1.5, 1.0, 2.1);
        assert_rejected(vec![first, second], second, Misfit::OverlapsAnother);
    }

    #[test]
    fn rejected_opening_does_not_block_a_later_one() {
        let too_long = window(1.0, 9.0);
        let valid = window(2.0, 1.0);
        assert_rejected(vec![too_long, valid], too_long, Misfit::OutsideWall);
    }

    #[test]
    fn side_area_leaves_out_openings() {
        let wall = Wall {
            openings: vec![window(1.0, 1.0)],
            ..wall(Vec2::ZERO, Vec2::new(4.0, 0.0))
        };
        let expected = 4.0 * 2.7 - 1.0 * 1.2;
        assert!((wall.side_area(&[]) - expected).abs() < TOLERANCE_METERS);
    }

    #[test]
    fn face_spans_start_to_end_in_any_direction() {
        let start = Vec2::new(1.0, 2.0);
        for direction in [
            Vec2::X,
            Vec2::Y,
            Vec2::NEG_X,
            Vec2::NEG_Y,
            Vec2::new(3.0, 4.0),
            Vec2::new(-3.0, 1.0),
        ] {
            let wall = wall(start, start + direction);
            let far_end = Vec3::X * wall.face().max.x;
            for (local, plan) in [(Vec3::ZERO, wall.start), (far_end, wall.end)] {
                let world = wall.transform().transform_point(local);
                let expected = Vec3::new(plan.x, 0.0, plan.y);
                assert!(
                    world.abs_diff_eq(expected, TOLERANCE_METERS),
                    "{wall:?}: {world} is not {expected}"
                );
            }
        }
    }

    #[test]
    fn places_lie_where_a_camera_in_front_of_the_wall_sees_them() {
        for direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::new(-3.0, 1.0)] {
            let wall = wall(Vec2::new(1.0, 2.0), Vec2::new(1.0, 2.0) + 5.0 * direction);
            let middle = wall.length() / 2.0;
            for side in [Side::Left, Side::Right] {
                let camera_at = Vec3::new(middle, 1.0, 4.0 * side.sign());
                let camera = Transform::from_translation(wall.transform() * camera_at)
                    .looking_at(wall.transform() * camera_at.with_z(0.0), Vec3::Y);
                let to_camera = camera.to_matrix().inverse();
                for (along, height, aside) in [
                    (0.0, 0.0, 0.0),
                    (0.7, 1.05, 0.1),
                    (middle, 2.7, -0.3),
                    (wall.length(), 0.3, 0.05),
                ] {
                    let place = wall.transform() * Vec3::new(along, height, aside);
                    let in_picture = to_camera.transform_point3(place);
                    let seen = wall.seen_from(side, place);
                    let face_from_camera = 4.0 - wall.thickness / 2.0;
                    let found = Vec3::new(
                        seen.from_left - middle,
                        seen.height - 1.0,
                        seen.in_front - face_from_camera,
                    );
                    assert!(
                        found.abs_diff_eq(in_picture, TOLERANCE_METERS),
                        "{side:?} {place}: {found} is not {in_picture}"
                    );
                }
                let outwards = to_camera.transform_vector3(wall.outwards(side));
                assert!(outwards.abs_diff_eq(Vec3::Z, TOLERANCE_METERS));
            }
        }
    }

    #[test]
    fn a_run_in_the_wall_is_seen_from_both_sides_and_one_beside_it_from_its_own() {
        let wall = wall(Vec2::ZERO, Vec2::new(4.0, 0.0));
        let run = |z: f32| [Vec3::new(1.0, -0.5, z), Vec3::new(1.0, 9.0, z)];
        for (z, left, right) in [
            (0.0, true, true),
            (0.2, false, true),
            (-0.2, true, false),
            (0.3, false, false),
        ] {
            for (side, is_seen) in [(Side::Left, left), (Side::Right, right)] {
                let part = wall.part_seen_from(side, run(z), 2.7, 0.15);
                assert_eq!(part.is_some(), is_seen, "{side:?} {z}");
                if let Some([from, to]) = part {
                    assert!(from.height.abs() < TOLERANCE_METERS);
                    assert!((to.height - 2.7).abs() < TOLERANCE_METERS);
                }
            }
        }
    }

    #[test]
    fn the_outline_of_every_wall_is_one_shape_with_its_gables() {
        let mut has_shared_part = false;
        for house in crate::house::all() {
            for (number, wall) in house.walls.iter().enumerate() {
                let outline = wall.outline_with_gables(&house.roofs);
                let gables: Vec<_> = wall.gables(&house.roofs).collect();
                has_shared_part |= gables.len() > 1;
                for step in 1..50_u8 {
                    let x = wall.length() * f32::from(step) / 50.3;
                    let tops = gables.iter().filter_map(|gable| gable.top_at(x));
                    let expected = tops.fold(wall.height, f32::max);
                    let top = outline.top_at(x).unwrap();
                    assert!(
                        (top - expected).abs() < 0.005,
                        "wall {number}: {top} {expected}"
                    );
                }
                let points = outline.points().to_vec();
                assert!(
                    Outline::try_from(points).is_ok(),
                    "wall {number}: {outline:?}"
                );
            }
        }
        assert!(has_shared_part);
    }

    #[test]
    fn diagonal_footprint_matches_the_mesh_corners() {
        let wall = wall(Vec2::new(1.0, 2.0), Vec2::new(4.0, 6.0));
        let expected = [
            Vec2::new(0.92, 2.06),
            Vec2::new(3.92, 6.06),
            Vec2::new(4.08, 5.94),
            Vec2::new(1.08, 1.94),
        ];
        let length = wall.face().max.x;
        let half_thickness = wall.thickness / 2.0;
        let mesh_corners = [
            (0.0, half_thickness),
            (length, half_thickness),
            (length, -half_thickness),
            (0.0, -half_thickness),
        ]
        .map(|(x, z)| wall.transform().transform_point(Vec3::new(x, 0.0, z)).xz());
        for ((corner, expected), mesh_corner) in
            wall.footprint().into_iter().zip(expected).zip(mesh_corners)
        {
            assert!(corner.abs_diff_eq(expected, TOLERANCE_METERS));
            assert!(corner.abs_diff_eq(mesh_corner, TOLERANCE_METERS));
        }
    }

    #[test]
    fn sloped_window_leaves_a_sloped_part_above_it() {
        let wall = five_meter_wall(vec![sloped_window(2.0, 2.4)]);
        let solid: f32 = solid_parts(wall.face(), &sorted_holes(&wall.openings))
            .iter()
            .map(Outline::area)
            .sum();
        assert!((solid - (5.0 * 2.7 - 2.2)).abs() < TOLERANCE_METERS);
    }

    #[test]
    fn tall_window_is_cut_out_of_the_gable() {
        let gable = Outline::new(vec![
            Vec2::new(0.0, 2.7),
            Vec2::new(5.0, 2.7),
            Vec2::new(2.5, 5.0),
        ]);
        let tall = sloped_window(2.9, 3.4);
        let face = five_meter_wall(Vec::new()).face();
        assert!(fits_under_gable(
            tall.hole(),
            face,
            std::slice::from_ref(&gable)
        ));

        let cut = cut_from_below(&gable, &sorted_holes(&[window(3.0, 0.5), tall]));
        assert!(Outline::try_from(cut.points().to_vec()).is_ok());
        assert!((gable.area() - cut.area() - 0.45).abs() < TOLERANCE_METERS);
    }

    #[test]
    fn tall_window_needs_a_roof_and_must_not_cross_the_wall_top() {
        for (opening, misfit) in [
            (sloped_window(2.9, 3.4), Misfit::OutsideWall),
            (sloped_window(2.4, 3.0), Misfit::CrossesWallTop),
        ] {
            assert_rejected(vec![opening], opening, misfit);
        }
    }

    #[test]
    fn seams_leave_out_windows_and_follow_the_gable() {
        let house = crate::house::askersund();
        let mut highest: f32 = 0.0;
        for wall in &house.walls {
            let openings = wall.check_openings(&house.roofs).fitting;
            let solid = wall.solid_outlines(&openings, &house.roofs);
            for (bottom, top) in solid.parts.iter().chain(&solid.gables).flat_map(seams) {
                highest = highest.max(top.y);
                for hole in openings.iter().map(Opening::hole) {
                    let is_beside = bottom.x <= hole.left || bottom.x >= hole.right;
                    let is_below = top.y <= hole.bottom + TOLERANCE_METERS;
                    let is_above = bottom.y >= hole.lowest_top() - TOLERANCE_METERS;
                    assert!(is_beside || is_below || is_above, "{bottom} to {top}");
                }
            }
        }
        assert!(highest > 4.0, "{highest}");
    }
}
