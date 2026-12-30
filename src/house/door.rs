use crate::house::opening::{Hinge, Side};
use bevy::{input::common_conditions::input_just_pressed, prelude::*, window::RequestRedraw};
use std::{f32::consts::FRAC_PI_2, time::Duration};

const DOORS_KEY: KeyCode = KeyCode::KeyO;
const SWING_SECONDS: f32 = 0.8;

#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) enum Doors {
    #[default]
    Closed,
    Open,
}

impl Doors {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Closed => Self::Open,
            Self::Open => Self::Closed,
        }
    }
}

// why: 0 is closed and 1 is open, kept outside the doors so that a reloaded house does not reset them
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Openness(f32);

impl Openness {
    fn moved_towards(self, doors: Doors, elapsed: Duration) -> Self {
        let step = elapsed.as_secs_f32() / SWING_SECONDS;
        let moved = match doors {
            Doors::Closed => self.0 - step,
            Doors::Open => self.0 + step,
        };
        Self(moved.clamp(0.0, 1.0))
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) struct DoorHinge {
    closed: Transform,
    open_radians: f32,
}

impl DoorHinge {
    pub(crate) fn new(wall: Transform, pivot: Vec3, hinge: Hinge, opens: Side) -> Self {
        Self {
            closed: wall * Transform::from_translation(pivot),
            open_radians: -hinge.towards_latch() * opens.sign() * FRAC_PI_2,
        }
    }

    pub(crate) fn transform(&self, openness: Openness) -> Transform {
        let turn = self.open_radians * openness.0.smoothstep(0.0, 1.0);
        self.closed * Transform::from_rotation(Quat::from_rotation_y(turn))
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Doors>()
        .init_resource::<Openness>()
        .add_systems(
            Update,
            (
                toggle_doors.run_if(input_just_pressed(DOORS_KEY)),
                swing_doors,
            )
                .chain(),
        );
}

fn toggle_doors(mut doors: ResMut<Doors>) {
    *doors = doors.toggled();
}

fn swing_doors(
    time: Res<Time>,
    doors: Res<Doors>,
    mut openness: ResMut<Openness>,
    mut leaves: Query<(&DoorHinge, &mut Transform)>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // why: the app sleeps between inputs, so the first frame's elapsed time would skip part of the swing
    if doors.is_changed() {
        redraw.write(RequestRedraw);
        return;
    }
    let moved = openness.moved_towards(*doors, time.delta());
    if !openness.set_if_neq(moved) {
        return;
    }
    for (hinge, mut transform) in &mut leaves {
        *transform = hinge.transform(moved);
    }
    redraw.write(RequestRedraw);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaf_turns_from_the_wall_to_the_side_it_opens_to() {
        for (hinge, opens) in [
            (Hinge::Start, Side::Left),
            (Hinge::Start, Side::Right),
            (Hinge::End, Side::Left),
            (Hinge::End, Side::Right),
        ] {
            let pivot = Vec3::new(1.0, 0.0, 0.1);
            let door = DoorHinge::new(Transform::IDENTITY, pivot, hinge, opens);
            let latch = Vec3::X * hinge.towards_latch();
            for (openness, expected) in [(0.0, latch), (1.0, Vec3::Z * opens.sign())] {
                let turned = door.transform(Openness(openness)) * latch - pivot;
                assert!(turned.abs_diff_eq(expected, 1e-5), "{turned}");
            }
        }
    }

    #[test]
    fn doors_stop_when_fully_open_or_closed() {
        let half = Duration::from_secs_f32(SWING_SECONDS / 2.0);
        let start = Openness::default();
        let halfway = start.moved_towards(Doors::Open, half);
        assert!((halfway.0 - 0.5).abs() < 1e-5);
        assert_eq!(halfway.moved_towards(Doors::Open, 3 * half), Openness(1.0));
        assert_eq!(halfway.moved_towards(Doors::Closed, 3 * half), start);
    }
}
