use bevy::prelude::*;
use web_time::{SystemTime, UNIX_EPOCH};

pub(crate) const MINUTES_PER_DAY: u16 = 24 * 60;
const SECONDS_PER_MINUTE: u64 = 60;
const DAYS_BEFORE_1970: i32 = 719_162;
const NOON_OF_NEW_YEAR_2000: f64 = 10_957.5;
const WINTER_OFFSET_MINUTES: u16 = 120;
const SUMMER_OFFSET_MINUTES: u16 = 180;
const MONTHS: [(&str, u16); 12] = [
    ("January", 31),
    ("February", 28),
    ("March", 31),
    ("April", 30),
    ("May", 31),
    ("June", 30),
    ("July", 31),
    ("August", 31),
    ("September", 30),
    ("October", 31),
    ("November", 30),
    ("December", 31),
];
const FEBRUARY: usize = 1;
const MARCH: usize = 2;
const OCTOBER: usize = 9;

// why: the time on a clock in Latvia, where every land lies
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub(crate) struct Clock {
    year: i32,
    // why: 0 is the first of January
    pub(crate) day: u16,
    // why: whole minutes would make the shadows jump while the clock plays
    pub(crate) minute: f32,
}

impl Clock {
    // why: a summer afternoon shows the house well at any hour the app is opened
    pub(crate) fn start() -> Self {
        const LAST_KNOWN_YEAR: i32 = 2026;
        let year = match Self::now() {
            Ok(now) => now.year,
            Err(error) => {
                error!("Cannot read the date, so the year is {LAST_KNOWN_YEAR}: {error}");
                LAST_KNOWN_YEAR
            }
        };
        Self {
            year,
            day: 171,
            minute: 16.0 * 60.0,
        }
    }

    pub(crate) fn now() -> Result<Self> {
        let minutes = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / SECONDS_PER_MINUTE;
        Self::from_utc(minutes)
    }

    pub(crate) fn from_utc(minutes_since_1970: u64) -> Result<Self> {
        let in_winter = Self::from_local(minutes_since_1970 + u64::from(WINTER_OFFSET_MINUTES))?;
        if in_winter.offset_minutes() == WINTER_OFFSET_MINUTES {
            Ok(in_winter)
        } else {
            Self::from_local(minutes_since_1970 + u64::from(SUMMER_OFFSET_MINUTES))
        }
    }

    fn from_local(minutes_since_1970: u64) -> Result<Self> {
        let minutes_per_day = u64::from(MINUTES_PER_DAY);
        let days = i32::try_from(minutes_since_1970 / minutes_per_day)?;
        let mut year = 1970;
        while new_year(year + 1) <= days {
            year += 1;
        }
        Ok(Self {
            year,
            day: u16::try_from(days - new_year(year))?,
            minute: f32::from(u16::try_from(minutes_since_1970 % minutes_per_day)?),
        })
    }

    pub(crate) fn days_since_2000(self) -> f64 {
        let minutes = f64::from(self.minute) - f64::from(self.offset_minutes());
        f64::from(new_year(self.year) + i32::from(self.day)) - NOON_OF_NEW_YEAR_2000
            + minutes / f64::from(MINUTES_PER_DAY)
    }

    pub(crate) fn advance(&mut self, minutes: f32) {
        self.minute += minutes;
        while self.minute >= f32::from(MINUTES_PER_DAY) {
            self.minute -= f32::from(MINUTES_PER_DAY);
            if self.day < self.last_day() {
                self.day += 1;
            } else {
                self.day = 0;
                self.year += 1;
            }
        }
    }

    pub(crate) fn last_day(self) -> u16 {
        months(self.year).map(|(_, days)| days).sum::<u16>() - 1
    }

    // why: the clocks change at night, so counting the whole day as changed hides nothing
    fn offset_minutes(self) -> u16 {
        let summer = last_sunday(self.year, MARCH)..last_sunday(self.year, OCTOBER);
        if summer.contains(&i32::from(self.day)) {
            SUMMER_OFFSET_MINUTES
        } else {
            WINTER_OFFSET_MINUTES
        }
    }

    pub(crate) fn time_text(self) -> String {
        let hours = (self.minute / 60.0).floor();
        let minutes = (self.minute % 60.0).floor();
        format!("{hours:02.0}:{minutes:02.0}")
    }

    pub(crate) fn date_text(self) -> String {
        let mut day = self.day;
        for (name, days) in months(self.year) {
            if day < days {
                return format!("{} {name}", day + 1);
            }
            day -= days;
        }
        String::new()
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn months(year: i32) -> impl Iterator<Item = (&'static str, u16)> {
    (MONTHS.into_iter().enumerate()).map(move |(month, (name, days))| {
        let leap_day = u16::from(month == FEBRUARY && is_leap(year));
        (name, days + leap_day)
    })
}

fn new_year(year: i32) -> i32 {
    let before = year - 1;
    before * 365 + before / 4 - before / 100 + before / 400 - DAYS_BEFORE_1970
}

fn last_sunday(year: i32, month: usize) -> i32 {
    // why: the first of January 1970 was a Thursday
    const SUNDAY_TO_THURSDAY: i32 = 4;
    let days: u16 = months(year).take(month + 1).map(|(_, days)| days).sum();
    let last_day = i32::from(days) - 1;
    let since_sunday = (new_year(year) + last_day + SUNDAY_TO_THURSDAY).rem_euclid(7);
    last_day - since_sunday
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_becomes_latvian_time_with_its_date() {
        for (minutes, date, time) in [
            (0, "1 January", "02:00"),
            (1_709_208_000 / 60, "29 February", "14:00"),
            (1_782_054_000 / 60, "21 June", "18:00"),
            (1_798_756_200 / 60, "1 January", "00:30"),
        ] {
            let clock = Clock::from_utc(minutes).unwrap();
            assert_eq!(
                (clock.date_text(), clock.time_text()),
                (date.into(), time.into())
            );
            let days = f64::from(u32::try_from(minutes).unwrap()) / 1440.0 - 10_957.5;
            assert!((clock.days_since_2000() - days).abs() < 1e-6, "{clock:?}");
        }
    }

    #[test]
    fn summer_time_lasts_from_the_last_sunday_of_march_to_that_of_october() {
        let on = |day| Clock {
            year: 2026,
            day,
            minute: 0.0,
        };
        for (date, day, offset) in [
            ("28 March", 86, WINTER_OFFSET_MINUTES),
            ("29 March", 87, SUMMER_OFFSET_MINUTES),
            ("24 October", 296, SUMMER_OFFSET_MINUTES),
            ("25 October", 297, WINTER_OFFSET_MINUTES),
        ] {
            assert_eq!(on(day).date_text(), date);
            assert_eq!(on(day).offset_minutes(), offset, "{date}");
        }
    }

    #[test]
    fn the_last_day_of_every_year_is_new_years_eve() {
        for year in [2026, 2028] {
            let mut clock = Clock {
                year,
                day: 0,
                minute: 0.0,
            };
            clock.day = clock.last_day();
            assert_eq!(clock.date_text(), "31 December");
        }
    }

    #[test]
    fn a_clock_that_runs_past_midnight_starts_the_next_day_or_year() {
        for (day, year, date) in [(0, 2026, "2 January"), (364, 2027, "1 January")] {
            let mut clock = Clock {
                year: 2026,
                day,
                minute: 1439.75,
            };
            assert_eq!(clock.time_text(), "23:59");
            clock.advance(1.5);
            assert_eq!(clock.time_text(), "00:01");
            assert_eq!((clock.year, clock.date_text()), (year, date.into()));
        }
    }
}
