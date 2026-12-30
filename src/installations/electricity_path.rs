use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
    },
    inspect::selection::Selection,
    installations::{
        circuit::Device,
        circuit_hover::CircuitRow,
        electrics::{self, Route},
        heat_pump_panel,
        ventilation_panel::{self, VentilationTab},
    },
    panel::{self, Page, PanelBody, PanelButton, PanelSystems},
    ui::widget::{self, grouped},
};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    let is_unit_shown =
        resource_equals(ventilation_panel::PAGE).and_eager(resource_equals(VentilationTab::Unit));
    app.add_systems(
        PostUpdate,
        (
            show_page
                .in_set(PanelSystems::Details)
                .run_if(is_appliance_shown),
            show_section
                .in_set(PanelSystems::Summary)
                .run_if(resource_equals(heat_pump_panel::PAGE).or_eager(is_unit_shown)),
        ),
    );
}

fn is_appliance_shown(page: Res<Page>) -> bool {
    matches!(
        *page,
        Page::Part(Paintable::Installation(Installation::Appliance(_)))
    )
}

fn show_page(selection: Res<Selection>, house: Res<House>, mut body: PanelBody) {
    body.fill(|panel| {
        panel::spawn_header(
            panel,
            "Electricity",
            "From the board to the appliance",
            PanelButton::Deselect,
        );
        for (route, fed) in fed_routes(&electrics::shown_routes(&selection, &house)) {
            panel.spawn(widget::separator());
            spawn_route(panel, route, fed);
        }
    });
}

fn show_section(selection: Res<Selection>, house: Res<House>, mut body: PanelBody) {
    let routes = electrics::shown_routes(&selection, &house);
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

fn fed_routes<'a>(routes: &'a [Route<'a>]) -> impl Iterator<Item = (&'a Route<'a>, &'a Device)> {
    routes.iter().filter_map(|route| {
        let mut devices = route.points.iter().rev().map(|point| &point.device);
        Some((route, devices.find(|device| device.watts > 0.0)?))
    })
}

fn spawn_route(panel: &mut ChildSpawnerCommands, route: &Route, fed: &Device) {
    let circuit = route.circuit;
    panel.spawn((
        CircuitRow(route.number),
        widget::hover_row(widget::inline_row()),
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
