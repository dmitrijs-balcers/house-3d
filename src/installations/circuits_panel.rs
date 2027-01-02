use crate::{
    installations::{
        circuit::{Circuit, Kind},
        electrics::{Electrics, Route},
        isolation::{RunId, RunRow},
    },
    ui::widget,
};
use bevy::prelude::*;

// why: with the usual gap the four kinds do not fit beside each other
const LEGEND_GAP_PIXELS: f32 = 5.0;
const ROW_PADDING_PIXELS: f32 = 3.0;

pub(crate) fn fill_with_circuits(panel: &mut ChildSpawnerCommands, electrics: &Electrics) {
    panel.spawn(widget::spread_row()).with_children(|row| {
        for kind in Kind::ALL {
            row.spawn((
                Node {
                    column_gap: px(LEGEND_GAP_PIXELS),
                    ..widget::inline_row()
                },
                children![
                    widget::dot(kind.color()),
                    widget::small_muted_text(kind_name(kind))
                ],
            ));
        }
    });
    panel.spawn(widget::note(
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
        RunRow(RunId::Circuit(route.number)),
        widget::toggle_row(Node {
            align_items: AlignItems::Center,
            column_gap: px(widget::GAP_PIXELS),
            ..default()
        }),
        children![
            widget::dot(circuit.kind().color()),
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::vertical(px(ROW_PADDING_PIXELS)),
                    ..default()
                },
                children![
                    widget::label(&name),
                    widget::small_muted_text(&circuit_text(circuit)),
                ],
            ),
        ],
    )
}
