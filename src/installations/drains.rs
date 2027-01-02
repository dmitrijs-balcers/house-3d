use crate::geometry::{
    placement::at_level,
    polygon::{nearest_on_side, pairs},
};
use bevy::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrainSize {
    Mm50,
    Mm110,
}

impl DrainSize {
    pub(crate) fn millimeters(self) -> u16 {
        match self {
            Self::Mm50 => 50,
            Self::Mm110 => 110,
        }
    }

    pub(crate) fn radius(self) -> f32 {
        match self {
            Self::Mm50 => 0.025,
            Self::Mm110 => 0.055,
        }
    }

    // why: the least that LBN 221-15 allows for these sizes, in meters for each meter
    pub(crate) fn fall(self) -> f32 {
        match self {
            Self::Mm50 => 0.03,
            Self::Mm110 => 0.02,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrainPart {
    // why: ends with a cleaning access in the floor
    Collector,
    Fixture(usize),
    Vent,
}

#[derive(Debug)]
pub(crate) struct Drain {
    pub(crate) part: DrainPart,
    pub(crate) size: DrainSize,
    // why: from the lower end up, against the flow
    pub(crate) path: Vec<Vec3>,
    // why: the place in the list of the pipe that it flows into, which is always an earlier one
    pub(crate) joins: Option<usize>,
}

pub(crate) struct Drains {
    exit: Vec3,
    concrete_bottom: f32,
    pub(crate) laid: Vec<Drain>,
}

struct Joint {
    at: Vec3,
    pipe_direction: Vec3,
    drain: Option<usize>,
}

impl Drains {
    pub(crate) fn new(exit: Vec3, concrete_bottom: f32) -> Self {
        Self {
            exit,
            concrete_bottom,
            laid: Vec::new(),
        }
    }

    // why: a large pipe must not lead into a smaller one
    fn nearest_joint(&self, point: Vec2, size: DrainSize) -> Joint {
        let steps = self
            .laid
            .iter()
            .enumerate()
            .filter(|(_, drain)| size == DrainSize::Mm50 || drain.size == size)
            .flat_map(|(number, drain)| pairs(&drain.path).map(move |step| (number, step)))
            .filter(|(_, (from, to))| from.xz().distance(to.xz()) > 1e-3);
        let joints = steps.map(|(number, (from, to))| {
            let nearest = nearest_on_side(from.xz(), to.xz(), point);
            let share = nearest.distance(from.xz()) / to.xz().distance(from.xz());
            Joint {
                at: from.lerp(to, share),
                pipe_direction: to - from,
                drain: Some(number),
            }
        });
        let way = |joint: &Joint| (joint.at.xz() - point).abs().element_sum();
        joints
            .min_by(|a, b| way(a).total_cmp(&way(b)))
            .unwrap_or(Joint {
                at: self.exit,
                pipe_direction: Vec3::ZERO,
                drain: None,
            })
    }

    // why: joins the nearest pipe with square turns and an even fall, then goes straight up
    pub(crate) fn lay(
        &mut self,
        part: DrainPart,
        size: DrainSize,
        corners: &[Vec2],
        above: impl IntoIterator<Item = Vec3>,
    ) -> Result<(), String> {
        let first = *corners.first().ok_or("has no corners")?;
        let joint = self.nearest_joint(first, size);
        let start = joint.at.xz();
        let turn = if joint.pipe_direction.x.abs() > joint.pipe_direction.z.abs() {
            Vec2::new(start.x, first.y)
        } else {
            Vec2::new(first.x, start.y)
        };
        let mut path = vec![joint.at];
        for &corner in [turn].iter().chain(corners) {
            let Some(&last) = path.last() else {
                continue;
            };
            let way = last.xz().distance(corner);
            if way > 1e-3 {
                path.push(at_level(corner, last.y + way * size.fall()));
            }
        }
        let top = path
            .iter()
            .map(|point| point.y + size.radius())
            .fold(f32::MIN, f32::max);
        if top > self.concrete_bottom {
            return Err(format!(
                "needs a sewage pipe that rises to {top:.2} m, into the concrete, which ends at {:.2} m",
                self.concrete_bottom
            ));
        }
        path.extend(above);
        self.laid.push(Drain {
            part,
            size,
            path,
            joins: joint.drain,
        });
        Ok(())
    }
}
