use crate::{
    drawing::{Lettering, Sheet},
    geometry::placement::at_level,
    house::{House, HouseRoot},
    inspect::{reveal::Reveal, selection::Selection},
    installations::{
        circuit::{Kind, Point, Shape, Stage},
        electrics::{self, Electrics, Route},
        isolation::{RunId, Serves},
        overlays::Overlays,
        plan_lines::{self, on_plan},
    },
    view::camera::View,
};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

pub(crate) const LINE_WIDTH_PIXELS: f32 = 2.0;
const NUMBER_HEIGHT_METERS: f32 = 0.13;
const NUMBER_FROM_DEVICE_METERS: f32 = 0.24;
// why: cables of different kinds run above each other, so a plan would show only one of them
const KIND_SPACING_METERS: f32 = 0.04;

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
        plan_lines::spawn(
            &mut commands,
            &mut gizmos,
            *root,
            Sheet::Plan,
            draw_route(&route),
            LINE_WIDTH_PIXELS,
            Serves::Runs(vec![RunId::Circuit(route.number)]),
        );
    }
}

fn draw_route(route: &Route) -> GizmoAsset {
    let mut drawing = GizmoAsset::new();
    let kind = route.circuit.kind();
    let color = kind.color();
    let cables = route.cables().flat_map(|cable| cable_lines(cable, kind));
    let symbols = route.points.iter().flat_map(symbol);
    for (from, to) in cables.chain(symbols) {
        drawing.line(at_level(from, 0.0), at_level(to, 0.0), color);
    }
    for number in route_numbers(route) {
        number.draw(&mut drawing, color);
    }
    drawing
}

pub(crate) fn numbers(house: &House) -> impl Iterator<Item = Lettering> {
    let routes = house.electrics.iter().flat_map(Electrics::routes);
    routes.flat_map(|route| route_numbers(&route).collect::<Vec<_>>())
}

fn route_numbers(route: &Route) -> impl Iterator<Item = Lettering> {
    let number = route.number.to_string();
    (route.points.iter())
        .map(move |point| Lettering::level(&*number, NUMBER_HEIGHT_METERS, number_place(point)))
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
    on_plan(run).map(move |(from, to)| (from + shift, to + shift))
}

pub(crate) fn symbols(electrics: &Electrics) -> impl Iterator<Item = (Vec2, Vec2)> {
    electrics.points_in(Stage::Now).flat_map(symbol)
}

fn symbol(point: &Point) -> Vec<(Vec2, Vec2)> {
    let ahead = if point.is_on_ceiling() {
        Vec2::Y
    } else {
        point.facing.xz()
    };
    symbol_at(point, point.place.xz(), ahead)
}

pub(crate) fn symbol_at(point: &Point, place: Vec2, ahead: Vec2) -> Vec<(Vec2, Vec2)> {
    const SIDES: u8 = 12;
    const SYMBOL_RADIUS_METERS: f32 = 0.09;
    let on_plan =
        |x: f32, away: f32| place + (ahead * away - ahead.perp() * x) * SYMBOL_RADIUS_METERS;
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
