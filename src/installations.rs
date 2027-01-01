pub(crate) mod circuit;
pub(crate) mod circuit_hover;
mod circuits_panel;
pub(crate) mod clashes;
pub(crate) mod drains;
mod electricity_path;
pub(crate) mod electrics;
pub(crate) mod electrics_model;
mod electrics_panel;
pub(crate) mod electrics_plan;
pub(crate) mod equipment;
pub(crate) mod floor_heating;
pub(crate) mod heat_pump;
pub(crate) mod heat_pump_model;
mod heat_pump_panel;
mod heating_layout;
mod installation_page;
pub(crate) mod overlays;
pub(crate) mod plumbing;
mod plumbing_model;
pub(crate) mod plumbing_panel;
pub(crate) mod ventilation;
pub(crate) mod ventilation_model;
pub(crate) mod ventilation_panel;
mod water_grid;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        overlays::plugin,
        heat_pump::plugin,
        floor_heating::plugin,
        ventilation::plugin,
        plumbing::plugin,
        electrics::plugin,
        electrics_plan::plugin,
        circuit_hover::plugin,
        heat_pump_panel::plugin,
        ventilation_panel::plugin,
        plumbing_panel::plugin,
        electrics_panel::plugin,
        electricity_path::plugin,
    ));
}
