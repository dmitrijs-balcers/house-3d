use crate::{
    geometry::{Segment, distance_to_segment},
    laser::{Class, ScanPoint},
    polygon::{contains, sides},
    raster::{NEIGHBORS, Raster, SIDES, window},
    roads::road_at,
    survey::{Building, Bush, Road, Tree},
};
use bevy::{math::FloatOrd, prelude::*};
use std::{collections::BinaryHeap, f32::consts::PI, ops::Range};

const CANOPY_STEP_METERS: f32 = 0.5;
const MIN_TREE_METERS: f32 = 3.0;
const MAX_TREE_METERS: f32 = 50.0;
const TOP_SEARCH_METERS: f32 = 1.0;
const MIN_CROWN_SQUARE_METERS: f32 = 1.5;
const CROWN_BOTTOM_SHARE: f32 = 0.45;
const LAYER_METERS: f32 = 1.0;
// why: a few points hit the bare trunk, while a living part of the crown returns many
const BARE_LAYER_SHARE: f32 = 0.15;
// why: one thin layer is a gap between branches, and below two begin the trunk and the bushes under the tree
const BARE_LAYERS: usize = 2;
const FULL_NEIGHBORHOOD: usize = 5;
const BUSH_STEP_METERS: f32 = 1.0;
const BUSH_METERS: Range<f32> = 0.5..3.0;
const MIN_BUSH_POINTS: usize = 2;
const MIN_BUSH_GROUP: usize = 3;
const HOUSE_MARGIN_METERS: f32 = 0.5;

pub(crate) struct Plants {
    pub(crate) trees: Vec<Tree>,
    pub(crate) bushes: Vec<Bush>,
}

struct Obstacles<'a> {
    buildings: &'a [Building],
    roads: &'a [Road],
    roofs: Raster<bool>,
}

struct Top {
    cell: IVec2,
    height: f32,
}

#[derive(Debug, Clone, Default)]
struct BushCell {
    count: usize,
    height: f32,
    under_tree: bool,
}

// why: the points must hold heights above the ground, not above the sea
pub(crate) fn plants(
    points: &[ScanPoint],
    area: Rect,
    buildings: &[Building],
    roads: &[Road],
) -> Plants {
    let obstacles = Obstacles::new(points, area, buildings, roads);
    let (trees, crowns) = trees(points, area, &obstacles);
    let bushes = bushes(points, area, &crowns, &obstacles);
    Plants { trees, bushes }
}

impl<'a> Obstacles<'a> {
    fn new(points: &[ScanPoint], area: Rect, buildings: &'a [Building], roads: &'a [Road]) -> Self {
        let mut roofs = Raster::new(area, BUSH_STEP_METERS, false);
        for point in points.iter().filter(|point| point.class == Class::Building) {
            let cell = roofs.cell_at(point.at);
            if let Some(roof) = roofs.get_mut(cell) {
                *roof = true;
            }
        }
        Self {
            buildings,
            roads,
            roofs,
        }
    }

    fn building_at(&self, point: Vec2) -> bool {
        let roof = self.roofs.get(self.roofs.cell_at(point));
        roof.is_some_and(|&roof| roof)
            || self.buildings.iter().any(|building| {
                contains(&building.outline, point)
                    || sides(&building.outline).any(|side| near(point, side, HOUSE_MARGIN_METERS))
            })
    }
}

fn near(point: Vec2, segment: Segment, distance: f32) -> bool {
    distance_to_segment(point, segment) < distance
}

fn trees(
    points: &[ScanPoint],
    area: Rect,
    obstacles: &Obstacles,
) -> (Vec<Tree>, Raster<Option<usize>>) {
    let highest = highest_points(points, area);
    let canopy = smooth(&without_gaps(
        &highest.map(|_, top| top.map(|top| top.height)),
    ));
    let tops: Vec<Top> = canopy
        .cells()
        .filter(|&cell| is_top(&canopy, cell) && !obstacles.building_at(canopy.point(cell)))
        .filter_map(|cell| {
            let height = highest_near(&highest, cell)?;
            Some(Top { cell, height })
        })
        .collect();
    let crowns = crowns(&canopy, &tops);
    let mut areas = vec![0.0; tops.len()];
    for crown in crowns.values().iter().flatten() {
        if let Some(area) = areas.get_mut(*crown) {
            *area += CANOPY_STEP_METERS * CANOPY_STEP_METERS;
        }
    }
    let mut heights = vec![Vec::new(); tops.len()];
    for point in points {
        if matches!(point.class, Class::LowPlant | Class::HighPlant)
            && let Some(Some(crown)) = crowns.get(crowns.cell_at(point.at))
            && let Some(heights) = heights.get_mut(*crown)
        {
            heights.push(point.height);
        }
    }
    let trees = tops
        .iter()
        .zip(areas)
        .zip(heights)
        .filter(|((_, area), _)| *area >= MIN_CROWN_SQUARE_METERS)
        .map(|((top, area), heights)| Tree {
            at: canopy.point(top.cell),
            height: top.height,
            crown: 2.0 * (area / PI).sqrt(),
            crown_start: crown_start(&heights, top.height),
        })
        .collect();
    (trees, crowns)
}

fn crown_start(heights: &[f32], top: f32) -> f32 {
    let layers: Vec<(f32, usize)> = (0..=u8::MAX)
        .map(|number| f32::from(number) * LAYER_METERS)
        .take_while(|&bottom| bottom < top)
        .map(|bottom| {
            let layer = bottom..bottom + LAYER_METERS;
            let count = heights.iter().filter(|height| layer.contains(height));
            (bottom, count.count())
        })
        .collect();
    let count = |points: usize| f32::from(u16::try_from(points).unwrap_or(u16::MAX));
    let upper_half = layers.iter().filter(|(bottom, _)| *bottom >= top / 2.0);
    let densest = upper_half.map(|(_, points)| *points).max();
    let enough = BARE_LAYER_SHARE * count(densest.unwrap_or_default());
    let mut start = top;
    let mut bare_layers = 0;
    for &(bottom, points) in layers.iter().rev() {
        if points > 0 && count(points) >= enough {
            start = bottom;
            bare_layers = 0;
        } else if start < top {
            bare_layers += 1;
            if bare_layers == BARE_LAYERS {
                break;
            }
        }
    }
    start
}

fn highest_points(points: &[ScanPoint], area: Rect) -> Raster<Option<ScanPoint>> {
    let mut highest: Raster<Option<ScanPoint>> = Raster::new(area, CANOPY_STEP_METERS, None);
    for point in points {
        let cell = highest.cell_at(point.at);
        if point.class == Class::HighPlant
            && point.height < MAX_TREE_METERS
            && let Some(top) = highest.get_mut(cell)
            && top.is_none_or(|top| top.height < point.height)
        {
            *top = Some(*point);
        }
    }
    highest
}

// why: the scan is sparse, so an empty cell inside a crown is a gap between points and not a hole
fn without_gaps(heights: &Raster<Option<f32>>) -> Raster<f32> {
    heights.map(|cell, height| {
        height.unwrap_or_else(|| {
            let around = NEIGHBORS
                .iter()
                .filter_map(|&side| *heights.get(cell + side)?);
            let (sum, count) =
                around.fold((0.0, 0), |(sum, count), height| (sum + height, count + 1));
            if count >= FULL_NEIGHBORHOOD {
                sum / f32::from(u8::try_from(count).unwrap_or(u8::MAX))
            } else {
                0.0
            }
        })
    })
}

fn smooth(heights: &Raster<f32>) -> Raster<f32> {
    heights.map(|cell, height| {
        let height_at = |side: IVec2| heights.get(cell + side).copied().unwrap_or(*height);
        let sum: f32 = window(1)
            .map(|side| height_at(side) * (2.0 - side.as_vec2().abs()).element_product())
            .sum();
        sum / 16.0
    })
}

fn is_top(canopy: &Raster<f32>, cell: IVec2) -> bool {
    let Some(&height) = canopy.get(cell) else {
        return false;
    };
    let radius = search_radius(height) / CANOPY_STEP_METERS;
    let reach = Vec2::splat(radius).as_ivec2().x;
    height >= MIN_TREE_METERS
        && window(reach)
            .filter(|offset| offset.as_vec2().length() <= radius && *offset != IVec2::ZERO)
            .all(|offset| {
                canopy.get(cell + offset).is_none_or(|&other| {
                    other < height || (other <= height && (offset.y, offset.x) > (0, 0))
                })
            })
}

// why: this is the known relation of crown width to height in mixed forest, halved to a radius
fn search_radius(height: f32) -> f32 {
    1.5 + 0.0045 * height.powi(2)
}

fn widest_crown_radius(height: f32) -> f32 {
    (1.5 + 0.2 * height).min(7.0)
}

fn highest_near(highest: &Raster<Option<ScanPoint>>, cell: IVec2) -> Option<f32> {
    let middle = highest.point(cell);
    window(2)
        .filter_map(|offset| *highest.get(cell + offset)?)
        .filter(|top| top.at.distance(middle) <= TOP_SEARCH_METERS)
        .map(|top| top.height)
        .reduce(f32::max)
}

// why: the highest open cell always grows first, so two crowns meet in the valley between their tops
fn crowns(canopy: &Raster<f32>, tops: &[Top]) -> Raster<Option<usize>> {
    let mut crowns = canopy.map(|_, _| None);
    let mut open: BinaryHeap<_> = tops
        .iter()
        .enumerate()
        .map(|(tree, top)| (FloatOrd(top.height), tree, top.cell.x, top.cell.y))
        .collect();
    while let Some((FloatOrd(level), tree, x, y)) = open.pop() {
        let cell = IVec2::new(x, y);
        let (Some(crown @ None), Some(top)) = (crowns.get_mut(cell), tops.get(tree)) else {
            continue;
        };
        *crown = Some(tree);
        let reach = widest_crown_radius(top.height) / CANOPY_STEP_METERS;
        for side in SIDES {
            let next = cell + side;
            if let Some(&height) = canopy.get(next)
                && height >= CROWN_BOTTOM_SHARE * top.height
                && (next - top.cell).as_vec2().length() <= reach
            {
                open.push((FloatOrd(height.min(level)), tree, next.x, next.y));
            }
        }
    }
    crowns
}

fn bushes(
    points: &[ScanPoint],
    area: Rect,
    crowns: &Raster<Option<usize>>,
    obstacles: &Obstacles,
) -> Vec<Bush> {
    let mut cells = Raster::new(area, BUSH_STEP_METERS, BushCell::default());
    for point in points {
        let cell = cells.cell_at(point.at);
        let Some(bush) = cells.get_mut(cell) else {
            continue;
        };
        if !matches!(point.class, Class::LowPlant | Class::HighPlant) {
            continue;
        }
        let in_crown = matches!(crowns.get(crowns.cell_at(point.at)), Some(Some(_)));
        if in_crown || point.height >= BUSH_METERS.end {
            bush.under_tree = true;
        } else if BUSH_METERS.contains(&point.height) {
            bush.count += 1;
            bush.height = bush.height.max(point.height);
        }
    }
    let dense = cells.map(|cell, bush| {
        let at = cells.point(cell);
        bush.count >= MIN_BUSH_POINTS
            && !bush.under_tree
            && !obstacles.building_at(at)
            && !road_at(obstacles.roads, at)
    });
    grouped(&dense)
        .into_iter()
        .filter_map(|cell| {
            Some(Bush {
                at: cells.point(cell),
                height: cells.get(cell)?.height,
            })
        })
        .collect()
}

fn grouped(dense: &Raster<bool>) -> Vec<IVec2> {
    let mut unseen = dense.clone();
    let mut kept = Vec::new();
    for start in dense.cells() {
        let mut group = Vec::new();
        let mut open = vec![start];
        while let Some(cell) = open.pop() {
            if let Some(bush @ true) = unseen.get_mut(cell) {
                *bush = false;
                group.push(cell);
                open.extend(NEIGHBORS.map(|side| cell + side));
            }
        }
        if group.len() >= MIN_BUSH_GROUP {
            kept.extend(group);
        }
    }
    kept.sort_by_key(|cell| (cell.y, cell.x));
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        min: Vec2::ZERO,
        max: Vec2::splat(40.0),
    };

    fn scattered() -> impl Iterator<Item = Vec2> {
        window(50).map(|cell| {
            let shift = IVec2::new(cell.y * 7 % 5, cell.x * 3 % 5).as_vec2() * 0.05;
            Vec2::splat(20.0) + cell.as_vec2() * 0.4 + shift
        })
    }

    fn cones(tops: &[(Vec2, f32, f32)]) -> Vec<ScanPoint> {
        scattered()
            .filter_map(|at| {
                let height = tops
                    .iter()
                    .filter(|(top, _, radius)| top.distance(at) < *radius)
                    .map(|(top, height, radius)| height * (1.0 - 0.5 * top.distance(at) / radius))
                    .reduce(f32::max)?;
                Some(ScanPoint {
                    at,
                    height,
                    class: Class::HighPlant,
                })
            })
            .collect()
    }

    fn low_plants(area: Rect) -> Vec<ScanPoint> {
        scattered()
            .filter(|at| area.contains(*at))
            .map(|at| ScanPoint {
                at,
                height: 1.2,
                class: Class::LowPlant,
            })
            .collect()
    }

    #[test]
    fn every_crown_becomes_one_tree() {
        let tops = [
            (Vec2::new(10.0, 10.0), 20.0, 4.0),
            (Vec2::new(17.0, 10.0), 18.0, 4.0),
            (Vec2::new(10.0, 25.0), 6.0, 1.6),
            (Vec2::new(28.0, 28.0), 24.0, 5.0),
        ];
        let found = plants(&cones(&tops), AREA, &[], &[]);
        assert_eq!(found.trees.len(), tops.len(), "{:?}", found.trees);
        for (at, height, radius) in tops {
            let tree = found.trees.iter().find(|tree| tree.at.distance(at) < 0.6);
            let tree = tree.expect("a tree at the top of its crown");
            assert!((tree.height - height).abs() < 0.1 * height);
            assert!((tree.crown - 2.0 * radius).abs() < 0.3 * 2.0 * radius);
        }
    }

    #[test]
    fn crown_starts_above_the_bare_trunk_and_the_bushes_under_it() {
        let layers = |from: u8, to: u8, count: usize| {
            (from..to).flat_map(move |meter| vec![f32::from(meter) + 0.5; count])
        };
        let pine = layers(0, 3, 9)
            .chain(layers(5, 6, 1))
            .chain(layers(14, 24, 20));
        let spruce = layers(1, 9, 20).chain(layers(10, 24, 20));
        assert!((crown_start(&pine.collect::<Vec<_>>(), 24.0) - 14.0).abs() < 1e-3);
        assert!((crown_start(&spruce.collect::<Vec<_>>(), 24.0) - 1.0).abs() < 1e-3);
        assert!((crown_start(&[], 24.0) - 24.0).abs() < 1e-3);
    }

    #[test]
    fn neither_small_plants_nor_roofs_are_trees() {
        let tops = [(Vec2::splat(10.0), 2.5, 2.0), (Vec2::splat(25.0), 9.0, 3.0)];
        let house = Building {
            outline: [(22.0, 22.0), (28.0, 22.0), (28.0, 28.0), (22.0, 28.0)]
                .map(Vec2::from)
                .to_vec(),
            height: 6.0,
        };
        assert_eq!(plants(&cones(&tops), AREA, &[house], &[]).trees, []);
    }

    #[test]
    fn bushes_grow_in_groups_beside_trees_and_roads() {
        let mut points = cones(&[(Vec2::splat(10.0), 15.0, 4.0)]);
        points.extend(low_plants(Rect::from_corners(
            Vec2::splat(9.0),
            Vec2::splat(11.0),
        )));
        points.extend(low_plants(Rect::from_corners(
            Vec2::new(19.5, 19.5),
            Vec2::new(24.5, 21.5),
        )));
        points.extend(low_plants(Rect::from_corners(
            Vec2::new(29.6, 4.6),
            Vec2::new(30.4, 5.4),
        )));
        let road = Road {
            name: String::new(),
            width: 1.0,
            line: vec![Vec2::new(24.0, 0.0), Vec2::new(24.0, 40.0)],
        };
        let bushes = plants(&points, AREA, &[], &[road]).bushes;
        let covered = Rect::from_corners(Vec2::new(19.5, 19.5), Vec2::new(23.5, 21.5));
        assert_eq!(bushes.len(), 8, "{bushes:?}");
        assert!(bushes.iter().all(|bush| covered.contains(bush.at)));
    }
}
