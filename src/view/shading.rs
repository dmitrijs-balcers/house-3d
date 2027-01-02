use crate::view::camera::{CameraSystems, View};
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
// why: switching rebuilds the whole picture, so a camera that rests at the border must not switch back and forth
const SWITCH_OFF_METERS: f32 = 18.0;
// why: Bevy needs a reach above zero, and at this one the shading is already invisible
const SMALLEST_REACH_METERS: f32 = 0.01;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShadingSystems;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        shade_corners
            .in_set(ShadingSystems)
            .after(CameraSystems::Place),
    );
}

// why: the house stands at the origin, and effects fade with this so that none of them pops up
pub(crate) fn nearness_to_house(camera: Vec3) -> f32 {
    camera
        .length()
        .smoothstep(FAR_FROM_HOUSE_METERS, NEAR_HOUSE_METERS)
}

fn reach(view: View, camera: Vec3, is_shaded: bool) -> Option<f32> {
    let border = if is_shaded {
        SWITCH_OFF_METERS
    } else {
        FAR_FROM_HOUSE_METERS
    };
    match view {
        View::Orbit => (camera.length() < border)
            .then(|| (REACH_METERS * nearness_to_house(camera)).max(SMALLEST_REACH_METERS)),
        View::Plan | View::Wall { .. } => None,
    }
}

fn shade_corners(
    view: Res<View>,
    camera: Single<(Entity, &Transform, Option<&mut ScreenSpaceAmbientOcclusion>), With<Camera3d>>,
    mut commands: Commands,
) {
    let (entity, transform, shading) = camera.into_inner();
    match (
        reach(*view, transform.translation, shading.is_some()),
        shading,
    ) {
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
        let from = |meters: f32| reach(View::Orbit, Vec3::X * meters, false);
        assert_eq!(from(5.0), Some(REACH_METERS));
        assert!(from(14.0).is_some_and(|reach| reach > 0.0 && reach < REACH_METERS));
        assert_eq!(from(27.0), None);
        assert_eq!(reach(View::Plan, Vec3::X, true), None);
    }

    #[test]
    fn resting_at_the_border_does_not_switch_the_shading() {
        let at_border = Vec3::X * 17.0;
        assert_eq!(reach(View::Orbit, at_border, false), None);
        assert_eq!(
            reach(View::Orbit, at_border, true),
            Some(SMALLEST_REACH_METERS)
        );
        assert_eq!(reach(View::Orbit, Vec3::X * 18.5, true), None);
    }
}
