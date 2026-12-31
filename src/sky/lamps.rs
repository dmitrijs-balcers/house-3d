use crate::{
    house::{House, HouseRoot, fixture::PENDANT_BOTTOM_METERS, room::Room},
    installations::circuit::{Point, Shape, Stage},
    sky::{Sky, SkySystems, daylight::DAY_SHADOW_MAP_PIXELS},
    view::camera::View,
};
use bevy::{
    light::{DirectionalLightShadowMap, PointLightShadowMap},
    math::FloatOrd,
    platform::collections::HashMap,
    prelude::*,
    window::RequestRedraw,
};
use std::cmp::Reverse;

const LUMENS_PER_WATT: f32 = 100.0;
// why: the camera is set for daylight, in which real lamps would hardly be seen
const BOOST: f32 = 25.0;
const LAMP_COLOR: Color = Color::srgb(1.0, 0.83, 0.62);
const REACH_METERS: f32 = 12.0;
// why: every shadow map draws the house once more, and those of 26 lamps took a third of a night frame
const LAMPS_WITH_SHADOWS: usize = 8;
// why: light without shadows goes through walls, so it must not spread farther on the floor from a high lamp
const FLOOR_SPREAD_WITHOUT_SHADOWS_METERS: f32 = 3.5;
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

#[derive(Debug, Clone, Copy, PartialEq)]
struct Bulb {
    place: Vec3,
    watts: f32,
    room: Option<usize>,
}

impl Bulb {
    fn reach_without_shadows(&self) -> f32 {
        // why: light that leaks into the lit house hardly shows, and a short reach would leave the terrace dark
        self.room.map_or(REACH_METERS, |_| {
            self.place.y.hypot(FLOOR_SPREAD_WITHOUT_SHADOWS_METERS)
        })
    }
}

fn spawn(root: On<Add<HouseRoot>>, house: Res<House>, mut commands: Commands) {
    let bulbs = most_important_first(bulbs(&house), &house.rooms);
    for (number, bulb) in bulbs.into_iter().enumerate() {
        let has_shadows = number < LAMPS_WITH_SHADOWS;
        commands.spawn((
            Lamp,
            // why: a point light draws its shadows six times, which made night frames slow
            SpotLight {
                color: LAMP_COLOR,
                intensity: bulb.watts * LUMENS_PER_WATT * BOOST,
                range: if has_shadows {
                    REACH_METERS
                } else {
                    bulb.reach_without_shadows()
                },
                outer_angle: CONE_DEGREES.to_radians(),
                inner_angle: FULL_LIGHT_CONE_DEGREES.to_radians(),
                shadow_maps_enabled: has_shadows,
                ..default()
            },
            Transform::from_translation(bulb.place).looking_to(Vec3::NEG_Y, Vec3::Z),
            Visibility::Hidden,
            ChildOf(root.entity),
        ));
    }
}

fn bulbs(house: &House) -> Vec<Bulb> {
    (house.electrics.iter())
        .flat_map(|electrics| electrics.circuits_in(Stage::Now))
        .flat_map(|circuit| &circuit.points)
        .filter_map(|point| {
            bulb_place(point).map(|place| Bulb {
                place,
                watts: point.device.watts,
                room: (house.rooms.iter()).position(|room| room.outline.contains(place.xz())),
            })
        })
        .collect()
}

// why: the choice ignores the camera, because shadows that come and go while it moves would flicker
fn most_important_first(mut bulbs: Vec<Bulb>, rooms: &[Room]) -> Vec<Bulb> {
    bulbs.sort_by(|a, b| b.watts.total_cmp(&a.watts));
    let mut lamps_in_room = HashMap::<usize, f32>::new();
    let mut ranked: Vec<_> = (bulbs.into_iter())
        .map(|bulb| {
            let square_meters_per_lamp = bulb.room.map_or(0.0, |number| {
                let lamps = lamps_in_room.entry(number).or_default();
                *lamps += 1.0;
                rooms.get(number).map_or(0.0, |room| room.outline.area()) / *lamps
            });
            (Reverse(FloatOrd(square_meters_per_lamp)), bulb)
        })
        .collect();
    ranked.sort_by_key(|&(rank, _)| rank);
    ranked.into_iter().map(|(_, bulb)| bulb).collect()
}

// why: just outside the model of the lamp, which would otherwise keep the light inside
fn bulb_place(point: &Point) -> Option<Vec3> {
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
            let bulb = bulb_place(point);
            assert_eq!(bulb.is_some(), point.device.shape.is_light());
            assert!(bulb.is_none_or(|bulb| bulb.y > 1.5 && bulb.y < point.place.y));
        }
    }

    #[test]
    fn larger_rooms_get_more_shadows_and_lamps_outdoors_get_none() {
        let house = house::askersund();
        let bulbs = most_important_first(bulbs(&house), &house.rooms);
        assert!(bulbs.len() > LAMPS_WITH_SHADOWS);
        let shadows_in = |name: &str| {
            let room = house.rooms.iter().position(|room| room.name == name);
            assert!(room.is_some());
            let with_shadows = bulbs.iter().take(LAMPS_WITH_SHADOWS);
            with_shadows.filter(|bulb| bulb.room == room).count()
        };
        assert_eq!(shadows_in("Living room and kitchen"), 3);
        assert_eq!(shadows_in("Bedroom 1"), 1);
        assert_eq!(shadows_in("Closet"), 0);
        assert!((bulbs.iter().take(LAMPS_WITH_SHADOWS)).all(|bulb| bulb.room.is_some()));
    }

    #[test]
    fn light_without_shadows_reaches_the_floor_but_not_as_far_as_with_them() {
        for house in house::all() {
            for bulb in bulbs(&house) {
                let reach = bulb.reach_without_shadows();
                assert!(reach > bulb.place.y && reach <= REACH_METERS, "{bulb:?}");
            }
        }
    }
}
