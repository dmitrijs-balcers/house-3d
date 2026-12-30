use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::{f32::consts::TAU, ops::Range};

const CELL_PIXELS: u32 = 512;
const CELLS: UVec2 = UVec2::new(3, 2);
// why: smaller mipmaps mix neighboring pixels, so no plant part may use the pixels near the border of its cell
const BORDER_PIXELS: f32 = 16.0;
const SMALLEST_MIPMAP: f32 = 4.0;
const CELL: f32 = 512.0;
const PALE: Vec3 = Vec3::splat(0.85);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cell {
    PineTuft,
    SpruceTwig,
    BirchTwig,
    BroadleafTwig,
    RoughBark,
    BirchBark,
}

impl Cell {
    const ALL: [Self; 6] = [
        Self::PineTuft,
        Self::SpruceTwig,
        Self::BirchTwig,
        Self::BroadleafTwig,
        Self::RoughBark,
        Self::BirchBark,
    ];

    fn corner(self) -> UVec2 {
        match self {
            Self::PineTuft => UVec2::new(0, 0),
            Self::SpruceTwig => UVec2::new(1, 0),
            Self::BirchTwig => UVec2::new(2, 0),
            Self::BroadleafTwig => UVec2::new(0, 1),
            Self::RoughBark => UVec2::new(1, 1),
            Self::BirchBark => UVec2::new(2, 1),
        }
    }

    pub(crate) fn uv(self, place: Vec2) -> Vec2 {
        let border = Vec2::splat(BORDER_PIXELS / CELL);
        let inside = border + place * (1.0 - 2.0 * border);
        (self.corner().as_vec2() + inside) / CELLS.as_vec2()
    }

    fn leaf_color(self) -> Vec3 {
        match self {
            Self::PineTuft => Vec3::new(0.38, 0.44, 0.31),
            Self::SpruceTwig => Vec3::new(0.27, 0.34, 0.24),
            Self::BirchTwig => Vec3::new(0.43, 0.50, 0.29),
            Self::BroadleafTwig => Vec3::new(0.38, 0.46, 0.26),
            Self::RoughBark | Self::BirchBark => Vec3::ONE,
        }
    }

    fn tint(self, palette: Palette) -> Vec3 {
        match (palette, self) {
            (Palette::Natural, _) | (Palette::Pale, Self::RoughBark | Self::BirchBark) => Vec3::ONE,
            (Palette::Pale, twig) => PALE / twig.leaf_color(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Palette {
    Natural,
    // why: a pale plant takes the color of its material, while green times red would be nearly black
    Pale,
}

pub(crate) struct Dice(u32);

impl Dice {
    pub(crate) fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    pub(crate) fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f32::from(u16::try_from(self.0 >> 16).unwrap_or_default()) / f32::from(u16::MAX)
    }

    pub(crate) fn between(&mut self, range: Range<f32>) -> f32 {
        range.start.lerp(range.end, self.roll())
    }
}

#[derive(Clone, Copy)]
enum Blade {
    Needle,
    Leaf,
}

struct Painting {
    border: f32,
    colors: Vec<Vec3>,
    cover: Vec<f32>,
}

impl Painting {
    fn new(background: Vec3) -> Self {
        let pixels = usize::try_from(CELL_PIXELS * CELL_PIXELS).unwrap_or_default();
        Self {
            border: BORDER_PIXELS,
            colors: vec![background; pixels],
            cover: vec![0.0; pixels],
        }
    }

    fn draw(&mut self, blade: Blade, from: Vec2, to: Vec2, half_width: f32, color: Vec3) {
        let reach = Vec2::splat(half_width + 1.0);
        let low = (from.min(to) - reach).max(Vec2::splat(self.border));
        let high = (from.max(to) + reach).min(Vec2::splat(CELL - self.border - 1.0));
        if low.cmpge(high).any() {
            return;
        }
        let along = to - from;
        let (low, high) = (low.as_uvec2(), high.as_uvec2());
        for (y, x) in (low.y..=high.y).flat_map(|y| (low.x..=high.x).map(move |x| (y, x))) {
            let point = UVec2::new(x, y).as_vec2() + 0.5;
            let share = ((point - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
            let half_width = match blade {
                Blade::Needle => half_width,
                Blade::Leaf => half_width * (4.0 * share * (1.0 - share)).sqrt(),
            };
            let cover = (half_width - point.distance(from + along * share) + 0.5).clamp(0.0, 1.0);
            let pixel = usize::try_from(y * CELL_PIXELS + x).unwrap_or(usize::MAX);
            if let Some(below) = self.cover.get_mut(pixel)
                && let Some(painted) = self.colors.get_mut(pixel)
                && cover > 0.0
            {
                *painted = painted.lerp(color, cover);
                *below = below.max(cover);
            }
        }
    }
}

// why: painting takes most of the time, so both palettes share it
pub(crate) fn atlases<const N: usize>(palettes: [Palette; N]) -> [Image; N] {
    let paintings = Cell::ALL.map(|cell| (cell, paint(cell)));
    palettes.map(|palette| atlas(&paintings, palette))
}

fn atlas(paintings: &[(Cell, Painting)], palette: Palette) -> Image {
    let size = CELLS * CELL_PIXELS;
    let mut pixels = Vec::new();
    for (y, x) in (0..size.y).flat_map(|y| (0..size.x).map(move |x| (y, x))) {
        let place = UVec2::new(x, y);
        let inside = place % CELL_PIXELS;
        let index = usize::try_from(inside.y * CELL_PIXELS + inside.x).unwrap_or_default();
        let painted = paintings
            .iter()
            .find(|(cell, _)| cell.corner() == place / CELL_PIXELS)
            .and_then(|(cell, painting)| {
                let color = painting.colors.get(index)? * cell.tint(palette);
                Some(color.extend(*painting.cover.get(index)?))
            })
            .unwrap_or_default();
        pixels.extend(Srgba::from_vec4(painted).to_u8_array());
    }
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        lod_max_clamp: SMALLEST_MIPMAP,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn paint(cell: Cell) -> Painting {
    let color = cell.leaf_color();
    let mut painting = Painting::new(color);
    let mut dice = Dice::new(7);
    match cell {
        Cell::PineTuft => paint_tufts(&mut painting, &mut dice, color),
        Cell::SpruceTwig => paint_spruce(&mut painting, &mut dice, color),
        Cell::BirchTwig => paint_leaves(&mut painting, &mut dice, color, 1500, 14.0),
        Cell::BroadleafTwig => paint_leaves(&mut painting, &mut dice, color, 750, 23.0),
        Cell::RoughBark => paint_rough_bark(&mut painting, &mut dice),
        Cell::BirchBark => paint_birch_bark(&mut painting, &mut dice),
    }
    painting
}

fn paint_tufts(painting: &mut Painting, dice: &mut Dice, color: Vec3) {
    const SHOOTS: u8 = 75;
    const NEEDLES: u8 = 60;
    for shoot in 0..SHOOTS {
        let out = (f32::from(shoot) / f32::from(SHOOTS)).sqrt();
        let outward = Vec2::from_angle(f32::from(shoot) * 2.4);
        let middle = Vec2::splat(CELL / 2.0) + outward * out * CELL * 0.4;
        let shade = dice.between(0.65..1.15);
        for _ in 0..NEEDLES {
            let tip = Vec2::from_angle(dice.between(0.0..TAU)) + outward * 0.5;
            let needle = tip * dice.between(14.0..30.0);
            let color = color * shade * dice.between(0.8..1.2);
            painting.draw(Blade::Needle, middle, middle + needle, 0.9, color);
        }
    }
}

// why: v runs from the trunk to the tip of the twig in every twig cell
fn paint_spruce(painting: &mut Painting, dice: &mut Dice, color: Vec3) {
    const SIDE_TWIGS: u8 = 38;
    let mut twig = |from: Vec2, to: Vec2, dice: &mut Dice| {
        let along = (to - from).normalize_or(Vec2::Y);
        let steps = (0_u8..=u8::MAX).map(|step| f32::from(step) * 2.0);
        for place in steps.take_while(|&place| place < from.distance(to)) {
            let foot = from + along * place;
            for side in [-1.0, 1.0] {
                let lean = Vec2::from_angle(side * dice.between(0.6..1.1)).rotate(along);
                let color = color * dice.between(0.65..1.25);
                let tip = foot + lean * dice.between(11.0..18.0);
                painting.draw(Blade::Needle, foot, tip, 1.2, color);
            }
        }
    };
    let middle = |v: f32| Vec2::new(CELL / 2.0, v * CELL);
    for number in 0..SIDE_TWIGS {
        let v = f32::from(number) / f32::from(SIDE_TWIGS);
        let side = if number % 2 == 0 { 1.0 } else { -1.0 };
        let reach = CELL * 0.46 * (1.0 - v * 0.75) * dice.between(0.75..1.05);
        let foot = middle(0.02 + v * 0.88);
        let tip = foot + Vec2::new(side * reach, reach * dice.between(0.35..0.6));
        twig(foot, tip, dice);
    }
    twig(middle(0.0), middle(0.97), dice);
}

fn paint_leaves(painting: &mut Painting, dice: &mut Dice, color: Vec3, count: u16, length: f32) {
    const TWIGS: u8 = 15;
    let bark = color * Vec3::new(0.8, 0.55, 0.6);
    let start = Vec2::new(CELL / 2.0, 0.0);
    let twigs: Vec<(Vec2, Vec2)> = (0..TWIGS)
        .map(|number| {
            let share = f32::from(number) / f32::from(TWIGS - 1);
            let foot = start + Vec2::Y * CELL * 0.45 * dice.roll();
            let angle = (share - 0.5) * 2.5;
            let tip = start + Vec2::new(angle.sin() * 0.5, 0.35 + angle.cos() * 0.6) * CELL;
            (foot, tip)
        })
        .collect();
    for &(foot, tip) in &twigs {
        painting.draw(Blade::Needle, foot, tip, 1.4, bark);
    }
    for (_, &(foot, tip)) in (0..count).zip(twigs.iter().cycle()) {
        let from = foot.lerp(tip, dice.between(0.12..1.0))
            + Vec2::new(dice.between(-1.6..1.6), dice.between(-1.6..1.6)) * length;
        let leaf = Vec2::from_angle(dice.between(-0.4..TAU / 2.0 + 0.4));
        let color = color * dice.between(0.6..1.25);
        let to = from + leaf * length * dice.between(0.7..1.1);
        painting.draw(Blade::Leaf, from, to, length * 0.32, color);
    }
}

fn cover_with_bark(painting: &mut Painting, color: Vec3) {
    painting.border = 0.0;
    painting.colors.fill(color);
    painting.cover.fill(1.0);
}

fn paint_rough_bark(painting: &mut Painting, dice: &mut Dice) {
    cover_with_bark(painting, Vec3::splat(0.72));
    for _ in 0..1800 {
        let from = Vec2::new(dice.roll(), dice.roll()) * CELL;
        let to = from + Vec2::new(dice.between(-5.0..5.0), dice.between(20.0..80.0));
        let color = Vec3::splat(dice.between(0.42..1.0));
        painting.draw(Blade::Leaf, from, to, dice.between(2.0..7.0), color);
    }
}

fn paint_birch_bark(painting: &mut Painting, dice: &mut Dice) {
    cover_with_bark(painting, Vec3::splat(0.92));
    for _ in 0..260 {
        let from = Vec2::new(dice.roll(), dice.roll()) * CELL;
        let to = from + Vec2::X * dice.between(16.0..90.0);
        let color = Vec3::splat(dice.between(0.6..0.98));
        painting.draw(Blade::Leaf, from, to, dice.between(0.6..1.6), color);
    }
    for _ in 0..16 {
        let from = Vec2::new(dice.roll(), dice.roll()) * CELL;
        let to = from + Vec2::new(dice.between(40.0..110.0), dice.between(-6.0..6.0));
        painting.draw(
            Blade::Leaf,
            from,
            to,
            dice.between(5.0..14.0),
            Vec3::splat(0.16),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twigs_leave_gaps_and_bark_leaves_none() {
        for cell in Cell::ALL {
            let cover = paint(cell).cover;
            let covered = cover.iter().filter(|cover| **cover > 0.5).count();
            let share = covered * 100 / cover.len();
            match cell {
                Cell::RoughBark | Cell::BirchBark => assert_eq!(share, 100),
                Cell::PineTuft | Cell::SpruceTwig | Cell::BirchTwig | Cell::BroadleafTwig => {
                    assert!((30..85).contains(&share), "{cell:?}: {share} %");
                }
            }
        }
    }
}
