use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
        price::{self, Coverage},
    },
    panel::{self, PanelButton},
    ui::{
        link::{self, Link},
        widget,
    },
};
use bevy::prelude::*;

pub(crate) fn spawn_product_header(
    panel: &mut ChildSpawnerCommands,
    kind: &str,
    product: &str,
    link: Option<&Link>,
) {
    panel::spawn_header(panel, kind, product, PanelButton::Deselect);
    if link.is_some() {
        panel.spawn(widget::spread_row()).with_children(|row| {
            row.spawn(widget::muted_text("Product page"));
            link::spawn_link(row, product, link);
        });
    }
}

pub(crate) fn spawn_price(
    panel: &mut ChildSpawnerCommands,
    installation: Installation,
    house: &House,
) {
    let Some(price) = price::of_part(Paintable::Installation(installation), house) else {
        return;
    };
    panel.spawn(widget::strong_row("Price of materials", &price.text()));
    if price.is_known() && price.coverage == Coverage::Partial {
        panel.spawn(widget::note("Some parts have no price"));
    }
}
