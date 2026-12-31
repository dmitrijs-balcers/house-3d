use crate::debug_info::DebugInfo;
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems, view::window::prepare_windows,
    },
};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use web_time::Instant;

const REMEMBERED: Duration = Duration::from_secs(1);

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct FrameTime {
    pub(super) app: Duration,
    pub(super) drawing: Duration,
    pub(super) waiting: Duration,
}

// why: an idle app draws nothing, so frames per second would count its sleep as slowness
#[derive(Resource, Default)]
pub(super) struct FrameTimes {
    frames: VecDeque<(Instant, FrameTime)>,
}

impl FrameTimes {
    fn add(&mut self, ended: Instant, time: FrameTime) {
        self.frames.push_back((ended, time));
        while let Some((first, _)) = self.frames.front()
            && ended.duration_since(*first) >= REMEMBERED
        {
            self.frames.pop_front();
        }
    }

    pub(super) fn in_last_second(&self) -> usize {
        self.frames.len()
    }

    pub(super) fn last(&self) -> FrameTime {
        self.frames
            .back()
            .map(|(_, time)| *time)
            .unwrap_or_default()
    }

    pub(super) fn longest(&self, part: impl Fn(FrameTime) -> Duration) -> Duration {
        let parts = self.frames.iter().map(|(_, time)| part(*time));
        parts.max().unwrap_or_default()
    }
}

#[derive(Resource)]
struct AppStarted(Instant);

#[derive(Resource)]
struct AppWork {
    ended: Instant,
    time: Duration,
}

// why: the render world cannot write to the main world
#[derive(Resource, Default, Clone)]
struct RenderTimes(Arc<RenderMicroseconds>);

#[derive(Default)]
struct RenderMicroseconds {
    total: AtomicU64,
    waiting: AtomicU64,
}

#[derive(Resource)]
struct RenderStarted(Instant);

#[derive(Resource)]
struct WaitStarted(Instant);

pub fn plugin(app: &mut App) {
    let render_times = RenderTimes::default();
    app.init_resource::<FrameTimes>()
        .insert_resource(render_times.clone())
        .add_systems(First, start.run_if(resource_equals(DebugInfo::Shown)))
        .add_systems(Last, end.run_if(resource_exists::<AppStarted>));
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .insert_resource(render_times)
        .add_systems(ExtractSchedule, start_rendering)
        .add_systems(
            Render,
            (
                start_waiting
                    .in_set(RenderSystems::PrepareViews)
                    .before(prepare_windows),
                end_waiting
                    .in_set(RenderSystems::PrepareViews)
                    .after(prepare_windows),
                end_rendering.in_set(RenderSystems::PostCleanup),
            )
                .run_if(resource_exists::<RenderStarted>),
        );
}

// why: rendering follows the last system of the app, so only the next frame knows how long it took
fn start(
    work: Option<Res<AppWork>>,
    rendered: Res<RenderTimes>,
    mut times: ResMut<FrameTimes>,
    mut commands: Commands,
) {
    if let Some(work) = work {
        let [total, waiting] = [&rendered.0.total, &rendered.0.waiting]
            .map(|time| Duration::from_micros(time.load(Ordering::Relaxed)));
        let time = FrameTime {
            app: work.time,
            drawing: total.saturating_sub(waiting),
            waiting,
        };
        times.add(work.ended, time);
        commands.remove_resource::<AppWork>();
    }
    commands.insert_resource(AppStarted(Instant::now()));
}

// why: a start left over from an earlier showing of the panel would look like a very long frame
fn end(started: Res<AppStarted>, mut commands: Commands) {
    commands.insert_resource(AppWork {
        ended: Instant::now(),
        time: started.0.elapsed(),
    });
    commands.remove_resource::<AppStarted>();
}

fn start_rendering(debug_info: Extract<Res<DebugInfo>>, mut commands: Commands) {
    match **debug_info {
        DebugInfo::Shown => commands.insert_resource(RenderStarted(Instant::now())),
        DebugInfo::Hidden => commands.remove_resource::<RenderStarted>(),
    }
}

fn start_waiting(mut commands: Commands) {
    commands.insert_resource(WaitStarted(Instant::now()));
}

fn end_waiting(started: Res<WaitStarted>, times: Res<RenderTimes>) {
    store(&times.0.waiting, started.0);
}

fn end_rendering(started: Res<RenderStarted>, times: Res<RenderTimes>) {
    store(&times.0.total, started.0);
}

fn store(time: &AtomicU64, started: Instant) {
    let microseconds = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
    time.store(microseconds, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_frames_of_the_last_second_count() {
        let start = Instant::now();
        let mut times = FrameTimes::default();
        for (milliseconds, app) in [(0, 50), (900, 7), (1100, 3)] {
            let time = FrameTime {
                app: Duration::from_millis(app),
                ..default()
            };
            times.add(start + Duration::from_millis(milliseconds), time);
        }
        assert_eq!(times.in_last_second(), 2);
        assert_eq!(times.last().app, Duration::from_millis(3));
        assert_eq!(times.longest(|time| time.app), Duration::from_millis(7));
    }
}
