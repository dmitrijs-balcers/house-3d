use crate::installations::equipment::{Equipment, Finish};
use bevy::{mesh::MeshMergeError, prelude::*};
use serde::Deserialize;
use std::f32::consts::TAU;

// why: sizes and places of connections are from the drawings in Panasonic's K generation manual, page 31
pub(crate) const INDOOR_METERS: Vec3 = Vec3::new(0.599, 1.642, 0.602);
const OUTDOOR_WIDTH_METERS: f32 = 0.9;
const OUTDOOR_DEPTH_METERS: f32 = 0.32;
pub(crate) const STAND_METERS: f32 = 0.2;

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum OutdoorFans {
    One,
    #[default]
    Two,
}

impl OutdoorFans {
    // why: the unit with one fan is 25 mm narrower in reality, which is too little to draw it apart
    pub(crate) fn unit_size(self) -> Vec3 {
        let height = match self {
            Self::One => 0.795,
            Self::Two => 1.34,
        };
        Vec3::new(OUTDOOR_WIDTH_METERS, height, OUTDOOR_DEPTH_METERS)
    }

    fn heights(self) -> &'static [f32] {
        match self {
            Self::One => &[0.397],
            Self::Two => &[0.369, 0.972],
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Connection {
    from_left: f32,
    from_back: f32,
    above_top: f32,
    radius: f32,
}

impl Connection {
    pub(crate) const HEATING_SUPPLY: Self = Self::new(0.075, 0.063, 0.068, 0.021);
    pub(crate) const HEATING_RETURN: Self = Self::new(0.149, 0.063, 0.118, 0.021);
    pub(crate) const GAS: Self = Self::new(0.215, 0.063, 0.068, 0.009);
    pub(crate) const LIQUID: Self = Self::new(0.275, 0.063, 0.062, 0.006);
    pub(crate) const COLD_WATER: Self = Self::new(0.49, 0.059, 0.115, 0.013);
    pub(crate) const HOT_WATER: Self = Self::new(0.54, 0.059, 0.07, 0.013);
    const ALL: [Self; 6] = [
        Self::HEATING_SUPPLY,
        Self::HEATING_RETURN,
        Self::GAS,
        Self::LIQUID,
        Self::COLD_WATER,
        Self::HOT_WATER,
    ];

    const fn new(from_left: f32, from_back: f32, above_top: f32, radius: f32) -> Self {
        Self {
            from_left,
            from_back,
            above_top,
            radius,
        }
    }

    pub(crate) fn end(self) -> Vec3 {
        Vec3::new(
            self.from_left - INDOOR_METERS.x / 2.0,
            INDOOR_METERS.y + self.above_top,
            self.from_back - INDOOR_METERS.z / 2.0,
        )
    }
}

const VALVE_LENGTH_METERS: f32 = 0.06;
pub(crate) const GAS_VALVE: Vec3 = Vec3::new(
    OUTDOOR_WIDTH_METERS / 2.0 + VALVE_LENGTH_METERS,
    0.24,
    -0.03,
);
pub(crate) const LIQUID_VALVE: Vec3 = Vec3::new(
    OUTDOOR_WIDTH_METERS / 2.0 + VALVE_LENGTH_METERS,
    0.32,
    -0.03,
);

pub(crate) fn indoor_unit() -> Result<Equipment, MeshMergeError> {
    const FOOT_METERS: f32 = 0.02;
    const BAND_WIDTH_METERS: f32 = 0.484;
    const GLASS_METERS: [f32; 2] = [1.297, 1.363];
    const KEYS_METERS: [f32; 2] = [1.243, 1.295];
    let Vec3 {
        x: width,
        y: height,
        z: depth,
    } = INDOOR_METERS;
    let front = depth / 2.0;
    let mut unit = Equipment::default();
    unit.rounded(
        Finish::WhiteShell,
        Vec3::Y * f32::midpoint(FOOT_METERS, height),
        Vec3::new(width, height - FOOT_METERS, depth),
        0.008,
    )?;
    unit.block(
        Finish::BlackPlastic,
        Vec3::Y * FOOT_METERS / 2.0,
        Vec3::new(width - 0.04, FOOT_METERS, depth - 0.04),
    )?;

    let mut on_front = |finish, middle: Vec2, size: Vec2, rise: f32| {
        unit.block(finish, middle.extend(front), size.extend(rise * 2.0))
    };
    let band = |[bottom, top]: [f32; 2]| {
        (
            Vec2::new(0.0, f32::midpoint(bottom, top)),
            Vec2::new(BAND_WIDTH_METERS, top - bottom),
        )
    };
    let (glass_middle, glass_size) = band(GLASS_METERS);
    on_front(Finish::BlackGlass, glass_middle, glass_size, 0.002)?;
    let (keys_middle, keys_size) = band(KEYS_METERS);
    on_front(Finish::BlackPlastic, keys_middle, keys_size + 0.003, 0.0008)?;
    for part in [-1.0, 0.0, 1.0] {
        let third = Vec2::new(BAND_WIDTH_METERS / 3.0, 0.0);
        let button = Vec2::new(third.x - 0.002, keys_size.y);
        on_front(
            Finish::WhitePlastic,
            keys_middle + third * part,
            button,
            0.002,
        )?;
    }
    for (place, size) in [
        (Vec2::new(0.0, 0.004), Vec2::new(0.016, 0.022)),
        (Vec2::new(-0.045, 0.012), Vec2::new(0.03, 0.002)),
        (Vec2::new(-0.045, 0.002), Vec2::new(0.022, 0.002)),
        (Vec2::new(0.045, 0.012), Vec2::new(0.03, 0.002)),
        (Vec2::new(0.045, 0.002), Vec2::new(0.022, 0.002)),
        (Vec2::new(0.0, -0.02), Vec2::new(0.09, 0.0015)),
    ] {
        on_front(Finish::Display, glass_middle + place, size, 0.0025)?;
    }
    for seam in [KEYS_METERS[0] - 0.012, GLASS_METERS[1] + 0.012] {
        let line = Vec2::new(width - 0.018, 0.002);
        on_front(Finish::BlackPlastic, Vec2::Y * seam, line, 0.0005)?;
    }

    for connection in Connection::ALL {
        let end = connection.end();
        let base = end.with_y(height);
        let radius = connection.radius;
        let finish = if radius < Connection::COLD_WATER.radius {
            Finish::Copper
        } else {
            Finish::Brass
        };
        unit.rod(
            Finish::BlackPlastic,
            [base, base + Vec3::Y * 0.004],
            radius * 1.7,
        )?;
        unit.rod(finish, [base, end], radius)?;
        unit.hex_nut(
            Finish::Brass,
            [end - Vec3::Y * 0.022, end],
            radius * 1.45 + 0.002,
        )?;
    }
    Ok(unit)
}

pub(crate) fn outdoor_unit(fans: OutdoorFans) -> Result<Equipment, MeshMergeError> {
    const FOOT_METERS: f32 = 0.04;
    const BACK_DEPTH_METERS: f32 = 0.2;
    const FAN_OPENING_METERS: Vec2 = Vec2::new(0.576, 0.563);
    const OPENING_LEFT_METERS: f32 = -0.426;
    let Vec3 {
        x: width,
        y: height,
        z: depth,
    } = fans.unit_size();
    let [left, right, front, back] = [-width / 2.0, width / 2.0, depth / 2.0, -depth / 2.0];
    let recess = back + BACK_DEPTH_METERS;
    let mut unit = Equipment::default();

    unit.block(
        Finish::AnthraciteShell,
        Vec3::new(
            0.0,
            f32::midpoint(FOOT_METERS, height),
            f32::midpoint(back, recess),
        ),
        Vec3::new(width, height - FOOT_METERS, BACK_DEPTH_METERS),
    )?;
    let mut front_piece = |x: [f32; 2], y: [f32; 2]| {
        let from = Vec3::new(x[0], y[0], recess);
        let to = Vec3::new(x[1], y[1], front);
        unit.block(Finish::AnthraciteShell, from.midpoint(to), to - from)
    };
    let opening_right = OPENING_LEFT_METERS + FAN_OPENING_METERS.x;
    let half_opening = FAN_OPENING_METERS.y / 2.0;
    front_piece([left, OPENING_LEFT_METERS], [FOOT_METERS, height])?;
    front_piece([opening_right, right], [FOOT_METERS, height])?;
    let across = [OPENING_LEFT_METERS, opening_right];
    let mut below = FOOT_METERS;
    for fan in fans.heights() {
        front_piece(across, [below, fan - half_opening])?;
        below = fan + half_opening;
    }
    front_piece(across, [below, height])?;
    unit.rounded(
        Finish::AnthraciteShell,
        Vec3::Y * height,
        Vec3::new(width + 0.008, 0.024, depth + 0.008),
        0.006,
    )?;

    for &fan in fans.heights() {
        let middle = Vec3::new(
            f32::midpoint(OPENING_LEFT_METERS, opening_right),
            fan,
            recess,
        );
        add_fan(&mut unit, middle, FAN_OPENING_METERS, front - recess)?;
    }
    add_service_panel(&mut unit, [right, height, front])?;
    add_coil(&mut unit, [left, height, back])?;

    for x in [-0.3, 0.3] {
        unit.block(
            Finish::BlackPlastic,
            Vec3::new(x, FOOT_METERS / 2.0, 0.0),
            Vec3::new(0.09, FOOT_METERS, depth + 0.05),
        )?;
        unit.block(
            Finish::Concrete,
            Vec3::new(x, -STAND_METERS / 2.0, 0.0),
            Vec3::new(0.16, STAND_METERS, depth + 0.16),
        )?;
    }
    Ok(unit)
}

fn add_fan(
    unit: &mut Equipment,
    middle: Vec3,
    opening: Vec2,
    depth: f32,
) -> Result<(), MeshMergeError> {
    const BLADES: u8 = 3;
    const RADIUS_METERS: f32 = 0.255;
    const HUB_METERS: f32 = 0.055;
    const PITCH_RADIANS: f32 = 0.42;
    const BAR_METERS: f32 = 0.003;
    const LEVEL_BARS: u8 = 27;
    const UPRIGHT_BARS: u8 = 13;
    unit.block(Finish::BlackPlastic, middle, opening.extend(0.004))?;
    let ring = Torus {
        minor_radius: 0.014,
        major_radius: RADIUS_METERS + 0.012,
    };
    unit.add(
        Finish::FanPlastic,
        Mesh::from(ring)
            .rotated_by(Quat::from_rotation_x(TAU / 4.0))
            .translated_by(middle + Vec3::Z * depth * 0.6),
    )?;
    unit.rod(
        Finish::FanPlastic,
        [middle, middle + Vec3::Z * depth * 0.75],
        HUB_METERS,
    )?;
    for blade in 0..BLADES {
        let turn = Quat::from_rotation_z(TAU * f32::from(blade) / f32::from(BLADES));
        let length = RADIUS_METERS - HUB_METERS;
        let mesh = blade_mesh(length)
            .rotated_by(Quat::from_rotation_y(PITCH_RADIANS))
            .translated_by(Vec3::Y * HUB_METERS * 0.8)
            .rotated_by(turn)
            .translated_by(middle + Vec3::Z * depth * 0.45);
        unit.add(Finish::FanPlastic, mesh)?;
    }
    let grille = middle + Vec3::Z * (depth - BAR_METERS);
    let spread =
        |bar: u8, count: u8, size: f32| size * (f32::from(bar) / f32::from(count - 1) - 0.5);
    for bar in 0..LEVEL_BARS {
        unit.block(
            Finish::BlackPlastic,
            grille + Vec3::Y * spread(bar, LEVEL_BARS, opening.y),
            Vec3::new(opening.x, BAR_METERS, BAR_METERS),
        )?;
    }
    for bar in 0..UPRIGHT_BARS {
        unit.block(
            Finish::BlackPlastic,
            grille + Vec3::X * spread(bar, UPRIGHT_BARS, opening.x),
            Vec3::new(BAR_METERS, opening.y, BAR_METERS),
        )?;
    }
    Ok(())
}

fn blade_mesh(length: f32) -> Mesh {
    const THICKNESS_METERS: f32 = 0.006;
    let shape = ConvexPolygon::new([
        Vec2::new(-0.03, 0.0),
        Vec2::new(0.03, 0.0),
        Vec2::new(0.105, length * 0.55),
        Vec2::new(0.115, length * 0.88),
        Vec2::new(0.02, length),
        Vec2::new(-0.075, length * 0.93),
        Vec2::new(-0.07, length * 0.5),
    ]);
    match shape {
        Ok(shape) => Extrusion::new(shape, THICKNESS_METERS).into(),
        Err(_) => Cuboid::new(0.12, length, THICKNESS_METERS)
            .mesh()
            .build()
            .translated_by(Vec3::Y * length / 2.0),
    }
}

fn add_service_panel(
    unit: &mut Equipment,
    [right, top, front]: [f32; 3],
) -> Result<(), MeshMergeError> {
    const RIB_HEIGHTS_METERS: [f32; 13] = [
        1.246, 1.092, 1.018, 0.941, 0.864, 0.787, 0.71, 0.556, 0.482, 0.405, 0.328, 0.251, 0.174,
    ];
    const RIB_METERS: [f32; 2] = [0.19, 0.42];
    const HANDLE: Vec2 = Vec2::new(0.343, 0.633);
    let [from, to] = RIB_METERS;
    for height in RIB_HEIGHTS_METERS.into_iter().filter(|rib| *rib < top) {
        unit.rounded(
            Finish::AnthraciteShell,
            Vec3::new(f32::midpoint(from, to), height, front),
            Vec3::new(to - from, 0.012, 0.01),
            0.004,
        )?;
    }
    unit.rounded(
        Finish::AnthraciteShell,
        HANDLE.extend(front),
        Vec3::new(0.115, 0.056, 0.012),
        0.005,
    )?;
    unit.block(
        Finish::BlackPlastic,
        HANDLE.extend(front + 0.004),
        Vec3::new(0.095, 0.036, 0.006),
    )?;
    unit.block(
        Finish::BlackPlastic,
        Vec3::new(right, 0.28, GAS_VALVE.z),
        Vec3::new(0.006, 0.24, 0.13),
    )?;
    for (end, radius) in [(GAS_VALVE, 0.013), (LIQUID_VALVE, 0.01)] {
        let base = end.with_x(right);
        unit.rod(Finish::Brass, [base, end], radius)?;
        unit.hex_nut(Finish::Brass, [end - Vec3::X * 0.02, end], radius * 1.5)?;
        let cap = base.midpoint(end);
        unit.hex_nut(Finish::Brass, [cap, cap + Vec3::Z * 0.035], radius)?;
    }
    Ok(())
}

fn add_coil(unit: &mut Equipment, [left, top, back]: [f32; 3]) -> Result<(), MeshMergeError> {
    const FINS: u8 = 60;
    const FINS_RIGHT_METERS: f32 = 0.24;
    const BOTTOM_METERS: f32 = 0.1;
    const BELOW_TOP_METERS: f32 = 0.06;
    const GUARDS: u8 = 9;
    let coil_top = top - BELOW_TOP_METERS;
    let height = coil_top - BOTTOM_METERS;
    let middle = f32::midpoint(BOTTOM_METERS, coil_top);
    let first = left + 0.03;
    unit.block(
        Finish::BlackPlastic,
        Vec3::new(f32::midpoint(first, FINS_RIGHT_METERS), middle, back),
        Vec3::new(FINS_RIGHT_METERS - first, height, 0.004),
    )?;
    for fin in 0..FINS {
        let share = f32::from(fin) / f32::from(FINS - 1);
        unit.block(
            Finish::CoilFins,
            Vec3::new(first.lerp(FINS_RIGHT_METERS, share), middle, back - 0.003),
            Vec3::new(0.004, height, 0.008),
        )?;
    }
    for guard in 0..GUARDS {
        let share = f32::from(guard) / f32::from(GUARDS - 1);
        unit.block(
            Finish::BlackPlastic,
            Vec3::new(
                f32::midpoint(first, FINS_RIGHT_METERS),
                BOTTOM_METERS.lerp(coil_top, share),
                back - 0.01,
            ),
            Vec3::new(FINS_RIGHT_METERS - first, 0.004, 0.004),
        )?;
    }
    Ok(())
}
