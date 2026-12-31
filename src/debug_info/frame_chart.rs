use crate::debug_info::timing::{FrameTime, FrameTimes, REMEMBERED_FRAMES};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, TextureAccessError},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::time::Duration;

const FRAME_PIXELS: u32 = 2;
const GAP_PIXELS: u32 = 1;
const WIDTH_PIXELS: u32 = REMEMBERED_FRAMES * (FRAME_PIXELS + GAP_PIXELS);
pub(super) const HEIGHT_PIXELS: u32 = 48;
const CUT_MARK_PIXELS: u32 = 2;
// why: a fixed scale lets the eye compare the chart with the one of a moment ago
const HIGHEST: Duration = Duration::from_micros(33_333);
const BACKGROUND: Color = Color::NONE;
const GUIDE: Color = Color::srgb(0.2, 0.22, 0.25);
const CUT_MARK: Color = Color::WHITE;

pub(super) struct Part {
    pub(super) name: &'static str,
    pub(super) color: Color,
    pub(super) time: fn(FrameTime) -> Duration,
}

pub(super) const PARTS: [Part; 3] = [
    Part {
        name: "app",
        color: Color::srgb(0.2, 0.549, 0.929),
        time: |frame| frame.app,
    },
    Part {
        name: "draw",
        color: Color::srgb(0.906, 0.4, 0.141),
        time: |frame| frame.drawing,
    },
    // why: waiting is no work, so it stays in the background
    Part {
        name: "wait",
        color: Color::srgb(0.38, 0.41, 0.45),
        time: |frame| frame.waiting,
    },
];

#[derive(Component)]
pub(super) struct FrameChart;

pub(super) fn frame_chart(images: &mut Assets<Image>) -> impl Bundle {
    let size = Extent3d {
        width: WIDTH_PIXELS,
        height: HEIGHT_PIXELS,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0; 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::nearest();
    (
        FrameChart,
        Node {
            width: px(WIDTH_PIXELS),
            height: px(HEIGHT_PIXELS),
            flex_shrink: 0.0,
            ..default()
        },
        ImageNode::new(images.add(image)),
    )
}

pub(super) fn draw(
    times: Res<FrameTimes>,
    chart: Single<&ImageNode, With<FrameChart>>,
    mut images: ResMut<Assets<Image>>,
) -> Result {
    let mut image = images
        .get_mut(&chart.image)
        .ok_or("the picture of the frame chart is missing")?;
    for row in 0..HEIGHT_PIXELS {
        for x in 0..WIDTH_PIXELS {
            image.set_color_at(x, row, empty_color(row))?;
        }
    }
    for (age, frame) in (1..=REMEMBERED_FRAMES).zip(times.newest_first()) {
        let left = (REMEMBERED_FRAMES - age) * (FRAME_PIXELS + GAP_PIXELS) + GAP_PIXELS;
        draw_frame(&mut image, left, frame)?;
    }
    Ok(())
}

fn draw_frame(image: &mut Image, left: u32, frame: FrameTime) -> Result<(), TextureAccessError> {
    for row in 0..HEIGHT_PIXELS {
        if let Some(color) = color_of(frame, row) {
            for x in left..left + FRAME_PIXELS {
                image.set_color_at(x, row, color)?;
            }
        }
    }
    Ok(())
}

fn empty_color(row: u32) -> Color {
    if row == 0 || row == HEIGHT_PIXELS / 2 || row == HEIGHT_PIXELS - 1 {
        GUIDE
    } else {
        BACKGROUND
    }
}

fn color_of(frame: FrameTime, row: u32) -> Option<Color> {
    if row < CUT_MARK_PIXELS && frame.total() > HIGHEST {
        return Some(CUT_MARK);
    }
    let time_at_row = HIGHEST * (HEIGHT_PIXELS - 1 - row) / HEIGHT_PIXELS;
    let mut end = Duration::ZERO;
    PARTS
        .iter()
        .find(|part| {
            end += (part.time)(frame);
            time_at_row < end
        })
        .map(|part| part.color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors(milliseconds: [u64; 3]) -> Vec<Option<Color>> {
        let [app, drawing, waiting] = milliseconds.map(Duration::from_millis);
        let frame = FrameTime {
            app,
            drawing,
            waiting,
        };
        (0..HEIGHT_PIXELS)
            .rev()
            .map(|row| color_of(frame, row))
            .collect()
    }

    #[test]
    fn parts_of_a_frame_are_stacked_from_the_bottom() {
        let [app, drawing, waiting] = PARTS.map(|part| Some(part.color));
        let colors = colors([5, 10, 5]);
        assert_eq!(colors[0], app);
        assert_eq!(colors[12], drawing);
        assert_eq!(colors[26], waiting);
        assert_eq!(colors[30], None);
    }

    #[test]
    fn a_frame_too_long_for_the_chart_is_marked() {
        let colors = colors([5, 40, 0]);
        assert_eq!(colors.last(), Some(&Some(CUT_MARK)));
    }
}
