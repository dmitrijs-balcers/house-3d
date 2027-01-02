use crate::view::{
    camera::{CameraSystems, View},
    gesture::Gesture,
    orbit::Orbit,
    press::{self, Press},
};
use bevy::{platform::time::Instant, prelude::*, time::TimeUpdateStrategy, window::RequestRedraw};
use std::time::Duration;

const FLIGHT_TIME: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy)]
struct Course {
    from: Orbit,
    goal: Orbit,
    // why: an orbit that is no longer the same was moved by something else, which the flight must not undo
    shown: Orbit,
    // why: known only from its first frame on, because the app may have slept until then
    started_at: Option<Instant>,
}

#[derive(Resource, Default)]
pub(crate) struct Flight(Option<Course>);

impl Flight {
    pub(crate) fn start(&mut self, from: &Orbit, goal: Orbit, view: View) {
        self.0 = Some(Course {
            from: from.aimed_for(&goal, view),
            goal,
            shown: *from,
            started_at: None,
        });
    }
}

impl Course {
    fn at(self, now: Instant) -> Option<Self> {
        let started_at = self.started_at.unwrap_or(now);
        let flown = now.saturating_duration_since(started_at);
        (flown < FLIGHT_TIME).then(|| {
            let share = flown.div_duration_f32(FLIGHT_TIME).smoothstep(0.0, 1.0);
            Self {
                shown: self.from.part_of_way(&self.goal, share),
                started_at: Some(started_at),
                ..self
            }
        })
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Flight>()
        .add_systems(Update, fly.in_set(CameraSystems::Fly));
}

fn fly(
    mut flight: ResMut<Flight>,
    mut gestures: MessageReader<Gesture>,
    press: Res<Press>,
    view: Res<View>,
    time: Res<Time<Real>>,
    strategy: Res<TimeUpdateStrategy>,
    mut orbit: Single<&mut Orbit>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let has_gesture = gestures.read().count() > 0;
    let Some(course) = flight.0.take() else {
        return;
    };
    let is_taken_over =
        has_gesture || press.is_dragging() || view.is_changed() || **orbit != course.shown;
    if is_taken_over {
        return;
    }
    if let Some(next) = press::now(&time, &strategy).and_then(|now| course.at(now)) {
        orbit.set_if_neq(next.shown);
        flight.0 = Some(next);
        redraw.write(RequestRedraw);
    } else {
        orbit.set_if_neq(course.goal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inspect::selection::ClickMode, view::camera};
    use bevy::{
        input::InputPlugin,
        picking::{backend::PointerHits, hover::HoverMap},
        time::TimeUpdateStrategy,
    };

    const FRAME: Duration = Duration::from_millis(16);
    const MOST_FRAMES: usize = 17;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, camera::plugin, plugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_message::<Gesture>()
            .add_message::<PointerHits>()
            .add_message::<RequestRedraw>()
            .init_resource::<Press>()
            .init_resource::<ClickMode>()
            .init_resource::<HoverMap>()
            .init_resource::<Assets<Mesh>>();
        app.update();
        app
    }

    fn orbit(app: &mut App) -> Mut<'_, Orbit> {
        let world = app.world_mut();
        world.query::<&mut Orbit>().single_mut(world).unwrap()
    }

    fn take_off(app: &mut App) -> Orbit {
        let start = *orbit(app);
        let mut goal = start;
        goal.carry(Isometry3d::new(
            Vec3::new(5.0, 2.0, -3.0),
            Quat::from_rotation_y(1.0),
        ));
        app.world_mut()
            .resource_mut::<Flight>()
            .start(&start, goal, View::Orbit);
        goal
    }

    fn take_redraws(app: &mut App) -> usize {
        let mut messages = app.world_mut().resource_mut::<Messages<RequestRedraw>>();
        messages.drain().count()
    }

    #[test]
    fn a_flight_asks_for_frames_until_it_ends_exactly_at_its_goal() {
        let mut app = app();
        let goal = take_off(&mut app);
        let mut frames = 0;
        loop {
            app.update();
            frames += 1;
            if take_redraws(&mut app) == 0 {
                break;
            }
            assert_ne!(*orbit(&mut app), goal);
            assert!(frames < MOST_FRAMES);
        }
        assert_eq!(*orbit(&mut app), goal);
        assert!(frames > 10, "{frames}");
        app.update();
        assert_eq!(*orbit(&mut app), goal);
        assert_eq!(take_redraws(&mut app), 0);
    }

    #[test]
    fn a_long_sleep_before_a_flight_does_not_skip_it() {
        let mut app = app();
        let goal = take_off(&mut app);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_mins(1)));
        app.update();
        assert_ne!(*orbit(&mut app), goal);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
        app.update();
        assert_ne!(*orbit(&mut app), goal);
    }

    #[test]
    fn a_flight_takes_as_long_on_a_slow_machine() {
        let mut app = app();
        let goal = take_off(&mut app);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        for _ in 0..3 {
            app.update();
            assert_ne!(*orbit(&mut app), goal);
        }
        app.update();
        assert_eq!(*orbit(&mut app), goal);
    }

    #[test]
    fn whatever_else_moves_the_camera_ends_a_flight_where_it_is() {
        let moves: [fn(&mut App); 4] = [
            |app| {
                app.world_mut().write_message(Gesture::Zoom(1.0));
            },
            |app| {
                app.insert_resource(View::Plan);
            },
            |app| {
                app.insert_resource(Press::held_drag());
            },
            |app| orbit(app).carry(Isometry3d::from_xyz(1.0, 0.0, 0.0)),
        ];
        for (number, move_camera) in moves.into_iter().enumerate() {
            let mut app = app();
            let goal = take_off(&mut app);
            app.update();
            app.update();
            move_camera(&mut app);
            app.update();
            let stopped = *orbit(&mut app);
            take_redraws(&mut app);
            for _ in 0..MOST_FRAMES {
                app.update();
            }
            assert_eq!(*orbit(&mut app), stopped, "{number}");
            assert_ne!(stopped, goal, "{number}");
            assert_eq!(take_redraws(&mut app), 0, "{number}");
        }
    }
}
