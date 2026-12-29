use crate::{
    details::{self, Details},
    equipment::{self, Equipment, Finish},
    floor_heating::{FloorHeating, MANIFOLD_DEPTH_METERS},
    heat_pump_model::{
        self as model, Connection, GAS_VALVE, INDOOR_METERS, LIQUID_VALVE, OUTDOOR_METERS,
        STAND_METERS,
    },
    house::{House, HouseRoot},
    link::Link,
    outline::Outline,
    paintable::Paintable,
    placement::Placement,
    price::Euros,
    reveal::{Reveal, Revealed},
    selection::{Selection, WithoutEdges},
    tube, widget,
};
use bevy::{mesh::MeshMergeError, prelude::*};
use serde::Deserialize;
use std::iter;

const CARD_WIDTH_PIXELS: f32 = 340.0;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct HeatPump {
    name: String,
    link: Option<Link>,
    pub(crate) price: Option<Euros>,
    indoor: Placement,
    outdoor: Placement,
    pub(crate) manifold: Placement,
    #[serde(default)]
    pipes: Vec<Pipe>,
    #[serde(default)]
    details: Vec<Details>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Pipe {
    line: Line,
    corners: Vec<Vec3>,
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
            pipe_radius: 0.011,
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

impl HeatPump {
    pub(crate) fn footprints(&self) -> [(f32, Outline); 2] {
        [
            (&self.indoor, INDOOR_METERS),
            (&self.outdoor, OUTDOOR_METERS),
        ]
        .map(|(place, size)| (size.y, place.footprint(size.xz())))
    }

    fn outdoor_place(&self, ground: f32) -> Transform {
        self.outdoor.transform(ground + STAND_METERS)
    }

    fn path(&self, pipe: &Pipe, ground: f32, heating: &FloorHeating) -> Vec<Vec3> {
        let start = self
            .indoor
            .transform(0.0)
            .transform_point(pipe.line.connection().end());
        let outdoors = self.outdoor_place(ground);
        let end = match pipe.line {
            Line::HeatingSupply => Some(heating.supply_inlet()),
            Line::HeatingReturn => Some(heating.return_outlet()),
            Line::RefrigerantGas => Some(outdoors.transform_point(GAS_VALVE)),
            Line::RefrigerantLiquid => Some(outdoors.transform_point(LIQUID_VALVE)),
            // why: water pipes go on inside the foundation
            Line::ColdWater | Line::HotWater => None,
        };
        // why: a house file gives plan x, plan y and height, while height is y in the world
        let corners = pipe.corners.iter().map(|corner| corner.xzy());
        iter::once(start).chain(corners).chain(end).collect()
    }

    fn refrigerant_length(&self, ground: f32, heating: &FloorHeating) -> Option<f32> {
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
    app.add_observer(spawn_heat_pump)
        .add_systems(PostUpdate, show_details.in_set(Reveal));
}

fn spawn_heat_pump(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some(heat_pump) = &house.heat_pump else {
        return Ok(());
    };
    let heating = FloorHeating::of(&house, &heat_pump.manifold);
    let paths: Vec<_> = heat_pump
        .pipes
        .iter()
        .map(|pipe| (pipe.line, heat_pump.path(pipe, house.ground, &heating)))
        .collect();
    let indoor = heat_pump.indoor.transform(0.0);
    let outdoor = heat_pump.outdoor_place(house.ground);
    let models = [
        (model::indoor_unit()?, indoor),
        (model::outdoor_unit()?, outdoor),
        (heating.manifold_model()?, heat_pump.manifold.transform(0.0)),
        (pipework(&paths)?, Transform::IDENTITY),
    ];
    for piece in equipment::pieces(models, &mut meshes, &mut materials) {
        commands.spawn((
            Paintable::HeatPump,
            WithoutEdges,
            piece,
            ChildOf(root.entity),
        ));
    }
    let manifold_size = Vec3::new(heating.width() + 0.06, 0.45, MANIFOLD_DEPTH_METERS);
    // why: blue edges around every grille bar and nut would cover the units, so plain boxes carry them
    for (size, bottom, place) in [
        (INDOOR_METERS, 0.0, indoor),
        (OUTDOOR_METERS, 0.0, outdoor),
        (manifold_size, 0.6, heat_pump.manifold.transform(0.0)),
    ] {
        let hull = Mesh::from(Cuboid::from_size(size));
        commands.spawn((
            Paintable::HeatPump,
            Mesh3d(meshes.add(hull.translated_by(Vec3::Y * (bottom + size.y / 2.0)))),
            place,
            ChildOf(root.entity),
        ));
    }
    Ok(())
}

fn show_details(selection: Res<Selection>, house: Option<Res<House>>, mut commands: Commands) {
    if selection.0 != Some(Paintable::HeatPump) {
        return;
    }
    let Some(house) = house else {
        return;
    };
    let Some(heat_pump) = &house.heat_pump else {
        return;
    };
    let heating = FloorHeating::of(&house, &heat_pump.manifold);
    widget::spawn_card(
        &mut commands,
        Revealed,
        Node {
            top: px(widget::SCREEN_EDGE_PIXELS),
            right: px(widget::SCREEN_EDGE_PIXELS),
            ..default()
        },
        CARD_WIDTH_PIXELS,
        |card| fill_with_details(card, heat_pump, &house, &heating),
    );
}

fn fill_with_details(
    card: &mut ChildSpawnerCommands,
    heat_pump: &HeatPump,
    house: &House,
    heating: &FloorHeating,
) {
    details::spawn_title(card, &heat_pump.name, heat_pump.link.as_ref());
    details::spawn_groups(card, &heat_pump.details);
    card.spawn(widget::separator());
    card.spawn(widget::label("In this house"));
    let floor = format!(
        "{} loops, ≈ {:.0} m of pipe",
        heating.loop_count(),
        heating.pipe_length()
    );
    card.spawn(widget::value_row("Floor heating", &floor));
    let area = format!("{:.0} m²", house.floor_area());
    card.spawn(widget::value_row("Heated floor", &area));
    if let Some(length) = heat_pump.refrigerant_length(house.ground, heating) {
        let length = format!("{length:.1} m");
        card.spawn(widget::value_row("Pipes between the units", &length));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn askersund_pipes_run_square_from_connection_to_connection() {
        let house = house::askersund();
        let heat_pump = house.heat_pump.as_ref().unwrap();
        let heating = FloorHeating::of(&house, &heat_pump.manifold);
        for pipe in &heat_pump.pipes {
            let path = heat_pump.path(pipe, house.ground, &heating);
            for step in path.windows(2) {
                let along = (step[1] - step[0]).abs();
                let sideways = along.element_sum() - along.max_element();
                assert!(sideways < 2e-3, "{:?}: {} {}", pipe.line, step[0], step[1]);
            }
        }
    }

    #[test]
    fn askersund_units_are_as_far_apart_as_the_maker_allows() {
        let house = house::askersund();
        let heat_pump = house.heat_pump.as_ref().unwrap();
        let heating = FloorHeating::of(&house, &heat_pump.manifold);
        let length = heat_pump.refrigerant_length(house.ground, &heating);
        assert!((3.0..=30.0).contains(&length.unwrap()), "{length:?}");
    }
}
