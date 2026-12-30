use crate::{
    Result,
    laser::{Class, ScanPoint},
    raster::{NEIGHBORS, Raster, SIDES, window},
};
use bevy::prelude::*;

const STEP_METERS: f32 = 1.0;
const REACH_METERS: f32 = 1.0;
const SOFTENING_SQUARE_METERS: f32 = 0.05;
const SPIKE_METERS: f32 = 1.0;
const SPIKE_WINDOW_CELLS: i32 = 2;
const RELAXATIONS: usize = 300;

pub(crate) fn ground(points: &[ScanPoint], area: Rect) -> Result<Raster<f32>> {
    let measured: Vec<ScanPoint> = points
        .iter()
        .filter(|point| point.class == Class::Ground)
        .copied()
        .collect();
    let rough = without_spikes(&averages(&measured, area));
    if rough.values().iter().all(Option::is_none) {
        return Err("the laser scan has no ground here".into());
    }
    let rough = filled(&rough);
    // why: one wrong point also pulls the heights around it, so the average is repeated without such points
    let trusted: Vec<ScanPoint> = measured
        .into_iter()
        .filter(|point| (point.height - rough.between(point.at)).abs() < SPIKE_METERS)
        .collect();
    Ok(filled(&averages(&trusted, area)))
}

fn averages(points: &[ScanPoint], area: Rect) -> Raster<Option<f32>> {
    let mut sums = Raster::new(area, STEP_METERS, Vec2::ZERO);
    for point in points {
        let middle = sums.cell_at(point.at);
        for offset in window(2) {
            let cell = middle + offset;
            let distance = sums.point(cell).distance(point.at);
            if distance < REACH_METERS
                && let Some(sum) = sums.get_mut(cell)
            {
                let weight = 1.0 / (distance.powi(2) + SOFTENING_SQUARE_METERS);
                *sum += weight * Vec2::new(point.height, 1.0);
            }
        }
    }
    sums.map(|_, sum| (sum.y > 0.0).then_some(sum.x / sum.y))
}

fn without_spikes(heights: &Raster<Option<f32>>) -> Raster<Option<f32>> {
    heights.map(|cell, height| {
        let mut around: Vec<f32> = window(SPIKE_WINDOW_CELLS)
            .filter_map(|offset| *heights.get(cell + offset)?)
            .collect();
        around.sort_by(f32::total_cmp);
        let usual = around.get(around.len() / 2)?;
        height.filter(|height| (height - usual).abs() < SPIKE_METERS)
    })
}

// why: holes under houses and trees get the smoothest surface that joins the measured ground around them
fn filled(measured: &Raster<Option<f32>>) -> Raster<f32> {
    let mut known = measured.clone();
    while known.values().iter().any(Option::is_none) {
        known = known.map(|cell, height| {
            height.or_else(|| {
                mean(
                    NEIGHBORS
                        .iter()
                        .filter_map(|&side| *known.get(cell + side)?),
                )
            })
        });
    }
    let mut heights = known.map(|_, height| height.unwrap_or_default());
    let holes: Vec<IVec2> = measured
        .cells()
        .filter(|&cell| measured.get(cell).is_some_and(Option::is_none))
        .collect();
    for _ in 0..RELAXATIONS {
        for &cell in &holes {
            let level = mean(
                SIDES
                    .iter()
                    .filter_map(|&side| heights.get(cell + side).copied()),
            );
            if let (Some(level), Some(height)) = (level, heights.get_mut(cell)) {
                *height = level;
            }
        }
    }
    heights
}

fn mean(values: impl Iterator<Item = f32>) -> Option<f32> {
    let sum = values.fold(Vec2::ZERO, |sum, value| sum + Vec2::new(value, 1.0));
    (sum.y > 0.0).then_some(sum.x / sum.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slope_with_house() -> Vec<ScanPoint> {
        let house = Rect::from_corners(Vec2::splat(8.0), Vec2::splat(16.0));
        window(60)
            .map(|cell| Vec2::splat(12.0) + cell.as_vec2() * 0.4)
            .filter(|at| !house.contains(*at))
            .map(|at| ScanPoint {
                at,
                height: 5.0 + 0.1 * at.x,
                class: Class::Ground,
            })
            .collect()
    }

    #[test]
    fn slopes_continue_under_buildings_and_spikes_vanish() {
        let area = Rect::from_corners(Vec2::ZERO, Vec2::splat(24.0));
        let mut points = slope_with_house();
        points.push(ScanPoint {
            at: Vec2::new(3.0, 3.0),
            height: 30.0,
            class: Class::Ground,
        });
        points.push(ScanPoint {
            at: Vec2::splat(12.0),
            height: 11.0,
            class: Class::Building,
        });
        let ground = ground(&points, area).unwrap();
        for cell in ground.cells() {
            let expected = 5.0 + 0.1 * ground.point(cell).x;
            let found = *ground.get(cell).unwrap();
            assert!((found - expected).abs() < 0.1, "{cell}: {found}");
        }
    }

    #[test]
    fn a_scan_without_ground_is_an_error() {
        assert!(ground(&[], Rect::from_corners(Vec2::ZERO, Vec2::splat(9.0))).is_err());
    }
}
