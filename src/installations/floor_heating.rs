use crate::{
    geometry::{
        outline::{Outline, merged},
        placement::at_level,
        polygon::pairs,
        tube::{self, Tube},
    },
    house::{
        House, HouseRoot,
        paintable::{Installation, Paintable},
        slab::Slab,
    },
    inspect::reveal::Reveal,
    installations::{
        clashes::{Run, System},
        equipment::{Equipment, Finish},
        heat_pump::HeatPump,
        heating_layout::{
            self, HeatedRoom, Layout, PIPE_RADIUS_METERS, ROW_SPACING_METERS, Site, Upright,
        },
        isolation::Serves,
        overlays::Overlays,
        run_look::{RunKind, RunLooks},
    },
    view::camera::View,
};
use bevy::{mesh::MeshMergeError, prelude::*};
use std::sync::{Mutex, PoisonError};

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

// why: real pipes are too thin to see from outside the house
const SHOWN_RADIUS_METERS: f32 = 0.013;

// why: enough to go back and forth between the houses, while a file edited by hand may give any number
const REMEMBERED_LAYOUTS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Flow {
    Supply,
    Return,
}

impl Flow {
    pub(crate) const ALL: [Self; 2] = [Self::Supply, Self::Return];

    pub(crate) fn color(self) -> Color {
        match self {
            Self::Supply => Color::srgb(0.9, 0.2, 0.12),
            Self::Return => Color::srgb(0.12, 0.4, 0.9),
        }
    }
}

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

#[derive(Debug)]
pub(crate) struct FloorHeating {
    manifold: Transform,
    // why: each from its supply port to its return port, below the floor
    loops: Vec<Vec<Vec3>>,
    pub(crate) cold_rooms: Vec<String>,
}

impl FloorHeating {
    pub(crate) fn of(house: &House, heat_pump: &HeatPump) -> Option<Self> {
        let place = &heat_pump.manifold;
        let has_manifold =
            |slab: &&Slab| slab.outline.contains(place.at) && slab.heating_pipe_depth().is_some();
        let foundation = house.slabs.iter().find(has_manifold)?;
        let manifold = place.transform(0.0);
        let to_manifold = manifold.compute_affine().inverse();
        let seen = |point: Vec3| to_manifold.transform_point3(point).xz();
        let seen_outline = |outline: &Outline| {
            let points = outline.points().iter();
            Outline::new(points.map(|point| seen(at_level(*point, 0.0))).collect())
        };
        let level = heat_pump.heating_pipe_height;
        let pipes = house.plumbing.iter().flat_map(|of| of.runs(house));
        let uprights = pipes.flat_map(|pipe| {
            let steps: Vec<(Vec3, Vec3)> = pairs(&pipe.path).collect();
            let through = steps
                .into_iter()
                .filter(|(from, to)| (from.y > level) != (to.y > level));
            through.map(move |(from, to)| Upright {
                at: seen(from.lerp(to, (level - from.y) / (to.y - from.y))),
                radius: pipe.radius,
            })
        });
        let rooms = house.rooms.iter().map(|room| HeatedRoom {
            name: room.name.clone(),
            outline: seen_outline(&room.outline),
        });
        let layout = layout_for(Site {
            foundation: seen_outline(&foundation.outline),
            rooms: rooms.collect(),
            uprights: uprights.collect(),
        });
        let in_slab = |point: Vec2| manifold.transform_point(at_level(point, level));
        Some(Self {
            manifold,
            loops: (layout.loops.into_iter())
                .map(|path| {
                    let path: Vec<Vec3> = path.into_iter().map(in_slab).collect();
                    let to_floor = |port: Option<&Vec3>| port.map(|port| port.with_y(0.0));
                    let (supply, back) = (to_floor(path.first()), to_floor(path.last()));
                    supply.into_iter().chain(path).chain(back).collect()
                })
                .collect(),
            cold_rooms: layout.cold_rooms,
        })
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
        self.loops.iter().map(|path| tube::length(path)).sum()
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = Run> {
        (1..).zip(&self.loops).map(|(number, path)| Run {
            system: System::FloorHeating,
            name: format!("loop {number} of the floor heating"),
            radius: PIPE_RADIUS_METERS,
            path: path.clone(),
        })
    }

    fn ports(&self) -> impl Iterator<Item = f32> {
        (0_u16..)
            .zip(&self.loops)
            .map(|(number, _)| f32::from(number) * PORT_SPACING_METERS)
    }

    fn port_x(&self, offset: f32, bar: &Bar) -> f32 {
        port_x(offset, self.width(), bar)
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

fn ports(number: u16, loops: u16) -> [Vec2; 2] {
    let offset = f32::from(number) * PORT_SPACING_METERS;
    let width = f32::from(loops) * PORT_SPACING_METERS;
    [&SUPPLY_BAR, &RETURN_BAR].map(|bar| bar.at(port_x(offset, width, bar)).xz())
}

// why: one click on a finish reads the house twice, and laying the same loops again took most of that time
fn layout_for(site: Site) -> Layout {
    static NEWEST_FIRST: Mutex<Vec<(Site, Layout)>> = Mutex::new(Vec::new());
    let mut remembered = NEWEST_FIRST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, layout)) = remembered.iter().find(|(before, _)| *before == site) {
        return layout.clone();
    }
    let layout = heating_layout::lay(&site, ports);
    remembered.truncate(REMEMBERED_LAYOUTS - 1);
    remembered.insert(0, (site, layout.clone()));
    layout
}

fn port_x(offset: f32, width: f32, bar: &Bar) -> f32 {
    offset - width / 2.0 + PORT_SPACING_METERS / 4.0 + bar.port_shift
}

fn supply_and_return(path: &[Vec3]) -> [Vec<Vec3>; 2] {
    let half = tube::length(path) / 2.0;
    let is_supply = |corner: &usize| {
        path.get(..=*corner)
            .is_some_and(|supply| tube::length(supply) <= half)
    };
    let far_end = (0..path.len()).take_while(is_supply).last().unwrap_or(0);
    let (supply, _) = path.split_at(path.len().min(far_end + 1));
    let (_, back) = path.split_at(far_end);
    [supply.to_vec(), back.to_vec()]
}

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, show_circuits.in_set(Reveal));
}

fn show_circuits(
    overlays: Res<Overlays>,
    view: Res<View>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    looks: Res<RunLooks>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    if !overlays.draw(Installation::HeatPump, *view) {
        return Ok(());
    }
    let Some(heating) = &house.floor_heating else {
        return Ok(());
    };
    let pipe = Tube {
        radius: SHOWN_RADIUS_METERS,
        bend: ROW_SPACING_METERS / 2.0,
        sides: 6,
    };
    let circuits = heating.loops.iter().map(|path| supply_and_return(path));
    let circuits: Vec<[Vec<Vec3>; 2]> = circuits.collect();
    let supplies = circuits.iter().map(|[supply, _]| supply);
    let returns = circuits.iter().map(|[_, back]| back);
    for (flow, mesh) in [
        (Flow::Supply, merged(supplies.map(|path| pipe.mesh(path)))?),
        (Flow::Return, merged(returns.map(|path| pipe.mesh(path)))?),
    ] {
        if let Some(mesh) = mesh {
            looks.spawn(
                &mut commands,
                *root,
                Paintable::Installation(Installation::HeatPump),
                RunKind::Heating(flow),
                meshes.add(mesh),
                Serves::UNLISTED,
            )?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::{
            outline::points_along,
            polygon::{area_around, grid_points},
        },
        house,
    };

    const LONGEST_LOOP_METERS: f32 = 100.0;

    fn heating(house: &House) -> &FloorHeating {
        house.floor_heating.as_ref().unwrap()
    }

    fn in_slab(path: &[Vec3]) -> Vec<Vec2> {
        let below = path.iter().filter(|point| point.y < 0.0);
        below.map(|point| point.xz()).collect()
    }

    #[test]
    fn heating_pipes_never_touch_each_other() {
        for house in house::all() {
            let loops = &heating(&house).loops;
            for (number, path) in loops.iter().enumerate() {
                for other in loops.iter().skip(number + 1) {
                    let gap = tube::nearest(path, other).unwrap();
                    assert!(
                        gap.distance > 2.0 * PIPE_RADIUS_METERS,
                        "{}: {gap:?}",
                        house.name
                    );
                }
                let steps: Vec<[Vec3; 2]> = pairs(path).map(|(from, to)| [from, to]).collect();
                for (number, step) in steps.iter().enumerate() {
                    for later in steps.iter().skip(number + 2) {
                        let gap = tube::nearest(step, later).unwrap();
                        assert!(
                            gap.distance > 2.0 * PIPE_RADIUS_METERS,
                            "{}: {gap:?}",
                            house.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn heating_pipes_keep_clear_of_pipes_through_the_floor() {
        for house in house::all() {
            let level = house.heat_pump.as_ref().unwrap().heating_pipe_height;
            for upright in house.plumbing.as_ref().unwrap().runs(&house) {
                for (from, to) in pairs(&upright.path) {
                    if (from.y > level) == (to.y > level) {
                        continue;
                    }
                    for path in &heating(&house).loops {
                        let gap = tube::nearest(path, &[from, to]).unwrap();
                        let clear = gap.distance - upright.radius - PIPE_RADIUS_METERS;
                        assert!(clear > 0.049, "{}: {} {gap:?}", house.name, upright.name);
                    }
                }
            }
        }
    }

    #[test]
    fn loops_are_short_enough_and_inside_the_foundation() {
        for house in house::all() {
            let foundation = &house.slabs[0].outline;
            for path in &heating(&house).loops {
                assert!(tube::length(path) <= LONGEST_LOOP_METERS);
                for point in in_slab(path) {
                    assert!(foundation.contains(point), "{}: {point}", house.name);
                    assert!(
                        foundation.distance_to(point) > 0.3,
                        "{}: {point}",
                        house.name
                    );
                }
            }
        }
    }

    #[test]
    fn every_room_is_warm() {
        for house in house::all() {
            let heating = heating(&house);
            assert!(heating.cold_rooms.is_empty(), "{:?}", heating.cold_rooms);
            let steps = heating.loops.iter().flat_map(|path| {
                let path = in_slab(path);
                pairs(&path).collect::<Vec<_>>()
            });
            let pipes: Vec<Vec2> = steps
                .flat_map(|(from, to)| points_along(from, to, 0.05))
                .collect();
            for room in &house.rooms {
                let bounds = area_around(room.outline.points().iter().copied()).unwrap();
                let (warm, cold): (Vec<Vec2>, Vec<Vec2>) = grid_points(bounds, 0.1)
                    .filter(|point| room.outline.contains(*point))
                    .partition(|point| pipes.iter().any(|pipe| pipe.distance(*point) < 0.2));
                // why: the manifold and the tank leave the least floor for rows in the technical room
                assert!(
                    warm.len() * 10 > (warm.len() + cold.len()) * 6,
                    "{}",
                    room.name
                );
            }
        }
    }
}
