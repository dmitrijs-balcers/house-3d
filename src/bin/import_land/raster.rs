use bevy::prelude::*;

pub(crate) const SIDES: [IVec2; 4] = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
pub(crate) const NEIGHBORS: [IVec2; 8] = [
    IVec2::new(-1, -1),
    IVec2::new(0, -1),
    IVec2::new(1, -1),
    IVec2::new(-1, 0),
    IVec2::new(1, 0),
    IVec2::new(-1, 1),
    IVec2::new(0, 1),
    IVec2::new(1, 1),
];

// why: a value belongs to the point at its row and column, so the first one sits exactly on the corner
#[derive(Debug, Clone)]
pub(crate) struct Raster<T> {
    pub(crate) corner: Vec2,
    pub(crate) step: f32,
    size: IVec2,
    values: Vec<T>,
}

impl<T: Clone> Raster<T> {
    pub(crate) fn new(area: Rect, step: f32, value: T) -> Self {
        let size = (area.size() / step).ceil().as_ivec2().max(IVec2::ZERO) + IVec2::ONE;
        let count = usize::try_from(size.x).unwrap_or_default()
            * usize::try_from(size.y).unwrap_or_default();
        Self {
            corner: area.min,
            step,
            size,
            values: vec![value; count],
        }
    }

    pub(crate) fn map<U>(&self, change: impl Fn(IVec2, &T) -> U) -> Raster<U> {
        Raster {
            corner: self.corner,
            step: self.step,
            size: self.size,
            values: self
                .cells()
                .zip(&self.values)
                .map(|(cell, value)| change(cell, value))
                .collect(),
        }
    }

    pub(crate) fn cells(&self) -> impl Iterator<Item = IVec2> + use<T> {
        let size = self.size;
        (0..size.y).flat_map(move |y| (0..size.x).map(move |x| IVec2::new(x, y)))
    }

    pub(crate) fn columns(&self) -> usize {
        usize::try_from(self.size.x).unwrap_or_default()
    }

    pub(crate) fn values(&self) -> &[T] {
        &self.values
    }

    pub(crate) fn get(&self, cell: IVec2) -> Option<&T> {
        self.values.get(self.index(cell)?)
    }

    pub(crate) fn get_mut(&mut self, cell: IVec2) -> Option<&mut T> {
        let index = self.index(cell)?;
        self.values.get_mut(index)
    }

    pub(crate) fn cell_at(&self, point: Vec2) -> IVec2 {
        ((point - self.corner) / self.step).round().as_ivec2()
    }

    pub(crate) fn point(&self, cell: IVec2) -> Vec2 {
        self.corner + cell.as_vec2() * self.step
    }

    fn index(&self, cell: IVec2) -> Option<usize> {
        let within = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(self.size).all();
        let index = i64::from(cell.y) * i64::from(self.size.x) + i64::from(cell.x);
        within.then(|| usize::try_from(index).ok()).flatten()
    }
}

impl Raster<f32> {
    pub(crate) fn between(&self, point: Vec2) -> f32 {
        let last = (self.size - IVec2::ONE).as_vec2();
        let place = ((point - self.corner) / self.step).clamp(Vec2::ZERO, last);
        let cell = place.floor().as_ivec2();
        let part = place.fract();
        let value = |x, y| {
            let cell = (cell + IVec2::new(x, y)).min(self.size - IVec2::ONE);
            self.get(cell).copied().unwrap_or_default()
        };
        value(0, 0)
            .lerp(value(1, 0), part.x)
            .lerp(value(0, 1).lerp(value(1, 1), part.x), part.y)
    }
}

pub(crate) fn window(reach: i32) -> impl Iterator<Item = IVec2> {
    (-reach..=reach).flat_map(move |y| (-reach..=reach).map(move |x| IVec2::new(x, y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_between_their_points() {
        let area = Rect::from_corners(Vec2::new(-1.0, 2.0), Vec2::new(1.0, 5.0));
        let slope = Raster::new(area, 1.0, 0.0);
        let slope = slope.map(|cell, _| slope.point(cell).x + 10.0 * slope.point(cell).y);
        assert_eq!(slope.columns(), 3);
        assert_eq!(slope.values().len(), 12);
        assert!((slope.between(Vec2::new(0.25, 3.5)) - 35.25).abs() < 1e-4);
        assert!((slope.between(Vec2::new(9.0, 9.0)) - 51.0).abs() < 1e-4);
        assert_eq!(slope.cell_at(Vec2::new(0.9, 2.2)), IVec2::new(2, 0));
        assert_eq!(slope.get(IVec2::new(3, 0)), None);
        assert_eq!(slope.get(IVec2::new(0, -1)), None);
    }
}
