use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{GenerateTangentsError, VertexAttributeValues},
    platform::collections::HashMap,
    prelude::*,
};
use serde::Deserialize;

const ANTHRACITE: Color = Color::srgb(0.21, 0.215, 0.23);
pub(crate) const STANDING_SEAM_COLOR: Color = Color::srgb(0.27, 0.275, 0.29);
const PLASTER: Color = Color::srgb(0.9, 0.89, 0.87);
// why: Bevy's default sheen turns lawn and roof white when seen against the sun
const DULL: f32 = 0.2;
const ANISOTROPY: u16 = 16;
const LEVEL_NORMAL_Y: f32 = 0.99;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Surface {
    Anthracite,
    BathroomTiles,
    Concrete,
    DarkTimber,
    Deck,
    Fabric,
    Grass,
    OakFloor,
    Paving,
    Plaster,
    RoofTiles,
    RoofingFelt,
    StandingSeam,
    Timber,
    Wood,
}

#[derive(Clone, Copy)]
enum Grain {
    AlongU,
    AlongV,
}

#[derive(Clone, Copy)]
enum Relief {
    // why: Poly Haven packs occlusion, roughness and metal into one image, ambientCG gives only roughness
    Packed,
    Roughness,
}

#[derive(Clone, Copy)]
struct Texture {
    folder: &'static str,
    size_meters: Vec2,
    relief: Relief,
    grain: Grain,
    tint: Color,
}

impl Texture {
    fn new(folder: &'static str, size_meters: f32, relief: Relief) -> Self {
        Self {
            folder,
            size_meters: Vec2::splat(size_meters),
            relief,
            grain: Grain::AlongV,
            tint: Color::WHITE,
        }
    }

    fn material(self, assets: &AssetServer) -> StandardMaterial {
        let load = |map, is_srgb| Some(load_repeating(assets, self.folder, map, is_srgb));
        let (occlusion, roughness) = match self.relief {
            Relief::Packed => (load("arm", false), load("arm", false)),
            Relief::Roughness => (None, load("rough", false)),
        };
        StandardMaterial {
            base_color: self.tint,
            base_color_texture: load("color", true),
            normal_map_texture: load("normal", false),
            occlusion_texture: occlusion,
            metallic_roughness_texture: roughness,
            // why: the roughness in the texture is multiplied by this
            perceptual_roughness: 1.0,
            reflectance: DULL,
            ..default()
        }
    }
}

fn load_repeating(assets: &AssetServer, folder: &str, map: &str, is_srgb: bool) -> Handle<Image> {
    assets
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            let mut sampler = ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..default()
            };
            sampler.set_anisotropic_filter(ANISOTROPY);
            // why: only the GPU reads the pixels, and a copy of all textures would take hundreds of MB
            settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
            settings.is_srgb = is_srgb;
            settings.sampler = ImageSampler::Descriptor(sampler);
        })
        .load(format!("textures/{folder}/{map}.jpg"))
}

impl Surface {
    const ALL: [Self; 15] = [
        Self::Anthracite,
        Self::BathroomTiles,
        Self::Concrete,
        Self::DarkTimber,
        Self::Deck,
        Self::Fabric,
        Self::Grass,
        Self::OakFloor,
        Self::Paving,
        Self::Plaster,
        Self::RoofTiles,
        Self::RoofingFelt,
        Self::StandingSeam,
        Self::Timber,
        Self::Wood,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Anthracite => "Anthracite",
            Self::BathroomTiles => "Bathroom tiles",
            Self::Concrete => "Concrete",
            Self::DarkTimber => "Dark timber",
            Self::Deck => "Deck",
            Self::Fabric => "Fabric",
            Self::Grass => "Grass",
            Self::OakFloor => "Oak floor",
            Self::Paving => "Paving",
            Self::Plaster => "Plaster",
            Self::RoofTiles => "Roof tiles",
            Self::RoofingFelt => "Roofing felt",
            Self::StandingSeam => "Standing seam",
            Self::Timber => "Timber",
            Self::Wood => "Wood",
        }
    }

    fn texture(self) -> Option<Texture> {
        Some(match self {
            Self::Anthracite | Self::Plaster | Self::StandingSeam => return None,
            Self::BathroomTiles => Texture::new("bathroom_tiles", 2.4, Relief::Roughness),
            Self::Concrete => Texture {
                size_meters: Vec2::new(1.1, 0.55),
                ..Texture::new("concrete", 1.1, Relief::Roughness)
            },
            // why: a ceiling stands in shade, where a truer brown hides the boards
            Self::DarkTimber => Texture {
                tint: Color::srgb(0.8, 0.6, 0.48),
                ..Texture::new("timber_cladding", 1.8, Relief::Packed)
            },
            Self::Deck => Texture::new("deck", 2.0, Relief::Packed),
            Self::Fabric => Texture::new("fabric", 0.4, Relief::Roughness),
            Self::Grass => Texture {
                tint: Color::srgb(0.8, 0.72, 0.75),
                ..Texture::new("grass", 1.4, Relief::Roughness)
            },
            Self::OakFloor => Texture::new("oak_floor", 1.7, Relief::Packed),
            Self::Paving => Texture {
                tint: Color::srgb(0.62, 0.62, 0.64),
                ..Texture::new("paving", 1.7, Relief::Roughness)
            },
            // why: the image holds 8 by 8 tiles, each showing 299 by 326 mm like the real Monier EVO
            Self::RoofTiles => Texture {
                size_meters: Vec2::new(2.392, 2.608),
                ..Texture::new("roof_tiles", 2.392, Relief::Packed)
            },
            // why: the image holds 2 strips, each showing 90 cm of the 1 m wide IKO Powerflex 5000
            Self::RoofingFelt => Texture::new("roofing_felt", 1.8, Relief::Packed),
            Self::Timber => Texture {
                tint: Color::srgb(0.78, 0.82, 0.85),
                ..Texture::new("timber_cladding", 1.8, Relief::Packed)
            },
            Self::Wood => Texture {
                grain: Grain::AlongU,
                ..Texture::new("wood", 1.0, Relief::Packed)
            },
        })
    }

    fn material(self, assets: &AssetServer) -> StandardMaterial {
        let (base_color, perceptual_roughness) = match self {
            Self::StandingSeam => (STANDING_SEAM_COLOR, 0.6),
            Self::Plaster => (PLASTER, 0.9),
            _ => (ANTHRACITE, 0.75),
        };
        self.texture().map_or_else(
            || StandardMaterial {
                base_color,
                perceptual_roughness,
                reflectance: DULL,
                ..default()
            },
            |texture| texture.material(assets),
        )
    }

    pub(crate) fn wrap(self, mesh: Mesh) -> Result<Mesh, GenerateTangentsError> {
        let Some(texture) = self.texture() else {
            return Ok(mesh);
        };
        let read = |attribute| match mesh.attribute(attribute) {
            Some(VertexAttributeValues::Float32x3(values)) => values.as_slice(),
            _ => &[],
        };
        let positions = read(Mesh::ATTRIBUTE_POSITION).iter();
        let uvs: Vec<Vec2> = positions
            .zip(read(Mesh::ATTRIBUTE_NORMAL))
            .map(|(&position, &normal)| {
                let across = position_on_surface(position.into(), normal.into());
                let along_grain = match texture.grain {
                    Grain::AlongV => across,
                    Grain::AlongU => across.yx(),
                };
                along_grain / texture.size_meters
            })
            .collect();
        mesh.with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_generated_tangents()
    }
}

// why: x runs level and y runs down the slope, so boards stand upright and roof tiles lie in level rows
fn position_on_surface(position: Vec3, normal: Vec3) -> Vec2 {
    if normal.y.abs() > LEVEL_NORMAL_Y {
        return position.xz();
    }
    let level = Vec3::Y.cross(normal).normalize_or_zero();
    let uphill = normal.cross(level);
    Vec2::new(position.dot(level), -position.dot(uphill))
}

#[derive(Resource)]
pub(crate) struct Surfaces(HashMap<Surface, Handle<StandardMaterial>>);

impl Surfaces {
    pub(crate) fn material(&self, surface: Surface) -> MeshMaterial3d<StandardMaterial> {
        MeshMaterial3d(self.0.get(&surface).cloned().unwrap_or_default())
    }
}

impl FromWorld for Surfaces {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>().clone();
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        Self(
            Surface::ALL
                .map(|surface| (surface, materials.add(surface.material(&assets))))
                .into_iter()
                .collect(),
        )
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Surfaces>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_position_runs_level_and_downhill_in_meters() {
        let slope = Vec3::new(0.0, 1.0, 1.0).normalize();
        for (normal, level_step, downhill_step) in [
            (Vec3::Z, Vec3::X, Vec3::NEG_Y),
            (Vec3::X, Vec3::NEG_Z, Vec3::NEG_Y),
            (slope, Vec3::X, Vec3::new(0.0, -1.0, 1.0).normalize()),
            (Vec3::Y, Vec3::X, Vec3::Z),
        ] {
            for (step, expected) in [(level_step, Vec2::X), (downhill_step, Vec2::Y)] {
                let moved = position_on_surface(step, normal);
                assert!(moved.abs_diff_eq(expected, 1e-5), "{normal}: {moved}");
            }
        }
    }
}
