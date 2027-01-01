use crate::{
    hud::fit,
    sky::{SkySystems, clock_menu, clock_text::ClockText, compass, playback::Playback},
    ui::{
        icon::Icon,
        popover::{Anchor, ClosePopovers, Trigger},
        tooltip::spawn_tooltip_above,
        widget,
    },
    view::camera::View,
};
use bevy::{prelude::*, ui::Checkable, ui_widgets::Activate};

const TIME_PIXELS: f32 = 36.0;
const SHORTEST_DATE_PIXELS: f32 = 82.0;

#[derive(Component)]
struct ClockControls;

#[derive(Component, Clone, Copy)]
enum PlaybackButton {
    PlayOrPause,
    FastForward,
}

#[derive(Component)]
struct PlayOrPauseIcon;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_observer(set_playback)
        .add_systems(
            PostUpdate,
            (
                show_controls_of_view.run_if(resource_changed::<View>),
                show_playback.run_if(resource_changed::<Playback>),
            )
                .in_set(SkySystems),
        );
}

fn spawn(mut commands: Commands) {
    widget::spawn_bar(&mut commands, Anchor, widget::bottom_left(), |bar| {
        compass::spawn(bar);
        fit::spawn(bar);
        bar.spawn((
            ClockControls,
            Node {
                align_items: AlignItems::Center,
                column_gap: px(2),
                ..default()
            },
        ))
        .with_children(fill_with_controls);
        clock_menu::spawn(bar);
    });
}

fn fill_with_controls(controls: &mut ChildSpawnerCommands) {
    let (play, play_name) = play_or_pause_face(Playback::default());
    controls
        .spawn((
            PlaybackButton::PlayOrPause,
            AccessibleLabel::new(play_name),
            widget::bar_button(),
        ))
        .with_children(|button| {
            button.spawn((PlayOrPauseIcon, widget::icon(play)));
            spawn_tooltip_above(button, "Play or pause", Some("K"));
        });
    controls
        .spawn((
            PlaybackButton::FastForward,
            Checkable,
            AccessibleLabel::new("Fast forward"),
            widget::bar_button(),
        ))
        .with_children(|button| {
            button.spawn(widget::icon(Icon::FastForward));
            spawn_tooltip_above(button, "Fast forward", Some("L"));
        });
    controls.spawn(widget::bar_separator());
    controls.spawn((
        Trigger,
        widget::bar_button(),
        children![
            (
                ClockText::Time,
                // why: digits differ in width, so the bar would tremble while the day plays
                Node {
                    width: px(TIME_PIXELS),
                    ..default()
                },
                widget::label(""),
            ),
            (
                ClockText::Date,
                Node {
                    min_width: px(SHORTEST_DATE_PIXELS),
                    ..default()
                },
                widget::muted_text(""),
            ),
        ],
    ));
}

fn play_or_pause_face(playback: Playback) -> (Icon, &'static str) {
    match playback {
        Playback::Paused => (Icon::Play, "Play the day"),
        Playback::Playing | Playback::FastForward => (Icon::Pause, "Pause the day"),
    }
}

fn show_controls_of_view(
    view: Res<View>,
    mut controls: Single<&mut Node, With<ClockControls>>,
    mut commands: Commands,
) {
    controls.display = widget::shown_if(*view == View::Orbit);
    commands.trigger(ClosePopovers);
}

fn set_playback(
    activated: On<Activate>,
    buttons: Query<&PlaybackButton>,
    mut playback: ResMut<Playback>,
) {
    match buttons.get(activated.entity) {
        Ok(PlaybackButton::PlayOrPause) => *playback = playback.played_or_paused(),
        Ok(PlaybackButton::FastForward) => *playback = playback.fast_forwarded_or_played(),
        Err(_) => {}
    }
}

fn show_playback(
    playback: Res<Playback>,
    buttons: Query<(Entity, &PlaybackButton)>,
    mut icon: Single<&mut ImageNode, With<PlayOrPauseIcon>>,
    mut commands: Commands,
) {
    let (image, name) = play_or_pause_face(*playback);
    icon.image = image.handle();
    for (entity, button) in &buttons {
        match button {
            PlaybackButton::PlayOrPause => {
                commands.entity(entity).insert(AccessibleLabel::new(name));
            }
            PlaybackButton::FastForward => {
                let is_fast = *playback == Playback::FastForward;
                widget::check(&mut commands, entity, is_fast);
            }
        }
    }
}
