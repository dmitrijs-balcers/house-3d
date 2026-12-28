use crate::{
    camera::View,
    house::House,
    surface::{Surface, Surfaces},
};
use bevy::{
    camera::visibility::VisibilitySystems,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, PointLightShadowMap},
    prelude::*,
};

const GROUND_SIZE_METERS: f32 = 80.0;
const SHADOW_MAP_PIXELS: usize = 4096;
const SHADOW_DISTANCE_METERS: f32 = 60.0;
const SKY_COLOR: Color = Color::srgb(0.72, 0.83, 0.94);
const TOWARDS_SUN: Vec3 = Vec3::new(-4.0, 7.0, 8.0);
const HORIZON_COLOR: Color = Color::srgb(0.95, 0.95, 0.93);
const LAWN_GLOW_COLOR: Color = Color::srgb(0.42, 0.45, 0.36);
const SKY_BRIGHTNESS: f32 = 1100.0;

#[derive(Component)]
struct Lawn;

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(SKY_COLOR))
        // why: the sky below lights the shade, and it also gives the glass something to reflect
        .insert_resource(GlobalAmbientLight::NONE)
        // why: Bevy reserves 24 MB for this texture even with no point lights
        .insert_resource(PointLightShadowMap { size: 1 })
        .insert_resource(DirectionalLightShadowMap {
            size: SHADOW_MAP_PIXELS,
        })
        .add_systems(Startup, spawn)
        // why: after Update, where the view is switched and the house is loaded
        .add_systems(
            PostUpdate,
            (
                show_lawn
                    .run_if(resource_changed::<View>)
                    .before(VisibilitySystems::VisibilityPropagate),
                level_lawn
                    .run_if(resource_exists_and_changed::<House>)
                    .before(TransformSystems::Propagate),
            ),
        )
        .add_observer(surround_with_sky);
}

fn spawn(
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
        Mesh3d(meshes.add(Surface::Grass.wrap(ground)?)),
        surfaces.material(Surface::Grass),
    ));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: SHADOW_DISTANCE_METERS,
            ..default()
        }
        .build(),
        Transform::from_translation(TOWARDS_SUN).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    Ok(())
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

// why: dark dimension lines around the plan cannot be read on grass
fn show_lawn(view: Res<View>, mut lawn: Single<&mut Visibility, With<Lawn>>) {
    **lawn = match *view {
        View::Orbit => Visibility::Inherited,
        View::Plan => Visibility::Hidden,
    };
}
