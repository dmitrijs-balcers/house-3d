use crate::{
    geometry::{
        mesh::{grid_triangles, triangle_mesh},
        outline::merged,
        polygon::pairs,
    },
    land::{
        foliage::{Cell, Dice},
        survey::Tree,
    },
};
use bevy::prelude::*;
use std::f32::consts::TAU;

const GOLDEN_ANGLE_RADIANS: f32 = 2.399_963;
const TRUNK_SIDES: u8 = 8;
const TRUNK_RINGS: u8 = 14;
const DISTANT_TRUNK_SIDES: u8 = 5;
const DISTANT_TRUNK_RINGS: u8 = 6;
const BRANCHES_PER_DISTANT_BRANCH: u8 = 4;
const BRANCH_SIDES: u8 = 3;
const TRUNK_RADIUS_PER_CROWN: f32 = 0.026;
// why: the foot goes a little into the ground, which may slope
const BURIED_SHARE: f32 = 0.02;
const BARK_REPEAT_METERS: f32 = 1.6;
const TALL_TREE_METERS: f32 = 12.0;
const LOW_TREE_METERS: f32 = 8.0;
const BARE_TRUNK_SHARE: f32 = 0.5;
const SLENDER_CROWN_SHARE: f32 = 0.33;
const HULL_SUBDIVISIONS: u32 = 1;
const BIRCH_BRANCH_COLOR: Vec3 = Vec3::new(0.16, 0.11, 0.09);
const BUSH_SPRAYS: u8 = 10;

// why: fewer but larger twigs keep a distant crown as dense as a near one
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detail {
    #[default]
    Near,
    Distant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Species {
    Pine,
    Spruce,
    Birch,
    Broadleaf,
}

impl Species {
    // why: a scan holds no species, so the shape decides, by what grows in Latvian forests
    pub(crate) fn guess(tree: &Tree) -> Self {
        let bare = tree.crown_start / tree.height;
        let slender = tree.crown / tree.height < SLENDER_CROWN_SHARE;
        if tree.height >= TALL_TREE_METERS && bare >= BARE_TRUNK_SHARE {
            Self::Pine
        } else if slender {
            Self::Spruce
        } else if tree.height >= LOW_TREE_METERS {
            Self::Birch
        } else {
            Self::Broadleaf
        }
    }

    // why: 0 is the lowest branch and 1 is the top of the tree, and the widest place has a radius of 1
    fn crown_radius(self, up: f32) -> f32 {
        let egg = |widest: f32, foot: f32| {
            if up < widest {
                foot.lerp(1.0, (up / widest).sqrt())
            } else {
                (1.0 - ((up - widest) / (1.0 - widest)).powi(2)).sqrt()
            }
        };
        match self {
            Self::Pine => egg(0.4, 0.55),
            Self::Spruce => (1.0 - up).powf(0.9) * (0.75 + up * 2.5).min(1.0),
            Self::Birch => egg(0.3, 0.5).powf(1.3),
            Self::Broadleaf => egg(0.42, 0.5),
        }
    }

    fn branches(self) -> u8 {
        match self {
            Self::Pine => 42,
            Self::Spruce => 120,
            Self::Birch => 60,
            Self::Broadleaf => 55,
        }
    }

    fn branch_rise(self, up: f32) -> f32 {
        match self {
            Self::Pine => 0.1.lerp(0.9, up),
            Self::Spruce => (-0.45).lerp(0.35, up),
            Self::Birch => 0.8.lerp(1.6, up),
            Self::Broadleaf => 0.5.lerp(1.3, up),
        }
    }

    fn twig(self) -> Cell {
        match self {
            Self::Pine => Cell::PineTuft,
            Self::Spruce => Cell::SpruceTwig,
            Self::Birch => Cell::BirchTwig,
            Self::Broadleaf => Cell::BroadleafTwig,
        }
    }

    // why: shares no factor with the cards of a tuft or twig, so that all their directions stay in the crown
    fn twigs_per_distant_twig(self) -> u16 {
        match self {
            Self::Pine => 4,
            Self::Spruce | Self::Birch | Self::Broadleaf => 3,
        }
    }

    fn bark(self) -> Cell {
        match self {
            Self::Birch => Cell::BirchBark,
            Self::Pine | Self::Spruce | Self::Broadleaf => Cell::RoughBark,
        }
    }

    fn trunk_color(self, up: f32) -> Vec3 {
        let (foot, top, change) = match self {
            // why: old pines are gray-brown below and orange where the bark is thin
            Self::Pine => (
                Vec3::new(0.20, 0.14, 0.10),
                Vec3::new(0.62, 0.27, 0.11),
                0.3..0.55,
            ),
            Self::Spruce => (
                Vec3::new(0.19, 0.13, 0.10),
                Vec3::new(0.23, 0.15, 0.10),
                0.0..1.0,
            ),
            Self::Birch => (
                Vec3::new(0.62, 0.60, 0.56),
                Vec3::new(0.50, 0.42, 0.35),
                0.5..0.9,
            ),
            Self::Broadleaf => (
                Vec3::new(0.18, 0.15, 0.12),
                Vec3::new(0.20, 0.16, 0.12),
                0.0..1.0,
            ),
        };
        let share = (up - change.start) / (change.end - change.start);
        foot.lerp(top, share.clamp(0.0, 1.0))
    }
}

pub(crate) struct Shape {
    species: Species,
    height: f32,
    crown: f32,
    crown_start: f32,
}

const fn shape(species: Species, height: f32, crown: f32, crown_start: f32) -> Shape {
    Shape {
        species,
        height,
        crown,
        crown_start,
    }
}

pub(crate) const SHAPES: [Shape; 11] = [
    shape(Species::Pine, 26.0, 8.0, 13.0),
    shape(Species::Pine, 27.0, 8.0, 16.0),
    shape(Species::Pine, 27.0, 8.0, 19.0),
    shape(Species::Spruce, 24.0, 5.6, 1.5),
    shape(Species::Spruce, 25.0, 6.0, 9.0),
    shape(Species::Spruce, 7.0, 2.2, 0.3),
    shape(Species::Birch, 23.0, 7.8, 9.5),
    shape(Species::Birch, 21.0, 7.5, 5.0),
    shape(Species::Birch, 10.0, 4.6, 1.8),
    shape(Species::Broadleaf, 6.0, 4.2, 0.6),
    shape(Species::Broadleaf, 6.0, 4.0, 2.2),
];

impl Shape {
    pub(crate) fn difference(&self, tree: &Tree) -> f32 {
        if self.species != Species::guess(tree) {
            return f32::INFINITY;
        }
        let bare = self.crown_start / self.height - tree.crown_start / tree.height;
        bare.abs() + (self.height / tree.height).ln().abs() / 2.0
    }

    fn seed(&self) -> u32 {
        (self.height * 31.0 + self.crown_start * 17.0).to_bits()
    }

    fn up(&self, height: f32) -> f32 {
        ((height - self.crown_start) / (self.height - self.crown_start)).clamp(0.0, 1.0)
    }

    fn trunk_radius(&self, height: f32) -> f32 {
        let left = (1.0 - height / self.height).max(0.02);
        let flare = 0.35 * (-height * 2.0).exp();
        self.crown * TRUNK_RADIUS_PER_CROWN * (left.powf(0.8) + flare)
    }

    // why: no trunk is quite straight
    fn trunk_place(&self, height: f32) -> Vec3 {
        let sway = self.crown * 0.03 * (height / self.height * 5.0).sin();
        Vec3::new(sway, height, sway * 0.6)
    }

    // why: 1 m high and wide, so that the size of a tree is the scale of its entity
    pub(crate) fn grown(&self, detail: Detail) -> Plant {
        let mut plant = Plant {
            detail,
            ..default()
        };
        let mut dice = Dice::new(self.seed());
        self.grow_trunk(&mut plant);
        for number in 0..self.species.branches() {
            self.grow_branch(&mut plant, &mut dice, number);
        }
        self.grow_tip(&mut plant);
        plant.fit();
        plant
    }

    fn grow_trunk(&self, plant: &mut Plant) {
        let (rings, sides) = match plant.detail {
            Detail::Near => (TRUNK_RINGS, TRUNK_SIDES),
            Detail::Distant => (DISTANT_TRUNK_RINGS, DISTANT_TRUNK_SIDES),
        };
        let rings: Vec<(Vec3, f32)> = (0..=rings)
            .map(|ring| {
                let share = f32::from(ring) / f32::from(rings);
                let height = (share * (1.0 + BURIED_SHARE) - BURIED_SHARE) * self.height * 0.97;
                (self.trunk_place(height), self.trunk_radius(height))
            })
            .collect();
        plant.add_wood(&rings, sides, self.species.bark(), |height| {
            self.species.trunk_color(height / self.height)
        });
    }

    fn grow_branch(&self, plant: &mut Plant, dice: &mut Dice, number: u8) {
        let share = (f32::from(number) + dice.roll()) / f32::from(self.species.branches());
        // why: the narrow top needs fewer branches than the wide middle
        let up = 1.0 - (1.0 - share).powf(0.75);
        let turn = f32::from(number) * GOLDEN_ANGLE_RADIANS + dice.between(-0.3..0.3);
        let depth = self.height - self.crown_start;
        let widest = self.crown / 2.0;
        let uneven = match self.species {
            Species::Spruce => dice.between(0.85..1.0),
            Species::Pine => dice.between(0.45..1.0),
            Species::Birch | Species::Broadleaf => dice.between(0.6..1.0),
        };
        let reach = self.species.crown_radius(up) * widest * uneven;
        let outward = Quat::from_rotation_y(turn) * Vec3::X;
        let end_height = self.crown_start + up * depth;
        let foot_height = (end_height - reach * self.species.branch_rise(up))
            // why: clamp panics for a tree whose crown starts above its top
            .max(self.crown_start * 0.92)
            .min(self.height * 0.97);
        let foot = self.trunk_place(foot_height);
        let end = self.trunk_place(end_height) + outward * reach;
        let color = match self.species {
            // why: only the trunk of a birch is white
            Species::Birch => BIRCH_BRANCH_COLOR,
            Species::Pine | Species::Spruce | Species::Broadleaf => {
                self.species.trunk_color(foot_height / self.height) * 0.8
            }
        };
        let thick = (self.trunk_radius(foot_height) * 0.45).min(reach * 0.03);
        let has_wood = match plant.detail {
            Detail::Near => true,
            Detail::Distant => number.is_multiple_of(BRANCHES_PER_DISTANT_BRANCH),
        };
        if has_wood {
            plant.add_wood(
                &[(foot, thick), (end, thick * 0.3)],
                BRANCH_SIDES,
                Cell::RoughBark,
                |_| color,
            );
        }
        self.grow_twigs(plant, dice, foot, end);
    }

    fn grow_twigs(&self, plant: &mut Plant, dice: &mut Dice, foot: Vec3, end: Vec3) {
        let along = (end - foot).normalize_or(Vec3::Y);
        let sideways = along.cross(Vec3::Y).normalize_or(Vec3::X);
        let length = foot.distance(end);
        let crown = self.crown;
        match self.species {
            Species::Pine => {
                for place in [0.55, 0.8, 1.0] {
                    let size = crown * dice.between(0.13..0.21);
                    let spread = sideways * dice.between(-0.12..0.12) * crown;
                    let middle = foot.lerp(end, place) + spread;
                    self.add_tuft(plant, dice, middle, size);
                }
            }
            Species::Spruce => {
                let size = (length * 1.05).max(crown * 0.09);
                let middle = foot.lerp(end, 0.55);
                let droop = Vec3::NEG_Y * dice.between(0.05..0.3);
                let (level, hanging) = ((along + droop).normalize(), size * 0.36);
                self.add_crown_twig(plant, middle, level * size * 0.55, sideways * hanging);
                let down = (Vec3::NEG_Y + along * 0.4).normalize();
                let below = middle + Vec3::NEG_Y * size * 0.08;
                self.add_crown_twig(plant, below, level * size * 0.5, down * hanging * 0.7);
            }
            Species::Birch | Species::Broadleaf => {
                let hang = if self.species == Species::Birch {
                    0.9
                } else {
                    0.1
                };
                for place in [0.45, 0.65, 0.85, 1.0] {
                    let size = crown * dice.between(0.12..0.19);
                    let random = Vec3::new(
                        dice.between(-1.0..1.0),
                        dice.between(-0.6..0.6),
                        dice.between(-1.0..1.0),
                    );
                    let middle = foot.lerp(end, place) + random * crown * 0.07;
                    let hanging =
                        (along * 0.5 + random * 0.7 + Vec3::NEG_Y * hang).normalize_or(along);
                    let across = hanging.cross(random.yzx()).normalize_or(sideways);
                    self.add_crown_twig(plant, middle, hanging * size, across * size);
                    let other = hanging.cross(across);
                    self.add_crown_twig(plant, middle, hanging * size, other * size);
                }
            }
        }
    }

    fn add_tuft(&self, plant: &mut Plant, dice: &mut Dice, middle: Vec3, size: f32) {
        let turn = Quat::from_euler(
            EulerRot::YXZ,
            dice.between(0.0..TAU),
            dice.between(-0.4..0.4),
            dice.between(-0.4..0.4),
        );
        let flat = 0.62;
        for (along, across) in [
            (Vec3::X, Vec3::Z),
            (Vec3::Y * flat, Vec3::X),
            (Vec3::Y * flat, Vec3::Z),
        ] {
            self.add_crown_twig(plant, middle, turn * along * size, turn * across * size);
        }
    }

    fn add_crown_twig(&self, plant: &mut Plant, middle: Vec3, along: Vec3, across: Vec3) {
        let twigs_per_card = match plant.detail {
            Detail::Near => 1,
            Detail::Distant => self.species.twigs_per_distant_twig(),
        };
        if plant.crown_twigs.is_multiple_of(twigs_per_card) {
            let larger = f32::from(twigs_per_card).sqrt();
            self.add_twig(plant, middle, along * larger, across * larger);
        }
        plant.crown_twigs += 1;
    }

    fn grow_tip(&self, plant: &mut Plant) {
        let size = match self.species {
            Species::Pine => self.crown * 0.14,
            Species::Spruce => self.crown * 0.12,
            Species::Birch | Species::Broadleaf => self.crown * 0.15,
        };
        let middle = self.trunk_place(self.height - size);
        for across in [Vec3::X, Vec3::Z] {
            self.add_twig(plant, middle, Vec3::Y * size, across * size * 0.6);
        }
    }

    fn add_twig(&self, plant: &mut Plant, middle: Vec3, along: Vec3, across: Vec3) {
        let depth = self.height - self.crown_start;
        let heart = self.trunk_place(self.crown_start + depth * 0.35);
        let shade = |corner: Vec3| {
            let up = self.up(corner.y);
            let widest = self.crown / 2.0 * self.species.crown_radius(up).max(0.15);
            let out = (corner.xz().distance(self.trunk_place(corner.y).xz()) / widest).min(1.0);
            // why: light rarely reaches the inside and the bottom of a crown
            0.4 + 0.4 * out * out + 0.2 * up
        };
        let size = Vec3::new(self.crown / 2.0, depth * 0.65, self.crown / 2.0);
        plant.add_card(
            self.species.twig(),
            middle,
            along,
            across,
            shade,
            |corner| {
                // why: a crown lit as one round body looks soft, while single flat twigs would glitter
                ((corner - heart) / size + Vec3::Y * 0.35).normalize_or(Vec3::Y)
            },
        );
    }

    // why: a click between two twigs must still hit the tree, and a simple shape is quick to test
    pub(crate) fn hull(&self) -> Result<Mesh> {
        let start = self.crown_start / self.height;
        let trunk = Cylinder::new(0.05, 1.0).mesh().resolution(6).build();
        let half_depth = (1.0 - start) / 2.0;
        let crown = Sphere::new(1.0).mesh().ico(HULL_SUBDIVISIONS)?;
        let parts = [
            trunk.translated_by(Vec3::Y * 0.5),
            crown
                .scaled_by(Vec3::new(0.5, half_depth, 0.5))
                .translated_by(Vec3::Y * (start + half_depth)),
        ];
        merged(parts.into_iter())?.ok_or_else(|| "a tree needs parts".into())
    }
}

// why: 1 m high with a radius of 1 m, and the seed keeps neighboring bushes from looking the same
pub(crate) fn bush(seed: u32) -> Plant {
    let mut plant = Plant::default();
    let mut dice = Dice::new(seed);
    for number in 0..BUSH_SPRAYS {
        let turn = Quat::from_rotation_y(f32::from(number) * GOLDEN_ANGLE_RADIANS);
        let lean = dice.between(0.5..1.6);
        let along = (turn * Vec3::X * lean + Vec3::Y).normalize() * dice.between(0.35..0.5);
        let across = turn * Vec3::new(0.0, dice.between(-0.3..0.3), 1.0) * 0.5;
        let middle = along * 0.8 + turn * Vec3::X * dice.between(-0.2..0.3);
        plant.add_card(
            Cell::BroadleafTwig,
            middle,
            along,
            across,
            |corner| 0.45 + 0.5 * corner.y.clamp(0.0, 1.0),
            |corner| (corner + Vec3::Y * 0.5).normalize_or(Vec3::Y),
        );
    }
    plant
}

#[derive(Default)]
pub(crate) struct Plant {
    detail: Detail,
    crown_twigs: u16,
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    colors: Vec<Vec4>,
    indices: Vec<u32>,
    shadow_positions: Vec<Vec3>,
}

impl Plant {
    fn next_corner(&self) -> u32 {
        u32::try_from(self.positions.len()).unwrap_or(u32::MAX)
    }

    fn add_corner(
        &mut self,
        position: Vec3,
        shadow_position: Vec3,
        normal: Vec3,
        uv: Vec2,
        color: Vec3,
    ) {
        self.positions.push(position);
        self.shadow_positions.push(shadow_position);
        self.normals.push(normal);
        self.uvs.push(uv);
        self.colors.push(color.extend(1.0));
    }

    fn add_card(
        &mut self,
        cell: Cell,
        middle: Vec3,
        along: Vec3,
        across: Vec3,
        shade: impl Fn(Vec3) -> f32,
        normal: impl Fn(Vec3) -> Vec3,
    ) {
        let first = self.next_corner();
        // why: the shadow is a diamond, which covers about as much as the leaves of the twig
        for (u, v, to_shadow) in [
            (0.0, 0.0, -along),
            (1.0, 0.0, across),
            (1.0, 1.0, along),
            (0.0, 1.0, -across),
        ] {
            let corner = middle + across * (u * 2.0 - 1.0) + along * (v * 2.0 - 1.0);
            let color = Vec3::splat(shade(corner));
            let uv = cell.uv(Vec2::new(u, v));
            self.add_corner(corner, middle + to_shadow, normal(corner), uv, color);
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }

    fn add_wood(
        &mut self,
        rings: &[(Vec3, f32)],
        sides: u8,
        bark: Cell,
        color: impl Fn(f32) -> Vec3,
    ) {
        for ((from, thick), (to, thin)) in pairs(rings) {
            let first = self.next_corner();
            let turn = Quat::from_rotation_arc(Vec3::Y, (to - from).normalize_or(Vec3::Y));
            // why: the atlas cannot repeat, so a long piece stretches the bark instead
            let v = (from.distance(to) / BARK_REPEAT_METERS).min(1.0);
            for (middle, radius, v) in [(from, thick, 0.0), (to, thin, v)] {
                for side in 0..=sides {
                    let share = f32::from(side) / f32::from(sides);
                    let outward = turn * Quat::from_rotation_y(share * TAU) * Vec3::X;
                    let uv = bark.uv(Vec2::new(share, v));
                    let place = middle + outward * radius;
                    self.add_corner(place, place, outward, uv, color(middle.y));
                }
            }
            let triangles = grid_triangles(2, u32::from(sides) + 1);
            self.indices
                .extend(triangles.into_iter().map(|corner| first + corner));
        }
    }

    // why: as in the import of the scan, this is the width of a circle that covers as much ground
    fn crown_width(&self) -> f32 {
        const DIRECTIONS: u8 = 32;
        let squares = (0..DIRECTIONS).map(|direction| {
            let middle = Vec2::from_angle(f32::from(direction) / f32::from(DIRECTIONS) * TAU);
            let places = self.shadow_positions.iter().map(|position| position.xz());
            let in_sector = places
                .filter(|place| middle.angle_to(*place).abs() <= TAU / 2.0 / f32::from(DIRECTIONS));
            let farthest = in_sector.map(Vec2::length_squared);
            farthest.fold(f32::EPSILON, f32::max)
        });
        2.0 * (squares.sum::<f32>() / f32::from(DIRECTIONS)).sqrt()
    }

    // why: a twig may rise above the top of the trunk, but the height of the tree was measured
    fn fit(&mut self) {
        let crown = self.crown_width();
        let tops = self.positions.iter().map(|position| position.y);
        let size = Vec3::new(crown, tops.fold(f32::EPSILON, f32::max), crown);
        for position in self.positions.iter_mut().chain(&mut self.shadow_positions) {
            *position /= size;
        }
        for normal in &mut self.normals {
            // why: the scale of the entity turns the normals back to those of the full tree
            *normal = (*normal * size).normalize_or(Vec3::Y);
        }
    }

    // why: finding the gaps between leaves for every shadow takes most of the time of a frame
    pub(crate) fn shadow_mesh(&self) -> Mesh {
        triangle_mesh(self.shadow_positions.clone(), self.indices.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals.clone())
    }

    pub(crate) fn mesh(self) -> Mesh {
        triangle_mesh(self.positions, self.indices)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(height: f32, crown: f32, crown_start: f32) -> Tree {
        Tree {
            at: Vec2::ZERO,
            height,
            crown,
            crown_start,
        }
    }

    #[test]
    fn shape_of_a_tree_tells_its_species() {
        for (tree, expected) in [
            (tree(27.0, 8.0, 16.0), Species::Pine),
            (tree(24.0, 5.5, 2.0), Species::Spruce),
            (tree(22.0, 8.5, 7.0), Species::Birch),
            (tree(5.0, 3.5, 0.0), Species::Broadleaf),
            (tree(4.0, 1.0, 0.0), Species::Spruce),
        ] {
            assert_eq!(Species::guess(&tree), expected, "{tree:?}");
            assert!(SHAPES.iter().any(|shape| shape.difference(&tree) < 1.0));
        }
    }

    #[test]
    fn tree_models_are_one_meter_high_and_wide_and_pines_have_a_bare_trunk() {
        // why: the larger twigs of a distant tree reach a little farther out and hang a little lower
        let details = [(Detail::Near, 0.75, 0.1), (Detail::Distant, 0.8, 0.15)];
        for (shape, (detail, farthest, hanging)) in SHAPES
            .iter()
            .flat_map(|shape| details.map(|detail| (shape, detail)))
        {
            let mesh = shape.grown(detail).mesh();
            let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            let positions = positions.as_float3().unwrap();
            let top = positions.iter().map(|place| place[1]).reduce(f32::max);
            assert!((top.unwrap() - 1.0).abs() < 1e-3, "{top:?}");
            let reach = positions.iter().map(|place| place[0].hypot(place[2]));
            let reach = reach.reduce(f32::max).unwrap();
            // why: the longest twigs reach out of a round crown of the measured size
            assert!(
                (0.5..farthest).contains(&reach),
                "{:?} {reach}",
                shape.species
            );
            let start = shape.crown_start / shape.height;
            let twigs_below = positions
                .iter()
                .filter(|place| place[1] < start - hanging && place[0].hypot(place[2]) > 0.1);
            // why: the twigs of the other species may hang far below their branches
            if shape.species == Species::Pine {
                assert_eq!(twigs_below.count(), 0, "{start}");
            }
        }
    }
}
