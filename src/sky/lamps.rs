use crate::{
    house::{House, HouseRoot, fixture::PENDANT_BOTTOM_METERS},
    installations::circuit::{Point, Shape, Stage},
    sky::{Sky, SkySystems, daylight::DAY_SHADOW_MAP_PIXELS},
    view::camera::View,
};
use bevy::{
    light::{DirectionalLightShadowMap, PointLightShadowMap},
    prelude::*,
    window::RequestRedraw,
};

const LUMENS_PER_WATT: f32 = 100.0;
// why: the camera is set for daylight, in which real lamps would hardly be seen
const BOOST: f32 = 25.0;
const LAMP_COLOR: Color = Color::srgb(1.0, 0.83, 0.62);
const REACH_METERS: f32 = 12.0;
const CONE_DEGREES: f32 = 85.0;
const FULL_LIGHT_CONE_DEGREES: f32 = 75.0;
// why: every lamp adds a shadow map as large as that of the moon, and large ones would take gigabytes
const NIGHT_SHADOW_MAP_PIXELS: usize = 1024;
// why: Bevy keeps this texture even though no lamp is a point light
const UNUSED_SHADOW_MAP_PIXELS: usize = 1;

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
enum Lamps {
    #[default]
    Off,
    On,
}

#[derive(Component)]
struct Lamp;

pub fn plugin(app: &mut App) {
    app.init_resource::<Lamps>()
        .insert_resource(PointLightShadowMap {
            size: UNUSED_SHADOW_MAP_PIXELS,
        })
        .add_observer(spawn)
        .add_systems(
            PostUpdate,
            (
                switch.run_if(resource_changed::<Sky>.or_eager(resource_changed::<View>)),
                shine.run_if(resource_changed::<Lamps>.or_eager(any_match_filter::<Added<Lamp>>)),
            )
                .chain()
                .in_set(SkySystems),
        );
}

fn spawn(root: On<Add<HouseRoot>>, house: Res<House>, mut commands: Commands) {
    let circuits = (house.electrics.iter()).flat_map(|electrics| electrics.circuits_in(Stage::Now));
    for point in circuits.flat_map(|circuit| &circuit.points) {
        if let Some(bulb) = bulb(point) {
            commands.spawn((
                Lamp,
                // why: a point light draws its shadows six times, which made night frames slow
                SpotLight {
                    color: LAMP_COLOR,
                    intensity: point.device.watts * LUMENS_PER_WATT * BOOST,
                    range: REACH_METERS,
                    outer_angle: CONE_DEGREES.to_radians(),
                    inner_angle: FULL_LIGHT_CONE_DEGREES.to_radians(),
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::from_translation(bulb).looking_to(Vec3::NEG_Y, Vec3::Z),
                Visibility::Hidden,
                ChildOf(root.entity),
            ));
        }
    }
}

// why: just outside the model of the lamp, which would otherwise keep the light inside
fn bulb(point: &Point) -> Option<Vec3> {
    const GAP_METERS: f32 = 0.05;
    match point.device.shape {
        Shape::CeilingLight => Some(point.place + point.facing * (0.045 + GAP_METERS)),
        Shape::WallLight => {
            Some(point.place + point.facing * 0.045 + Vec3::NEG_Y * (0.103 + GAP_METERS))
        }
        Shape::Concealed => Some(point.place.with_y(PENDANT_BOTTOM_METERS - GAP_METERS)),
        Shape::Socket
        | Shape::DoubleSocket
        | Shape::Switch
        | Shape::SmokeAlarm
        | Shape::Connection
        | Shape::Wallbox => None,
    }
}

fn switch(sky: Res<Sky>, view: Res<View>, mut lamps: ResMut<Lamps>) {
    let needed = match *view {
        View::Orbit if sky.is_dark() => Lamps::On,
        View::Orbit | View::Plan => Lamps::Off,
    };
    lamps.set_if_neq(needed);
}

fn shine(
    lamps: Res<Lamps>,
    mut lights: Query<&mut Visibility, With<Lamp>>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let (visibility, size) = match *lamps {
        Lamps::On => (Visibility::Inherited, NIGHT_SHADOW_MAP_PIXELS),
        Lamps::Off => (Visibility::Hidden, DAY_SHADOW_MAP_PIXELS),
    };
    for mut light in &mut lights {
        light.set_if_neq(visibility);
    }
    if shadow_map.size != size {
        shadow_map.size = size;
        redraw.write(RequestRedraw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn every_light_of_the_house_shines_from_inside_the_room_below_it() {
        let house = house::askersund();
        let electrics = house.electrics.as_ref().unwrap();
        for point in electrics
            .circuits
            .iter()
            .flat_map(|circuit| &circuit.points)
        {
            let bulb = bulb(point);
            assert_eq!(bulb.is_some(), point.device.shape.is_light());
            assert!(bulb.is_none_or(|bulb| bulb.y > 1.5 && bulb.y < point.place.y));
        }
    }
}
