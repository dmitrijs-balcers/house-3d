use crate::{
    installations::{
        circuit::{Circuit, Kind},
        circuit_hover::CircuitRow,
        electrics::{Electrics, Route},
    },
    ui::widget,
};
use bevy::prelude::*;

pub(crate) const WIDTH_PIXELS: f32 = 480.0;

pub(crate) fn fill_with_circuits(panel: &mut ChildSpawnerCommands, electrics: &Electrics) {
    panel.spawn(widget::spread_row()).with_children(|row| {
        for kind in Kind::ALL {
            row.spawn((
                widget::inline_row(),
                children![
                    widget::dot(kind.color()),
                    widget::muted_text(kind_name(kind))
                ],
            ));
        }
    });
    panel.spawn(widget::muted_text(
        "Phase · breaker · cable, mm² · length · largest voltage drop",
    ));
    panel.spawn(widget::separator());
    for route in electrics.routes() {
        panel.spawn(circuit_row(&route));
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Lighting => "Lights",
        Kind::Sockets => "Sockets",
        Kind::Appliance => "Appliances",
        Kind::Later => "Later",
    }
}

fn circuit_text(circuit: &Circuit) -> String {
    let drop = circuit
        .voltage_drop_percent()
        .map_or_else(String::new, |percent| format!(" · -{percent:.1} %"));
    format!(
        "{} · {:.0} A · {} · {:.0} m{drop}",
        circuit.phase.name(),
        circuit.breaker_amperes,
        circuit.cable_name(),
        circuit.length()
    )
}

fn circuit_row(route: &Route) -> impl Bundle + use<> {
    let circuit = route.circuit;
    let name = format!("{}  {}", route.number, circuit.name);
    (
        CircuitRow(route.number),
        widget::hover_row(widget::spread_row()),
        children![
            (
                widget::inline_row(),
                children![
                    widget::dot(circuit.kind().color()),
                    widget::muted_text(&name)
                ],
            ),
            widget::label(&circuit_text(circuit)),
        ],
    )
}
