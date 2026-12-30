use crate::geometry::projection::Degrees;
use bevy::{
    math::{DQuat, DVec3},
    prelude::*,
};

const EARTH_TILT_DEGREES: f64 = 23.439;

// why: x points to the east, y up and z to the south, as on a land
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Horizon {
    pub(crate) sun: Vec3,
    pub(crate) moon: Vec3,
}

impl Horizon {
    pub(crate) fn at(observer: Degrees, days_since_2000: f64) -> Self {
        let from_stars = |star_direction| seen_from(observer, days_since_2000, star_direction);
        Self {
            sun: from_stars(sun_among_stars(days_since_2000)),
            moon: from_stars(moon_among_stars(days_since_2000)),
        }
    }
}

// why: the short formulas of the Astronomical Almanac, exact to 0.01 degrees until 2050
fn sun_among_stars(days: f64) -> DVec3 {
    let mean_longitude = 280.460 + 0.985_647_4 * days;
    let longitude =
        mean_longitude + 1.915 * sine(sun_anomaly(days)) + 0.020 * sine(2.0 * sun_anomaly(days));
    on_ecliptic(longitude, 0.0)
}

fn sun_anomaly(days: f64) -> f64 {
    357.528 + 0.985_600_3 * days
}

// why: the largest terms of the lunar theory, exact to about half a degree
fn moon_among_stars(days: f64) -> DVec3 {
    let mean_longitude = 218.316 + 13.176_396 * days;
    let anomaly = 134.963 + 13.064_993 * days;
    let from_node = 93.272 + 13.229_350 * days;
    let from_sun = 297.850 + 12.190_749 * days;
    let longitude = mean_longitude
        + 6.289 * sine(anomaly)
        + 1.274 * sine(2.0 * from_sun - anomaly)
        + 0.658 * sine(2.0 * from_sun)
        - 0.186 * sine(sun_anomaly(days));
    on_ecliptic(longitude, 5.128 * sine(from_node))
}

fn sine(degrees: f64) -> f64 {
    degrees.to_radians().sin()
}

fn on_ecliptic(longitude: f64, latitude: f64) -> DVec3 {
    let (up, along) = latitude.to_radians().sin_cos();
    let (y, x) = longitude.to_radians().sin_cos();
    DQuat::from_rotation_x(EARTH_TILT_DEGREES.to_radians()) * DVec3::new(along * x, along * y, up)
}

fn seen_from(observer: Degrees, days: f64, star_direction: DVec3) -> Vec3 {
    let earth_turn = 280.460_62 + 360.985_647_37 * days + observer.longitude;
    let DVec3 {
        x: to_meridian,
        y: to_east,
        z: to_pole,
    } = DQuat::from_rotation_z(-earth_turn.to_radians()) * star_direction;
    let (sine, cosine) = observer.latitude.to_radians().sin_cos();
    DVec3::new(
        to_east,
        cosine * to_meridian + sine * to_pole,
        sine * to_meridian - cosine * to_pole,
    )
    .as_vec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGA: Degrees = Degrees {
        latitude: 56.95,
        longitude: 24.11,
    };
    const JUNE_SOLSTICE_2026: f64 = 9_667.85;
    const LUNAR_ECLIPSE_MARCH_2026: f64 = 9_557.98;
    const SOLAR_ECLIPSE_AUGUST_2026: f64 = 9_720.24;

    fn highest_sun(around: f64) -> Vec3 {
        (0..1440)
            .map(|minute| Horizon::at(RIGA, around + f64::from(minute) / 1440.0).sun)
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap()
    }

    #[test]
    fn noon_sun_stands_in_the_south_as_high_as_the_season_says() {
        for (day, degrees) in [
            (JUNE_SOLSTICE_2026, 90.0 - 56.95 + 23.44),
            (JUNE_SOLSTICE_2026 + 183.0, 90.0 - 56.95 - 23.44),
        ] {
            let sun = highest_sun(day);
            assert!((sun.y.asin().to_degrees() - degrees).abs() < 0.1, "{sun}");
            assert!(sun.z > 0.0 && sun.x.abs() < 0.01, "{sun}");
        }
    }

    #[test]
    fn sun_moves_from_east_to_west() {
        let noon = JUNE_SOLSTICE_2026.floor() - 24.11 / 360.0;
        assert!(Horizon::at(RIGA, noon - 0.2).sun.x > 0.5);
        assert!(Horizon::at(RIGA, noon + 0.2).sun.x < -0.5);
    }

    #[test]
    fn eclipses_put_the_moon_in_line_with_the_sun() {
        for (day, cosine) in [
            (LUNAR_ECLIPSE_MARCH_2026, -1.0),
            (SOLAR_ECLIPSE_AUGUST_2026, 1.0),
        ] {
            let Horizon { sun, moon } = Horizon::at(RIGA, day);
            assert!((sun.dot(moon) - cosine).abs() < 0.001, "{sun} {moon}");
        }
    }
}
