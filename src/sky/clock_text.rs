use crate::sky::{Sky, SkySystems, clock::Clock, height_degrees};
use bevy::prelude::*;

const WINDS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

#[derive(Component, Clone, Copy)]
pub(super) enum ClockText {
    Time,
    Date,
    Sun,
}

impl ClockText {
    fn text(self, clock: Clock, sky: &Sky) -> String {
        match self {
            Self::Time => clock.time_text(),
            Self::Date => clock.date_text(),
            Self::Sun => place_text(sky, sky.sun),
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
    app.add_systems(
        PostUpdate,
        write
            .run_if(resource_changed::<Clock>.or_eager(resource_changed::<Sky>))
            .in_set(SkySystems),
    );
}

fn write(clock: Res<Clock>, sky: Res<Sky>, mut texts: Query<(&ClockText, &mut Text)>) {
    for (content, mut text) in &mut texts {
        text.set_if_neq(Text::new(content.text(*clock, &sky)));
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
