use crate::{
    sky::{Sky, SkySystems, clockwise_radians},
    ui::{tooltip::spawn_tooltip_above, widget},
    view::{
        camera::{Middle, View},
        flight::Flight,
        orbit::Orbit,
    },
};
use bevy::{prelude::*, ui_widgets::Activate};

const DIAL_PIXELS: f32 = 26.0;
const DIAL_BORDER_PIXELS: f32 = 1.0;
const DIAL_BLEED_PIXELS: f32 = 4.0;
const BODY_PIXELS: f32 = 5.0;
const BODIES_FROM_MIDDLE_PIXELS: f32 = (DIAL_PIXELS - BODY_PIXELS) / 2.0;
const NEEDLE_PIXELS: Vec2 = Vec2::new(4.0, 18.0);
const DIAL_COLOR: Color = Color::srgb(0.831, 0.831, 0.831);
const NORTH_COLOR: Color = Color::srgb(0.85, 0.1, 0.1);
const SOUTH_COLOR: Color = Color::srgb(0.7, 0.7, 0.7);
const SUN_COLOR: Color = Color::srgb(0.98, 0.72, 0.1);
const MOON_COLOR: Color = Color::srgb(0.45, 0.53, 0.72);

#[derive(Component)]
struct Compass;

#[derive(Component)]
struct Needle;

#[derive(Component, Clone, Copy)]
enum Body {
    Sun,
    Moon,
}

impl Body {
    fn direction(self, sky: &Sky) -> Vec3 {
        match self {
            Self::Sun => sky.sun,
            Self::Moon => sky.moon,
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Sun => SUN_COLOR,
            Self::Moon => MOON_COLOR,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(face_north).add_systems(
        PostUpdate,
        (turn, show_in_view.run_if(resource_changed::<View>)).in_set(SkySystems),
    );
}

pub(super) fn spawn(bar: &mut ChildSpawnerCommands) {
    bar.spawn((
        Compass,
        // why: a screen reader cannot read a needle
        AccessibleLabel::new("Turn the view to the north"),
        widget::bar_button(),
    ))
    .with_children(|button| {
        button.spawn(dial()).with_children(|dial| {
            dial.spawn(needle());
            for body in [Body::Moon, Body::Sun] {
                dial.spawn((body, body_node(Vec2::ZERO), BackgroundColor(body.color())));
            }
        });
        // why: a longer name would reach past the left edge of the screen
        spawn_tooltip_above(button, "North", None);
    });
}

fn dial() -> impl Bundle {
    (
        Node {
            width: px(DIAL_PIXELS),
            height: px(DIAL_PIXELS),
            // why: the padding of the button is made for text and would leave the dial too much space
            margin: UiRect::horizontal(px(-DIAL_BLEED_PIXELS)),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(DIAL_BORDER_PIXELS)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(DIAL_COLOR),
    )
}

fn needle() -> impl Bundle {
    let half = |color, border_radius| {
        (
            Node {
                width: percent(100),
                height: percent(50),
                border_radius,
                ..default()
            },
            BackgroundColor(color),
        )
    };
    let tip = px(NEEDLE_PIXELS.x / 2.0);
    (
        Needle,
        Node {
            width: px(NEEDLE_PIXELS.x),
            height: px(NEEDLE_PIXELS.y),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        children![
            half(NORTH_COLOR, BorderRadius::top(tip)),
            half(SOUTH_COLOR, BorderRadius::bottom(tip)),
        ],
    )
}

fn body_node(from_middle: Vec2) -> Node {
    // why: an absolute position starts inside the border
    let middle = Vec2::splat(DIAL_PIXELS / 2.0 - DIAL_BORDER_PIXELS);
    let corner = middle + from_middle - Vec2::splat(BODY_PIXELS / 2.0);
    Node {
        position_type: PositionType::Absolute,
        left: px(corner.x),
        top: px(corner.y),
        width: px(BODY_PIXELS),
        height: px(BODY_PIXELS),
        border_radius: BorderRadius::MAX,
        ..default()
    }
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
    mut bodies: Query<(&Body, &mut Node)>,
) {
    let heading = heading(&camera);
    let to_north = Rot2::radians(clockwise_radians(heading, sky.north));
    needle.set_if_neq(UiTransform::from_rotation(to_north));
    for (body, mut node) in &mut bodies {
        let direction = body.direction(&sky);
        let clockwise = clockwise_radians(heading, direction);
        node.set_if_neq(Node {
            display: widget::shown_if(direction.y > 0.0),
            ..body_node(on_dial(clockwise, BODIES_FROM_MIDDLE_PIXELS))
        });
    }
}

// why: a drawing of a wall has no north
fn show_in_view(view: Res<View>, mut compass: Single<&mut Node, With<Compass>>) {
    compass.display = match *view {
        View::Orbit | View::Plan => Display::Flex,
        View::Wall { .. } => Display::None,
    };
}

fn face_north(
    activated: On<Activate>,
    compass: Query<(), With<Compass>>,
    sky: Res<Sky>,
    view: Res<View>,
    orbit: Single<&Orbit>,
    mut middle: Middle,
    mut flight: ResMut<Flight>,
) {
    if compass.contains(activated.entity) && *view == View::Orbit {
        let mut goal = **orbit;
        middle.aim(&mut goal);
        goal.face(sky.north);
        flight.start(&orbit, goal, *view);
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
