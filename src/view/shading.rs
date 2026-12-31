use crate::view::camera::View;
use bevy::{
    anti_alias::smaa::Smaa,
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    prelude::*,
};

const REACH_METERS: f32 = 1.0;
// why: between Bevy's medium, which leaves visible grain, and high, which takes longer
const QUALITY: ScreenSpaceAmbientOcclusionQualityLevel =
    ScreenSpaceAmbientOcclusionQualityLevel::Custom {
        slice_count: 3,
        samples_per_slice_side: 2,
    };
// why: light inside the rooms costs time in every frame, and from far away the rooms are out of sight or tiny
const NEAR_HOUSE_METERS: f32 = 12.0;
const FAR_FROM_HOUSE_METERS: f32 = 16.0;

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, shade_corners);
}

// why: the house stands at the origin, and effects fade with this so that none of them pops up
pub(crate) fn nearness_to_house(camera: Vec3) -> f32 {
    camera
        .length()
        .smoothstep(FAR_FROM_HOUSE_METERS, NEAR_HOUSE_METERS)
}

fn reach(view: View, camera: Vec3) -> Option<f32> {
    let nearness = nearness_to_house(camera);
    match view {
        View::Orbit => (nearness > 0.0).then_some(REACH_METERS * nearness),
        View::Plan => None,
    }
}

fn shade_corners(
    view: Res<View>,
    camera: Single<(Entity, &Transform, Option<&mut ScreenSpaceAmbientOcclusion>), With<Camera3d>>,
    mut commands: Commands,
) {
    let (entity, transform, shading) = camera.into_inner();
    match (reach(*view, transform.translation), shading) {
        (Some(radius), Some(mut shading)) => {
            shading
                .reborrow()
                .map_unchanged(|shading| &mut shading.radius)
                .set_if_neq(radius);
        }
        (Some(radius), None) => {
            commands.entity(entity).insert((
                ScreenSpaceAmbientOcclusion {
                    radius,
                    quality_level: QUALITY,
                    ..default()
                },
                // why: Bevy cannot shade corners in a multisampled picture, so edges are smoothed afterwards
                Msaa::Off,
                Smaa::default(),
            ));
        }
        (None, Some(_)) => {
            commands
                .entity(entity)
                .remove::<(
                    ScreenSpaceAmbientOcclusion,
                    DepthPrepass,
                    NormalPrepass,
                    Smaa,
                )>()
                .insert(Msaa::default());
        }
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_close_view_of_the_house_has_shaded_corners() {
        let from = |meters: f32| reach(View::Orbit, Vec3::X * meters);
        assert_eq!(from(5.0), Some(REACH_METERS));
        assert!(from(14.0).is_some_and(|reach| reach > 0.0 && reach < REACH_METERS));
        assert_eq!(from(27.0), None);
        assert_eq!(reach(View::Plan, Vec3::X), None);
    }
}
