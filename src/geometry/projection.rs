use bevy::math::DVec2;

const CENTRAL_MERIDIAN_DEGREES: f64 = 24.0;
const SCALE: f64 = 0.9996;
const FALSE_ORIGIN: DVec2 = DVec2::new(500_000.0, -6_000_000.0);
const EQUATOR_RADIUS_METERS: f64 = 6_378_137.0;
const FLATTENING: f64 = 1.0 / 298.257_222_101;
const METERS_PER_DEGREE: f64 = 111_300.0;
const INVERSE_STEPS: usize = 12;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Degrees {
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
}

// why: this is the Krueger series, which stays exact to millimeters over the whole of Latvia
pub(crate) fn to_grid(place: Degrees) -> DVec2 {
    let n = FLATTENING / (2.0 - FLATTENING);
    let radius = EQUATOR_RADIUS_METERS / (1.0 + n) * (1.0 + n.powi(2) / 4.0 + n.powi(4) / 64.0);
    let series = [
        (
            2.0,
            n / 2.0 - 2.0 * n.powi(2) / 3.0 + 5.0 * n.powi(3) / 16.0,
        ),
        (4.0, 13.0 * n.powi(2) / 48.0 - 3.0 * n.powi(3) / 5.0),
        (6.0, 61.0 * n.powi(3) / 240.0),
    ];
    let eccentricity = 2.0 * n.sqrt() / (1.0 + n);
    let sine = place.latitude.to_radians().sin();
    let conformal = (sine.atanh() - eccentricity * (eccentricity * sine).atanh()).sinh();
    let east = (place.longitude - CENTRAL_MERIDIAN_DEGREES).to_radians();
    let up = conformal.atan2(east.cos());
    let across = (east.sin() / conformal.hypot(1.0)).atanh();
    let point = series
        .iter()
        .fold(DVec2::new(across, up), |sum, &(times, factor)| {
            let (sine, cosine) = (times * up).sin_cos();
            let bend = DVec2::new(
                cosine * (times * across).sinh(),
                sine * (times * across).cosh(),
            );
            sum + factor * bend
        });
    FALSE_ORIGIN + SCALE * radius * point
}

pub(crate) fn to_degrees(target: DVec2) -> Degrees {
    let start = Degrees {
        latitude: (target.y - FALSE_ORIGIN.y) / METERS_PER_DEGREE,
        longitude: CENTRAL_MERIDIAN_DEGREES,
    };
    (0..INVERSE_STEPS).fold(start, |guess, _| {
        let miss = target - to_grid(guess);
        let shrink = guess.latitude.to_radians().cos();
        Degrees {
            latitude: guess.latitude + miss.y / METERS_PER_DEGREE,
            longitude: guess.longitude + miss.x / (METERS_PER_DEGREE * shrink),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_matches_an_independent_series() {
        for (latitude, longitude, grid) in [
            (
                57.039_726_3,
                24.290_325_7,
                DVec2::new(517_617.842, 321_845.534),
            ),
            (56.5, 21.0, DVec2::new(315_352.300, 265_763.045)),
            (55.9, 28.0, DVec2::new(750_039.575, 202_182.080)),
        ] {
            let found = to_grid(Degrees {
                latitude,
                longitude,
            });
            assert!(found.distance(grid) < 0.005, "{found} is not {grid}");
        }
    }

    #[test]
    fn projection_can_be_undone() {
        for grid in [
            DVec2::new(517_400.0, 321_700.0),
            DVec2::new(312_000.0, 172_000.0),
        ] {
            assert!(to_grid(to_degrees(grid)).distance(grid) < 0.01);
        }
    }
}
