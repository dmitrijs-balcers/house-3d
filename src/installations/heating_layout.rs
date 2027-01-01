use crate::geometry::{
    outline::{Outline, points_along},
    polygon::pairs,
};
use bevy::{
    math::IVec2,
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
    iter, mem,
};

// why: pipes run along the sides of square cells, so this is also the least distance between two of them
const CELL_METERS: f32 = 0.05;
const CELLS_PER_ROW: i32 = 4;
pub(crate) const ROW_SPACING_METERS: f32 = 0.2;
// why: the usual limit for 16 mm pipe, as longer loops resist the flow too much
const LONGEST_LOOP_METERS: f32 = 100.0;
pub(crate) const PIPE_RADIUS_METERS: f32 = 0.008;
const WALL_GAP_METERS: f32 = 0.1;
// why: below an outer wall the heat of a pipe is lost
const SLAB_EDGE_GAP_METERS: f32 = 0.35;
const UPRIGHT_GAP_METERS: f32 = 0.05;
// why: ports are closer to each other than pipes in the floor, which spread between both distances
const FAN_START_METERS: f32 = 0.07;
const FAN_CELLS: i32 = 12;
const STEP_COST: i32 = 4;
// why: as much as 1 m of a detour, so that leads are straight
const TURN_COST: i32 = 40;
// why: leads through the middle of a room part its rows
const OPEN_FLOOR_COST: i32 = 8;
// why: half of a corridor, so that leads may fill one
const OPEN_FLOOR_METERS: f32 = 0.56;
// why: 1 m² in nodes of 0.1 m, as leads around a smaller part keep it warm
const SMALLEST_FLOOR_NODES: usize = 100;
// why: a cold part of a room is worse than a long detour
const COLD_NODE_COST: i32 = 16;
const ROUTING_ROUNDS: usize = 200;
// why: any prime number tries all moves in a mixed order, and this one soon finds good leads in both houses
const MOVE_STEP: usize = 89;
const ANY_COST: i32 = i32::MAX / 4;
// why: 1 m of a detour for each loop is fine, and a better order of the leads takes long to find
const GOOD_COST_PER_LOOP: i32 = 50;
const SPLITTING_ROUNDS: usize = 3;
const WARM_CELLS_FROM_PIPE: i32 = 4;
const DIRECTIONS: [IVec2; 4] = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];

// why: thousands of searches over the whole floor are too slow with a hash set
#[derive(Clone)]
struct Cells {
    area: IRect,
    is_in: Vec<bool>,
}

impl Cells {
    fn none(area: IRect) -> Self {
        let size = (area.max - area.min).max(IVec2::ZERO);
        let count = usize::try_from(size.element_product()).unwrap_or_default();
        Self {
            area,
            is_in: vec![false; count],
        }
    }

    fn of(area: IRect, cells: impl IntoIterator<Item = IVec2>) -> Self {
        let mut set = Self::none(area);
        set.extend(cells);
        set
    }

    fn index(&self, cell: IVec2) -> Option<usize> {
        let step = cell - self.area.min;
        let size = self.area.max - self.area.min;
        let is_inside = step.cmpge(IVec2::ZERO).all() && step.cmplt(size).all();
        is_inside.then(|| usize::try_from(step.y * size.x + step.x).ok())?
    }

    fn contains(&self, cell: IVec2) -> bool {
        self.index(cell)
            .and_then(|index| self.is_in.get(index))
            .is_some_and(|is_in| *is_in)
    }

    fn insert(&mut self, cell: IVec2) {
        if let Some(is_in) = self.index(cell).and_then(|index| self.is_in.get_mut(index)) {
            *is_in = true;
        }
    }

    fn remove(&mut self, cell: IVec2) -> bool {
        let is_in = self.index(cell).and_then(|index| self.is_in.get_mut(index));
        is_in.is_some_and(mem::take)
    }

    fn extend(&mut self, cells: impl IntoIterator<Item = IVec2>) {
        for cell in cells {
            self.insert(cell);
        }
    }

    fn iter(&self) -> impl Iterator<Item = IVec2> {
        let (low, width) = (self.area.min, self.area.width());
        (0..)
            .zip(&self.is_in)
            .filter(|(_, is_in)| **is_in)
            .map(move |(index, _)| low + IVec2::new(index % width, index / width))
    }

    fn without(&self, others: &Self) -> Self {
        let is_in = self
            .is_in
            .iter()
            .zip(&others.is_in)
            .map(|(is_in, other)| *is_in && !other)
            .collect();
        Self {
            area: self.area,
            is_in,
        }
    }

    fn bounds(&self) -> Option<(IVec2, IVec2)> {
        self.iter()
            .map(|cell| (cell, cell))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    fn len(&self) -> usize {
        self.is_in.iter().filter(|is_in| **is_in).count()
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct HeatedRoom {
    pub(crate) name: String,
    pub(crate) outline: Outline,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Upright {
    pub(crate) at: Vec2,
    pub(crate) radius: f32,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Layout {
    // why: in the order of the ports, each from its supply to its return
    pub(crate) loops: Vec<Vec<Vec2>>,
    pub(crate) cold_rooms: Vec<String>,
}

// why: places are seen from the manifold, whose ports lie along x near y = 0
#[derive(PartialEq)]
pub(crate) struct Site {
    pub(crate) foundation: Outline,
    pub(crate) rooms: Vec<HeatedRoom>,
    pub(crate) uprights: Vec<Upright>,
}

// why: the supply and the return of a loop, by its number and the count of loops
pub(crate) type Ports = fn(u16, u16) -> [Vec2; 2];

struct Section {
    room: usize,
    floor: Cells,
    nodes: Cells,
    costs_to_floor: Vec<i32>,
}

struct Lead {
    section: usize,
    path: Vec<IVec2>,
}

fn middle(cell: IVec2) -> Vec2 {
    cell.as_vec2() * CELL_METERS
}

fn corner_place(corner: IVec2) -> Vec2 {
    (corner.as_vec2() - 0.5) * CELL_METERS
}

fn cells_from(low: IVec2, high: IVec2) -> impl Iterator<Item = IVec2> {
    (low.y..=high.y).flat_map(move |y| (low.x..=high.x).map(move |x| IVec2::new(x, y)))
}

fn near(cells: impl IntoIterator<Item = IVec2>, reach: i32) -> impl Iterator<Item = IVec2> {
    let around = move |cell| cells_from(cell - reach, cell + reach);
    cells.into_iter().flat_map(around)
}

fn cells_around(outline: &Outline) -> IRect {
    let steps = |point: Vec2| (point / CELL_METERS).round().as_ivec2();
    let corners = outline.points().iter().map(|&point| steps(point));
    let area = corners.map(|corner| IRect::from_corners(corner, corner));
    let area = area.reduce(|area, corner| area.union(corner));
    area.map_or(IRect::EMPTY, |area| area.inflate(1))
}

fn cells_inside(outline: &Outline, pipe_gap: f32) -> impl Iterator<Item = IVec2> {
    let gap = pipe_gap + CELL_METERS / 2.0;
    let area = cells_around(outline);
    cells_from(area.min, area.max).filter(move |&cell| {
        outline.contains(middle(cell)) && outline.distance_to(middle(cell)) >= gap
    })
}

fn section_floors(floor: &Cells, count: usize) -> Vec<Cells> {
    let Some((low, high)) = floor.bounds() else {
        return Vec::new();
    };
    let size = high - low;
    let along = |cell: IVec2| if size.x >= size.y { cell.x } else { cell.y };
    let mut steps: Vec<i32> = floor.iter().map(along).collect();
    steps.sort_unstable();
    let share = steps.len().div_ceil(count).max(1);
    let starts: Vec<i32> = (steps.chunks(share).filter_map(|part| part.first()).copied()).collect();
    let ends = (starts.iter().skip(1)).map(|next| next - CELLS_PER_ROW + 1);
    (starts.iter().zip(ends.chain([i32::MAX])))
        .map(|(&start, end)| {
            let is_in_section = |cell: &IVec2| (start..end).contains(&along(*cell));
            Cells::of(floor.area, floor.iter().filter(is_in_section))
        })
        .collect()
}

fn joined_parts(floor: &Cells) -> Vec<Cells> {
    let mut left = floor.clone();
    let mut parts: Vec<(usize, Cells)> = Vec::new();
    for seed in floor.iter() {
        if !left.remove(seed) {
            continue;
        }
        let mut part = vec![seed];
        let mut edge = vec![seed];
        while let Some(cell) = edge.pop() {
            let found = DIRECTIONS
                .map(|step| cell + step)
                .into_iter()
                .filter(|&next| left.remove(next));
            for next in found {
                part.push(next);
                edge.push(next);
            }
        }
        if part.len() >= SMALLEST_FLOOR_NODES {
            parts.push((part.len(), Cells::of(floor.area, part)));
        }
    }
    parts.sort_by_key(|(size, _)| Reverse(*size));
    parts.into_iter().map(|(_, part)| part).collect()
}

// why: a lead is a row of cells, and only every second row is used, so that leads stay apart
struct Ground {
    free: Cells,
    nodes: Cells,
    open_floor: Cells,
    lanes: Vec<(IVec2, u8)>,
    lane_ends: Cells,
}

fn nodes_of(cells: &Cells) -> Cells {
    let area = IRect::from_corners(cells.area.min / 2 - 1, cells.area.max / 2 + 1);
    let nodes = cells
        .iter()
        .filter(|cell| cell.x % 2 == 0 && cell.y % 2 == 0);
    Cells::of(area, nodes.map(|cell| cell / 2))
}

impl Ground {
    fn new(site: &Site, loops: i32) -> Self {
        let area = cells_around(&site.foundation);
        let clears_uprights = |cell: &IVec2| {
            site.uprights.iter().all(|upright| {
                let to_middle = (middle(*cell) - upright.at).abs();
                let to_side = (to_middle - CELL_METERS / 2.0).max(Vec2::ZERO).length();
                to_side >= upright.radius + UPRIGHT_GAP_METERS + PIPE_RADIUS_METERS
            })
        };
        let is_beside_fan = |cell: &IVec2| cell.x.abs() > loops + 1 || cell.y.abs() >= FAN_CELLS;
        let inside = cells_inside(&site.foundation, SLAB_EDGE_GAP_METERS);
        let free = Cells::of(area, inside.filter(is_beside_fan).filter(clears_uprights));
        let middles =
            (site.rooms.iter()).flat_map(|room| cells_inside(&room.outline, OPEN_FLOOR_METERS));
        let nodes = nodes_of(&free);
        let ends = (-loops / 2..=loops / 2).flat_map(|lane| {
            [IVec2::Y, IVec2::NEG_Y]
                .map(|away| (IVec2::new(lane, 0) + away * (FAN_CELLS / 2), away))
        });
        let lanes = ends
            .filter(|(node, _)| nodes.contains(*node))
            .filter_map(|(node, away)| {
                let direction = (0..)
                    .zip(&DIRECTIONS)
                    .find(|(_, direction)| **direction == away)?
                    .0;
                Some((node, direction))
            });
        let lanes: Vec<(IVec2, u8)> = lanes.collect();
        Self {
            open_floor: nodes_of(&Cells::of(area, middles)),
            lane_ends: Cells::of(nodes.area, lanes.iter().map(|(node, _)| *node)),
            lanes,
            free,
            nodes,
        }
    }

    fn state(&self, node: IVec2, direction: u8) -> Option<usize> {
        Some(self.nodes.index(node)? * DIRECTIONS.len() + usize::from(direction))
    }

    fn can_step(&self, node: IVec2, step: IVec2) -> bool {
        self.nodes.contains(node)
            && self.nodes.contains(node + step)
            && self.free.contains(node * 2 + step)
    }

    fn floor_cost(&self, node: IVec2) -> i32 {
        let is_open = self.open_floor.contains(node);
        STEP_COST + if is_open { OPEN_FLOOR_COST } else { 0 }
    }

    // why: with these costs each of the many searches for a lead goes almost straight to its room
    fn costs_to(&self, floor: &Cells) -> Vec<i32> {
        let mut costs = vec![i32::MAX; self.nodes.is_in.len() * DIRECTIONS.len()];
        // why: few costs are open at once, so a list for each is much faster than sorting every place
        let mut open: BTreeMap<i32, Vec<(IVec2, u8)>> = BTreeMap::new();
        let mut reach = |open: &mut BTreeMap<_, Vec<_>>, cost: i32, node: IVec2, direction: u8| {
            let best = self
                .state(node, direction)
                .and_then(|state| costs.get_mut(state));
            if let Some(best) = best.filter(|best| cost < **best) {
                *best = cost;
                open.entry(cost).or_default().push((node, direction));
            }
        };
        for node in floor.iter() {
            for (direction, _) in (0..).zip(&DIRECTIONS) {
                reach(&mut open, 0, node, direction);
            }
        }
        while let Some((cost, reached)) = open.pop_first() {
            for (node, direction) in reached {
                let Some(&step) = DIRECTIONS.get(usize::from(direction)) else {
                    continue;
                };
                let from = node - step;
                if !self.can_step(from, step) {
                    continue;
                }
                let straight = cost + self.floor_cost(node);
                for (earlier, &before) in (0..).zip(&DIRECTIONS) {
                    if before != -step {
                        let turn = if earlier == direction { 0 } else { TURN_COST };
                        reach(&mut open, straight + turn, from, earlier);
                    }
                }
            }
        }
        costs
    }

    // why: this finds a fenced room much sooner than a search from the manifold would
    fn is_fenced(&self, floor: &Cells, shut: &Cells) -> bool {
        let mut seen = floor.clone();
        let mut edge: Vec<IVec2> = floor.iter().collect();
        while let Some(node) = edge.pop() {
            if self.lane_ends.contains(node) {
                return false;
            }
            for step in DIRECTIONS {
                let next = node + step;
                if !shut.contains(next) && !seen.contains(next) && self.can_step(node, step) {
                    seen.insert(next);
                    edge.push(next);
                }
            }
        }
        true
    }

    fn lead(
        &self,
        goal: &Cells,
        costs_to_floor: &[i32],
        shut: &Cells,
        beside_leads: &Cells,
        highest_cost: i32,
    ) -> Option<(i32, Vec<IVec2>)> {
        let mut costs = vec![i32::MAX; costs_to_floor.len()];
        let mut before: Vec<Option<u8>> = vec![None; costs.len()];
        let mut open = BinaryHeap::new();
        for &(node, direction) in self.lanes.iter().filter(|(node, _)| !shut.contains(*node)) {
            let state = self.state(node, direction)?;
            *costs.get_mut(state)? = 0;
            open.push((
                Reverse(*costs_to_floor.get(state)?),
                0,
                node.to_array(),
                direction,
            ));
        }
        while let Some((_, cost, node, direction)) = open.pop() {
            let node = IVec2::from(node);
            if *costs.get(self.state(node, direction)?)? < cost {
                continue;
            }
            if goal.contains(node) {
                let mut path = vec![node];
                let (mut node, mut direction) = (node, direction);
                while let Some(earlier) = *before.get(self.state(node, direction)?)? {
                    node -= *DIRECTIONS.get(usize::from(direction))?;
                    direction = earlier;
                    path.push(node);
                }
                path.reverse();
                return Some((cost, path));
            }
            for (turned, &step) in (0_u8..).zip(&DIRECTIONS) {
                let next = node + step;
                let is_back = DIRECTIONS.get(usize::from(direction)) == Some(&-step);
                if is_back || shut.contains(next) || !self.can_step(node, step) {
                    continue;
                }
                let turn = if turned == direction { 0 } else { TURN_COST };
                let floor = if beside_leads.contains(next) {
                    STEP_COST
                } else {
                    self.floor_cost(next)
                };
                let next_cost = cost + turn + floor;
                let state = self.state(next, turned)?;
                let left = *costs_to_floor.get(state)?;
                let best = costs.get_mut(state)?;
                if next_cost < *best && left <= highest_cost.saturating_sub(next_cost) {
                    *best = next_cost;
                    *before.get_mut(state)? = Some(direction);
                    open.push((
                        Reverse(next_cost + left),
                        next_cost,
                        next.to_array(),
                        turned,
                    ));
                }
            }
        }
        None
    }
}

fn cells_along(nodes: &[IVec2]) -> Vec<IVec2> {
    let first = nodes.first().map(|node| node * 2);
    let steps = pairs(nodes).flat_map(|(from, to)| [from + to, to * 2]);
    first.into_iter().chain(steps).collect()
}

struct Routing {
    leads: Vec<Lead>,
    cost: i32,
}

fn route(
    ground: &Ground,
    sections: &[Section],
    order: &[usize],
    free_costs: &[i32],
    highest_cost: i32,
) -> Option<Routing> {
    let mut shut = Cells::none(ground.nodes.area);
    let mut beside_leads = shut.clone();
    let mut leads = Vec::new();
    let mut left = highest_cost;
    for &number in order {
        let Some((section, free_cost)) = sections.get(number).zip(free_costs.get(number)) else {
            continue;
        };
        let mut cost = 0;
        for (nth, part) in joined_parts(&section.nodes.without(&beside_leads))
            .iter()
            .enumerate()
        {
            let nodes = i32::try_from(part.len()).unwrap_or(i32::MAX / COLD_NODE_COST);
            let saved = if nth == 0 { *free_cost } else { 0 };
            let cold_cost = nodes * COLD_NODE_COST;
            let highest = saved + cold_cost.min(left);
            let costs_to_floor = &section.costs_to_floor;
            if !ground.is_fenced(part, &shut)
                && let Some((way, path)) =
                    ground.lead(part, costs_to_floor, &shut, &beside_leads, highest)
            {
                cost += way - saved;
                shut.extend(path.iter().copied());
                beside_leads.extend(near(path.iter().copied(), 1));
                leads.push(Lead {
                    section: number,
                    path: cells_along(&path),
                });
            } else {
                cost += cold_cost;
            }
        }
        // why: a later lead through these rows would part them
        shut.extend(section.nodes.iter());
        left -= cost;
        if left < 0 {
            return None;
        }
    }
    Some(Routing {
        leads,
        cost: highest_cost - left,
    })
}

fn best_leads(ground: &Ground, rooms: &[HeatedRoom], sections: &[Section]) -> Option<Vec<Lead>> {
    let none = Cells::none(ground.nodes.area);
    let free_costs: Vec<i32> = (sections.iter())
        .map(|section| {
            ground
                .lead(
                    &section.nodes,
                    &section.costs_to_floor,
                    &none,
                    &none,
                    ANY_COST,
                )
                .map_or(0, |(cost, _)| cost)
        })
        .collect();
    // why: leads pass the room of the manifold, so its own rows take what is left
    let has_manifold = |number: &usize| {
        let room = sections
            .get(*number)
            .and_then(|section| rooms.get(section.room));
        room.is_some_and(|room| room.outline.contains(Vec2::ZERO))
    };
    let mut best_order: Vec<usize> = (0..sections.len()).collect();
    best_order.sort_by_key(|number| (has_manifold(number), Reverse(free_costs.get(*number))));
    let mut best = route(ground, sections, &best_order, &free_costs, ANY_COST)?;
    let good_cost = free_costs.iter().map(|_| GOOD_COST_PER_LOOP).sum();
    for round in 1..=ROUTING_ROUNDS {
        if best.cost <= good_cost {
            break;
        }
        let mut order = best_order.clone();
        let movable = order
            .iter()
            .filter(|number| !has_manifold(number))
            .count()
            .max(1);
        let jump = round * MOVE_STEP;
        let moved = order.remove(jump % movable);
        order.insert(jump / movable % movable, moved);
        if let Some(routing) = route(ground, sections, &order, &free_costs, best.cost - 1) {
            best = routing;
            best_order = order;
        }
    }
    Some(best.leads)
}

#[derive(Clone, Copy)]
enum JointSide {
    Low,
    High,
}

struct Strip {
    row: i32,
    from: i32,
    to: i32,
    tree: usize,
}

// why: strips between two rows of pipe, joined into trees, as a pipe around a tree never crosses itself
fn strip_trees(floor: &Cells, side: JointSide) -> Vec<Cells> {
    let Some((low, high)) = floor.bounds() else {
        return Vec::new();
    };
    let height = high.y + 1 - low.y;
    let count = (height - CELLS_PER_ROW).max(0) / (2 * CELLS_PER_ROW);
    let off_spacing = |rows: &i32| (height * 2 / rows - 2 * CELLS_PER_ROW).abs();
    let rows = [2 * count + 1, 2 * count + 3]
        .into_iter()
        .min_by_key(off_spacing)
        .unwrap_or(1);
    let level = |row: i32| low.y + (2 * row * height + rows) / (2 * rows);
    let cells = |row: i32, from: i32, to: i32| {
        cells_from(
            IVec2::new(from, level(row)),
            IVec2::new(to - 1, level(row + 1) - 1),
        )
    };
    let is_free = |row: i32, x: i32| cells(row, x, x + 1).all(|cell| floor.contains(cell));
    let mut strips: Vec<Strip> = Vec::new();
    for row in (0..rows).step_by(2) {
        let mut from = low.x;
        for x in low.x..=high.x + 1 {
            if !is_free(row, x) {
                if x - from >= CELLS_PER_ROW {
                    let tree = strips.len();
                    strips.push(Strip {
                        row,
                        from,
                        to: x,
                        tree,
                    });
                }
                from = x + 1;
            }
        }
    }
    let mut joints: Vec<(usize, i32, i32)> = Vec::new();
    for number in 0..strips.len() {
        for next in number + 1..strips.len() {
            let (Some(strip), Some(other)) = (strips.get(number), strips.get(next)) else {
                continue;
            };
            let gap = strip.row + 1;
            let fits = |from: &i32| (*from..from + CELLS_PER_ROW).all(|x| is_free(gap, x));
            let mut places = strip.from.max(other.from)..=strip.to.min(other.to) - CELLS_PER_ROW;
            let joint = match side {
                JointSide::Low => places.find(fits),
                JointSide::High => places.rev().find(fits),
            };
            let (tree, joined) = (strip.tree, other.tree);
            if other.row == gap + 1
                && tree != joined
                && let Some(from) = joint
            {
                joints.push((number, gap, from));
                let others = strips.iter_mut().filter(|strip| strip.tree == joined);
                others.for_each(|strip| strip.tree = tree);
            }
        }
    }
    let tree_cells = |tree: usize| {
        let own = strips.iter().filter(move |strip| strip.tree == tree);
        let joints = joints
            .iter()
            .filter(|(strip, ..)| strips.get(*strip).is_some_and(|strip| strip.tree == tree));
        let joints = joints.flat_map(|&(_, gap, from)| cells(gap, from, from + CELLS_PER_ROW));
        let own = own.flat_map(|strip| cells(strip.row, strip.from, strip.to));
        Cells::of(floor.area, own.chain(joints))
    };
    let trees: HashSet<usize> = strips.iter().map(|strip| strip.tree).collect();
    (0..strips.len())
        .filter(|tree| trees.contains(tree))
        .map(tree_cells)
        .collect()
}

fn way_to(tree: &Cells, from: IVec2, passable: &Cells) -> Option<Vec<IVec2>> {
    let mut before: HashMap<IVec2, IVec2> = HashMap::default();
    let mut edge = vec![from];
    while !edge.is_empty() {
        let mut next_edge = Vec::new();
        for cell in edge {
            for next in DIRECTIONS.map(|step| cell + step) {
                if tree.contains(next) {
                    let back = |cell: &IVec2| before.get(cell).copied();
                    return Some(iter::successors(Some(cell), back).collect());
                }
                if next != from && passable.contains(next) && !before.contains_key(&next) {
                    before.insert(next, cell);
                    next_edge.push(next);
                }
            }
        }
        edge = next_edge;
    }
    None
}

// why: a corner has the number of the cell that follows it along both axes
fn pipe_around(cells: &Cells, lead: &[IVec2]) -> Option<Vec<IVec2>> {
    let mut next: HashMap<IVec2, IVec2> = HashMap::default();
    for cell in cells.iter() {
        let [a, b, c, d] = [IVec2::ZERO, IVec2::X, IVec2::ONE, IVec2::Y].map(|step| cell + step);
        for (from, to, outside) in [
            (a, b, IVec2::NEG_Y),
            (b, c, IVec2::X),
            (c, d, IVec2::Y),
            (d, a, IVec2::NEG_X),
        ] {
            let touches_itself = !cells.contains(cell + outside) && next.insert(from, to).is_some();
            if touches_itself {
                return None;
            }
        }
    }
    let first = *lead.first()?;
    let supply = if first.y > 0 { first } else { first + IVec2::Y };
    let back = supply + IVec2::X;
    let is_reversed = next.get(&supply) == Some(&back);
    let (start, end) = if is_reversed {
        (back, supply)
    } else {
        (supply, back)
    };
    let around = iter::successors(Some(start), |corner| next.get(corner).copied());
    let mut path: Vec<IVec2> = around.take(next.len()).collect();
    // why: another length means a second line around a hole
    if path.last() != Some(&end) {
        return None;
    }
    if is_reversed {
        path.reverse();
    }
    Some(path)
}

fn corners_only(path: &[IVec2]) -> Vec<IVec2> {
    let mut corners: Vec<IVec2> = Vec::new();
    for &point in path {
        if let [.., before, last] = corners.as_slice()
            && (last - before).perp_dot(point - last) == 0
        {
            corners.pop();
        }
        corners.push(point);
    }
    corners
}

fn rows(floor: &Cells, lead: &[IVec2], other_leads: &Cells) -> Option<Vec<IVec2>> {
    let (&entry, way_in) = lead.split_last()?;
    let first = lead.first()?;
    // why: the open end of the lead belongs to the ports
    let fan_end = first - IVec2::Y * first.y.signum();
    let apart = |gap: i32| {
        let leads = other_leads
            .iter()
            .chain(way_in.iter().copied())
            .chain([fan_end]);
        floor.without(&Cells::of(floor.area, near(leads, gap)))
    };
    let (free, passable) = (apart(2), apart(1));
    let transposed = |cells: &Cells| {
        let area = IRect::from_corners(cells.area.min.yx(), cells.area.max.yx());
        Cells::of(area, cells.iter().map(IVec2::yx))
    };
    let turned = transposed(&free);
    let trees = [JointSide::Low, JointSide::High]
        .into_iter()
        .flat_map(|side| {
            let upright = strip_trees(&turned, side).into_iter();
            (strip_trees(&free, side).into_iter()).chain(upright.map(|tree| transposed(&tree)))
        });
    trees
        .filter_map(|mut tree| {
            let way = way_to(&tree, entry, &passable)?;
            tree.extend(way.into_iter().chain(lead.iter().copied()));
            let path = pipe_around(&tree, lead)?;
            let corners = corners_only(&path);
            // why: among rows that fill the room equally well, long ones are easier to lay
            Some((path.len().saturating_sub(2 * corners.len()), corners))
        })
        .max_by_key(|(worth, _)| *worth)
        .map(|(_, corners)| corners)
}

pub(crate) fn length(path: &[Vec2]) -> f32 {
    pairs(path).map(|(from, to)| from.distance(to)).sum()
}

fn lay_sections(site: &Site, ports: Ports, counts: &[usize]) -> (Layout, Vec<usize>) {
    let loops = i32::try_from(counts.iter().sum::<usize>()).unwrap_or_default();
    let ground = &Ground::new(site, loops);
    let area = ground.free.area;
    let floor_of = |room: &HeatedRoom| {
        let inside = cells_inside(&room.outline, WALL_GAP_METERS);
        Cells::of(area, inside.filter(|cell| ground.free.contains(*cell)))
    };
    let sections: Vec<Section> = (site.rooms.iter().zip(counts).enumerate())
        .flat_map(|(room, (outline, &count))| {
            let floors = section_floors(&floor_of(outline), count).into_iter();
            floors.map(move |floor| {
                let nodes = nodes_of(&floor);
                let costs_to_floor = ground.costs_to(&nodes);
                Section {
                    room,
                    floor,
                    nodes,
                    costs_to_floor,
                }
            })
        })
        .collect();
    let mut leads = best_leads(ground, &site.rooms, &sections).unwrap_or_default();
    leads.sort_by_key(|lead| lead.path.first().map(|cell| cell.x));
    let filled: Vec<(usize, Vec<IVec2>)> = (leads.iter().enumerate())
        .filter_map(|(number, lead)| {
            let section = sections.get(lead.section)?;
            let others = leads
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != number);
            let others = others.flat_map(|(_, lead)| lead.path.iter().copied());
            let corners = rows(&section.floor, &lead.path, &Cells::of(area, others))?;
            Some((section.room, corners))
        })
        .collect();
    let count = (1..).zip(&filled).last().map_or(0, |(count, _)| count);
    let (long, short): (Vec<_>, Vec<_>) = (0..)
        .zip(filled)
        .map(|(number, (room, corners))| {
            let [supply, back] = ports(number, count);
            let away = corners.first().map_or(0, |corner| corner.y.signum());
            let fan_start = Vec2::Y * FAN_START_METERS * IVec2::new(0, away).as_vec2().y;
            let path: Vec<Vec2> = [supply, supply.with_y(0.0) + fan_start]
                .into_iter()
                .chain(corners.into_iter().map(corner_place))
                .chain([back.with_y(0.0) + fan_start, back])
                .collect();
            (room, path)
        })
        .partition(|(_, path)| length(path) > LONGEST_LOOP_METERS);
    let loops: Vec<Vec<Vec2>> = short.into_iter().map(|(_, path)| path).collect();
    let pipes = (loops.iter())
        .flat_map(|path| pairs(path).flat_map(|(from, to)| points_along(from, to, CELL_METERS)));
    let pipes = pipes.map(|point| (point / CELL_METERS).round().as_ivec2());
    let warm = Cells::of(area, near(pipes, WARM_CELLS_FROM_PIPE));
    let is_cold = |room: &&HeatedRoom| {
        let (warm, cold): (Vec<_>, Vec<_>) =
            cells_inside(&room.outline, 0.0).partition(|cell| warm.contains(*cell));
        cold.len() > warm.len()
    };
    let layout = Layout {
        cold_rooms: (site.rooms.iter().filter(is_cold))
            .map(|room| room.name.clone())
            .collect(),
        loops,
    };
    (layout, long.into_iter().map(|(room, _)| room).collect())
}

pub(crate) fn lay(site: &Site, ports: Ports) -> Layout {
    let least_count = |room: &HeatedRoom| {
        let corners = room.outline.points().iter();
        let to_room = corners
            .map(|corner| corner.abs().element_sum())
            .reduce(f32::min);
        let for_rows = LONGEST_LOOP_METERS - 2.0 * to_room.unwrap_or_default();
        let meters = room.outline.area() / ROW_SPACING_METERS;
        (1_u8..=10)
            .find(|&count| meters / f32::from(count) <= for_rows)
            .map_or(1, usize::from)
    };
    let mut counts: Vec<usize> = site.rooms.iter().map(least_count).collect();
    let mut round = 1;
    loop {
        let (layout, long) = lay_sections(site, ports, &counts);
        // why: a loop that stays too long is left out, and its room is reported as cold
        if long.is_empty() || round == SPLITTING_ROUNDS {
            return layout;
        }
        for (room, count) in counts.iter_mut().enumerate() {
            *count += usize::from(long.contains(&room));
        }
        round += 1;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{outline::rectangle, placement::at_level, tube};

    fn lay_in(rooms: &[(&str, &Outline)], uprights: &[Upright]) -> Layout {
        let rooms: Vec<HeatedRoom> = (rooms.iter())
            .map(|(name, outline)| HeatedRoom {
                name: (*name).into(),
                outline: (*outline).clone(),
            })
            .collect();
        let site = Site {
            foundation: rectangle(Vec2::new(-8.0, -0.4), Vec2::new(8.0, 12.0)),
            rooms,
            uprights: uprights.to_vec(),
        };
        lay(&site, |number, loops| {
            let x = (f32::from(number) - f32::from(loops) / 2.0) * 0.05;
            [Vec2::new(x, 0.02), Vec2::new(x + 0.025, -0.02)]
        })
    }

    fn in_space(path: &[Vec2]) -> Vec<Vec3> {
        path.iter().map(|point| at_level(*point, 0.0)).collect()
    }

    #[test]
    fn rows_leave_out_a_pipe_that_comes_up_through_the_floor() {
        let room = rectangle(Vec2::new(-2.0, -0.05), Vec2::new(2.0, 4.0));
        let at = Vec2::new(0.4, 2.3);
        let layout = lay_in(&[("Room", &room)], &[Upright { at, radius: 0.055 }]);
        assert_eq!(layout.cold_rooms, [""; 0]);
        let drain = [at_level(at, -1.0), at_level(at, 1.0)];
        for path in &layout.loops {
            let gap = tube::nearest(&in_space(path), &drain).unwrap().distance;
            assert!(
                gap > 0.055 + UPRIGHT_GAP_METERS + PIPE_RADIUS_METERS - 1e-4,
                "{gap}"
            );
            assert!(gap < 0.3, "{gap}");
        }
    }

    #[test]
    fn rows_reach_both_arms_of_a_room_with_a_corner() {
        let corners = [
            (-2.0, -0.05),
            (2.0, -0.05),
            (2.0, 6.0),
            (0.5, 6.0),
            (0.5, 2.0),
            (-2.0, 2.0),
        ];
        let room = Outline::new(corners.map(Vec2::from).to_vec());
        let layout = lay_in(&[("Room", &room)], &[]);
        assert_eq!(layout.loops.len(), 1);
        let path = in_space(&layout.loops[0]);
        for end in [Vec2::new(1.8, 5.8), Vec2::new(-1.8, 1.8)] {
            let end = at_level(end, 0.0);
            let gap = tube::nearest(&path, &[end, end + Vec3::Y])
                .unwrap()
                .distance;
            assert!(gap < 0.2, "{end}: {gap}");
        }
    }

    #[test]
    fn a_large_room_gets_more_loops_instead_of_longer_ones() {
        let room = rectangle(Vec2::new(-6.0, 1.0), Vec2::new(6.0, 8.0));
        let layout = lay_in(&[("Hall", &room)], &[]);
        assert_eq!(layout.cold_rooms, [""; 0]);
        assert!(layout.loops.len() >= 5);
        for path in &layout.loops {
            assert!(length(path) <= LONGEST_LOOP_METERS);
        }
    }

    #[test]
    fn a_room_that_no_lead_can_reach_is_reported() {
        let near = rectangle(Vec2::new(-2.0, -0.05), Vec2::new(2.0, 4.0));
        let outside = rectangle(Vec2::new(20.0, 0.0), Vec2::new(23.0, 3.0));
        let layout = lay_in(&[("Near", &near), ("Outside", &outside)], &[]);
        assert_eq!(layout.cold_rooms, ["Outside"]);
        assert_eq!(layout.loops.len(), 1);
    }
}
