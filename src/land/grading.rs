use crate::{
    geometry::{
        outline::Outline,
        placement::at_level,
        polygon::{area_around, grid_points, nearest_on_side, pairs},
    },
    land::survey::Heights,
};
use bevy::prelude::*;

// why: a bank rises 1 m over 2 m, which grass holds without a retaining wall
const BANK_SLOPE: f32 = 0.5;
const PAD_MARGIN_METERS: f32 = 1.0;
const FINEST_STEP_METERS: f32 = 0.5;
const PAD_SAMPLE_METERS: f32 = 1.0;
const FARTHEST_HIT_METERS: u16 = 1000;
const HIT_HALVINGS: u8 = 10;

// why: heights are meters above sea level, and rows run from north to south
#[derive(Debug, Clone)]
pub(crate) struct ElevationGrid {
    corner: Vec2,
    step: f32,
    size: UVec2,
    heights: Vec<f32>,
}

impl ElevationGrid {
    pub(crate) fn from_survey(survey: &Heights) -> Result<Self, String> {
        let columns = u32::try_from(survey.columns).map_err(|error| error.to_string())?;
        let rows = survey
            .centimeters
            .len()
            .checked_div(survey.columns)
            .and_then(|rows| u32::try_from(rows).ok())
            .unwrap_or_default();
        let size = UVec2::new(columns, rows);
        if size.min_element() < 2 || !survey.centimeters.len().is_multiple_of(survey.columns) {
            return Err(format!(
                "{} heights do not fill rows of {columns}",
                survey.centimeters.len()
            ));
        }
        if !(survey.step > 0.0 && survey.step.is_finite() && survey.corner.is_finite()) {
            return Err("the corner or step of the heights is wrong".into());
        }
        let heights = (survey.centimeters.iter())
            .map(|&height| {
                i16::try_from(height)
                    .map(|height| f32::from(height) / 100.0)
                    .map_err(|error| format!("a height of {height} cm is not in Latvia: {error}"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            corner: survey.corner,
            step: survey.step,
            size,
            heights,
        })
    }

    // why: banks between nodes 1 m apart would cut into the house
    pub(crate) fn refined(&self) -> Self {
        let parts = Vec2::splat(self.step / FINEST_STEP_METERS)
            .ceil()
            .as_uvec2();
        let mut fine = Self {
            corner: self.corner,
            step: self.step / parts.as_vec2().x,
            size: (self.size - 1) * parts + 1,
            heights: Vec::new(),
        };
        fine.heights = fine.points().map(|point| self.height(point)).collect();
        fine
    }

    pub(crate) fn size(&self) -> UVec2 {
        self.size
    }

    pub(crate) fn area(&self) -> Rect {
        let last = (self.size - 1).as_vec2();
        Rect::from_corners(self.corner, self.corner + last * self.step)
    }

    fn points(&self) -> impl Iterator<Item = Vec2> + use<> {
        let (corner, step, size) = (self.corner, self.step, self.size);
        (0..size.y).flat_map(move |row| {
            (0..size.x).map(move |column| corner + UVec2::new(column, row).as_vec2() * step)
        })
    }

    pub(crate) fn nodes(&self) -> impl Iterator<Item = Vec3> {
        self.points()
            .zip(&self.heights)
            .map(|(point, &height)| at_level(point, height))
    }

    pub(crate) fn normals(&self) -> impl Iterator<Item = Vec3> {
        let last = self.size - 1;
        (0..self.size.y).flat_map(move |row| {
            (0..self.size.x).map(move |column| {
                let node = UVec2::new(column, row);
                let rise = |along: UVec2| {
                    let (before, after) = (node.saturating_sub(along), (node + along).min(last));
                    let run = (after - before).as_vec2().element_sum() * self.step;
                    (self.at(after) - self.at(before)) / run
                };
                Vec3::new(-rise(UVec2::X), 1.0, -rise(UVec2::Y)).normalize()
            })
        })
    }

    fn at(&self, node: UVec2) -> f32 {
        usize::try_from(node.y * self.size.x + node.x)
            .ok()
            .and_then(|index| self.heights.get(index))
            .copied()
            .unwrap_or_default()
    }

    // why: follows the triangles of the terrain mesh, so that things laid on it do not sink in
    pub(crate) fn height(&self, point: Vec2) -> f32 {
        let last = (self.size - 1).as_vec2();
        let place = ((point - self.corner) / self.step).clamp(Vec2::ZERO, last);
        let cell = place.as_uvec2().min(self.size - 2);
        let within = place - cell.as_vec2();
        let north_east = self.at(cell + UVec2::X);
        let south_west = self.at(cell + UVec2::Y);
        if within.element_sum() <= 1.0 {
            let corner = self.at(cell);
            corner + within.x * (north_east - corner) + within.y * (south_west - corner)
        } else {
            let corner = self.at(cell + 1);
            let back = 1.0 - within;
            corner + back.x * (south_west - corner) + back.y * (north_east - corner)
        }
    }

    pub(crate) fn on_surface(&self, point: Vec2, lift: f32) -> Vec3 {
        at_level(point, self.height(point) + lift)
    }

    pub(crate) fn first_hit(&self, ray: Ray3d) -> Option<Vec3> {
        let is_below = |distance: f32| {
            let point = ray.get_point(distance);
            point.y < self.height(point.xz())
        };
        if is_below(0.0) {
            return None;
        }
        let mut far = (1..=FARTHEST_HIT_METERS)
            .map(f32::from)
            .find(|&distance| is_below(distance))?;
        let mut near = far - 1.0;
        for _ in 0..HIT_HALVINGS {
            let middle = near.midpoint(far);
            if is_below(middle) {
                far = middle;
            } else {
                near = middle;
            }
        }
        Some(ray.get_point(far))
    }

    pub(crate) fn graded(&self, works: &Earthworks) -> Self {
        let pad = works.pad.reach();
        let driveway = works.driveway.as_ref().and_then(Driveway::reach);
        let heights = self
            .points()
            .zip(&self.heights)
            .map(|(point, &natural)| {
                let mut height = natural;
                if (driveway.iter()).any(|reach| !reach.spares(point, height))
                    && let Some((distance, level)) =
                        works.driveway.as_ref().and_then(|way| way.nearest(point))
                {
                    height = banked(height, level, distance);
                }
                // why: the pad comes last, because the house must stand level where both meet
                if pad.iter().any(|reach| !reach.spares(point, height)) {
                    height = banked(height, works.pad.level, works.pad.distance_to(point));
                }
                height
            })
            .collect();
        Self {
            heights,
            ..self.clone()
        }
    }

    pub(crate) fn soil_moved_to(&self, graded: &Self) -> Soil {
        let cell = self.step * self.step;
        let mut soil = Soil::default();
        for (natural, graded) in self.heights.iter().zip(&graded.heights) {
            let rise = (graded - natural) * cell;
            soil.fill += rise.max(0.0);
            soil.dig += (-rise).max(0.0);
        }
        soil
    }
}

// why: in cubic meters, without the pit of the foundation
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Soil {
    pub(crate) dig: f32,
    pub(crate) fill: f32,
}

// why: outlines lie on the land, and the level of the lawn beside the house is above the sea
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pad {
    pub(crate) outlines: Vec<Outline>,
    pub(crate) level: f32,
}

impl Pad {
    pub(crate) fn distance_to(&self, point: Vec2) -> f32 {
        (self.distance_to_building(point) - PAD_MARGIN_METERS).max(0.0)
    }

    fn distance_to_building(&self, point: Vec2) -> f32 {
        if self.outlines.iter().any(|outline| outline.contains(point)) {
            return 0.0;
        }
        self.outlines
            .iter()
            .map(|outline| outline.distance_to(point))
            .fold(f32::INFINITY, f32::min)
    }

    fn area(&self) -> Option<Rect> {
        area_around(self.outlines.iter().flat_map(Outline::points).copied())
            .map(|area| area.inflate(PAD_MARGIN_METERS))
    }

    fn reach(&self) -> Option<Reach> {
        self.area().map(|area| Reach {
            area,
            lowest: self.level,
            highest: self.level,
        })
    }

    pub(crate) fn mean_height(&self, ground: &ElevationGrid) -> Option<f32> {
        let heights = grid_points(self.area()?, PAD_SAMPLE_METERS)
            .filter(|&point| self.distance_to(point) <= 0.0)
            .map(|point| ground.height(point));
        let (sum, count) = heights.fold((0.0, 0.0), |(sum, count), height| {
            (sum + height, count + 1.0)
        });
        (count > 0.0).then_some(sum / count)
    }
}

// why: x and z lie on the land, and y is the height above sea level
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Driveway {
    pub(crate) line: Vec<Vec3>,
    pub(crate) width: f32,
}

impl Driveway {
    // why: gives the distance to the edge and the height of the closest point on the middle line
    pub(crate) fn nearest(&self, point: Vec2) -> Option<(f32, f32)> {
        pairs(&self.line)
            .filter(|(from, to)| from.xz() != to.xz())
            .map(|(from, to)| {
                let nearest = nearest_on_side(from.xz(), to.xz(), point);
                let share = from.xz().distance(nearest) / from.xz().distance(to.xz());
                (point.distance(nearest), from.y.lerp(to.y, share))
            })
            .min_by(|(distance, _), (other, _)| distance.total_cmp(other))
            .map(|(distance, height)| ((distance - self.width / 2.0).max(0.0), height))
    }

    fn reach(&self) -> Option<Reach> {
        let heights = || self.line.iter().map(|point| point.y);
        Some(Reach {
            area: area_around(self.middle_line())?.inflate(self.width / 2.0),
            lowest: heights().reduce(f32::min)?,
            highest: heights().reduce(f32::max)?,
        })
    }

    pub(crate) fn middle_line(&self) -> Vec<Vec2> {
        self.line.iter().map(|point| point.xz()).collect()
    }

    pub(crate) fn length(&self) -> f32 {
        pairs(&self.middle_line())
            .map(|(from, to)| from.distance(to))
            .sum()
    }

    // why: a positive slope climbs from the road to the house
    pub(crate) fn slope_percent(&self) -> f32 {
        let rise = self
            .line
            .first()
            .zip(self.line.last())
            .map_or(0.0, |(start, end)| end.y - start.y);
        rise / self.length() * 100.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Earthworks {
    pub(crate) pad: Pad,
    pub(crate) driveway: Option<Driveway>,
}

impl Earthworks {
    // why: measured from the building itself, unlike the distance to the pad with its own margin
    pub(crate) fn distance_to(&self, point: Vec2) -> f32 {
        let to_driveway = (self.driveway.as_ref())
            .and_then(|driveway| driveway.nearest(point))
            .map_or(f32::INFINITY, |(distance, _)| distance);
        self.pad.distance_to_building(point).min(to_driveway)
    }
}

// why: a quick check of a rectangle avoids measuring every node of the land against every wall
struct Reach {
    area: Rect,
    lowest: f32,
    highest: f32,
}

impl Reach {
    fn spares(&self, point: Vec2, natural: f32) -> bool {
        let distance = point.distance(point.clamp(self.area.min, self.area.max));
        let bank = distance * BANK_SLOPE;
        (self.highest - bank..=self.lowest + bank).contains(&natural)
    }
}

fn banked(natural: f32, level: f32, distance: f32) -> f32 {
    let bank = distance * BANK_SLOPE;
    natural.max(level - bank).min(level + bank)
}

#[cfg(test)]
pub(crate) fn sloping_ground(rise_per_meter_east: f32) -> ElevationGrid {
    const COLUMNS: u8 = 81;
    let corner = Vec2::splat(-40.0);
    let heights = (0..COLUMNS)
        .flat_map(|_| 0..COLUMNS)
        .map(|column| 10.0 + (f32::from(column) + corner.x) * rise_per_meter_east)
        .collect();
    ElevationGrid {
        corner,
        step: 1.0,
        size: UVec2::splat(COLUMNS.into()),
        heights,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::outline::rectangle;

    fn square_pad(half: f32, level: f32) -> Pad {
        let half = half - PAD_MARGIN_METERS;
        Pad {
            outlines: vec![rectangle(Vec2::splat(-half), Vec2::splat(half))],
            level,
        }
    }

    fn works(pad: Pad) -> Earthworks {
        Earthworks {
            pad,
            driveway: None,
        }
    }

    #[test]
    fn flat_ground_at_the_level_of_the_pad_moves_no_soil() {
        let ground = sloping_ground(0.0).refined();
        let graded = ground.graded(&works(square_pad(5.0, 10.0)));
        assert_eq!(ground.soil_moved_to(&graded), Soil::default());
    }

    #[test]
    fn a_pad_on_a_slope_digs_as_much_as_it_fills() {
        let (half, rise) = (5.0, 0.1);
        let ground = sloping_ground(rise).refined();
        let graded = ground.graded(&works(square_pad(half, 10.0)));
        let soil = ground.soil_moved_to(&graded);
        let wedge = rise * half * half / 2.0 * (2.0 * half);
        let height = rise * half;
        // why: the slope runs away from the bank, so the bank reaches farther than on flat ground
        let end_bank = height * height / (BANK_SLOPE - rise) / 2.0 * (2.0 * half);
        let side_banks = 2.0 * rise * rise * half.powi(3) / 3.0 / BANK_SLOPE / 2.0;
        let expected = wedge + end_bank + side_banks;
        assert!((soil.dig - soil.fill).abs() < 0.1, "{soil:?}");
        assert!((soil.dig - expected).abs() < 1.5, "{soil:?} {expected}");
    }

    #[test]
    fn grading_flattens_the_pad_and_stays_between_natural_ground_and_level() {
        let ground = sloping_ground(0.15).refined();
        let pad = square_pad(6.0, 10.4);
        let graded = ground.graded(&works(pad.clone()));
        for (node, natural) in graded.nodes().zip(ground.nodes()) {
            let (low, high) = (natural.y.min(pad.level), natural.y.max(pad.level));
            assert!((low..=high).contains(&node.y), "{node} {natural}");
            let distance = pad.distance_to(node.xz());
            if distance <= 0.0 {
                assert!((node.y - pad.level).abs() < 1e-5);
            } else if (node.y - natural.y).abs() > 1e-5 {
                let bank = (node.y - pad.level).abs();
                assert!((bank - distance * BANK_SLOPE).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn driveway_follows_its_own_heights_and_leaves_the_pad_level() {
        let ground = sloping_ground(0.0).refined();
        let driveway = Driveway {
            line: vec![Vec3::new(4.0, 11.0, 0.0), Vec3::new(24.0, 9.0, 0.0)],
            width: 3.0,
        };
        let graded = ground.graded(&Earthworks {
            pad: square_pad(5.0, 11.0),
            driveway: Some(driveway),
        });
        for (point, expected) in [
            (Vec2::ZERO, 11.0),
            (Vec2::new(14.0, 1.0), 10.0),
            (Vec2::new(24.0, -1.5), 9.0),
            (Vec2::new(24.0, 2.5), 9.5),
            (Vec2::new(24.0, 8.0), 10.0),
        ] {
            let height = graded.height(point);
            assert!((height - expected).abs() < 1e-3, "{point}: {height}");
        }
    }

    #[test]
    fn refining_keeps_the_heights() {
        let ground = sloping_ground(0.2);
        let fine = ground.refined();
        assert_eq!(fine.area(), ground.area());
        for point in [Vec2::ZERO, Vec2::new(3.3, -7.8), Vec2::splat(39.9)] {
            let expected = 10.0 + point.x * 0.2;
            assert!((ground.height(point) - expected).abs() < 1e-4);
            assert!((fine.height(point) - expected).abs() < 1e-4);
        }
    }

    #[test]
    fn a_ray_hits_the_slope_where_it_crosses_it() {
        let ground = sloping_ground(0.1);
        let direction = Dir3::new(Vec3::new(1.0, -1.0, 0.0)).unwrap();
        let hit = ground.first_hit(Ray3d::new(Vec3::new(0.0, 21.0, 3.0), direction));
        assert!(hit.unwrap().xz().abs_diff_eq(Vec2::new(10.0, 3.0), 0.01));
        assert!(
            ground
                .first_hit(Ray3d::new(Vec3::Y * 21.0, Dir3::Y))
                .is_none()
        );
    }

    #[test]
    fn heights_must_fill_every_row() {
        let survey = |count| Heights {
            corner: Vec2::ZERO,
            step: 1.0,
            columns: 3,
            centimeters: vec![250; count],
        };
        assert!(ElevationGrid::from_survey(&survey(7)).is_err());
        assert!(ElevationGrid::from_survey(&survey(3)).is_err());
        let grid = ElevationGrid::from_survey(&survey(6)).unwrap();
        assert!((grid.height(Vec2::ONE) - 2.5).abs() < 1e-6);
    }
}
