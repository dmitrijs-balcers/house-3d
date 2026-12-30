use crate::{
    land::{Land, offer::Offer},
    panel::{HouseTab, Page, PanelBody, PanelSystems},
    ui::{
        link,
        widget::{self, grouped},
    },
};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        fill_page
            .run_if(resource_equals(Page::House(HouseTab::Listing)))
            .in_set(PanelSystems::Details),
    );
}

fn fill_page(land: Res<Land>, offer: Res<Offer>, mut body: PanelBody) {
    let price = format!("€{}", grouped(offer.price));
    let per_meter = format!("€{:.2}", offer.price / land.parcel.area());
    let source = format!("Seller's words, updated {}.", offer.updated);
    body.fill(|panel| {
        panel.spawn((
            widget::spread_row(),
            children![widget::muted_text("Price"), widget::strong_text(&price)],
        ));
        panel.spawn(widget::value_row("Price per m²", &per_meter));
        for (name, value) in &offer.details {
            panel.spawn(widget::value_row(name, value));
        }
        let last_row = Node {
            margin: UiRect::top(px(8)),
            ..widget::spread_row()
        };
        panel.spawn(last_row).with_children(|row| {
            row.spawn(widget::small_muted_text(&source));
            link::spawn_link(row, "the listing", Some(&offer.link));
        });
    });
}
