use crate::{
    geometry::{
        outline::Outline,
        placement::{Placement, Spot},
        tube,
    },
    house::{
        House, HouseRoot,
        paintable::{Installation, Paintable},
        price::Euros,
        slab::Slab,
    },
    installations::{
        clashes::{Run, System},
        equipment::{self, Equipment, Finish},
        floor_heating::{FloorHeating, MANIFOLD_DEPTH_METERS},
        heat_pump_model::{
            self as model, Connection, GAS_VALVE, INDOOR_METERS, LIQUID_VALVE, OutdoorFans,
            STAND_METERS,
        },
        plumbing_model::Water,
    },
    ui::{details::Details, link::Link},
};
use bevy::{mesh::MeshMergeError, prelude::*};
use serde::Deserialize;
use std::iter;

// why: copper of 18x1 mm
pub(crate) const TANK_PIPE_RADIUS_METERS: f32 = 0.009;
pub(crate) const TANK_PIPE_BORE_METERS: f32 = 0.016;

#[derive(Deserialize)]
#[serde(rename = "HeatPump", deny_unknown_fields)]
pub(crate) struct HeatPumpEntry {
    name: String,
    link: Option<Link>,
    price: Option<Euros>,
    indoor: Placement,
    outdoor: Placement,
    #[serde(default)]
    outdoor_fans: OutdoorFans,
    manifold: Placement,
    #[serde(default)]
    pipes: Vec<Pipe>,
    #[serde(default)]
    details: Vec<Details>,
}

#[derive(Debug)]
pub(crate) struct HeatPump {
    pub(crate) name: String,
    pub(crate) link: Option<Link>,
    pub(crate) price: Option<Euros>,
    indoor: Placement,
    outdoor: Placement,
    outdoor_fans: OutdoorFans,
    pub(crate) manifold: Placement,
    pub(crate) heating_pipe_height: f32,
    pipes: Vec<Pipe>,
    pub(crate) details: Vec<Details>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Pipe {
    line: Line,
    corners: Vec<Spot>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
enum Line {
    HeatingSupply,
    HeatingReturn,
    RefrigerantGas,
    RefrigerantLiquid,
    ColdWater,
    HotWater,
}

struct Look {
    pipe_radius: f32,
    insulation: (Finish, f32),
    valve_handle: Option<Finish>,
}

impl Line {
    fn connection(self) -> Connection {
        match self {
            Self::HeatingSupply => Connection::HEATING_SUPPLY,
            Self::HeatingReturn => Connection::HEATING_RETURN,
            Self::RefrigerantGas => Connection::GAS,
            Self::RefrigerantLiquid => Connection::LIQUID,
            Self::ColdWater => Connection::COLD_WATER,
            Self::HotWater => Connection::HOT_WATER,
        }
    }

    fn look(self) -> Look {
        let heating = |handle| Look {
            pipe_radius: 0.0175,
            insulation: (Finish::Foam, 0.03),
            valve_handle: Some(handle),
        };
        let water = |handle| Look {
            pipe_radius: TANK_PIPE_RADIUS_METERS,
            insulation: (Finish::Foam, 0.017),
            valve_handle: Some(handle),
        };
        let refrigerant = |pipe_radius, insulated| Look {
            pipe_radius,
            insulation: (Finish::WhiteFoam, insulated),
            valve_handle: None,
        };
        match self {
            Self::HeatingSupply => heating(Finish::RedPlastic),
            Self::HeatingReturn => heating(Finish::BluePlastic),
            Self::RefrigerantGas => refrigerant(0.00635, 0.019),
            Self::RefrigerantLiquid => refrigerant(0.003_175, 0.013),
            Self::ColdWater => water(Finish::BluePlastic),
            Self::HotWater => water(Finish::RedPlastic),
        }
    }
}

impl HeatPumpEntry {
    pub(crate) fn resolve(self, slabs: &[Slab]) -> Result<HeatPump, String> {
        let lines: Vec<Line> = self.pipes.iter().map(|pipe| pipe.line).collect();
        let is_repeated = |(number, line): &(usize, &Line)| {
            lines.iter().take(*number).any(|other| other == *line)
        };
        if let Some((_, line)) = lines.iter().enumerate().find(is_repeated) {
            return Err(format!("the heat pump has two pipes for {line:?}"));
        }
        let heating_pipe_height = slabs
            .iter()
            .filter(|slab| slab.outline.contains(self.manifold.at))
            .find_map(|slab| Some(slab.top - slab.heating_pipe_depth()?))
            .ok_or("the manifold of the heat pump stands on no slab with heating pipes")?;
        Ok(HeatPump {
            name: self.name,
            link: self.link,
            price: self.price,
            indoor: self.indoor,
            outdoor: self.outdoor,
            outdoor_fans: self.outdoor_fans,
            manifold: self.manifold,
            heating_pipe_height,
            pipes: self.pipes,
            details: self.details,
        })
    }
}

impl HeatPump {
    pub(crate) fn footprints(&self) -> [(f32, Outline); 2] {
        [
            (&self.indoor, INDOOR_METERS),
            (&self.outdoor, self.outdoor_fans.unit_size()),
        ]
        .map(|(place, size)| (size.y, place.footprint(size.xz())))
    }

    // why: from the tank to the floor or to the manifold, where the water pipes of the house go on
    pub(crate) fn tank_pipe(&self, water: Water) -> Option<Vec<Vec3>> {
        let line = match water {
            Water::Cold => Line::ColdWater,
            Water::Hot => Line::HotWater,
        };
        let pipe = self.pipes.iter().find(|pipe| pipe.line == line)?;
        Some(self.path_inside(pipe).collect())
    }

    fn path_inside(&self, pipe: &Pipe) -> impl Iterator<Item = Vec3> {
        let start = self
            .indoor
            .transform(0.0)
            .transform_point(pipe.line.connection().end());
        iter::once(start).chain(pipe.corners.iter().map(|corner| corner.0))
    }

    fn outdoor_place(&self, ground: f32) -> Transform {
        self.outdoor.transform(ground + STAND_METERS)
    }

    fn path(&self, pipe: &Pipe, ground: f32, heating: &FloorHeating) -> Vec<Vec3> {
        let outdoors = self.outdoor_place(ground);
        let end = match pipe.line {
            Line::HeatingSupply => Some(heating.supply_inlet()),
            Line::HeatingReturn => Some(heating.return_outlet()),
            Line::RefrigerantGas => Some(outdoors.transform_point(GAS_VALVE)),
            Line::RefrigerantLiquid => Some(outdoors.transform_point(LIQUID_VALVE)),
            // why: the plumbing goes on from there
            Line::ColdWater | Line::HotWater => None,
        };
        self.path_inside(pipe).chain(end).collect()
    }

    pub(crate) fn runs(&self, house: &House) -> Vec<Run> {
        let run = |pipe: &Pipe, heating: &FloorHeating| Run {
            system: match pipe.line {
                Line::ColdWater | Line::HotWater => System::TankPipe,
                Line::HeatingSupply
                | Line::HeatingReturn
                | Line::RefrigerantGas
                | Line::RefrigerantLiquid => System::Heating,
            },
            name: format!("the {:?} pipe of the heat pump", pipe.line),
            radius: pipe.line.look().insulation.1,
            path: self.path(pipe, house.ground, heating),
        };
        (house.floor_heating.iter())
            .flat_map(|heating| self.pipes.iter().map(move |pipe| run(pipe, heating)))
            .collect()
    }

    pub(crate) fn refrigerant_length(&self, ground: f32, heating: &FloorHeating) -> Option<f32> {
        let gas = |pipe: &&Pipe| pipe.line == Line::RefrigerantGas;
        let pipe = self.pipes.iter().find(gas)?;
        Some(tube::length(&self.path(pipe, ground, heating)))
    }
}

fn pipework(paths: &[(Line, Vec<Vec3>)]) -> Result<Equipment, MeshMergeError> {
    const BARE_END_METERS: f32 = 0.03;
    let mut pipework = Equipment::default();
    for (line, path) in paths {
        let (&[start, after_start, ..], &[.., before_end, end]) =
            (path.as_slice(), path.as_slice())
        else {
            continue;
        };
        let look = line.look();
        let radius = look.pipe_radius;
        let up = (after_start - start).normalize_or(Vec3::Y);
        let to_valve = look.valve_handle.map_or(0.0, |_| radius * 2.5);
        if let Some(handle) = look.valve_handle {
            pipework.ball_valve(handle, start + up * to_valve, up, radius)?;
        }
        let covered_start = start.move_towards(after_start, BARE_END_METERS + to_valve);
        let covered_end = end.move_towards(before_end, BARE_END_METERS);
        pipework.rod(Finish::Copper, [start, covered_start], radius)?;
        pipework.rod(Finish::Copper, [covered_end, end], radius)?;

        let corners = path.iter().skip(1).take(path.len().saturating_sub(2));
        let covered: Vec<Vec3> = iter::once(covered_start)
            .chain(corners.copied())
            .chain([covered_end])
            .collect();
        let (finish, radius) = look.insulation;
        pipework.pipe(finish, &covered, radius)?;
    }
    Ok(pipework)
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_heat_pump);
}

fn spawn_heat_pump(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some((heat_pump, heating)) = house.heat_pump.as_ref().zip(house.floor_heating.as_ref())
    else {
        return Ok(());
    };
    let paths: Vec<_> = heat_pump
        .pipes
        .iter()
        .map(|pipe| (pipe.line, heat_pump.path(pipe, house.ground, heating)))
        .collect();
    let indoor = heat_pump.indoor.transform(0.0);
    let outdoor = heat_pump.outdoor_place(house.ground);
    let manifold = heat_pump.manifold.transform(0.0);
    let models = [
        (model::indoor_unit()?, vec![indoor]),
        (model::outdoor_unit(heat_pump.outdoor_fans)?, vec![outdoor]),
        (heating.manifold_model()?, vec![manifold]),
        (pipework(&paths)?, vec![Transform::IDENTITY]),
    ];
    let manifold_size = Vec3::new(heating.width() + 0.06, 0.45, MANIFOLD_DEPTH_METERS);
    let hulls = [
        (INDOOR_METERS, 0.0, indoor),
        (heat_pump.outdoor_fans.unit_size(), 0.0, outdoor),
        (manifold_size, 0.6, manifold),
    ]
    .map(|(size, bottom, place)| {
        let hull = Mesh::from(Cuboid::from_size(size));
        (hull.translated_by(Vec3::Y * (bottom + size.y / 2.0)), place)
    });
    equipment::spawn(
        &mut commands,
        root.entity,
        Paintable::Installation(Installation::HeatPump),
        models,
        hulls,
        &mut meshes,
        &mut materials,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::house;

    #[test]
    fn pipes_run_square_from_connection_to_connection() {
        for house in house::all() {
            let heat_pump = house.heat_pump.as_ref().unwrap();
            let heating = house.floor_heating.as_ref().unwrap();
            for pipe in &heat_pump.pipes {
                let path = heat_pump.path(pipe, house.ground, heating);
                for step in path.windows(2) {
                    let along = (step[1] - step[0]).abs();
                    let sideways = along.element_sum() - along.max_element();
                    assert!(sideways < 2e-3, "{:?}: {} {}", pipe.line, step[0], step[1]);
                }
            }
        }
    }

    #[test]
    fn units_are_as_far_apart_as_the_maker_allows() {
        for house in house::all() {
            let heat_pump = house.heat_pump.as_ref().unwrap();
            let heating = house.floor_heating.as_ref().unwrap();
            let length = heat_pump.refrigerant_length(house.ground, heating);
            assert!((3.0..=30.0).contains(&length.unwrap()), "{length:?}");
        }
    }
}
