use crate::{
    house::{
        House,
        paintable::{Installation, Paintable},
    },
    installations::{
        drains::DrainSize,
        installation_page,
        isolation::{RunId, RunRow},
        plumbing::{FixturePipes, LONGEST_WAIT_SECONDS, PipeKind, Plumbing, VENT_TO_INTAKE_METERS},
    },
    land::utilities::{self, Connections},
    panel::{self, Page, PanelBody, PanelSystems},
    ui::{details, tabs, widget},
};
use bevy::prelude::*;

const HOT_WATER_NOTE: &str = "The wait is for all cold water from the tank to the tap, at the hot water flow that LBN 221-15 gives for each fixture";
const NO_PROBLEMS_NOTE: &str = "No problems found in these checks";
const PAGE: Page = Page::Part(Paintable::Installation(Installation::Plumbing));

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) enum PlumbingTab {
    #[default]
    Summary,
    Fixtures,
    Outside,
}

pub fn plugin(app: &mut App) {
    tabs::add_tabs::<PlumbingTab>(app);
    panel::rebuild_on_change::<PlumbingTab>(app);
    app.add_systems(
        PostUpdate,
        show_page
            .in_set(PanelSystems::Details)
            .run_if(resource_equals(PAGE)),
    );
}

fn show_page(
    house: Res<House>,
    connections: Option<Res<Connections>>,
    tab: Res<PlumbingTab>,
    mut body: PanelBody,
) {
    let Some(plumbing) = &house.plumbing else {
        return;
    };
    body.fill(|panel| {
        installation_page::spawn_product_header(
            panel,
            Installation::Plumbing,
            &plumbing.name,
            plumbing.link.as_ref(),
            &house,
        );
        let shown = [
            (PlumbingTab::Summary, "Summary"),
            (PlumbingTab::Fixtures, "Fixtures"),
            (PlumbingTab::Outside, "Outside"),
        ];
        tabs::spawn_tabs(panel, *tab, &shown);
        match *tab {
            PlumbingTab::Summary => fill_with_summary(panel, plumbing, &house),
            PlumbingTab::Fixtures => fill_with_fixtures(panel, plumbing, &house),
            PlumbingTab::Outside => utilities::fill_with_outside(panel, connections.as_deref()),
        }
    });
}

fn fill_with_summary(panel: &mut ChildSpawnerCommands, plumbing: &Plumbing, house: &House) {
    details::spawn_groups(panel, &plumbing.details);
    let meters = |length: f32| format!("≈ {length:.0} m");
    details::spawn_group(
        panel,
        "In this house",
        &[
            (
                "Water pipes to fixtures",
                meters(plumbing.water_pipe_length()),
            ),
            (
                "Sewage pipes, 110 mm",
                meters(plumbing.drain_length(DrainSize::Mm110)),
            ),
            (
                "Sewage pipes, 50 mm",
                meters(plumbing.drain_length(DrainSize::Mm50)),
            ),
            ("Water entry, manifolds", plumbing.entry_price().text()),
            ("Water pipes, fittings", plumbing.water_price(house).text()),
            ("Sewage pipes, vent", plumbing.drain_price().text()),
        ],
    );
    installation_page::spawn_price(panel, Installation::Plumbing, house);
    spawn_checks(panel, plumbing, house);
}

fn spawn_checks(panel: &mut ChildSpawnerCommands, plumbing: &Plumbing, house: &House) {
    let longest_wait = plumbing
        .fixtures(house)
        .into_iter()
        .filter_map(|fixture| fixture.hot_water_seconds)
        .reduce(f32::max)
        .map(|seconds| {
            let text = format!("{seconds:.0} s of {LONGEST_WAIT_SECONDS:.0} s");
            ("Hot water from the tank", text)
        });
    let to_intake = plumbing
        .vent_to_intake(house.ventilation.as_ref())
        .map(|meters| {
            let text = format!("{meters:.1} m, at least {VENT_TO_INTAKE_METERS:.0} m");
            ("Vent to the air intake", text)
        });
    let measured: Vec<_> = longest_wait.into_iter().chain(to_intake).collect();
    details::spawn_group(panel, "Checks", &measured);
    let problems = plumbing.problems(house);
    if problems.is_empty() {
        panel.spawn(widget::note(NO_PROBLEMS_NOTE));
    }
    for problem in problems {
        panel.spawn(widget::warning_note(&problem.text()));
    }
}

fn fill_with_fixtures(panel: &mut ChildSpawnerCommands, plumbing: &Plumbing, house: &House) {
    for kind in PipeKind::ALL {
        panel.spawn((
            widget::inline_row(),
            children![widget::dot(kind.color()), widget::muted_text(kind.name())],
        ));
    }
    widget::spawn_section(panel, "Water pipes, wait for hot water");
    panel.spawn(widget::note(HOT_WATER_NOTE));
    for fixture in plumbing.fixtures(house) {
        let wait = match fixture.hot_water_seconds {
            Some(seconds) => format!("{:.0} m, {seconds:.0} s", fixture.pipe_meters),
            None => format!("{:.0} m", fixture.pipe_meters),
        };
        panel.spawn((
            RunRow(RunId::Fixture(fixture.number)),
            widget::toggle_row(widget::spread_row()),
            widget::name_and_value(&fixture.name, &wait),
        ));
    }
}

pub(crate) fn spawn_pipes(panel: &mut ChildSpawnerCommands, pipes: &FixturePipes) {
    panel
        .spawn((
            RunRow(RunId::Fixture(pipes.number)),
            widget::toggle_row(widget::inline_row()),
        ))
        .with_children(|row| {
            for kind in &pipes.kinds {
                row.spawn(widget::dot(kind.color()));
            }
            row.spawn(widget::label("Water and sewage pipes"));
        });
    let water = (
        "Water pipes".to_owned(),
        format!("{:.0} m", pipes.pipe_meters),
    );
    let wait = pipes
        .hot_water_seconds
        .map(|seconds| ("Wait for hot water".to_owned(), format!("{seconds:.0} s")));
    let drain = pipes.drain.map(|(size, meters)| {
        let name = format!("Sewage pipe, {} mm", size.millimeters());
        (name, format!("{meters:.1} m"))
    });
    for (name, value) in [Some(water), wait, drain].into_iter().flatten() {
        panel.spawn(widget::value_row(&name, &value));
    }
}
