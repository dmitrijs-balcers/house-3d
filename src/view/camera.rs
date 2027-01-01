use crate::ui::widget;
use bevy::{
    camera::ScalingMode,
    core_pipeline::tonemapping::Tonemapping,
    input::{
        common_conditions::input_just_pressed,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    },
    picking::hover::HoverMap,
    prelude::*,
    render::view::NoIndirectDrawing,
};
use std::{
    f32::consts::{FRAC_PI_2, FRAC_PI_4},
    mem,
};

const VIEW_KEY: KeyCode = KeyCode::KeyP;
const ORBIT_RADIANS_PER_PIXEL: f32 = 0.005;
const PAN_METERS_PER_PIXEL_AT_ONE_METER: f32 = 0.001;
const ZOOM_PER_LINE: f32 = 0.1;
// why: trackpads report scrolling in pixels, mouse wheels in lines
const PIXELS_PER_LINE: f32 = 100.0;
const MIN_DISTANCE: f32 = 1.0;
const MAX_DISTANCE: f32 = 100.0;
const MAX_LAND_DISTANCE: f32 = 400.0;
// why: from here on the plan would show less than the whole house, or the house too small to read
const LOST_HOUSE_METERS: f32 = 20.0;
const LOST_HOUSE_DISTANCE: f32 = 50.0;
const START: Orbit = Orbit {
    target: Vec3::ZERO,
    yaw: FRAC_PI_4,
    pitch: 0.6,
    distance: 27.0,
};
// why: from above the tallest trees, which hide the house from anywhere lower
const LAND_START: Orbit = Orbit {
    pitch: 1.0,
    distance: 75.0,
    ..START
};
const MIN_PITCH_ABOVE_FLOOR: f32 = 0.05;
// why: looking straight down leaves the camera's "up" direction undefined
const MAX_PITCH: f32 = FRAC_PI_2 - 0.01;

#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) enum View {
    #[default]
    Orbit,
    Plan,
}

impl View {
    fn toggled(self) -> Self {
        match self {
            Self::Orbit => Self::Plan,
            Self::Plan => Self::Orbit,
        }
    }
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum PlanStyle {
    #[default]
    Drawing,
    Textured,
}

impl PlanStyle {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Drawing => Self::Textured,
            Self::Textured => Self::Drawing,
        }
    }
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum Surroundings {
    #[default]
    Lawn,
    Land,
}

impl Surroundings {
    fn start(self) -> Orbit {
        match self {
            Self::Lawn => START,
            Self::Land => LAND_START,
        }
    }

    fn farthest(self, view: View) -> f32 {
        match (self, view) {
            (Self::Land, View::Orbit) => MAX_LAND_DISTANCE,
            _ => MAX_DISTANCE,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<View>()
        .init_resource::<Surroundings>()
        .add_systems(Startup, spawn)
        .add_systems(
            Update,
            (
                toggle_view.run_if(input_just_pressed(VIEW_KEY)),
                control,
                start_over.run_if(resource_changed::<Surroundings>),
            )
                .chain(),
        );
}

#[derive(Component, Clone, Copy)]
pub(crate) struct Orbit {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Orbit {
    fn rotate(&mut self, pixels: Vec2) {
        self.yaw -= pixels.x * ORBIT_RADIANS_PER_PIXEL;
        self.pitch = (self.pitch + pixels.y * ORBIT_RADIANS_PER_PIXEL)
            .clamp(MIN_PITCH_ABOVE_FLOOR, MAX_PITCH);
    }

    fn pan_along_floor(&mut self, pixels: Vec2, view: View) {
        let screen_yaw = match view {
            View::Orbit => self.yaw,
            View::Plan => 0.0,
        };
        let floor_move = Vec3::new(-pixels.x, 0.0, -pixels.y)
            * PAN_METERS_PER_PIXEL_AT_ONE_METER
            * self.distance;
        self.target += Quat::from_rotation_y(screen_yaw) * floor_move;
    }

    fn zoom(&mut self, lines: f32, farthest: f32) {
        self.distance =
            (self.distance * (-lines * ZOOM_PER_LINE).exp()).clamp(MIN_DISTANCE, farthest);
    }

    // why: the movement may turn only around the upright axis
    pub(crate) fn carry(&mut self, movement: Isometry3d) {
        let (turned, _, _) = movement.rotation.to_euler(EulerRot::YXZ);
        self.target = movement * self.target;
        self.yaw += turned;
    }

    pub(crate) fn face(&mut self, heading: Vec3) {
        self.yaw = (-heading.x).atan2(-heading.z);
    }

    fn has_lost_house(&self) -> bool {
        self.target.length() > LOST_HOUSE_METERS || self.distance > LOST_HOUSE_DISTANCE
    }

    pub(crate) fn transform(&self, view: View) -> Transform {
        let (rotation, distance) = match view {
            View::Orbit => (
                Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0),
                self.distance,
            ),
            // why: without perspective the height changes nothing, but a low camera would cut off walls
            View::Plan => (Quat::from_rotation_x(-FRAC_PI_2), MAX_DISTANCE),
        };
        Transform::from_translation(self.target + rotation * Vec3::Z * distance)
            .with_rotation(rotation)
    }

    fn projection(&self, view: View) -> Projection {
        match view {
            View::Orbit => PerspectiveProjection::default().into(),
            View::Plan => OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: self.visible_height_at_target(),
                },
                ..OrthographicProjection::default_3d()
            }
            .into(),
        }
    }

    fn visible_height_at_target(&self) -> f32 {
        2.0 * self.distance * (PerspectiveProjection::default().fov / 2.0).tan()
    }
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        // why: keeps colors true, while Bevy's default needs an extra lookup texture
        Tonemapping::KhronosPbrNeutral,
        START.transform(View::default()),
        START,
        // why: without it the walk wander-turaida-5, which is by day, ends with stray triangles in Bevy 0.20.1
        NoIndirectDrawing,
    ));
}

fn start_over(
    surroundings: Res<Surroundings>,
    view: Res<View>,
    camera: Single<(&mut Orbit, &mut Transform, &mut Projection)>,
) {
    let (mut orbit, mut transform, mut projection) = camera.into_inner();
    *orbit = surroundings.start();
    *transform = orbit.transform(*view);
    *projection = orbit.projection(*view);
}

fn toggle_view(mut view: ResMut<View>) {
    *view = view.toggled();
}

pub(crate) fn control(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    hovered: Res<HoverMap>,
    interface: Query<(), With<Node>>,
    view: Res<View>,
    surroundings: Res<Surroundings>,
    mut far_from_house: Local<Option<Orbit>>,
    camera: Single<(&mut Orbit, &mut Transform, &mut Projection)>,
) {
    let right = buttons.pressed(MouseButton::Right);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let pan = buttons.pressed(MouseButton::Middle) || (right && (shift || *view == View::Plan));
    let dragging = (right || pan) && motion.delta != Vec2::ZERO;
    let scrolled = if widget::is_over_card(&hovered, &interface) {
        0.0
    } else {
        scroll.delta.y
    };
    if !dragging && scrolled == 0.0 && !view.is_changed() {
        return;
    }

    let (mut orbit, mut transform, mut projection) = camera.into_inner();
    // why: the plan shows only the house, which may be out of sight on the land
    if *surroundings == Surroundings::Land && view.is_changed() {
        match *view {
            View::Plan if orbit.has_lost_house() => {
                *far_from_house = Some(mem::replace(&mut *orbit, START));
            }
            View::Orbit => {
                if let Some(before) = far_from_house.take() {
                    *orbit = before;
                }
            }
            View::Plan => {}
        }
    }
    if dragging && pan {
        orbit.pan_along_floor(motion.delta, *view);
    } else if dragging {
        orbit.rotate(motion.delta);
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scrolled,
        MouseScrollUnit::Pixel => scrolled / PIXELS_PER_LINE,
    };
    orbit.zoom(lines, surroundings.farthest(*view));
    *transform = orbit.transform(*view);
    *projection = orbit.projection(*view);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORBIT: Orbit = Orbit {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.6,
        distance: 14.0,
    };

    #[test]
    fn camera_looks_at_target_from_its_distance() {
        let transform = ORBIT.transform(View::Orbit);
        let to_target = ORBIT.target - transform.translation;

        assert!((to_target.length() - ORBIT.distance).abs() < 1e-4);
        assert!(transform.forward().dot(to_target.normalize()) > 0.9999);
    }

    #[test]
    fn camera_faces_the_heading_it_is_turned_to() {
        for heading in [Vec3::NEG_Z, Vec3::X, Vec3::new(-0.6, 0.0, 0.8)] {
            let mut orbit = ORBIT;
            orbit.face(heading);
            let forward = orbit.transform(View::Orbit).forward().with_y(0.0);
            assert!(forward.normalize().abs_diff_eq(heading, 1e-5));
        }
    }

    #[test]
    fn extreme_drags_keep_camera_above_floor() {
        for vertical_drag in [-1e6, 1e6] {
            let mut orbit = ORBIT;
            orbit.rotate(Vec2::new(0.0, vertical_drag));
            assert!(orbit.transform(View::Orbit).translation.y > 0.0);
        }
    }

    #[test]
    fn panning_never_leaves_the_floor() {
        let mut orbit = ORBIT;
        orbit.rotate(Vec2::new(300.0, 100.0));
        orbit.pan_along_floor(Vec2::new(50.0, -80.0), View::Orbit);

        assert!(orbit.target.length() > 0.0);
        assert!(orbit.target.y.abs() < f32::EPSILON);
    }

    #[test]
    fn scrolling_up_zooms_in_until_the_limit() {
        let mut orbit = ORBIT;
        orbit.zoom(1.0, MAX_DISTANCE);
        assert!(orbit.distance < ORBIT.distance);

        orbit.zoom(1000.0, MAX_DISTANCE);
        assert!((orbit.distance - MIN_DISTANCE).abs() < f32::EPSILON);
    }

    #[test]
    fn plan_view_shows_x_to_the_right_and_plan_y_downwards() {
        let mut orbit = ORBIT;
        orbit.rotate(Vec2::new(300.0, 100.0));
        let transform = orbit.transform(View::Plan);

        assert!(transform.right().abs_diff_eq(Vec3::X, 1e-5));
        assert!(transform.up().abs_diff_eq(Vec3::NEG_Z, 1e-5));
        assert!(transform.forward().abs_diff_eq(Vec3::NEG_Y, 1e-5));
    }

    #[test]
    fn carried_camera_sees_the_moved_land_as_before() {
        let mut orbit = ORBIT;
        orbit.rotate(Vec2::new(300.0, 100.0));
        let movement = Isometry3d::new(Vec3::new(7.0, -0.4, 3.0), Quat::from_rotation_y(0.7));
        let before = Transform::from_isometry(movement) * orbit.transform(View::Orbit);
        orbit.carry(movement);
        let after = orbit.transform(View::Orbit);

        assert!(after.translation.abs_diff_eq(before.translation, 1e-4));
        assert!(after.rotation.angle_between(before.rotation) < 1e-3);
    }

    #[test]
    fn panning_in_plan_view_ignores_yaw() {
        let mut orbit = ORBIT;
        orbit.rotate(Vec2::new(300.0, 0.0));
        orbit.pan_along_floor(Vec2::new(-50.0, 0.0), View::Plan);

        assert!(orbit.target.x > 0.0);
        assert!(orbit.target.z.abs() < 1e-6);
    }

    #[test]
    fn leaving_plan_view_restores_the_orbit_camera() {
        let mut orbit = ORBIT;
        orbit.rotate(Vec2::new(300.0, 100.0));
        let before = orbit.transform(View::Orbit);
        orbit.pan_along_floor(Vec2::ZERO, View::Plan);
        orbit.zoom(0.0, MAX_DISTANCE);

        assert_eq!(orbit.transform(View::Orbit.toggled().toggled()), before);
    }
}
