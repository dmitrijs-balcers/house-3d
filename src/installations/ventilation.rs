use crate::{
    geometry::{
        outline::{Outline, merged},
        placement::{Placement, Spot, at_level},
        tube::{self, Tube},
    },
    house::{
        House, HouseRoot,
        layer::is_positive,
        paintable::{Installation, Paintable},
        price::{Estimate, Euros},
        roof::{Roof, RoofPart},
        room::{CEILING_METERS, Room},
    },
    inspect::{
        reveal::{self, Reveal, Revealed},
        selection::Selection,
    },
    installations::{
        clashes::{Run, System},
        equipment::{self, Equipment, Finish},
        ventilation_model::{
            self as model, BOX_HEIGHT_METERS, DUCT_RADIUS_METERS, DUCT_SPACING_METERS,
            MAIN_RADIUS_METERS, SILENCER_LENGTH_METERS, UNIT_METERS,
        },
    },
    ui::{details::Details, link::Link},
};
use bevy::{mesh::MeshMergeError, prelude::*};
use serde::Deserialize;
use std::{cmp::Ordering, iter};

// why: extract ducts run above supply ducts, so the two can cross
const SUPPLY_LEVEL_METERS: f32 = 2.8;
const EXTRACT_LEVEL_METERS: f32 = 2.92;
// why: ducts to a wall valve turn towards it before the wall, which is up to 0.24 m thick
const WALL_APPROACH_METERS: f32 = 0.33;
const INSULATED_RADIUS_METERS: f32 = 0.11;
const SILENCER_RADIUS_METERS: f32 = 0.13;
const HOOD_ABOVE_ROOF_METERS: f32 = 0.45;
const MOST_DUCTS_OF_VALVE: u16 = 6;
// why: a careful guess after the advice of EN 13779, as LBN 231-15 gives no distance for houses
const EXHAUST_TO_INTAKE_METERS: f32 = 2.0;
const HIGHEST_UNIT_METERS: f32 = 10.0;

#[derive(Deserialize)]
#[serde(rename = "Ventilation", deny_unknown_fields)]
pub(crate) struct VentilationEntry {
    name: String,
    link: Option<Link>,
    #[serde(default)]
    prices: VentilationPrices,
    unit: Placement,
    // why: from the floor to the bottom of the unit, which hangs on the wall
    height: f32,
    // why: each main duct ends at its last corner, which is the middle of the box for supply and extract, the outer face of the wall for outdoor, and below the roof hood for exhaust
    outdoor: Vec<Spot>,
    exhaust: Vec<Spot>,
    supply: Vec<Spot>,
    extract: Vec<Spot>,
    #[serde(default)]
    valves: Vec<Valve>,
    #[serde(default)]
    details: Vec<Details>,
}

#[derive(Debug)]
pub(crate) struct Ventilation {
    pub(crate) name: String,
    pub(crate) link: Option<Link>,
    prices: VentilationPrices,
    unit: Placement,
    height: f32,
    outdoor: MainDuct,
    exhaust: MainDuct,
    supply: MainDuct,
    extract: MainDuct,
    valves: Vec<Valve>,
    pub(crate) details: Vec<Details>,
}

#[derive(Debug)]
struct MainDuct {
    way: Vec<Vec3>,
    end: Vec3,
}

impl MainDuct {
    fn new(air: Air, corners: &[Spot]) -> Result<Self, String> {
        let (end, way) = corners
            .split_last()
            .ok_or_else(|| format!("the {air:?} duct of the ventilation has no corners"))?;
        Ok(Self {
            way: way.iter().map(|corner| corner.0).collect(),
            end: end.0,
        })
    }
}

impl VentilationEntry {
    pub(crate) fn resolve(self, rooms: &[Room]) -> Result<Ventilation, String> {
        if !(0.0..=HIGHEST_UNIT_METERS).contains(&self.height) {
            return Err("the ventilation unit hangs at no possible height".into());
        }
        (self.valves.iter()).try_for_each(|valve| valve.check(rooms))?;
        Ok(Ventilation {
            name: self.name,
            link: self.link,
            prices: self.prices,
            unit: self.unit,
            height: self.height,
            outdoor: MainDuct::new(Air::Outdoor, &self.outdoor)?,
            exhaust: MainDuct::new(Air::Exhaust, &self.exhaust)?,
            supply: MainDuct::new(Air::Supply, &self.supply)?,
            extract: MainDuct::new(Air::Extract, &self.extract)?,
            valves: self.valves,
            details: self.details,
        })
    }
}

#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
struct VentilationPrices {
    unit: Option<Euros>,
    main_duct_meter: Option<Euros>,
    silencer: Option<Euros>,
    distribution_box: Option<Euros>,
    duct_meter: Option<Euros>,
    valve: Option<Euros>,
    outdoor_hood: Option<Euros>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Valve {
    pub(crate) room: String,
    air: RoomAir,
    at: Vec2,
    #[serde(default)]
    mount: Mount,
    pub(crate) cubic_meters_per_hour: f32,
    pub(crate) ducts: u16,
}

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
enum Mount {
    #[default]
    Ceiling,
    // why: a room open up to the roof has no ceiling to hide ducts
    Wall,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub(crate) enum RoomAir {
    Supply,
    Extract,
}

impl RoomAir {
    pub(crate) const ALL: [Self; 2] = [Self::Supply, Self::Extract];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Supply => "Supply",
            Self::Extract => "Extract",
        }
    }

    fn level(self) -> f32 {
        match self {
            Self::Supply => SUPPLY_LEVEL_METERS,
            Self::Extract => EXTRACT_LEVEL_METERS,
        }
    }

    fn air(self) -> Air {
        match self {
            Self::Supply => Air::Supply,
            Self::Extract => Air::Extract,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Air {
    Outdoor,
    Supply,
    Extract,
    Exhaust,
}

impl Air {
    pub(crate) const ALL: [Self; 4] = [Self::Outdoor, Self::Supply, Self::Extract, Self::Exhaust];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Outdoor => "Fresh air from outdoors",
            Self::Supply => "Warmed fresh air to rooms",
            Self::Extract => "Used air from rooms",
            Self::Exhaust => "Cooled used air to outdoors",
        }
    }

    pub(crate) fn color(self) -> Color {
        match self {
            Self::Outdoor => Color::srgb(0.2, 0.62, 0.3),
            Self::Supply => Color::srgb(0.12, 0.4, 0.9),
            Self::Extract => Color::srgb(0.95, 0.72, 0.1),
            Self::Exhaust => Color::srgb(0.36, 0.2, 0.12),
        }
    }

    fn spigot(self) -> Vec3 {
        match self {
            Self::Outdoor => model::spigot(0.101, 0.116),
            Self::Supply => model::spigot(0.497, 0.116),
            Self::Extract => model::spigot(0.497, 0.345),
            Self::Exhaust => model::spigot(0.101, 0.345),
        }
    }

    fn room_air(self) -> Option<RoomAir> {
        match self {
            Self::Supply => Some(RoomAir::Supply),
            Self::Extract => Some(RoomAir::Extract),
            Self::Outdoor | Self::Exhaust => None,
        }
    }

    fn is_outdoor_side(self) -> bool {
        self.room_air().is_none()
    }

    fn duct_radius(self) -> f32 {
        if self.is_outdoor_side() {
            INSULATED_RADIUS_METERS
        } else {
            MAIN_RADIUS_METERS
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Problem {
    Unbalanced { supply: f32, extract: f32 },
    ExhaustNearIntake { distance: f32 },
}

impl Problem {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Unbalanced { supply, extract } => {
                format!("Rooms get {supply:.0} m³/h but give {extract:.0} m³/h: make both equal")
            }
            Self::ExhaustNearIntake { distance } => format!(
                "Used air leaves only {distance:.1} m from the air intake: keep {EXHAUST_TO_INTAKE_METERS:.0} m"
            ),
        }
    }
}

struct RoomDuct<'a> {
    valve: &'a Valve,
    turn: Vec2,
    end: Vec2,
}

impl RoomDuct<'_> {
    fn path(&self, port: Vec3) -> Vec<Vec3> {
        let level = self.valve.air.level();
        let on_level = |x: f32, y: f32| Vec3::new(x, level, y);
        vec![
            port,
            on_level(port.x, port.z),
            on_level(port.x, self.turn.y),
            on_level(self.turn.x, self.turn.y),
            at_level(self.end, self.valve.height()),
        ]
    }
}

impl Valve {
    fn check(&self, rooms: &[Room]) -> Result<(), String> {
        const INTO_ROOM_METERS: f32 = 0.01;
        let place = format!("the valve of {} at {}", self.room, self.at);
        let room = rooms
            .iter()
            .find(|room| room.name == self.room)
            .ok_or_else(|| format!("{place} has an unknown room"))?;
        let is_in_room = match self.mount {
            Mount::Ceiling => room.outline.contains(self.at),
            Mount::Wall => [-INTO_ROOM_METERS, INTO_ROOM_METERS]
                .into_iter()
                .any(|into_room| room.outline.contains(self.at + Vec2::Y * into_room)),
        };
        if !is_in_room {
            return Err(format!("{place} is not in that room"));
        }
        if !is_positive(self.cubic_meters_per_hour) {
            return Err(format!("{place} moves no air"));
        }
        if !(1..=MOST_DUCTS_OF_VALVE).contains(&self.ducts) {
            return Err(format!("{place} needs 1 to {MOST_DUCTS_OF_VALVE} ducts"));
        }
        Ok(())
    }

    fn ducts(&self, from_box: Vec2) -> impl Iterator<Item = RoomDuct<'_>> {
        let along = (self.at.y - from_box.y).signum();
        let farther_first = (self.at.x - from_box.x).signum();
        let middle = f32::from(self.ducts.saturating_sub(1)) / 2.0;
        (0..self.ducts).map(move |number| {
            let offset = (f32::from(number) - middle) * DUCT_SPACING_METERS;
            let shift = -along * farther_first * offset;
            let (turn, end) = match self.mount {
                Mount::Ceiling => {
                    let place = self.at + Vec2::Y * shift;
                    (place, place)
                }
                Mount::Wall => {
                    let end = self.at + Vec2::X * offset;
                    let turn_y = self.at.y - along * WALL_APPROACH_METERS + shift;
                    (Vec2::new(end.x, turn_y), end)
                }
            };
            RoomDuct {
                valve: self,
                turn,
                end,
            }
        })
    }

    fn height(&self) -> f32 {
        match self.mount {
            Mount::Ceiling => CEILING_METERS,
            Mount::Wall => self.air.level(),
        }
    }

    fn face(&self) -> Vec3 {
        at_level(self.at, self.height())
    }

    fn facing(&self, from_box: Vec2) -> Vec3 {
        match self.mount {
            Mount::Ceiling => Vec3::NEG_Y,
            Mount::Wall => Vec3::Z * (self.at.y - from_box.y).signum(),
        }
    }
}

// why: in this order of ports no two ducts of one box cross
fn compare_ports(a: &RoomDuct, b: &RoomDuct, from_box: Vec2) -> Ordering {
    let key = |duct: &RoomDuct| {
        let to_turn = duct.turn - from_box;
        let nearest_outermost = -to_turn.y.abs() * to_turn.x.signum();
        (to_turn.y < 0.0, to_turn.x > 0.0, nearest_outermost)
    };
    let (a, b) = (key(a), key(b));
    (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2))
}

impl Ventilation {
    pub(crate) fn footprint(&self) -> (f32, Outline) {
        let top = self.height + UNIT_METERS.y;
        (top, self.unit.footprint(UNIT_METERS.xz()))
    }

    pub(crate) fn intake(&self) -> Vec3 {
        self.outdoor.end
    }

    fn unit_place(&self) -> Transform {
        self.unit.transform(self.height)
    }

    fn main_duct(&self, air: Air) -> &MainDuct {
        match air {
            Air::Outdoor => &self.outdoor,
            Air::Supply => &self.supply,
            Air::Extract => &self.extract,
            Air::Exhaust => &self.exhaust,
        }
    }

    fn box_middle(&self, air: RoomAir) -> Vec3 {
        self.main_duct(air.air()).end
    }

    fn main_path(&self, air: Air, roofs: &[Roof]) -> Vec<Vec3> {
        let start = self.unit_place().transform_point(air.spigot());
        let duct = self.main_duct(air);
        let mut path: Vec<Vec3> = iter::once(start)
            .chain(duct.way.iter().copied())
            .chain([duct.end])
            .collect();
        if let Some(room_air) = air.room_air() {
            let half_box = model::box_width(self.duct_count(room_air)) / 2.0;
            if let Some([before, middle]) = path.last_chunk_mut::<2>() {
                *middle = middle.move_towards(*before, half_box);
            }
        }
        if air == Air::Exhaust
            && let Some(&last) = path.last()
            && let Some(top) = roof_heights(roofs, last.xz()).map(|(_, top)| top)
        {
            path.push(last.with_y(top + HOOD_ABOVE_ROOF_METERS));
        }
        path
    }

    pub(crate) fn runs(&self, roofs: &[Roof]) -> Vec<Run> {
        let duct = |system: System, name: String, radius: f32, path: Vec<Vec3>| Run {
            system,
            name,
            radius,
            path,
        };
        let mains = Air::ALL.map(|air| {
            let path = self.main_path(air, roofs);
            let system = match air {
                Air::Exhaust => System::Exhaust,
                Air::Outdoor | Air::Supply | Air::Extract => System::Duct,
            };
            duct(system, format!("the {air:?} duct"), air.duct_radius(), path)
        });
        let branches = RoomAir::ALL
            .into_iter()
            .flat_map(|air| self.room_ducts(air))
            .map(|(valve, path)| {
                let name = format!("the {:?} duct of {}", valve.air, valve.room);
                duct(System::Duct, name, DUCT_RADIUS_METERS, path)
            });
        let silencers = RoomAir::ALL.into_iter().filter_map(|air| {
            let ends = silencer(&self.main_path(air.air(), roofs))?;
            let name = format!("the silencer of the {air:?} duct");
            Some(duct(
                System::Silencer,
                name,
                SILENCER_RADIUS_METERS,
                ends.to_vec(),
            ))
        });
        mains.into_iter().chain(branches).chain(silencers).collect()
    }

    pub(crate) fn problems(&self, roofs: &[Roof]) -> Vec<Problem> {
        const SAME_FLOW: f32 = 1.0;
        let [supply, extract] = RoomAir::ALL.map(|air| self.cubic_meters_per_hour(air));
        let unbalanced = ((supply - extract).abs() > SAME_FLOW)
            .then_some(Problem::Unbalanced { supply, extract });
        let exhaust = self.main_path(Air::Exhaust, roofs);
        let near_intake = (exhaust.last())
            .map(|end| end.distance(self.intake()))
            .filter(|&distance| distance < EXHAUST_TO_INTAKE_METERS)
            .map(|distance| Problem::ExhaustNearIntake { distance });
        unbalanced.into_iter().chain(near_intake).collect()
    }

    pub(crate) fn valves_of(&self, air: RoomAir) -> impl Iterator<Item = &Valve> {
        self.valves.iter().filter(move |valve| valve.air == air)
    }

    fn duct_count(&self, air: RoomAir) -> usize {
        let ducts = self.valves_of(air).map(|valve| usize::from(valve.ducts));
        ducts.sum()
    }

    pub(crate) fn cubic_meters_per_hour(&self, air: RoomAir) -> f32 {
        let flows = self.valves_of(air).map(|valve| valve.cubic_meters_per_hour);
        flows.sum()
    }

    fn room_ducts(&self, air: RoomAir) -> Vec<(&Valve, Vec<Vec3>)> {
        let middle = self.box_middle(air);
        let from_box = middle.xz();
        let mut ducts: Vec<RoomDuct> = self
            .valves_of(air)
            .flat_map(|valve| valve.ducts(from_box))
            .collect();
        ducts.sort_by(|a, b| compare_ports(a, b, from_box));
        let half_row = f32::from(u16::try_from(ducts.len()).unwrap_or(u16::MAX)) / 2.0;
        let first = middle + Vec3::Y * BOX_HEIGHT_METERS / 2.0
            - Vec3::X * (half_row - 0.5) * DUCT_SPACING_METERS;
        (0_u16..)
            .zip(ducts)
            .map(|(number, duct)| {
                let port = first + Vec3::X * f32::from(number) * DUCT_SPACING_METERS;
                (duct.valve, duct.path(port))
            })
            .collect()
    }

    pub(crate) fn longest_duct(&self, valve: &Valve) -> f32 {
        let ducts = self.room_ducts(valve.air).into_iter();
        ducts
            .filter(|(of, _)| std::ptr::eq(*of, valve))
            .map(|(_, path)| tube::length(&path))
            .fold(0.0, f32::max)
    }

    pub(crate) fn room_duct_length(&self) -> f32 {
        let ducts = RoomAir::ALL
            .into_iter()
            .flat_map(|air| self.room_ducts(air));
        ducts.map(|(_, path)| tube::length(&path)).sum()
    }

    pub(crate) fn ductwork_price(&self, house: &House) -> Estimate {
        let prices = &self.prices;
        let main_length: f32 = Air::ALL
            .map(|air| tube::length(&self.main_path(air, &house.roofs)))
            .into_iter()
            .sum();
        let valves = self.valves.iter().map(|_| Estimate::from(prices.valve));
        [
            Estimate::from(prices.main_duct_meter) * main_length,
            Estimate::from(prices.duct_meter) * self.room_duct_length(),
            Estimate::from(prices.silencer) * 2.0,
            Estimate::from(prices.distribution_box) * 2.0,
            Estimate::from(prices.outdoor_hood) * 2.0,
        ]
        .into_iter()
        .chain(valves)
        .sum()
    }

    pub(crate) fn unit_price(&self) -> Estimate {
        self.prices.unit.into()
    }

    pub(crate) fn price(&self, house: &House) -> Estimate {
        self.unit_price() + self.ductwork_price(house)
    }

    fn fixed_models(
        &self,
        roofs: &[Roof],
    ) -> Result<Vec<(Equipment, Vec<Transform>)>, MeshMergeError> {
        let mut models = vec![(
            model::unit(Air::ALL.map(Air::spigot))?,
            vec![self.unit_place()],
        )];
        for air in RoomAir::ALL {
            models.push((
                model::distribution_box(self.duct_count(air))?,
                vec![Transform::from_translation(self.box_middle(air))],
            ));
        }
        let mut ducts = Equipment::default();
        for air in Air::ALL {
            let path = self.main_path(air, roofs);
            if air.is_outdoor_side() {
                ducts.pipe(Finish::Foam, &path, air.duct_radius())?;
            } else {
                ducts.pipe(Finish::Steel, &path, air.duct_radius())?;
                if let Some(ends) = silencer(&path) {
                    ducts.rod(Finish::Steel, ends, SILENCER_RADIUS_METERS)?;
                }
            }
            let &[.., before, end] = path.as_slice() else {
                continue;
            };
            match air {
                Air::Outdoor => {
                    let outwards = (end - before).normalize_or(Vec3::X);
                    models.push((
                        model::wall_grille(end, outwards)?,
                        vec![Transform::IDENTITY],
                    ));
                }
                Air::Exhaust => models.push((model::roof_hood(end)?, vec![Transform::IDENTITY])),
                Air::Supply | Air::Extract => {}
            }
        }
        models.push((ducts, vec![Transform::IDENTITY]));
        Ok(models)
    }
}

pub(crate) fn roof_heights(roofs: &[Roof], point: Vec2) -> Option<(f32, f32)> {
    let heights = roofs.iter().filter_map(|roof| roof.heights_at(point));
    // why: where two wings meet, rooms reach up to the higher roof
    heights.reduce(|a, b| if a.0 > b.0 { a } else { b })
}

fn silencer(path: &[Vec3]) -> Option<[Vec3; 2]> {
    let steps = path.iter().zip(path.iter().skip(1));
    let (from, to) = steps.max_by(|a, b| a.0.distance(*a.1).total_cmp(&b.0.distance(*b.1)))?;
    let half = (*to - *from).normalize_or_zero() * SILENCER_LENGTH_METERS / 2.0;
    let middle = from.midpoint(*to);
    (from.distance(*to) > SILENCER_LENGTH_METERS).then_some([middle - half, middle + half])
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_ventilation)
        .add_systems(PostUpdate, show_room_ducts.in_set(Reveal));
}

fn spawn_ventilation(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some(ventilation) = &house.ventilation else {
        return Ok(());
    };
    let models = ventilation.fixed_models(&house.roofs)?;
    let hull = Mesh::from(Cuboid::from_size(UNIT_METERS));
    let hull = hull.translated_by(Vec3::Y * UNIT_METERS.y / 2.0);
    equipment::spawn(
        &mut commands,
        root.entity,
        Paintable::Installation(Installation::Ventilation),
        models,
        [(hull, ventilation.unit_place())],
        &mut meshes,
        &mut materials,
    );
    Ok(())
}

fn show_room_ducts(
    selection: Res<Selection>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    roof_parts: Query<(Entity, &Paintable), With<RoofPart>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    if !selection.is_of(Installation::Ventilation) {
        return Ok(());
    }
    let Some(ventilation) = &house.ventilation else {
        return Ok(());
    };
    reveal::uncover_rooms(&roof_parts, &mut commands);
    for air in Air::ALL {
        // why: the colored duct covers the real one, which has the same path
        const COVER_METERS: f32 = 0.004;
        let main = Tube {
            radius: air.duct_radius() + COVER_METERS,
            bend: air.duct_radius() * 3.0,
            sides: 24,
        };
        let branch = Tube {
            radius: DUCT_RADIUS_METERS,
            bend: DUCT_SPACING_METERS,
            sides: 12,
        };
        let main_mesh = main.mesh(&ventilation.main_path(air, &house.roofs));
        let room_meshes = (air.room_air().into_iter())
            .flat_map(|room_air| ventilation.room_ducts(room_air))
            .map(|(_, path)| branch.mesh(&path));
        if let Some(mesh) = merged(iter::once(main_mesh).chain(room_meshes))? {
            let ducts = reveal::in_color(
                Paintable::Installation(Installation::Ventilation),
                air.color(),
                mesh,
                &mut meshes,
                &mut materials,
            );
            commands.spawn((ducts, ChildOf(*root)));
        }
    }
    let valves = ventilation
        .valves
        .iter()
        .map(|valve| {
            let from_box = ventilation.box_middle(valve.air).xz();
            let model = model::valve(valve.face(), valve.facing(from_box))?;
            Ok((model, vec![Transform::IDENTITY]))
        })
        .collect::<Result<Vec<_>, MeshMergeError>>()?;
    for piece in equipment::pieces(valves, &mut meshes, &mut materials) {
        commands.spawn((
            Revealed,
            Paintable::Installation(Installation::Ventilation),
            piece,
            ChildOf(*root),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn impossible_valves_and_ducts_are_refused() {
        let valve = "Valve(room: \"Closet\", air: Extract, at: (4.95, 6.3), cubic_meters_per_hour: 20, ducts: 1)";
        for (from, to, problem) in [
            (valve, valve.replace("Closet", "Attic"), "unknown room"),
            (valve, valve.replace("6.3", "9.3"), "not in that room"),
            (valve, valve.replace("20", "-20"), "no air"),
            (valve, valve.replace("ducts: 1", "ducts: 0"), "ducts"),
            (
                "outdoor: [(2.981, 10.588, 2.3), (2.52, 10.588, 2.3)]",
                "outdoor: []".into(),
                "no corners",
            ),
        ] {
            let error = house::askersund_error(from, &to);
            assert!(error.contains(problem), "{error}");
        }
    }

    #[test]
    fn ducts_run_square() {
        for house in house::all() {
            for Run { name, path, .. } in house.ventilation.as_ref().unwrap().runs(&house.roofs) {
                for step in path.windows(2) {
                    let along = (step[1] - step[0]).abs();
                    let sideways = along.element_sum() - along.max_element();
                    assert!(sideways < 3e-3, "{name}: {} {}", step[0], step[1]);
                }
            }
        }
    }

    #[test]
    fn bad_air_is_a_problem() {
        let problems = |from: &str, to: &str| {
            let text = include_str!("../../houses/askersund.ron");
            assert!(text.contains(from));
            let house = house::parse(&text.replacen(from, to, 1)).unwrap();
            house.ventilation.as_ref().unwrap().problems(&house.roofs)
        };
        assert_eq!(problems("", ""), []);
        assert_eq!(
            problems("cubic_meters_per_hour: 20,", "cubic_meters_per_hour: 30,"),
            [Problem::Unbalanced {
                supply: 210.0,
                extract: 220.0
            }]
        );
        let near = "(3.21, 11.2, 2.86), (4.7, 11.2, 2.86)]";
        let found = problems(near, "(3.21, 10.7, 2.86)]");
        assert!(
            matches!(found[..], [Problem::ExhaustNearIntake { .. }]),
            "{found:?}"
        );
        for house in house::all() {
            assert_eq!(
                house.ventilation.as_ref().unwrap().problems(&house.roofs),
                []
            );
        }
    }
}
