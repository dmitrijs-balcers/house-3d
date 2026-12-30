use crate::installations::equipment::{Equipment, Finish};
use bevy::{mesh::MeshMergeError, prelude::*};

// why: sizes and places of connections are from Komfovent's datasheet DS-26-06 for the Domekt R 350 V, right version
pub(crate) const UNIT_METERS: Vec3 = Vec3::new(0.598, 0.512, 0.495);
pub(crate) const MAIN_RADIUS_METERS: f32 = 0.08;
pub(crate) const SILENCER_LENGTH_METERS: f32 = 0.9;
pub(crate) const DUCT_RADIUS_METERS: f32 = 0.0375;
pub(crate) const DUCT_SPACING_METERS: f32 = 0.1;
pub(crate) const BOX_HEIGHT_METERS: f32 = 0.2;
const BOX_DEPTH_METERS: f32 = 0.24;
const SPIGOT_METERS: f32 = 0.024;
const COLLAR_METERS: f32 = 0.03;

pub(crate) fn spigot(from_left: f32, from_back: f32) -> Vec3 {
    Vec3::new(
        from_left - UNIT_METERS.x / 2.0,
        UNIT_METERS.y + SPIGOT_METERS,
        from_back - UNIT_METERS.z / 2.0,
    )
}

pub(crate) fn unit(spigots: impl IntoIterator<Item = Vec3>) -> Result<Equipment, MeshMergeError> {
    const EXTRA_EXTRACT: [f32; 2] = [0.299, 0.095];
    const EXTRA_EXTRACT_RADIUS_METERS: f32 = 0.0625;
    const DOOR_METERS: f32 = 0.02;
    const SEAM_METERS: f32 = 0.004;
    const LATCH_RADIUS_METERS: f32 = 0.022;
    let Vec3 {
        x: width,
        y: height,
        z: depth,
    } = UNIT_METERS;
    let front = depth / 2.0;
    let mut unit = Equipment::default();
    let body_depth = depth - DOOR_METERS - SEAM_METERS;
    unit.rounded(
        Finish::WhiteShell,
        Vec3::new(0.0, height / 2.0, body_depth / 2.0 - front),
        Vec3::new(width, height, body_depth),
        0.006,
    )?;
    unit.block(
        Finish::BlackPlastic,
        Vec3::new(0.0, height / 2.0, front - DOOR_METERS - SEAM_METERS / 2.0),
        Vec3::new(width - 0.012, height - 0.012, SEAM_METERS * 2.0),
    )?;
    unit.rounded(
        Finish::WhiteShell,
        Vec3::new(0.0, height / 2.0, front - DOOR_METERS / 2.0),
        Vec3::new(width, height, DOOR_METERS),
        0.006,
    )?;
    for share in [0.2, 0.8] {
        let latch = Vec3::new(width / 2.0 - 0.045, height * share, front);
        unit.rod(
            Finish::BlackPlastic,
            [latch, latch + Vec3::Z * 0.008],
            LATCH_RADIUS_METERS,
        )?;
        unit.rounded(
            Finish::BlackPlastic,
            latch + Vec3::Z * 0.012,
            Vec3::new(0.01, LATCH_RADIUS_METERS * 1.8, 0.014),
            0.003,
        )?;
    }
    for end in spigots {
        unit.rod(Finish::Steel, [end.with_y(height), end], MAIN_RADIUS_METERS)?;
    }
    let [from_left, from_back] = EXTRA_EXTRACT;
    let cap = spigot(from_left, from_back);
    unit.rod(
        Finish::BlackPlastic,
        [cap.with_y(height), cap],
        EXTRA_EXTRACT_RADIUS_METERS,
    )?;
    Ok(unit)
}

pub(crate) fn box_width(ports: usize) -> f32 {
    f32::from(u16::try_from(ports).unwrap_or(u16::MAX)) * DUCT_SPACING_METERS + COLLAR_METERS * 2.0
}

// why: ports are on top, so the box stays in the room, where its lid can be opened to clean the ducts
pub(crate) fn distribution_box(ports: usize) -> Result<Equipment, MeshMergeError> {
    let width = box_width(ports);
    let size = Vec3::new(width, BOX_HEIGHT_METERS, BOX_DEPTH_METERS);
    let mut model = Equipment::default();
    model.rounded(Finish::Steel, Vec3::ZERO, size, 0.008)?;
    let lid = Vec3::new(width - 0.05, BOX_HEIGHT_METERS - 0.05, 0.006);
    model.rounded(
        Finish::WhitePlastic,
        Vec3::Z * BOX_DEPTH_METERS / 2.0,
        lid,
        0.003,
    )?;
    let first = (DUCT_SPACING_METERS - width) / 2.0 + COLLAR_METERS;
    let top = Vec3::Y * BOX_HEIGHT_METERS / 2.0;
    for number in (0_u16..).take(ports) {
        let base = top + Vec3::X * (first + f32::from(number) * DUCT_SPACING_METERS);
        model.rod(
            Finish::BlackPlastic,
            [base, base + Vec3::Y * COLLAR_METERS],
            DUCT_RADIUS_METERS + 0.006,
        )?;
    }
    Ok(model)
}

pub(crate) fn wall_grille(face: Vec3, outwards: Vec3) -> Result<Equipment, MeshMergeError> {
    const HALF_SIZE_METERS: f32 = 0.11;
    const DEPTH_METERS: f32 = 0.03;
    const SLATS: u8 = 7;
    let mut grille = Equipment::default();
    let across = outwards.cross(Vec3::Y).abs();
    let box_of = |wide: f32, high: f32, deep: f32| {
        across * wide * 2.0 + Vec3::Y * high * 2.0 + outwards.abs() * deep
    };
    grille.block(
        Finish::AnthraciteShell,
        face + outwards * DEPTH_METERS / 4.0,
        box_of(HALF_SIZE_METERS, HALF_SIZE_METERS, DEPTH_METERS / 2.0),
    )?;
    for slat in 0..SLATS {
        let share = (f32::from(slat) + 0.5) / f32::from(SLATS) * 2.0 - 1.0;
        grille.block(
            Finish::BlackPlastic,
            face + outwards * DEPTH_METERS * 0.6 + Vec3::Y * share * HALF_SIZE_METERS * 0.9,
            box_of(HALF_SIZE_METERS * 0.9, 0.007, DEPTH_METERS * 0.8),
        )?;
    }
    Ok(grille)
}

pub(crate) fn roof_hood(outlet: Vec3) -> Result<Equipment, MeshMergeError> {
    const CAP_RADIUS_METERS: f32 = 0.17;
    let mut hood = Equipment::default();
    let cap = outlet + Vec3::Y * 0.07;
    hood.rod(
        Finish::AnthraciteShell,
        [cap, cap + Vec3::Y * 0.05],
        CAP_RADIUS_METERS,
    )?;
    hood.rod(
        Finish::BlackPlastic,
        [outlet, cap],
        MAIN_RADIUS_METERS * 0.6,
    )?;
    Ok(hood)
}

pub(crate) fn valve(face: Vec3, into_room: Vec3) -> Result<Equipment, MeshMergeError> {
    const RING_RADIUS_METERS: f32 = 0.08;
    const DISC_RADIUS_METERS: f32 = 0.055;
    let mut valve = Equipment::default();
    let ring = face + into_room * 0.012;
    let disc = ring + into_room * 0.014;
    valve.rod(Finish::WhitePlastic, [face, ring], RING_RADIUS_METERS)?;
    valve.rod(Finish::BlackPlastic, [ring, disc], DISC_RADIUS_METERS * 0.6)?;
    valve.rod(
        Finish::WhitePlastic,
        [disc, disc + into_room * 0.01],
        DISC_RADIUS_METERS,
    )?;
    Ok(valve)
}
