use crate::geometry::{
    mesh::triangle_mesh,
    polygon::{self, nearest_on_side, sides},
};
use bevy::{
    mesh::{Extrudable, ExtrusionBuilder, MeshMergeError, PerimeterSegment},
    prelude::*,
};
use serde::Deserialize;
use std::f32::consts::FRAC_PI_2;

const MIN_AREA_SQUARE_METERS: f32 = 1e-4;

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(try_from = "Vec<Vec2>")]
pub(crate) struct Outline(Vec<Vec2>);

#[derive(Debug, Clone, Copy, PartialEq)]
enum OutlineProblem {
    TooFewPoints,
    NotFinite,
    TouchesItself,
    NoArea,
}

impl TryFrom<Vec<Vec2>> for Outline {
    type Error = String;

    fn try_from(points: Vec<Vec2>) -> Result<Self, String> {
        let outline = Self(points);
        match outline.check() {
            Ok(()) => Ok(outline),
            Err(problem) => Err(format!("an outline is wrong: {problem:?}")),
        }
    }
}

impl Outline {
    // why: only for computed shapes, while points from a file must pass try_from
    pub(crate) fn new(points: Vec<Vec2>) -> Self {
        Self(points)
    }

    pub(crate) fn points(&self) -> &[Vec2] {
        &self.0
    }

    pub(crate) fn top_at(&self, x: f32) -> Option<f32> {
        sides(&self.0)
            .filter(|(a, b)| a.x.min(b.x) <= x && x <= a.x.max(b.x) && a.x.total_cmp(&b.x).is_ne())
            .map(|(a, b)| a.y + (x - a.x) / (b.x - a.x) * (b.y - a.y))
            .reduce(f32::max)
    }

    pub(crate) fn area(&self) -> f32 {
        self.signed_area().abs()
    }

    pub(crate) fn signed_area(&self) -> f32 {
        signed_area(&self.0)
    }

    pub(crate) fn perimeter(&self) -> f32 {
        self.sides().map(|(from, to)| from.distance(to)).sum()
    }

    pub(crate) fn contains(&self, point: Vec2) -> bool {
        polygon::contains(&self.0, point)
    }

    pub(crate) fn distance_to(&self, point: Vec2) -> f32 {
        self.sides()
            .map(|(from, to)| point.distance(nearest_on_side(from, to, point)))
            .fold(f32::INFINITY, f32::min)
    }

    fn check(&self) -> Result<(), OutlineProblem> {
        if self.0.len() < 3 {
            Err(OutlineProblem::TooFewPoints)
        } else if !self.0.iter().all(|point| point.is_finite()) {
            Err(OutlineProblem::NotFinite)
        } else if touches_itself(&self.0) {
            Err(OutlineProblem::TouchesItself)
        } else if self.area() < MIN_AREA_SQUARE_METERS {
            Err(OutlineProblem::NoArea)
        } else {
            Ok(())
        }
    }

    pub(crate) fn sides(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        sides(&self.0)
    }

    pub(crate) fn points_around(&self, spacing: f32) -> impl Iterator<Item = Vec2> {
        self.sides()
            .flat_map(move |(from, to)| points_along(from, to, spacing))
    }

    pub(crate) fn transposed(&self) -> Self {
        Self(self.0.iter().map(|point| point.yx()).collect())
    }

    pub(crate) fn mirrored(&self, width: f32) -> Self {
        Self(
            self.0
                .iter()
                .map(|point| point.with_x(width - point.x))
                .collect(),
        )
    }

    pub(crate) fn beyond(&self, direction: Vec2, start: f32) -> Option<Self> {
        let past = |point: Vec2| point.dot(direction) - start;
        let mut points = Vec::new();
        let befores = self.0.iter().cycle().skip(self.0.len().saturating_sub(1));
        for ((from, to), &before) in sides(&self.0).zip(befores) {
            let (from_past, to_past) = (past(from), past(to));
            // why: a corner on the cut that leads nowhere past it would leave a spike
            let borders_the_rest = from_past >= 0.0 && past(before).max(to_past) > 0.0;
            if from_past > 0.0 || borders_the_rest {
                points.push(from);
            }
            if from_past * to_past < 0.0 {
                points.push(from.lerp(to, from_past / (from_past - to_past)));
            }
        }
        let rest = Self(points);
        match rest.check() {
            Ok(()) => Some(rest),
            // why: a cut that leaves separate pieces cannot be one outline, so the part stays whole
            Err(OutlineProblem::TouchesItself) => Some(self.clone()),
            Err(_) => None,
        }
    }

    // why: lines at whole multiples of the spacing continue across neighboring outlines
    pub(crate) fn level_lines(&self, spacing: f32) -> Vec<(Vec2, Vec2)> {
        let Some((low, high)) = self.height_range() else {
            return Vec::new();
        };
        let first = (low / spacing).ceil() * spacing;
        (0..u16::MAX)
            .map(|number| first + f32::from(number) * spacing)
            .take_while(|&y| y < high)
            .flat_map(|y| {
                spans_inside(&self.0, y)
                    .into_iter()
                    .map(move |(left, right)| (Vec2::new(left, y), Vec2::new(right, y)))
            })
            .collect()
    }

    pub(crate) fn upright_lines(&self, spacing: f32) -> Vec<(Vec2, Vec2)> {
        self.transposed()
            .level_lines(spacing)
            .into_iter()
            .map(|(from, to)| (from.yx(), to.yx()))
            .collect()
    }

    fn height_range(&self) -> Option<(f32, f32)> {
        let heights = || self.0.iter().map(|point| point.y);
        heights().reduce(f32::min).zip(heights().reduce(f32::max))
    }

    pub(crate) fn label_point(&self) -> Option<Vec2> {
        self.widest_strip().map(|strip| strip.center())
    }

    pub(crate) fn widest_strip(&self) -> Option<Rect> {
        let mut heights: Vec<f32> = self.0.iter().map(|point| point.y).collect();
        heights.sort_by(f32::total_cmp);
        heights.dedup();
        heights
            .iter()
            .zip(heights.iter().skip(1))
            .flat_map(|(&low, &high)| {
                spans_inside(&self.0, low.midpoint(high))
                    .into_iter()
                    .map(move |(left, right)| Rect::new(left, low, right, high))
            })
            .max_by(|strip, other| strip.width().total_cmp(&other.width()))
    }

    pub(crate) fn surface_mesh(&self) -> Mesh {
        self.mesh().build().rotated_by(facing_up())
    }

    pub(crate) fn solid_mesh_below(&self, thickness: f32) -> Mesh {
        ExtrusionBuilder::new(self, thickness)
            .build()
            .rotated_by(facing_up())
            .translated_by(Vec3::NEG_Y * thickness / 2.0)
    }

    // why: the points are then x sideways and y up, with the thickness centered on z
    pub(crate) fn upright_solid_mesh(&self, thickness: f32) -> Mesh {
        self.solid_mesh_below(thickness)
            .rotated_by(facing_up())
            .translated_by(Vec3::NEG_Z * thickness / 2.0)
    }
}

pub(crate) fn distance_to_any(outlines: &[Outline], point: Vec2) -> f32 {
    if outlines.iter().any(|outline| outline.contains(point)) {
        return 0.0;
    }
    (outlines.iter())
        .map(|outline| outline.distance_to(point))
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
pub(crate) fn rectangle(from: Vec2, to: Vec2) -> Outline {
    let corners = [from, Vec2::new(to.x, from.y), to, Vec2::new(from.x, to.y)];
    Outline::new(corners.to_vec())
}

pub(crate) fn points_along(from: Vec2, to: Vec2, spacing: f32) -> impl Iterator<Item = Vec2> {
    let length = from.distance(to);
    (0..u16::MAX)
        .map(move |number| f32::from(number) * spacing)
        .take_while(move |&place| place < length)
        .chain([length])
        .map(move |place| from.move_towards(to, place))
}

pub(crate) fn strip_corners(start: Vec2, end: Vec2, thickness: f32) -> [Vec2; 4] {
    let to_face = (end - start).normalize_or_zero().perp() * thickness / 2.0;
    [
        start + to_face,
        end + to_face,
        end - to_face,
        start - to_face,
    ]
}

pub(crate) fn merged(
    mut meshes: impl Iterator<Item = Mesh>,
) -> Result<Option<Mesh>, MeshMergeError> {
    let Some(mut all) = meshes.next() else {
        return Ok(None);
    };
    for mesh in meshes {
        all.merge(&mesh)?;
    }
    Ok(Some(all))
}

fn facing_up() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}

fn spans_inside(points: &[Vec2], y: f32) -> Vec<(f32, f32)> {
    let mut crossings: Vec<f32> = sides(points)
        .filter(|(a, b)| (a.y > y) != (b.y > y))
        .map(|(a, b)| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x))
        .collect();
    crossings.sort_by(f32::total_cmp);
    let pairs = crossings.as_chunks::<2>().0;
    pairs.iter().map(|&[left, right]| (left, right)).collect()
}

fn signed_area(points: &[Vec2]) -> f32 {
    sides(points).map(|(a, b)| a.perp_dot(b)).sum::<f32>() / 2.0
}

// why: Bevy's is_polygon_simple misses some crossings
fn touches_itself(points: &[Vec2]) -> bool {
    let last = points.len().saturating_sub(1);
    sides(points).enumerate().any(|(index, edge)| {
        sides(points)
            .enumerate()
            .skip(index + 2)
            .any(|(other_index, other)| (index, other_index) != (0, last) && touch(edge, other))
    })
}

fn touch((a, b): (Vec2, Vec2), (c, d): (Vec2, Vec2)) -> bool {
    a.min(b).cmple(c.max(d)).all()
        && c.min(d).cmple(a.max(b)).all()
        && turn(a, b, c) * turn(a, b, d) <= 0.0
        && turn(c, d, a) * turn(c, d, b) <= 0.0
}

// why: f32 products lose the sign of nearly straight turns
fn turn(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let [a, b, c] = [a, b, c].map(Vec2::as_dvec2);
    (b - a).perp_dot(c - b)
}

type Corner = (u32, Vec2);

fn triangulate(counter_clockwise: &[Vec2]) -> Vec<[u32; 3]> {
    let mut remaining: Vec<Corner> = (0..).zip(counter_clockwise.iter().copied()).collect();
    let mut triangles = Vec::new();
    while let Some(ear) = find_ear(&remaining) {
        let [_, tip, _] = ear;
        remaining.retain(|&(index, _)| index != tip);
        triangles.push(ear);
    }
    triangles
}

fn find_ear(corners: &[Corner]) -> Option<[u32; 3]> {
    let tips = corners.iter().cycle().skip(1);
    let nexts = corners.iter().cycle().skip(2);
    corners
        .iter()
        .zip(tips)
        .zip(nexts)
        .find_map(|((&(i, a), &(j, b)), &(k, c))| {
            let blocked = || {
                corners.iter().any(|&(index, point)| {
                    ![i, j, k].contains(&index) && triangle_contains([a, b, c], point)
                })
            };
            (turn(a, b, c) > 0.0 && !blocked()).then_some([i, j, k])
        })
}

fn triangle_contains([a, b, c]: [Vec2; 3], point: Vec2) -> bool {
    [(a, b), (b, c), (c, a)]
        .into_iter()
        .all(|(from, to)| turn(from, to, point) >= 0.0)
}

pub(crate) struct OutlineMeshBuilder {
    counter_clockwise: Vec<Vec2>,
}

impl Primitive2d for Outline {}

impl Meshable for Outline {
    type Output = OutlineMeshBuilder;

    fn mesh(&self) -> OutlineMeshBuilder {
        // why: turning the flat mesh to face up sends its y to world -z, while plan y is world z
        let mut points: Vec<Vec2> = self.0.iter().map(|p| Vec2::new(p.x, -p.y)).collect();
        if signed_area(&points) < 0.0 {
            points.reverse();
        }
        OutlineMeshBuilder {
            counter_clockwise: points,
        }
    }
}

impl MeshBuilder for OutlineMeshBuilder {
    fn build(&self) -> Mesh {
        let points = &self.counter_clockwise;
        let positions: Vec<Vec3> = points.iter().map(|point| point.extend(0.0)).collect();
        let normals = vec![Vec3::Z; points.len()];
        let indices = triangulate(points).into_iter().flatten().collect();
        triangle_mesh(positions, indices).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    }
}

impl Extrudable for OutlineMeshBuilder {
    fn perimeter(&self) -> Vec<PerimeterSegment> {
        let around = (0..).zip(&self.counter_clockwise).map(|(index, _)| index);
        vec![PerimeterSegment::Flat {
            indices: around.chain([0]).collect(),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    const TOLERANCE: f32 = 1e-4;
    const THICKNESS: f32 = 0.3;
    // why: a sample on a line between two corners would count as covered twice
    const FIRST_SAMPLE: Vec2 = Vec2::new(0.037, 0.053);

    const RECTANGLE: &[(f32, f32)] = &[(1.0, 2.0), (5.0, 2.0), (5.0, 5.0), (1.0, 5.0)];
    const L_SHAPE: &[(f32, f32)] = &[
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 1.0),
        (1.0, 1.0),
        (1.0, 3.0),
        (0.0, 3.0),
    ];
    const U_SHAPE_WITH_POINT_ON_STRAIGHT_EDGE: &[(f32, f32)] = &[
        (0.0, 0.0),
        (1.5, 0.0),
        (3.0, 0.0),
        (3.0, 2.0),
        (2.0, 2.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ];
    const ARROW: &[(f32, f32)] = &[(0.0, 0.0), (4.0, 2.0), (0.0, 4.0), (1.0, 2.0)];

    fn outline(points: &[(f32, f32)]) -> Outline {
        Outline(points.iter().copied().map(Vec2::from).collect())
    }

    #[test]
    fn level_lines_stay_inside_the_outline() {
        let lines = outline(L_SHAPE).level_lines(0.8);
        let expected = [
            (0.0, 4.0, 0.0),
            (0.0, 4.0, 0.8),
            (0.0, 1.0, 1.6),
            (0.0, 1.0, 2.4),
        ];
        assert_eq!(lines.len(), expected.len());
        for ((from, to), (left, right, y)) in lines.into_iter().zip(expected) {
            assert!(from.abs_diff_eq(Vec2::new(left, y), TOLERANCE));
            assert!(to.abs_diff_eq(Vec2::new(right, y), TOLERANCE));
        }
    }

    #[test]
    fn beyond_keeps_what_lies_past_the_cut() {
        for (points, direction, start, expected) in [
            (RECTANGLE, Vec2::X, 2.0, Some(9.0)),
            (RECTANGLE, Vec2::NEG_X, -2.0, Some(3.0)),
            (RECTANGLE, Vec2::X, 1.0, Some(12.0)),
            (RECTANGLE, Vec2::X, 5.0, None),
            (L_SHAPE, Vec2::X, 0.5, Some(4.5)),
            (L_SHAPE, Vec2::X, 1.0, Some(3.0)),
            (L_SHAPE, Vec2::Y, 1.0, Some(2.0)),
        ] {
            let area = outline(points)
                .beyond(direction, start)
                .map(|rest| rest.area());
            let difference = area.unwrap_or_default() - expected.unwrap_or_default();
            assert_eq!(area.is_some(), expected.is_some(), "{direction} {start}");
            assert!(difference.abs() < TOLERANCE, "{direction} {start}");
        }
    }

    #[test]
    fn widest_strip_measures_the_longest_side_each_way() {
        let l_shape = outline(L_SHAPE);
        assert_eq!(l_shape.widest_strip(), Some(Rect::new(0.0, 0.0, 4.0, 1.0)));
        let depth = l_shape.transposed().widest_strip();
        assert_eq!(depth, Some(Rect::new(0.0, 0.0, 3.0, 1.0)));
    }

    fn valid_outlines_in_both_directions() -> Vec<Outline> {
        [
            RECTANGLE,
            L_SHAPE,
            U_SHAPE_WITH_POINT_ON_STRAIGHT_EDGE,
            ARROW,
        ]
        .into_iter()
        .flat_map(|points| {
            let forward = outline(points);
            let backward = Outline(forward.0.iter().rev().copied().collect());
            [forward, backward]
        })
        .collect()
    }

    fn is_inside(outline: &Outline, point: Vec2) -> bool {
        let crossings = sides(&outline.0).filter(|(a, b)| {
            (a.y > point.y) != (b.y > point.y)
                && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x)
        });
        crossings.count() % 2 == 1
    }

    fn triangles_with_normals(mesh: &Mesh) -> Vec<([Vec3; 3], [Vec3; 3])> {
        let read = |attribute| {
            let Some(VertexAttributeValues::Float32x3(values)) = mesh.attribute(attribute) else {
                panic!("missing attribute");
            };
            values.iter().copied().map(Vec3::from).collect::<Vec<_>>()
        };
        let positions = read(Mesh::ATTRIBUTE_POSITION);
        let normals = read(Mesh::ATTRIBUTE_NORMAL);
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| (corners.map(|i| positions[i]), corners.map(|i| normals[i])))
            .collect()
    }

    fn winding_normal([a, b, c]: [Vec3; 3]) -> Vec3 {
        (b - a).cross(c - a).normalize()
    }

    #[test]
    fn area_does_not_depend_on_point_direction() {
        for (points, expected) in [(RECTANGLE, 12.0), (L_SHAPE, 6.0)] {
            let mut outline = outline(points);
            assert!((outline.area() - expected).abs() < TOLERANCE);
            outline.0.reverse();
            assert!((outline.area() - expected).abs() < TOLERANCE);
        }
    }

    #[test]
    fn surface_covers_exactly_the_outline_and_faces_up() {
        for outline in valid_outlines_in_both_directions() {
            assert_eq!(outline.check(), Ok(()), "{outline:?}");
            let triangles = triangles_with_normals(&outline.surface_mesh());

            let mut covered = 0.0;
            for (corners, normals) in &triangles {
                assert!(winding_normal(*corners).abs_diff_eq(Vec3::Y, TOLERANCE));
                for normal in normals {
                    assert!(normal.abs_diff_eq(Vec3::Y, TOLERANCE));
                }
                let [a, b, c] = *corners;
                covered += (b - a).cross(c - a).length() / 2.0;
            }
            assert!((covered - outline.area()).abs() < TOLERANCE);

            for (column, row) in (0_u8..30).flat_map(|x| (0_u8..30).map(move |y| (x, y))) {
                let point = FIRST_SAMPLE + Vec2::new(f32::from(column), f32::from(row)) * 0.2;
                let covering = triangles.iter().filter(|(corners, _)| {
                    let [a, b, c] = corners.map(Vec3::xz);
                    triangle_contains([c, b, a], point)
                });
                assert_eq!(
                    covering.count(),
                    usize::from(is_inside(&outline, point)),
                    "{outline:?} at {point}"
                );
            }
        }
    }

    fn assert_closed_and_faces_outwards(mesh: &Mesh, volume: f32, is_solid: impl Fn(Vec3) -> bool) {
        const STEP: f32 = 0.01;
        let mut enclosed = 0.0;
        for (corners, normals) in triangles_with_normals(mesh) {
            let facing = winding_normal(corners);
            for normal in normals {
                assert!(normal.abs_diff_eq(facing, TOLERANCE), "{corners:?}");
            }
            let [a, b, c] = corners;
            let middle = (a + b + c) / 3.0;
            assert!(is_solid(middle - facing * STEP), "{corners:?}");
            assert!(!is_solid(middle + facing * STEP), "{corners:?}");
            enclosed += a.dot(b.cross(c)) / 6.0;
        }
        assert!((enclosed - volume).abs() < TOLERANCE, "{enclosed}");
    }

    #[test]
    fn solid_is_closed_and_faces_outwards() {
        for outline in valid_outlines_in_both_directions() {
            assert_closed_and_faces_outwards(
                &outline.solid_mesh_below(THICKNESS),
                outline.area() * THICKNESS,
                |point| (-THICKNESS..0.0).contains(&point.y) && is_inside(&outline, point.xz()),
            );
        }
    }

    #[test]
    fn upright_solid_stands_on_its_points_and_faces_outwards() {
        for outline in valid_outlines_in_both_directions() {
            assert_closed_and_faces_outwards(
                &outline.upright_solid_mesh(THICKNESS),
                outline.area() * THICKNESS,
                |point| point.z.abs() < THICKNESS / 2.0 && is_inside(&outline, point.xy()),
            );
        }
    }

    #[test]
    fn label_sits_in_the_middle_of_the_widest_part() {
        for (points, expected) in [
            (RECTANGLE, Vec2::new(3.0, 3.5)),
            (L_SHAPE, Vec2::new(2.0, 0.5)),
            (U_SHAPE_WITH_POINT_ON_STRAIGHT_EDGE, Vec2::new(1.5, 0.5)),
        ] {
            let mut outline = outline(points);
            for _ in 0..2 {
                let label = outline.label_point().unwrap();
                assert!(label.abs_diff_eq(expected, TOLERANCE), "{label}");
                assert!(is_inside(&outline, label));
                outline.0.reverse();
            }
        }
    }

    #[test]
    fn invalid_outlines_are_rejected() {
        let bow_tie = [(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)];
        let uneven_bow_tie = [(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 2.0)];
        let corner_on_opposite_edge = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (1.0, 0.0), (0.0, 2.0)];
        let repeated_first_point = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 0.0)];
        for (points, problem) in [
            (&[][..], OutlineProblem::TooFewPoints),
            (&[(0.0, 0.0), (1.0, 0.0)], OutlineProblem::TooFewPoints),
            (
                &[(0.0, 0.0), (1.0, 0.0), (f32::NAN, 1.0)],
                OutlineProblem::NotFinite,
            ),
            (
                &[(0.0, 0.0), (f32::INFINITY, 0.0), (1.0, 1.0)],
                OutlineProblem::NotFinite,
            ),
            (
                &[(0.1, 0.1), (0.2, 0.2), (0.3, 0.3)],
                OutlineProblem::NoArea,
            ),
            (&bow_tie, OutlineProblem::TouchesItself),
            (&uneven_bow_tie, OutlineProblem::TouchesItself),
            (&corner_on_opposite_edge, OutlineProblem::TouchesItself),
            (&repeated_first_point, OutlineProblem::TouchesItself),
        ] {
            assert_eq!(outline(points).check(), Err(problem), "{points:?}");
        }
    }
}
