use crate::view::camera::View;
use bevy::{camera::ScalingMode, prelude::*};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

const ORBIT_RADIANS_PER_PIXEL: f32 = 0.005;
const ZOOM_PER_LINE: f32 = 0.1;
const LEAST_ZOOM_METERS_PER_LINE: f32 = 0.2;
const MOST_METERS_PAST_SURFACE: f32 = 0.5;
const MIN_DISTANCE: f32 = 1.0;
pub(super) const MAX_DISTANCE: f32 = 100.0;
pub(super) const MAX_LAND_DISTANCE: f32 = 400.0;
const FOCUS_DISTANCE: f32 = 6.0;
const MIN_HEIGHT_METERS: f32 = 0.1;
const ON_FLOOR_METERS: f32 = 0.001;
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

// why: how far a place on the screen lies to the right and above its middle, in meters at a depth of one meter
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Sight(Vec2);

impl Sight {
    pub(super) fn at(place: Vec2, screen: Vec2) -> Option<Self> {
        let middle = screen / 2.0;
        let sight =
            (place - middle) * Vec2::new(1.0, -1.0) * (half_height_at_one_meter() / middle.y);
        sight.is_finite().then_some(Self(sight))
    }

    fn at_depth(self, depth: f32) -> Vec3 {
        (self.0 * depth).extend(-depth)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Beyond {
    Open,
    Ground { depth: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Anchor {
    point: Vec3,
    depth: f32,
    sight: Sight,
    beyond: Beyond,
}

impl Anchor {
    pub(super) fn point(self) -> Vec3 {
        self.point
    }

    // why: a zoom goes on through the house, but below the ground there is nothing to see
    pub(super) fn above_ground(self, depth: f32) -> Self {
        Self {
            beyond: Beyond::Ground { depth },
            ..self
        }
    }
}

fn half_height_at_one_meter() -> f32 {
    (PerspectiveProjection::default().fov / 2.0).tan()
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
    fn change_to(&mut self, mut changed: Self, highest: f32) {
        let height = changed.eye().y;
        changed.target.y += height.max(MIN_HEIGHT_METERS).min(highest) - height;
        let numbers = [changed.yaw, changed.pitch, changed.distance];
        if changed.target.is_finite() && numbers.into_iter().all(f32::is_finite) {
            *self = changed;
        }
    }

    fn eye(&self) -> Vec3 {
        self.transform(View::Orbit).translation
    }

    // why: the camera stays where it is, and only what it turns around and zooms to becomes nearer or farther
    fn aimed_at_depth(self, depth: f32) -> Self {
        let distance = depth.max(MIN_DISTANCE);
        let forward = self.rotation(View::Orbit) * Vec3::NEG_Z;
        Self {
            target: self.eye() + forward * distance,
            distance,
            ..self
        }
    }

    // why: what was grabbed last may lie anywhere, and the floor far behind the wall that fills the picture
    pub(super) fn aim_at_middle(&mut self, seen: Option<Vec3>, farthest: f32) {
        let eye = self.eye();
        let forward = self.rotation(View::Orbit) * Vec3::NEG_Z;
        let floor_depth = (eye.y / self.pitch.sin()).min(farthest);
        let on_floor = if self.target.y.abs() > ON_FLOOR_METERS {
            self.aimed_at_depth(floor_depth)
        } else {
            *self
        };
        let seen_depth = seen
            .map(|seen| (seen - eye).dot(forward))
            .filter(|depth| *depth > 0.0)
            .unwrap_or(self.distance)
            .min(floor_depth);
        let at_seen = self.aimed_at_depth(seen_depth);
        let between = at_seen.target.xz().distance(on_floor.target.xz());
        let does_plan_show_both = between < on_floor.visible_height_at_target() / 2.0;
        let aimed = if does_plan_show_both {
            on_floor
        } else {
            at_seen
        };
        self.change_to(aimed, farthest);
    }

    pub(super) fn depth_of(&self, point: Vec3) -> f32 {
        (point - self.eye()).dot(self.rotation(View::Orbit) * Vec3::NEG_Z)
    }

    // why: only the depth of the hit counts, so that an old one cannot make the picture jump
    pub(super) fn anchor(
        &self,
        sight: Sight,
        hit: Option<Vec3>,
        view: View,
        farthest: f32,
    ) -> Anchor {
        let rotation = self.rotation(view);
        let eye = self.target + rotation * Vec3::Z * self.distance;
        let depth = match view {
            View::Orbit => {
                let depth_of_hit = hit.map(|hit| (hit - eye).dot(rotation * Vec3::NEG_Z));
                let drop_per_meter = -(rotation * sight.at_depth(1.0)).y;
                depth_of_hit
                    .filter(|depth| *depth > 0.0)
                    .or((drop_per_meter > 0.0).then_some(eye.y / drop_per_meter))
                    .unwrap_or(self.distance)
                    .min(farthest)
            }
            // why: without perspective every depth looks the same, and the distance only sets the scale
            View::Plan | View::Wall { .. } => self.distance,
        };
        Anchor {
            point: eye + rotation * sight.at_depth(depth),
            depth,
            sight,
            beyond: Beyond::Open,
        }
    }

    fn aimed_at(self, anchor: Anchor, view: View) -> Self {
        match view {
            View::Orbit => self.aimed_at_depth(anchor.depth),
            View::Plan | View::Wall { .. } => self,
        }
    }

    fn holding(self, anchor: Anchor, view: View) -> Self {
        let from_target = anchor.sight.at_depth(anchor.depth) + Vec3::Z * self.distance;
        let target = anchor.point - self.rotation(view) * from_target;
        Self {
            target: match view {
                View::Orbit => target,
                View::Plan | View::Wall { .. } => target.with_y(self.target.y),
            },
            ..self
        }
    }

    // why: at the floor and at the greatest height the camera goes on without the anchor, or a drag would get stuck
    pub(super) fn turn(&mut self, pixels: Vec2, anchor: Anchor, to: Sight, farthest: f32) {
        if pixels.is_finite() {
            let turned = Self {
                yaw: self.yaw - pixels.x * ORBIT_RADIANS_PER_PIXEL,
                pitch: (self.pitch + pixels.y * ORBIT_RADIANS_PER_PIXEL)
                    .clamp(MIN_PITCH_ABOVE_FLOOR, MAX_PITCH),
                ..self.aimed_at(anchor, View::Orbit)
            };
            let moved = Anchor {
                sight: to,
                ..anchor
            };
            self.change_to(turned.holding(moved, View::Orbit), farthest);
        }
    }

    pub(super) fn pan(&mut self, anchor: Anchor, to: Sight, view: View, farthest: f32) {
        let moved = Anchor {
            sight: to,
            ..anchor
        };
        let panned = self.aimed_at(anchor, view).holding(moved, view);
        self.change_to(panned, farthest);
    }

    pub(super) fn zoom(&mut self, lines: f32, anchor: Anchor, view: View, farthest: f32) {
        if lines.is_finite() {
            let zoomed = match view {
                View::Orbit => self.moved_along(lines, anchor, farthest),
                View::Plan | View::Wall { .. } => self.rescaled(lines, anchor, farthest),
            };
            self.change_to(zoomed, farthest);
        }
    }

    fn rescaled(self, lines: f32, anchor: Anchor, farthest: f32) -> Self {
        let distance = (self.distance * (-lines * ZOOM_PER_LINE).exp())
            .max(MIN_DISTANCE)
            .min(farthest);
        let nearer = Anchor {
            depth: distance,
            ..anchor
        };
        Self { distance, ..self }.holding(nearer, View::Plan)
    }

    // why: a share of the depth alone would only ever come closer to a wall, and never get into the room behind it
    fn moved_along(self, lines: f32, anchor: Anchor, farthest: f32) -> Self {
        let share_of_depth = -anchor.depth * (-lines * ZOOM_PER_LINE).exp_m1();
        let least = (lines * LEAST_ZOOM_METERS_PER_LINE)
            .clamp(-MOST_METERS_PAST_SURFACE, MOST_METERS_PAST_SURFACE);
        let wanted = if lines > 0.0 {
            share_of_depth.max(least)
        } else {
            share_of_depth.min(least)
        };
        let most = match anchor.beyond {
            Beyond::Open => f32::INFINITY,
            Beyond::Ground { depth } => (depth - MIN_DISTANCE).max(0.0),
        };
        let eye = self.eye();
        let way_per_meter = self.rotation(View::Orbit) * anchor.sight.at_depth(1.0);
        let travel = travel_within_heights(
            wanted.max(anchor.depth - farthest).min(most),
            eye.y,
            way_per_meter.y,
            farthest,
        );
        Self {
            target: self.target + way_per_meter * travel,
            ..self
        }
        .aimed_at_depth(anchor.depth - travel)
    }

    pub(super) fn middle_ray(&self) -> Ray3d {
        let transform = self.transform(View::Orbit);
        Ray3d::new(transform.translation, transform.forward())
    }

    pub(super) fn focused_on(&self, anchor: Anchor, farthest: f32) -> Self {
        let mut focused = *self;
        let nearer = Self {
            target: anchor.point,
            distance: anchor.depth.clamp(MIN_DISTANCE, FOCUS_DISTANCE),
            ..*self
        };
        focused.change_to(nearer, farthest);
        focused
    }

    // why: each edge of the area and the outermost point on it give a line, and the camera stands where these lines meet
    pub(crate) fn fitted(
        &self,
        points: &[Vec3],
        area: Rect,
        screen: Vec2,
        view: View,
    ) -> Option<Self> {
        let Sight(lowest) = Sight::at(Vec2::new(area.min.x, area.max.y), screen)?;
        let Sight(highest) = Sight::at(Vec2::new(area.max.x, area.min.y), screen)?;
        let rotation = self.rotation(view);
        let seen = || {
            points.iter().map(|&point| {
                let seen = rotation.inverse() * point;
                match view {
                    View::Orbit => seen,
                    // why: without perspective the height of a point does not change where it is shown
                    View::Plan | View::Wall { .. } => seen.with_z(0.0),
                }
            })
        };
        let most = seen()
            .map(|point| point.truncate() + highest * point.z)
            .reduce(Vec2::max)?;
        let least = seen()
            .map(|point| point.truncate() + lowest * point.z)
            .reduce(Vec2::min)?;
        let nearest = seen().map(|point| point.z).reduce(f32::max)?;
        let farthest = seen().map(|point| point.z).reduce(f32::min)?;
        let eye_depth = ((most - least) / (highest - lowest)).max_element();
        let eye = (most - highest * eye_depth + least - lowest * eye_depth) / 2.0;
        let depth = f32::midpoint(nearest, farthest);
        let mut fitted = *self;
        let wanted = Self {
            target: rotation * eye.extend(depth),
            distance: (eye_depth - depth).clamp(MIN_DISTANCE, MAX_DISTANCE),
            ..*self
        };
        fitted.change_to(wanted, MAX_DISTANCE);
        Some(fitted)
    }

    // why: the way to a goal far from the old target would otherwise lead past it, and lose it from the picture
    pub(super) fn aimed_for(self, goal: &Self, view: View) -> Self {
        let forward = self.rotation(View::Orbit) * Vec3::NEG_Z;
        let depth = (goal.target - self.eye()).dot(forward);
        if view == View::Orbit && depth > MIN_DISTANCE {
            self.aimed_at_depth(depth.min(MAX_LAND_DISTANCE))
        } else {
            self
        }
    }

    pub(super) fn part_of_way(&self, goal: &Self, share: f32) -> Self {
        let shorter_turn = (goal.yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        let mut between = *self;
        let wanted = Self {
            target: self.target.lerp(goal.target, share),
            yaw: self.yaw + shorter_turn * share,
            pitch: self.pitch.lerp(goal.pitch, share),
            distance: self.distance.lerp(goal.distance, share),
        };
        between.change_to(wanted, MAX_LAND_DISTANCE);
        between
    }

    // why: the movement may turn only around the upright axis
    pub(crate) fn carry(&mut self, movement: Isometry3d) {
        let (turned, _, _) = movement.rotation.to_euler(EulerRot::YXZ);
        let carried = Self {
            target: movement * self.target,
            yaw: self.yaw + turned,
            ..*self
        };
        self.change_to(carried, MAX_LAND_DISTANCE);
    }

    pub(crate) fn face(&mut self, heading: Vec3) {
        if heading.is_finite() {
            self.yaw = (-heading.x).atan2(-heading.z);
        }
    }

    pub(super) fn has_lost_house(&self) -> bool {
        self.target.length() > LOST_HOUSE_METERS || self.distance > LOST_HOUSE_DISTANCE
    }

    fn rotation(&self, view: View) -> Quat {
        match view {
            View::Orbit => Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0),
            View::Plan | View::Wall { .. } => Quat::from_rotation_x(-FRAC_PI_2),
        }
    }

    pub(crate) fn transform(&self, view: View) -> Transform {
        let rotation = self.rotation(view);
        let (target, distance) = match view {
            View::Orbit => (self.target, self.distance),
            // why: without perspective the height changes nothing, but a low camera would cut off walls
            View::Plan | View::Wall { .. } => (self.target.with_y(0.0), MAX_DISTANCE),
        };
        Transform::from_translation(target + rotation * Vec3::Z * distance).with_rotation(rotation)
    }

    pub(super) fn projection(&self, view: View) -> Projection {
        match view {
            View::Orbit => PerspectiveProjection::default().into(),
            View::Plan | View::Wall { .. } => OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: self.visible_height_at_target(),
                },
                ..OrthographicProjection::default_3d()
            }
            .into(),
        }
    }

    fn visible_height_at_target(&self) -> f32 {
        2.0 * self.distance * half_height_at_one_meter()
    }
}

// why: on the way out the lowest height only lifts the camera, or nobody could leave a room from its floor
fn travel_within_heights(wanted: f32, height: f32, rise_per_meter: f32, highest: f32) -> f32 {
    let rise = wanted * rise_per_meter;
    let share = if rise > 0.0 {
        (highest - height) / rise
    } else if rise < 0.0 && wanted > 0.0 {
        (MIN_HEIGHT_METERS - height) / rise
    } else {
        1.0
    };
    wanted * share.clamp(0.0, 1.0)
}

#[cfg(test)]
impl Orbit {
    pub(super) fn lower_to_horizon(&mut self) {
        self.pitch = 0.2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::opening::Side;

    const SCREEN: Vec2 = Vec2::new(1280.0, 500.0);
    const WALL: View = View::Wall {
        wall: 0,
        side: Side::Left,
    };
    const VIEWS: [View; 3] = [View::Orbit, View::Plan, WALL];
    const MOST_PIXELS_APART: f32 = 0.5;
    const ORBIT: Orbit = Orbit {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.6,
        distance: 14.0,
    };

    fn sight(place: Vec2) -> Sight {
        Sight::at(place, SCREEN).unwrap()
    }

    // why: asks Bevy itself, so that a mistake in the math of the sights cannot hide
    fn shown_at(orbit: &Orbit, view: View, point: Vec3) -> Vec2 {
        let mut projection = orbit.projection(view);
        projection.update(SCREEN.x, SCREEN.y);
        let from_world = orbit.transform(view).to_matrix().inverse();
        let on_screen = (projection.get_clip_from_view() * from_world).project_point3(point);
        (on_screen.truncate() * Vec2::new(1.0, -1.0) + 1.0) / 2.0 * SCREEN
    }

    fn expect_shown_at(orbit: &Orbit, view: View, point: Vec3, place: Vec2, case: &str) {
        let shown = shown_at(orbit, view, point);
        assert!(
            shown.distance(place) < MOST_PIXELS_APART,
            "{case} in {view:?}: {shown} instead of {place}"
        );
    }

    fn turned() -> Orbit {
        Orbit {
            target: Vec3::new(2.0, 1.0, -3.0),
            yaw: 1.1,
            ..ORBIT
        }
    }

    fn turn_freely(orbit: &mut Orbit, pixels: Vec2) {
        let middle = sight(SCREEN / 2.0);
        let anchor = orbit.anchor(middle, Some(orbit.target), View::Orbit, MAX_DISTANCE);
        orbit.turn(pixels, anchor, middle, MAX_DISTANCE);
    }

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
    fn the_anchor_stays_under_the_cursor() {
        let points = [
            Vec3::new(3.0, 2.4, -1.0),
            Vec3::new(-2.0, -0.3, -4.0),
            Vec3::new(4.0, 0.0, 1.0),
        ];
        let way = Vec2::new(-70.0, 45.0);
        for view in VIEWS {
            for point in points {
                let start = turned();
                let place = shown_at(&start, view, point);
                let anchor = start.anchor(sight(place), Some(point), view, MAX_DISTANCE);

                let mut panned = start;
                panned.pan(anchor, sight(place + way), view, MAX_DISTANCE);
                expect_shown_at(&panned, view, point, place + way, "pan");

                for lines in [-7.0, -0.5, 0.5, 9.0] {
                    let mut zoomed = start;
                    zoomed.zoom(lines, anchor, view, MAX_DISTANCE);
                    assert_eq!(zoomed.distance < anchor.depth, lines > 0.0, "{lines}");
                    expect_shown_at(&zoomed, view, point, place, "zoom");
                }
                if view == View::Orbit {
                    let mut turned = start;
                    turned.turn(way, anchor, sight(place + way), MAX_DISTANCE);
                    assert!((turned.yaw - start.yaw).abs() > 0.1);
                    expect_shown_at(&turned, view, point, place + way, "turn");
                }
            }
        }
    }

    #[test]
    fn the_anchor_stays_under_the_cursor_at_the_limits_of_distance_and_pitch() {
        let start = turned();
        let point = Vec3::new(3.0, 2.4, -1.0);
        for (view, lines) in [
            (View::Orbit, -1000.0),
            (View::Plan, -1000.0),
            (View::Plan, 1000.0),
            (WALL, -1000.0),
            (WALL, 1000.0),
        ] {
            let place = shown_at(&start, view, point);
            let mut orbit = start;
            for _ in 0..3 {
                let anchor = orbit.anchor(sight(place), Some(point), view, MAX_DISTANCE);
                orbit.zoom(lines, anchor, view, MAX_DISTANCE);
            }
            assert!((MIN_DISTANCE..=MAX_DISTANCE).contains(&orbit.distance));
            expect_shown_at(&orbit, view, point, place, "limit of distance");
        }
        let place = shown_at(&start, View::Orbit, point);
        let anchor = start.anchor(sight(place), Some(point), View::Orbit, MAX_DISTANCE);
        let mut orbit = start;
        orbit.turn(Vec2::Y * 1e6, anchor, sight(place), MAX_DISTANCE);
        assert!((orbit.pitch - MAX_PITCH).abs() < f32::EPSILON);
        expect_shown_at(&orbit, View::Orbit, point, place, "limit of pitch");
    }

    #[test]
    fn without_a_hit_the_anchor_lies_on_the_floor_or_as_deep_as_the_target() {
        let orbit = turned();
        let below = SCREEN * Vec2::new(0.3, 0.9);
        let anchor = orbit.anchor(sight(below), None, View::Orbit, MAX_DISTANCE);
        assert!(anchor.point.y.abs() < 1e-4);
        expect_shown_at(&orbit, View::Orbit, anchor.point, below, "floor");

        let level = Orbit {
            pitch: MIN_PITCH_ABOVE_FLOOR,
            ..orbit
        };
        let sky = SCREEN * Vec2::new(0.3, 0.1);
        let behind = level.eye() * 2.0 - level.target;
        for hit in [None, Some(behind)] {
            let anchor = level.anchor(sight(sky), hit, View::Orbit, MAX_DISTANCE);
            assert!((anchor.depth - level.distance).abs() < f32::EPSILON);
            expect_shown_at(&level, View::Orbit, anchor.point, sky, "sky");
        }
    }

    #[test]
    fn a_screen_without_a_size_has_no_sights() {
        assert_eq!(Sight::at(Vec2::ZERO, Vec2::ZERO), None);
        assert_eq!(Sight::at(Vec2::NAN, SCREEN), None);
    }

    #[test]
    fn a_target_at_another_depth_leaves_the_camera_where_it_is() {
        let before = turned().transform(View::Orbit);
        for depth in [0.2, 1.0, 5.0, 90.0] {
            let aimed = turned().aimed_at_depth(depth);
            let after = aimed.transform(View::Orbit);
            assert!(after.translation.abs_diff_eq(before.translation, 1e-4));
            assert_eq!(after.rotation, before.rotation);
            assert!((aimed.distance - depth.max(MIN_DISTANCE)).abs() < f32::EPSILON);
        }
        let mut aimed = turned();
        aimed.aim_at_middle(None, MAX_DISTANCE);
        let after = aimed.transform(View::Orbit);
        assert!(after.translation.abs_diff_eq(before.translation, 1e-4));
        assert!(aimed.target.y.abs() < 1e-4);
    }

    #[test]
    fn the_camera_aims_at_the_floor_unless_that_lies_far_behind_what_the_picture_shows() {
        let looking = |height: f32, pitch: f32, distance: f32| {
            let level = Orbit {
                pitch,
                distance,
                ..ORBIT
            };
            let target = level.target.with_y(height - level.eye().y);
            Orbit { target, ..level }
        };
        for (orbit, seen_depth, expected) in [
            // why: a wall 9 m away in a room, whose floor the picture would meet only after 16 m
            (looking(1.6, 0.1, 3.0), Some(9.0), 9.0),
            (looking(3.6, 0.2, 6.0), Some(6.0), 6.0),
            (looking(3.0, 0.05, 12.0), None, 12.0),
            (looking(3.0, 0.05, 100.0), Some(12.0), 12.0),
            // why: the plan of the whole house must not center on its roof or on lawn that was grabbed in front
            (looking(15.2, 0.6, 10.0), Some(21.0), 26.9),
            (looking(15.2, 0.6, 80.0), None, 26.9),
        ] {
            let seen = seen_depth.map(|depth| orbit.middle_ray().get_point(depth));
            let mut aimed = orbit;
            aimed.aim_at_middle(seen, MAX_DISTANCE);
            assert!(
                (aimed.distance - expected).abs() < 0.1,
                "{aimed:?} instead of {expected}"
            );
            assert!(aimed.eye().abs_diff_eq(orbit.eye(), 1e-3));
        }
        let mut start = Orbit::START;
        start.aim_at_middle(Some(start.middle_ray().get_point(21.0)), MAX_DISTANCE);
        assert_eq!(start, Orbit::START);
    }

    fn scrolled(orbit: Orbit, lines: f32, place: Vec2, hit: Option<Vec3>) -> Orbit {
        let mut zoomed = orbit;
        let anchor = orbit.anchor(sight(place), hit, View::Orbit, MAX_DISTANCE);
        zoomed.zoom(lines, anchor, View::Orbit, MAX_DISTANCE);
        zoomed
    }

    fn standing(height: f32, pitch: f32) -> Orbit {
        let level = Orbit { pitch, ..ORBIT };
        Orbit {
            target: level.target.with_y(height - level.eye().y),
            ..level
        }
    }

    #[test]
    fn scrolling_in_passes_the_surface_under_the_cursor() {
        const MOST_LINES: usize = 35;
        for place in [SCREEN / 2.0, Vec2::new(300.0, 200.0)] {
            let start = turned();
            let on_wall = start.anchor(sight(place), None, View::Orbit, MAX_DISTANCE);
            let point = start.eye().lerp(on_wall.point, 0.8);
            let mut orbit = start;
            let mut lines = 0;
            while orbit.depth_of(point) > 0.0 {
                assert!(lines < MOST_LINES, "still {orbit:?} at {point}");
                expect_shown_at(&orbit, View::Orbit, point, place, "before the surface");
                orbit = scrolled(orbit, 1.0, place, Some(point));
                lines += 1;
            }
            assert!(orbit.depth_of(point) > -MOST_METERS_PAST_SURFACE);
        }
    }

    #[test]
    fn one_step_ends_at_most_half_a_meter_past_the_surface() {
        let start = standing(50.0, 0.1);
        for depth in [0.1, 0.5, 1.0, 3.0, 20.0, 90.0] {
            let point = start.middle_ray().get_point(depth);
            for lines in [0.5, 1.0, 10.0, 1000.0] {
                let after = scrolled(start, lines, SCREEN / 2.0, Some(point));
                let left = after.depth_of(point);
                assert!(left > -MOST_METERS_PAST_SURFACE - 1e-3, "{depth} {lines}");
                assert!(left < depth, "{depth} {lines}: {left}");
            }
        }
    }

    #[test]
    fn the_line_under_the_cursor_stays_after_the_surface() {
        let place = Vec2::new(900.0, 150.0);
        let start = standing(5.0, 0.3);
        let along =
            |depth| start.eye() + start.rotation(View::Orbit) * sight(place).at_depth(depth);
        let (wall, next_wall) = (along(1.5), along(9.0));
        let mut orbit = start;
        for _ in 0..10 {
            let hit = if orbit.depth_of(wall) > 0.0 {
                wall
            } else {
                next_wall
            };
            orbit = scrolled(orbit, 1.0, place, Some(hit));
            expect_shown_at(&orbit, View::Orbit, next_wall, place, "behind the wall");
        }
        assert!(orbit.depth_of(wall) < 0.0);
    }

    #[test]
    fn a_far_zoom_scales_the_depth_by_the_same_share_everywhere() {
        let start = standing(20.0, 0.3);
        for depth in [2.5, 14.0, 60.0] {
            let point = start.middle_ray().get_point(depth);
            for lines in [-4.0_f32, -1.0, 1.0, 3.0] {
                let after = scrolled(start, lines, SCREEN / 2.0, Some(point));
                let expected = depth * (-lines * ZOOM_PER_LINE).exp();
                assert!(
                    (after.distance - expected).abs() < 1e-3 * depth,
                    "{depth} {lines}: {} instead of {expected}",
                    after.distance
                );
            }
        }
    }

    #[test]
    fn a_zoom_to_the_ground_of_a_land_stops_in_front_of_it() {
        let start = standing(20.0, 0.3);
        let point = start.middle_ray().get_point(9.0);
        let mut orbit = start;
        for lines in [1.0, 1000.0, 1.0, 5.0] {
            let middle = sight(SCREEN / 2.0);
            let anchor = orbit.anchor(middle, Some(point), View::Orbit, MAX_DISTANCE);
            let anchor = anchor.above_ground(orbit.depth_of(point));
            orbit.zoom(lines, anchor, View::Orbit, MAX_DISTANCE);
        }
        assert!((orbit.depth_of(point) - MIN_DISTANCE).abs() < 1e-3);
    }

    #[test]
    fn scrolling_out_leaves_a_room_from_the_lowest_height() {
        const METERS_TO_LEAVE: f32 = 5.0;
        let start = standing(MIN_HEIGHT_METERS, MIN_PITCH_ABOVE_FLOOR);
        for place in [
            SCREEN / 2.0,
            SCREEN * Vec2::new(0.5, 0.1),
            SCREEN * Vec2::new(0.5, 0.9),
        ] {
            let in_room = start.eye() + start.rotation(View::Orbit) * sight(place).at_depth(2.0);
            let mut orbit = start;
            for _ in 0..30 {
                orbit = scrolled(orbit, -1.0, place, Some(in_room));
            }
            let way = (orbit.eye() - start.eye()).xz().length();
            assert!(way > METERS_TO_LEAVE, "{place}: {way}");
            assert!(orbit.eye().y > MIN_HEIGHT_METERS - 1e-3);
        }
    }

    #[test]
    fn a_zoom_to_the_ground_stops_above_the_floor_and_keeps_the_anchor() {
        let start = Orbit {
            pitch: 0.2,
            ..ORBIT
        };
        let on_lawn = Vec3::new(1.0, -0.3, 2.0);
        let place = shown_at(&start, View::Orbit, on_lawn);
        let mut orbit = start;
        for _ in 0..60 {
            let anchor = orbit.anchor(sight(place), Some(on_lawn), View::Orbit, MAX_DISTANCE);
            orbit.zoom(1.0, anchor, View::Orbit, MAX_DISTANCE);
        }
        assert!((orbit.eye().y - MIN_HEIGHT_METERS).abs() < 1e-3);
        expect_shown_at(&orbit, View::Orbit, on_lawn, place, "zoom to the lawn");
    }

    #[test]
    fn a_drag_at_the_floor_goes_on_without_the_anchor() {
        let start = Orbit {
            pitch: 0.1,
            ..ORBIT
        };
        let high = Vec3::new(0.0, 5.0, 0.0);
        let place = shown_at(&start, View::Orbit, high);
        let anchor = start.anchor(sight(place), Some(high), View::Orbit, MAX_DISTANCE);
        let to = sight(place + Vec2::new(40.0, -200.0));

        let mut panned = start;
        panned.pan(anchor, to, View::Orbit, MAX_DISTANCE);
        assert!((panned.eye().y - MIN_HEIGHT_METERS).abs() < 1e-3);
        assert!(panned.eye().x < start.eye().x);

        let mut turned = start;
        turned.turn(Vec2::new(40.0, -200.0), anchor, to, MAX_DISTANCE);
        assert!((turned.eye().y - MIN_HEIGHT_METERS).abs() < 1e-3);
        assert!((turned.pitch - MIN_PITCH_ABOVE_FLOOR).abs() < f32::EPSILON);
        assert!(turned.yaw < start.yaw);
    }

    #[test]
    fn panning_follows_the_screen_and_lifts_the_target_off_the_floor() {
        let mut orbit = ORBIT;
        let middle = SCREEN / 2.0;
        let anchor = orbit.anchor(sight(middle), None, View::Orbit, MAX_DISTANCE);
        let lower = sight(middle + Vec2::Y * 50.0);
        orbit.pan(anchor, lower, View::Orbit, MAX_DISTANCE);
        assert!(orbit.target.y > 0.1);
    }

    #[test]
    fn long_random_sequences_stay_finite_and_within_the_limits() {
        let mut state = 1_u32;
        let mut between = |low: f32, high: f32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let share = f32::from(u16::try_from(state >> 16).unwrap()) / f32::from(u16::MAX);
            low.lerp(high, share)
        };
        for farthest in [MAX_DISTANCE, MAX_LAND_DISTANCE] {
            let mut orbit = ORBIT;
            for step in 0..20_000 {
                let mut place = || Vec2::new(between(-400.0, 1700.0), between(-300.0, 900.0));
                let (from, to) = (place(), place());
                let view = match between(0.0, 1.0) {
                    ..0.1 => View::Plan,
                    0.1..0.2 => WALL,
                    _ => View::Orbit,
                };
                let near_eye = Vec3::new(
                    between(-60.0, 60.0),
                    between(-60.0, 60.0),
                    between(-60.0, 60.0),
                );
                let hit = match between(0.0, 1.0) {
                    share if share < 0.3 => {
                        let close = Ray3d::new(orbit.eye(), orbit.middle_ray().direction);
                        Some(close.get_point(between(0.1, 1.0)))
                    }
                    share if share < 0.7 => Some(orbit.eye() + near_eye),
                    _ => None,
                };
                let anchor = orbit.anchor(sight(from), hit, view, farthest);
                match step % 3 {
                    0 => orbit.turn(to - from, anchor, sight(to), farthest),
                    1 => orbit.pan(anchor, sight(to), view, farthest),
                    _ => orbit.zoom(between(-8.0, 8.0), anchor, view, farthest),
                }
                let eye = orbit.eye();
                assert!(eye.is_finite() && orbit.yaw.is_finite(), "{orbit:?}");
                assert!(eye.y > MIN_HEIGHT_METERS - 1e-3, "{orbit:?}");
                assert!(eye.y < farthest + 1e-3, "{orbit:?}");
                assert!((MIN_PITCH_ABOVE_FLOOR..=MAX_PITCH).contains(&orbit.pitch));
                assert!(
                    orbit.distance > MIN_DISTANCE - 1e-3 && orbit.distance < farthest + 1e-3,
                    "{orbit:?}"
                );
            }
        }
    }

    #[test]
    fn a_focused_point_comes_to_the_middle_and_never_farther_away() {
        let point = Vec3::new(3.0, 2.4, -1.0);
        for view in VIEWS {
            let start = turned();
            let place = shown_at(&start, view, point);
            let anchor = start.anchor(sight(place), Some(point), view, MAX_DISTANCE);
            let focused = start.focused_on(anchor, MAX_DISTANCE);
            expect_shown_at(&focused, view, point, SCREEN / 2.0, "focus");
            assert!((focused.distance - FOCUS_DISTANCE).abs() < f32::EPSILON);

            let close = Orbit {
                distance: 2.0,
                ..start
            };
            let middle = sight(SCREEN / 2.0);
            let anchor = close.anchor(middle, Some(close.target), view, MAX_DISTANCE);
            let focused = close.focused_on(anchor, MAX_DISTANCE);
            assert!((focused.distance - close.distance).abs() < 1e-3);
        }
    }

    #[test]
    fn a_fitted_box_touches_two_opposite_edges_of_the_area_and_crosses_none() {
        let corners: Vec<_> = [-9.0, 7.0]
            .into_iter()
            .flat_map(|x| [0.0, 5.0].map(|y| (x, y)))
            .flat_map(|(x, y)| [-3.0, 4.0].map(|z| Vec3::new(x, y, z)))
            .collect();
        let areas = [
            Rect::from_corners(Vec2::splat(60.0), SCREEN - 60.0),
            Rect::from_corners(Vec2::splat(60.0), Vec2::new(300.0, 440.0)),
        ];
        for (view, area) in VIEWS
            .into_iter()
            .flat_map(|view| areas.map(|area| (view, area)))
        {
            for yaw in [0.0, 1.1, 4.0] {
                let start = Orbit { yaw, ..turned() };
                let fitted = start.fitted(&corners, area, SCREEN, view).unwrap();
                let shown = || {
                    corners
                        .iter()
                        .map(|&corner| shown_at(&fitted, view, corner))
                };
                let least = shown().reduce(Vec2::min).unwrap();
                let most = shown().reduce(Vec2::max).unwrap();
                let (before, after) = (least - area.min, area.max - most);
                let case = format!("{view:?} {area:?} {yaw}: {before} {after}");
                assert!(
                    before.min(after).min_element() > -MOST_PIXELS_APART,
                    "{case}"
                );
                assert!(
                    before.max(after).min_element() < MOST_PIXELS_APART,
                    "{case}"
                );
                assert_eq!((fitted.yaw, fitted.pitch), (start.yaw, start.pitch));
            }
        }
        let area = Rect::from_corners(Vec2::ZERO, SCREEN);
        assert_eq!(ORBIT.fitted(&[], area, SCREEN, View::Orbit), None);
        let empty = Rect::from_corners(Vec2::ONE, Vec2::ONE);
        let unchanged = ORBIT.fitted(&corners, empty, SCREEN, View::Orbit);
        assert_eq!(unchanged, Some(ORBIT));
    }

    #[test]
    fn the_way_to_a_goal_takes_the_shorter_turn_and_keeps_the_goal_in_the_picture() {
        let start = Orbit {
            yaw: 3.0,
            distance: 75.0,
            ..turned()
        };
        let goal = Orbit {
            target: Vec3::new(25.0, 1.5, 6.0),
            yaw: -3.0,
            distance: 6.0,
            ..start
        };
        let aimed = start.aimed_for(&goal, View::Orbit);
        assert!(aimed.eye().abs_diff_eq(start.eye(), 1e-3));
        let half = aimed.part_of_way(&goal, 0.5);
        assert!((half.yaw - PI).abs() < 1e-4, "{}", half.yaw);

        let straight = Orbit {
            yaw: start.yaw,
            ..goal
        };
        let mut before = f32::INFINITY;
        for step in 0..=10_u8 {
            let way = aimed.part_of_way(&straight, f32::from(step) / 10.0);
            let shown = shown_at(&way, View::Orbit, straight.target);
            let from_middle = shown.distance(SCREEN / 2.0);
            assert!(from_middle <= before + 1e-2, "{step}: {from_middle}");
            before = from_middle;
        }
    }

    #[test]
    fn plan_view_shows_x_to_the_right_and_plan_y_downwards() {
        let transform = turned().transform(View::Plan);

        assert!(transform.right().abs_diff_eq(Vec3::X, 1e-5));
        assert!(transform.up().abs_diff_eq(Vec3::NEG_Z, 1e-5));
        assert!(transform.forward().abs_diff_eq(Vec3::NEG_Y, 1e-5));
    }

    #[test]
    fn a_target_deep_below_the_floor_does_not_pull_the_plan_camera_into_the_house() {
        let orbit = Orbit {
            target: Vec3::new(3.0, -99.0, 4.0),
            ..ORBIT
        };
        let height = orbit.transform(View::Plan).translation.y;
        assert!((height - MAX_DISTANCE).abs() < 1e-3);
    }

    #[test]
    fn carried_camera_sees_the_moved_land_as_before() {
        let mut orbit = ORBIT;
        turn_freely(&mut orbit, Vec2::new(300.0, 100.0));
        let movement = Isometry3d::new(Vec3::new(7.0, -0.4, 3.0), Quat::from_rotation_y(0.7));
        let before = Transform::from_isometry(movement) * orbit.transform(View::Orbit);
        orbit.carry(movement);
        let after = orbit.transform(View::Orbit);

        assert!(after.translation.abs_diff_eq(before.translation, 1e-4));
        assert!(after.rotation.angle_between(before.rotation) < 1e-3);
    }

    #[test]
    fn leaving_plan_view_restores_the_orbit_camera() {
        let mut orbit = turned();
        let before = orbit.transform(View::Orbit);
        let middle = sight(SCREEN / 2.0);
        let anchor = orbit.anchor(middle, None, View::Plan, MAX_DISTANCE);
        orbit.pan(anchor, middle, View::Plan, MAX_DISTANCE);
        orbit.zoom(0.0, anchor, View::Plan, MAX_DISTANCE);

        let after = orbit.transform(View::Orbit.toggled().toggled());
        assert!(after.translation.abs_diff_eq(before.translation, 1e-4));
        assert_eq!(after.rotation, before.rotation);
    }

    #[test]
    fn input_that_is_not_finite_changes_nothing() {
        let middle = sight(SCREEN / 2.0);
        let anchor = ORBIT.anchor(middle, None, View::Orbit, MAX_DISTANCE);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut orbit = ORBIT;
            orbit.turn(Vec2::new(bad, 1.0), anchor, middle, MAX_DISTANCE);
            orbit.turn(Vec2::new(1.0, bad), anchor, middle, MAX_DISTANCE);
            let lost = Anchor {
                point: Vec3::new(bad, 0.0, 0.0),
                ..anchor
            };
            orbit.pan(lost, middle, View::Orbit, MAX_DISTANCE);
            orbit.zoom(bad, anchor, View::Orbit, MAX_DISTANCE);
            orbit.carry(Isometry3d::from_translation(Vec3::new(bad, 0.0, 0.0)));
            orbit.carry(Isometry3d::from_translation(Vec3::new(0.0, bad, 0.0)));
            orbit.face(Vec3::new(bad, 0.0, 1.0));
            orbit.face(Vec3::new(1.0, 0.0, bad));
            assert_eq!(orbit, ORBIT, "{bad}");
        }
    }
}
