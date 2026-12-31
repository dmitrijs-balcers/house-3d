use crate::{
    land::{Land, LandSystems},
    sky::{Sky, SkySystems, height_degrees},
    view::{
        camera::View,
        layers::{LAWN_LAYER, SHADOW_LAYER},
    },
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
};

pub(crate) const DAY_SHADOW_MAP_PIXELS: usize = 4096;
const SHADOW_DISTANCE_METERS: f32 = 60.0;
const SHADOW_CASCADES: usize = 2;
const LAND_SHADOW_DISTANCE_METERS: f32 = 500.0;
const LAND_SHADOW_CASCADES: usize = 3;
// why: the sharpest shadows then reach across most of the house in the view the app starts with
const SHARPEST_SHADOW_DISTANCE_METERS: f32 = 35.0;
const DAY_SKY_COLOR: Color = Color::srgb(0.72, 0.83, 0.94);
const HORIZON_COLOR: Color = Color::srgb(0.95, 0.95, 0.93);
const LAWN_GLOW_COLOR: Color = Color::srgb(0.42, 0.45, 0.36);
const SUNSET_SKY_COLOR: Color = Color::srgb(0.86, 0.68, 0.6);
const DUSK_SKY_COLOR: Color = Color::srgb(0.25, 0.28, 0.42);
const NIGHT_SKY_COLOR: Color = Color::srgb(0.03, 0.045, 0.09);
const LOW_SUN_COLOR: Color = Color::srgb(1.0, 0.62, 0.35);
const MOONLIGHT_COLOR: Color = Color::srgb(0.7, 0.8, 1.0);
const SUN_LUX: f32 = 10_000.0;
// why: a real full moon gives 0.3 lux, which would leave the screen black
const FULL_MOON_LUX: f32 = 1200.0;
const DAY_SKY_BRIGHTNESS: f32 = 1100.0;
// why: a real night sky would hide the garden, so this keeps its shapes visible without a moon
const NIGHT_SKY_BRIGHTNESS: f32 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Daylight {
    towards_light: Vec3,
    color: Color,
    lux: f32,
    sky_color: Color,
    sky_brightness: f32,
}

impl Daylight {
    // why: the plan is a document to read, so night and long shadows must not cover it
    const ON_PLAN: Self = Self {
        towards_light: Vec3::new(-4.0, 7.0, 8.0),
        color: Color::WHITE,
        lux: SUN_LUX,
        sky_color: DAY_SKY_COLOR,
        sky_brightness: DAY_SKY_BRIGHTNESS,
    };

    fn under(sky: &Sky) -> Self {
        let sun_height = height_degrees(sky.sun);
        // why: a low sun hardly lights flat ground, so its shadows show only under a dim sky
        let day = sun_height.smoothstep(-12.0, 30.0);
        let sun_lux = SUN_LUX * sun_height.smoothstep(-0.5, 3.0);
        // why: a half moon gives far less than half the light of a full one
        let moon_phase = sky.lit_part_of_moon().powi(2);
        let moon_lux = FULL_MOON_LUX * moon_phase * height_degrees(sky.moon).smoothstep(0.0, 10.0);
        // why: one light needs one shadow map, and the moon only shows once the sun is gone
        let (towards_light, color, lux) = if sun_lux > 0.0 {
            let warmth = sun_height.smoothstep(0.0, 25.0);
            (sky.sun, LOW_SUN_COLOR.mix(&Color::WHITE, warmth), sun_lux)
        } else {
            (sky.moon, MOONLIGHT_COLOR, moon_lux * (1.0 - day))
        };
        Self {
            towards_light,
            color,
            lux,
            sky_color: sky_color(sun_height),
            sky_brightness: NIGHT_SKY_BRIGHTNESS.lerp(DAY_SKY_BRIGHTNESS, day),
        }
    }
}

fn sky_color(sun_height_degrees: f32) -> Color {
    let dusk = sun_height_degrees.smoothstep(-14.0, -6.0);
    let sunset = sun_height_degrees.smoothstep(-6.0, 0.0);
    let day = sun_height_degrees.smoothstep(0.0, 10.0);
    NIGHT_SKY_COLOR
        .mix(&DUSK_SKY_COLOR, dusk)
        .mix(&SUNSET_SKY_COLOR, sunset)
        .mix(&DAY_SKY_COLOR, day)
}

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(DAY_SKY_COLOR))
        // why: the sky below lights the shade, and it also gives the glass something to reflect
        .insert_resource(GlobalAmbientLight::NONE)
        .insert_resource(DirectionalLightShadowMap {
            size: DAY_SHADOW_MAP_PIXELS,
        })
        .add_systems(Startup, spawn)
        .add_systems(
            PostUpdate,
            (
                reach_with_shadows
                    .run_if(resource_exists_and_changed::<Land>.or_eager(resource_removed::<Land>)),
                light_land
                    .run_if(resource_exists::<Land>)
                    .run_if(resource_changed::<View>.or_eager(resource_exists_and_changed::<Land>)),
            )
                .after(LandSystems::Drape)
                .before(VisibilitySystems::CheckVisibility),
        )
        .add_systems(
            PostUpdate,
            shine
                .run_if(resource_changed::<Sky>.or_eager(resource_changed::<View>))
                .in_set(SkySystems),
        )
        .add_observer(surround_with_sky);
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        shadows_up_to(SHADOW_DISTANCE_METERS, SHADOW_CASCADES),
    ));
}

fn shadows_up_to(maximum_distance: f32, num_cascades: usize) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        maximum_distance,
        num_cascades,
        first_cascade_far_bound: SHARPEST_SHADOW_DISTANCE_METERS,
        ..default()
    }
    .build()
}

fn reach_with_shadows(
    land: Option<Res<Land>>,
    mut shadows: Single<&mut CascadeShadowConfig, With<DirectionalLight>>,
) {
    **shadows = if land.is_some() {
        shadows_up_to(LAND_SHADOW_DISTANCE_METERS, LAND_SHADOW_CASCADES)
    } else {
        shadows_up_to(SHADOW_DISTANCE_METERS, SHADOW_CASCADES)
    };
}

// why: trees and slopes cast shadows only on their own layer, and none may fall on the plan
fn light_land(
    view: Res<View>,
    sun: Single<Entity, With<DirectionalLight>>,
    mut commands: Commands,
) {
    let house = RenderLayers::default();
    let lit = match *view {
        View::Orbit => house | LAWN_LAYER | SHADOW_LAYER,
        View::Plan => house,
    };
    commands.entity(*sun).insert(lit);
}

pub(crate) fn shine(
    sky: Res<Sky>,
    view: Res<View>,
    light: Single<(&mut DirectionalLight, &mut Transform)>,
    mut surroundings: Single<&mut EnvironmentMapLight, With<Camera3d>>,
    mut background: ResMut<ClearColor>,
) {
    let daylight = match *view {
        View::Orbit => Daylight::under(&sky),
        View::Plan => Daylight::ON_PLAN,
    };
    let (mut light, mut transform) = light.into_inner();
    light.color = daylight.color;
    light.illuminance = daylight.lux;
    light.shadow_maps_enabled = daylight.lux > 0.0;
    *transform = Transform::default().looking_to(-daylight.towards_light, Vec3::Y);
    surroundings.intensity = daylight.sky_brightness;
    background.0 = daylight.sky_color;
}

fn surround_with_sky(
    camera: On<Add<Camera3d>>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    let sky = EnvironmentMapLight::hemispherical_gradient(
        &mut images,
        DAY_SKY_COLOR,
        HORIZON_COLOR,
        LAWN_GLOW_COLOR,
    );
    commands
        .entity(camera.entity)
        .insert(sky.with_intensity(DAY_SKY_BRIGHTNESS));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sky(sun_height: f32, moon_height: f32) -> Sky {
        let at_height = |degrees: f32| Quat::from_rotation_x(degrees.to_radians()) * Vec3::NEG_Z;
        Sky {
            sun: at_height(sun_height),
            moon: at_height(moon_height),
            north: Vec3::NEG_Z,
        }
    }

    #[test]
    fn light_never_comes_from_below_the_ground() {
        for sun_height in -90_i16..=90 {
            for moon_height in [-60_i16, -5, 5, 60] {
                let daylight = Daylight::under(&sky(sun_height.into(), moon_height.into()));
                assert!(
                    daylight.lux <= 0.0 || daylight.towards_light.y > -0.01,
                    "{sun_height} {daylight:?}"
                );
            }
        }
    }

    #[test]
    fn a_higher_sun_never_makes_the_view_darker() {
        let brightness = |height: i16| Daylight::under(&sky(height.into(), -30.0)).sky_brightness;
        for height in -90..90 {
            assert!(brightness(height) <= brightness(height + 1));
        }
        assert!((brightness(45) - DAY_SKY_BRIGHTNESS).abs() < 0.1);
    }
}
