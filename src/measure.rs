use crate::{
    house::House,
    opening::{DoorKind, Opening},
    paintable::{Finish, Paintable},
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
            Paintable::Finish(Finish::Trim | Finish::Posts) => return None,
            Paintable::Finish(Finish::Frames) => openings(house, "Windows", |opening| {
                matches!(opening, Opening::Window { .. })
            }),
            Paintable::Finish(Finish::Entrance) => openings(house, "Front doors", |opening| {
                matches!(
                    opening,
                    Opening::Door {
                        kind: DoorKind::Entrance,
                        ..
                    }
                )
            }),
            Paintable::Finish(Finish::Doors) => openings(house, "Inside doors", |opening| {
                matches!(
                    opening,
                    Opening::Door {
                        kind: DoorKind::Interior,
                        ..
                    }
                )
            }),
        };
        Some(Self {
            label,
            square_meters,
        })
    }
}

fn openings(house: &House, name: &str, is_counted: impl Fn(&Opening) -> bool) -> (String, f32) {
    let areas: Vec<f32> = house
        .walls
        .iter()
        .flat_map(|wall| wall.check_openings(&house.roofs).fitting)
        .filter(is_counted)
        .map(|opening| opening.hole().area())
        .collect();
    (format!("{name} ({})", areas.len()), areas.iter().sum())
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
    let Some(measure) = house
        .zip(selection.0)
        .and_then(|(house, part)| Measure::of(part, &house))
    else {
        return;
    };
    commands.spawn((
        MeasureCard,
        Node {
            position_type: PositionType::Absolute,
            bottom: px(widget::SCREEN_EDGE_PIXELS),
            right: px(widget::SCREEN_EDGE_PIXELS),
            ..default()
        },
        children![(
            widget::card(CARD_WIDTH_PIXELS),
            children![
                widget::title("Area"),
                (
                    widget::row(),
                    children![
                        widget::muted_text(&measure.label),
                        widget::title(&format!("{:.1} m²", measure.square_meters)),
                    ],
                ),
            ],
        )],
    ));
}
