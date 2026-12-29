use crate::{
    cutaway::{self, Revealed},
    equipment::{Equipment, Finish},
    heat_pump::Placement,
    house::{House, HouseRoot},
    outline::{Outline, merged},
    paintable::Paintable,
    selection::{Deselect, Selection, WithoutEdges},
    surface::Surfaces,
    tube::{self, Tube},
};
use bevy::{
    camera::visibility::VisibilitySystems, light::NotShadowCaster, mesh::MeshMergeError, prelude::*,
};

const PIPE_SPACING_METERS: f32 = 0.2;
const WALL_GAP_METERS: f32 = 0.1;
// why: the usual limit for 16 mm pipe, as longer loops resist the flow too much
const LONGEST_LOOP_METERS: f32 = 100.0;
const PIPE_RADIUS_METERS: f32 = 0.008;
const PORT_SPACING_METERS: f32 = 0.05;
pub(crate) const MANIFOLD_DEPTH_METERS: f32 = 0.12;
const SUPPLY_BAR: Bar = Bar {
    height: 0.95,
    from_wall: 0.085,
    port_shift: 0.0,
};
const RETURN_BAR: Bar = Bar {
    height: 0.68,
    from_wall: 0.045,
    port_shift: PORT_SPACING_METERS / 2.0,
};
const BAR_END_METERS: f32 = 0.02;
const BAR_RADIUS_METERS: f32 = 0.017;

const SUPPLY_COLOR: Color = Color::srgb(0.9, 0.2, 0.12);
const RETURN_COLOR: Color = Color::srgb(0.12, 0.4, 0.9);
// why: real pipes are too thin to see from outside the house
const SHOWN_RADIUS_METERS: f32 = 0.013;
const CLEAR_CONCRETE_COLOR: Color = Color::srgba(0.66, 0.66, 0.65, 0.3);

struct Bar {
    height: f32,
    from_wall: f32,
    port_shift: f32,
}

impl Bar {
    fn at(&self, x: f32) -> Vec3 {
        Vec3::new(x, self.height, self.from_wall - MANIFOLD_DEPTH_METERS / 2.0)
    }
}

pub(crate) struct FloorHeating {
    manifold: Transform,
    loops: Vec<Vec<Vec2>>,
    pipe_height: f32,
}

impl FloorHeating {
    pub(crate) fn of(house: &House, manifold: &Placement) -> Self {
        let mut loops: Vec<Vec<Vec2>> = house
            .rooms
            .iter()
            .filter(|room| room.outline.check().is_ok())
            .flat_map(|room| room_loops(&room.outline, manifold.at.y))
            .collect();
        let manifold = manifold.transform(0.0);
        let first_x = |path: &Vec<Vec2>| path.first().map_or(0.0, |point| point.x);
        // why: neighboring ports then serve neighboring rooms, so fewer pipes cross
        let along = (manifold.rotation * Vec3::X).x.signum();
        loops.sort_by(|a, b| (along * first_x(a)).total_cmp(&(along * first_x(b))));
        let pipe_height = house
            .slabs
            .iter()
            .find_map(|slab| Some(slab.top - slab.heating_pipe_depth()?))
            .unwrap_or_default();
        Self {
            manifold,
            loops,
            pipe_height,
        }
    }

    pub(crate) fn loop_count(&self) -> usize {
        self.loops.len()
    }

    pub(crate) fn width(&self) -> f32 {
        self.ports().map(|_| PORT_SPACING_METERS).sum()
    }

    pub(crate) fn supply_inlet(&self) -> Vec3 {
        self.manifold
            .transform_point(SUPPLY_BAR.at(self.width() / 2.0 + BAR_END_METERS))
    }

    pub(crate) fn return_outlet(&self) -> Vec3 {
        self.manifold
            .transform_point(RETURN_BAR.at(-self.width() / 2.0 - BAR_END_METERS))
    }

    pub(crate) fn pipe_length(&self) -> f32 {
        let shown = self.circuits().into_iter().flatten();
        shown.map(|path| tube::length(&path)).sum()
    }

    fn ports(&self) -> impl Iterator<Item = f32> {
        (0_u16..)
            .zip(&self.loops)
            .map(|(number, _)| f32::from(number) * PORT_SPACING_METERS)
    }

    fn port_x(&self, offset: f32, bar: &Bar) -> f32 {
        offset - self.width() / 2.0 + PORT_SPACING_METERS / 4.0 + bar.port_shift
    }

    fn circuits(&self) -> Vec<[Vec<Vec3>; 2]> {
        let in_slab = |point: Vec2| Vec3::new(point.x, self.pipe_height, point.y);
        let from_floor = |path: Vec<Vec2>| -> Vec<Vec3> {
            let entry = path.first().map(|port| in_slab(*port).with_y(0.0));
            entry
                .into_iter()
                .chain(path.into_iter().map(in_slab))
                .collect()
        };
        self.ports()
            .zip(&self.loops)
            .map(|(offset, path)| {
                let lead = |bar: &Bar, room_end: Option<&Vec2>| {
                    let port = bar.at(self.port_x(offset, bar));
                    let port = self.manifold.transform_point(port).xz();
                    let corner = room_end.map(|end| Vec2::new(port.x, end.y));
                    [Some(port), corner].into_iter().flatten()
                };
                let (warm, cool) = path.split_at(path.len() / 2);
                let supply = lead(&SUPPLY_BAR, path.first()).chain(warm.iter().copied());
                let back = lead(&RETURN_BAR, path.last())
                    .chain(cool.iter().rev().copied())
                    .chain(warm.last().copied());
                [from_floor(supply.collect()), from_floor(back.collect())]
            })
            .collect()
    }

    pub(crate) fn manifold_model(&self) -> Result<Equipment, MeshMergeError> {
        let mut manifold = Equipment::default();
        let half_width = self.width() / 2.0 + BAR_END_METERS;
        for bar in [&SUPPLY_BAR, &RETURN_BAR] {
            let ends = [bar.at(-half_width), bar.at(half_width)];
            manifold.rod(Finish::Steel, ends, BAR_RADIUS_METERS)?;
            for offset in self.ports() {
                let port = bar.at(self.port_x(offset, bar));
                let nut = port - Vec3::Y * 0.045;
                manifold.rod(Finish::Steel, [port, nut], 0.009)?;
                manifold.hex_nut(Finish::Brass, [nut, nut - Vec3::Y * 0.02], 0.015)?;
                let pipe = [nut, port.with_y(0.0)];
                manifold.rod(Finish::Pex, pipe, PIPE_RADIUS_METERS)?;
                manifold.rod(
                    Finish::BlackPlastic,
                    [port.with_y(0.0), port.with_y(0.012)],
                    0.014,
                )?;
            }
        }
        for offset in self.ports() {
            let flow_meter = SUPPLY_BAR.at(self.port_x(offset, &SUPPLY_BAR));
            let [base, top] = [0.03, 0.075].map(|rise| flow_meter + Vec3::Y * rise);
            manifold.rod(Finish::RedPlastic, [flow_meter, base], 0.011)?;
            manifold.rod(Finish::WhitePlastic, [base, top], 0.007)?;
            let valve = RETURN_BAR.at(self.port_x(offset, &RETURN_BAR));
            let [base, top] = [0.028, 0.08].map(|rise| valve + Vec3::Y * rise);
            manifold.rod(Finish::BluePlastic, [valve, base], 0.013)?;
            manifold.rounded(
                Finish::WhitePlastic,
                base.midpoint(top),
                Vec3::new(0.036, top.y - base.y, 0.036),
                0.008,
            )?;
        }
        let wall = -MANIFOLD_DEPTH_METERS / 2.0;
        for side in [-1.0, 1.0] {
            let x = side * (half_width - 0.012);
            manifold.block(
                Finish::Steel,
                Vec3::new(x, 0.815, wall + 0.003),
                Vec3::new(0.03, 0.42, 0.006),
            )?;
            for bar in [&SUPPLY_BAR, &RETURN_BAR] {
                let clamp = bar.at(x);
                manifold.rod(Finish::Steel, [clamp.with_z(wall), clamp], 0.008)?;
            }
        }
        Ok(manifold)
    }
}

fn room_loops(outline: &Outline, manifold_y: f32) -> Vec<Vec<Vec2>> {
    let heights = || outline.points().iter().map(|point| point.y);
    let Some((low, high)) = heights().reduce(f32::min).zip(heights().reduce(f32::max)) else {
        return Vec::new();
    };
    let pipe_length = outline.area() / PIPE_SPACING_METERS;
    let count = smallest_count(|count| pipe_length / count <= LONGEST_LOOP_METERS);
    let share = (high - low) / f32::from(count);
    (0..count)
        .filter_map(|number| {
            let start = low + share * f32::from(number);
            serpentine(outline, [start, start + share], manifold_y)
        })
        .collect()
}

fn smallest_count(is_enough: impl Fn(f32) -> bool) -> u16 {
    (1..u16::MAX)
        .find(|&count| is_enough(f32::from(count)))
        .unwrap_or(1)
}

fn serpentine(outline: &Outline, [low, high]: [f32; 2], manifold_y: f32) -> Option<Vec<Vec2>> {
    let half_rows = smallest_count(|half| (high - low) / (2.0 * half) <= PIPE_SPACING_METERS * 1.1);
    let spacing = (high - low) / f32::from(2 * half_rows);
    let mut rows: Vec<(f32, f32, f32)> = (0..2 * half_rows)
        .filter_map(|row| {
            let y = low + spacing * (f32::from(row) + 0.5);
            let (left, right) = outline.extent_at(y)?;
            Some((y, left + WALL_GAP_METERS, right - WALL_GAP_METERS))
        })
        .collect();
    if manifold_y > low.midpoint(high) {
        rows.reverse();
    }
    let lefts = || rows.iter().map(|&(_, left, _)| left);
    let rights = || rows.iter().map(|&(_, _, right)| right);
    let [least_left, most_left] = [f32::min, f32::max].map(|pick| lefts().reduce(pick));
    let [least_right, most_right] = [f32::min, f32::max].map(|pick| rights().reduce(pick));
    // why: the way back runs along the straighter side, where it crosses no row
    let is_right_straighter = most_right? - least_right? <= most_left? - least_left?;
    let (side, inwards) = if is_right_straighter {
        (least_right?, -1.0)
    } else {
        (most_left?, 1.0)
    };
    let turn = side + inwards * PIPE_SPACING_METERS / 2.0;
    let mut path = Vec::new();
    for &[
        (first, first_left, first_right),
        (second, second_left, second_right),
    ] in rows.as_chunks::<2>().0
    {
        let far = if is_right_straighter {
            first_left.max(second_left)
        } else {
            first_right.min(second_right)
        };
        path.extend([(turn, first), (far, first), (far, second), (turn, second)].map(Vec2::from));
    }
    let (first, last) = (path.first()?.y, path.last()?.y);
    path.extend([Vec2::new(side, last), Vec2::new(side, first)]);
    Some(path)
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        show_circuits
            .run_if(resource_changed::<Selection>.or_else(resource_exists_and_changed::<House>))
            .after(Deselect)
            .after(cutaway::restore)
            .before(VisibilitySystems::VisibilityPropagate)
            .before(TransformSystems::Propagate),
    );
}

fn show_circuits(
    selection: Res<Selection>,
    house: Option<Res<House>>,
    root: Single<Entity, With<HouseRoot>>,
    parts: Query<(Entity, &Paintable), Without<Revealed>>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    if selection.0 != Some(Paintable::HeatPump) {
        return Ok(());
    }
    let Some(house) = house else {
        return Ok(());
    };
    let Some(heat_pump) = &house.heat_pump else {
        return Ok(());
    };
    for (entity, &part) in &parts {
        let covers_pipes = match part {
            Paintable::Floor(_) => true,
            Paintable::Slab(number) => {
                (house.slabs.get(number)).is_some_and(|slab| slab.heating_pipe_depth().is_some())
            }
            _ => false,
        };
        if covers_pipes {
            commands.entity(entity).insert(cutaway::replaced());
        }
    }
    let clear_concrete = materials.add(StandardMaterial {
        base_color: CLEAR_CONCRETE_COLOR,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.95,
        ..default()
    });
    for (number, slab) in house.slabs.iter().enumerate() {
        let Some(depth) = slab.heating_pipe_depth() else {
            continue;
        };
        if slab.outline.check().is_err() {
            continue;
        }
        let below_pipes = slab.outline.solid_mesh_below(slab.thickness - depth);
        commands.spawn((
            Revealed,
            Paintable::Slab(number),
            WithoutEdges,
            Mesh3d(meshes.add(slab.surface.wrap(below_pipes)?)),
            surfaces.material(slab.surface),
            Transform::from_xyz(0.0, slab.top - depth, 0.0),
            ChildOf(*root),
        ));
        commands.spawn((
            Revealed,
            Paintable::Slab(number),
            WithoutEdges,
            // why: the shadow of clear concrete would darken the pipes in it
            NotShadowCaster,
            Mesh3d(meshes.add(slab.outline.solid_mesh_below(depth))),
            MeshMaterial3d(clear_concrete.clone()),
            Transform::from_xyz(0.0, slab.top, 0.0),
            ChildOf(*root),
        ));
    }
    let pipe = Tube {
        radius: SHOWN_RADIUS_METERS,
        bend: PIPE_SPACING_METERS / 2.0,
        sides: 6,
    };
    let circuits = FloorHeating::of(&house, &heat_pump.manifold).circuits();
    let supplies = circuits.iter().map(|[supply, _]| supply);
    let returns = circuits.iter().map(|[_, back]| back);
    let mut show = |mesh: Option<Mesh>, color: Color| {
        if let Some(mesh) = mesh {
            commands.spawn((
                Revealed,
                Paintable::HeatPump,
                WithoutEdges,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: color,
                    perceptual_roughness: 0.6,
                    ..default()
                })),
                ChildOf(*root),
            ));
        }
    };
    show(merged(supplies.map(|path| pipe.mesh(path)))?, SUPPLY_COLOR);
    show(merged(returns.map(|path| pipe.mesh(path)))?, RETURN_COLOR);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn loops_stay_in_their_room_and_within_the_length_limit() {
        let house = house::parse(include_str!("../houses/askersund.ron")).unwrap();
        for room in &house.rooms {
            let loops = room_loops(&room.outline, 11.5);
            assert!(!loops.is_empty(), "{}", room.name);
            let mut total = 0.0;
            for path in loops {
                for point in &path {
                    let (left, right) = room.outline.extent_at(point.y).unwrap();
                    assert!(left < point.x && point.x < right, "{}: {point}", room.name);
                }
                let corners: Vec<Vec3> = path.iter().map(|point| point.extend(0.0)).collect();
                let length = tube::length(&corners);
                assert!(
                    length < LONGEST_LOOP_METERS * 1.05,
                    "{}: {length}",
                    room.name
                );
                total += length;
            }
            let expected = room.outline.area() / PIPE_SPACING_METERS;
            assert!(
                (total / expected - 1.0).abs() < 0.3,
                "{}: {total} {expected}",
                room.name
            );
        }
    }
}
