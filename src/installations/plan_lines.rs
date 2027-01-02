use crate::{
    geometry::{
        placement::at_level,
        polygon::{area_around, pairs},
    },
    inspect::reveal::Revealed,
    installations::isolation::{self, Serves},
    view::layers::{IN_FRONT_OF_EVERYTHING, NOTES_LAYER},
};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

const SHORTEST_LINE_METERS: f32 = 0.001;

// why: a plan shows no heights, so steps that go straight up leave no line
pub(crate) fn on_plan(run: &[Vec3]) -> impl Iterator<Item = (Vec2, Vec2)> {
    pairs(run)
        .map(|(from, to)| (from.xz(), to.xz()))
        .filter(|(from, to)| from.distance(*to) > SHORTEST_LINE_METERS)
}

#[derive(Debug, Clone)]
pub(crate) struct PlanText {
    pub(crate) text: String,
    pub(crate) middle: Vec2,
    pub(crate) height_meters: f32,
    pub(crate) yaw: f32,
}

impl PlanText {
    pub(crate) fn level(text: impl Into<String>, height_meters: f32, middle: Vec2) -> Self {
        Self {
            text: text.into(),
            middle,
            height_meters,
            yaw: 0.0,
        }
    }

    pub(crate) fn draw(&self, drawing: &mut GizmoAsset, color: Color) {
        let lying_flat = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-FRAC_PI_2);
        drawing.text(
            Isometry3d::new(at_level(self.middle, 0.0), lying_flat),
            &self.text,
            self.height_meters,
            Vec2::ZERO,
            color,
        );
    }

    // why: Bevy does not tell the widths of its letters, but it draws them as lines
    pub(crate) fn area(&self) -> Option<Rect> {
        let mut drawing = GizmoAsset::new();
        self.draw(&mut drawing, Color::BLACK);
        let drawn = drawing.buffer();
        let points = drawn
            .list_positions
            .iter()
            .chain(drawn.strip_positions.iter());
        area_around(
            points
                .filter(|point| point.is_finite())
                .map(|point| point.xz()),
        )
    }
}

// why: lines of a run on the plan stay in front of the house, and step back while another run is isolated
pub(crate) fn spawn(
    commands: &mut Commands,
    gizmos: &mut Assets<GizmoAsset>,
    root: Entity,
    drawing: GizmoAsset,
    width_pixels: f32,
    serves: Serves,
) {
    commands.spawn((
        Revealed,
        isolation::dimmable(serves, NOTES_LAYER),
        Gizmo {
            handle: gizmos.add(drawing),
            line_config: GizmoLineConfig {
                width: width_pixels,
                ..default()
            },
            depth_bias: IN_FRONT_OF_EVERYTHING,
        },
        ChildOf(root),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_of_a_text_covers_its_letters_and_turns_with_them() {
        let middle = Vec2::new(3.0, 4.0);
        let mut text = PlanText::level("2 369", 0.2, middle);
        let level = text.area().unwrap();
        assert!(level.contains(middle));
        assert!((level.height() - 0.2).abs() < 0.02, "{level:?}");
        assert!(level.width() > 3.0 * level.height(), "{level:?}");
        text.yaw = FRAC_PI_2;
        let upright = text.area().unwrap();
        assert!((upright.size() - level.size().yx()).length() < 1e-3);
        assert!(PlanText::level("", 0.2, middle).area().is_none());
    }
}
