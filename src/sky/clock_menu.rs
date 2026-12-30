use crate::{
    sky::{
        SkySystems,
        clock::{Clock, MINUTES_PER_DAY},
        clock_text::ClockText,
        playback::Playback,
    },
    ui::{
        popover::{Align, Side, popover},
        widget,
    },
};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, SliderRange, SliderValue, ValueChange},
};

const WIDTH_PIXELS: f32 = 264.0;
const MINUTE_STEP: f32 = 5.0;

#[derive(Component)]
struct NowButton;

#[derive(Component, Clone, Copy)]
enum ClockSlider {
    Time,
    Date,
}

pub fn plugin(app: &mut App) {
    app.add_observer(set_clock)
        .add_observer(set_to_now)
        .add_systems(
            PostUpdate,
            move_sliders
                .run_if(resource_changed::<Clock>)
                .in_set(SkySystems),
        );
}

pub(super) fn spawn(bar: &mut ChildSpawnerCommands) {
    bar.spawn(popover(Side::Above, Align::Left, WIDTH_PIXELS))
        .with_children(|popover| {
            popover
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    padding: UiRect::axes(px(8), px(6)),
                    ..default()
                })
                .with_children(fill);
        });
}

fn fill(menu: &mut ChildSpawnerCommands) {
    menu.spawn((
        widget::spread_row(),
        children![
            (ClockText::Time, widget::strong_text("")),
            (NowButton, widget::small_button("Now")),
        ],
    ));
    let last_step = f32::from(MINUTES_PER_DAY) - MINUTE_STEP;
    menu.spawn((
        ClockSlider::Time,
        widget::slider("Time of day", last_step, MINUTE_STEP),
    ));
    menu.spawn((ClockText::Date, widget::label("")));
    menu.spawn((
        ClockSlider::Date,
        widget::slider("Day of the year", 364.0, 1.0),
    ));
    menu.spawn((
        widget::spread_row(),
        children![
            widget::muted_text("Sun"),
            (ClockText::Sun, widget::plain_text("")),
        ],
    ));
}

fn move_sliders(clock: Res<Clock>, sliders: Query<(Entity, &ClockSlider)>, mut commands: Commands) {
    for (entity, slider) in &sliders {
        match slider {
            ClockSlider::Time => {
                commands.entity(entity).insert(SliderValue(clock.minute));
            }
            ClockSlider::Date => {
                let year = SliderRange::new(0.0, clock.last_day().into());
                commands
                    .entity(entity)
                    .insert((year, SliderValue(clock.day.into())));
            }
        }
    }
}

fn set_clock(change: On<ValueChange<f32>>, sliders: Query<&ClockSlider>, mut clock: ResMut<Clock>) {
    let mut changed = *clock;
    match sliders.get(change.source) {
        Ok(ClockSlider::Time) => {
            changed.minute = (change.value / MINUTE_STEP).round() * MINUTE_STEP;
        }
        Ok(ClockSlider::Date) => changed.day = whole_day(change.value),
        Err(_) => return,
    }
    clock.set_if_neq(changed);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range of a slider keeps its value between 0 and the last day of a year"
)]
fn whole_day(slider_value: f32) -> u16 {
    slider_value.round() as u16
}

fn set_to_now(
    activated: On<Activate>,
    buttons: Query<(), With<NowButton>>,
    mut clock: ResMut<Clock>,
    mut playback: ResMut<Playback>,
) -> Result {
    if buttons.contains(activated.entity) {
        *clock = Clock::now()?;
        *playback = Playback::Paused;
    }
    Ok(())
}
