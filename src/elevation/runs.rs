use super::{RUN_LEVEL_METERS, front::Front, paper};
use crate::{
    drawing::Sheet,
    geometry::placement::at_level,
    house::{House, HouseRoot, paintable::Installation},
    inspect::{reveal::Reveal, selection::Selection},
    installations::{
        electrics::{self, Route},
        electrics_plan::{self, symbol_at},
        isolation::{RunId, Serves},
        overlays::Overlays,
        plan_lines,
        plumbing::{self, ShownPipe},
    },
    view::camera::View,
};
use bevy::prelude::*;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, show_runs.in_set(Reveal));
}

fn show_runs(
    selection: Res<Selection>,
    overlays: Res<Overlays>,
    view: Res<View>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    let View::Wall { wall, side } = *view else {
        return;
    };
    let Some(front) = Front::of(&house, wall, side) else {
        return;
    };
    let sheet = commands.spawn(paper(&house, *root, RUN_LEVEL_METERS)).id();
    let is_drawn = |installation| overlays.draw(installation, *view);
    let mut spawn = |lines: GizmoAsset, width_pixels: f32, serves: Serves| {
        plan_lines::spawn(
            &mut commands,
            &mut gizmos,
            sheet,
            Sheet::Wall,
            lines,
            width_pixels,
            serves,
        );
    };
    let pipes = house.plumbing.as_ref().and_then(|plumbing| {
        plumbing::drawn_pipes(*selection, is_drawn(Installation::Plumbing), plumbing)
    });
    for pipe in pipes.into_iter().flat_map(|(_, pipes)| pipes) {
        if let Some(lines) = draw_pipe(&front, &pipe) {
            spawn(lines, pipe.size.line_width_pixels(), pipe.serves);
        }
    }
    for (_, route) in electrics::drawn_routes(&selection, is_drawn, &house) {
        if let Some(lines) = draw_route(&front, &route) {
            let serves = Serves::Runs(vec![RunId::Circuit(route.number)]);
            spawn(lines, electrics_plan::LINE_WIDTH_PIXELS, serves);
        }
    }
}

// why: nothing for a run that does not touch the wall, which would otherwise count as drawn and dim the others
fn draw_route(front: &Front, route: &Route) -> Option<GizmoAsset> {
    let color = route.circuit.kind().color();
    let cables = route.cables().flat_map(|cable| front.lines(cable));
    let symbols = route.points.iter().flat_map(|point| {
        let seen = front.device(point.place, point.facing);
        let place = seen.map(|seen| front.point(seen.from_left, seen.height));
        place.map_or_else(Vec::new, |place| symbol_at(point, place, Vec2::NEG_Y))
    });
    let mut lines = cables.chain(symbols).peekable();
    lines.peek()?;
    let mut drawing = GizmoAsset::new();
    for (from, to) in lines {
        drawing.line(at_level(from, 0.0), at_level(to, 0.0), color);
    }
    Some(drawing)
}

fn draw_pipe(front: &Front, pipe: &ShownPipe) -> Option<GizmoAsset> {
    let color = pipe.kind.color();
    let mut lines = front.lines(&pipe.path).peekable();
    let mut ends = front.pipe_ends(&pipe.path).peekable();
    if lines.peek().is_none() && ends.peek().is_none() {
        return None;
    }
    let mut drawing = GizmoAsset::new();
    for (from, to) in lines {
        drawing.line(at_level(from, 0.0), at_level(to, 0.0), color);
    }
    for end in ends {
        let place = front.point(end.from_left, end.height);
        plan_lines::dot(&mut drawing, place, pipe.size.dot_radius_meters(), color);
    }
    Some(drawing)
}
