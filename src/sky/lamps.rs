use crate::{
    house::{House, HouseRoot, fixture::PENDANT_BOTTOM_METERS, room::Room},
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
const OUTDOOR_REACH_METERS: f32 = 12.0;
// why: light fades to nothing at the end of its reach, which should not show in the corners of the room
const REACH_BEYOND_ROOM_METERS: f32 = 2.0;
// why: farther down, the widest light of a lamp on a wall has already gone through that wall
const SHADOWS_START_BELOW_LAMP_METERS: f32 = 0.01;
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
    reach: f32,
}

impl Bulb {
    fn light(self) -> impl Bundle {
        (
            Lamp,
            // why: a point light draws its shadows six times, which made night frames slow
            SpotLight {
                color: LAMP_COLOR,
                intensity: self.watts * LUMENS_PER_WATT * BOOST,
                range: self.reach,
                outer_angle: CONE_DEGREES.to_radians(),
                inner_angle: FULL_LIGHT_CONE_DEGREES.to_radians(),
                // why: light without shadows goes through walls
                shadow_maps_enabled: true,
                shadow_map_near_z: SHADOWS_START_BELOW_LAMP_METERS,
                ..default()
            },
            Transform::from_translation(self.place).looking_to(Vec3::NEG_Y, Vec3::Z),
            Visibility::Hidden,
        )
    }
}

fn spawn(root: On<Add<HouseRoot>>, house: Res<House>, mut commands: Commands) {
    for bulb in bulbs(&house) {
        commands.spawn((bulb.light(), ChildOf(root.entity)));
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
                reach: reach(place, &house.rooms),
            })
        })
        .collect()
}

// why: a lamp draws everything within its reach into its shadow map, so it should not go far beyond its room
fn reach(place: Vec3, rooms: &[Room]) -> f32 {
    (rooms.iter())
        .find(|room| room.outline.contains(place.xz()))
        .map_or(OUTDOOR_REACH_METERS, |room| {
            distance_to_farthest_corner(place, room) + REACH_BEYOND_ROOM_METERS
        })
}

fn distance_to_farthest_corner(place: Vec3, room: &Room) -> f32 {
    (room.outline.points().iter())
        .map(|corner| place.distance(Vec3::new(corner.x, 0.0, corner.y)))
        .fold(0.0, f32::max)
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
    use crate::{geometry::outline::rectangle, house, surfaces::surface::Surface};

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
    fn light_ends_beyond_the_farthest_corner_of_its_room() {
        let rooms = [Room {
            name: "Room".to_owned(),
            outline: rectangle(Vec2::ZERO, Vec2::new(3.0, 4.0)),
            floor: Surface::OakFloor,
        }];
        let above_first_corner = Vec3::new(0.001, 12.0, 0.001);
        let indoors = reach(above_first_corner, &rooms);
        assert!((indoors - 13.0 - REACH_BEYOND_ROOM_METERS).abs() < 0.01);
        let outdoors = reach(Vec3::new(9.0, 2.0, 9.0), &rooms);
        assert!((outdoors - OUTDOOR_REACH_METERS).abs() < f32::EPSILON);
    }
}
