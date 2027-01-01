use bevy::{
    asset::{RenderAssetUsages, uuid::Uuid},
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};
use std::marker::PhantomData;

const FIRST_IMAGE_ID: u128 = 0x5d0c_31f2_7a64_4e0b_9c18_26f0_ab1e_0000;

macro_rules! icons {
    ($($icon:ident => $file:literal,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Icon {
            $($icon,)+
        }

        impl Icon {
            const ALL: &[Self] = &[$(Self::$icon,)+];

            fn png(self) -> &'static [u8] {
                match self {
                    $(Self::$icon => include_bytes!(concat!("../../assets/icons/", $file)),)+
                }
            }
        }
    };
}

// why: one list for all, because an icon missing in ALL would stay empty without an error
icons! {
    ChevronDown => "drawn/chevron-down.png",
    ChevronRight => "drawn/chevron-right.png",
    Close => "drawn/close.png",
    Driveway => "drawn/driveway.png",
    FastForward => "lucide/fast-forward.png",
    Fit => "drawn/fit.png",
    Layers => "drawn/layers.png",
    Move => "drawn/move.png",
    Panel => "drawn/panel.png",
    Pause => "lucide/pause.png",
    Play => "lucide/play.png",
    Select => "drawn/select.png",
    Trees => "drawn/trees.png",
}

impl Icon {
    // why: with fixed ids, a widget can show an icon without access to the images
    pub(crate) fn handle(self) -> Handle<Image> {
        Handle::Uuid(Uuid::from_u128(FIRST_IMAGE_ID + self as u128), PhantomData)
    }

    fn image(self) -> Result<Image> {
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

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, load);
}

fn load(mut images: ResMut<Assets<Image>>) -> Result {
    for &icon in Icon::ALL {
        images.insert(&icon.handle(), icon.image()?)?;
    }
    Ok(())
}
