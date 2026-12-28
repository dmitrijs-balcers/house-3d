use crate::{
    house::{Finishes, House, HouseRoot},
    outline::Outline,
    paintable::{Finish, Paintable},
    surface::Surfaces,
};
use bevy::{light::NotShadowCaster, mesh::MeshMergeError, prelude::*};
use serde::Deserialize;
use std::f32::consts::FRAC_PI_2;

const GLASS_COLOR: Color = Color::srgba(0.02, 0.03, 0.035, 0.35);
const GLASS_THICKNESS_METERS: f32 = 0.02;
const DOOR_THICKNESS_METERS: f32 = 0.04;
const FRAME_WIDTH_METERS: f32 = 0.07;
const FRAME_DEPTH_METERS: f32 = 0.08;
const CASING_WIDTH_METERS: f32 = 0.025;
const CASING_OVERHANG_METERS: f32 = 0.015;
const HANDLE_HEIGHT_METERS: f32 = 1.05;
const HANDLE_SIZE: Vec3 = Vec3::new(0.14, 0.025, 0.16);

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) enum Opening {
    Window {
        at: f32,
        width: f32,
        sill: f32,
        height: f32,
        // why: only a window with a sloped top needs this
        end_height: Option<f32>,
        #[serde(default = "one_column")]
        columns: u8,
        transom: Option<f32>,
    },
    Door {
        at: f32,
        width: f32,
        height: f32,
        hinge: Hinge,
        opens: Side,
        #[serde(default)]
        kind: DoorKind,
    },
    Gap {
        at: f32,
        width: f32,
        height: f32,
    },
}

fn one_column() -> u8 {
    1
}

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum DoorKind {
    #[default]
    Interior,
    Entrance,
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

impl Side {
    pub(crate) fn sign(self) -> f32 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }
}

// why: in wall coordinates, where x runs along the wall and y towards its right side
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DoorSwing {
    pub(crate) hinge: Vec2,
    pub(crate) closed: Vec2,
    pub(crate) open: Vec2,
}

impl DoorSwing {
    pub(crate) fn arc(&self) -> impl Iterator<Item = Vec2> {
        const STEPS: u8 = 24;
        let (closed, open) = (self.closed - self.hinge, self.open - self.hinge);
        (0..=STEPS).map(move |step| {
            let (sin, cos) = (FRAC_PI_2 * f32::from(step) / f32::from(STEPS)).sin_cos();
            self.hinge + closed * cos + open * sin
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hole {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    pub(crate) left_top: f32,
    pub(crate) right_top: f32,
}

impl Hole {
    pub(crate) fn bounds(&self) -> Rect {
        Rect {
            min: Vec2::new(self.left, self.bottom),
            max: Vec2::new(self.right, self.left_top.max(self.right_top)),
        }
    }

    pub(crate) fn area(&self) -> f32 {
        (self.right - self.left) * (self.left_top.midpoint(self.right_top) - self.bottom)
    }

    pub(crate) fn lowest_top(&self) -> f32 {
        self.left_top.min(self.right_top)
    }

    fn rise_per_meter(&self) -> f32 {
        (self.right_top - self.left_top) / (self.right - self.left)
    }

    fn top_at(&self, x: f32) -> f32 {
        self.left_top + (x - self.left) * self.rise_per_meter()
    }

    fn corners(&self) -> [Vec2; 4] {
        [
            Vec2::new(self.left, self.bottom),
            Vec2::new(self.right, self.bottom),
            Vec2::new(self.right, self.right_top),
            Vec2::new(self.left, self.left_top),
        ]
    }

    fn inset(&self, margin: f32) -> Self {
        let (left, right) = (self.left + margin, self.right - margin);
        let top_drop = margin * self.rise_per_meter().hypot(1.0);
        Self {
            left,
            right,
            bottom: self.bottom + margin,
            left_top: self.top_at(left) - top_drop,
            right_top: self.top_at(right) - top_drop,
        }
    }

    fn border(&self, width: f32) -> Vec<Outline> {
        let outer = self.corners();
        let inner = self.inset(width).corners();
        let next = |corners: [Vec2; 4]| corners.into_iter().cycle().skip(1);
        outer
            .into_iter()
            .zip(next(outer))
            .zip(next(inner).zip(inner))
            .map(|((from, to), (inner_to, inner_from))| {
                Outline::new(vec![from, to, inner_to, inner_from])
            })
            .collect()
    }

    fn upright_bars(&self, columns: u8) -> impl Iterator<Item = Outline> {
        let step = (self.right - self.left) / f32::from(columns.max(1));
        (1..columns).map(move |number| {
            let middle = self.left + step * f32::from(number);
            let (left, right) = (
                middle - FRAME_WIDTH_METERS / 2.0,
                middle + FRAME_WIDTH_METERS / 2.0,
            );
            Outline::new(vec![
                Vec2::new(left, self.bottom),
                Vec2::new(right, self.bottom),
                Vec2::new(right, self.top_at(right)),
                Vec2::new(left, self.top_at(left)),
            ])
        })
    }

    fn level_bar(&self, middle: f32) -> Outline {
        let half = Vec2::Y * FRAME_WIDTH_METERS / 2.0;
        let (from, to) = (Vec2::new(self.left, middle), Vec2::new(self.right, middle));
        Outline::new(vec![from - half, to - half, to + half, from + half])
    }
}

impl Opening {
    pub(crate) fn hole(&self) -> Hole {
        let (at, width, bottom, height, end_height) = match *self {
            Self::Window {
                at,
                width,
                sill,
                height,
                end_height,
                ..
            } => (at, width, sill, height, end_height.unwrap_or(height)),
            Self::Door {
                at, width, height, ..
            }
            | Self::Gap { at, width, height } => (at, width, 0.0, height, height),
        };
        Hole {
            left: at,
            right: at + width,
            bottom,
            left_top: bottom + height,
            right_top: bottom + end_height,
        }
    }

    pub(crate) fn swing(&self, wall_thickness: f32) -> Option<DoorSwing> {
        let Self::Door { hinge, opens, .. } = *self else {
            return None;
        };
        let Hole { left, right, .. } = self.hole();
        let (hinge, latch) = match hinge {
            Hinge::Start => (left, right),
            Hinge::End => (right, left),
        };
        let face = opens.sign() * wall_thickness / 2.0;
        Some(DoorSwing {
            hinge: Vec2::new(hinge, face),
            closed: Vec2::new(latch, face),
            open: Vec2::new(hinge, face + opens.sign() * (right - left)),
        })
    }
}

fn frame(hole: Hole, wall_thickness: f32, bars: Vec<Outline>) -> Result<Mesh, MeshMergeError> {
    let casing_depth = wall_thickness + 2.0 * CASING_OVERHANG_METERS;
    let casing = hole
        .border(CASING_WIDTH_METERS)
        .into_iter()
        .map(|part| part.upright_solid_mesh(casing_depth));
    let sash = hole
        .inset(CASING_WIDTH_METERS)
        .border(FRAME_WIDTH_METERS)
        .into_iter()
        .chain(bars)
        .map(|part| part.upright_solid_mesh(FRAME_DEPTH_METERS));
    let mut parts = casing.chain(sash);
    let mut whole = parts
        .next()
        .unwrap_or_else(|| Cuboid::default().mesh().build());
    parts.try_for_each(|part| whole.merge(&part))?;
    Ok(whole)
}

fn window_bars(hole: Hole, columns: u8, transom: Option<f32>) -> Vec<Outline> {
    let clear = hole.inset(CASING_WIDTH_METERS + FRAME_WIDTH_METERS);
    clear
        .upright_bars(columns)
        .chain(transom.map(|height| clear.level_bar(height)))
        .collect()
}

fn open_leaf_size(hole: Rect) -> Vec3 {
    Vec3::new(DOOR_THICKNESS_METERS, hole.height(), hole.width())
}

fn open_leaf_center(hole: Rect, hinge: Hinge, opens: Side, wall_thickness: f32) -> Vec3 {
    let x = match hinge {
        Hinge::Start => hole.min.x + DOOR_THICKNESS_METERS / 2.0,
        Hinge::End => hole.max.x - DOOR_THICKNESS_METERS / 2.0,
    };
    let z = opens.sign() * wall_thickness.midpoint(hole.width());
    Vec3::new(x, hole.center().y, z)
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_glass_and_doors);
}

fn spawn_glass_and_doors(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Finishes {
        frames,
        entrance,
        doors,
        ..
    } = house.finishes;
    let glass = materials.add(StandardMaterial {
        base_color: GLASS_COLOR,
        // why: ordinary blending would fade the reflections together with the glass
        alpha_mode: AlphaMode::Premultiplied,
        perceptual_roughness: 0.05,
        reflectance: 0.8,
        ..default()
    });
    let steel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.76, 0.78),
        perceptual_roughness: 0.35,
        ..default()
    });
    for wall in &house.walls {
        for opening in wall.check_openings(&house.roofs).fitting {
            let hole = opening.hole();
            let bounds = hole.bounds();
            match opening {
                Opening::Window {
                    columns, transom, ..
                } => {
                    let bars = window_bars(hole, columns, transom);
                    commands.spawn((
                        Paintable::Finish(Finish::Frames),
                        Mesh3d(meshes.add(frames.wrap(frame(hole, wall.thickness(), bars)?)?)),
                        surfaces.material(frames),
                        wall.transform(),
                        ChildOf(root.entity),
                    ));
                    let pane = Outline::new(hole.inset(CASING_WIDTH_METERS).corners().to_vec());
                    commands.spawn((
                        Paintable::Finish(Finish::Frames),
                        Mesh3d(meshes.add(pane.upright_solid_mesh(GLASS_THICKNESS_METERS))),
                        MeshMaterial3d(glass.clone()),
                        // why: sunlight should reach the rooms
                        NotShadowCaster,
                        wall.transform(),
                        ChildOf(root.entity),
                    ));
                }
                Opening::Door {
                    kind: DoorKind::Interior,
                    hinge,
                    opens,
                    ..
                } => {
                    let leaf = Cuboid::from_size(open_leaf_size(bounds));
                    let center = open_leaf_center(bounds, hinge, opens, wall.thickness());
                    commands.spawn((
                        Paintable::Finish(Finish::Doors),
                        Mesh3d(meshes.add(doors.wrap(leaf.into())?)),
                        surfaces.material(doors),
                        wall.transform() * Transform::from_translation(center),
                        ChildOf(root.entity),
                    ));
                }
                Opening::Door {
                    kind: DoorKind::Entrance,
                    hinge,
                    ..
                } => {
                    let leaf = Outline::new(hole.inset(CASING_WIDTH_METERS).corners().to_vec());
                    commands.spawn((
                        Paintable::Finish(Finish::Entrance),
                        Mesh3d(meshes.add(entrance.wrap(frame(
                            hole,
                            wall.thickness(),
                            vec![leaf],
                        )?)?)),
                        surfaces.material(entrance),
                        wall.transform(),
                        ChildOf(root.entity),
                    ));
                    let from_edge = CASING_WIDTH_METERS + FRAME_WIDTH_METERS + HANDLE_SIZE.x / 2.0;
                    let x = match hinge {
                        Hinge::Start => hole.right - from_edge,
                        Hinge::End => hole.left + from_edge,
                    };
                    commands.spawn((
                        Paintable::Finish(Finish::Entrance),
                        Mesh3d(meshes.add(Cuboid::from_size(HANDLE_SIZE))),
                        MeshMaterial3d(steel.clone()),
                        wall.transform() * Transform::from_xyz(x, HANDLE_HEIGHT_METERS, 0.0),
                        ChildOf(root.entity),
                    ));
                }
                Opening::Gap { .. } => {}
            }
        }
    }
    Ok(())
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

    #[test]
    fn door_swings_from_closed_to_open_around_its_hinge() {
        let door = Opening::Door {
            at: 1.0,
            width: 0.8,
            height: 2.0,
            hinge: Hinge::End,
            opens: Side::Left,
            kind: DoorKind::Interior,
        };
        let swing = door.swing(0.2).unwrap();
        assert!(swing.hinge.abs_diff_eq(Vec2::new(1.8, -0.1), 1e-5));
        assert!(swing.closed.abs_diff_eq(Vec2::new(1.0, -0.1), 1e-5));
        assert!(swing.open.abs_diff_eq(Vec2::new(1.8, -0.9), 1e-5));

        let arc: Vec<Vec2> = swing.arc().collect();
        assert!(arc.first().unwrap().abs_diff_eq(swing.closed, 1e-5));
        assert!(arc.last().unwrap().abs_diff_eq(swing.open, 1e-5));
        for point in arc {
            assert!((point.distance(swing.hinge) - 0.8).abs() < 1e-5);
        }
    }

    #[test]
    fn frame_border_and_glass_fill_a_sloped_hole() {
        let hole = Hole {
            left: 1.0,
            right: 3.0,
            bottom: 0.0,
            left_top: 3.8,
            right_top: 2.9,
        };
        let area = |hole: Hole| Outline::new(hole.corners().to_vec()).area();
        let border: f32 = hole.border(0.1).iter().map(Outline::area).sum();
        assert!((border + area(hole.inset(0.1)) - area(hole)).abs() < 1e-4);

        let slope = hole.inset(0.1).rise_per_meter();
        assert!((slope - hole.rise_per_meter()).abs() < 1e-4);
    }
}
