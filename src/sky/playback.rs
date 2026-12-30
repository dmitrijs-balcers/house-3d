use crate::{sky::clock::Clock, ui::icon::Icon, view::camera::View};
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

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Paused => "Pause the clock",
            Self::Playing => "Play the clock",
            Self::FastForward => "Fast forward the clock",
        }
    }

    pub(super) fn icon(self) -> Icon {
        match self {
            Self::Paused => Icon::Pause,
            Self::Playing => Icon::Play,
            Self::FastForward => Icon::FastForward,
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
    *playback = match *playback {
        Playback::Paused => Playback::Playing,
        Playback::Playing | Playback::FastForward => Playback::Paused,
    };
}

fn fast_forward_or_play(mut playback: ResMut<Playback>) {
    *playback = match *playback {
        Playback::Paused | Playback::Playing => Playback::FastForward,
        Playback::FastForward => Playback::Playing,
    };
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
