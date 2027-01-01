use crate::{
    geometry::{
        outline::Outline,
        placement::{Spot, at_level, check_place},
        polygon::nearest_on_side,
        tube,
    },
    house::{price::Euros, room::CEILING_METERS, wall::Wall},
};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

pub(crate) const PHASE_VOLTS: f32 = 230.0;
const LINE_VOLTS: f32 = 400.0;
const COPPER_METERS_PER_OHM_SQUARE_MILLIMETER: f32 = 56.0;
// why: IEC 60364-5-52 recommends these limits from the meter to the farthest device
const LIGHTING_DROP_PERCENT: f32 = 3.0;
const OTHER_DROP_PERCENT: f32 = 5.0;
const THINNEST_SOCKET_CABLE_SQUARE_MILLIMETERS: f32 = 2.5;
const FARTHEST_FROM_WALL_METERS: f32 = 0.3;
const CABLE_LEVEL_METERS: f32 = CEILING_METERS + 0.01;
// why: circuits of different kinds run at their own level, so they do not hide each other
const LEVEL_STEP_METERS: f32 = 0.015;
const SAME_PLACE_METERS: f32 = 0.001;
const CABLE_FROM_FACE_METERS: f32 = 0.012;

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Device {
    pub(crate) name: String,
    pub(crate) shape: Shape,
    // why: the most it takes, or an allowance for what is plugged into a socket
    #[serde(default)]
    pub(crate) watts: f32,
    // why: the part of its watts that counts while the whole house uses the most
    #[serde(default = "whole")]
    peak_share: f32,
    // why: negative for a device that produces electricity
    #[serde(default)]
    pub(crate) kilowatt_hours_per_year: f32,
    pub(crate) price: Option<Euros>,
}

impl Device {
    pub(crate) fn check(&self) -> Result<(), String> {
        let is_possible = self.watts.is_finite()
            && self.watts >= 0.0
            && (0.0..=1.0).contains(&self.peak_share)
            && self.kilowatt_hours_per_year.is_finite();
        if is_possible {
            Ok(())
        } else {
            Err(format!("{} has impossible numbers", self.name))
        }
    }
}

fn whole() -> f32 {
    1.0
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Shape {
    Socket,
    DoubleSocket,
    Switch,
    CeilingLight,
    WallLight,
    SmokeAlarm,
    // why: the end of a cable that is wired straight into an appliance
    Connection,
    Wallbox,
    // why: something the fixtures of the house already draw, such as a pendant lamp
    Concealed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mount {
    Wall,
    Ceiling,
}

impl Shape {
    fn mount(self) -> Mount {
        match self {
            Self::CeilingLight | Self::SmokeAlarm | Self::Concealed => Mount::Ceiling,
            Self::Socket
            | Self::DoubleSocket
            | Self::Switch
            | Self::WallLight
            | Self::Connection
            | Self::Wallbox => Mount::Wall,
        }
    }

    fn usual_height(self) -> f32 {
        match self {
            Self::Socket | Self::DoubleSocket | Self::Connection => 0.3,
            Self::Switch => 1.05,
            Self::Wallbox => 1.2,
            Self::WallLight => 2.0,
            Self::CeilingLight | Self::SmokeAlarm | Self::Concealed => CEILING_METERS,
        }
    }

    fn is_socket(self) -> bool {
        matches!(self, Self::Socket | Self::DoubleSocket)
    }

    pub(crate) fn is_light(self) -> bool {
        matches!(self, Self::CeilingLight | Self::WallLight | Self::Concealed)
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Phase {
    L1,
    L2,
    L3,
    All,
}

impl Phase {
    pub(crate) const SINGLE: [Self; 3] = [Self::L1, Self::L2, Self::L3];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::All => "L1–L3",
        }
    }

    fn share_on(self, phase: Self) -> f32 {
        if self == Self::All {
            1.0 / 3.0
        } else if self == phase {
            1.0
        } else {
            0.0
        }
    }
}

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum LeakProtection {
    // why: one 30 mA device per circuit, so a fault does not darken the rest of the house
    #[default]
    Own,
    MainOnly,
}

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum Stage {
    #[default]
    Now,
    // why: the board keeps room for it, but it is in no price and no usage of today
    Later,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Lighting,
    Sockets,
    Appliance,
    Later,
}

impl Kind {
    pub(crate) const ALL: [Self; 4] = [Self::Lighting, Self::Sockets, Self::Appliance, Self::Later];

    // why: from the Okabe-Ito palette, which stays distinct for color-blind people
    pub(crate) fn color(self) -> Color {
        match self {
            Self::Lighting => Color::srgb_u8(230, 159, 0),
            Self::Sockets => Color::srgb_u8(0, 114, 178),
            Self::Appliance => Color::srgb_u8(213, 94, 0),
            Self::Later => Color::srgb_u8(204, 121, 167),
        }
    }

    pub(crate) fn lane(self) -> f32 {
        match self {
            Self::Lighting => 0.0,
            Self::Sockets => 1.0,
            Self::Appliance => 2.0,
            Self::Later => 3.0,
        }
    }

    fn level(self) -> f32 {
        CABLE_LEVEL_METERS + self.lane() * LEVEL_STEP_METERS
    }
}

#[derive(Deserialize, Debug)]
#[serde(rename = "Circuit", deny_unknown_fields)]
pub(crate) struct CircuitEntry {
    name: String,
    phase: Phase,
    breaker: u8,
    #[serde(default)]
    leak_protection: LeakProtection,
    #[serde(default)]
    stage: Stage,
    points: Vec<PointEntry>,
}

#[derive(Deserialize, Debug)]
#[serde(rename = "Point", deny_unknown_fields)]
struct PointEntry {
    device: String,
    at: Vec2,
    height: Option<f32>,
    // why: corners of the cable to this point, for rooms without a ceiling to hide it
    #[serde(default)]
    through: Vec<Corner>,
    // why: corners of the cord from the wall into the appliance
    #[serde(default)]
    cord: Vec<Spot>,
}

// why: x and y on the plan, and a height that is the usual level of the circuit when left out
#[derive(Deserialize, Debug, Clone, Copy)]
struct Corner(f32, f32, #[serde(default)] Option<f32>);

impl Corner {
    fn place(self, level: f32) -> Vec3 {
        let Self(x, y, height) = self;
        Vec3::new(x, height.unwrap_or(level), y)
    }
}

#[derive(Debug)]
pub(crate) struct Point {
    pub(crate) device: Device,
    pub(crate) place: Vec3,
    pub(crate) facing: Vec3,
    // why: the cable to this point, from the point before it or from the board
    pub(crate) run: Vec<Vec3>,
    pub(crate) cord: Vec<Vec3>,
}

impl Point {
    pub(crate) fn is_on_ceiling(&self) -> bool {
        self.facing == Vec3::NEG_Y
    }

    fn cable_end(&self) -> Vec3 {
        self.place + self.facing * CABLE_FROM_FACE_METERS
    }

    fn is_free_socket(&self) -> bool {
        self.device.shape.is_socket() && self.cord.is_empty()
    }

    // why: sockets and lamps without a cord feed no appliance that the house file draws
    pub(crate) fn appliance_end(&self) -> Option<Vec3> {
        let lamp = (self.device.shape == Shape::Concealed).then_some(self.place);
        self.cord.last().copied().or(lamp)
    }

    pub(crate) fn transform(&self) -> Transform {
        facing_transform(self.place, self.facing)
    }
}

pub(crate) fn facing_transform(place: Vec3, facing: Vec3) -> Transform {
    let turn = if facing == Vec3::NEG_Y {
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
    } else {
        Quat::from_rotation_y(facing.x.atan2(facing.z))
    };
    Transform::from_translation(place).with_rotation(turn)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cable {
    cores: u8,
    square_millimeters: f32,
}

impl Cable {
    pub(crate) fn name(self) -> String {
        format!("{}x{}", self.cores, self.square_millimeters)
    }
}

struct CableSize {
    square_millimeters: f32,
    single_phase_amperes: f32,
    three_phase_amperes: f32,
}

// why: copper with PVC in insulated walls, method A2 of DIN VDE 0298-4 at 30 °C, which takes over HD 60364-5-52. The thinnest is held at 13 A, as the table asks for in walls that cool badly
const CABLE_SIZES: [CableSize; 6] = [
    cable_size(1.5, 13.0, 13.0),
    cable_size(2.5, 18.5, 17.5),
    cable_size(4.0, 25.0, 23.0),
    cable_size(6.0, 32.0, 29.0),
    cable_size(10.0, 43.0, 39.0),
    cable_size(16.0, 57.0, 52.0),
];

const fn cable_size(square_millimeters: f32, single: f32, three: f32) -> CableSize {
    CableSize {
        square_millimeters,
        single_phase_amperes: single,
        three_phase_amperes: three,
    }
}

#[derive(Debug)]
pub(crate) struct Circuit {
    pub(crate) name: String,
    pub(crate) phase: Phase,
    pub(crate) breaker_amperes: f32,
    pub(crate) leak_protection: LeakProtection,
    pub(crate) stage: Stage,
    pub(crate) points: Vec<Point>,
}

impl CircuitEntry {
    pub(crate) fn resolve(
        self,
        devices: &HashMap<String, Device>,
        walls: &[Wall],
        board: Vec3,
    ) -> Result<Circuit, String> {
        let mut circuit = Circuit {
            name: self.name,
            phase: self.phase,
            breaker_amperes: f32::from(self.breaker),
            leak_protection: self.leak_protection,
            stage: self.stage,
            points: Vec::new(),
        };
        if self.points.is_empty() {
            return Err(format!("circuit {} has no points", circuit.name));
        }
        let mut corners = Vec::new();
        for entry in self.points {
            let device = devices.get(&entry.device).ok_or_else(|| {
                format!(
                    "circuit {} has unknown device \"{}\"",
                    circuit.name, entry.device
                )
            })?;
            let height = entry.height.unwrap_or(device.shape.usual_height());
            check_place(entry.at.extend(height))?;
            (entry.through.iter())
                .try_for_each(|corner| check_place(corner.place(height).xzy()))?;
            let (at, facing) = match device.shape.mount() {
                Mount::Ceiling => (entry.at, Vec3::NEG_Y),
                Mount::Wall => on_wall(entry.at, walls).ok_or_else(|| {
                    format!(
                        "{} of {} at {} is not at a wall",
                        device.name, circuit.name, entry.at
                    )
                })?,
            };
            let mut point = Point {
                device: device.clone(),
                place: at_level(at, height),
                facing,
                run: Vec::new(),
                cord: Vec::new(),
            };
            if !entry.cord.is_empty() {
                point.cord.push(point.cable_end());
                point.cord.extend(entry.cord.iter().map(|corner| corner.0));
            }
            circuit.points.push(point);
            corners.push(entry.through);
        }
        let level = circuit.kind().level();
        let mut start = board;
        for (point, through) in circuit.points.iter_mut().zip(&corners) {
            point.run = run(start, point, through, level);
            start = point.cable_end();
        }
        Ok(circuit)
    }
}

pub(crate) fn on_wall(at: Vec2, walls: &[Wall]) -> Option<(Vec2, Vec3)> {
    let faces = walls.iter().flat_map(|wall| {
        let [a, b, c, d] = wall.footprint();
        [(a, b, d), (d, c, a)]
    });
    let nearest = faces
        .map(|(from, to, behind)| {
            let outwards = (from - behind).normalize_or_zero();
            let place = nearest_on_side(from, to, at);
            (place, at_level(outwards, 0.0))
        })
        .min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)))?;
    (nearest.0.distance(at) < FARTHEST_FROM_WALL_METERS).then_some(nearest)
}

fn run(start: Vec3, point: &Point, through: &[Corner], level: f32) -> Vec<Vec3> {
    let end = point.cable_end();
    let mut path = vec![start];
    let (from, level) = if let [first, .., last] | [first @ last] = through {
        path.push(start.with_y(first.place(level).y));
        path.extend(through.iter().map(|corner| corner.place(level)));
        let last = last.place(level);
        (last, last.y)
    } else {
        let level = level.max(start.y.min(end.y));
        path.push(start.with_y(level));
        (start, level)
    };
    // why: the last stretch then follows the wall of the point
    let turn = if point.facing.z.abs() > point.facing.x.abs() {
        Vec3::new(from.x, level, end.z)
    } else {
        Vec3::new(end.x, level, from.z)
    };
    path.extend([turn, end.with_y(level), end]);
    path.dedup_by(|a, b| a.distance(*b) < SAME_PLACE_METERS);
    path
}

pub(crate) fn cords(points: &[Point]) -> impl Iterator<Item = &Vec<Vec3>> {
    let cords = points.iter().map(|point| &point.cord);
    cords.filter(|cord| !cord.is_empty())
}

pub(crate) fn cable_length(points: &[Point]) -> f32 {
    points.iter().map(|point| tube::length(&point.run)).sum()
}

impl Circuit {
    pub(crate) fn has(&self, wanted: fn(Shape) -> bool) -> bool {
        self.points.iter().any(|point| wanted(point.device.shape))
    }

    pub(crate) fn kind(&self) -> Kind {
        if self.stage == Stage::Later {
            Kind::Later
        } else if self.points.iter().any(Point::is_free_socket) {
            Kind::Sockets
        } else if self.has(Shape::is_light) {
            Kind::Lighting
        } else {
            Kind::Appliance
        }
    }

    pub(crate) fn length(&self) -> f32 {
        cable_length(&self.points)
    }

    pub(crate) fn peak_watts(&self) -> f32 {
        let watts = |point: &Point| point.device.watts * point.device.peak_share;
        self.points.iter().map(watts).sum()
    }

    pub(crate) fn peak_amperes_on(&self, phase: Phase) -> f32 {
        self.peak_watts() * self.phase.share_on(phase) / PHASE_VOLTS
    }

    pub(crate) fn kilowatt_hours_per_year(&self) -> f32 {
        let hours = |point: &Point| point.device.kilowatt_hours_per_year;
        self.points.iter().map(hours).sum()
    }

    fn breaker_watts(&self) -> f32 {
        let phases = if self.phase == Phase::All { 3.0 } else { 1.0 };
        self.breaker_amperes * PHASE_VOLTS * phases
    }

    pub(crate) fn is_overloaded(&self) -> bool {
        let watts = self.points.iter().map(|point| point.device.watts);
        watts.fold(self.peak_watts(), f32::max) > self.breaker_watts()
    }

    pub(crate) fn lacks_leak_protection(&self) -> bool {
        self.leak_protection == LeakProtection::MainOnly
            && (self.has(Shape::is_socket) || self.has(Shape::is_light))
    }

    fn drop_percent(&self, square_millimeters: f32) -> f32 {
        let watt_meters = if self.has(Shape::is_socket) {
            // why: anything may be plugged into the farthest socket
            self.breaker_watts() * self.length()
        } else {
            let mut meters = 0.0;
            let loads = self.points.iter().map(|point| {
                meters += tube::length(&point.run);
                point.device.watts * meters
            });
            loads.sum()
        };
        let (ways, volts) = match self.phase {
            Phase::All => (1.0, LINE_VOLTS),
            Phase::L1 | Phase::L2 | Phase::L3 => (2.0, PHASE_VOLTS),
        };
        let conductance = COPPER_METERS_PER_OHM_SQUARE_MILLIMETER * square_millimeters;
        100.0 * ways * watt_meters / (conductance * volts * volts)
    }

    pub(crate) fn voltage_drop_percent(&self) -> Option<f32> {
        let cable = self.cable()?;
        Some(self.drop_percent(cable.square_millimeters))
    }

    pub(crate) fn cable_name(&self) -> String {
        self.cable()
            .map_or_else(|| "no cable".to_owned(), Cable::name)
    }

    // why: the thinnest one that its breaker protects and that keeps the voltage up
    pub(crate) fn cable(&self) -> Option<Cable> {
        let thinnest = if self.has(Shape::is_socket) {
            THINNEST_SOCKET_CABLE_SQUARE_MILLIMETERS
        } else {
            0.0
        };
        let most_drop = if self.has(Shape::is_light) {
            LIGHTING_DROP_PERCENT
        } else {
            OTHER_DROP_PERCENT
        };
        let is_three_phase = self.phase == Phase::All;
        let size = CABLE_SIZES.iter().find(|size| {
            let amperes = if is_three_phase {
                size.three_phase_amperes
            } else {
                size.single_phase_amperes
            };
            size.square_millimeters >= thinnest
                && amperes >= self.breaker_amperes
                && self.drop_percent(size.square_millimeters) <= most_drop
        })?;
        Some(Cable {
            cores: if is_three_phase { 5 } else { 3 },
            square_millimeters: size.square_millimeters,
        })
    }
}

// why: sockets and switches are not allowed closer than this to a bath or shower, up to 2.25 m high
pub(crate) fn is_too_close_to_water(point: &Point, wet_places: &[Outline]) -> bool {
    const ZONE_METERS: f32 = 0.6;
    const ZONE_HEIGHT_METERS: f32 = 2.25;
    let shape = point.device.shape;
    let is_forbidden = shape.is_socket() || shape == Shape::Switch;
    let at = point.place.xz();
    // why: from just in front of the wall, so a bath behind the wall does not count
    let in_front = at + point.facing.xz() * 0.01;
    is_forbidden
        && point.place.y < ZONE_HEIGHT_METERS
        && wet_places.iter().any(|place| {
            let is_ahead = place
                .points()
                .iter()
                .any(|corner| (corner - in_front).dot(point.facing.xz()) > 0.0);
            is_ahead && place.distance_to(at) < ZONE_METERS
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circuit(shape: Shape, watts: f32, phase: Phase, breaker: f32, meters: f32) -> Circuit {
        let device = Device {
            name: "Device".into(),
            shape,
            watts,
            peak_share: 1.0,
            kilowatt_hours_per_year: 0.0,
            price: None,
        };
        Circuit {
            name: "Circuit".into(),
            phase,
            breaker_amperes: breaker,
            leak_protection: LeakProtection::Own,
            stage: Stage::Now,
            points: vec![Point {
                device,
                place: Vec3::X * meters,
                facing: Vec3::Z,
                run: vec![Vec3::ZERO, Vec3::X * meters],
                cord: Vec::new(),
            }],
        }
    }

    #[test]
    fn cable_grows_with_the_breaker_and_the_phases() {
        for (shape, phase, breaker, cable) in [
            (Shape::CeilingLight, Phase::L1, 10.0, "3x1.5"),
            (Shape::Socket, Phase::L1, 10.0, "3x2.5"),
            (Shape::Connection, Phase::L1, 16.0, "3x2.5"),
            (Shape::Connection, Phase::L1, 20.0, "3x4"),
            (Shape::Connection, Phase::All, 16.0, "5x2.5"),
            (Shape::Connection, Phase::All, 32.0, "5x10"),
        ] {
            let found = circuit(shape, 100.0, phase, breaker, 5.0).cable().unwrap();
            assert_eq!(found.name(), cable, "{shape:?} {phase:?} {breaker}");
        }
        let too_strong = circuit(Shape::Connection, 100.0, Phase::All, 63.0, 5.0);
        assert_eq!(too_strong.cable(), None);
    }

    #[test]
    fn long_cable_gets_thicker_to_keep_the_voltage() {
        let name = |meters| {
            let circuit = circuit(Shape::Socket, 200.0, Phase::L1, 16.0, meters);
            circuit.cable().unwrap().name()
        };
        assert_eq!(name(45.0), "3x2.5");
        assert_eq!(name(60.0), "3x4");
    }

    #[test]
    fn voltage_drop_follows_the_textbook_formulas() {
        let single = circuit(Shape::Connection, 3680.0, Phase::L1, 16.0, 30.0);
        let volts = 2.0 * 16.0 * 30.0 / (56.0 * 2.5);
        assert!((single.voltage_drop_percent().unwrap() - volts / 2.3).abs() < 0.01);
        let watts = 3.0_f32.sqrt() * 400.0 * 16.0;
        let three = circuit(Shape::Connection, watts, Phase::All, 16.0, 30.0);
        let volts = 3.0_f32.sqrt() * 16.0 * 30.0 / (56.0 * 2.5);
        assert!((three.drop_percent(2.5) - volts / 4.0).abs() < 0.01);
    }

    #[test]
    fn one_strong_device_overloads_a_circuit() {
        let is_overloaded =
            |watts| circuit(Shape::Connection, watts, Phase::L1, 16.0, 5.0).is_overloaded();
        assert!(!is_overloaded(3600.0));
        assert!(is_overloaded(3700.0));
    }

    #[test]
    fn sockets_keep_away_from_a_bath_in_their_room() {
        let bath = [Outline::new(vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(1.7, 0.0),
            Vec2::new(1.7, 0.7),
            Vec2::new(0.0, 0.7),
        ])];
        let is_too_close = |shape, x, y: f32, facing| {
            let mut circuit = circuit(shape, 0.0, Phase::L1, 16.0, x);
            let point = circuit.points.first_mut().unwrap();
            point.place.z = y;
            point.facing = facing;
            is_too_close_to_water(point, &bath)
        };
        assert!(is_too_close(Shape::Socket, 2.2, 0.0, Vec3::Z));
        assert!(!is_too_close(Shape::Socket, 2.4, 0.0, Vec3::Z));
        assert!(!is_too_close(Shape::WallLight, 2.2, 0.0, Vec3::Z));
        let behind_the_wall = is_too_close(Shape::Socket, 1.0, -0.15, Vec3::NEG_Z);
        assert!(!behind_the_wall);
    }

    #[test]
    fn sockets_and_lights_need_their_own_leak_protection() {
        for (shape, is_needed) in [
            (Shape::DoubleSocket, true),
            (Shape::CeilingLight, true),
            (Shape::Connection, false),
        ] {
            let mut circuit = circuit(shape, 0.0, Phase::L1, 10.0, 5.0);
            assert!(!circuit.lacks_leak_protection());
            circuit.leak_protection = LeakProtection::MainOnly;
            assert_eq!(circuit.lacks_leak_protection(), is_needed, "{shape:?}");
        }
    }
}
