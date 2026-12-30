use crate::{
    house::{
        House,
        price::{self, Cost, Coverage, Estimate, HouseCost},
    },
    land::offer::Offer,
    panel::{self, HouseTab, Page, PanelBody, PanelButton, PanelSystems},
    ui::{
        collapsible::spawn_collapsible,
        icon::Icon,
        link::{self, Link},
        widget::{self, FontSize, grouped},
    },
};
use bevy::prelude::*;

const ROW_PIXELS: f32 = 32.0;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            show_total.in_set(PanelSystems::Header),
            show_costs
                .in_set(PanelSystems::Details)
                .run_if(resource_equals(Page::House(HouseTab::Costs)))
                .run_if(resource_exists::<House>),
        ),
    );
}

fn materials(costs: &[HouseCost]) -> Estimate {
    costs.iter().map(HouseCost::estimate).sum()
}

fn total_text(materials: Estimate, offer: Option<&Offer>) -> String {
    let land = offer.map_or(0.0, |offer| offer.price);
    Estimate {
        euros: materials.euros + land,
        ..materials
    }
    .text()
}

fn show_total(
    page: Res<Page>,
    house: Option<Res<House>>,
    offer: Option<Res<Offer>>,
    mut body: PanelBody,
) {
    let total =
        house.map(|house| total_text(materials(&price::of_house(&house)), offer.as_deref()));
    match *page {
        Page::Closed => body.fill(|bar| spawn_open_button(bar, total.as_deref())),
        Page::House(_) => body.fill(|panel| match &total {
            Some(total) => {
                let content = if offer.is_some() {
                    "Materials and land, without work"
                } else {
                    "Materials, without work"
                };
                panel::spawn_header_of_size(
                    panel,
                    total,
                    content,
                    PanelButton::Close,
                    FontSize::Total,
                );
            }
            None => panel::spawn_header(
                panel,
                "No house",
                "The house cannot be opened",
                PanelButton::Close,
            ),
        }),
        Page::WallTypes | Page::Part(_) => {}
    }
}

fn spawn_open_button(bar: &mut ChildSpawnerCommands, total: Option<&str>) {
    bar.spawn((
        PanelButton::Open,
        AccessibleLabel::new(total.map_or_else(
            || "Open the panel".to_owned(),
            |total| format!("Open the panel, {total}"),
        )),
        widget::bar_button(),
    ))
    .with_children(|button| {
        if let Some(total) = total {
            button.spawn(widget::strong_text(total));
        }
        button.spawn(widget::icon(Icon::Panel));
    });
}

fn show_costs(house: Res<House>, offer: Option<Res<Offer>>, mut body: PanelBody) {
    let costs = price::of_house(&house);
    let materials = materials(&costs);
    body.fill(|panel| {
        for cost in costs.iter().filter(|cost| cost.estimate().is_known()) {
            match cost {
                HouseCost::Group { name, costs } => {
                    spawn_collapsible(panel, name, &cost.estimate().text(), |rows| {
                        fill_with_costs(rows, costs);
                    });
                }
                HouseCost::Single(cost) => {
                    panel.spawn(single_row(cost));
                }
            }
        }
        if materials.is_known() {
            panel.spawn(widget::separator());
        }
        panel.spawn(sum_row("House materials", &materials.text()));
        if let Some(offer) = offer {
            panel.spawn(sum_row("Land", &format!("€{}", grouped(offer.price))));
        }
        if materials.coverage == Coverage::Partial {
            panel.spawn(widget::note("Some parts have no price"));
        }
        if let Some(link) = &house.link {
            spawn_source(panel, &house.name, link);
        }
    });
}

fn spawn_source(panel: &mut ChildSpawnerCommands, house: &str, link: &Link) {
    panel.spawn(widget::separator());
    panel.spawn(widget::spread_row()).with_children(|row| {
        row.spawn(widget::label("Maker's page"));
        link::spawn_link(row, &format!("the page of {house}"), Some(link));
    });
}

fn fill_with_costs(rows: &mut ChildSpawnerCommands, costs: &[Cost]) {
    for cost in costs.iter().filter(|cost| cost.estimate.is_known()) {
        rows.spawn(widget::value_row(cost.name, &cost.estimate.text()));
    }
}

// why: the empty space stands for the arrow of a group, so that the names stay in line
fn single_row(cost: &Cost) -> impl Bundle {
    (
        Node {
            min_height: px(ROW_PIXELS),
            column_gap: px(6),
            flex_shrink: 0.0,
            ..widget::inline_row()
        },
        children![
            widget::icon_space(),
            (
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                children![widget::label(cost.name)],
            ),
            widget::label(&cost.estimate.text()),
        ],
    )
}

fn sum_row(name: &str, value: &str) -> impl Bundle {
    (
        widget::spread_row(),
        children![widget::label(name), widget::label(value)],
    )
}
