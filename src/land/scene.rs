use crate::{
    house::House,
    land::{Land, LandSystems, site::HousePlace},
    surfaces::surface::{Surface, Surfaces},
    view::{
        camera::View,
        layers::{LAWN_LAYER, SHADOW_LAYER, Scenery},
    },
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, PointLightShadowMap},
    prelude::*,
};
use std::f32::consts::SQRT_2;

const GROUND_SIZE_METERS: f32 = 80.0;
const SHADOW_MAP_PIXELS: usize = 4096;
const SHADOW_DISTANCE_METERS: f32 = 60.0;
const LAND_SHADOW_DISTANCE_METERS: f32 = 500.0;
const SKY_COLOR: Color = Color::srgb(0.72, 0.83, 0.94);
const TOWARDS_SUN: Vec3 = Vec3::new(-4.0, 7.0, 8.0);
// why: a summer afternoon in Latvia, with the sun in the south-west and 45 degrees high
const TOWARDS_AFTERNOON_SUN: Vec3 = Vec3::new(-1.0, SQRT_2, 1.0);
const HORIZON_COLOR: Color = Color::srgb(0.95, 0.95, 0.93);
const LAWN_GLOW_COLOR: Color = Color::srgb(0.42, 0.45, 0.36);
const SKY_BRIGHTNESS: f32 = 1100.0;

#[derive(Component)]
#[require(Scenery)]
pub(crate) struct Lawn;

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(SKY_COLOR))
        // why: the sky below lights the shade, and it also gives the glass something to reflect
        .insert_resource(GlobalAmbientLight::NONE)
        // why: Bevy reserves 24 MB for this texture even with no point lights
        .insert_resource(PointLightShadowMap { size: 1 })
        .insert_resource(DirectionalLightShadowMap {
            size: SHADOW_MAP_PIXELS,
        })
        // why: after Update, where the house and the land are loaded
        .add_systems(
            PostUpdate,
            (
                spawn_lawn
                    .run_if(not(resource_exists::<Land>).and_then(not(any_with_component::<Lawn>))),
                remove_lawn.run_if(resource_exists::<Land>),
                level_lawn.run_if(resource_exists::<House>).run_if(
                    resource_exists_and_changed::<House>.or_eager(any_match_filter::<Added<Lawn>>),
                ),
                spawn_sun.run_if(
                    not(any_with_component::<DirectionalLight>)
                        .or_eager(resource_exists_and_changed::<Land>)
                        .or_eager(resource_removed::<Land>),
                ),
                turn_sun
                    .run_if(resource_exists_and_changed::<HousePlace>)
                    .after(LandSystems::Place),
                light_land
                    .run_if(resource_exists::<Land>)
                    .run_if(resource_changed::<View>.or_eager(resource_exists_and_changed::<Land>))
                    .before(VisibilitySystems::CheckVisibility),
            )
                .chain()
                .before(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        )
        .add_observer(surround_with_sky);
}

fn spawn_lawn(
    mut commands: Commands,
    surfaces: Res<Surfaces>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    let ground = Plane3d::default()
        .mesh()
        .size(GROUND_SIZE_METERS, GROUND_SIZE_METERS)
        .build();
    commands.spawn((
        Lawn,
        LAWN_LAYER,
        Mesh3d(meshes.add(Surface::Grass.wrap(ground)?)),
        surfaces.material(Surface::Grass),
    ));
    Ok(())
}

fn remove_lawn(lawn: Single<Entity, With<Lawn>>, mut commands: Commands) {
    commands.entity(*lawn).despawn();
}

// why: a land needs shadows much farther away, and turns the sun to the south-west
fn spawn_sun(
    land: Option<Res<Land>>,
    previous: Query<Entity, With<DirectionalLight>>,
    mut commands: Commands,
) {
    for sun in &previous {
        commands.entity(sun).despawn();
    }
    let maximum_distance = if land.is_some() {
        LAND_SHADOW_DISTANCE_METERS
    } else {
        SHADOW_DISTANCE_METERS
    };
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance,
            ..default()
        }
        .build(),
        Transform::from_translation(TOWARDS_SUN).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn turn_sun(place: Res<HousePlace>, mut sun: Single<&mut Transform, With<DirectionalLight>>) {
    let towards_sun = place.to_house().rotation * TOWARDS_AFTERNOON_SUN;
    **sun = Transform::from_translation(towards_sun).looking_at(Vec3::ZERO, Vec3::Y);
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

fn surround_with_sky(
    camera: On<Add<Camera3d>>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    let sky = EnvironmentMapLight::hemispherical_gradient(
        &mut images,
        SKY_COLOR,
        HORIZON_COLOR,
        LAWN_GLOW_COLOR,
    );
    commands
        .entity(camera.entity)
        .insert(sky.with_intensity(SKY_BRIGHTNESS));
}

fn level_lawn(house: Res<House>, mut lawn: Single<&mut Transform, With<Lawn>>) {
    lawn.translation.y = house.ground;
}
