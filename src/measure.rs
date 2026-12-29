use crate::{
    house::House,
    paintable::{Finish, Paintable},
    price::{self, Coverage, Estimate},
    roof::Roof,
    selection::{Deselect, Selection},
    widget,
};
use bevy::{
    camera::visibility::VisibilitySystems, prelude::*, ui::UiSystems, window::RequestRedraw,
};

const CARD_WIDTH_PIXELS: f32 = 208.0;

#[derive(Component)]
struct MeasureCard;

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
            Paintable::Finish(Finish::Trim | Finish::Posts) | Paintable::HeatPump => return None,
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
    app.add_systems(
        PostUpdate,
        show_measure
            .run_if(resource_changed::<Selection>.or_else(resource_exists_and_changed::<House>))
            .after(Deselect)
            .before(VisibilitySystems::VisibilityPropagate)
            .before(UiSystems::Prepare),
    );
}

fn show_measure(
    selection: Res<Selection>,
    house: Option<Res<House>>,
    previous: Query<Entity, With<MeasureCard>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // why: the backgrounds of a new card appear one frame late, and the app sleeps until input arrives
    redraw.write(RequestRedraw);
    for card in &previous {
        commands.entity(card).despawn();
    }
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
    commands
        .spawn((
            MeasureCard,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(widget::SCREEN_EDGE_PIXELS),
                right: px(widget::SCREEN_EDGE_PIXELS),
                ..default()
            },
        ))
        .with_children(|corner| {
            corner
                .spawn(widget::card(CARD_WIDTH_PIXELS))
                .with_children(|card| {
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
                });
        });
}

fn fill_with_price(
    card: &mut ChildSpawnerCommands,
    groups: &[(&'static str, Estimate)],
    total: Estimate,
) {
    card.spawn(widget::title("Price of materials"));
    for (name, estimate) in groups.iter().filter(|(_, estimate)| estimate.euros > 0.0) {
        card.spawn((
            widget::row(),
            children![widget::muted_text(name), widget::label(&estimate.text()),],
        ));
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
