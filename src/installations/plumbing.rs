use crate::{
    geometry::{
        outline::{Outline, merged},
        placement::{Placement, Spot, at_level, check_place},
        polygon::nearest_on_side,
        tube::{self, Tube},
    },
    house::{
        House, HouseRoot,
        fixture::{Fixture, Taps, WaterUse},
        opening::Opening,
        paintable::{Installation, Paintable},
        price::{Estimate, Euros},
        roof::{Roof, RoofPart},
        wall::{Wall, WallRole},
    },
    inspect::{
        reveal::{self, Reveal, Revealed},
        selection::Selection,
    },
    installations::{
        clashes::{Run, System},
        drains::{Drain, DrainPart, DrainSize, Drains},
        equipment::{self, Equipment},
        heat_pump::{TANK_PIPE_BORE_METERS, TANK_PIPE_RADIUS_METERS},
        plumbing_model::{self as model, BAR_BORE_METERS, MAINS_RADIUS_METERS, Water, WaterEntry},
        ventilation::{Ventilation, roof_heights},
        water_grid::{PITCH_METERS, WaterGrid},
    },
    surfaces::surface::Surfaces,
    ui::{details::Details, link::Link},
    view::camera::View,
};
use bevy::{
    input::common_conditions::input_just_pressed, light::NotShadowCaster, mesh::MeshMergeError,
    prelude::*,
};
use serde::Deserialize;
use std::{f32::consts::PI, iter};

const PLUMBING_KEY: KeyCode = KeyCode::KeyU;

const WATER_FROM_BACK_METERS: f32 = 0.02;
// why: behind the boards of an inner wall, which are about 0.02 m thick
const WATER_INTO_WALL_METERS: f32 = 0.05;
const WATER_FROM_MIDDLE_METERS: f32 = 0.1;
const DRAIN_FROM_BACK_METERS: f32 = 0.1;
// why: the bar of the manifold grows by 0.05 m for each fixture, and the pipe of the heat pump stays where the file puts it
const LARGEST_GAP_AT_MANIFOLD_METERS: f32 = 0.1;

// why: a thinner pipe brings hot water sooner, and its 10 mm inside are the least that annex 3 of LBN 221-15 allows
const MOST_LITERS_PER_SECOND_IN_14_MM: f32 = 0.1;

// why: limits of LBN 221-15, points 19, 249 and 250, https://likumi.lv/ta/id/275001
pub(crate) const LONGEST_WAIT_SECONDS: f32 = 20.0;
const FARTHEST_EXIT_FROM_EDGE_METERS: f32 = 0.01;
const VENT_ABOVE_SLOPE_METERS: f32 = 0.5;
const VENT_ABOVE_FLAT_ROOF_METERS: f32 = 0.3;
pub(crate) const VENT_TO_INTAKE_METERS: f32 = 8.0;
const VENT_TO_WINDOW_METERS: f32 = 4.0;

// why: real water pipes are too thin to see from outside the house
const SHOWN_RADIUS_METERS: f32 = 0.022;
const CLEAR_TOP_METERS: f32 = 0.19;
// why: lawn, walls and furniture cover the pipes, so they are drawn as if about half as far away
const SEEN_THROUGH_HOUSE_BIAS: f32 = 5_000_000.0;

#[derive(Deserialize)]
#[serde(rename = "Plumbing", deny_unknown_fields)]
pub(crate) struct PlumbingEntry {
    name: String,
    link: Option<Link>,
    #[serde(default)]
    prices: PlumbingPrices,
    entry: Placement,
    // why: each is the plan x, plan y and height of the end of a pipe at the outer edge of the foundation
    water_exit: Spot,
    sewer_exit: Spot,
    // why: corners from the lower end up, where the first collector starts at the exit and others at an earlier one
    collectors: Vec<Vec<Vec2>>,
    // why: starts in the floor below its first corner and ends open above the roof
    vent: Vec<Spot>,
    #[serde(default)]
    details: Vec<Details>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
struct PlumbingPrices {
    water_pipe_meter: Option<Euros>,
    mains_pipe_meter: Option<Euros>,
    copper_pipe_meter: Option<Euros>,
    drain_50_meter: Option<Euros>,
    drain_110_meter: Option<Euros>,
    fixture_fittings: Option<Euros>,
    manifold_port: Option<Euros>,
    cabinet: Option<Euros>,
    meter: Option<Euros>,
    filter_and_reducer: Option<Euros>,
    leak_valve: Option<Euros>,
    vent_end: Option<Euros>,
}

#[derive(Debug)]
pub(crate) struct Plumbing {
    pub(crate) name: String,
    pub(crate) link: Option<Link>,
    prices: PlumbingPrices,
    entry: WaterEntry,
    water_exit: Vec3,
    sewer_exit: Vec3,
    mains: Vec<Vec3>,
    water: Vec<WaterPipe>,
    // why: the heat pump draws these itself
    tank_pipes: Vec<WaterPipe>,
    drains: Vec<Drain>,
    pub(crate) details: Vec<Details>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipeEnd {
    Fixture(usize),
    HotWaterTank,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum WaterPipeSize {
    Mm14,
    Mm16,
    // why: cold water for several hot taps at once runs to the tank, too fast for a thinner pipe by annex 8 of LBN 221-15
    Mm20,
    Copper18,
}

impl WaterPipeSize {
    fn for_hot_water(liters_per_second: f32) -> Self {
        if liters_per_second > MOST_LITERS_PER_SECOND_IN_14_MM {
            Self::Mm16
        } else {
            Self::Mm14
        }
    }

    fn radius(self) -> f32 {
        match self {
            Self::Mm14 => 0.007,
            Self::Mm16 => 0.008,
            Self::Mm20 => 0.01,
            Self::Copper18 => TANK_PIPE_RADIUS_METERS,
        }
    }

    fn bore(self) -> f32 {
        match self {
            Self::Mm14 => 0.01,
            Self::Mm16 => 0.012,
            Self::Mm20 => 0.016,
            Self::Copper18 => TANK_PIPE_BORE_METERS,
        }
    }
}

#[derive(Debug)]
struct WaterPipe {
    water: Water,
    size: WaterPipeSize,
    end: PipeEnd,
    path: Vec<Vec3>,
}

struct Connection {
    water: Water,
    size: WaterPipeSize,
    end: PipeEnd,
    at: Vec2,
    // why: from above the riser to the end of the pipe
    top: Vec<Vec3>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutsideLine {
    Water,
    Sewage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PipeKind {
    ColdWater,
    HotWater,
    Sewage,
    Vent,
}

impl PipeKind {
    pub(crate) const ALL: [Self; 4] = [Self::ColdWater, Self::HotWater, Self::Sewage, Self::Vent];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::ColdWater => "Cold water",
            Self::HotWater => "Hot water",
            Self::Sewage => "Sewage",
            Self::Vent => "Vent of the sewage pipes",
        }
    }

    pub(crate) fn color(self) -> Color {
        match self {
            Self::ColdWater => Color::srgb(0.12, 0.4, 0.9),
            Self::HotWater => Color::srgb(0.9, 0.2, 0.12),
            Self::Sewage => Color::srgb(0.42, 0.3, 0.14),
            Self::Vent => Color::srgb(0.62, 0.36, 0.78),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Problem {
    HotWaterTooLate(String),
    NoHotWaterPipeFromTank,
    NoColdWaterPipeToTank,
    VentTooLow,
    VentNearIntake,
    VentNearWindow,
}

impl Problem {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::HotWaterTooLate(name) => {
                format!("{name}: hot water takes over {LONGEST_WAIT_SECONDS:.0} s")
            }
            Self::NoHotWaterPipeFromTank => "No pipe brings hot water from a tank".into(),
            Self::NoColdWaterPipeToTank => "No pipe brings cold water to the hot water tank".into(),
            Self::VentTooLow => "The vent ends too close to the roof".into(),
            Self::VentNearIntake => {
                format!("The vent is under {VENT_TO_INTAKE_METERS:.0} m from the air intake")
            }
            Self::VentNearWindow => {
                format!("The vent is under {VENT_TO_WINDOW_METERS:.0} m from a window")
            }
        }
    }
}

pub(crate) struct FixturePipes {
    pub(crate) name: String,
    pub(crate) pipe_meters: f32,
    pub(crate) hot_water_seconds: Option<f32>,
}

impl PlumbingEntry {
    pub(crate) fn resolve(self, house: &House) -> Result<Plumbing, String> {
        let place = self.entry.transform(0.0);
        let slab = (house.slabs.iter())
            .find(|slab| slab.outline.contains(self.entry.at))
            .ok_or("the water entry does not stand on a slab")?;
        for exit in [self.water_exit, self.sewer_exit] {
            if slab.outline.distance_to(exit.0.xz()) > FARTHEST_EXIT_FROM_EDGE_METERS {
                let place = exit.0.xzy();
                return Err(format!(
                    "the exit at {place} is not at the edge of the foundation"
                ));
            }
        }
        let drains = self.drains(&house.fixtures, slab.concrete_bottom())?;
        let mut connections = connections(house);
        // why: neighboring ports then serve neighboring fixtures, so fewer pipes cross
        let along = place.rotation * Vec3::X;
        connections.sort_by(|a, b| {
            let along_bar = |to: &Connection| at_level(to.at, 0.0).dot(along);
            along_bar(a).total_cmp(&along_bar(b))
        });
        let ports = |water: Water| {
            let pipes = connections.iter().filter(|to| to.water == water);
            u16::try_from(pipes.count()).unwrap_or(u16::MAX)
        };
        let entry = WaterEntry {
            place,
            cold_ports: ports(Water::Cold),
            hot_ports: ports(Water::Hot),
        };
        let mut water = water_pipes(&entry, &connections, &drains, &slab.outline)
            .map_err(|at| format!("no way for a water pipe to {at}"))?;
        if let Some(end) = tank_pipe_end(house, Water::Hot).filter(|end| !is_in_floor(*end)) {
            let gap = end.distance(entry.hot_inlet());
            if gap > LARGEST_GAP_AT_MANIFOLD_METERS {
                return Err(format!(
                    "the hot water pipe of the heat pump ends {gap:.2} m from the manifold, at {}",
                    entry.hot_inlet().xzy()
                ));
            }
            water.push(WaterPipe {
                water: Water::Hot,
                size: WaterPipeSize::Copper18,
                end: PipeEnd::HotWaterTank,
                path: vec![entry.hot_inlet(), end],
            });
        }
        let exit = self.water_exit.0;
        let riser = entry.riser();
        let mains = vec![exit, exit.with_x(riser.x), riser.with_y(exit.y), riser];
        Ok(Plumbing {
            name: self.name,
            link: self.link,
            prices: self.prices,
            entry,
            water_exit: exit,
            sewer_exit: self.sewer_exit.0,
            mains,
            water,
            tank_pipes: tank_pipes(house),
            drains,
            details: self.details,
        })
    }

    fn drains(&self, fixtures: &[Fixture], concrete_bottom: f32) -> Result<Vec<Drain>, String> {
        let mut drains = Drains::new(self.sewer_exit.0, concrete_bottom);
        let in_floor = |at: Vec2| [at_level(at, 0.0)];
        for corners in &self.collectors {
            (corners.iter()).try_for_each(|corner| check_place(corner.extend(0.0)))?;
            let end = corners.last().ok_or("a collector has no corners")?;
            drains
                .lay(
                    DrainPart::Collector,
                    DrainSize::Mm110,
                    corners,
                    in_floor(*end),
                )
                .map_err(|error| format!("the collector to {end} {error}"))?;
        }
        // why: toilets first, as a small pipe may join a large one but not the other way
        for size in [DrainSize::Mm110, DrainSize::Mm50] {
            for (fixture, water) in water_users(fixtures).filter(|(_, water)| water.drain == size) {
                let at = fixture.place_behind(0.0, DRAIN_FROM_BACK_METERS);
                drains
                    .lay(DrainPart::Fixture, size, &[at], in_floor(at))
                    .map_err(|error| {
                        format!("the {} at {at} {error}", water.name.to_lowercase())
                    })?;
            }
        }
        let foot = self.vent.first().ok_or("the vent has no corners")?.0.xz();
        let above = self.vent.iter().map(|corner| corner.0);
        drains
            .lay(DrainPart::Vent, DrainSize::Mm110, &[foot], above)
            .map_err(|error| format!("the vent at {foot} {error}"))?;
        Ok(drains.laid)
    }
}

fn fixture_name(house: &House, number: usize) -> String {
    let fixture = house.fixtures.get(number);
    let water_use = fixture.and_then(Fixture::water_use);
    let middle = fixture.and_then(|fixture| fixture.outline().label_point());
    let room =
        middle.and_then(|middle| (house.rooms.iter()).find(|room| room.outline.contains(middle)));
    format!(
        "{}: {}",
        room.map_or("Outdoors", |room| &room.name),
        water_use
            .map_or("fixture", |water| water.name)
            .to_lowercase()
    )
}

fn water_users(fixtures: &[Fixture]) -> impl Iterator<Item = (&Fixture, WaterUse)> {
    fixtures
        .iter()
        .filter_map(|fixture| Some((fixture, fixture.water_use()?)))
}

// why: pipes in an outer wall would freeze and pierce its membrane, so they stay in front of it
fn place_in_inner_wall(fixture: &Fixture, to_right: f32, walls: &[Wall]) -> Option<Vec2> {
    const STEP_METERS: f32 = 0.01;
    // why: a cabinet may be deeper than the basin in it
    const FARTHEST_STEPS: u8 = 20;
    let inner_walls: Vec<Outline> = walls
        .iter()
        .filter(|wall| wall.role.is_some_and(WallRole::is_between_rooms))
        .map(|wall| wall.footprint_between(0.0, wall.length()))
        .collect();
    (1..=FARTHEST_STEPS)
        .map(|step| fixture.place_behind(to_right, -f32::from(step) * STEP_METERS))
        .find(|&at| {
            (inner_walls.iter())
                .any(|wall| wall.contains(at) && wall.distance_to(at) >= WATER_INTO_WALL_METERS)
        })
}

fn fixture_connections(number: usize, fixture: &Fixture, walls: &[Wall]) -> Vec<Connection> {
    let Some(water_use) = fixture.water_use() else {
        return Vec::new();
    };
    let connection = |water: Water, size: WaterPipeSize, to_right: f32| {
        let tap = fixture.place_behind(to_right, WATER_FROM_BACK_METERS);
        let at = place_in_inner_wall(fixture, to_right, walls).unwrap_or(tap);
        let mut top = vec![at_level(at, water_use.tap_height)];
        if at != tap {
            top.push(at_level(tap, water_use.tap_height));
        }
        Connection {
            water,
            size,
            end: PipeEnd::Fixture(number),
            at,
            top,
        }
    };
    let cold = connection(Water::Cold, WaterPipeSize::Mm16, WATER_FROM_MIDDLE_METERS);
    match water_use.taps {
        Taps::Cold => vec![cold],
        Taps::ColdAndHot {
            hot_liters_per_second,
        } => {
            let size = WaterPipeSize::for_hot_water(hot_liters_per_second);
            vec![
                cold,
                connection(Water::Hot, size, -WATER_FROM_MIDDLE_METERS),
            ]
        }
    }
}

fn tank_pipes(house: &House) -> Vec<WaterPipe> {
    let pipe = |water: Water| {
        Some(WaterPipe {
            water,
            size: WaterPipeSize::Copper18,
            end: PipeEnd::HotWaterTank,
            path: house.heat_pump.as_ref()?.tank_pipe(water)?,
        })
    };
    (Water::BOTH.into_iter()).filter_map(pipe).collect()
}

fn tank_pipe_end(house: &House, water: Water) -> Option<Vec3> {
    let path = house.heat_pump.as_ref()?.tank_pipe(water)?;
    path.last().copied()
}

fn is_in_floor(end: Vec3) -> bool {
    end.y <= 0.0
}

fn connections(house: &House) -> Vec<Connection> {
    let of_tank = |water: Water| {
        let end = tank_pipe_end(house, water)?;
        is_in_floor(end).then_some(Connection {
            water,
            size: match water {
                Water::Cold => WaterPipeSize::Mm20,
                // why: a thicker pipe would make the taps wait too long
                Water::Hot => WaterPipeSize::Mm16,
            },
            end: PipeEnd::HotWaterTank,
            at: end.xz(),
            top: vec![end.with_y(0.0)],
        })
    };
    let fixtures = house.fixtures.iter().enumerate();
    fixtures
        .flat_map(|(number, fixture)| fixture_connections(number, fixture, &house.walls))
        .chain(Water::BOTH.into_iter().filter_map(of_tank))
        .collect()
}

fn water_pipes(
    entry: &WaterEntry,
    connections: &[Connection],
    drains: &[Drain],
    foundation: &Outline,
) -> Result<Vec<WaterPipe>, Vec2> {
    let mut grid = WaterGrid::new(entry.port(Water::Cold, 0).xz(), foundation);
    for drain in drains {
        if let Some(foot) = split_at_floor(drain).0.last() {
            grid.avoid(foot.xz(), drain.size.radius() + PITCH_METERS / 2.0);
        }
    }
    grid.avoid(entry.riser().xz(), PITCH_METERS);
    let mut pipes = Vec::new();
    for water in Water::BOTH {
        let to_same = connections.iter().filter(|to| to.water == water);
        let ports = (0..).map(|number| entry.port(water, number));
        pipes.extend(ports.zip(to_same));
    }
    for (port, to) in &pipes {
        grid.reserve(port.xz());
        grid.reserve(to.at);
    }
    pipes
        .into_iter()
        .map(|(port, to)| {
            let in_foundation = grid.route(port.xz(), to.at).ok_or(to.at)?;
            let path = iter::once(port)
                .chain(in_foundation)
                .chain(to.top.iter().copied())
                .collect();
            Ok(WaterPipe {
                water: to.water,
                size: to.size,
                end: to.end,
                path,
            })
        })
        .collect()
}

impl Plumbing {
    // why: in the coordinates of the house, where height is y
    pub(crate) fn exit(&self, line: OutsideLine) -> Vec3 {
        match line {
            OutsideLine::Water => self.water_exit,
            OutsideLine::Sewage => self.sewer_exit,
        }
    }

    pub(crate) fn footprint(&self) -> (f32, Outline) {
        self.entry.footprint()
    }

    pub(crate) fn runs(&self, house: &House) -> Vec<Run> {
        let mains = Run {
            system: System::Water,
            name: "the water pipe from outdoors".into(),
            radius: MAINS_RADIUS_METERS,
            path: self.mains.clone(),
        };
        let water = self.water.iter().map(|pipe| Run {
            system: System::Water,
            name: match pipe.end {
                PipeEnd::HotWaterTank => format!("the {:?} water pipe of the tank", pipe.water),
                PipeEnd::Fixture(number) => {
                    format!(
                        "the {:?} water pipe of {}",
                        pipe.water,
                        fixture_name(house, number)
                    )
                }
            },
            radius: pipe.size.radius(),
            path: pipe.path.clone(),
        });
        let drains = self.drains.iter().map(|drain| Run {
            system: System::Drain,
            name: match drain.part {
                DrainPart::Collector => "a collector of the sewage".into(),
                DrainPart::Fixture => "the drain of a fixture".into(),
                DrainPart::Vent => "the vent of the sewage".into(),
            },
            radius: drain.size.radius(),
            path: drain.path.clone(),
        });
        water.chain(drains).chain([mains]).collect()
    }

    fn vent(&self) -> Option<&Drain> {
        (self.drains.iter()).find(|drain| drain.part == DrainPart::Vent)
    }

    fn vent_end(&self) -> Option<Vec3> {
        self.vent()?.path.last().copied()
    }

    fn pipes_to(&self, end: PipeEnd) -> impl Iterator<Item = &WaterPipe> {
        self.water.iter().filter(move |pipe| pipe.end == end)
    }

    pub(crate) fn water_pipe_length(&self) -> f32 {
        let fixtures = self
            .water
            .iter()
            .filter(|pipe| pipe.end != PipeEnd::HotWaterTank);
        fixtures.map(|pipe| tube::length(&pipe.path)).sum()
    }

    fn all_water_pipes(&self) -> impl Iterator<Item = &WaterPipe> {
        self.water.iter().chain(&self.tank_pipes)
    }

    fn reaches_tank(&self, water: Water) -> bool {
        self.pipes_to(PipeEnd::HotWaterTank)
            .any(|pipe| pipe.water == water)
    }

    // why: LBN 221-15 counts from the water heater, so all water that stands in the pipes since then is cold
    fn liters_before_hot_water(&self, to_fixture: &WaterPipe) -> Option<f32> {
        let is_hot = |pipe: &&WaterPipe| pipe.water == Water::Hot;
        let from_tank = self.tank_pipes.iter().find(is_hot)?;
        let to_manifold = self.pipes_to(PipeEnd::HotWaterTank).find(is_hot)?;
        let along_bar = [*to_manifold.path.first()?, *to_fixture.path.first()?];
        let in_pipes: f32 = [from_tank, to_manifold, to_fixture]
            .map(|pipe| liters_in(&pipe.path, pipe.size.bore()))
            .iter()
            .sum();
        Some(in_pipes + liters_in(&along_bar, BAR_BORE_METERS))
    }

    fn hot_water_seconds(&self, number: usize, taps: Taps) -> Option<f32> {
        match taps {
            Taps::Cold => None,
            Taps::ColdAndHot {
                hot_liters_per_second,
            } => {
                let mut pipes = self.pipes_to(PipeEnd::Fixture(number));
                let hot = pipes.find(|pipe| pipe.water == Water::Hot)?;
                Some(self.liters_before_hot_water(hot)? / hot_liters_per_second)
            }
        }
    }

    pub(crate) fn drain_length(&self, size: DrainSize) -> f32 {
        let same_size = self.drains.iter().filter(|drain| drain.size == size);
        same_size.map(|drain| tube::length(&drain.path)).sum()
    }

    pub(crate) fn fixtures(&self, house: &House) -> Vec<FixturePipes> {
        let fixtures = house.fixtures.iter().enumerate();
        fixtures
            .filter_map(|(number, fixture)| {
                let water_use = fixture.water_use()?;
                let pipes = self.pipes_to(PipeEnd::Fixture(number));
                Some(FixturePipes {
                    name: fixture_name(house, number),
                    pipe_meters: pipes.map(|pipe| tube::length(&pipe.path)).sum(),
                    hot_water_seconds: self.hot_water_seconds(number, water_use.taps),
                })
            })
            .collect()
    }

    pub(crate) fn vent_to_intake(&self, ventilation: Option<&Ventilation>) -> Option<f32> {
        let intake = ventilation?.intake();
        Some(self.vent_end()?.xz().distance(intake.xz()))
    }

    pub(crate) fn problems(&self, house: &House) -> Vec<Problem> {
        let late = self.fixtures(house).into_iter().filter(|fixture| {
            fixture
                .hot_water_seconds
                .is_some_and(|seconds| seconds > LONGEST_WAIT_SECONDS)
        });
        let mut problems: Vec<Problem> = late
            .map(|fixture| Problem::HotWaterTooLate(fixture.name))
            .collect();
        if self.entry.hot_ports > 0 && !self.reaches_tank(Water::Hot) {
            problems.push(Problem::NoHotWaterPipeFromTank);
        }
        if house.heat_pump.is_some() && !self.reaches_tank(Water::Cold) {
            problems.push(Problem::NoColdWaterPipeToTank);
        }
        let Some(end) = self.vent_end() else {
            return problems;
        };
        if lowest_vent_end(&house.roofs, end.xz()).is_none_or(|lowest| end.y < lowest) {
            problems.push(Problem::VentTooLow);
        }
        if (self.vent_to_intake(house.ventilation.as_ref()))
            .is_some_and(|meters| meters < VENT_TO_INTAKE_METERS)
        {
            problems.push(Problem::VentNearIntake);
        }
        if windows_from(house, end.y).any(|[from, to]| {
            nearest_on_side(from, to, end.xz()).distance(end.xz()) < VENT_TO_WINDOW_METERS
        }) {
            problems.push(Problem::VentNearWindow);
        }
        problems
    }

    pub(crate) fn entry_price(&self) -> Estimate {
        let prices = &self.prices;
        let ports = f32::from(self.entry.cold_ports + self.entry.hot_ports);
        [
            Estimate::from(prices.meter),
            Estimate::from(prices.filter_and_reducer),
            Estimate::from(prices.leak_valve),
            Estimate::from(prices.cabinet),
            Estimate::from(prices.manifold_port) * ports,
        ]
        .into_iter()
        .sum()
    }

    pub(crate) fn water_price(&self, house: &House) -> Estimate {
        let fittings = water_users(&house.fixtures)
            .map(|_| Estimate::from(self.prices.fixture_fittings))
            .sum::<Estimate>();
        let pipes: Estimate = self
            .all_water_pipes()
            .map(|pipe| {
                let meter = match pipe.size {
                    WaterPipeSize::Mm14 | WaterPipeSize::Mm16 | WaterPipeSize::Mm20 => {
                        self.prices.water_pipe_meter
                    }
                    WaterPipeSize::Copper18 => self.prices.copper_pipe_meter,
                };
                Estimate::from(meter) * tube::length(&pipe.path)
            })
            .sum();
        pipes + Estimate::from(self.prices.mains_pipe_meter) * tube::length(&self.mains) + fittings
    }

    pub(crate) fn drain_price(&self) -> Estimate {
        let price = |size: DrainSize| {
            let meter = match size {
                DrainSize::Mm50 => self.prices.drain_50_meter,
                DrainSize::Mm110 => self.prices.drain_110_meter,
            };
            Estimate::from(meter) * self.drain_length(size)
        };
        price(DrainSize::Mm50) + price(DrainSize::Mm110) + Estimate::from(self.prices.vent_end)
    }

    pub(crate) fn price(&self, house: &House) -> Estimate {
        self.entry_price() + self.water_price(house) + self.drain_price()
    }

    fn fixed_models(&self) -> Result<Vec<(Equipment, Vec<Transform>)>, MeshMergeError> {
        let in_place = || vec![Transform::IDENTITY];
        let mut models = vec![(self.entry.model()?, vec![self.entry.place])];
        for drain in &self.drains {
            match drain.part {
                DrainPart::Collector => {
                    if let Some(&end) = drain.path.last() {
                        models.push((model::cleaning_cover(end)?, in_place()));
                    }
                }
                DrainPart::Vent => {
                    let (_, above) = split_at_floor(drain);
                    models.push((model::vent(&above, drain.size.radius())?, in_place()));
                }
                DrainPart::Fixture => {}
            }
        }
        let on_wall = |pipe: &&WaterPipe| pipe.size == WaterPipeSize::Copper18;
        for pipe in self.water.iter().filter(on_wall) {
            models.push((model::hot_inlet_pipe(&pipe.path)?, in_place()));
        }
        Ok(models)
    }

    fn shown_pipes(&self, kind: PipeKind) -> Vec<Mesh> {
        // why: the colored pipe covers the real one, which has the same path
        const COVER_METERS: f32 = 0.004;
        let tube = |path: &[Vec3], radius: f32, sides: u16| {
            let bend = radius * 2.5;
            Tube {
                radius,
                bend,
                sides,
            }
            .mesh(path)
        };
        let of_water = |water: Water| {
            let pipes = self
                .all_water_pipes()
                .filter(move |pipe| pipe.water == water);
            pipes.map(|pipe| tube(&pipe.path, SHOWN_RADIUS_METERS, 8))
        };
        let drain = |path: &[Vec3], size: DrainSize| tube(path, size.radius() + COVER_METERS, 16);
        match kind {
            PipeKind::ColdWater => of_water(Water::Cold)
                .chain([tube(&self.mains, SHOWN_RADIUS_METERS * 1.3, 12)])
                .collect(),
            PipeKind::HotWater => of_water(Water::Hot).collect(),
            PipeKind::Sewage => self
                .drains
                .iter()
                .map(|of| drain(&split_at_floor(of).0, of.size))
                .collect(),
            PipeKind::Vent => self
                .vent()
                .map(|vent| drain(&split_at_floor(vent).1, vent.size))
                .into_iter()
                .collect(),
        }
    }
}

// why: a vent goes on from the floor to the roof
fn split_at_floor(drain: &Drain) -> (Vec<Vec3>, Vec<Vec3>) {
    let (below, above): (Vec<Vec3>, Vec<Vec3>) =
        drain.path.iter().partition(|corner| corner.y <= 0.0);
    let floor = above.first().and(below.last()).map(|foot| foot.with_y(0.0));
    (
        below.into_iter().chain(floor).collect(),
        floor.into_iter().chain(above).collect(),
    )
}

fn liters_in(path: &[Vec3], bore: f32) -> f32 {
    const LITERS_IN_CUBIC_METER: f32 = 1000.0;
    tube::length(path) * PI * (bore / 2.0).powi(2) * LITERS_IN_CUBIC_METER
}

fn lowest_vent_end(roofs: &[Roof], point: Vec2) -> Option<f32> {
    let slope = roof_heights(roofs, point).map(|(_, top)| top + VENT_ABOVE_SLOPE_METERS);
    let flat = roofs
        .iter()
        .filter_map(|roof| roof.flat_top_at(point))
        .map(|top| top + VENT_ABOVE_FLAT_ROOF_METERS);
    flat.chain(slope).reduce(f32::max)
}

// why: the house file does not say which windows open, so all of them count
fn windows_from(house: &House, height: f32) -> impl Iterator<Item = [Vec2; 2]> {
    house.walls.iter().flat_map(move |wall| {
        let openings = wall.check_openings(&house.roofs).fitting.into_iter();
        openings
            .filter(move |opening| {
                matches!(opening, Opening::Window { .. }) && opening.hole().bounds().max.y >= height
            })
            .map(|opening| {
                let hole = opening.hole();
                [hole.left, hole.right].map(|along| wall.plan_point(along, 0.0))
            })
    })
}

pub(crate) fn is_in_house(house: Option<Res<House>>) -> bool {
    house.is_some_and(|house| house.plumbing.is_some())
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_plumbing)
        .add_systems(
            Update,
            toggle_with_key
                .run_if(input_just_pressed(PLUMBING_KEY))
                .run_if(resource_equals(View::Orbit))
                .run_if(is_in_house),
        )
        .add_systems(PostUpdate, show_pipes.in_set(Reveal));
}

fn toggle_with_key(mut selection: ResMut<Selection>) {
    selection.toggle(Installation::Plumbing);
}

fn spawn_plumbing(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some(plumbing) = &house.plumbing else {
        return Ok(());
    };
    equipment::spawn(
        &mut commands,
        root.entity,
        Paintable::Installation(Installation::Plumbing),
        plumbing.fixed_models()?,
        [(plumbing.entry.hull(), plumbing.entry.place)],
        &mut meshes,
        &mut materials,
    );
    Ok(())
}

fn show_pipes(
    selection: Res<Selection>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    roof_parts: Query<(Entity, &Paintable), With<RoofPart>>,
    parts: Query<(Entity, &Paintable), Without<Revealed>>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    if !selection.is_of(Installation::Plumbing) {
        return Ok(());
    }
    let Some(plumbing) = &house.plumbing else {
        return Ok(());
    };
    reveal::uncover_rooms(&roof_parts, &mut commands);
    let entry = plumbing.entry.place.translation.xz();
    reveal::open_slabs(
        &house,
        |slab| {
            let has_pipes = slab.outline.contains(entry);
            has_pipes.then_some(CLEAR_TOP_METERS.min(slab.thickness))
        },
        *root,
        &parts,
        &surfaces,
        &mut commands,
        &mut meshes,
        &mut materials,
    )?;
    for kind in PipeKind::ALL {
        if let Some(mesh) = merged(plumbing.shown_pipes(kind).into_iter())? {
            let pipes = reveal::seen_through_house(
                Paintable::Installation(Installation::Plumbing),
                kind.color(),
                SEEN_THROUGH_HOUSE_BIAS,
                mesh,
                &mut meshes,
                &mut materials,
            );
            // why: shadows would move with the pipes, which are drawn nearer than they are
            commands.spawn((pipes, NotShadowCaster, ChildOf(*root)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::tube::sampled,
        house::{self, slab::Slab},
    };

    fn plumbing(house: &House) -> &Plumbing {
        house.plumbing.as_ref().unwrap()
    }

    #[test]
    fn every_fixture_gets_its_water_and_a_drain() {
        for house in house::all() {
            let plumbing = plumbing(&house);
            for (number, fixture) in house.fixtures.iter().enumerate() {
                let hot_and_cold = [Water::Cold, Water::Hot].map(|water| {
                    let pipes = plumbing.pipes_to(PipeEnd::Fixture(number));
                    pipes.filter(|pipe| pipe.water == water).count()
                });
                let expected = match fixture.water_use().map(|water| water.taps) {
                    Some(Taps::Cold) => [1, 0],
                    Some(Taps::ColdAndHot { .. }) => [1, 1],
                    None => [0, 0],
                };
                assert_eq!(hot_and_cold, expected, "{fixture:?}");
            }
            let drains = plumbing.drains.iter();
            assert_eq!(
                drains
                    .filter(|drain| drain.part == DrainPart::Fixture)
                    .count(),
                water_users(&house.fixtures).count()
            );
            assert_eq!(plumbing.pipes_to(PipeEnd::HotWaterTank).count(), 2);
        }
    }

    #[test]
    fn a_new_sink_gets_pipes_by_itself() {
        let text = include_str!("../../houses/askersund.ron");
        let sink = "fixtures: [Fixture(kind: Sink, at: (1.5, 3.9), rotation: 180),";
        let house = house::parse(&text.replacen("fixtures: [", sink, 1)).unwrap();
        assert_eq!(plumbing(&house).pipes_to(PipeEnd::Fixture(0)).count(), 2);
    }

    #[test]
    fn drains_fall_evenly_below_the_concrete_to_the_exit() {
        for house in house::all() {
            let plumbing = plumbing(&house);
            let mut lower: Vec<Vec3> = vec![plumbing.exit(OutsideLine::Sewage)];
            for drain in &plumbing.drains {
                let joint = drain.path[0];
                let gap = lower.iter().map(|point| point.distance(joint));
                let gap = gap.fold(f32::MAX, f32::min);
                assert!(gap < 0.06, "{drain:?} starts {gap} m from the other pipes");
                let (below, _) = split_at_floor(drain);
                for step in below[..below.len() - 1].windows(2) {
                    let way = step[1].xz().distance(step[0].xz());
                    let fall = (step[1].y - step[0].y) / way;
                    assert!((fall - drain.size.fall()).abs() < 1e-3, "{drain:?}: {fall}");
                    assert!(step[1].y + drain.size.radius() < -0.2, "{drain:?}");
                }
                lower.extend(sampled(&below));
            }
        }
    }

    #[test]
    fn pipes_run_square_inside_the_foundation() {
        for house in house::all() {
            let foundation = &house.slabs[0].outline;
            for Run { name, path, .. } in plumbing(&house).runs(&house) {
                for step in path.windows(2) {
                    let along = (step[1] - step[0]).with_y(0.0).abs();
                    let sideways = along.min_element().max(along.x.min(along.z));
                    assert!(sideways < 2e-3, "{name}: {} {}", step[0], step[1]);
                }
                for point in path.iter().filter(|point| point.y < 0.0) {
                    let is_exit = foundation.distance_to(point.xz()) < 1e-3;
                    assert!(
                        is_exit || foundation.contains(point.xz()),
                        "{name}: {point}"
                    );
                }
            }
        }
    }

    #[test]
    fn water_pipes_lie_below_the_heating_pipes() {
        for house in house::all() {
            let heating = (house.slabs.iter().find_map(Slab::heating_pipe_depth)).unwrap();
            for pipe in &plumbing(&house).water {
                // why: only its two upright ends may pass the level of the heating pipes
                let mut in_concrete = pipe.path.iter().filter(|point| point.y < 0.0);
                assert!(in_concrete.all(|point| point.y < -heating - 0.016));
            }
        }
    }

    #[test]
    fn the_water_entry_has_its_wall_for_itself() {
        for house in house::all() {
            let (_, entry) = plumbing(&house).footprint();
            let fixtures = house.fixtures.iter().map(Fixture::outline);
            let heat_pump = house.heat_pump.as_ref().unwrap().footprints();
            let others: Vec<Outline> = fixtures
                .chain(heat_pump.map(|(_, footprint)| footprint))
                .chain([
                    house.ventilation.as_ref().unwrap().footprint().1,
                    house.electrics.as_ref().unwrap().board_footprint(),
                ])
                .collect();
            let room = (house.rooms.iter())
                .find(|room| room.name == "Technical room")
                .unwrap();
            for point in entry.points_around(0.05) {
                let is_inside = room.outline.contains(point);
                assert!(is_inside || room.outline.distance_to(point) < 1e-3);
                for other in &others {
                    assert!(!other.contains(point), "{}: {point}", house.name);
                }
            }
        }
    }

    #[test]
    fn hot_water_counts_all_cold_water_from_the_tank() {
        // why: 10 m of a pipe 10 mm wide hold 0.785 L
        let liters = liters_in(&[Vec3::ZERO, Vec3::X * 10.0], WaterPipeSize::Mm14.bore());
        assert!((liters - 0.785).abs() < 1e-3);
        for house in house::all() {
            let plumbing = plumbing(&house);
            let hot = |pipe: &&WaterPipe| pipe.water == Water::Hot;
            let link = plumbing.pipes_to(PipeEnd::HotWaterTank).find(hot).unwrap();
            let from_tank = plumbing.tank_pipes.iter().find(hot).unwrap();
            let end = from_tank.path.last().unwrap();
            assert!(link.path.last().unwrap().distance(*end) < 0.01);
            for pipe in (plumbing.water.iter()).filter(|pipe| pipe.water == Water::Hot) {
                let PipeEnd::Fixture(number) = pipe.end else {
                    continue;
                };
                let taps = house.fixtures[number].water_use().unwrap().taps;
                let Taps::ColdAndHot {
                    hot_liters_per_second,
                } = taps
                else {
                    panic!("{taps:?} has a hot pipe");
                };
                let parts = [
                    liters_in(&from_tank.path, TANK_PIPE_BORE_METERS),
                    liters_in(&link.path, link.size.bore()),
                    liters_in(&pipe.path, pipe.size.bore()),
                ];
                let seconds = plumbing.hot_water_seconds(number, taps).unwrap();
                let in_bar = seconds * hot_liters_per_second - parts.iter().sum::<f32>();
                assert!((0.0..0.2).contains(&in_bar), "{in_bar} L in the manifold");
            }
        }
    }

    #[test]
    fn a_sewage_pipe_that_would_rise_into_the_concrete_is_refused() {
        let exit = "sewer_exit: (10.72, 5.3, -1.26)";
        let high = house::askersund_error(exit, "sewer_exit: (10.72, 5.3, -0.45)");
        assert!(high.contains("the collector to"), "{high}");
        let far_sink = "fixtures: [Fixture(kind: Sink, at: (1.5, 3.9), rotation: 180),";
        let text = include_str!("../../houses/askersund.ron")
            .replacen("fixtures: [", far_sink, 1)
            .replacen(exit, "sewer_exit: (10.72, 5.3, -0.52)", 1);
        let far = house::parse(&text).unwrap_err().to_string();
        assert!(far.contains("the sink at"), "{far}");
        let inside = house::askersund_error(exit, "sewer_exit: (10.5, 5.3, -1.26)");
        assert!(inside.contains("edge of the foundation"), "{inside}");
        let nowhere = house::askersund_error(exit, "sewer_exit: (10.72, 5.3, NaN)");
        assert!(nowhere.contains("not a place"), "{nowhere}");
    }

    #[test]
    fn a_hot_water_pipe_that_ends_beside_the_manifold_is_refused() {
        let error = house::askersund_error("(3.9, 11.515, 0.68)", "(3.513, 11.515, 0.68)");
        assert!(error.contains("from the manifold"), "{error}");
    }

    #[test]
    fn hot_taps_without_pipes_of_a_tank_are_a_problem() {
        let without = |line: &str| {
            let pipe = format!("Pipe(line: {line},");
            let text = include_str!("../../houses/maja_80.ron");
            let others = text.lines().filter(|line| !line.contains(&pipe));
            let house = house::parse(&others.collect::<Vec<_>>().join("\n")).unwrap();
            plumbing(&house).problems(&house)
        };
        assert_eq!(without("HotWater"), [Problem::NoHotWaterPipeFromTank]);
        assert_eq!(without("ColdWater"), [Problem::NoColdWaterPipeToTank]);
    }

    #[test]
    fn every_house_follows_the_checked_rules() {
        for house in house::all() {
            assert_eq!(plumbing(&house).problems(&house), []);
        }
    }
}
