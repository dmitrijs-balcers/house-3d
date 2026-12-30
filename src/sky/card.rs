use crate::{
    sky::{
        Sky, SkySystems, clock::Clock, clock::MINUTES_PER_DAY, compass, height_degrees,
        playback::Playback,
    },
    ui::widget,
    view::camera::View,
};
use bevy::{
    prelude::*,
    ui_widgets::{Activate, SliderRange, SliderValue, ValueChange},
};

const WIDTH_PIXELS: f32 = 360.0;
const PLAN_WIDTH_PIXELS: f32 = 122.0;
const MINUTE_STEP: f32 = 5.0;
const WINDS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

#[derive(Component)]
struct SkyCard;

#[derive(Component)]
struct ClockControls;

#[derive(Component)]
struct NowButton;

#[derive(Component)]
struct PlaybackButton(Playback);

#[derive(Component, Clone, Copy)]
enum ClockSlider {
    Time,
    Date,
}

#[derive(Component, Clone, Copy)]
enum Fact {
    Time,
    Date,
    Sun,
    Moon,
}

impl Fact {
    fn text(self, clock: Clock, sky: &Sky) -> String {
        match self {
            Self::Time => clock.time_text(),
            Self::Date => clock.date_text(),
            Self::Sun => place_text(sky, sky.sun),
            Self::Moon => format!(
                "{}, {:.0} % lit",
                place_text(sky, sky.moon),
                sky.lit_part_of_moon() * 100.0
            ),
        }
    }
}

fn place_text(sky: &Sky, direction: Vec3) -> String {
    let height = height_degrees(direction);
    if height < 0.0 {
        return "Below horizon".into();
    }
    let wind = wind_name(sky.degrees_from_north(direction));
    format!("{wind}, {height:.0}° high")
}

fn wind_name(degrees: f32) -> &'static str {
    const HALF_SECTOR_DEGREES: f32 = 22.5;
    let ends = (1_u8..).map(|sector| f32::from(2 * sector - 1) * HALF_SECTOR_DEGREES);
    let found = WINDS.into_iter().zip(ends).find(|&(_, end)| degrees < end);
    // why: the last half sector before 360 degrees belongs to the north again
    found.map_or("N", |(name, _)| name)
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_observer(set_clock)
        .add_observer(set_to_now)
        .add_observer(set_playback)
        .add_systems(
            PostUpdate,
            (
                show_controls_of_view.run_if(resource_changed::<View>),
                state_facts.run_if(resource_changed::<Clock>.or_eager(resource_changed::<Sky>)),
                move_sliders.run_if(resource_changed::<Clock>),
                check_playback.run_if(resource_changed::<Playback>),
            )
                .in_set(SkySystems),
        );
}

fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) -> Result {
    let mut with_icon =
        |playback: Playback| Ok::<_, BevyError>((playback, images.add(playback.icon().image()?)));
    let icons = [
        with_icon(Playback::Paused)?,
        with_icon(Playback::Playing)?,
        with_icon(Playback::FastForward)?,
    ];
    let place = centered_at_top(WIDTH_PIXELS);
    widget::spawn_card(&mut commands, SkyCard, place, WIDTH_PIXELS, |card| {
        card.spawn(Node {
            column_gap: px(16),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            compass::spawn(row);
            row.spawn((
                ClockControls,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    row_gap: px(2),
                    ..default()
                },
            ))
            .with_children(|controls| fill_with_clock(controls, icons));
        });
    });
    Ok(())
}

fn centered_at_top(width_pixels: f32) -> Node {
    Node {
        top: px(widget::SCREEN_EDGE_PIXELS),
        left: percent(50),
        margin: UiRect::left(px(-width_pixels / 2.0)),
        ..default()
    }
}

fn fill_with_clock(controls: &mut ChildSpawnerCommands, icons: [(Playback, Handle<Image>); 3]) {
    controls.spawn(widget::spread_row()).with_children(|row| {
        row.spawn((Fact::Time, widget::title("")));
        row.spawn(widget::inline_row()).with_children(|buttons| {
            buttons.spawn(widget::tab_list()).with_children(|tabs| {
                for (playback, image) in icons {
                    tabs.spawn((
                        PlaybackButton(playback),
                        widget::icon_tab(playback.name(), image),
                    ));
                }
            });
            buttons.spawn((NowButton, widget::small_button("Now")));
        });
    });
    let last_step = f32::from(MINUTES_PER_DAY) - MINUTE_STEP;
    controls.spawn((
        ClockSlider::Time,
        widget::slider("Time of day", last_step, MINUTE_STEP),
    ));
    controls.spawn((Fact::Date, widget::label("")));
    controls.spawn((
        ClockSlider::Date,
        widget::slider("Day of the year", 364.0, 1.0),
    ));
    for (name, fact) in [("Sun", Fact::Sun), ("Moon", Fact::Moon)] {
        controls.spawn((
            widget::spread_row(),
            children![widget::muted_text(name), (fact, widget::label(""))],
        ));
    }
}

fn show_controls_of_view(
    view: Res<View>,
    mut card: Single<&mut Node, (With<SkyCard>, Without<ClockControls>)>,
    mut controls: Single<&mut Node, With<ClockControls>>,
) {
    let width = match *view {
        View::Orbit => WIDTH_PIXELS,
        View::Plan => PLAN_WIDTH_PIXELS,
    };
    card.width = px(width);
    card.margin = centered_at_top(width).margin;
    controls.display = widget::shown_if(*view == View::Orbit);
}

fn state_facts(clock: Res<Clock>, sky: Res<Sky>, mut facts: Query<(&Fact, &mut Text)>) {
    for (fact, mut text) in &mut facts {
        text.set_if_neq(Text::new(fact.text(*clock, &sky)));
    }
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

fn set_playback(
    activated: On<Activate>,
    buttons: Query<&PlaybackButton>,
    mut playback: ResMut<Playback>,
) {
    if let Ok(button) = buttons.get(activated.entity) {
        playback.set_if_neq(button.0);
    }
}

fn check_playback(
    playback: Res<Playback>,
    buttons: Query<(Entity, &PlaybackButton)>,
    mut commands: Commands,
) {
    for (entity, button) in &buttons {
        widget::check(&mut commands, entity, button.0 == *playback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winds_cover_the_sectors_around_their_direction() {
        for (degrees, name) in [
            (0.0, "N"),
            (22.0, "N"),
            (23.0, "NE"),
            (90.0, "E"),
            (225.0, "SW"),
            (337.0, "NW"),
            (338.0, "N"),
            (359.9, "N"),
        ] {
            assert_eq!(wind_name(degrees), name, "{degrees}");
        }
    }
}
