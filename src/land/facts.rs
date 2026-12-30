use crate::{
    inspect::{
        selection::{ClickMode, Deselect},
        wall_role::WallTypes,
    },
    land::{
        Ground, Land, LandSystems,
        site::{Fit, HousePlace},
        tree::Clearing,
        tree_bar,
    },
    panel::{HouseTab, Page, PanelBody, PanelState, PanelSystems},
    ui::widget::{self, muted_text, plain_text, shown_if},
};
use bevy::{ecs::system::SystemParam, prelude::*, ui::UiSystems};

#[derive(Component)]
struct OnlyIf(Fit);

#[derive(Component, Clone, Copy)]
enum Fact {
    WallsToBoundary,
    Floor,
    SoilToDig,
    SoilToFill,
    Driveway,
    Bushes,
}

#[derive(SystemParam)]
struct Plan<'w> {
    land: Res<'w, Land>,
    ground: Res<'w, Ground>,
    place: Res<'w, HousePlace>,
    clearing: Res<'w, Clearing>,
}

impl Plan<'_> {
    fn text(&self, fact: Fact) -> String {
        match fact {
            Fact::WallsToBoundary => {
                format!("{:.1} m", self.place.walls_to_boundary(&self.land.parcel))
            }
            Fact::Floor => format!("{:.1} m", self.place.floor()),
            Fact::SoilToDig => format!("{:.0} m³", self.ground.soil.dig),
            Fact::SoilToFill => format!("{:.0} m³", self.ground.soil.fill),
            Fact::Driveway => match self.ground.driveway() {
                Some(driveway) => format!(
                    "{:.0} m, slope {:.0} %",
                    driveway.length(),
                    driveway.slope_percent().abs()
                ),
                None if self.land.survey.road_edges.is_empty() => "No road beside it".into(),
                None => "None".into(),
            },
            Fact::Bushes => format!("{} m²", self.clearing.bush_square_meters),
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            open_for_tool
                .run_if(resource_changed::<ClickMode>)
                .before(Deselect),
            fill_page
                .run_if(resource_equals(Page::House(HouseTab::Land)))
                .in_set(PanelSystems::Details),
            (state_facts, show_fit)
                .run_if(resource_exists::<HousePlace>)
                .run_if(
                    resource_exists_and_changed::<HousePlace>
                        .or_eager(resource_exists_and_changed::<Ground>)
                        .or_eager(resource_changed::<Clearing>)
                        .or_eager(any_match_filter::<Added<Fact>>),
                )
                .after(LandSystems::Drape)
                .after(PanelSystems::Details)
                .before(UiSystems::Prepare),
        ),
    );
}

fn open_for_tool(
    mode: Res<ClickMode>,
    mut state: ResMut<PanelState>,
    mut tab: ResMut<HouseTab>,
    mut wall_types: ResMut<WallTypes>,
) {
    if *mode != ClickMode::Look {
        // why: the wall types would keep the panel for themselves
        wall_types.set_if_neq(WallTypes::Hidden);
        state.set_if_neq(PanelState::Open);
        tab.set_if_neq(HouseTab::Land);
    }
}

fn fill_page(land: Res<Land>, mut body: PanelBody) {
    body.fill(|panel| {
        tree_bar::spawn_tree_bar(panel);
        panel.spawn(widget::separator());
        // why: the warning takes the row of the distance, so the rows below it stay in place
        panel.spawn((
            OnlyIf(Fit::Outside),
            widget::spread_row(),
            children![widget::warning("House crosses the boundary")],
        ));
        panel.spawn((
            OnlyIf(Fit::Inside),
            fact_row("Walls to boundary", Fact::WallsToBoundary),
        ));
        for (name, fact) in [
            ("Floor above sea", Fact::Floor),
            ("Soil to dig", Fact::SoilToDig),
            ("Soil to fill", Fact::SoilToFill),
            ("Driveway", Fact::Driveway),
            ("Bushes to clear", Fact::Bushes),
        ] {
            panel.spawn(fact_row(name, fact));
        }
        panel.spawn(widget::note(&format!(
            "Parcel {}, scan of {}",
            land.survey.parcel, land.survey.scan_year
        )));
    });
}

fn fact_row(name: &str, fact: Fact) -> impl Bundle {
    (
        widget::spread_row(),
        children![muted_text(name), (fact, plain_text(""))],
    )
}

fn state_facts(plan: Plan, mut facts: Query<(&Fact, &mut Text)>) {
    for (fact, mut text) in &mut facts {
        text.set_if_neq(Text(plan.text(*fact)));
    }
}

fn show_fit(land: Res<Land>, place: Res<HousePlace>, mut rows: Query<(&OnlyIf, &mut Node)>) {
    let fit = place.fit(&land.parcel);
    for (only_if, mut row) in &mut rows {
        row.display = shown_if(only_if.0 == fit);
    }
}
