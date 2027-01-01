use crate::{
    geometry::{
        polygon::pairs,
        tube::{self, Nearest},
    },
    house::{House, opening::Opening, roof::Roof, wall::Wall},
    installations::{electrics::Electrics, floor_heating::FloorHeating, ventilation::roof_heights},
};
use bevy::prelude::*;

// why: numbers in a house file are rounded to a few millimeters
const TOLERANCE_METERS: f32 = 0.002;

// why: cables are drawn in front of the walls that hide them
const CABLE_BESIDE_WALL_METERS: f32 = 0.03;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum System {
    Water,
    TankPipe,
    Drain,
    Heating,
    FloorHeating,
    Duct,
    // why: the only duct that may go through the roof
    Exhaust,
    Silencer,
    Cable,
}

#[derive(Debug, Clone)]
pub(crate) struct Run {
    pub(crate) system: System,
    pub(crate) name: String,
    // why: with its insulation
    pub(crate) radius: f32,
    pub(crate) path: Vec<Vec3>,
}

impl Run {
    fn may_touch(&self, other: &Self) -> bool {
        // why: drains join each other, and cables lie in bundles
        let is_joined = self.system == other.system
            && match self.system {
                System::Drain | System::Cable => true,
                System::Water
                | System::TankPipe
                | System::Heating
                | System::FloorHeating
                | System::Duct
                | System::Exhaust
                | System::Silencer => false,
            };
        let is_silencer_of = |duct: &Self, silencer: &Self| {
            silencer.system == System::Silencer && silencer.name.ends_with(&duct.name)
        };
        is_joined
            || is_silencer_of(self, other)
            || is_silencer_of(other, self)
            || self.goes_on_in(other)
    }

    fn goes_on_in(&self, other: &Self) -> bool {
        const SAME_PLACE_METERS: f32 = 0.05;
        let ends = |run: &Self| [run.path.first().copied(), run.path.last().copied()];
        let is_water = |run: &Self| matches!(run.system, System::Water | System::TankPipe);
        self.system != other.system
            && is_water(self)
            && is_water(other)
            && (ends(self).into_iter().flatten()).any(|end| {
                (ends(other).into_iter().flatten())
                    .any(|other| other.distance(end) < SAME_PLACE_METERS)
            })
    }

    fn area(&self) -> Option<(Vec3, Vec3)> {
        let low = self.path.iter().copied().reduce(Vec3::min)?;
        let high = self.path.iter().copied().reduce(Vec3::max)?;
        Some((low - self.radius, high + self.radius))
    }

    fn may_reach(&self, other: &Self) -> bool {
        self.area()
            .zip(other.area())
            .is_some_and(|(a, b)| a.0.cmple(b.1).all() && b.0.cmple(a.1).all())
    }

    fn clash_with(&self, other: &Self) -> Option<String> {
        if self.may_touch(other) || !self.may_reach(other) {
            return None;
        }
        let Nearest { at, distance } = tube::nearest(&self.path, &other.path)?;
        (distance < self.radius + other.radius - TOLERANCE_METERS)
            .then(|| format!("{} runs into {} at {:.2}", self.name, other.name, at.xzy()))
    }

    fn clash_with_opening(&self, wall: &Wall, opening: &Opening) -> Option<String> {
        let hole = opening.hole();
        let half_thickness = wall.thickness() / 2.0;
        let reach = Vec3::splat(self.radius).with_z(match self.system {
            System::Cable => CABLE_BESIDE_WALL_METERS,
            System::Water
            | System::TankPipe
            | System::Drain
            | System::Heating
            | System::FloorHeating
            | System::Duct
            | System::Exhaust
            | System::Silencer => self.radius,
        });
        let low = Vec3::new(hole.left, hole.bottom, -half_thickness) - reach;
        let high = Vec3::new(hole.right, hole.lowest_top(), half_thickness) + reach;
        let at = pairs(&self.path).find_map(|(from, to)| {
            tube::first_inside([wall.face_point(from), wall.face_point(to)], low, high)
        })?;
        let place = wall.transform().transform_point(at);
        Some(format!(
            "{} runs through a window or door at {:.2}",
            self.name,
            place.xzy()
        ))
    }

    // why: a straight duct is highest below a sloping roof at one of its corners
    fn clash_with_roof(&self, roofs: &[Roof]) -> Option<String> {
        if self.system != System::Duct {
            return None;
        }
        let at = self.path.iter().find(|corner| {
            roof_heights(roofs, corner.xz())
                .is_some_and(|(underside, _)| corner.y + self.radius > underside)
        })?;
        Some(format!(
            "{} runs into the roof at {:.2}",
            self.name,
            at.xzy()
        ))
    }

    // why: a pipe along a wall fits either inside of it or beside it
    fn clash_with_face(&self, wall: &Wall) -> Option<String> {
        const ALONG_SHARE: f32 = 0.99;
        let half_thickness = wall.thickness() / 2.0;
        let low = Vec3::new(0.0, 0.0, -half_thickness);
        let high = Vec3::new(wall.length(), wall.height(), half_thickness);
        let reach = Vec3::new(0.0, 0.0, self.radius - TOLERANCE_METERS);
        let at = pairs(&self.path).find_map(|(from, to)| {
            let ends = [wall.face_point(from), wall.face_point(to)];
            let [from, to] = ends;
            let is_along = (to - from).xy().length() > ALONG_SHARE * (to - from).length();
            let is_inside = from.z.abs() + self.radius < half_thickness + TOLERANCE_METERS;
            (is_along && !is_inside)
                .then(|| tube::first_inside(ends, low - reach, high + reach))
                .flatten()
        })?;
        let place = wall.transform().transform_point(at);
        Some(format!(
            "{} cuts into the face of a wall at {:.2}",
            self.name,
            place.xzy()
        ))
    }
}

fn runs(house: &House) -> Vec<Run> {
    let heating = house.heat_pump.iter().flat_map(|of| of.runs(house));
    let floor_heating = house.floor_heating.iter().flat_map(FloorHeating::runs);
    let ventilation = house
        .ventilation
        .iter()
        .flat_map(|of| of.runs(&house.roofs));
    let plumbing = house.plumbing.iter().flat_map(|of| of.runs(house));
    let electrics = house.electrics.iter().flat_map(Electrics::runs);
    heating
        .chain(floor_heating)
        .chain(ventilation)
        .chain(plumbing)
        .chain(electrics)
        .collect()
}

pub(crate) fn check(house: &House) -> Result<(), String> {
    let runs = runs(house);
    let between = runs.iter().enumerate().flat_map(|(number, run)| {
        (runs.iter().skip(number + 1)).filter_map(|other| run.clash_with(other))
    });
    let in_walls = house.walls.iter().flat_map(|wall| {
        let openings = wall.check_openings(&house.roofs).fitting;
        let solid = runs.iter().filter(|run| run.system != System::Cable);
        let faces: Vec<String> = solid.filter_map(|run| run.clash_with_face(wall)).collect();
        let holes: Vec<String> = openings
            .iter()
            .flat_map(|opening| {
                runs.iter()
                    .filter_map(|run| run.clash_with_opening(wall, opening))
            })
            .collect();
        faces.into_iter().chain(holes)
    });
    let in_roofs = runs
        .iter()
        .filter_map(|run| run.clash_with_roof(&house.roofs));
    let clashes: Vec<String> = between.chain(in_walls).chain(in_roofs).collect();
    if clashes.is_empty() {
        Ok(())
    } else {
        Err(clashes.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use crate::house::askersund_error;

    #[test]
    fn impossible_ways_are_refused_with_their_place() {
        for (from, to, problem) in [
            (
                "supply: [(2.981, 10.192, 2.45), (5.25, 10.192, 2.45)]",
                "supply: [(2.981, 10.192, 2.45), (5.25, 10.1, 2.45)]",
                "cuts into the face of a wall",
            ),
            (
                "vent: [(10.29, 6.137, 4.05)]",
                "vent: [(9.6, 5.3, 4.05)]",
                "the Extract duct of Bathroom 1 runs into the vent of the sewage",
            ),
            (
                "outdoor: [(2.981, 10.588, 2.3), (2.52, 10.588, 2.3)]",
                "outdoor: [(2.981, 8.4, 1.5), (2.52, 8.4, 1.5)]",
                "the Outdoor duct runs through a window or door",
            ),
            (
                "through: [(10.363, 11.49), (10.363, 13.0), (10.363, 13.0, 0.3)]",
                "through: [(10.363, 11.49), (10.363, 14.2), (10.363, 14.2, 1.5)]",
                "a cable of Dishwasher runs through a window or door",
            ),
            (
                "supply: [(2.981, 10.192, 2.45), (5.25, 10.192, 2.45)]",
                "supply: [(2.981, 10.192, 2.45), (2.981, 10.192, 3.9), (5.25, 10.192, 3.9), (5.25, 10.192, 2.45)]",
                "the Supply duct runs into the roof",
            ),
        ] {
            let error = askersund_error(from, to);
            assert!(error.contains(problem), "{to}: {error}");
        }
    }
}
