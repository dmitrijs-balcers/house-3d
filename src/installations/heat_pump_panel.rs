use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
    },
    installations::{floor_heating::FloorHeating, heat_pump::HeatPump, installation_page},
    panel::{Page, PanelBody, PanelSystems},
    ui::{details, widget},
};
use bevy::prelude::*;

pub(crate) const PAGE: Page = Page::Part(Paintable::Installation(Installation::HeatPump));

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        show_page
            .in_set(PanelSystems::Details)
            .run_if(resource_equals(PAGE)),
    );
}

fn show_page(house: Res<House>, mut body: PanelBody) {
    if let Some((heat_pump, heating)) = house.heat_pump.as_ref().zip(house.floor_heating.as_ref()) {
        body.fill(|panel| fill_with_details(panel, heat_pump, heating, &house));
    }
}

fn fill_with_details(
    panel: &mut ChildSpawnerCommands,
    heat_pump: &HeatPump,
    heating: &FloorHeating,
    house: &House,
) {
    installation_page::spawn_product_header(
        panel,
        Installation::HeatPump,
        &heat_pump.name,
        heat_pump.link.as_ref(),
        house,
    );
    details::spawn_groups(panel, &heat_pump.details);
    let floor = format!(
        "{} loops, ≈ {:.0} m of pipe",
        heating.loop_count(),
        heating.pipe_length()
    );
    let area = format!("{:.0} m²", house.floor_area());
    let between_units = heat_pump
        .refrigerant_length(house.ground, heating)
        .map(|length| ("Pipes between the units", format!("{length:.1} m")));
    let rows: Vec<_> = [("Floor heating", floor), ("Heated floor", area)]
        .into_iter()
        .chain(between_units)
        .collect();
    details::spawn_group(panel, "In this house", &rows);
    for room in &heating.cold_rooms {
        panel.spawn(widget::warning_note(&format!(
            "{room}: no heating pipes reach most of the floor"
        )));
    }
    panel.spawn(widget::separator());
    installation_page::spawn_price(panel, Installation::HeatPump, house);
}
