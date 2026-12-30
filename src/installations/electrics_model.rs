use crate::installations::{
    circuit::Shape,
    equipment::{Equipment, Finish},
};
use bevy::{mesh::MeshMergeError, prelude::*};

const FRAME_METERS: f32 = 0.081;
const FRAME_DEPTH_METERS: f32 = 0.01;
const MODULE_WIDTH_METERS: f32 = 0.0175;
const MODULES_PER_ROW: u16 = 24;
const ROW_HEIGHT_METERS: f32 = 0.15;
const BOARD_EDGE_METERS: f32 = 0.03;
const BOARD_DEPTH_METERS: f32 = 0.1;

pub(crate) fn board_size(modules: u16) -> Vec3 {
    let rows = f32::from(modules.div_ceil(MODULES_PER_ROW));
    Vec3::new(
        f32::from(MODULES_PER_ROW) * MODULE_WIDTH_METERS,
        rows * ROW_HEIGHT_METERS,
        0.0,
    ) + Vec3::new(
        2.0 * BOARD_EDGE_METERS,
        2.0 * BOARD_EDGE_METERS,
        BOARD_DEPTH_METERS,
    )
}

// why: every model has its back at z = 0 and faces +z
pub(crate) fn board(modules: u16, used: u16) -> Result<Equipment, MeshMergeError> {
    let size = board_size(modules);
    let mut board = Equipment::default();
    board.rounded(Finish::WhiteShell, Vec3::Z * size.z / 2.0, size, 0.006)?;
    let top_left = Vec3::new(-size.x / 2.0, size.y / 2.0, size.z)
        + Vec3::new(BOARD_EDGE_METERS, -BOARD_EDGE_METERS, 0.0);
    for row in 0..modules.div_ceil(MODULES_PER_ROW) {
        let middle = top_left - Vec3::Y * (f32::from(row) + 0.5) * ROW_HEIGHT_METERS;
        let width = f32::from(MODULES_PER_ROW) * MODULE_WIDTH_METERS;
        board.block(
            Finish::BlackPlastic,
            middle + Vec3::X * width / 2.0,
            Vec3::new(width, 0.05, 0.004),
        )?;
        let in_row = used
            .saturating_sub(row * MODULES_PER_ROW)
            .min(MODULES_PER_ROW);
        for module in 0..in_row {
            let place = middle + Vec3::X * (f32::from(module) + 0.5) * MODULE_WIDTH_METERS;
            let face = Vec3::new(MODULE_WIDTH_METERS - 0.001, 0.045, 0.012);
            board.block(Finish::WhitePlastic, place, face)?;
            board.block(
                Finish::BluePlastic,
                place + Vec3::Z * 0.008,
                Vec3::new(0.01, 0.014, 0.012),
            )?;
        }
    }
    Ok(board)
}

pub(crate) fn device(shape: Shape) -> Result<Equipment, MeshMergeError> {
    let mut model = Equipment::default();
    let mut frame =
        |finish, size: Vec3| model.rounded(finish, Vec3::Z * size.z / 2.0, size, size.z * 0.3);
    let single = Vec3::new(FRAME_METERS, FRAME_METERS, FRAME_DEPTH_METERS);
    let front = Vec3::Z * FRAME_DEPTH_METERS;
    match shape {
        Shape::Socket => {
            frame(Finish::WhitePlastic, single)?;
            socket_hole(&mut model, front)?;
        }
        Shape::DoubleSocket => {
            const HOLE_FROM_MIDDLE_METERS: f32 = 0.0355;
            frame(Finish::WhitePlastic, single.with_x(FRAME_METERS + 0.071))?;
            for side in [-1.0, 1.0] {
                socket_hole(&mut model, front + Vec3::X * side * HOLE_FROM_MIDDLE_METERS)?;
            }
        }
        Shape::Switch => {
            frame(Finish::WhitePlastic, single)?;
            let rocker = Vec3::new(0.055, 0.055, 0.006);
            model.rounded(Finish::WhiteShell, front, rocker, 0.002)?;
        }
        Shape::CeilingLight => {
            model.rod(Finish::WhitePlastic, [Vec3::ZERO, Vec3::Z * 0.03], 0.15)?;
            model.rod(Finish::Display, [Vec3::Z * 0.03, Vec3::Z * 0.045], 0.14)?;
        }
        Shape::WallLight => {
            frame(Finish::AnthraciteShell, Vec3::new(0.09, 0.2, 0.09))?;
            let glow = Vec3::new(0.07, 0.004, 0.07);
            model.block(Finish::Display, Vec3::new(0.0, -0.101, 0.045), glow)?;
        }
        Shape::SmokeAlarm => {
            model.rod(Finish::WhitePlastic, [Vec3::ZERO, Vec3::Z * 0.035], 0.05)?;
        }
        Shape::Connection => frame(Finish::WhitePlastic, single)?,
        Shape::Wallbox => {
            frame(Finish::AnthraciteShell, Vec3::new(0.24, 0.34, 0.11))?;
            let light = Vec3::new(0.12, 0.008, 0.004);
            model.block(Finish::Display, Vec3::new(0.0, 0.08, 0.11), light)?;
        }
        Shape::Concealed => {}
    }
    Ok(model)
}

pub(crate) fn add_gland(
    model: &mut Equipment,
    cord_from: Vec3,
    entry: Vec3,
) -> Result<(), MeshMergeError> {
    const LENGTH_METERS: f32 = 0.025;
    const RADIUS_METERS: f32 = 0.013;
    let outwards = (cord_from - entry).normalize_or_zero();
    model.rod(
        Finish::BlackPlastic,
        [entry, entry + outwards * LENGTH_METERS],
        RADIUS_METERS,
    )
}

fn socket_hole(model: &mut Equipment, front: Vec3) -> Result<(), MeshMergeError> {
    model.rod(Finish::FanPlastic, [front, front + Vec3::Z * 0.0005], 0.021)
}
