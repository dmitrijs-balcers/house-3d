pub(super) use crate::land::utilities_places::Plot;
use crate::{
    geometry::{
        outline::{Outline, distance_to_any},
        polygon::{self, nearest_on_side},
    },
    installations::drains::DrainSize,
    land::{
        pipe_route::{self, Obstacles, samples},
        road,
        utilities::{Point, PriceRange, SewageOutlet, Utilities, WaterSource},
        utilities_places::{
            DEEPEST_FIELD_METERS, DROP_IN_PLANT_METERS, OwnPlaces, PLANT_RADIUS_METERS, PlantNeeds,
            PlantPlace, WELL_TO_PLANT_METERS,
        },
    },
};
use bevy::prelude::*;
use std::slice;

// why: LBN 222-15 asks for 0.5 m below the frost, which is taken to be 1.2 m deep
pub(super) const FROST_FREE_DEPTH_METERS: f32 = 1.7;
pub(super) const PIPE_STRIP_METERS: f32 = 3.0;
pub(super) const CUBIC_METERS_PER_YEAR: f32 = 160.0;
const SIDE_BY_SIDE_METERS: f32 = 1.5;
// why: pipes may come close for a moment, as where they cross
const SHORT_WAY_METERS: f32 = 3.0;
const TIGHT_CLEARANCE_METERS: f32 = 1.0;
pub(super) const SHALLOWEST_SEWAGE_METERS: f32 = 0.6;
// why: the same pipe goes on from the house
pub(super) const SEWAGE_PIPE: DrainSize = DrainSize::Mm110;
// why: LBN 223-15, point 67, asks for a cover of the frost depth less 0.3 m, and protects pipes with 0.7 m or less from cars
const FROST_FREE_COVER_METERS: f32 = 0.9;
const COVER_UNDER_CARS_METERS: f32 = 0.7;
const TOLERANCE_METERS: f32 = 0.05;

// why: the ends of the pipes at the house, on the land and with heights above sea level
pub(super) struct Exits {
    pub(super) water: Vec3,
    pub(super) sewage: Vec3,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Plan {
    pub(super) water: Result<Line, Missing>,
    pub(super) sewage: Result<Line, Missing>,
    pub(super) notes: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Line {
    pub(super) end: End,
    pub(super) route: Vec<Vec2>,
    pub(super) depth: Depth,
    // why: on average, and only for sewage that runs by itself
    pub(super) fall: Option<f32>,
    pub(super) cost: Cost,
    pub(super) warnings: Vec<Warning>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum End {
    Street {
        operator: String,
        place: StreetPlace,
        // why: only the fall of sewage depends on it
        main_depth: Option<f32>,
    },
    Well {
        depth: f32,
        to_field: Option<f32>,
    },
    Plant {
        name: String,
        field: Outline,
        outflow: Vec<Vec2>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StreetPlace {
    Known,
    Guessed,
}

impl StreetPlace {
    fn of(at: Option<Point>) -> Self {
        at.map_or(Self::Guessed, |_| Self::Known)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Depth {
    pub(super) least: f32,
    pub(super) most: f32,
}

impl Depth {
    const FROST_FREE: Self = Self {
        least: FROST_FREE_DEPTH_METERS,
        most: FROST_FREE_DEPTH_METERS,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cost {
    Yearly(f32),
    Once(PriceRange),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Missing {
    Road,
    Way,
    WellPlace,
    PlantPlace,
}

impl Missing {
    pub(super) fn text(self) -> String {
        match self {
            Self::Road => "No road beside the parcel".into(),
            Self::Way => "No way for the pipe around the house".into(),
            Self::WellPlace => "No room for a well near the house".into(),
            Self::PlantPlace => "No room for a treatment plant and its field near the house".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Warning {
    NeedsPump { missing_fall: f32 },
    FieldNeedsPump { missing_fall: f32 },
    FreezesAtHouse { depth: f32 },
    Shallow { cover: f32 },
    UnderCars { cover: f32 },
    CloseToHouse { distance: f32 },
    CloseToField { distance: f32 },
    CloseToWell { distance: f32 },
    LeavesParcel,
    PipesCross,
    SideBySide { meters: f32 },
    UnderBuilding,
    HarmsTrees { count: usize },
}

impl Warning {
    pub(super) fn text(self) -> String {
        match self {
            Self::NeedsPump { missing_fall } => format!(
                "Needs a pump beside the house: the pipe starts {missing_fall:.1} m too low to fall {:.0} %",
                SEWAGE_PIPE.fall() * 100.0
            ),
            Self::FieldNeedsPump { missing_fall } => {
                format!("The field lies {missing_fall:.1} m too high: pump the clean water there")
            }
            Self::FreezesAtHouse { depth } => format!(
                "Only {depth:.1} m deep at the house: insulate it or go {FROST_FREE_DEPTH_METERS} m deep"
            ),
            Self::Shallow { cover } => format!(
                "Only {cover:.2} m of soil above the pipe, less than {FROST_FREE_COVER_METERS} m: insulate it against frost"
            ),
            Self::UnderCars { cover } => format!(
                "Only {cover:.2} m of soil above the pipe where cars drive: protect it from their weight"
            ),
            Self::CloseToWell { distance } => format!(
                "Sewage pipe only {distance:.1} m from the well: keep {WELL_TO_PLANT_METERS:.0} m"
            ),
            Self::CloseToHouse { distance } => format!(
                "{distance:.1} m from the walls, inside the {PIPE_STRIP_METERS:.0} m strip of the pipe"
            ),
            Self::CloseToField { distance } => {
                format!("Water pipe only {distance:.1} m from the field")
            }
            Self::LeavesParcel => "The pipe leaves the parcel".into(),
            Self::PipesCross => "Water and sewage cross: put the water pipe in a sleeve".into(),
            Self::SideBySide { meters } => format!(
                "Water and sewage run under {SIDE_BY_SIDE_METERS} m apart for {meters:.0} m: dig separate trenches"
            ),
            Self::UnderBuilding => "The pipe runs under another building".into(),
            Self::HarmsTrees { count: 1 } => "Digging reaches the roots of a tree to keep".into(),
            Self::HarmsTrees { count } => {
                format!("Digging reaches the roots of {count} trees to keep")
            }
        }
    }
}

impl Line {
    pub(super) fn length(&self) -> f32 {
        pipe_route::length(&self.route)
    }

    pub(super) fn outflow(&self) -> &[Vec2] {
        match &self.end {
            End::Plant { outflow, .. } => outflow,
            End::Street { .. } | End::Well { .. } => &[],
        }
    }

    fn well(&self) -> Option<Vec2> {
        match self.end {
            End::Well { .. } => self.route.last().copied(),
            End::Street { .. } | End::Plant { .. } => None,
        }
    }

    fn distance_to_digging(&self, point: Vec2) -> f32 {
        let to_pipe = pipe_route::distance_to(&self.route, point)
            .min(pipe_route::distance_to(self.outflow(), point));
        let Some(field) = self.field() else {
            return to_pipe;
        };
        let to_field = distance_to_any(slice::from_ref(field), point);
        let to_plant = (self.route.last()).map_or(f32::INFINITY, |plant| {
            plant.distance(point) - PLANT_RADIUS_METERS
        });
        to_pipe.min(to_field).min(to_plant)
    }

    pub(super) fn field(&self) -> Option<&Outline> {
        match &self.end {
            End::Plant { field, .. } => Some(field),
            End::Street { .. } | End::Well { .. } => None,
        }
    }
}

impl Plan {
    fn crossings(&self) -> usize {
        let (Ok(water), Ok(sewage)) = (&self.water, &self.sewage) else {
            return 0;
        };
        pipe_route::crossings(&water.route, &sewage.route)
            + pipe_route::crossings(&water.route, sewage.outflow())
    }

    pub(super) fn lines(&self) -> impl Iterator<Item = &Line> {
        [&self.water, &self.sewage].into_iter().flatten()
    }

    fn length(&self) -> f32 {
        self.lines().map(Line::length).sum()
    }

    fn meters_side_by_side(&self) -> f32 {
        let (Ok(water), Ok(sewage)) = (&self.water, &self.sewage) else {
            return 0.0;
        };
        let is_near = |point: Vec2| {
            [sewage.route.as_slice(), sewage.outflow()]
                .iter()
                .any(|pipe| {
                    let distance = pipe_route::distance_to(pipe, point);
                    distance < SIDE_BY_SIDE_METERS - TOLERANCE_METERS
                })
        };
        (samples(&water.route).filter(|&point| is_near(point)))
            .map(|_| pipe_route::SAMPLE_METERS)
            .sum()
    }

    fn missing_lines(&self) -> usize {
        usize::from(self.water.is_err()) + usize::from(self.sewage.is_err())
    }

    fn is_better_than(&self, other: &Self) -> bool {
        let order = |plan: &Self| (plan.missing_lines(), plan.crossings(), plan.length());
        order(self) < order(other)
    }

    fn with_shared_warnings(mut self) -> Self {
        let crossings = self.crossings();
        let meters = self.meters_side_by_side();
        if let (Ok(water), Ok(sewage)) = (&mut self.water, &mut self.sewage) {
            if crossings > 0 {
                water.warnings.push(Warning::PipesCross);
            }
            if meters > SHORT_WAY_METERS {
                water.warnings.push(Warning::SideBySide { meters });
            }
            let to_field = (sewage.field()).and_then(|field| {
                samples(&water.route)
                    .map(|point| field.distance_to(point))
                    .reduce(f32::min)
            });
            if let Some(distance) = to_field.filter(|&distance| distance < PIPE_STRIP_METERS) {
                water.warnings.push(Warning::CloseToField { distance });
            }
            let to_well = water.well().map(|well| {
                pipe_route::distance_to(&sewage.route, well)
                    .min(pipe_route::distance_to(sewage.outflow(), well))
            });
            if let Some(distance) = to_well.filter(|&distance| distance < WELL_TO_PLANT_METERS) {
                sewage.warnings.push(Warning::CloseToWell { distance });
            }
        }
        self
    }
}

// why: both pipes end beside each other at the street, and only trying tells which one belongs on which side
pub(super) fn plan(utilities: &Utilities, exits: &Exits, plot: &Plot) -> Plan {
    let needs_well = match utilities.water {
        WaterSource::Well { .. } => true,
        WaterSource::Street { .. } => false,
    };
    let plant = match utilities.sewage {
        SewageOutlet::TreatmentPlant {
            field: (length, width),
            deepest_inlet,
            ..
        } => Some(PlantNeeds {
            field_size: Vec2::new(length.0, width.0),
            deepest_inlet: deepest_inlet.0,
        }),
        SewageOutlet::Street { .. } => None,
    };
    let planner = Planner {
        utilities,
        exits,
        plot,
        own: if needs_well || plant.is_some() {
            plot.own_places([exits.water, exits.sewage], needs_well, plant)
        } else {
            OwnPlaces::default()
        },
        obstacles: Obstacles {
            walls: plot.walls,
            parcel: &plot.land.parcel,
        },
    };
    let [left, right] = [-0.5, 0.5].map(|side| planner.plan(side * SIDE_BY_SIDE_METERS));
    let better = if right.is_better_than(&left) {
        right
    } else {
        left
    };
    better.with_shared_warnings()
}

struct Planner<'a> {
    utilities: &'a Utilities,
    exits: &'a Exits,
    plot: &'a Plot<'a>,
    own: OwnPlaces,
    obstacles: Obstacles<'a>,
}

impl Planner<'_> {
    fn plan(&self, to_side: f32) -> Plan {
        Plan {
            water: self.water(to_side),
            sewage: self.sewage(-to_side),
            notes: self.utilities.notes.clone(),
        }
    }

    fn water(&self, to_side: f32) -> Result<Line, Missing> {
        let (to, end, cost) = match &self.utilities.water {
            WaterSource::Street {
                operator,
                price_per_cubic_meter,
                at,
            } => (
                at.map_or_else(|| self.street(to_side), |at| Ok(at.0))?,
                End::Street {
                    operator: operator.clone(),
                    place: StreetPlace::of(*at),
                    main_depth: None,
                },
                Cost::Yearly(price_per_cubic_meter.0 * CUBIC_METERS_PER_YEAR),
            ),
            WaterSource::Well {
                depth,
                price_per_meter: PriceRange { low, high },
            } => {
                let at = self.own.well.ok_or(Missing::WellPlace)?;
                let plant = self.own.plant.as_ref();
                let end = End::Well {
                    depth: depth.0,
                    to_field: plant.map(|plant| plant.field.distance_to(at)),
                };
                let cost = PriceRange {
                    low: low * depth.0,
                    high: high * depth.0,
                };
                (at, end, Cost::Once(cost))
            }
        };
        let exit = self.exits.water;
        let route = self.route_around_field(exit.xz(), to, 0.0)?;
        let depth = self.depth_of(exit);
        let freezes = depth < FROST_FREE_DEPTH_METERS - TOLERANCE_METERS;
        let warnings = (freezes.then_some(Warning::FreezesAtHouse { depth }))
            .into_iter()
            .collect();
        Ok(self.checked(Line {
            end,
            route,
            depth: Depth::FROST_FREE,
            fall: None,
            cost,
            warnings,
        }))
    }

    fn route_around_field(&self, exit: Vec2, to: Vec2, farther: f32) -> Result<Vec<Vec2>, Missing> {
        let field = self.own.plant.iter().map(|plant| &plant.field);
        let walls: Vec<Outline> = self.plot.walls.iter().chain(field).cloned().collect();
        let obstacles = Obstacles {
            walls: &walls,
            parcel: self.obstacles.parcel,
        };
        route(&obstacles, exit, to, farther)
    }

    fn sewage(&self, to_side: f32) -> Result<Line, Missing> {
        let exit = self.exits.sewage;
        // why: farther from the house than the water pipe, so that both can go around the same corner
        let route = |to| self.route_around_field(exit.xz(), to, SIDE_BY_SIDE_METERS);
        match &self.utilities.sewage {
            SewageOutlet::Street {
                operator,
                price_per_cubic_meter,
                main_depth,
                at,
            } => {
                let to = at.map_or_else(|| self.street(to_side), |at| Ok(at.0))?;
                let main = self.level_below(to, main_depth.0);
                let route = route(to)?;
                let end = End::Street {
                    operator: operator.clone(),
                    place: StreetPlace::of(*at),
                    main_depth: Some(main_depth.0),
                };
                let cost = Cost::Yearly(price_per_cubic_meter.0 * CUBIC_METERS_PER_YEAR);
                let (line, laid) = self.sewage_line(route, end, cost, main);
                Ok(self.checked(self.with_cover_checked(line, laid.iter())))
            }
            SewageOutlet::TreatmentPlant {
                name,
                price,
                deepest_inlet,
                field: _,
            } => {
                let PlantPlace { at, field } =
                    (self.own.plant.as_ref()).ok_or(Missing::PlantPlace)?;
                let field_end = (field.sides())
                    .map(|(from, to)| from.midpoint(to))
                    .min_by(|a, b| at.distance(*a).total_cmp(&at.distance(*b)))
                    .ok_or(Missing::PlantPlace)?;
                let outflow = (self.obstacles)
                    .route(*at, field_end, PIPE_STRIP_METERS)
                    .ok_or(Missing::Way)?;
                let end = End::Plant {
                    name: name.clone(),
                    field: field.clone(),
                    outflow: outflow.clone(),
                };
                let lowest = self.level_below(*at, deepest_inlet.0);
                let (mut line, laid) =
                    self.sewage_line(route(*at)?, end, Cost::Once(*price), lowest);
                let inlet = (laid.as_ref()).map_or_else(
                    || self.level_below(*at, SHALLOWEST_SEWAGE_METERS),
                    |laid| laid.end,
                );
                let to_field = self.laid(&outflow, inlet - DROP_IN_PLANT_METERS);
                let missing_fall = self.level_below(field_end, DEEPEST_FIELD_METERS) - to_field.end;
                if missing_fall > 0.0 {
                    line.warnings.push(Warning::FieldNeedsPump { missing_fall });
                }
                let to_field = (missing_fall <= 0.0).then_some(&to_field);
                let line = self.with_cover_checked(line, laid.iter().chain(to_field));
                Ok(self.checked(line))
            }
        }
    }

    // why: gives how the pipe lies only if sewage runs by itself, as a pipe under pressure lies below the frost
    fn sewage_line(
        &self,
        route: Vec<Vec2>,
        end: End,
        cost: Cost,
        lowest_end: f32,
    ) -> (Line, Option<Laid>) {
        let start = self.exits.sewage.y;
        let laid = self.laid(&route, start);
        let missing_fall = lowest_end - laid.end;
        let (depth, fall, warnings, laid) = if missing_fall > 0.0 {
            let warnings = vec![Warning::NeedsPump { missing_fall }];
            (Depth::FROST_FREE, None, warnings, None)
        } else {
            let fall = (start - laid.end) / pipe_route::length(&route);
            (laid.depth(), Some(fall), Vec::new(), Some(laid))
        };
        let line = Line {
            end,
            route,
            depth,
            fall,
            cost,
            warnings,
        };
        (line, laid)
    }

    fn laid(&self, route: &[Vec2], start: f32) -> Laid {
        laid_shallow(route, start, |at| self.level_below(at, 0.0))
    }

    fn with_cover_checked<'b>(
        &self,
        mut line: Line,
        pipes: impl Iterator<Item = &'b Laid> + Clone,
    ) -> Line {
        let least = pipes.clone().filter_map(|pipe| pipe.least_cover(|_| true));
        let under_cars = pipes.filter_map(|pipe| pipe.least_cover(|at| self.plot.is_for_cars(at)));
        let shallow = least
            .reduce(f32::min)
            .filter(|&cover| cover < FROST_FREE_COVER_METERS)
            .map(|cover| Warning::Shallow { cover });
        let under_cars = under_cars
            .reduce(f32::min)
            .filter(|&cover| cover <= COVER_UNDER_CARS_METERS)
            .map(|cover| Warning::UnderCars { cover });
        line.warnings.extend(shallow.into_iter().chain(under_cars));
        line
    }

    fn street(&self, to_side: f32) -> Result<Vec2, Missing> {
        let edges = &self.plot.land.survey.road_edges;
        let middle = road::nearest_entry(edges, self.plot.house).ok_or(Missing::Road)?;
        let along = (edges.iter())
            .filter(|(from, to)| from != to)
            .min_by(|a, b| {
                let distance =
                    |edge: &(Vec2, Vec2)| middle.distance(nearest_on_side(edge.0, edge.1, middle));
                distance(a).total_cmp(&distance(b))
            })
            .map_or(Vec2::ZERO, |(from, to)| (to - from).normalize());
        Ok(middle + along * to_side)
    }

    fn checked(&self, mut line: Line) -> Line {
        let beyond_the_strip = line.route.get(1..).unwrap_or_default();
        let distance = samples(beyond_the_strip)
            .map(|point| self.obstacles.distance_to_walls(point))
            .fold(f32::INFINITY, f32::min);
        let close = (distance < PIPE_STRIP_METERS - TOLERANCE_METERS)
            .then_some(Warning::CloseToHouse { distance });
        let outside = [line.route.as_slice(), line.outflow()]
            .iter()
            .any(|pipe| self.obstacles.leaves_parcel(pipe))
            .then_some(Warning::LeavesParcel);
        let buildings = &self.plot.land.survey.buildings;
        let under_building = [line.route.as_slice(), line.outflow()]
            .iter()
            .flat_map(|pipe| samples(pipe))
            .any(|point| {
                (buildings.iter()).any(|building| polygon::contains(&building.outline, point))
            })
            .then_some(Warning::UnderBuilding);
        let count = (self.plot).trees_harmed(|tree| line.distance_to_digging(tree));
        let trees = (count > 0).then_some(Warning::HarmsTrees { count });
        line.warnings.extend(
            close
                .into_iter()
                .chain(outside)
                .chain(under_building)
                .chain(trees),
        );
        line
    }

    fn level_below(&self, at: Vec2, depth: f32) -> f32 {
        self.plot.ground.graded.height(at) - depth
    }

    fn depth_of(&self, pipe: Vec3) -> f32 {
        self.level_below(pipe.xz(), pipe.y)
    }
}

fn route(obstacles: &Obstacles, exit: Vec2, to: Vec2, farther: f32) -> Result<Vec<Vec2>, Missing> {
    let mut routes = [PIPE_STRIP_METERS, TIGHT_CLEARANCE_METERS]
        .into_iter()
        .filter_map(|clearance| obstacles.route_from_house(exit, to, clearance + farther));
    let wide = routes.next().ok_or(Missing::Way)?;
    if !obstacles.leaves_parcel(&wide) {
        return Ok(wide);
    }
    let tight = routes.find(|route| !obstacles.leaves_parcel(route));
    Ok(tight.unwrap_or(wide))
}

// why: depths are measured to the middle of the pipe
struct Laid {
    depths: Vec<(Vec2, f32)>,
    end: f32,
}

impl Laid {
    fn depth(&self) -> Depth {
        let depths = || self.depths.iter().map(|&(_, depth)| depth);
        Depth {
            least: depths().fold(f32::INFINITY, f32::min),
            most: depths().fold(f32::NEG_INFINITY, f32::max),
        }
    }

    fn least_cover(&self, is_counted: impl Fn(Vec2) -> bool) -> Option<f32> {
        (self.depths.iter())
            .filter(|&&(at, _)| is_counted(at))
            .map(|(_, depth)| depth - SEWAGE_PIPE.radius())
            .reduce(f32::min)
    }
}

// why: the pipe follows the ground down to save digging, but never rises and always keeps the least fall
fn laid_shallow(route: &[Vec2], start: f32, ground: impl Fn(Vec2) -> f32) -> Laid {
    let mut level = start;
    let mut previous = None;
    let depths = samples(route)
        .map(|point| {
            let ground = ground(point);
            if let Some(previous) = previous.replace(point) {
                level -= point.distance(previous) * SEWAGE_PIPE.fall();
                level = level.min(ground - SHALLOWEST_SEWAGE_METERS);
            }
            (point, ground - level)
        })
        .collect();
    Laid { depths, end: level }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::outline::rectangle;

    const ROUTE: [Vec2; 3] = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)];

    #[test]
    fn sewage_falls_evenly_below_level_ground() {
        let laid = laid_shallow(&ROUTE, 9.0, |_| 10.0);
        let (depth, end) = (laid.depth(), laid.end);
        assert!((end - 8.6).abs() < 1e-3, "{end}");
        assert!((depth.least - 1.0).abs() < 1e-3 && (depth.most - 1.4).abs() < 1e-3);
    }

    #[test]
    fn sewage_follows_falling_ground_and_digs_through_rising_ground() {
        let laid = laid_shallow(&ROUTE, 9.0, |at| 10.0 - at.x * 0.2);
        let (depth, end) = (laid.depth(), laid.end);
        assert!((depth.least - SHALLOWEST_SEWAGE_METERS).abs() < 1e-3);
        assert!((end - (8.0 - SHALLOWEST_SEWAGE_METERS - 0.2)).abs() < 1e-3);
        let laid = laid_shallow(&ROUTE, 9.0, |at| 10.0 + at.x * 0.2);
        let (depth, end) = (laid.depth(), laid.end);
        assert!((end - 8.6).abs() < 1e-3);
        assert!((depth.most - 3.4).abs() < 1e-3, "{depth:?}");
    }

    #[test]
    fn cover_is_measured_to_the_top_of_the_pipe() {
        let cover = |start| {
            laid_shallow(&ROUTE, start, |_| 10.0)
                .least_cover(|_| true)
                .unwrap()
        };
        assert!(cover(9.06) < FROST_FREE_COVER_METERS);
        assert!(cover(9.04) > FROST_FREE_COVER_METERS);
        let laid = laid_shallow(&ROUTE, 9.0, |_| 10.0);
        let at_the_end = laid.least_cover(|at| at == ROUTE[2]).unwrap();
        assert!((at_the_end - 1.345).abs() < 1e-3, "{at_the_end}");
        assert_eq!(laid.least_cover(|_| false), None);
    }

    fn street_line(length: f32) -> Line {
        Line {
            end: End::Street {
                operator: String::new(),
                place: StreetPlace::Known,
                main_depth: None,
            },
            route: vec![Vec2::ZERO, Vec2::X * length],
            depth: Depth::FROST_FREE,
            fall: None,
            cost: Cost::Yearly(1.0),
            warnings: Vec::new(),
        }
    }

    #[test]
    fn a_plan_without_a_pipe_never_beats_a_complete_one() {
        let plan = |sewage| Plan {
            water: Ok(street_line(10.0)),
            sewage,
            notes: Vec::new(),
        };
        let complete = plan(Ok(street_line(50.0)));
        let without_sewage = plan(Err(Missing::Way));
        assert!(complete.is_better_than(&without_sewage));
        assert!(!without_sewage.is_better_than(&complete));
    }

    #[test]
    fn digging_covers_pipes_field_and_plant() {
        let plant = Line {
            end: End::Plant {
                name: String::new(),
                field: rectangle(Vec2::new(20.0, -4.0), Vec2::new(28.0, 4.0)),
                outflow: vec![Vec2::X * 10.0, Vec2::X * 20.0],
            },
            ..street_line(10.0)
        };
        for (point, expected) in [
            (Vec2::new(5.0, 3.0), 3.0),
            (Vec2::new(10.0, 3.0), 2.0),
            (Vec2::new(15.0, 3.0), 3.0),
            (Vec2::new(24.0, 1.0), 0.0),
            (Vec2::new(24.0, 6.0), 2.0),
        ] {
            let distance = plant.distance_to_digging(point);
            assert!((distance - expected).abs() < 1e-3, "{point}: {distance}");
        }
    }
}
