use crate::{
    house::{
        House,
        paintable::{Finish, Paintable},
        price::{self, Coverage},
        roof::Roof,
    },
    panel::{self, Page, PanelBody, PanelButton, PanelSystems},
    ui::widget,
};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            show_header.in_set(PanelSystems::Header),
            show_price.in_set(PanelSystems::Summary),
        )
            .run_if(resource_exists::<House>),
    );
}

fn extent(part: Paintable, house: &House) -> Option<String> {
    let (label, square_meters) = match part {
        Paintable::Wall(number) => {
            let wall = house.walls.get(number)?;
            let one_side = wall.side_area(&house.roofs);
            match wall.lining {
                Some(_) => ("Outer side", one_side),
                None => ("Both sides", 2.0 * one_side),
            }
        }
        Paintable::Lining(number) => {
            let wall = house.walls.get(number)?;
            ("Inner side", wall.side_area(&house.roofs))
        }
        Paintable::Floor(number) => ("Floor", house.rooms.get(number)?.outline.area()),
        Paintable::Slab(number) => ("Top", house.slabs.get(number)?.outline.area()),
        Paintable::Finish(Finish::Roof) => (
            "Slopes of all gable roofs",
            house.roofs.iter().map(Roof::tiled_area).sum(),
        ),
        Paintable::Finish(Finish::FlatRoof) => (
            "All flat roofs",
            house.roofs.iter().map(Roof::flat_area).sum(),
        ),
        Paintable::Finish(Finish::Ceiling) => (
            "Whole ceiling",
            house.roofs.iter().map(Roof::ceiling_area).sum(),
        ),
        Paintable::Finish(Finish::Trim) => return Some("All gable roof edges".into()),
        Paintable::Finish(Finish::Posts) => return Some("All posts".into()),
        Paintable::Finish(finish @ Finish::Frames) => {
            return Some(openings(house, "All windows", finish));
        }
        Paintable::Finish(finish @ Finish::Entrance) => {
            return Some(openings(house, "All front doors", finish));
        }
        Paintable::Finish(finish @ Finish::Doors) => {
            return Some(openings(house, "All inside doors", finish));
        }
        Paintable::Installation(_) | Paintable::Fixture(_) => return None,
    };
    Some(with_area(label, square_meters))
}

fn openings(house: &House, name: &str, finish: Finish) -> String {
    let openings = house.openings(finish);
    let area = openings.iter().map(|opening| opening.hole().area()).sum();
    with_area(&format!("{name} ({})", openings.len()), area)
}

fn with_area(label: &str, square_meters: f32) -> String {
    format!("{label}, {square_meters:.1} m²")
}

fn show_header(page: Res<Page>, house: Res<House>, mut body: PanelBody) {
    let Page::Part(part) = *page else {
        return;
    };
    if let Some((name, extent)) = part.name(&house).zip(extent(part, &house)) {
        body.fill(|panel| panel::spawn_header(panel, name, &extent, PanelButton::Deselect));
    }
}

fn show_price(page: Res<Page>, house: Res<House>, mut body: PanelBody) {
    let Page::Part(part) = *page else {
        return;
    };
    // why: an installation or appliance has its own page, which states its price itself
    if extent(part, &house).is_none() {
        return;
    }
    let Some(estimate) = price::of_part(part, &house) else {
        return;
    };
    body.fill(|panel| {
        // why: the price stands below the facts about the layers, when there are any
        if part.layers(&house).is_empty() {
            panel.spawn(widget::separator());
        }
        panel.spawn(widget::strong_row("Price of materials", &estimate.text()));
        if estimate.is_known() && estimate.coverage == Coverage::Partial {
            panel.spawn(widget::note("Some parts have no price"));
        }
    });
}
