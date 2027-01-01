use crate::{
    geometry::{
        outline::Outline,
        placement::{footprint, on_plan},
        polygon::{grid_points, nearest_on_side, pairs},
    },
    land::{
        Ground, Land,
        grading::{Earthworks, ElevationGrid},
        pipe_route,
        survey::Tree,
        tree,
        utilities_plan::{SEWAGE_PIPE, SHALLOWEST_SEWAGE_METERS},
    },
};
use bevy::prelude::*;

// why: no law gives a distance for a private well, so this is our own careful guess
pub(super) const WELL_TO_FIELD_METERS: f32 = 30.0;
pub(super) const DEEPEST_FIELD_METERS: f32 = 1.0;
pub(super) const DROP_IN_PLANT_METERS: f32 = 0.15;
pub(super) const PLANT_RADIUS_METERS: f32 = 1.0;
pub(super) const WELL_TO_PLANT_METERS: f32 = 10.0;
const PLANT_TO_FIELD_METERS: f32 = 3.0;
const TO_HOUSE_METERS: f32 = 5.0;
// why: the protection strip of a field is 2 m wide and must not reach the neighbors
const TO_BOUNDARY_METERS: f32 = 3.0;
const STREAM_STRIP_METERS: f32 = 10.0;
// why: banks of the graded ground are loose soil
const MOST_MOVED_SOIL_METERS: f32 = 0.2;
const SEARCH_METERS: f32 = 60.0;
const SEARCH_STEP_METERS: f32 = 3.0;
const FIELD_SAMPLE_METERS: f32 = 2.0;
const SLOPE_SAMPLE_METERS: f32 = 3.0;
// why: each counts as this many meters of extra pipe
const COST_OF_A_TREE: f32 = 5.0;
const COST_OF_A_METER_UPHILL: f32 = 20.0;
const COST_OF_A_PUMP: f32 = 30.0;
const DETOUR_METERS: f32 = 15.0;

pub(super) struct Plot<'a> {
    pub(super) land: &'a Land,
    pub(super) ground: &'a Ground,
    pub(super) works: &'a Earthworks,
    pub(super) walls: &'a [Outline],
    pub(super) house: Vec2,
    pub(super) paving: Vec<Outline>,
    pub(super) kept_trees: Vec<Tree>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PlantNeeds {
    pub(super) field_size: Vec2,
    pub(super) deepest_inlet: f32,
}

#[derive(Debug)]
pub(super) struct PlantPlace {
    pub(super) at: Vec2,
    pub(super) field: Outline,
}

// why: everything that can be known about a place once, as every field is tried with every place
struct Spot {
    at: Vec2,
    height: f32,
    from_water: f32,
    from_sewage: f32,
    trees: f32,
}

#[derive(Debug, Default)]
pub(super) struct OwnPlaces {
    pub(super) well: Option<Vec2>,
    pub(super) plant: Option<PlantPlace>,
}

impl Plot<'_> {
    fn natural(&self) -> &ElevationGrid {
        &self.ground.natural
    }

    pub(super) fn is_free(&self, point: Vec2) -> bool {
        let parcel = &self.land.parcel;
        let moved = self.ground.graded.height(point) - self.natural().height(point);
        moved.abs() <= MOST_MOVED_SOIL_METERS
            && self.works.distance_to(point) >= TO_HOUSE_METERS
            && parcel.contains(point)
            && parcel.distance_to(point) >= TO_BOUNDARY_METERS
            && !self.is_by_a_stream(point)
    }

    fn is_by_a_stream(&self, point: Vec2) -> bool {
        self.land.survey.streams.iter().any(|stream| {
            let reach = STREAM_STRIP_METERS + stream.width / 2.0;
            pairs(&stream.line)
                .any(|(from, to)| point.distance(nearest_on_side(from, to, point)) < reach)
        })
    }

    pub(super) fn trees_harmed(&self, distance_to_digging: impl Fn(Vec2) -> f32) -> usize {
        (self.kept_trees.iter())
            .filter(|tree| distance_to_digging(tree.at) < tree::root_radius(tree))
            .count()
    }

    pub(super) fn is_for_cars(&self, point: Vec2) -> bool {
        let driveway = self.works.driveway.as_ref();
        (driveway.and_then(|driveway| driveway.nearest(point)))
            .is_some_and(|(distance, _)| distance <= 0.0)
            || self.paving.iter().any(|paving| paving.contains(point))
    }

    fn cost_of_trees(&self, at: Vec2, radius: f32) -> f32 {
        let harmed = self.trees_harmed(|tree| tree.distance(at) - radius);
        u16::try_from(harmed).map_or(f32::INFINITY, f32::from) * COST_OF_A_TREE
    }

    // why: finding the real way to every place would be slow
    fn rough_way(&self, exit: Vec2, to: Vec2) -> f32 {
        let crossed: usize = (self.walls.iter())
            .map(|wall| {
                let around: Vec<Vec2> = wall
                    .points()
                    .iter()
                    .chain(wall.points().first())
                    .copied()
                    .collect();
                pipe_route::crossings(&[exit, to], &around)
            })
            .sum();
        // why: the exit lies on a face of the wall, so it may seem to cross that one
        let detour = if crossed > 1 { DETOUR_METERS } else { 0.0 };
        exit.distance(to) + detour
    }

    fn spots(&self, exits: [Vec2; 2]) -> Vec<Spot> {
        let area = Rect::from_center_half_size(self.house, Vec2::splat(SEARCH_METERS));
        grid_points(area, SEARCH_STEP_METERS)
            .filter(|&point| self.is_free(point))
            .map(|at| {
                let [from_water, from_sewage] = exits.map(|exit| self.rough_way(exit, at));
                Spot {
                    at,
                    height: self.natural().height(at),
                    from_water,
                    from_sewage,
                    trees: self.cost_of_trees(at, PLANT_RADIUS_METERS),
                }
            })
            .collect()
    }

    // why: pipes of a field must lie level, so its long side follows the hillside
    fn field_at(&self, at: Vec2, size: Vec2) -> Outline {
        let rise = |step: Vec2| self.natural().height(at + step) - self.natural().height(at - step);
        let uphill = Vec2::new(
            rise(Vec2::X * SLOPE_SAMPLE_METERS),
            rise(Vec2::Y * SLOPE_SAMPLE_METERS),
        );
        footprint(on_plan(at, 0.0, uphill.perp().to_angle()), size)
    }

    // why: a well above the field keeps the water clean, and a field below the house lets sewage fall
    pub(super) fn own_places(
        &self,
        [water, sewage]: [Vec3; 2],
        needs_well: bool,
        plant: Option<PlantNeeds>,
    ) -> OwnPlaces {
        let spots = self.spots([water.xz(), sewage.xz()]);
        let cost_of_well = |spot: &Spot| spot.from_water + spot.trees;
        let without_plant = || OwnPlaces {
            well: cheapest(spots.iter().filter(|_| needs_well), cost_of_well),
            plant: None,
        };
        let Some(needs) = plant else {
            return without_plant();
        };
        let cost_of_plant = |plant: &Spot, field: &Spot| {
            let arriving = sewage.y - plant.from_sewage * SEWAGE_PIPE.fall();
            let inlet = arriving.min(plant.height - SHALLOWEST_SEWAGE_METERS);
            let to_field = plant.at.distance(field.at);
            let leaving = inlet - DROP_IN_PLANT_METERS - to_field * SEWAGE_PIPE.fall();
            plant.from_sewage
                + to_field
                + plant.trees
                + cost_of_pumping(plant.height - needs.deepest_inlet - arriving)
                + cost_of_pumping(field.height - DEEPEST_FIELD_METERS - leaving)
        };
        let mut fields: Vec<(f32, &Spot)> = (spots.iter())
            .map(|spot| {
                let arriving =
                    sewage.y - DROP_IN_PLANT_METERS - spot.from_sewage * SEWAGE_PIPE.fall();
                let cost = spot.from_sewage
                    + cost_of_pumping(spot.height - DEEPEST_FIELD_METERS - arriving)
                    + self.cost_of_trees(spot.at, needs.field_size.length() / 2.0);
                (cost, spot)
            })
            .collect();
        fields.sort_by(|(cost, _), (other, _)| cost.total_cmp(other));

        let mut without_well = None;
        for (_, middle) in fields {
            let field = self.field_at(middle.at, needs.field_size);
            if !(field.points_around(FIELD_SAMPLE_METERS)).all(|point| self.is_free(point)) {
                continue;
            }
            let is_apart =
                |at: Vec2, least: f32| !field.contains(at) && field.distance_to(at) >= least;
            let between = (spots.iter()).filter(|spot| is_apart(spot.at, PLANT_TO_FIELD_METERS));
            let Some(at) = cheapest(between, |spot| cost_of_plant(spot, middle)) else {
                continue;
            };
            let far = spots.iter().filter(|spot| {
                needs_well
                    && is_apart(spot.at, WELL_TO_FIELD_METERS)
                    && spot.at.distance(at) >= WELL_TO_PLANT_METERS
            });
            let well = cheapest(far, |spot| {
                let below_field = (middle.height - spot.height).max(0.0);
                cost_of_well(spot) + below_field * COST_OF_A_METER_UPHILL
            });
            let plant = PlantPlace { at, field };
            if well.is_some() || !needs_well {
                return OwnPlaces {
                    well,
                    plant: Some(plant),
                };
            }
            without_well.get_or_insert(plant);
        }
        without_well.map_or_else(without_plant, |plant| OwnPlaces {
            well: None,
            plant: Some(plant),
        })
    }
}

fn cost_of_pumping(missing_fall: f32) -> f32 {
    if missing_fall > 0.0 {
        COST_OF_A_PUMP + missing_fall * COST_OF_A_METER_UPHILL
    } else {
        0.0
    }
}

fn cheapest<'a>(
    spots: impl Iterator<Item = &'a Spot>,
    cost: impl Fn(&Spot) -> f32,
) -> Option<Vec2> {
    spots
        .map(|spot| (spot.at, cost(spot)))
        .min_by(|(_, cost), (_, other)| cost.total_cmp(other))
        .map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::outline::rectangle,
        land::{
            grading::{Pad, sloping_ground},
            survey::Survey,
        },
    };

    const EXIT: Vec3 = Vec3::new(-1.0, 9.4, 0.0);

    // why: the house is 2 m wide and stands in the middle of a square parcel
    fn on_plot<T>(
        half_parcel: f32,
        rise_to_east: f32,
        kept_trees: Vec<Tree>,
        run: impl FnOnce(&Plot) -> T,
    ) -> T {
        let outline = rectangle(Vec2::splat(-half_parcel), Vec2::splat(half_parcel));
        let survey = Survey {
            outlines: vec![outline.points().to_vec()],
            ..default()
        };
        let house = vec![rectangle(Vec2::splat(-1.0), Vec2::splat(1.0))];
        let works = Earthworks {
            pad: Pad {
                outlines: house.clone(),
                level: 10.0,
            },
            driveway: None,
        };
        let plot = Plot {
            land: &Land::new(survey).unwrap(),
            ground: &Ground::new(sloping_ground(rise_to_east)),
            works: &works,
            walls: &house,
            house: Vec2::ZERO,
            paving: Vec::new(),
            kept_trees,
        };
        run(&plot)
    }

    fn places(half_parcel: f32, rise_to_east: f32, field_size: Vec2) -> OwnPlaces {
        let plant = PlantNeeds {
            field_size,
            deepest_inlet: 1.2,
        };
        on_plot(half_parcel, rise_to_east, Vec::new(), |plot| {
            plot.own_places([EXIT, EXIT], true, Some(plant))
        })
    }

    #[test]
    fn digging_harms_a_tree_as_far_as_its_crown_reaches() {
        let tree = |x: f32, crown: f32| Tree {
            at: Vec2::new(x, 0.0),
            height: 15.0,
            crown,
            crown_start: 3.0,
        };
        let trees = vec![
            tree(3.5, 8.0),
            tree(-3.5, 6.0),
            tree(1.9, 1.0),
            tree(-2.1, 1.0),
        ];
        let harmed = on_plot(14.0, 0.0, trees, |plot| plot.trees_harmed(Vec2::length));
        assert_eq!(harmed, 2);
    }

    #[test]
    fn a_small_parcel_has_no_place_for_a_well_far_from_the_field() {
        let small = places(14.0, 0.0, Vec2::splat(2.0));
        assert!(small.plant.is_some() && small.well.is_none(), "{small:?}");
        let tiny = places(14.0, 0.0, Vec2::splat(20.0));
        assert!(tiny.plant.is_none() && tiny.well.is_some(), "{tiny:?}");
    }

    #[test]
    fn on_a_slope_the_field_lies_below_the_house_and_along_the_hillside() {
        let found = places(35.0, 0.05, Vec2::new(8.0, 3.0));
        let (well, plant) = (found.well.unwrap(), found.plant.unwrap());
        let size = Rect::from_corners(plant.field.points()[0], plant.field.points()[2]).size();
        assert!(
            plant.at.x < 0.0 && plant.field.points()[0].x < 0.0,
            "{plant:?}"
        );
        assert!(size.abs_diff_eq(Vec2::new(3.0, 8.0), 1e-3), "{size}");
        assert!(well.x > plant.at.x);
        assert!(plant.field.distance_to(well) >= WELL_TO_FIELD_METERS);
    }
}
