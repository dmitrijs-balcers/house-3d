use crate::house::{House, HouseRoot};
use bevy::{platform::collections::HashMap, prelude::*};
use serde::Deserialize;

const MAX_SIZE_METERS: f32 = 20.0;
const COUNTER_HEIGHT_METERS: f32 = 0.9;
const PANEL_METERS: f32 = 0.02;
const PANEL_GAP_METERS: f32 = 0.01;
const LEG_METERS: f32 = 0.05;

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fixture {
    kind: FixtureKind,
    at: Vec2,
    size: Option<Vec2>,
    // why: in degrees clockwise on the plan, where 0 puts the back towards the top of the drawing
    #[serde(default)]
    rotation: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
enum FixtureKind {
    Bathtub,
    Bed,
    Chair,
    Counter,
    Dresser,
    Fridge,
    HeatPump,
    Hob,
    LaundryTower,
    Shower,
    Sink,
    Sofa,
    Table,
    Television,
    Toilet,
    VentilationUnit,
    Wardrobe,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FixtureProblem {
    TooSmall,
    TooLarge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Finish {
    Wood,
    White,
    Worktop,
    Metal,
    Black,
    Water,
    Linen,
    Blanket,
    Upholstery,
    RedCloth,
    GreenCloth,
    BlueCloth,
}

impl Finish {
    fn color(self) -> Color {
        match self {
            Self::Wood => Color::srgb(0.6, 0.44, 0.29),
            Self::White => Color::srgb(0.95, 0.95, 0.94),
            Self::Worktop => Color::srgb(0.45, 0.44, 0.43),
            Self::Metal => Color::srgb(0.66, 0.68, 0.7),
            Self::Black => Color::srgb(0.08, 0.08, 0.09),
            Self::Water => Color::srgb(0.55, 0.78, 0.88),
            Self::Linen => Color::srgb(0.93, 0.92, 0.88),
            Self::Blanket => Color::srgb(0.45, 0.58, 0.72),
            Self::Upholstery => Color::srgb(0.5, 0.56, 0.54),
            Self::RedCloth => Color::srgb(0.75, 0.42, 0.38),
            Self::GreenCloth => Color::srgb(0.5, 0.64, 0.47),
            Self::BlueCloth => Color::srgb(0.42, 0.53, 0.7),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Part {
    min: Vec3,
    max: Vec3,
    finish: Finish,
}

impl Part {
    fn new(footprint: Rect, bottom: f32, top: f32, finish: Finish) -> Self {
        Self {
            min: Vec3::new(footprint.min.x, bottom, footprint.min.y),
            max: Vec3::new(footprint.max.x, top, footprint.max.y),
            finish,
        }
    }

    fn size(&self) -> Vec3 {
        self.max - self.min
    }

    fn unit_cube_transform(&self) -> Transform {
        Transform::from_translation(self.min.midpoint(self.max)).with_scale(self.size())
    }
}

impl Fixture {
    pub(crate) fn check(&self) -> Result<(), FixtureProblem> {
        let size = self.size();
        if !size.cmple(Vec2::splat(MAX_SIZE_METERS)).all() {
            return Err(FixtureProblem::TooLarge);
        }
        let is_solid = |part: &Part| part.size().min_element() > 0.0;
        if size.min_element() > 0.0 && self.parts().iter().all(is_solid) {
            Ok(())
        } else {
            Err(FixtureProblem::TooSmall)
        }
    }

    fn size(&self) -> Vec2 {
        self.size.unwrap_or_else(|| self.kind.usual_size())
    }

    fn transform(&self) -> Transform {
        // why: plan y becomes world z, which reverses the direction of a turn around Y
        let turn = -self.rotation.to_radians();
        Transform::from_xyz(self.at.x, 0.0, self.at.y).with_rotation(Quat::from_rotation_y(turn))
    }

    fn parts(&self) -> Vec<Part> {
        let half_size = self.size() / 2.0;
        let footprint = Rect {
            min: -half_size,
            max: half_size,
        };
        match self.kind {
            FixtureKind::Bathtub => bathtub(footprint),
            FixtureKind::Bed => bed(footprint),
            FixtureKind::Chair => chair(footprint),
            FixtureKind::Counter => counter(footprint),
            FixtureKind::Dresser => dresser(footprint),
            FixtureKind::Fridge => fridge(footprint),
            FixtureKind::HeatPump => heat_pump(footprint),
            FixtureKind::Hob => hob(footprint),
            FixtureKind::LaundryTower => laundry_tower(footprint),
            FixtureKind::Shower => shower(footprint),
            FixtureKind::Sink => sink(footprint),
            FixtureKind::Sofa => sofa(footprint),
            FixtureKind::Table => table(footprint),
            FixtureKind::Television => vec![Part::new(footprint, 1.0, 1.66, Finish::Black)],
            FixtureKind::Toilet => toilet(footprint),
            FixtureKind::VentilationUnit => vec![Part::new(footprint, 1.9, 2.5, Finish::Metal)],
            FixtureKind::Wardrobe => wardrobe(footprint),
        }
    }
}

impl FixtureKind {
    fn usual_size(self) -> Vec2 {
        let (width, depth) = match self {
            Self::Bathtub => (1.7, 0.7),
            Self::Bed => (1.0, 2.15),
            Self::Chair => (0.48, 0.52),
            Self::Counter | Self::Fridge | Self::LaundryTower => (0.6, 0.6),
            Self::Dresser => (1.5, 0.5),
            Self::HeatPump => (0.7, 0.8),
            Self::Hob => (0.58, 0.5),
            Self::Shower => (0.9, 0.9),
            Self::Sink => (0.5, 0.36),
            Self::Sofa => (2.0, 0.93),
            Self::Table => (1.4, 0.6),
            Self::Television => (1.17, 0.05),
            Self::Toilet => (0.38, 0.6),
            Self::VentilationUnit => (0.75, 0.56),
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

fn legs(footprint: Rect, height: f32) -> impl Iterator<Item = Part> {
    let corners = inset(footprint, Vec2::splat(LEG_METERS / 2.0));
    [
        corners.min,
        corners.max,
        Vec2::new(corners.min.x, corners.max.y),
        Vec2::new(corners.max.x, corners.min.y),
    ]
    .into_iter()
    .map(move |corner| {
        let leg = centered(corner, Vec2::splat(LEG_METERS));
        Part::new(leg, 0.0, height, Finish::Wood)
    })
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
    basin(
        footprint,
        [0.0, 0.42, 0.56],
        0.07,
        [Finish::White, Finish::Water],
    )
}

fn bed(footprint: Rect) -> Vec<Part> {
    const HEADBOARD_METERS: f32 = 0.05;
    const PILLOW_ZONE_METERS: f32 = 0.55;
    const MAX_PILLOW_ZONE_WIDTH_METERS: f32 = 1.2;
    let (headboard, rest) = split_depth(footprint, HEADBOARD_METERS);
    let (pillow_zone, blanket) = split_depth(rest, PILLOW_ZONE_METERS);
    let mut parts = vec![
        Part::new(headboard, 0.0, 0.9, Finish::Wood),
        Part::new(rest, 0.0, 0.28, Finish::Wood),
        Part::new(pillow_zone, 0.28, 0.48, Finish::Linen),
        Part::new(blanket, 0.28, 0.52, Finish::Blanket),
    ];
    parts.extend(
        columns(pillow_zone, MAX_PILLOW_ZONE_WIDTH_METERS)
            .into_iter()
            .map(|side| Part::new(inset(side, Vec2::splat(0.08)), 0.48, 0.6, Finish::White)),
    );
    parts
}

fn chair(footprint: Rect) -> Vec<Part> {
    const SEAT_HEIGHT_METERS: f32 = 0.42;
    let (backrest, _) = split_depth(footprint, LEG_METERS);
    let mut parts = vec![
        Part::new(footprint, SEAT_HEIGHT_METERS, 0.46, Finish::Upholstery),
        Part::new(backrest, 0.46, 0.9, Finish::Upholstery),
    ];
    parts.extend(legs(footprint, SEAT_HEIGHT_METERS));
    parts
}

fn counter(footprint: Rect) -> Vec<Part> {
    const WORKTOP_BOTTOM_METERS: f32 = COUNTER_HEIGHT_METERS - 0.04;
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![
        Part::new(body, 0.0, WORKTOP_BOTTOM_METERS, Finish::Worktop),
        Part::new(
            footprint,
            WORKTOP_BOTTOM_METERS,
            COUNTER_HEIGHT_METERS,
            Finish::Worktop,
        ),
    ];
    let doors = [(0.1, WORKTOP_BOTTOM_METERS - PANEL_GAP_METERS)];
    parts.extend(front_panels(front, 0.6, &doors, Finish::White));
    parts
}

fn dresser(footprint: Rect) -> Vec<Part> {
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![Part::new(body, 0.0, 0.8, Finish::Wood)];
    let drawers = [(0.05, 0.28), (0.3, 0.53), (0.55, 0.78)];
    parts.extend(front_panels(front, 0.8, &drawers, Finish::White));
    parts
}

fn fridge(footprint: Rect) -> Vec<Part> {
    let (body, front) = split_front(footprint, PANEL_METERS);
    let mut parts = vec![Part::new(body, 0.0, 2.0, Finish::Metal)];
    let doors = [(0.05, 0.7), (0.72, 1.98)];
    parts.extend(front_panels(
        front,
        footprint.width(),
        &doors,
        Finish::White,
    ));
    parts
}

fn heat_pump(footprint: Rect) -> Vec<Part> {
    let (body, front) = split_front(footprint, PANEL_METERS);
    let display = centered(front.center(), Vec2::new(0.25, front.height()));
    vec![
        Part::new(body, 0.0, 1.8, Finish::White),
        Part::new(display, 1.35, 1.5, Finish::Black),
    ]
}

fn hob(footprint: Rect) -> Vec<Part> {
    const GLASS_TOP_METERS: f32 = COUNTER_HEIGHT_METERS + 0.01;
    let burner_size = Vec2::splat(footprint.size().min_element() * 0.3);
    let quarter = footprint.size() / 4.0;
    let mut parts = vec![Part::new(
        footprint,
        COUNTER_HEIGHT_METERS,
        GLASS_TOP_METERS,
        Finish::Black,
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
                Finish::Metal,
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
                Part::new(body, bottom, bottom + MACHINE_HEIGHT_METERS, Finish::White),
                Part::new(door, bottom + 0.25, bottom + 0.59, Finish::Black),
            ]
        })
        .collect()
}

fn shower(footprint: Rect) -> Vec<Part> {
    const HEAD_HEIGHT_METERS: f32 = 2.05;
    let mut parts = basin(
        footprint,
        [0.0, 0.03, 0.06],
        0.04,
        [Finish::White, Finish::Water],
    );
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
        Part::new(pipe, 0.06, HEAD_HEIGHT_METERS, Finish::Metal),
        Part::new(
            arm,
            HEAD_HEIGHT_METERS,
            HEAD_HEIGHT_METERS + 0.03,
            Finish::Metal,
        ),
        Part::new(
            head,
            HEAD_HEIGHT_METERS - 0.02,
            HEAD_HEIGHT_METERS,
            Finish::Metal,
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
        [Finish::White, Finish::Metal],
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
            Finish::Metal,
        ),
        Part::new(
            spout,
            SPOUT_TOP_METERS - RIM_METERS,
            SPOUT_TOP_METERS,
            Finish::Metal,
        ),
    ]);
    parts
}

fn sofa(footprint: Rect) -> Vec<Part> {
    let (backrest, seat) = split_depth(footprint, 0.22);
    vec![
        Part::new(backrest, 0.0, 0.8, Finish::Upholstery),
        Part::new(seat, 0.0, 0.42, Finish::Upholstery),
    ]
}

fn table(footprint: Rect) -> Vec<Part> {
    const TOP_BOTTOM_METERS: f32 = 0.71;
    let mut parts = vec![Part::new(footprint, TOP_BOTTOM_METERS, 0.74, Finish::Wood)];
    parts.extend(legs(footprint, TOP_BOTTOM_METERS));
    parts
}

fn toilet(footprint: Rect) -> Vec<Part> {
    let (tank, front) = split_depth(footprint, 0.17);
    let bowl = inset(front, Vec2::new(0.02, 0.0));
    let foot = inset(front, Vec2::new(0.08, 0.06));
    let opening = inset(bowl, Vec2::splat(0.08));
    vec![
        Part::new(tank, 0.0, 0.8, Finish::White),
        Part::new(foot, 0.0, 0.25, Finish::White),
        Part::new(bowl, 0.25, 0.42, Finish::White),
        Part::new(opening, 0.42, 0.425, Finish::Water),
    ]
}

// why: left open like the drawing's symbol, so that its clothes tell it apart from other boxes
fn wardrobe(footprint: Rect) -> Vec<Part> {
    const HEIGHT_METERS: f32 = 2.1;
    const RAIL_HEIGHT_METERS: f32 = 1.8;
    const RAIL_METERS: f32 = 0.03;
    const CLOTHES_SPACING_METERS: f32 = 0.18;
    const CLOTHES: [Finish; 4] = [
        Finish::BlueCloth,
        Finish::Linen,
        Finish::RedCloth,
        Finish::GreenCloth,
    ];
    let (back, rest) = split_depth(footprint, PANEL_METERS);
    let inside = inset(rest, Vec2::new(PANEL_METERS, 0.0));
    let left = Rect {
        max: Vec2::new(inside.min.x, rest.max.y),
        ..rest
    };
    let right = Rect {
        min: Vec2::new(inside.max.x, rest.min.y),
        ..rest
    };
    let rail = centered(inside.center(), Vec2::new(inside.width(), RAIL_METERS));
    let mut parts = [back, left, right]
        .map(|side| Part::new(side, 0.0, HEIGHT_METERS, Finish::Wood))
        .to_vec();
    parts.extend([
        Part::new(inside, 0.0, 0.1, Finish::Wood),
        Part::new(
            rail,
            RAIL_HEIGHT_METERS,
            RAIL_HEIGHT_METERS + RAIL_METERS,
            Finish::Metal,
        ),
    ]);
    parts.extend(
        columns(inside, CLOTHES_SPACING_METERS)
            .into_iter()
            .zip(CLOTHES.into_iter().cycle())
            .map(|(space, finish)| {
                let garment = inset(space, space.size() * Vec2::new(0.25, 0.08));
                Part::new(garment, 0.7, RAIL_HEIGHT_METERS, finish)
            }),
    );
    parts
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_fixtures);
}

fn spawn_fixtures(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let unit_cube = meshes.add(Cuboid::from_length(1.0));
    let mut finishes = HashMap::new();
    for fixture in &house.fixtures {
        if let Err(problem) = fixture.check() {
            warn!("Skipping {:?} at {}: {problem:?}", fixture.kind, fixture.at);
            continue;
        }
        for part in fixture.parts() {
            let material = finishes
                .entry(part.finish)
                .or_insert_with(|| materials.add(part.finish.color()));
            commands.spawn((
                Mesh3d(unit_cube.clone()),
                MeshMaterial3d(material.clone()),
                fixture.transform() * part.unit_cube_transform(),
                ChildOf(root.entity),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE_METERS: f32 = 1e-4;

    const ALL_KINDS: [FixtureKind; 17] = [
        FixtureKind::Bathtub,
        FixtureKind::Bed,
        FixtureKind::Chair,
        FixtureKind::Counter,
        FixtureKind::Dresser,
        FixtureKind::Fridge,
        FixtureKind::HeatPump,
        FixtureKind::Hob,
        FixtureKind::LaundryTower,
        FixtureKind::Shower,
        FixtureKind::Sink,
        FixtureKind::Sofa,
        FixtureKind::Table,
        FixtureKind::Television,
        FixtureKind::Toilet,
        FixtureKind::VentilationUnit,
        FixtureKind::Wardrobe,
    ];

    fn fixture(kind: FixtureKind, size: Option<Vec2>) -> Fixture {
        Fixture {
            kind,
            at: Vec2::new(2.0, 3.0),
            size,
            rotation: 0.0,
        }
    }

    #[test]
    fn parts_fill_the_footprint_without_leaving_it() {
        for kind in ALL_KINDS {
            for scale in [1.0, 1.7] {
                let size = kind.usual_size() * scale;
                let fixture = fixture(kind, Some(size));
                assert_eq!(fixture.check(), Ok(()), "{kind:?}");

                let parts = fixture.parts();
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
}
