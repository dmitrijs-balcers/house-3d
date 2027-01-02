use crate::{
    house::{House, paintable::Paintable},
    installations::{electricity_path, electrics, plumbing_panel},
    panel::{self, Page, PanelBody, PanelButton, PanelSystems},
    ui::widget,
};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        show_page
            .in_set(PanelSystems::Details)
            .run_if(is_fixture_shown),
    );
}

fn is_fixture_shown(page: Res<Page>) -> bool {
    matches!(*page, Page::Part(Paintable::Fixture(_)))
}

fn show_page(page: Res<Page>, house: Res<House>, mut body: PanelBody) {
    let Page::Part(part @ Paintable::Fixture(number)) = *page else {
        return;
    };
    let Some(name) = part.name(&house) else {
        return;
    };
    let routes = electrics::routes_to(part, &house);
    let plumbing = house.plumbing.as_ref();
    let pipes = plumbing.and_then(|plumbing| plumbing.fixture_pipes(number, &house));
    let description = match (routes.is_empty(), pipes.is_some()) {
        (false, true) => "Electricity, water and sewage",
        (true, true) => "Water and sewage",
        (_, false) => "Electricity from the board",
    };
    body.fill(|panel| {
        panel::spawn_header(panel, name, description, PanelButton::Deselect);
        for (route, fed) in electricity_path::fed_routes(&routes) {
            panel.spawn(widget::separator());
            electricity_path::spawn_route(panel, route, fed);
        }
        if let Some(pipes) = pipes {
            panel.spawn(widget::separator());
            plumbing_panel::spawn_pipes(panel, &pipes);
        }
    });
}
