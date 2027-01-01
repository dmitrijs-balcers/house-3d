use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
    },
    installations::{
        installation_page,
        ventilation::{Air, RoomAir, Valve, Ventilation},
    },
    panel::{self, Page, PanelBody, PanelSystems},
    ui::{details, tabs, widget},
};
use bevy::prelude::*;

pub(crate) const PAGE: Page = Page::Part(Paintable::Installation(Installation::Ventilation));

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum VentilationTab {
    #[default]
    Unit,
    Rooms,
}

pub fn plugin(app: &mut App) {
    tabs::add_tabs::<VentilationTab>(app);
    panel::rebuild_on_change::<VentilationTab>(app);
    app.add_systems(
        PostUpdate,
        show_page
            .in_set(PanelSystems::Details)
            .run_if(resource_equals(PAGE)),
    );
}

fn show_page(house: Res<House>, tab: Res<VentilationTab>, mut body: PanelBody) {
    let Some(ventilation) = &house.ventilation else {
        return;
    };
    body.fill(|panel| {
        installation_page::spawn_product_header(
            panel,
            Installation::Ventilation,
            &ventilation.name,
            ventilation.link.as_ref(),
            &house,
        );
        let shown = [
            (VentilationTab::Unit, "Unit"),
            (VentilationTab::Rooms, "Rooms"),
        ];
        tabs::spawn_tabs(panel, *tab, &shown);
        match *tab {
            VentilationTab::Unit => fill_with_unit(panel, ventilation, &house),
            VentilationTab::Rooms => fill_with_rooms(panel, ventilation),
        }
    });
}

fn fill_with_unit(panel: &mut ChildSpawnerCommands, ventilation: &Ventilation, house: &House) {
    details::spawn_groups(panel, &ventilation.details);
    let length = format!("≈ {:.0} m", ventilation.room_duct_length());
    details::spawn_group(
        panel,
        "In this house",
        &[
            ("Ducts to rooms, 75 mm", length),
            ("Unit with panel", ventilation.unit_price().text()),
            (
                "Ducts, valves, silencers",
                ventilation.ductwork_price(house).text(),
            ),
        ],
    );
    for problem in ventilation.problems(&house.roofs) {
        panel.spawn(widget::warning_note(&problem.text()));
    }
    panel.spawn(widget::separator());
    installation_page::spawn_price(panel, Installation::Ventilation, house);
}

fn fill_with_rooms(panel: &mut ChildSpawnerCommands, ventilation: &Ventilation) {
    panel.spawn(widget::label("Air in the house"));
    for air in Air::ALL {
        panel.spawn((
            widget::inline_row(),
            children![widget::dot(air.color()), widget::muted_text(air.name())],
        ));
    }
    for air in RoomAir::ALL {
        panel.spawn(widget::separator());
        let total = flow_text(ventilation.cubic_meters_per_hour(air));
        panel.spawn(widget::strong_row(air.name(), &total));
        for valve in ventilation.valves_of(air) {
            spawn_valve(panel, valve, ventilation.longest_duct(valve));
        }
    }
}

fn spawn_valve(panel: &mut ChildSpawnerCommands, valve: &Valve, longest_duct: f32) {
    let ducts = match valve.ducts {
        1 => format!("1 duct, {longest_duct:.0} m"),
        count => format!("{count} ducts, {longest_duct:.0} m"),
    };
    let flow = flow_text(valve.cubic_meters_per_hour);
    panel.spawn(widget::value_row(&valve.room, &flow));
    panel.spawn(widget::small_muted_text(&ducts));
}

fn flow_text(cubic_meters_per_hour: f32) -> String {
    format!("{cubic_meters_per_hour:.0} m³/h")
}
