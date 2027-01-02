use crate::{
    geometry::{outline::Outline, placement},
    installations::{
        equipment::{Equipment, Finish},
        heat_pump::TANK_PIPE_BORE_METERS,
        water_grid::PITCH_METERS,
    },
};
use bevy::{mesh::MeshMergeError, prelude::*};

const DEPTH_METERS: f32 = 0.16;
const BOTTOM_METERS: f32 = 0.45;
const CABINET_TOP_METERS: f32 = 1.1;
const LINE_METERS: f32 = 1.3;
const TOP_METERS: f32 = 1.48;
// why: the riser of the mains stands beside the cabinet
const RISER_WIDTH_METERS: f32 = 0.1;
const CABINET_MARGIN_METERS: f32 = 0.06;
const BAR_RADIUS_METERS: f32 = 0.014;
pub(crate) const BAR_BORE_METERS: f32 = 0.024;
const BAR_END_METERS: f32 = 0.025;
pub(crate) const MAINS_RADIUS_METERS: f32 = 0.0125;
pub(crate) const WATER_RADIUS_METERS: f32 = 0.008;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Water {
    Cold,
    Hot,
}

impl Water {
    pub(crate) const BOTH: [Self; 2] = [Self::Cold, Self::Hot];

    fn bar_height(self) -> f32 {
        match self {
            Self::Cold => 0.95,
            Self::Hot => 0.68,
        }
    }

    // why: one step of the grid apart, so that pipes of the upper bar pass the lower one, and nearer to the wall than the floor heating
    fn wall_distance(self) -> f32 {
        match self {
            Self::Cold => 0.075,
            Self::Hot => 0.025,
        }
    }

    fn handle(self) -> Finish {
        match self {
            Self::Cold => Finish::BluePlastic,
            Self::Hot => Finish::RedPlastic,
        }
    }
}

// why: what the water of the whole house passes first: meter, filter, pressure reducer, leak valve and both manifolds
#[derive(Debug, Clone, Copy)]
pub(crate) struct WaterEntry {
    pub(crate) place: Transform,
    pub(crate) cold_ports: u16,
    pub(crate) hot_ports: u16,
}

impl WaterEntry {
    fn cabinet_width(&self) -> f32 {
        f32::from(self.cold_ports.max(self.hot_ports)) * PITCH_METERS + CABINET_MARGIN_METERS * 2.0
    }

    pub(crate) fn size(&self) -> Vec3 {
        Vec3::new(
            self.cabinet_width() + RISER_WIDTH_METERS,
            TOP_METERS - BOTTOM_METERS,
            DEPTH_METERS,
        )
    }

    // why: the middle of the side that stands against the wall
    pub(crate) fn back(&self) -> Transform {
        let size = self.size();
        let middle = BOTTOM_METERS + size.y / 2.0;
        self.place * Transform::from_xyz(0.0, middle, -size.z / 2.0)
    }

    pub(crate) fn hull(&self) -> Mesh {
        let size = self.size();
        let hull = Mesh::from(Cuboid::from_size(size));
        hull.translated_by(Vec3::Y * (BOTTOM_METERS + size.y / 2.0))
    }

    pub(crate) fn footprint(&self) -> (f32, Outline) {
        let footprint = placement::footprint(self.place, self.size().xz());
        (TOP_METERS, footprint)
    }

    fn left(&self) -> f32 {
        -self.size().x / 2.0
    }

    fn port_on_bar(&self, water: Water, number: u16) -> Vec3 {
        let first = self.left() + CABINET_MARGIN_METERS + PITCH_METERS / 2.0;
        Vec3::new(
            first + f32::from(number) * PITCH_METERS,
            water.bar_height(),
            water.wall_distance() - DEPTH_METERS / 2.0,
        )
    }

    pub(crate) fn port(&self, water: Water, number: u16) -> Vec3 {
        self.place.transform_point(self.port_on_bar(water, number))
    }

    // why: the end of the bar on the side of the riser, where a pipe along the wall can come in
    pub(crate) fn hot_inlet(&self) -> Vec3 {
        let last = self.port_on_bar(Water::Hot, self.hot_ports.saturating_sub(1));
        (self.place).transform_point(last + Vec3::X * BAR_END_METERS)
    }

    fn riser_top(&self) -> Vec3 {
        Vec3::new(
            (self.size().x - RISER_WIDTH_METERS) / 2.0,
            LINE_METERS,
            Water::Cold.wall_distance() - DEPTH_METERS / 2.0,
        )
    }

    pub(crate) fn riser(&self) -> Vec3 {
        self.place.transform_point(self.riser_top().with_y(0.0))
    }

    pub(crate) fn model(&self) -> Result<Equipment, MeshMergeError> {
        let mut entry = Equipment::default();
        self.add_cabinet(&mut entry)?;
        for (water, ports) in [(Water::Cold, self.cold_ports), (Water::Hot, self.hot_ports)] {
            self.add_manifold(&mut entry, water, ports)?;
        }
        self.add_line(&mut entry)?;
        Ok(entry)
    }

    // why: drawn without its door, so that the manifolds can be seen
    fn add_cabinet(&self, entry: &mut Equipment) -> Result<(), MeshMergeError> {
        const SHEET_METERS: f32 = 0.006;
        const FRAME_DEPTH_METERS: f32 = 0.13;
        let width = self.cabinet_width();
        let middle = Vec3::new(
            self.left() + width / 2.0,
            BOTTOM_METERS.midpoint(CABINET_TOP_METERS),
            (FRAME_DEPTH_METERS - DEPTH_METERS) / 2.0,
        );
        let size = Vec3::new(
            width,
            CABINET_TOP_METERS - BOTTOM_METERS,
            FRAME_DEPTH_METERS,
        );
        let half = (size - SHEET_METERS) / 2.0;
        entry.block(
            Finish::WhiteShell,
            middle - Vec3::Z * half.z,
            size.with_z(SHEET_METERS),
        )?;
        for side in [-1.0, 1.0] {
            entry.block(
                Finish::WhiteShell,
                middle + Vec3::X * side * half.x,
                size.with_x(SHEET_METERS),
            )?;
            entry.block(
                Finish::WhiteShell,
                middle + Vec3::Y * side * half.y,
                size.with_y(SHEET_METERS),
            )?;
        }
        Ok(())
    }

    fn add_manifold(
        &self,
        entry: &mut Equipment,
        water: Water,
        ports: u16,
    ) -> Result<(), MeshMergeError> {
        let [first, last] = [0, ports.saturating_sub(1)].map(|port| self.port_on_bar(water, port));
        let ends = [
            first - Vec3::X * BAR_END_METERS,
            last + Vec3::X * BAR_END_METERS,
        ];
        entry.rod(Finish::Brass, ends, BAR_RADIUS_METERS)?;
        for number in 0..ports {
            let port = self.port_on_bar(water, number);
            let [valve, nut, pipe] = [0.03, 0.05, 0.07].map(|drop| port - Vec3::Y * drop);
            entry.rod(Finish::Brass, [port, valve], 0.009)?;
            let handle = valve + Vec3::Z * 0.016;
            entry.rounded(water.handle(), handle, Vec3::new(0.012, 0.03, 0.01), 0.003)?;
            entry.hex_nut(Finish::Brass, [nut, pipe], 0.013)?;
            entry.rod(Finish::Pex, [valve, port.with_y(0.0)], WATER_RADIUS_METERS)?;
        }
        Ok(())
    }

    fn add_line(&self, entry: &mut Equipment) -> Result<(), MeshMergeError> {
        let riser = self.riser_top();
        let inlet = self.port_on_bar(Water::Cold, 0) - Vec3::X * BAR_END_METERS;
        let path = [riser.with_y(0.0), riser, inlet.with_y(LINE_METERS), inlet];
        entry.pipe(Finish::Steel, &path, MAINS_RADIUS_METERS)?;
        entry.ball_valve(
            Finish::BluePlastic,
            riser.with_y(0.8),
            Vec3::Y,
            MAINS_RADIUS_METERS,
        )?;
        let along = |share: f32| riser.lerp(inlet.with_y(LINE_METERS), share);
        Self::add_meter(entry, along(0.2))?;
        Self::add_filter_with_reducer(entry, along(0.5))?;
        Self::add_leak_valve(entry, along(0.8))
    }

    fn add_meter(entry: &mut Equipment, middle: Vec3) -> Result<(), MeshMergeError> {
        entry.rod(
            Finish::Brass,
            [middle - Vec3::Z * 0.03, middle + Vec3::Z * 0.025],
            0.04,
        )?;
        entry.rod(
            Finish::BluePlastic,
            [middle + Vec3::Z * 0.025, middle + Vec3::Z * 0.045],
            0.042,
        )?;
        entry.rod(
            Finish::WhitePlastic,
            [middle + Vec3::Z * 0.045, middle + Vec3::Z * 0.048],
            0.034,
        )
    }

    fn add_filter_with_reducer(entry: &mut Equipment, middle: Vec3) -> Result<(), MeshMergeError> {
        let half_body = Vec3::X * 0.045;
        entry.rod(
            Finish::Brass,
            [middle - half_body, middle + half_body],
            0.024,
        )?;
        entry.rod(Finish::Brass, [middle, middle - Vec3::Y * 0.05], 0.028)?;
        entry.rod(
            Finish::WhitePlastic,
            [middle - Vec3::Y * 0.05, middle - Vec3::Y * 0.15],
            0.026,
        )?;
        entry.rod(
            Finish::BlackPlastic,
            [middle, middle + Vec3::Y * 0.1],
            0.022,
        )?;
        let gauge = middle + Vec3::Z * 0.025;
        entry.rod(Finish::WhitePlastic, [gauge, gauge + Vec3::Z * 0.02], 0.02)
    }

    fn add_leak_valve(entry: &mut Equipment, middle: Vec3) -> Result<(), MeshMergeError> {
        entry.rounded(
            Finish::WhiteShell,
            middle + Vec3::Y * 0.04,
            Vec3::new(0.11, 0.2, 0.09),
            0.02,
        )?;
        let light = middle + Vec3::new(0.0, 0.08, 0.045);
        entry.rod(Finish::Display, [light, light + Vec3::Z * 0.003], 0.02)
    }
}

pub(crate) fn hot_inlet_pipe(path: &[Vec3]) -> Result<Equipment, MeshMergeError> {
    let mut pipe = Equipment::default();
    pipe.pipe(Finish::Copper, path, TANK_PIPE_BORE_METERS / 2.0 + 0.001)?;
    Ok(pipe)
}

pub(crate) fn vent(path: &[Vec3], radius: f32) -> Result<Equipment, MeshMergeError> {
    let mut vent = Equipment::default();
    vent.pipe(Finish::WhitePlastic, path, radius)?;
    if let Some(&end) = path.last() {
        // why: an open end, as LBN 221-15 needs no cap
        let collar = [end - Vec3::Y * 0.3, end];
        vent.rod(Finish::AnthraciteShell, collar, radius + 0.012)?;
    }
    if let Some(&foot) = path.first() {
        let door = [0.45, 0.65].map(|height| foot.with_y(height));
        vent.rod(Finish::WhiteShell, door, radius + 0.01)?;
    }
    Ok(vent)
}

pub(crate) fn cleaning_cover(at: Vec3) -> Result<Equipment, MeshMergeError> {
    let mut cover = Equipment::default();
    cover.rod(Finish::Steel, [at, at + Vec3::Y * 0.012], 0.07)?;
    Ok(cover)
}
