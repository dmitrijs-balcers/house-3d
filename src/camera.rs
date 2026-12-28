use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

const ORBIT_RADIANS_PER_PIXEL: f32 = 0.005;
const PAN_METERS_PER_PIXEL_AT_ONE_METER: f32 = 0.001;
const ZOOM_PER_LINE: f32 = 0.1;
// why: trackpads report scrolling in pixels, mouse wheels in lines
const PIXELS_PER_LINE: f32 = 100.0;
const MIN_DISTANCE: f32 = 1.0;
const MAX_DISTANCE: f32 = 100.0;
const MIN_PITCH_ABOVE_FLOOR: f32 = 0.05;
// why: looking straight down leaves the camera's "up" direction undefined
const MAX_PITCH: f32 = FRAC_PI_2 - 0.01;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn).add_systems(Update, control);
}

#[derive(Component, Clone, Copy)]
struct Orbit {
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

    fn pan_along_floor(&mut self, pixels: Vec2) {
        let floor_move = Vec3::new(-pixels.x, 0.0, -pixels.y)
            * PAN_METERS_PER_PIXEL_AT_ONE_METER
            * self.distance;
        self.target += Quat::from_rotation_y(self.yaw) * floor_move;
    }

    fn zoom(&mut self, lines: f32) {
        self.distance =
            (self.distance * (-lines * ZOOM_PER_LINE).exp()).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    fn transform(&self) -> Transform {
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0);
        Transform::from_translation(self.target + rotation * Vec3::Z * self.distance)
            .with_rotation(rotation)
    }
}

fn spawn(mut commands: Commands) {
    let orbit = Orbit {
        target: Vec3::ZERO,
        yaw: FRAC_PI_4,
        pitch: 0.6,
        distance: 14.0,
    };
    commands.spawn((
        Camera3d::default(),
        // why: keeps colors true, while Bevy's default needs an extra lookup texture
        Tonemapping::KhronosPbrNeutral,
        orbit.transform(),
        orbit,
    ));
}

fn control(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    camera: Single<(&mut Orbit, &mut Transform)>,
) {
    let right = buttons.pressed(MouseButton::Right);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let pan = buttons.pressed(MouseButton::Middle) || (right && shift);
    let dragging = (right || pan) && motion.delta != Vec2::ZERO;
    if !dragging && scroll.delta.y == 0.0 {
        return;
    }

    let (mut orbit, mut transform) = camera.into_inner();
    if dragging && pan {
        orbit.pan_along_floor(motion.delta);
    } else if dragging {
        orbit.rotate(motion.delta);
    }
    orbit.zoom(match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
    });
    *transform = orbit.transform();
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
        let transform = ORBIT.transform();
        let to_target = ORBIT.target - transform.translation;

        assert!((to_target.length() - ORBIT.distance).abs() < 1e-4);
        assert!(transform.forward().dot(to_target.normalize()) > 0.9999);
    }

    #[test]
    fn extreme_drags_keep_camera_above_floor() {
        for vertical_drag in [-1e6, 1e6] {
            let mut orbit = ORBIT;
            orbit.rotate(Vec2::new(0.0, vertical_drag));
            assert!(orbit.transform().translation.y > 0.0);
        }
    }

    #[test]
    fn panning_never_leaves_the_floor() {
        let mut orbit = ORBIT;
        orbit.rotate(Vec2::new(300.0, 100.0));
        orbit.pan_along_floor(Vec2::new(50.0, -80.0));

        assert!(orbit.target.length() > 0.0);
        assert!(orbit.target.y.abs() < f32::EPSILON);
    }

    #[test]
    fn scrolling_up_zooms_in_until_the_limit() {
        let mut orbit = ORBIT;
        orbit.zoom(1.0);
        assert!(orbit.distance < ORBIT.distance);

        orbit.zoom(1000.0);
        assert!((orbit.distance - MIN_DISTANCE).abs() < f32::EPSILON);
    }
}
