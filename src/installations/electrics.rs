use crate::{
    geometry::{
        outline::{Outline, merged},
        placement::{self, at_level},
        tube::Tube,
    },
    house::{
        House, HouseRoot,
        fixture::Fixture,
        paintable::{Installation, Paintable, WithoutEdges},
        price::{Estimate, Euros},
        roof::RoofPart,
        wall::Wall,
    },
    inspect::{
        reveal::{self, Reveal, Revealed},
        selection::Selection,
    },
    installations::{
        circuit::{
            self, Circuit, CircuitEntry, Device, LeakProtection, Phase, Point, Shape, Stage,
        },
        circuit_hover, electrics_model as model,
        equipment::{self, Equipment},
        heat_pump::HeatPump,
    },
    view::camera::View,
};
use bevy::{
    camera::visibility::RenderLayers, input::common_conditions::input_just_pressed,
    mesh::MeshMergeError, prelude::*,
};
use serde::Deserialize;
use std::collections::HashMap;

const ELECTRICS_KEY: KeyCode = KeyCode::KeyE;
// why: waste of cut ends, and the cable left hanging out of each box
const WASTE: f32 = 1.1;
const SPARE_PER_POINT_METERS: f32 = 0.3;
// why: the colored cable covers the cord only when both bend alike
const CABLE_BEND_METERS: f32 = 0.03;
const MAIN_SWITCH_MODULES: u16 = 3;
const MAIN_LEAK_BREAKER_MODULES: u16 = 4;
const SURGE_ARRESTER_MODULES: u16 = 4;

#[derive(Deserialize, Debug)]
#[serde(rename = "Electrics", deny_unknown_fields)]
pub(crate) struct ElectricsEntry {
    name: String,
    main_breaker: u8,
    board: BoardEntry,
    #[serde(default)]
    prices: ElectricsPrices,
    devices: HashMap<String, Device>,
    circuits: Vec<CircuitEntry>,
}

#[derive(Deserialize, Debug)]
#[serde(rename = "Board", deny_unknown_fields)]
struct BoardEntry {
    at: Vec2,
    // why: from the floor to its middle
    height: f32,
    modules: u16,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ElectricsPrices {
    pub(crate) kilowatt_hour: Option<Euros>,
    work_point: Option<Euros>,
    cable_meter: HashMap<String, Euros>,
    conduit_meter: Option<Euros>,
    // why: a box in the wall, clamps and clips
    small_parts_point: Option<Euros>,
    board: Option<Euros>,
    main_switch: Option<Euros>,
    main_leak_breaker: Option<Euros>,
    surge_arrester: Option<Euros>,
    breaker: Option<Euros>,
    leak_breaker: Option<Euros>,
    three_phase_breaker: Option<Euros>,
    three_phase_leak_breaker: Option<Euros>,
}

#[derive(Debug)]
pub(crate) struct Electrics {
    pub(crate) name: String,
    pub(crate) main_breaker_amperes: f32,
    board: Transform,
    pub(crate) board_modules: u16,
    pub(crate) prices: ElectricsPrices,
    pub(crate) circuits: Vec<Circuit>,
}

impl ElectricsEntry {
    pub(crate) fn resolve(self, walls: &[Wall]) -> Result<Electrics, String> {
        let BoardEntry {
            at,
            height,
            modules,
        } = self.board;
        let (at, facing) = circuit::on_wall(at, walls)
            .ok_or_else(|| format!("the distribution board at {at} is not at a wall"))?;
        let middle = at_level(at, height);
        let half_size = model::board_size(modules) / 2.0;
        let cable_start = middle + Vec3::Y * half_size.y + facing * half_size.z;
        Ok(Electrics {
            name: self.name,
            main_breaker_amperes: f32::from(self.main_breaker),
            board: circuit::facing_transform(middle, facing),
            board_modules: modules,
            prices: self.prices,
            circuits: self
                .circuits
                .into_iter()
                .map(|circuit| circuit.resolve(&self.devices, walls, cable_start))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Scope {
    Today,
    WithLater,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Problem<'a> {
    NoCableFits(&'a str),
    Overloaded(&'a str),
    NoLeakProtection(&'a str),
    TooCloseToWater(&'a str),
    BoardTooSmall,
    SupplyTooWeak(Scope),
}

impl Problem<'_> {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::NoCableFits(name) => format!("{name}: too long or too strong for a cable"),
            Self::Overloaded(name) => format!("{name}: needs a stronger breaker"),
            Self::NoLeakProtection(name) => format!("{name}: needs 30 mA protection"),
            Self::TooCloseToWater(name) => format!("{name}: under 0.6 m from a bath or shower"),
            Self::BoardTooSmall => "The board has too few modules".into(),
            Self::SupplyTooWeak(Scope::Today) => "The main breaker is too weak".into(),
            Self::SupplyTooWeak(Scope::WithLater) => {
                "Later circuits need load control or a stronger supply".into()
            }
        }
    }
}

impl Electrics {
    pub(crate) fn board_footprint(&self) -> Outline {
        let size = model::board_size(self.board_modules);
        let middle = self.board * Transform::from_xyz(0.0, 0.0, size.z / 2.0);
        placement::footprint(middle, size.xz())
    }

    pub(crate) fn circuits_in(&self, stage: Stage) -> impl Iterator<Item = &Circuit> {
        self.circuits
            .iter()
            .filter(move |circuit| circuit.stage == stage)
    }

    fn circuits_of(&self, scope: Scope) -> impl Iterator<Item = &Circuit> {
        self.circuits
            .iter()
            .filter(move |circuit| scope == Scope::WithLater || circuit.stage == Stage::Now)
    }

    pub(crate) fn supply_kilowatts(&self) -> f32 {
        3.0 * self.main_breaker_amperes * circuit::PHASE_VOLTS / 1000.0
    }

    pub(crate) fn peak_kilowatts(&self, scope: Scope) -> f32 {
        let watts: f32 = self.circuits_of(scope).map(Circuit::peak_watts).sum();
        watts / 1000.0
    }

    pub(crate) fn phase_amperes(&self, scope: Scope) -> [f32; 3] {
        let on_phase = |phase| -> f32 {
            self.circuits_of(scope)
                .map(|circuit| circuit.peak_amperes_on(phase))
                .sum()
        };
        Phase::SINGLE.map(on_phase)
    }

    fn busiest_phase_amperes(&self, scope: Scope) -> f32 {
        self.phase_amperes(scope).into_iter().fold(0.0, f32::max)
    }

    pub(crate) fn kilowatt_hours_per_year(&self, scope: Scope) -> f32 {
        self.circuits_of(scope)
            .map(Circuit::kilowatt_hours_per_year)
            .sum()
    }

    pub(crate) fn used_modules(&self, scope: Scope) -> u16 {
        let circuits: u16 = self.circuits_of(scope).map(modules).sum();
        MAIN_SWITCH_MODULES + MAIN_LEAK_BREAKER_MODULES + SURGE_ARRESTER_MODULES + circuits
    }

    pub(crate) fn cable_length(&self) -> f32 {
        self.circuits_in(Stage::Now).map(bought_length).sum()
    }

    pub(crate) fn cable_price(&self, stage: Stage) -> Estimate {
        let prices = &self.prices;
        self.circuits_in(stage)
            .map(|circuit| {
                let name = circuit.cable().map(circuit::Cable::name);
                let cable = name.and_then(|name| prices.cable_meter.get(&name).copied());
                (Estimate::from(cable) + Estimate::from(prices.conduit_meter))
                    * bought_length(circuit)
            })
            .sum()
    }

    fn breaker_price(&self, stage: Stage) -> Estimate {
        let prices = &self.prices;
        self.circuits_in(stage)
            .map(|circuit| match (circuit.phase, circuit.leak_protection) {
                (Phase::All, LeakProtection::Own) => {
                    Estimate::from(prices.three_phase_breaker)
                        + Estimate::from(prices.three_phase_leak_breaker)
                }
                (Phase::All, LeakProtection::MainOnly) => prices.three_phase_breaker.into(),
                (_, LeakProtection::Own) => prices.leak_breaker.into(),
                (_, LeakProtection::MainOnly) => prices.breaker.into(),
            })
            .sum()
    }

    pub(crate) fn board_price(&self) -> Estimate {
        let prices = &self.prices;
        [
            prices.board,
            prices.main_switch,
            prices.main_leak_breaker,
            prices.surge_arrester,
        ]
        .map(Estimate::from)
        .into_iter()
        .chain([self.breaker_price(Stage::Now)])
        .sum()
    }

    pub(crate) fn device_price(&self, stage: Stage) -> Estimate {
        let small_parts = Estimate::from(self.prices.small_parts_point);
        self.circuits_in(stage)
            .flat_map(|circuit| &circuit.points)
            .map(|point| Estimate::from(point.device.price) + small_parts)
            .sum()
    }

    pub(crate) fn price(&self) -> Estimate {
        self.cable_price(Stage::Now) + self.board_price() + self.device_price(Stage::Now)
    }

    pub(crate) fn later_price(&self) -> Estimate {
        self.cable_price(Stage::Later)
            + self.breaker_price(Stage::Later)
            + self.device_price(Stage::Later)
    }

    pub(crate) fn work_price(&self) -> Estimate {
        let points = self
            .circuits_in(Stage::Now)
            .flat_map(|circuit| &circuit.points);
        points.map(|_| Estimate::from(self.prices.work_point)).sum()
    }

    pub(crate) fn problems(&self, fixtures: &[Fixture]) -> Vec<Problem<'_>> {
        let wet_places: Vec<Outline> = fixtures.iter().filter_map(Fixture::bathing_place).collect();
        let is_wet = |point: &Point| circuit::is_too_close_to_water(point, &wet_places);
        let mut problems = Vec::new();
        for circuit in &self.circuits {
            let name = circuit.name.as_str();
            let found = [
                (circuit.cable().is_none(), Problem::NoCableFits(name)),
                (circuit.is_overloaded(), Problem::Overloaded(name)),
                (
                    circuit.lacks_leak_protection(),
                    Problem::NoLeakProtection(name),
                ),
                (
                    circuit.points.iter().any(is_wet),
                    Problem::TooCloseToWater(name),
                ),
            ];
            let found = found.into_iter().filter(|(is_found, _)| *is_found);
            problems.extend(found.map(|(_, problem)| problem));
        }
        if self.used_modules(Scope::WithLater) > self.board_modules {
            problems.push(Problem::BoardTooSmall);
        }
        let weak = [Scope::Today, Scope::WithLater]
            .into_iter()
            .find(|&scope| self.busiest_phase_amperes(scope) > self.main_breaker_amperes);
        problems.extend(weak.map(Problem::SupplyTooWeak));
        problems
    }

    fn cord_mesh(&self) -> Result<Option<Mesh>, MeshMergeError> {
        const CORD: Tube = Tube {
            radius: 0.005,
            bend: CABLE_BEND_METERS,
            sides: 8,
        };
        merged(self.cords().map(|cord| CORD.mesh(cord)))
    }

    fn cords(&self) -> impl Iterator<Item = &Vec<Vec3>> {
        self.circuits_in(Stage::Now)
            .flat_map(|circuit| circuit::cords(&circuit.points))
    }

    fn glands(&self) -> Result<Equipment, MeshMergeError> {
        let mut glands = Equipment::default();
        for cord in self.cords() {
            if let &[.., before, end] = cord.as_slice() {
                model::add_gland(&mut glands, before, end)?;
            }
        }
        Ok(glands)
    }

    pub(crate) fn feeds(&self, fixture: &Fixture) -> bool {
        fixture.uses_electricity() && self.routes_into(&[fixture.outline()]).next().is_some()
    }

    pub(crate) fn routes(&self) -> impl Iterator<Item = Route<'_>> {
        (1..).zip(&self.circuits).map(|(number, circuit)| Route {
            number,
            circuit,
            points: &circuit.points,
        })
    }

    fn routes_into(&self, areas: &[Outline]) -> impl Iterator<Item = Route<'_>> {
        self.routes().filter_map(|route| {
            let is_inside = |point: &Point| {
                let end = point.appliance_end();
                end.is_some_and(|end| areas.iter().any(|area| area.contains(end.xz())))
            };
            let last = route.points.iter().rposition(is_inside)?;
            Some(Route {
                points: route.points.get(..=last)?,
                ..route
            })
        })
    }

    // why: devices of one shape share their meshes, so the many sockets draw at the cost of one
    fn device_models(
        &self,
        stage: Stage,
    ) -> Result<Vec<(Equipment, Vec<Transform>)>, MeshMergeError> {
        let mut places = HashMap::<Shape, Vec<Transform>>::new();
        for point in self.circuits_in(stage).flat_map(|circuit| &circuit.points) {
            let of_shape = places.entry(point.device.shape).or_default();
            of_shape.push(point.transform());
        }
        places
            .into_iter()
            .map(|(shape, places)| Ok((model::device(shape)?, places)))
            .collect()
    }
}

fn modules(circuit: &Circuit) -> u16 {
    match (circuit.phase, circuit.leak_protection) {
        (Phase::All, LeakProtection::Own) => 7,
        (Phase::All, LeakProtection::MainOnly) => 3,
        (_, LeakProtection::Own) => 2,
        (_, LeakProtection::MainOnly) => 1,
    }
}

fn bought_length(circuit: &Circuit) -> f32 {
    let spare: f32 = circuit.points.iter().map(|_| SPARE_PER_POINT_METERS).sum();
    (circuit.length() + spare) * WASTE
}

// why: the way from the board to a stop of a circuit, past the stops before it
#[derive(Debug)]
pub(crate) struct Route<'a> {
    pub(crate) number: u16,
    pub(crate) circuit: &'a Circuit,
    pub(crate) points: &'a [Point],
}

impl Route<'_> {
    pub(crate) fn cables(&self) -> impl Iterator<Item = &Vec<Vec3>> {
        let runs = self.points.iter().map(|point| &point.run);
        runs.chain(circuit::cords(self.points))
    }

    pub(crate) fn length(&self) -> f32 {
        circuit::cable_length(self.points)
    }
}

pub(crate) fn shown_routes<'a>(selection: &Selection, house: &'a House) -> Vec<Route<'a>> {
    let Some(electrics) = &house.electrics else {
        return Vec::new();
    };
    let Some(Paintable::Installation(selected)) = selection.0 else {
        return Vec::new();
    };
    let areas: Vec<Outline> = match selected {
        Installation::Electrics => return electrics.routes().collect(),
        Installation::HeatPump => (house.heat_pump.iter())
            .flat_map(HeatPump::footprints)
            .map(|(_, outline)| outline)
            .collect(),
        Installation::Ventilation => (house.ventilation.iter())
            .map(|ventilation| ventilation.footprint().1)
            .collect(),
        Installation::Appliance(number) => (house.fixtures.get(number).into_iter())
            .map(Fixture::outline)
            .collect(),
    };
    electrics.routes_into(&areas).collect()
}

pub(crate) fn is_shown(selection: &Selection) -> bool {
    selection.0 == Some(Paintable::Installation(Installation::Electrics))
}

pub(crate) fn toggle(selection: &mut ResMut<Selection>) {
    let shown = (!is_shown(selection)).then_some(Paintable::Installation(Installation::Electrics));
    selection.set_if_neq(Selection(shown));
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_electrics)
        .add_systems(
            Update,
            toggle_with_key.run_if(input_just_pressed(ELECTRICS_KEY)),
        )
        .add_systems(PostUpdate, show_cables.in_set(Reveal));
}

fn toggle_with_key(mut selection: ResMut<Selection>) {
    toggle(&mut selection);
}

fn spawn_electrics(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some(electrics) = &house.electrics else {
        return Ok(());
    };
    let used = electrics.used_modules(Scope::Today);
    let mut models = electrics.device_models(Stage::Now)?;
    models.push((
        model::board(electrics.board_modules, used)?,
        vec![electrics.board],
    ));
    models.push((electrics.glands()?, vec![Transform::IDENTITY]));
    let size = model::board_size(electrics.board_modules);
    let hull = Mesh::from(Cuboid::from_size(size)).translated_by(Vec3::Z * size.z / 2.0);
    equipment::spawn(
        &mut commands,
        root.entity,
        Paintable::Installation(Installation::Electrics),
        models,
        [(hull, electrics.board)],
        &mut meshes,
        &mut materials,
    );
    if let Some(cords) = electrics.cord_mesh()? {
        commands.spawn((
            Paintable::Installation(Installation::Electrics),
            WithoutEdges,
            Mesh3d(meshes.add(cords)),
            MeshMaterial3d(materials.add(Color::srgb(0.2, 0.2, 0.2))),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}

fn show_cables(
    selection: Res<Selection>,
    view: Res<View>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    roof_parts: Query<(Entity, &Paintable), With<RoofPart>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    // why: thicker than real cables, which would be too thin to see
    const CABLE: Tube = Tube {
        radius: 0.008,
        bend: CABLE_BEND_METERS,
        sides: 6,
    };
    if *view == View::Plan {
        return Ok(());
    }
    let routes = shown_routes(&selection, &house);
    let Some(selected) = selection.0.filter(|_| !routes.is_empty()) else {
        return Ok(());
    };
    reveal::uncover_rooms(&roof_parts, &mut commands);
    for route in &routes {
        if let Some(mesh) = merged(route.cables().map(|cable| CABLE.mesh(cable)))? {
            let color = route.circuit.kind().color();
            let cables = reveal::in_color(selected, color, mesh, &mut meshes, &mut materials);
            commands.spawn((
                circuit_hover::drawing_of(route.number, RenderLayers::default()),
                cables,
                ChildOf(*root),
            ));
        }
    }
    let Some(electrics) = house.electrics.as_ref().filter(|_| is_shown(&selection)) else {
        return Ok(());
    };
    let later = electrics.device_models(Stage::Later)?;
    for piece in equipment::pieces(later, &mut meshes, &mut materials) {
        commands.spawn((
            Revealed,
            Paintable::Installation(Installation::Electrics),
            piece,
            ChildOf(*root),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::tube::sampled,
        house::{self, roof::Roof},
    };

    fn points(electrics: &Electrics) -> impl Iterator<Item = &Point> {
        electrics
            .circuits
            .iter()
            .flat_map(|circuit| &circuit.points)
    }

    #[test]
    fn every_house_follows_the_rules_today_and_warns_about_later() {
        for house in house::all() {
            let electrics = house.electrics.as_ref().unwrap();
            assert_eq!(
                electrics.problems(&house.fixtures),
                [Problem::SupplyTooWeak(Scope::WithLater)]
            );
        }
    }

    #[test]
    fn every_house_has_as_many_sockets_as_the_norm_asks_for() {
        let askersund: &[(&str, usize)] = &[
            ("Bedroom 1", 6),
            ("Bedroom 2", 6),
            ("Bedroom 3", 6),
            ("Bedroom 4", 6),
            ("Bedroom 5", 6),
            ("Corridor", 2),
            ("Closet", 1),
            ("Bathroom 1", 2),
            ("Bathroom 2", 2),
            ("Entrance hall", 1),
            ("Technical room", 4),
            ("Living room and kitchen", 19),
        ];
        let maja_80: &[(&str, usize)] = &[
            ("Bedroom 1", 6),
            ("Bedroom 2", 8),
            ("Entrance hall", 1),
            ("Toilet", 1),
            ("Bathroom", 2),
            ("Technical room", 4),
            ("Living room and kitchen", 19),
        ];
        for (house, rooms) in [(house::askersund(), askersund), (house::maja_80(), maja_80)] {
            let electrics = house.electrics.as_ref().unwrap();
            assert_eq!(house.rooms.len(), rooms.len());
            for &(name, least) in rooms {
                let room = house.rooms.iter().find(|room| room.name == name).unwrap();
                let inside = |point: &&Point| {
                    let in_front = point.place + point.facing * 0.02;
                    room.outline.contains(in_front.xz())
                };
                let shapes: Vec<Shape> = points(electrics)
                    .filter(inside)
                    .map(|point| point.device.shape)
                    .collect();
                let sockets: usize = shapes
                    .iter()
                    .map(|shape| match shape {
                        Shape::DoubleSocket => 2,
                        Shape::Socket => 1,
                        Shape::Switch
                        | Shape::CeilingLight
                        | Shape::WallLight
                        | Shape::SmokeAlarm
                        | Shape::Connection
                        | Shape::Wallbox
                        | Shape::Concealed => 0,
                    })
                    .sum();
                assert!(sockets >= least, "{name}: {sockets}");
                assert!(shapes.iter().any(|shape| shape.is_light()), "{name}");
            }
        }
    }

    #[test]
    fn devices_are_not_in_windows_or_doors() {
        const HALF_SIZE_METERS: f32 = 0.04;
        for house in house::all() {
            for point in points(house.electrics.as_ref().unwrap()) {
                if point.is_on_ceiling() {
                    continue;
                }
                for wall in &house.walls {
                    for opening in wall.check_openings(&house.roofs).fitting {
                        let hole = opening.hole();
                        let area = wall.footprint_between(
                            hole.left - HALF_SIZE_METERS,
                            hole.right + HALF_SIZE_METERS,
                        );
                        let is_beside = area.distance_to(point.place.xz()) > 0.005;
                        let height = point.place.y;
                        let is_beyond = height + HALF_SIZE_METERS < hole.bottom
                            || height - HALF_SIZE_METERS > hole.bounds().max.y;
                        assert!(
                            is_beside || is_beyond,
                            "{} at {}",
                            point.device.name,
                            point.place
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cables_stay_in_walls_or_above_the_ceiling() {
        const NEAR_WALL_METERS: f32 = 0.06;
        const NEAR_ROOF_METERS: f32 = 0.35;
        for house in house::all() {
            for circuit in &house.electrics.as_ref().unwrap().circuits {
                for point in circuit.points.iter().flat_map(|point| sampled(&point.run)) {
                    let Some(room) = (house.rooms.iter()).find(|r| r.outline.contains(point.xz()))
                    else {
                        continue;
                    };
                    let is_near_wall = room.outline.distance_to(point.xz()) < NEAR_WALL_METERS;
                    let is_open_to_the_roof = room.name == "Living room and kitchen"
                        && !house.roofs.iter().any(Roof::is_ceiling);
                    let is_hidden = if is_open_to_the_roof {
                        let undersides =
                            house.roofs.iter().filter_map(|r| r.heights_at(point.xz()));
                        let underside = undersides.map(|(low, _)| low).fold(0.0, f32::max);
                        point.y > underside - NEAR_ROOF_METERS && point.y < underside
                    } else {
                        point.y >= 2.68
                    };
                    assert!(
                        is_near_wall || is_hidden,
                        "{} crosses {} at {point}",
                        circuit.name,
                        room.name
                    );
                }
            }
        }
    }

    #[test]
    fn askersund_appliances_show_the_way_of_their_electricity() {
        let house = house::askersund();
        let names = |part| -> Vec<&str> {
            let routes = shown_routes(&Selection(Some(part)), &house);
            routes.iter().map(|r| r.circuit.name.as_str()).collect()
        };
        let mut appliances: Vec<Vec<&str>> = (house.fixtures.iter().enumerate())
            .filter(|(_, fixture)| house.electrics.as_ref().unwrap().feeds(fixture))
            .map(|(number, _)| names(Paintable::Installation(Installation::Appliance(number))))
            .collect();
        appliances.sort();
        assert_eq!(
            appliances,
            [
                vec!["Dishwasher", "Oven", "Hob"],
                vec!["Fridge"],
                vec!["Hob"],
                vec!["Lights, living room and kitchen"],
                vec!["Lights, living room and kitchen"],
                vec!["Sockets, living room"],
                vec!["Washing machine", "Tumble dryer"],
            ]
        );
        assert_eq!(
            names(Paintable::Installation(Installation::HeatPump)),
            ["Heat pump", "Backup heater"]
        );
        assert_eq!(
            names(Paintable::Installation(Installation::Ventilation)),
            ["Ventilation"]
        );
        assert_eq!(names(Paintable::Wall(0)), [""; 0]);
    }

    #[test]
    fn maja_80_feeds_every_appliance() {
        let house = house::maja_80();
        let names = |part| -> Vec<&str> {
            let routes = shown_routes(&Selection(Some(part)), &house);
            routes.iter().map(|r| r.circuit.name.as_str()).collect()
        };
        let mut appliances: Vec<Vec<&str>> = (house.fixtures.iter().enumerate())
            .filter(|(_, fixture)| house.electrics.as_ref().unwrap().feeds(fixture))
            .map(|(number, _)| names(Paintable::Installation(Installation::Appliance(number))))
            .collect();
        appliances.sort();
        assert_eq!(
            appliances,
            [
                vec!["Dishwasher", "Oven", "Hob"],
                vec!["Fridge"],
                vec!["Hob"],
                vec!["Lights, living room and kitchen"],
                vec!["Lights, living room and kitchen"],
                vec!["Sockets, living room"],
                vec!["Washing machine", "Tumble dryer"],
            ]
        );
        assert_eq!(
            names(Paintable::Installation(Installation::HeatPump)),
            ["Heat pump", "Backup heater"]
        );
        assert_eq!(
            names(Paintable::Installation(Installation::Ventilation)),
            ["Ventilation"]
        );
    }

    #[test]
    fn a_route_ends_at_the_appliance() {
        let house = house::askersund();
        let television = Vec2::new(6.12, 16.545);
        let electrics = house.electrics.as_ref().unwrap();
        let area = house.fixtures.iter().map(Fixture::outline);
        let areas: Vec<Outline> = area.filter(|area| area.contains(television)).collect();
        let route = electrics.routes_into(&areas).next().unwrap();
        assert_eq!(route.points.len(), 5);
        assert!(route.length() < route.circuit.length());
    }

    #[test]
    fn cables_do_not_cross_windows_or_doors() {
        const NEAR_WALL_METERS: f32 = 0.03;
        for house in house::all() {
            let mut crossings = Vec::new();
            for wall in &house.walls {
                for opening in wall.check_openings(&house.roofs).fitting {
                    let hole = opening.hole();
                    let (bottom, top) = (hole.bounds().min.y, hole.bounds().max.y);
                    let area = wall.footprint_between(hole.left, hole.right);
                    for circuit in &house.electrics.as_ref().unwrap().circuits {
                        let is_crossing = |point: &Vec3| {
                            let at = point.xz();
                            let is_at_hole =
                                area.contains(at) || area.distance_to(at) < NEAR_WALL_METERS;
                            is_at_hole && bottom < point.y && point.y < top
                        };
                        let samples = circuit.points.iter().flat_map(|point| sampled(&point.run));
                        if let Some(point) = samples.into_iter().find(is_crossing) {
                            crossings.push(format!("{} at {point}", circuit.name));
                        }
                    }
                }
            }
            assert!(crossings.is_empty(), "{crossings:#?}");
        }
    }

    #[test]
    fn later_circuits_change_only_the_later_totals() {
        let house = |stage: &str| {
            house::parse(&format!(
                r#"House(
                    name: "Test",
                    walls: [Wall(start: (0, 0), end: (9, 0), thickness: 0.2, height: 3)],
                    electrics: Electrics(
                        name: "Electrics", main_breaker: 25,
                        board: Board(at: (1, 0.1), height: 1.5, modules: 24),
                        prices: ElectricsPrices(
                            cable_meter: {{ "3x2.5": 1 }}, conduit_meter: 1, small_parts_point: 1,
                            board: 100, main_switch: 10, main_leak_breaker: 50, surge_arrester: 40,
                            leak_breaker: 30,
                        ),
                        devices: {{ "heater": Device(
                            name: "Heater", shape: Socket, watts: 2300, kilowatt_hours_per_year: 500, price: 9,
                        ) }},
                        circuits: [
                            Circuit(name: "Now", phase: L1, breaker: 16, points: [Point(device: "heater", at: (3, 0.1))]),
                            Circuit(name: "Next", phase: L1, breaker: 16, stage: {stage}, points: [Point(device: "heater", at: (3, 0.1))]),
                        ],
                    ),
                )"#
            ))
            .unwrap()
        };
        let (later, now) = (house("Later"), house("Now"));
        let (later, now) = (later.electrics.unwrap(), now.electrics.unwrap());
        assert!((later.busiest_phase_amperes(Scope::Today) - 10.0).abs() < 1e-3);
        assert!((later.busiest_phase_amperes(Scope::WithLater) - 20.0).abs() < 1e-3);
        assert!((later.kilowatt_hours_per_year(Scope::Today) - 500.0).abs() < 1e-3);
        assert_eq!(
            later.used_modules(Scope::Today) + 2,
            now.used_modules(Scope::Today)
        );
        // why: later cables run a few centimeters higher
        let together = later.price() + later.later_price();
        assert!((together.euros - now.price().euros).abs() < 0.5);
        let one_circuit = 2.0 * later.cable_length() + 30.0 + 9.0 + 1.0;
        assert!((later.price().euros - 200.0 - one_circuit).abs() < 0.1);
    }

    #[test]
    fn unknown_devices_and_points_without_a_wall_stop_the_house_from_loading() {
        for (device, at, reason) in [("lamp", "(3, 0.1)", "lamp"), ("plug", "(3, 2)", "wall")] {
            let error = house::parse(&format!(
                r#"House(
                    name: "Test",
                    walls: [Wall(start: (0, 0), end: (9, 0), thickness: 0.2, height: 3)],
                    electrics: Electrics(
                        name: "Electrics", main_breaker: 25,
                        board: Board(at: (1, 0.1), height: 1.5, modules: 24),
                        devices: {{ "plug": Device(name: "Plug", shape: Socket) }},
                        circuits: [Circuit(name: "A", phase: L1, breaker: 16, points: [
                            Point(device: "{device}", at: {at}),
                        ])],
                    ),
                )"#
            ))
            .unwrap_err();
            assert!(error.to_string().contains(reason), "{error}");
        }
    }
}
