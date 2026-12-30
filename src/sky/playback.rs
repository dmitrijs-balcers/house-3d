use crate::{sky::clock::Clock, view::camera::View};
use bevy::{input::common_conditions::input_just_pressed, prelude::*, window::RequestRedraw};

const PLAY_KEY: KeyCode = KeyCode::KeyK;
const FAST_FORWARD_KEY: KeyCode = KeyCode::KeyL;

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Playback {
    #[default]
    Paused,
    Playing,
    FastForward,
}

impl Playback {
    fn clock_minutes_per_second(self) -> f32 {
        match self {
            Self::Paused => 0.0,
            Self::Playing => 10.0,
            Self::FastForward => 60.0,
        }
    }

    pub(super) fn played_or_paused(self) -> Self {
        match self {
            Self::Paused => Self::Playing,
            Self::Playing | Self::FastForward => Self::Paused,
        }
    }

    pub(super) fn fast_forwarded_or_played(self) -> Self {
        match self {
            Self::Paused | Self::Playing => Self::FastForward,
            Self::FastForward => Self::Playing,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Playback>().add_systems(
        Update,
        (
            play_or_pause.run_if(input_just_pressed(PLAY_KEY)),
            fast_forward_or_play.run_if(input_just_pressed(FAST_FORWARD_KEY)),
            advance,
        )
            .chain()
            // why: the plan always looks the same, so a running clock would only cost energy there
            .run_if(resource_equals(View::Orbit)),
    );
}

fn play_or_pause(mut playback: ResMut<Playback>) {
    *playback = playback.played_or_paused();
}

fn fast_forward_or_play(mut playback: ResMut<Playback>) {
    *playback = playback.fast_forwarded_or_played();
}

fn advance(
    time: Res<Time>,
    playback: Res<Playback>,
    mut clock: ResMut<Clock>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if *playback == Playback::Paused {
        return;
    }
    redraw.write(RequestRedraw);
    // why: the app sleeps between inputs, so the first frame's elapsed time would make the sun jump
    if !playback.is_changed() {
        clock.advance(time.delta_secs() * playback.clock_minutes_per_second());
    }
}
