pub(crate) mod circuit;
pub(crate) mod circuit_hover;
pub(crate) mod electrics;
pub(crate) mod electrics_card;
pub(crate) mod electrics_model;
pub(crate) mod electrics_plan;
pub(crate) mod equipment;
pub(crate) mod floor_heating;
pub(crate) mod heat_pump;
pub(crate) mod heat_pump_model;
pub(crate) mod ventilation;
pub(crate) mod ventilation_model;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        heat_pump::plugin,
        floor_heating::plugin,
        ventilation::plugin,
        electrics::plugin,
        electrics_card::plugin,
        electrics_plan::plugin,
        circuit_hover::plugin,
    ));
}
