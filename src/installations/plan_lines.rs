use crate::{
    drawing::Sheet,
    geometry::{placement::at_level, polygon::pairs},
    inspect::reveal::Revealed,
    installations::isolation::{self, Serves},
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

// why: gizmos have no filled circle, and these rings lie closer than the width of a line
pub(crate) fn dot(drawing: &mut GizmoAsset, place: Vec2, radius: f32, color: Color) {
    const RINGS: u8 = 6;
    let middle = Isometry3d::new(at_level(place, 0.0), Quat::from_rotation_x(-FRAC_PI_2));
    for ring in 1..=RINGS {
        drawing.circle(middle, radius * f32::from(ring) / f32::from(RINGS), color);
    }
}

// why: lines of a run stay in front of the drawing, and step back while another run is isolated
pub(crate) fn spawn(
    commands: &mut Commands,
    gizmos: &mut Assets<GizmoAsset>,
    root: Entity,
    sheet: Sheet,
    drawing: GizmoAsset,
    width_pixels: f32,
    serves: Serves,
) {
    commands.spawn((
        Revealed,
        isolation::dimmable(serves, sheet.layer_of_notes()),
        Gizmo {
            handle: gizmos.add(drawing),
            line_config: GizmoLineConfig {
                width: width_pixels,
                ..default()
            },
            depth_bias: sheet.depth_bias_of_runs(),
        },
        ChildOf(root),
    ));
}
