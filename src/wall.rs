use crate::{
    house::{House, HouseRoot},
    opening::Opening,
    roof::RoofPart,
};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

const WALL_COLOR: Color = Color::srgb(0.9, 0.87, 0.8);
// why: touching openings and wall ends rarely match exactly in f32
const FIT_TOLERANCE_METERS: f32 = 0.001;

#[derive(Debug, Clone)]
pub(crate) struct Wall {
    start: Vec2,
    end: Vec2,
    thickness: f32,
    height: f32,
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
    #[serde(default)]
    openings: Vec<Opening>,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct WallType {
    thickness: Option<f32>,
    height: Option<f32>,
}

impl WallEntry {
    pub(crate) fn resolve(
        self,
        types: &HashMap<String, WallType>,
        house_height: Option<f32>,
    ) -> Result<Wall, String> {
        let place = format!("the wall from {} to {}", self.start, self.end);
        let wall_type = match self.type_name {
            None => WallType::default(),
            Some(name) => *types
                .get(&name)
                .ok_or_else(|| format!("{place} has unknown type \"{name}\""))?,
        };
        Ok(Wall {
            start: self.start,
            end: self.end,
            thickness: self
                .thickness
                .or(wall_type.thickness)
                .ok_or_else(|| format!("{place} has no thickness"))?,
            height: self
                .height
                .or(wall_type.height)
                .or(house_height)
                .ok_or_else(|| format!("{place} has no height"))?,
            openings: self.openings,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Misfit {
    OutsideWall,
    OverlapsAnother,
}

#[derive(Default)]
pub(crate) struct CheckedOpenings {
    pub(crate) fitting: Vec<Opening>,
    pub(crate) rejected: Vec<(Opening, Misfit)>,
}

impl Wall {
    pub(crate) fn thickness(&self) -> f32 {
        self.thickness
    }

    pub(crate) fn footprint(&self) -> [Vec2; 4] {
        let to_face = (self.end - self.start).normalize_or_zero().perp() * self.thickness / 2.0;
        [
            self.start + to_face,
            self.end + to_face,
            self.end - to_face,
            self.start - to_face,
        ]
    }

    pub(crate) fn transform(&self) -> Transform {
        // why: plan y becomes world z, which reverses the direction of a turn around Y
        let turn = -(self.end - self.start).to_angle();
        Transform::from_xyz(self.start.x, 0.0, self.start.y)
            .with_rotation(Quat::from_rotation_y(turn))
    }

    fn face(&self) -> Rect {
        Rect {
            min: Vec2::ZERO,
            max: Vec2::new(self.start.distance(self.end), self.height),
        }
    }

    pub(crate) fn check_openings(&self) -> CheckedOpenings {
        let mut checked = CheckedOpenings::default();
        for &opening in &self.openings {
            let hole = opening.hole();
            if !fits_inside(hole, self.face()) {
                checked.rejected.push((opening, Misfit::OutsideWall));
            } else if checked
                .fitting
                .iter()
                .any(|other| share_wall_length(hole, other.hole()))
            {
                checked.rejected.push((opening, Misfit::OverlapsAnother));
            } else {
                checked.fitting.push(opening);
            }
        }
        checked
    }
}

fn fits_inside(hole: Rect, face: Rect) -> bool {
    hole.size().min_element() > FIT_TOLERANCE_METERS
        && hole.min.cmpge(face.min - FIT_TOLERANCE_METERS).all()
        && hole.max.cmple(face.max + FIT_TOLERANCE_METERS).all()
}

fn share_wall_length(a: Rect, b: Rect) -> bool {
    a.max.x.min(b.max.x) - a.min.x.max(b.min.x) > FIT_TOLERANCE_METERS
}

fn solid_parts(face: Rect, mut holes: Vec<Rect>) -> Vec<Rect> {
    holes.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let mut parts = Vec::new();
    let mut solid_from = face.min.x;
    for hole in holes {
        let beside = Rect::new(solid_from, face.min.y, hole.min.x, face.max.y);
        let below = Rect::new(hole.min.x, face.min.y, hole.max.x, hole.min.y);
        let above = Rect::new(hole.min.x, hole.max.y, hole.max.x, face.max.y);
        parts.extend([beside, below, above]);
        solid_from = hole.max.x;
    }
    parts.push(Rect::new(solid_from, face.min.y, face.max.x, face.max.y));
    parts.retain(|part| part.size().min_element() > FIT_TOLERANCE_METERS);
    parts
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_walls);
}

fn spawn_walls(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(WALL_COLOR);
    for wall in &house.walls {
        let checked = wall.check_openings();
        for (opening, misfit) in checked.rejected {
            warn!(
                "Skipping {opening:?} in the wall from {} to {}: {misfit:?}",
                wall.start, wall.end
            );
        }
        let holes = checked.fitting.iter().map(Opening::hole).collect();
        for part in solid_parts(wall.face(), holes) {
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::from_size(part.size().extend(wall.thickness)))),
                MeshMaterial3d(material.clone()),
                wall.transform() * Transform::from_translation(part.center().extend(0.0)),
                ChildOf(root.entity),
            ));
        }
        let profiles = house
            .roofs
            .iter()
            .filter(|roof| roof.check().is_ok())
            .filter_map(|roof| {
                roof.infill_above(wall.start, wall.end, wall.height, wall.thickness)
            });
        for profile in profiles {
            commands.spawn((
                RoofPart,
                Mesh3d(meshes.add(profile.upright_solid_mesh(wall.thickness))),
                MeshMaterial3d(material.clone()),
                wall.transform(),
                ChildOf(root.entity),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE_METERS: f32 = 1e-4;

    fn wall(start: Vec2, end: Vec2) -> Wall {
        Wall {
            start,
            end,
            thickness: 0.2,
            height: 2.7,
            openings: Vec::new(),
        }
    }

    fn window(at: f32, width: f32) -> Opening {
        Opening::Window {
            at,
            width,
            sill: 0.9,
            height: 1.2,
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

    fn area(rect: &Rect) -> f32 {
        rect.size().element_product()
    }

    fn assert_parts_and_holes_fill_the_wall(openings: Vec<Opening>, expected_parts: usize) {
        let wall = five_meter_wall(openings);
        let checked = wall.check_openings();
        assert!(checked.rejected.is_empty(), "{:?}", checked.rejected);

        let holes: Vec<Rect> = checked.fitting.iter().map(Opening::hole).collect();
        let parts = solid_parts(wall.face(), holes.clone());
        assert_eq!(parts.len(), expected_parts, "{parts:?}");

        let pieces: Vec<Rect> = parts.into_iter().chain(holes).collect();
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
        let checked = five_meter_wall(openings).check_openings();
        assert_eq!(checked.rejected, [(opening, misfit)]);
    }

    fn resolve(fields: &str) -> Result<Wall, String> {
        let types = HashMap::from([
            (
                "low".to_owned(),
                WallType {
                    thickness: Some(0.3),
                    height: Some(1.0),
                },
            ),
            (
                "thin".to_owned(),
                WallType {
                    thickness: Some(0.1),
                    height: None,
                },
            ),
        ]);
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str::<WallEntry>(&format!("Wall(start: (0, 0), end: (5, 0), {fields})"))
            .unwrap()
            .resolve(&types, Some(2.7))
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
            let checked = five_meter_wall(vec![opening]).check_openings();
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
}
