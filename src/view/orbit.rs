use crate::view::camera::View;
use bevy::{camera::ScalingMode, prelude::*};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

const ORBIT_RADIANS_PER_PIXEL: f32 = 0.005;
const PAN_METERS_PER_PIXEL_AT_ONE_METER: f32 = 0.001;
const ZOOM_PER_LINE: f32 = 0.1;
const MIN_DISTANCE: f32 = 1.0;
pub(super) const MAX_DISTANCE: f32 = 100.0;
// why: from here on the plan would show less than the whole house, or the house too small to read
const LOST_HOUSE_METERS: f32 = 20.0;
const LOST_HOUSE_DISTANCE: f32 = 50.0;
const MIN_PITCH_ABOVE_FLOOR: f32 = 0.05;
// why: looking straight down leaves the camera's "up" direction undefined
const MAX_PITCH: f32 = FRAC_PI_2 - 0.01;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Orbit {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Orbit {
    pub(super) const START: Self = Self {
        target: Vec3::ZERO,
        yaw: FRAC_PI_4,
        pitch: 0.6,
        distance: 27.0,
    };
    // why: from above the tallest trees, which hide the house from anywhere lower
    pub(super) const LAND_START: Self = Self {
        pitch: 1.0,
        distance: 75.0,
        ..Self::START
    };

    // why: a number that is not finite would stay in the camera and leave the picture empty for good
    fn change_to(&mut self, changed: Self) {
        let numbers = [changed.yaw, changed.pitch, changed.distance];
        if changed.target.is_finite() && numbers.into_iter().all(f32::is_finite) {
            *self = changed;
        }
    }

    pub(super) fn rotate(&mut self, pixels: Vec2) {
        if pixels.is_finite() {
            self.change_to(Self {
                yaw: self.yaw - pixels.x * ORBIT_RADIANS_PER_PIXEL,
                pitch: (self.pitch + pixels.y * ORBIT_RADIANS_PER_PIXEL)
                    .clamp(MIN_PITCH_ABOVE_FLOOR, MAX_PITCH),
                ..*self
            });
        }
    }

    pub(super) fn pan_along_floor(&mut self, pixels: Vec2, view: View) {
        let screen_yaw = match view {
            View::Orbit => self.yaw,
            View::Plan => 0.0,
        };
        let floor_move = Vec3::new(-pixels.x, 0.0, -pixels.y)
            * PAN_METERS_PER_PIXEL_AT_ONE_METER
            * self.distance;
        self.change_to(Self {
            target: self.target + Quat::from_rotation_y(screen_yaw) * floor_move,
            ..*self
        });
    }

    pub(super) fn zoom(&mut self, lines: f32, farthest: f32) {
        if lines.is_finite() {
            self.change_to(Self {
                distance: (self.distance * (-lines * ZOOM_PER_LINE).exp())
                    .max(MIN_DISTANCE)
                    .min(farthest),
                ..*self
            });
        }
    }

    // why: the movement may turn only around the upright axis
    pub(crate) fn carry(&mut self, movement: Isometry3d) {
        let (turned, _, _) = movement.rotation.to_euler(EulerRot::YXZ);
        self.change_to(Self {
            target: movement * self.target,
            yaw: self.yaw + turned,
            ..*self
        });
    }

    pub(crate) fn face(&mut self, heading: Vec3) {
        if heading.is_finite() {
            self.yaw = (-heading.x).atan2(-heading.z);
        }
    }

    pub(super) fn has_lost_house(&self) -> bool {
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

    pub(super) fn projection(&self, view: View) -> Projection {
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

    #[test]
    fn input_that_is_not_finite_changes_nothing() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut orbit = ORBIT;
            orbit.rotate(Vec2::new(bad, 1.0));
            orbit.rotate(Vec2::new(1.0, bad));
            orbit.pan_along_floor(Vec2::new(1.0, bad), View::Orbit);
            orbit.zoom(bad, MAX_DISTANCE);
            orbit.carry(Isometry3d::from_translation(Vec3::new(bad, 0.0, 0.0)));
            orbit.face(Vec3::new(bad, 0.0, 1.0));
            orbit.face(Vec3::new(1.0, 0.0, bad));
            assert_eq!(orbit, ORBIT, "{bad}");
        }
    }
}
