use bevy::{
    prelude::*,
    render::render_resource::{Extent3d, TextureFormat},
};

const CHANNELS: usize = 4;
const EVERY_SECOND_CHANNEL: u32 = 0x00FF_00FF;

type Pixel = [u8; CHANNELS];

pub fn plugin(app: &mut App) {
    // why: after the events are written but before the image first reaches the GPU
    app.add_systems(Last, add_mipmaps.run_if(on_message::<AssetEvent<Image>>));
}

// why: JPG and PNG files hold only the full size, so distant boards and tiles would shimmer
fn add_mipmaps(mut events: MessageReader<AssetEvent<Image>>, mut images: ResMut<Assets<Image>>) {
    for event in events.read() {
        let AssetEvent::Added { id } = event else {
            continue;
        };
        let Some(image) = images.get_mut_untracked(*id) else {
            continue;
        };
        let descriptor = &image.texture_descriptor;
        let size = descriptor.size;
        let is_plain_color = matches!(
            descriptor.format,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
        ) && descriptor.mip_level_count == 1
            && size.depth_or_array_layers == 1;
        if !is_plain_color {
            continue;
        }
        let Some(pixels) = image.data.take() else {
            continue;
        };
        let (levels, data) = mip_chain(pixels, size);
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = levels;
    }
}

fn mip_chain(full_size: Vec<u8>, size: Extent3d) -> (u32, Vec<u8>) {
    let (mut width, mut height) = (size.width as usize, size.height as usize);
    let mut levels = 1;
    // why: all smaller levels together take a third of the full size
    let mut chain = Vec::with_capacity(full_size.len() * 4 / 3 + CHANNELS);
    chain.extend_from_slice(&full_size);
    let mut level = full_size;
    while width.max(height) > 1 {
        level = halved(&level, width, height);
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        chain.extend_from_slice(&level);
        levels += 1;
    }
    (levels, chain)
}

fn halved(pixels: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (pixels, _) = pixels.as_chunks::<CHANNELS>();
    let row = |y: usize| {
        let start = y.min(height - 1) * width;
        pixels.get(start..start + width).unwrap_or_default()
    };
    let (half_width, half_height) = ((width / 2).max(1), (height / 2).max(1));
    let mut smaller = Vec::with_capacity(half_width * half_height * CHANNELS);
    for y in 0..half_height {
        let pairs = row(2 * y).chunks(2).zip(row(2 * y + 1).chunks(2));
        for (upper, lower) in pairs.take(half_width) {
            smaller.extend_from_slice(&average(upper, lower));
        }
    }
    smaller
}

// why: adding two channels at a time within one number takes a fifth of the time, and every start waits for it
fn average(upper: &[Pixel], lower: &[Pixel]) -> Pixel {
    let ([a, .., b] | [a @ b], [c, .., d] | [c @ d]) = (upper, lower) else {
        return Pixel::default();
    };
    let pixels = [a, b, c, d].map(|pixel| u32::from_le_bytes(*pixel));
    let [even, odd] = [0, 8].map(|shift| {
        let channels = pixels.map(|pixel| (pixel >> shift) & EVERY_SECOND_CHANNEL);
        let sum: u32 = channels.iter().sum();
        ((sum / 4) & EVERY_SECOND_CHANNEL) << shift
    });
    (even | odd).to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mip_chain_averages_down_to_one_pixel() {
        let size = Extent3d {
            width: 4,
            height: 2,
            depth_or_array_layers: 1,
        };
        let row = [[0; 4], [100; 4], [200; 4], [200; 4]].concat();
        let (levels, data) = mip_chain(row.repeat(2), size);

        assert_eq!(levels, 3);
        assert_eq!(data.len(), (8 + 2 + 1) * CHANNELS);
        assert_eq!(data[32..], [[50; 4], [200; 4], [125; 4]].concat());
    }
}
