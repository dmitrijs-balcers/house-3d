use crate::{
    sky::{Sky, SkySystems, clockwise_radians},
    ui::widget,
    view::camera::{Orbit, View},
};
use bevy::{prelude::*, ui_widgets::Activate};
use std::f32::consts::{FRAC_PI_2, PI};

const DIAL_PIXELS: f32 = 92.0;
const LETTER_PIXELS: f32 = 16.0;
const LETTERS_FROM_MIDDLE_PIXELS: f32 = 29.0;
const BODY_PIXELS: f32 = 10.0;
const BODIES_FROM_MIDDLE_PIXELS: f32 = DIAL_PIXELS / 2.0 - 1.0;
const NEEDLE_PIXELS: Vec2 = Vec2::new(4.0, 32.0);
const NORTH_COLOR: Color = Color::srgb(0.85, 0.1, 0.1);
const SOUTH_COLOR: Color = Color::srgb(0.7, 0.7, 0.7);
const SUN_COLOR: Color = Color::srgb(0.98, 0.72, 0.1);
const MOON_COLOR: Color = Color::srgb(0.45, 0.53, 0.72);

#[derive(Component)]
struct Compass;

#[derive(Component)]
struct Needle;

#[derive(Component, Clone, Copy)]
enum Mark {
    Letter { clockwise_from_north: f32 },
    Sun,
    Moon,
}

impl Mark {
    fn pixels(self) -> f32 {
        match self {
            Self::Letter { .. } => LETTER_PIXELS,
            Self::Sun | Self::Moon => BODY_PIXELS,
        }
    }

    fn pixels_from_middle(self) -> f32 {
        match self {
            Self::Letter { .. } => LETTERS_FROM_MIDDLE_PIXELS,
            Self::Sun | Self::Moon => BODIES_FROM_MIDDLE_PIXELS,
        }
    }

    fn is_shown(self, sky: &Sky) -> bool {
        match self {
            Self::Letter { .. } => true,
            Self::Sun => sky.sun.y > 0.0,
            Self::Moon => sky.moon.y > 0.0,
        }
    }

    fn clockwise_on_dial(self, sky: &Sky, heading: Vec3) -> f32 {
        match self {
            Self::Letter {
                clockwise_from_north,
            } => clockwise_radians(heading, sky.north) + clockwise_from_north,
            Self::Sun => clockwise_radians(heading, sky.sun),
            Self::Moon => clockwise_radians(heading, sky.moon),
        }
    }

    fn node(self) -> Node {
        Node {
            position_type: PositionType::Absolute,
            width: px(self.pixels()),
            height: px(self.pixels()),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::MAX,
            ..default()
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(face_north)
        .add_systems(PostUpdate, turn.in_set(SkySystems));
}

pub(super) fn spawn(card: &mut ChildSpawnerCommands) {
    card.spawn((
        Compass,
        widget::dial("Turn the view to the north", DIAL_PIXELS),
    ))
    .with_children(|dial| {
        dial.spawn((
            Needle,
            Node {
                width: px(NEEDLE_PIXELS.x),
                height: px(NEEDLE_PIXELS.y),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            children![half_needle(NORTH_COLOR), half_needle(SOUTH_COLOR)],
        ));
        for (letter, clockwise_from_north) in
            [("N", 0.0), ("E", FRAC_PI_2), ("S", PI), ("W", -FRAC_PI_2)]
        {
            let mark = Mark::Letter {
                clockwise_from_north,
            };
            dial.spawn((mark, mark.node(), children![widget::label(letter)]));
        }
        for (body, color) in [(Mark::Sun, SUN_COLOR), (Mark::Moon, MOON_COLOR)] {
            dial.spawn((body, body.node(), BackgroundColor(color)));
        }
    });
}

fn half_needle(color: Color) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: percent(50),
            ..default()
        },
        BackgroundColor(color),
    )
}

// why: a camera that looks straight down still has its upper edge towards something
fn heading(camera: &Transform) -> Vec3 {
    (*camera.forward() + *camera.up()).with_y(0.0)
}

fn on_dial(clockwise_radians: f32, pixels_from_middle: f32) -> Vec2 {
    let (sine, cosine) = clockwise_radians.sin_cos();
    Vec2::new(sine, -cosine) * pixels_from_middle
}

fn turn(
    sky: Res<Sky>,
    camera: Single<&Transform, With<Camera3d>>,
    mut needle: Single<&mut UiTransform, With<Needle>>,
    mut marks: Query<(&Mark, &mut Node)>,
) {
    let heading = heading(&camera);
    let to_north = Rot2::radians(clockwise_radians(heading, sky.north));
    needle.set_if_neq(UiTransform::from_rotation(to_north));
    for (mark, mut node) in &mut marks {
        let corner = Vec2::splat((DIAL_PIXELS - mark.pixels()) / 2.0)
            + on_dial(
                mark.clockwise_on_dial(&sky, heading),
                mark.pixels_from_middle(),
            );
        let placed = Node {
            left: px(corner.x),
            top: px(corner.y),
            display: widget::shown_if(mark.is_shown(&sky)),
            ..mark.node()
        };
        node.set_if_neq(placed);
    }
}

fn face_north(
    activated: On<Activate>,
    compass: Query<(), With<Compass>>,
    sky: Res<Sky>,
    view: Res<View>,
    camera: Single<(&mut Orbit, &mut Transform)>,
) {
    if compass.contains(activated.entity) && *view == View::Orbit {
        let (mut orbit, mut transform) = camera.into_inner();
        orbit.face(sky.north);
        *transform = orbit.transform(*view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_stand_where_the_camera_sees_them() {
        let straight_down = Transform::default().looking_to(Vec3::NEG_Y, Vec3::X);
        let level = Transform::default().looking_to(Vec3::X, Vec3::Y);
        for camera in [straight_down, level] {
            let heading = heading(&camera);
            for (direction, place) in [
                (Vec3::X, Vec2::NEG_Y),
                (Vec3::Z, Vec2::X),
                (Vec3::NEG_Z, Vec2::NEG_X),
            ] {
                let found = on_dial(clockwise_radians(heading, direction), 1.0);
                assert!(found.abs_diff_eq(place, 1e-5), "{direction}: {found}");
            }
        }
    }
}
