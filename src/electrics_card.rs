use crate::{
    circuit::{Cable, Circuit, Kind, Phase, Stage},
    circuit_hover::CircuitRow,
    details,
    electrics::{self, Electrics, Route, Scope},
    house::House,
    price::{Estimate, grouped},
    reveal::{Reveal, Revealed},
    selection::Selection,
    widget,
};
use bevy::prelude::*;

const SUMMARY_WIDTH_PIXELS: f32 = 340.0;
const CIRCUITS_WIDTH_PIXELS: f32 = 480.0;
const PATH_WIDTH_PIXELS: f32 = 320.0;
const LIST_HEIGHT_PERCENT: f32 = 38.0;
const SWATCH_PIXELS: f32 = 10.0;

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, (show_cards, show_path).in_set(Reveal));
}

fn show_cards(selection: Res<Selection>, house: Res<House>, mut commands: Commands) {
    if !electrics::is_shown(&selection) {
        return;
    }
    let Some(electrics) = &house.electrics else {
        return;
    };
    widget::spawn_card(
        &mut commands,
        Revealed,
        widget::top_right(),
        SUMMARY_WIDTH_PIXELS,
        |card| fill_with_summary(card, electrics, &house),
    );
    widget::spawn_card(
        &mut commands,
        Revealed,
        widget::bottom_left(),
        CIRCUITS_WIDTH_PIXELS,
        |card| fill_with_circuits(card, electrics),
    );
}

fn show_path(selection: Res<Selection>, house: Res<House>, mut commands: Commands) {
    if electrics::is_shown(&selection) {
        return;
    }
    let routes = electrics::shown_routes(&selection, &house);
    if routes.is_empty() {
        return;
    }
    // why: the corners may already hold the cards of the heat pump or the ventilation
    let place = Node {
        bottom: px(widget::SCREEN_EDGE_PIXELS),
        left: percent(50),
        margin: UiRect::left(px(-PATH_WIDTH_PIXELS / 2.0)),
        ..default()
    };
    widget::spawn_card(&mut commands, Revealed, place, PATH_WIDTH_PIXELS, |card| {
        card.spawn(widget::title("Electricity"));
        for route in &routes {
            fill_with_route(card, route);
        }
    });
}

fn fill_with_route(card: &mut ChildSpawnerCommands, route: &Route) {
    let circuit = route.circuit;
    let Some(fed) = route.points.iter().rev().find(|p| p.device.watts > 0.0) else {
        return;
    };
    card.spawn(widget::separator());
    card.spawn((
        CircuitRow(route.number),
        widget::row_reaching_past_text(named_swatch()),
        children![
            swatch(circuit.kind()),
            widget::label(&format!("{}  {}", route.number, circuit.name))
        ],
    ));
    let breaker = format!(
        "{} · {:.0} A",
        phase_name(circuit.phase),
        circuit.breaker_amperes
    );
    let cable = format!("{}, {:.0} m", cable_name(circuit), route.length());
    let load = format!("{} W", grouped(fed.device.watts));
    let year = format!("≈ {} kWh", grouped(fed.device.kilowatt_hours_per_year));
    for (name, value) in [
        ("Breaker", breaker),
        ("Cable from the board", cable),
        ("Largest load", load),
        ("Use in a year", year),
    ] {
        card.spawn(widget::value_row(name, &value));
    }
}

fn load_text(electrics: &Electrics, scope: Scope) -> String {
    let kilowatts = electrics.peak_kilowatts(scope);
    let [l1, l2, l3] = electrics.phase_amperes(scope);
    format!("≈ {kilowatts:.1} kW: {l1:.0} / {l2:.0} / {l3:.0} A")
}

fn use_text(electrics: &Electrics, scope: Scope) -> String {
    let hours = electrics.kilowatt_hours_per_year(scope);
    let cost = Estimate::from(electrics.prices.kilowatt_hour) * hours;
    format!("≈ {} kWh, {}", grouped(hours), cost.text())
}

fn fill_with_summary(card: &mut ChildSpawnerCommands, electrics: &Electrics, house: &House) {
    card.spawn(widget::title(&electrics.name));
    let supply = format!(
        "3 × {:.0} A, {:.1} kW",
        electrics.main_breaker_amperes,
        electrics.supply_kilowatts()
    );
    details::spawn_group(
        card,
        "Load at the busiest moment, L1 / L2 / L3",
        &[
            ("Supply, three-phase", supply),
            ("Today", load_text(electrics, Scope::Today)),
            (
                "With later circuits",
                load_text(electrics, Scope::WithLater),
            ),
        ],
    );
    details::spawn_group(
        card,
        "Use in a year",
        &[
            ("Today", use_text(electrics, Scope::Today)),
            ("With later circuits", use_text(electrics, Scope::WithLater)),
        ],
    );
    let cables = format!("Cables in conduit, {:.0} m", electrics.cable_length());
    let board = format!(
        "Board, {} of {} modules",
        electrics.used_modules(Scope::Today),
        electrics.board_modules
    );
    let materials = electrics.price();
    let work = electrics.work_price();
    details::spawn_group(
        card,
        "Price",
        &[
            (cables.as_str(), electrics.cable_price(Stage::Now).text()),
            (board.as_str(), electrics.board_price().text()),
            (
                "Sockets, switches, lights",
                electrics.device_price(Stage::Now).text(),
            ),
            ("Work, not in the total", work.text()),
            ("Materials and work", (materials + work).text()),
            ("Later circuits, materials", electrics.later_price().text()),
        ],
    );
    card.spawn(widget::separator());
    card.spawn(widget::label("Checks"));
    let problems = electrics.problems(&house.fixtures);
    if problems.is_empty() {
        card.spawn(widget::muted_text("No problems found"));
    }
    for problem in problems {
        card.spawn(widget::muted_text(&problem.text()));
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

fn swatch(kind: Kind) -> impl Bundle {
    widget::swatch(SWATCH_PIXELS, ImageNode::solid_color(kind.color()))
}

fn named_swatch() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(6),
        ..default()
    }
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::L1 => "L1",
        Phase::L2 => "L2",
        Phase::L3 => "L3",
        Phase::All => "L1–L3",
    }
}

fn cable_name(circuit: &Circuit) -> String {
    circuit
        .cable()
        .map_or_else(|| "no cable".to_owned(), Cable::name)
}

fn circuit_text(circuit: &Circuit) -> String {
    let phase = phase_name(circuit.phase);
    let cable = cable_name(circuit);
    let drop = circuit.voltage_drop_percent().unwrap_or_default();
    format!(
        "{phase} · {:.0} A · {cable} · {:.0} m · -{drop:.1} %",
        circuit.breaker_amperes,
        circuit.length()
    )
}

fn fill_with_circuits(card: &mut ChildSpawnerCommands, electrics: &Electrics) {
    card.spawn(widget::spread_row()).with_children(|row| {
        row.spawn(widget::title("Circuits"));
        for kind in Kind::ALL {
            row.spawn((
                named_swatch(),
                children![swatch(kind), widget::muted_text(kind_name(kind))],
            ));
        }
    });
    card.spawn(widget::muted_text(
        "Phase · breaker · cable, mm² · length · largest voltage drop",
    ));
    card.spawn(widget::separator());
    card.spawn(Node {
        max_height: vh(LIST_HEIGHT_PERCENT),
        ..widget::scroll_frame()
    })
    .with_children(|frame| {
        let area = frame
            .spawn(widget::scroll_area(ScrollPosition::default()))
            .with_children(|area| {
                for Route {
                    number, circuit, ..
                } in electrics.routes()
                {
                    area.spawn((
                        CircuitRow(number),
                        widget::row_reaching_past_text(Node {
                            flex_shrink: 0.0,
                            ..widget::spread_row()
                        }),
                        children![
                            (
                                named_swatch(),
                                children![
                                    swatch(circuit.kind()),
                                    widget::muted_text(&format!("{number}  {}", circuit.name))
                                ],
                            ),
                            widget::label(&circuit_text(circuit)),
                        ],
                    ));
                }
            })
            .id();
        frame.spawn(widget::scrollbar(area));
    });
}
