use crate::{
    house::House,
    installations::{
        circuit::Device,
        electrics::{self, Route},
        heat_pump_panel,
        isolation::{RunId, RunRow},
        ventilation_panel::{self, VentilationTab},
    },
    panel::{Page, PanelBody, PanelSystems},
    ui::widget::{self, grouped},
};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    let is_unit_shown =
        resource_equals(ventilation_panel::PAGE).and_eager(resource_equals(VentilationTab::Unit));
    app.add_systems(
        PostUpdate,
        show_section
            .in_set(PanelSystems::Summary)
            .run_if(resource_equals(heat_pump_panel::PAGE).or_eager(is_unit_shown)),
    );
}

fn show_section(page: Res<Page>, house: Res<House>, mut body: PanelBody) {
    let routes = routes_on(*page, &house);
    if routes.is_empty() {
        return;
    }
    body.fill(|panel| {
        widget::spawn_section(panel, "Electricity");
        for (route, fed) in fed_routes(&routes) {
            spawn_route(panel, route, fed);
        }
    });
}

fn routes_on(page: Page, house: &House) -> Vec<Route<'_>> {
    match page {
        Page::Part(part) => electrics::routes_to(part, house),
        Page::Closed | Page::House(_) | Page::WallTypes => Vec::new(),
    }
}

pub(crate) fn fed_routes<'a>(
    routes: &'a [Route<'a>],
) -> impl Iterator<Item = (&'a Route<'a>, &'a Device)> {
    routes.iter().filter_map(|route| {
        let mut devices = route.points.iter().rev().map(|point| &point.device);
        Some((route, devices.find(|device| device.watts > 0.0)?))
    })
}

pub(crate) fn spawn_route(panel: &mut ChildSpawnerCommands, route: &Route, fed: &Device) {
    let circuit = route.circuit;
    panel.spawn((
        RunRow(RunId::Circuit(route.number)),
        widget::toggle_row(widget::inline_row()),
        children![
            widget::dot(circuit.kind().color()),
            widget::label(&format!("{}  {}", route.number, circuit.name))
        ],
    ));
    let breaker = format!(
        "{} · {:.0} A",
        circuit.phase.name(),
        circuit.breaker_amperes
    );
    let cable = format!("{}, {:.0} m", circuit.cable_name(), route.length());
    let load = format!("{} W", grouped(fed.watts));
    let year = format!("≈ {} kWh", grouped(fed.kilowatt_hours_per_year));
    for (name, value) in [
        ("Breaker", breaker),
        ("Cable from the board", cable),
        ("Largest load", load),
        ("Use in a year", year),
    ] {
        panel.spawn(widget::value_row(name, &value));
    }
}
