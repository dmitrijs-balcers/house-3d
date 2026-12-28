//! Orbit camera. Right-drag: orbit. Middle-drag or Shift + right-drag: pan. Scroll: zoom.

use bevy::{
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

const ORBIT_SPEED: f32 = 0.005; // radians per pixel
const PAN_SPEED: f32 = 0.001; // meters per pixel, per meter of distance
const ZOOM_SPEED: f32 = 0.1; // per wheel line
const PIXELS_PER_LINE: f32 = 100.0; // trackpads report pixels, not lines
const DISTANCE: (f32, f32) = (1.0, 100.0);
/// Stay above the floor and just short of straight down, where "up" is undefined.
const PITCH: (f32, f32) = (0.05, FRAC_PI_2 - 0.01);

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
        self.yaw -= pixels.x * ORBIT_SPEED;
        self.pitch = (self.pitch + pixels.y * ORBIT_SPEED).clamp(PITCH.0, PITCH.1);
    }

    /// Slide the target along the floor, so the scene follows the pointer.
    fn pan(&mut self, pixels: Vec2) {
        let floor_move = Vec3::new(-pixels.x, 0.0, -pixels.y) * PAN_SPEED * self.distance;
        self.target += Quat::from_rotation_y(self.yaw) * floor_move;
    }

    fn zoom(&mut self, lines: f32) {
        self.distance = (self.distance * (-lines * ZOOM_SPEED).exp()).clamp(DISTANCE.0, DISTANCE.1);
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
        // Keeps colors true. Bevy's default needs an extra lookup texture.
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
        orbit.pan(motion.delta);
    } else if dragging {
        orbit.rotate(motion.delta);
    }
    orbit.zoom(match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
    });
    *transform = orbit.transform();
}
