use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
        price::Estimate,
    },
    installations::{
        circuit::Stage,
        circuits_panel,
        electrics::{Electrics, Scope},
        installation_page,
    },
    panel::{self, Page, PanelBody, PanelButton, PanelSystems},
    ui::{
        details, tabs,
        widget::{self, grouped},
    },
};
use bevy::prelude::*;

const PAGE: Page = Page::Part(Paintable::Installation(Installation::Electrics));

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
enum ElectricsTab {
    #[default]
    Summary,
    Circuits,
}

pub fn plugin(app: &mut App) {
    tabs::add_tabs::<ElectricsTab>(app);
    panel::rebuild_on_change::<ElectricsTab>(app);
    app.add_systems(
        PostUpdate,
        show_page
            .in_set(PanelSystems::Details)
            .run_if(resource_equals(PAGE)),
    );
}

fn show_page(house: Res<House>, tab: Res<ElectricsTab>, mut body: PanelBody) {
    let Some(electrics) = &house.electrics else {
        return;
    };
    if *tab == ElectricsTab::Circuits {
        body.widen(circuits_panel::WIDTH_PIXELS);
    }
    body.fill(|panel| {
        let supply = format!(
            "Three-phase supply, 3 × {:.0} A, {:.1} kW",
            electrics.main_breaker_amperes,
            electrics.supply_kilowatts()
        );
        panel::spawn_header(panel, &electrics.name, &supply, PanelButton::Deselect);
        let shown = [
            (ElectricsTab::Summary, "Summary"),
            (ElectricsTab::Circuits, "Circuits"),
        ];
        tabs::spawn_tabs(panel, *tab, &shown);
        match *tab {
            ElectricsTab::Summary => fill_with_summary(panel, electrics, &house),
            ElectricsTab::Circuits => circuits_panel::fill_with_circuits(panel, electrics),
        }
    });
}

fn load_rows(electrics: &Electrics, scope: Scope) -> [(&'static str, String); 2] {
    let kilowatts = electrics.peak_kilowatts(scope);
    let [l1, l2, l3] = electrics.phase_amperes(scope);
    [
        (scope_name(scope), format!("≈ {kilowatts:.1} kW")),
        ("L1 / L2 / L3", format!("{l1:.0} / {l2:.0} / {l3:.0} A")),
    ]
}

fn use_rows(electrics: &Electrics, scope: Scope) -> [(&'static str, String); 2] {
    let hours = electrics.kilowatt_hours_per_year(scope);
    let cost = Estimate::from(electrics.prices.kilowatt_hour) * hours;
    [
        (scope_name(scope), format!("≈ {} kWh", grouped(hours))),
        ("Cost", cost.text()),
    ]
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Today => "Today",
        Scope::WithLater => "With later circuits",
    }
}

fn fill_with_summary(panel: &mut ChildSpawnerCommands, electrics: &Electrics, house: &House) {
    let scopes = [Scope::Today, Scope::WithLater];
    details::spawn_group(
        panel,
        "Load at the busiest moment",
        &scopes.map(|scope| load_rows(electrics, scope)).concat(),
    );
    details::spawn_group(
        panel,
        "Use in a year",
        &scopes.map(|scope| use_rows(electrics, scope)).concat(),
    );
    spawn_prices(panel, electrics, house);
    widget::spawn_section(panel, "Checks");
    let problems = electrics.problems(&house.fixtures);
    if problems.is_empty() {
        panel.spawn(widget::note("No problems found"));
    }
    for problem in problems {
        panel.spawn(widget::note(&problem.text()));
    }
}

fn spawn_prices(panel: &mut ChildSpawnerCommands, electrics: &Electrics, house: &House) {
    let cables = format!("Cables in conduit, {:.0} m", electrics.cable_length());
    let board = format!(
        "Board, {} of {} modules",
        electrics.used_modules(Scope::Today),
        electrics.board_modules
    );
    details::spawn_group(
        panel,
        "Price",
        &[
            (cables.as_str(), electrics.cable_price(Stage::Now).text()),
            (board.as_str(), electrics.board_price().text()),
            (
                "Sockets, switches, lights",
                electrics.device_price(Stage::Now).text(),
            ),
        ],
    );
    installation_page::spawn_price(panel, Installation::Electrics, house);
    let work = electrics.work_price();
    for (name, price) in [
        ("Work, not in the total", work),
        ("Materials and work", electrics.price() + work),
        ("Later circuits, materials", electrics.later_price()),
    ] {
        panel.spawn(widget::value_row(name, &price.text()));
    }
}
