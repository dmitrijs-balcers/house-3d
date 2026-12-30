use crate::geometry::outline::Outline;
use bevy::prelude::*;
use std::iter;

// why: outlines lie on the XZ plane of the frame, and deeper layers move along `below` per meter
pub(crate) struct Panel {
    pub(crate) outlines: Vec<Outline>,
    pub(crate) frame: Transform,
    pub(crate) below: Vec3,
    pub(crate) steps_along: Vec2,
}

impl Panel {
    fn extent_along(&self, direction: Vec2) -> Option<(f32, f32)> {
        let places = || {
            self.outlines
                .iter()
                .flat_map(Outline::points)
                .map(|point| point.dot(direction))
        };
        places()
            .reduce(f32::min)
            .zip(places().reduce(f32::max))
            .filter(|(first, last)| last > first)
    }

    // why: layers end in steps, and the deepest one reaches closest to the viewer
    pub(crate) fn steps(&self, layer_count: usize, viewer: Vec3) -> Vec<Vec<Outline>> {
        let viewer = self
            .frame
            .compute_affine()
            .inverse()
            .transform_point3(viewer);
        let Some((first, last)) = self.extent_along(self.steps_along) else {
            return Vec::new();
        };
        let is_past_middle = viewer.xz().dot(self.steps_along) > first.midpoint(last);
        let (away, start, length) = if is_past_middle {
            (-self.steps_along, -last, last - first)
        } else {
            (self.steps_along, first, last - first)
        };
        let step = length / f32::from(u16::try_from(layer_count).unwrap_or(u16::MAX));
        let mut starts: Vec<f32> = iter::successors(Some(start), |from| Some(from + step))
            .take(layer_count)
            .collect();
        starts.reverse();
        starts
            .into_iter()
            .map(|from| {
                self.outlines
                    .iter()
                    .filter_map(|outline| outline.beyond(away, from))
                    .collect()
            })
            .collect()
    }
}
