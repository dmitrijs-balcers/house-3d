use crate::{
    house::House,
    paintable::{Finish, Paintable},
    price::{self, Coverage, Estimate},
    reveal::{Reveal, Revealed},
    roof::Roof,
    selection::Selection,
    widget,
};
use bevy::prelude::*;

const CARD_WIDTH_PIXELS: f32 = 208.0;

#[derive(Debug, PartialEq)]
struct Measure {
    label: String,
    square_meters: f32,
}

impl Measure {
    fn of(part: Paintable, house: &House) -> Option<Self> {
        let (label, square_meters) = match part {
            Paintable::Wall(number) => {
                let wall = house.walls.get(number)?;
                let one_side = wall.side_area(&house.roofs);
                match wall.lining {
                    Some(_) => ("Outer side".into(), one_side),
                    None => ("Both sides".into(), 2.0 * one_side),
                }
            }
            Paintable::Lining(number) => {
                let wall = house.walls.get(number)?;
                ("Inner side".into(), wall.side_area(&house.roofs))
            }
            Paintable::Floor(number) => ("Floor".into(), house.rooms.get(number)?.outline.area()),
            Paintable::Slab(number) => ("Top".into(), house.slabs.get(number)?.outline.area()),
            Paintable::Finish(Finish::Roof) => (
                "Sloped surface".into(),
                house.roofs.iter().map(Roof::tiled_area).sum(),
            ),
            Paintable::Finish(Finish::FlatRoof) => (
                "Flat roofs".into(),
                house.roofs.iter().map(Roof::flat_area).sum(),
            ),
            Paintable::Finish(Finish::Trim | Finish::Posts)
            | Paintable::HeatPump
            | Paintable::Ventilation => return None,
            Paintable::Finish(finish @ Finish::Frames) => openings(house, "Windows", finish),
            Paintable::Finish(finish @ Finish::Entrance) => openings(house, "Front doors", finish),
            Paintable::Finish(finish @ Finish::Doors) => openings(house, "Inside doors", finish),
        };
        Some(Self {
            label,
            square_meters,
        })
    }
}

fn openings(house: &House, name: &str, finish: Finish) -> (String, f32) {
    let openings = house.openings(finish);
    let area = openings.iter().map(|opening| opening.hole().area()).sum();
    (format!("{name} ({})", openings.len()), area)
}

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, show_measure.in_set(Reveal));
}

fn show_measure(selection: Res<Selection>, house: Option<Res<House>>, mut commands: Commands) {
    let Some(house) = house else {
        return;
    };
    let groups = match selection.0 {
        Some(_) => Vec::new(),
        None => price::of_house(&house),
    };
    let measure = selection.0.and_then(|part| Measure::of(part, &house));
    let estimate = match selection.0 {
        Some(part) => price::of_part(part, &house),
        None => Some(groups.iter().map(|(_, estimate)| *estimate).sum())
            .filter(|total: &Estimate| total.euros > 0.0),
    };
    if measure.is_none() && estimate.is_none() {
        return;
    }
    widget::spawn_card(
        &mut commands,
        Revealed,
        Node {
            bottom: px(widget::SCREEN_EDGE_PIXELS),
            right: px(widget::SCREEN_EDGE_PIXELS),
            ..default()
        },
        CARD_WIDTH_PIXELS,
        |card| {
            if let Some(measure) = &measure {
                card.spawn(widget::title("Area"));
                let area = format!("{:.1} m²", measure.square_meters);
                card.spawn(value_row(&measure.label, &area));
            }
            if measure.is_some() && estimate.is_some() {
                card.spawn(widget::separator());
            }
            if let Some(estimate) = estimate {
                fill_with_price(card, &groups, estimate);
            }
        },
    );
}

fn fill_with_price(
    card: &mut ChildSpawnerCommands,
    groups: &[(&'static str, Estimate)],
    total: Estimate,
) {
    card.spawn(widget::title("Price of materials"));
    for (name, estimate) in groups.iter().filter(|(_, estimate)| estimate.euros > 0.0) {
        card.spawn(widget::tall_value_row(name, &estimate.text()));
    }
    if !groups.is_empty() {
        card.spawn(widget::separator());
    }
    card.spawn(value_row("Total", &total.text()));
    if total.euros > 0.0 && total.coverage == Coverage::Partial {
        card.spawn(widget::muted_text("Some parts have no price"));
    }
}

fn value_row(name: &str, value: &str) -> impl Bundle {
    (
        widget::row(),
        children![widget::muted_text(name), widget::title(value)],
    )
}
