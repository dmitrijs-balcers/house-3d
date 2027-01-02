pub(crate) mod camera;
pub(crate) mod emphasis;
pub(crate) mod flight;
pub(crate) mod gesture;
pub(crate) mod layers;
pub(crate) mod orbit;
pub(crate) mod press;
pub(crate) mod shading;

use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_plugins((
        press::plugin,
        gesture::plugin,
        camera::plugin,
        flight::plugin,
        emphasis::plugin,
        shading::plugin,
    ));
}
