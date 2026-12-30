use crate::geometry::{
    outline::Outline,
    polygon::{area_around, grid_points},
};
use bevy::prelude::*;

const HOUSE_SAMPLE_METERS: f32 = 1.0;

// why: a hole is land of another owner, and its outline runs the other way around than the outer one
pub(crate) struct Parcel(Vec<Outline>);

impl TryFrom<Vec<Vec<Vec2>>> for Parcel {
    type Error = String;

    fn try_from(outlines: Vec<Vec<Vec2>>) -> Result<Self, String> {
        if outlines.is_empty() {
            return Err("the parcel has no outline".into());
        }
        let outlines = outlines.into_iter().map(Outline::try_from);
        Ok(Self(outlines.collect::<Result<_, _>>()?))
    }
}

impl Parcel {
    pub(crate) fn contains(&self, point: Vec2) -> bool {
        let around = self.0.iter().filter(|outline| outline.contains(point));
        around.count() % 2 == 1
    }

    pub(crate) fn distance_to(&self, point: Vec2) -> f32 {
        self.0
            .iter()
            .map(|outline| outline.distance_to(point))
            .fold(f32::INFINITY, f32::min)
    }

    pub(crate) fn sides(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        self.0.iter().flat_map(Outline::sides)
    }

    pub(crate) fn area(&self) -> f32 {
        self.0.iter().map(Outline::signed_area).sum::<f32>().abs()
    }

    pub(crate) fn roomiest_point(&self) -> Option<Vec2> {
        grid_points(
            area_around(self.sides().map(|(from, _)| from))?,
            HOUSE_SAMPLE_METERS,
        )
        .filter(|&point| self.contains(point))
        .max_by(|a, b| self.distance_to(*a).total_cmp(&self.distance_to(*b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_is_not_part_of_the_parcel() {
        let outer = [(-20.0, -20.0), (20.0, -20.0), (20.0, 20.0), (-20.0, 20.0)];
        let hole = [(-15.0, -10.0), (-15.0, 10.0), (5.0, 10.0), (5.0, -10.0)];
        let parcel = Parcel::try_from(vec![
            outer.map(Vec2::from).to_vec(),
            hole.map(Vec2::from).to_vec(),
        ])
        .unwrap();
        assert!(!parcel.contains(Vec2::ZERO));
        assert!(parcel.contains(Vec2::new(10.0, 0.0)));
        assert!((parcel.area() - 1200.0).abs() < 1e-3);
        assert!((parcel.distance_to(Vec2::new(7.0, 0.0)) - 2.0).abs() < 1e-3);
        let start = parcel.roomiest_point().unwrap();
        assert!(parcel.contains(start) && parcel.distance_to(start) >= 7.0);
    }
}
