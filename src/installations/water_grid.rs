use crate::geometry::{outline::Outline, placement::at_level};
use bevy::{
    math::{IVec2, IVec3},
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use std::{cmp::Reverse, collections::BinaryHeap, iter};

pub(crate) const PITCH_METERS: f32 = 0.05;
// why: below the heating pipes, which are about 0.06 m deep, and above the lower steel of the concrete
const LEVELS_METERS: [f32; 2] = [-0.105, -0.155];
const FROM_EDGE_METERS: f32 = 0.08;
// why: in steps of the grid, so that a detour of 0.4 m is better than one more bend
const TURN_COST: i32 = 8;
// why: pipes along plan y run above pipes along plan x, or two of them on both levels would block the way of a third
const WRONG_LEVEL_COST: i32 = 3;
const DIRECTIONS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Z,
    IVec3::NEG_Z,
    IVec3::Y,
    IVec3::NEG_Y,
];

// why: a node is the step along plan x, the number of the level and the step along plan y
type Node = IVec3;
type State = (Node, IVec3);

// why: each pipe takes its nodes, so no later pipe can touch it
pub(crate) struct WaterGrid<'a> {
    origin: Vec2,
    foundation: &'a Outline,
    taken: HashSet<Node>,
}

impl<'a> WaterGrid<'a> {
    pub(crate) fn new(origin: Vec2, foundation: &'a Outline) -> Self {
        Self {
            origin,
            foundation,
            taken: HashSet::default(),
        }
    }

    fn node(&self, point: Vec2) -> Node {
        let steps = ((point - self.origin) / PITCH_METERS).round().as_ivec2();
        IVec3::new(steps.x, 0, steps.y)
    }

    fn place(&self, node: Node) -> Option<Vec3> {
        let level = LEVELS_METERS.get(usize::try_from(node.y).ok()?)?;
        let steps = IVec2::new(node.x, node.z).as_vec2();
        Some(at_level(self.origin + steps * PITCH_METERS, *level))
    }

    pub(crate) fn reserve(&mut self, point: Vec2) {
        self.taken.insert(self.node(point));
    }

    pub(crate) fn avoid(&mut self, upright_pipe: Vec2, distance: f32) {
        let middle = self.node(upright_pipe);
        let reach = iter::successors(Some(0), |steps| Some(steps + 1))
            .find(|&steps: &i16| f32::from(steps) * PITCH_METERS > distance)
            .map_or(0, i32::from);
        for x in -reach..=reach {
            for z in -reach..=reach {
                for level in (0..).take(LEVELS_METERS.len()) {
                    let node = middle + IVec3::new(x, level, z);
                    let is_near = self
                        .place(node)
                        .is_some_and(|place| place.xz().distance(upright_pipe) < distance);
                    if is_near {
                        self.taken.insert(node);
                    }
                }
            }
        }
    }

    fn is_free(&self, node: Node) -> bool {
        !self.taken.contains(&node)
            && self.place(node).is_some_and(|place| {
                self.foundation.contains(place.xz())
                    && self.foundation.distance_to(place.xz()) >= FROM_EDGE_METERS
            })
    }

    pub(crate) fn route(&mut self, from: Vec2, to: Vec2) -> Option<Vec<Vec3>> {
        let nodes = self.shortest(self.node(from), self.node(to))?;
        self.taken.extend(&nodes);
        let places = nodes.iter().filter_map(|&node| self.place(node));
        let [top, _] = LEVELS_METERS;
        // why: ends lie beside the grid, so small square steps lead there
        let step_to = |end: Vec2, node: Option<&Node>| -> Vec<Vec3> {
            let corner = node
                .and_then(|&node| self.place(node))
                .map(|place| place.with_z(end.y));
            iter::once(at_level(end, top)).chain(corner).collect()
        };
        let mut last = step_to(to, nodes.last());
        last.reverse();
        let path: Vec<Vec3> = step_to(from, nodes.first())
            .into_iter()
            .chain(places)
            .chain(last)
            .collect();
        Some(without_points_on_the_way(&path))
    }

    fn shortest(&self, start: Node, goal: Node) -> Option<Vec<Node>> {
        let least_left = |node: Node| {
            let steps = (goal - node).abs();
            let turns = if steps.x > 0 && steps.z > 0 {
                TURN_COST
            } else {
                0
            };
            steps.element_sum() + turns
        };
        let first: State = (start, IVec3::ZERO);
        let mut costs: HashMap<State, i32> = HashMap::default();
        let mut before: HashMap<State, State> = HashMap::default();
        let mut open = BinaryHeap::from([(
            Reverse(least_left(start)),
            0,
            start.to_array(),
            first.1.to_array(),
        )]);
        costs.insert(first, 0);
        while let Some((_, cost, node, direction)) = open.pop() {
            let state = (Node::from(node), IVec3::from(direction));
            let (node, direction) = state;
            if costs.get(&state).is_some_and(|&best| best < cost) {
                continue;
            }
            if node == goal {
                let mut path: Vec<Node> =
                    iter::successors(Some(state), |state| before.get(state).copied())
                        .map(|(node, _)| node)
                        .collect();
                path.reverse();
                return Some(path);
            }
            for turned in DIRECTIONS {
                let next = (node + turned, turned);
                if turned == -direction || (next.0 != goal && !self.is_free(next.0)) {
                    continue;
                }
                let turn = if turned == direction || direction == IVec3::ZERO {
                    0
                } else {
                    TURN_COST
                };
                let is_on_wrong_level =
                    (turned.x != 0 && node.y == 0) || (turned.z != 0 && node.y != 0);
                let level = if is_on_wrong_level {
                    WRONG_LEVEL_COST
                } else {
                    0
                };
                let next_cost = cost + 1 + turn + level;
                if costs.get(&next).is_none_or(|&best| next_cost < best) {
                    costs.insert(next, next_cost);
                    before.insert(next, state);
                    open.push((
                        Reverse(next_cost + least_left(next.0)),
                        next_cost,
                        next.0.to_array(),
                        turned.to_array(),
                    ));
                }
            }
        }
        None
    }
}

fn without_points_on_the_way(path: &[Vec3]) -> Vec<Vec3> {
    let mut corners: Vec<Vec3> = Vec::new();
    for &point in path {
        if let [.., before, last] = corners.as_slice()
            && (last - before).cross(point - last).length() < 1e-6
        {
            corners.pop();
        }
        corners.push(point);
    }
    corners
}
