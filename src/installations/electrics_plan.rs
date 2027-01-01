use crate::{
    geometry::placement::at_level,
    house::{House, HouseRoot},
    inspect::{
        reveal::{Reveal, Revealed},
        selection::Selection,
    },
    installations::{
        circuit::{Kind, Point, Shape, Stage},
        circuit_hover,
        electrics::{self, Electrics, Route},
        overlays::Overlays,
    },
    view::{
        camera::View,
        layers::{IN_FRONT_OF_EVERYTHING, NOTES_LAYER},
    },
};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const LINE_WIDTH_PIXELS: f32 = 2.0;
const NUMBER_HEIGHT_METERS: f32 = 0.13;
const NUMBER_FROM_DEVICE_METERS: f32 = 0.24;
// why: cables of different kinds run above each other, so a plan would show only one of them
const KIND_SPACING_METERS: f32 = 0.04;
const SHORTEST_LINE_METERS: f32 = 0.001;

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, show_circuits.in_set(Reveal));
}

fn show_circuits(
    selection: Res<Selection>,
    overlays: Res<Overlays>,
    view: Res<View>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    if *view != View::Plan {
        return;
    }
    let is_drawn = |installation| overlays.draw(installation, *view);
    for (_, route) in electrics::drawn_routes(&selection, is_drawn, &house) {
        let mut drawing = GizmoAsset::new();
        draw_route(&mut drawing, &route);
        commands.spawn((
            Revealed,
            circuit_hover::drawing_of(route.number, NOTES_LAYER),
            Gizmo {
                handle: gizmos.add(drawing),
                line_config: GizmoLineConfig {
                    width: LINE_WIDTH_PIXELS,
                    ..default()
                },
                depth_bias: IN_FRONT_OF_EVERYTHING,
            },
            ChildOf(*root),
        ));
    }
}

fn draw_route(drawing: &mut GizmoAsset, route: &Route) {
    let kind = route.circuit.kind();
    let color = kind.color();
    let cables = route.cables().flat_map(|cable| cable_lines(cable, kind));
    let symbols = route.points.iter().flat_map(symbol);
    for (from, to) in cables.chain(symbols) {
        drawing.line(at_level(from, 0.0), at_level(to, 0.0), color);
    }
    for point in route.points {
        drawing.text(
            Isometry3d::new(
                at_level(number_place(point), 0.0),
                Quat::from_rotation_x(-FRAC_PI_2),
            ),
            &route.number.to_string(),
            NUMBER_HEIGHT_METERS,
            Vec2::ZERO,
            color,
        );
    }
}

fn number_place(point: &Point) -> Vec2 {
    let away = if point.is_on_ceiling() {
        Vec2::X
    } else {
        point.facing.xz()
    };
    point.place.xz() + away * NUMBER_FROM_DEVICE_METERS
}

fn cable_lines(run: &[Vec3], kind: Kind) -> impl Iterator<Item = (Vec2, Vec2)> {
    let shift = Vec2::splat(kind.lane() * KIND_SPACING_METERS);
    let lines = run.iter().zip(run.iter().skip(1));
    lines
        .map(move |(from, to)| (from.xz() + shift, to.xz() + shift))
        .filter(|(from, to)| from.distance(*to) > SHORTEST_LINE_METERS)
}

pub(crate) fn symbols(electrics: &Electrics) -> impl Iterator<Item = (Vec2, Vec2)> {
    let circuits = electrics.circuits_in(Stage::Now);
    circuits
        .flat_map(|circuit| &circuit.points)
        .flat_map(symbol)
}

fn symbol(point: &Point) -> Vec<(Vec2, Vec2)> {
    const RADIUS_METERS: f32 = 0.09;
    const SIDES: u8 = 12;
    let ahead = if point.is_on_ceiling() {
        Vec2::Y
    } else {
        point.facing.xz()
    };
    let on_plan =
        |x: f32, away: f32| point.place.xz() + (ahead * away - ahead.perp() * x) * RADIUS_METERS;
    let circle = |turn: f32| {
        let corner = move |side: u8| {
            let (sin, cos) = (turn * f32::from(side) / f32::from(SIDES)).sin_cos();
            on_plan(cos, sin)
        };
        (0..SIDES).map(move |side| (corner(side), corner(side + 1)))
    };
    match point.device.shape {
        shape if point.is_on_ceiling() => {
            let cross = [
                (on_plan(-0.7, -0.7), on_plan(0.7, 0.7)),
                (on_plan(-0.7, 0.7), on_plan(0.7, -0.7)),
            ];
            let cross = cross.into_iter().filter(|_| shape.is_light());
            circle(TAU).chain(cross).collect()
        }
        Shape::Switch => vec![
            (on_plan(0.0, 0.0), on_plan(0.0, 1.6)),
            (on_plan(0.0, 1.6), on_plan(0.8, 1.6)),
        ],
        Shape::Socket
        | Shape::DoubleSocket
        | Shape::CeilingLight
        | Shape::WallLight
        | Shape::SmokeAlarm
        | Shape::Connection
        | Shape::Wallbox
        | Shape::Concealed => circle(PI).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_leaves_out_the_drops_of_a_cable_and_keeps_kinds_apart() {
        let run = [
            Vec3::new(0.0, 0.3, 0.0),
            Vec3::new(0.0, 2.7, 0.0),
            Vec3::new(4.0, 2.7, 0.0),
            Vec3::new(4.0, 1.0, 0.0),
        ];
        let lights: Vec<_> = cable_lines(&run, Kind::Lighting).collect();
        assert_eq!(lights, [(Vec2::ZERO, Vec2::new(4.0, 0.0))]);
        let sockets: Vec<_> = cable_lines(&run, Kind::Sockets).collect();
        assert_eq!(sockets.len(), 1);
        assert_ne!(sockets, lights);
    }
}
