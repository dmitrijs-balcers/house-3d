use crate::{
    land::{Land, LandSystems},
    sky::{
        SkySystems,
        lamps::{self, Lamps},
    },
};
use bevy::{
    light::{
        CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap,
        PointLightShadowMap, SimulationLightSystems,
    },
    prelude::*,
    window::RequestRedraw,
};

const DAY_MAP_PIXELS: usize = 4096;
// why: every lamp adds a shadow map as large as that of the moon, and large ones would take gigabytes
const NIGHT_MAP_PIXELS: usize = 1024;
// why: Bevy keeps this texture even though no lamp is a point light
const UNUSED_MAP_PIXELS: usize = 1;
// why: shadows end without a fade, so this lies behind the house and garden in the farthest view
const LAWN_REACH_METERS: f32 = 130.0;
const LAWN_CASCADES: usize = 2;
const LAND_REACH_METERS: f32 = 500.0;
const LAND_CASCADES: usize = 3;
pub(crate) const MOST_SHADOW_CASCADES: usize = LAND_CASCADES;
// why: the sharpest shadows then reach across most of the house in the view the app starts with
const SHARPEST_REACH_METERS: f32 = 35.0;

pub fn plugin(app: &mut App) {
    app.insert_resource(DirectionalLightShadowMap {
        size: DAY_MAP_PIXELS,
    })
    .insert_resource(PointLightShadowMap {
        size: UNUSED_MAP_PIXELS,
    })
    .add_systems(
        PostUpdate,
        (
            fit_reach
                .run_if(resource_exists_and_changed::<Land>.or_eager(resource_removed::<Land>))
                .after(LandSystems::Drape)
                .before(SimulationLightSystems::UpdateDirectionalLightCascades),
            fit_sharpness
                .run_if(resource_changed::<Lamps>)
                .after(lamps::switch)
                .in_set(SkySystems),
        ),
    );
}

pub(super) fn on_lawn() -> CascadeShadowConfig {
    up_to(LAWN_REACH_METERS, LAWN_CASCADES)
}

fn up_to(maximum_distance: f32, num_cascades: usize) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        maximum_distance,
        num_cascades,
        first_cascade_far_bound: SHARPEST_REACH_METERS,
        ..default()
    }
    .build()
}

fn fit_reach(
    land: Option<Res<Land>>,
    mut shadows: Single<&mut CascadeShadowConfig, With<DirectionalLight>>,
) {
    **shadows = if land.is_some() {
        up_to(LAND_REACH_METERS, LAND_CASCADES)
    } else {
        on_lawn()
    };
}

fn fit_sharpness(
    lamps: Res<Lamps>,
    mut map: ResMut<DirectionalLightShadowMap>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let size = match *lamps {
        Lamps::On => NIGHT_MAP_PIXELS,
        Lamps::Off => DAY_MAP_PIXELS,
    };
    if map.size != size {
        map.size = size;
        redraw.write(RequestRedraw);
    }
}
