use crate::{
    geometry::polygon::area_around,
    house::{House, HouseRoot, roof::Roofs},
    sky::{SkySystems, daylight},
    view::{camera::View, shading::nearness_to_house},
};
use bevy::{light::ParallaxCorrection, prelude::*};

// why: only what comes through the windows and bounces off the walls lights a room without sun
const PART_OF_SKYLIGHT: f32 = 0.75;
const INDOOR_LIGHT_COLOR: Color = Color::srgb(0.93, 0.92, 0.89);
// why: the light changes inside the walls, where nobody sees it
const CHANGE_METERS: f32 = 0.15;

#[derive(Component)]
struct IndoorLight;

#[derive(Resource)]
struct BouncedLight(EnvironmentMapLight);

pub fn plugin(app: &mut App) {
    app.add_systems(PreStartup, mix_light)
        .add_observer(light_rooms)
        .add_systems(
            PostUpdate,
            follow_sky.after(daylight::shine).in_set(SkySystems),
        );
}

fn mix_light(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(BouncedLight(EnvironmentMapLight::solid_color(
        &mut images,
        INDOOR_LIGHT_COLOR,
    )));
}

fn light_rooms(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    light: Res<BouncedLight>,
    mut commands: Commands,
) {
    let corners = house.rooms.iter().flat_map(|room| room.outline.points());
    let Some(rooms) = area_around(corners.copied()) else {
        return;
    };
    for space in house.roofs.iter().flat_map(|roof| roof.space_below(rooms)) {
        commands.spawn((
            IndoorLight,
            LightProbe {
                falloff: CHANGE_METERS / space.scale,
            },
            light.0.clone(),
            ParallaxCorrection::None,
            space,
            ChildOf(root.entity),
        ));
    }
}

// why: rooms without a roof get the whole sky, and so do rooms too far away to look into
fn visibility(roofs: Roofs, view: View, nearness: f32) -> Visibility {
    if nearness > 0.0 {
        roofs.visibility_in(view)
    } else {
        Visibility::Hidden
    }
}

fn follow_sky(
    roofs: Res<Roofs>,
    view: Res<View>,
    camera: Single<(&Transform, &EnvironmentMapLight), (With<Camera3d>, Without<IndoorLight>)>,
    mut indoors: Query<(&mut EnvironmentMapLight, &mut Visibility), With<IndoorLight>>,
) {
    let (transform, sky) = *camera;
    let nearness = nearness_to_house(transform.translation);
    let intensity = sky.intensity * 1.0.lerp(PART_OF_SKYLIGHT, nearness);
    for (light, mut shown) in &mut indoors {
        light
            .map_unchanged(|light| &mut light.intensity)
            .set_if_neq(intensity);
        shown.set_if_neq(visibility(*roofs, *view, nearness));
    }
}
