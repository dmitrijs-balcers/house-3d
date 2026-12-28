use crate::house::{House, HouseRoot};
use bevy::prelude::*;
use serde::Deserialize;

const GLASS_COLOR: Color = Color::srgba(0.6, 0.8, 0.9, 0.3);
const GLASS_THICKNESS_METERS: f32 = 0.02;
const DOOR_COLOR: Color = Color::srgb(0.55, 0.38, 0.24);
const DOOR_THICKNESS_METERS: f32 = 0.04;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) enum Opening {
    Window {
        at: f32,
        width: f32,
        sill: f32,
        height: f32,
    },
    Door {
        at: f32,
        width: f32,
        height: f32,
        hinge: Hinge,
        opens: Side,
    },
    Gap {
        at: f32,
        width: f32,
        height: f32,
    },
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Hinge {
    Start,
    End,
}

// why: sides are as seen on the plan when looking from the start of the wall to its end
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Side {
    Left,
    Right,
}

impl Opening {
    pub(crate) fn hole(&self) -> Rect {
        let (at, width, bottom, height) = match *self {
            Self::Window {
                at,
                width,
                sill,
                height,
            } => (at, width, sill, height),
            Self::Door {
                at, width, height, ..
            }
            | Self::Gap { at, width, height } => (at, width, 0.0, height),
        };
        Rect {
            min: Vec2::new(at, bottom),
            max: Vec2::new(at + width, bottom + height),
        }
    }
}

fn glass_size(hole: Rect) -> Vec3 {
    hole.size().extend(GLASS_THICKNESS_METERS)
}

fn open_leaf_size(hole: Rect) -> Vec3 {
    Vec3::new(DOOR_THICKNESS_METERS, hole.height(), hole.width())
}

fn open_leaf_center(hole: Rect, hinge: Hinge, opens: Side, wall_thickness: f32) -> Vec3 {
    let x = match hinge {
        Hinge::Start => hole.min.x + DOOR_THICKNESS_METERS / 2.0,
        Hinge::End => hole.max.x - DOOR_THICKNESS_METERS / 2.0,
    };
    let from_wall_middle = wall_thickness.midpoint(hole.width());
    let z = match opens {
        Side::Left => -from_wall_middle,
        Side::Right => from_wall_middle,
    };
    Vec3::new(x, hole.center().y, z)
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_glass_and_doors);
}

fn spawn_glass_and_doors(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let glass = materials.add(GLASS_COLOR);
    let door = materials.add(DOOR_COLOR);
    for wall in &house.walls {
        for opening in wall.check_openings().fitting {
            let hole = opening.hole();
            let (size, center, material) = match opening {
                Opening::Window { .. } => (glass_size(hole), hole.center().extend(0.0), &glass),
                Opening::Door { hinge, opens, .. } => (
                    open_leaf_size(hole),
                    open_leaf_center(hole, hinge, opens, wall.thickness()),
                    &door,
                ),
                Opening::Gap { .. } => continue,
            };
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::from_size(size))),
                MeshMaterial3d(material.clone()),
                wall.transform() * Transform::from_translation(center),
                ChildOf(root.entity),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_leaf_stands_at_its_hinge_on_the_side_it_opens_to() {
        let hole = Rect::new(1.0, 0.0, 1.8, 2.0);
        for (hinge, opens, expected) in [
            (Hinge::Start, Side::Left, Vec3::new(1.02, 1.0, -0.5)),
            (Hinge::Start, Side::Right, Vec3::new(1.02, 1.0, 0.5)),
            (Hinge::End, Side::Left, Vec3::new(1.78, 1.0, -0.5)),
            (Hinge::End, Side::Right, Vec3::new(1.78, 1.0, 0.5)),
        ] {
            let center = open_leaf_center(hole, hinge, opens, 0.2);
            assert!(center.abs_diff_eq(expected, 1e-5), "{center}");
        }
    }
}
