use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Icon {
    Pause,
    Play,
    FastForward,
}

impl Icon {
    fn png(self) -> &'static [u8] {
        match self {
            Self::Pause => include_bytes!("../../assets/icons/lucide/pause.png"),
            Self::Play => include_bytes!("../../assets/icons/lucide/play.png"),
            Self::FastForward => include_bytes!("../../assets/icons/lucide/fast-forward.png"),
        }
    }

    pub(crate) fn image(self) -> Result<Image> {
        Ok(Image::from_buffer(
            self.png(),
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::linear(),
            RenderAssetUsages::RENDER_WORLD,
        )?)
    }
}
