use crate::{
    house::{
        House,
        paintable::Paintable,
        price::{self, Coverage, Estimate},
        wall::WallRole,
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
            show_legend
                .in_set(PanelSystems::Details)
                .run_if(resource_exists::<House>),
        )
            .run_if(resource_equals(Page::WallTypes)),
    );
}

fn show_header(mut body: PanelBody) {
    body.fill(|panel| {
        panel::spawn_header(
            panel,
            "Wall types",
            "Each color is one type of wall",
            PanelButton::HideWallTypes,
        );
    });
}

struct RoleSummary {
    role: WallRole,
    count: usize,
    thinnest: f32,
    thickest: f32,
    price: Estimate,
}

impl RoleSummary {
    fn of(role: WallRole, house: &House) -> Option<Self> {
        let walls = || {
            house
                .walls
                .iter()
                .enumerate()
                .filter(|(_, wall)| wall.role == Some(role))
        };
        let thicknesses = || walls().map(|(_, wall)| wall.thickness());
        Some(Self {
            role,
            count: walls().count(),
            thinnest: thicknesses().reduce(f32::min)?,
            thickest: thicknesses().reduce(f32::max)?,
            price: walls()
                .filter_map(|(number, _)| price::of_part(Paintable::Wall(number), house))
                .sum(),
        })
    }

    fn size_text(&self) -> String {
        let walls = if self.count == 1 { "wall" } else { "walls" };
        let [thinnest, thickest] =
            [self.thinnest, self.thickest].map(|meters| format!("{:.0}", meters * 1000.0));
        if thinnest == thickest {
            format!("{} {walls} · {thinnest} mm", self.count)
        } else {
            format!("{} {walls} · {thinnest}–{thickest} mm", self.count)
        }
    }
}

fn show_legend(house: Res<House>, mut body: PanelBody) {
    let summaries: Vec<_> = WallRole::ALL
        .into_iter()
        .filter_map(|role| RoleSummary::of(role, &house))
        .collect();
    body.fill(|panel| {
        for summary in &summaries {
            panel.spawn(widget::separator());
            panel.spawn(name_row(summary.role));
            panel.spawn(widget::value_row(
                &summary.size_text(),
                &summary.price.text(),
            ));
        }
        if summaries.is_empty() {
            panel.spawn(widget::note("No wall of this house has a type"));
        }
        if summaries
            .iter()
            .any(|summary| summary.price.coverage == Coverage::Partial)
        {
            panel.spawn(widget::note("Some parts have no price"));
        }
    });
}

fn name_row(role: WallRole) -> impl Bundle {
    (
        widget::inline_row(),
        children![widget::dot(role.color()), widget::label(role.name())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn askersund_walls_are_summed_up_by_role() {
        let house = house::askersund();
        let summaries = WallRole::ALL.map(|role| RoleSummary::of(role, &house).unwrap());
        assert_eq!(
            summaries.each_ref().map(RoleSummary::size_text),
            [
                "8 walls · 345 mm",
                "4 walls · 170–233 mm",
                "11 walls · 140–141 mm",
                "6 walls · 100–345 mm",
            ]
        );
        let counted: usize = summaries.iter().map(|summary| summary.count).sum();
        assert_eq!(counted, house.walls.len());
        assert!(summaries.iter().all(|summary| summary.price.euros > 0.0));
    }

    #[test]
    fn missing_role_has_no_summary() {
        let house = house::parse(
            "House(name: \"Test\", walls: [
                Wall(start: (0, 0), end: (1, 0), thickness: 0.1, height: 3),
            ])",
        )
        .unwrap();
        assert!(RoleSummary::of(WallRole::Exterior, &house).is_none());
    }
}
