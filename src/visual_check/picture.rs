use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::{fs, path::Path};

type Rgb = [u8; 3];

// why: rounding on another GPU moves a channel by a few steps, and the faintest hover color differs by 10
const CHANNEL_TOLERANCE: u8 = 8;
// why: healthy camera moves flash at most 5 pixels at these two, and a roof without tiles 86,000
const FLICKER_TOLERANCE: u8 = 20;
const NEARBY_TOLERANCE: u8 = 12;
// why: a camera step moves the picture by up to 3 pixels, which must not count as flicker
const FLICKER_REACH_PIXELS: usize = 3;
// why: single leaves sparkle while the camera moves, and real flicker comes in patches
const LEAST_PATCH_PIXELS: usize = 4;
const SHADES_PER_CHANNEL_STEP: u8 = 16;
const BLANK_PERCENT: usize = 98;
const CHANGED_COLOR: Rgb = [255, 0, 0];

pub(super) struct Picture {
    size: UVec2,
    pixels: Vec<Rgb>,
}

pub(super) struct Difference {
    pub(super) changed_pixels: usize,
    pub(super) picture: Picture,
}

impl TryFrom<Image> for Picture {
    type Error = BevyError;

    fn try_from(image: Image) -> Result<Self> {
        let size = image.size();
        let bytes = image.try_into_dynamic()?.to_rgb8().into_raw();
        let (pixels, _) = bytes.as_chunks();
        Ok(Self {
            size,
            pixels: pixels.to_vec(),
        })
    }
}

fn differ(one: Rgb, other: Rgb, tolerance: u8) -> bool {
    one.into_iter()
        .zip(other)
        .any(|(one, other)| one.abs_diff(other) > tolerance)
}

impl Picture {
    pub(super) fn read(path: &Path) -> Result<Self> {
        Self::try_from(Image::from_buffer(
            &fs::read(path)?,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::Default,
            RenderAssetUsages::MAIN_WORLD,
        )?)
    }

    pub(super) fn save(&self, path: &Path) -> Result {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let bytes = self.pixels.iter().flat_map(|&[r, g, b]| [r, g, b, 255]);
        let image = Image::new(
            Extent3d {
                width: self.size.x,
                height: self.size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            bytes.collect(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD,
        );
        image.try_into_dynamic()?.to_rgb8().save(path)?;
        Ok(())
    }

    fn width(&self) -> usize {
        self.size.x as usize
    }

    fn height(&self) -> usize {
        self.size.y as usize
    }

    fn rows(&self) -> impl Iterator<Item = &[Rgb]> {
        self.pixels.chunks(self.width())
    }

    pub(super) fn cropped(&self, area: URect) -> Self {
        let area = area.intersect(URect::from_corners(UVec2::ZERO, self.size));
        let columns = area.min.x as usize..area.max.x as usize;
        let pixels = self
            .rows()
            .take(area.max.y as usize)
            .skip(area.min.y as usize)
            .filter_map(|row| row.get(columns.clone()))
            .flatten()
            .copied()
            .collect();
        Self {
            size: area.size(),
            pixels,
        }
    }

    pub(super) fn difference(&self, reference: &Self) -> Result<Difference> {
        if self.size != reference.size {
            return Err(format!("size is {} instead of {}", self.size, reference.size).into());
        }
        let mut changed_pixels = 0;
        let pixels = self
            .pixels
            .iter()
            .zip(&reference.pixels)
            .map(|(&now, &before)| {
                if differ(now, before, CHANNEL_TOLERANCE) {
                    changed_pixels += 1;
                    CHANGED_COLOR
                } else {
                    // why: a pale picture shows where the red pixels are
                    now.map(|channel| 192 + channel / 4)
                }
            })
            .collect();
        Ok(Difference {
            changed_pixels,
            picture: Self {
                size: self.size,
                pixels,
            },
        })
    }

    pub(super) fn count(&self, is_counted: impl Fn(Rgb) -> bool) -> usize {
        self.pixels
            .iter()
            .filter(|&&pixel| is_counted(pixel))
            .count()
    }

    fn has_one_shade(&self) -> bool {
        let mut counts = HashMap::<Rgb, usize>::new();
        for pixel in &self.pixels {
            let shade = pixel.map(|channel| channel / SHADES_PER_CHANNEL_STEP);
            *counts.entry(shade).or_default() += 1;
        }
        let largest = counts.into_values().max().unwrap_or_default();
        largest * 100 >= self.pixels.len() * BLANK_PERCENT
    }

    // why: the bars around the view would hide that nothing is drawn between them
    pub(super) fn is_blank(&self) -> bool {
        let quarter = self.size / 4;
        self.has_one_shade()
            || self
                .cropped(URect::from_corners(quarter, self.size - quarter))
                .has_one_shade()
    }

    fn has_nearby(&self, x: usize, y: usize, color: Rgb) -> bool {
        let columns = x.saturating_sub(FLICKER_REACH_PIXELS)
            ..(x + FLICKER_REACH_PIXELS + 1).min(self.width());
        let rows = y.saturating_sub(FLICKER_REACH_PIXELS)
            ..(y + FLICKER_REACH_PIXELS + 1).min(self.height());
        let mut lowest = [u8::MAX; 3];
        let mut highest = [u8::MIN; 3];
        for row in rows {
            let start = row * self.width();
            let nearby = self.pixels.get(start + columns.start..start + columns.end);
            for pixel in nearby.unwrap_or_default() {
                for ((low, high), channel) in lowest.iter_mut().zip(&mut highest).zip(pixel) {
                    *low = (*low).min(*channel);
                    *high = (*high).max(*channel);
                }
            }
        }
        color
            .into_iter()
            .zip(lowest.into_iter().zip(highest))
            .all(|(channel, (low, high))| {
                channel.saturating_add(NEARBY_TOLERANCE) >= low
                    && channel <= high.saturating_add(NEARBY_TOLERANCE)
            })
    }

    // why: something that moves was near its place one frame ago or will be one frame later, and a flash was not
    pub(super) fn flashes_between(&self, before: &Self, after: &Self) -> Result<Difference> {
        if self.size != before.size || self.size != after.size {
            return Err("the frames differ in size".into());
        }
        let neighbors = before.pixels.iter().zip(&after.pixels);
        let flashes: Vec<bool> = self
            .pixels
            .iter()
            .zip(neighbors)
            .enumerate()
            .map(|(place, (&now, (&earlier, &later)))| {
                let (x, y) = (place % self.width(), place / self.width());
                differ(now, earlier, FLICKER_TOLERANCE)
                    && differ(now, later, FLICKER_TOLERANCE)
                    && !before.has_nearby(x, y, now)
                    && !after.has_nearby(x, y, now)
            })
            .collect();
        let width = self.width();
        let is_in_patch = |place: usize| {
            let above = place.saturating_sub(width + 1);
            let rows = [above, above + width, above + 2 * width];
            let nearby = rows.into_iter().flat_map(|start| start..start + 3);
            let count = nearby
                .filter(|&near| flashes.get(near) == Some(&true))
                .count();
            count >= LEAST_PATCH_PIXELS
        };
        let mut changed_pixels = 0;
        let pixels = self
            .pixels
            .iter()
            .zip(&flashes)
            .enumerate()
            .map(|(place, (&now, &is_flash))| {
                if is_flash && is_in_patch(place) {
                    changed_pixels += 1;
                    CHANGED_COLOR
                } else {
                    now.map(|channel| 192 + channel / 4)
                }
            })
            .collect();
        Ok(Difference {
            changed_pixels,
            picture: Self {
                size: self.size,
                pixels,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: UVec2 = UVec2::new(40, 30);

    fn picture(color_at: impl Fn(u32, u32) -> Rgb) -> Picture {
        let pixels = (0..SIZE.y)
            .flat_map(|y| (0..SIZE.x).map(move |x| (x, y)))
            .map(|(x, y)| color_at(x, y))
            .collect();
        Picture { size: SIZE, pixels }
    }

    fn box_at(left: u32) -> Picture {
        picture(|x, y| {
            if (left..left + 8).contains(&x) && (10..20).contains(&y) {
                [200, 40, 40]
            } else {
                [90; 3]
            }
        })
    }

    #[test]
    fn only_differences_above_the_tolerance_count() {
        let before = picture(|_, _| [100; 3]);
        let rounded = picture(|_, _| [100 + CHANNEL_TOLERANCE, 100, 100]);
        let changed = picture(|x, _| [if x == 3 { 130 } else { 100 }, 100, 100]);
        assert_eq!(rounded.difference(&before).unwrap().changed_pixels, 0);
        assert_eq!(changed.difference(&before).unwrap().changed_pixels, 30);
        assert!(
            before
                .difference(&before.cropped(URect::new(0, 0, 9, 9)))
                .is_err()
        );
    }

    #[test]
    fn an_empty_view_between_bars_is_blank() {
        let bars = |x: u32, y: u32| {
            if y < 5 {
                [u8::try_from(x % 7 * 30).unwrap(); 3]
            } else {
                [180; 3]
            }
        };
        assert!(picture(|_, _| [0; 3]).is_blank());
        assert!(picture(bars).is_blank());
        assert!(!box_at(15).is_blank());
    }

    #[test]
    fn a_moving_box_does_not_flicker_and_a_missing_one_does() {
        let count = |before: u32, now: &Picture, after: u32| {
            now.flashes_between(&box_at(before), &box_at(after))
                .unwrap()
                .changed_pixels
        };
        assert_eq!(count(10, &box_at(12), 14), 0);
        assert_eq!(count(10, &picture(|_, _| [90; 3]), 10), (8 - 6) * (10 - 6));
    }

    #[test]
    fn a_surface_that_loses_its_faint_texture_for_a_frame_flickers() {
        let tiles = picture(|x, y| [if (x / 2 + y / 2) % 2 == 0 { 80 } else { 95 }; 3]);
        let bare = picture(|_, _| [52; 3]);
        let flashes = bare.flashes_between(&tiles, &tiles).unwrap();
        assert!(flashes.changed_pixels > 1000);
    }
}
