use crate::{
    debug_info::DebugInfo,
    files,
    house::{
        House, HouseFile,
        door::Doors,
        paintable::{Finish, Installation, Paintable},
        roof::Roofs,
    },
    inspect::{
        build_up::LayerNumber,
        selection::{ClickMode, Selection},
        wall_role::WallTypes,
    },
    installations::{
        circuit_hover::CircuitRow, plumbing_panel::PlumbingTab, ventilation_panel::VentilationTab,
    },
    land::{
        Land, LandFolder,
        site::{HousePlace, Site},
        tree::{ClearedPlants, LandTree},
    },
    panel::{HouseTab, Page, PanelState},
    sky::{Sky, clock::Clock, playback::Playback},
    surfaces::surface::Surface,
    ui::link::Link,
    view::camera::{PlanStyle, View},
    visual_check::{
        ASKERSUND, BALTEZERS, PROJECT_FOLDER, Report, TURAIDA, fail_on_problems, output_folder,
        picture::Picture,
        picture_path,
        stage::{Control, Opening, SIZE, Stage},
    },
};
use bevy::prelude::*;
use std::{any::type_name, collections::BTreeSet, env, fs, path::Path};

// why: runs after all other checks, as it reads what they saw and clicked
pub(super) const COVERAGE: &str = "click-every-control";
const SEEN_FOLDER: &str = "controls/seen";
const CLICKED_FOLDER: &str = "controls/clicked";
const OPENED_PAGE_FILE: &str = "opened_page";
const LEAST_HIGHLIGHTED_PIXELS: usize = 40;
const LEAST_CHANGED_PIXELS: usize = 100;
const AWAY_FROM_CONTROLS: Vec2 = Vec2::new(640.0, 500.0);
const VIEW: URect = URect {
    min: UVec2::new(0, 300),
    max: UVec2::new(780, 720),
};
const TABS: [&str; 11] = [
    "3D", "Plan", "Costs", "Land", "Listing", "Summary", "Circuits", "Unit", "Rooms", "Fixtures",
    "Outside",
];

struct Test {
    name: &'static str,
    opening: Opening,
    run: fn(&mut Stage) -> Result,
}

const TESTS: &[Test] = &[
    Test {
        name: "hover-buttons",
        opening: ASKERSUND,
        run: buttons_light_up,
    },
    Test {
        name: "click-view-tabs",
        opening: ASKERSUND,
        run: tabs_switch_the_view,
    },
    Test {
        name: "click-show-menu",
        opening: ASKERSUND,
        run: switches_of_the_show_menu,
    },
    Test {
        name: "click-debug-info",
        opening: TURAIDA,
        run: debug_info,
    },
    Test {
        name: "click-cleared-plants",
        opening: TURAIDA,
        run: switch_for_cleared_plants,
    },
    Test {
        name: "click-project-menu",
        opening: ASKERSUND,
        run: project_menu,
    },
    Test {
        name: "click-clock",
        opening: ASKERSUND,
        run: clock_controls,
    },
    Test {
        name: "click-compass",
        opening: ASKERSUND,
        run: compass,
    },
    Test {
        name: "click-help",
        opening: ASKERSUND,
        run: help,
    },
    Test {
        name: "click-panel",
        opening: ASKERSUND,
        run: panel,
    },
    Test {
        name: "click-links",
        opening: TURAIDA,
        run: links,
    },
    Test {
        name: "select-outside",
        opening: ASKERSUND,
        run: |stage| parts_are_selected(stage, Roofs::Shown),
    },
    Test {
        name: "select-inside",
        opening: ASKERSUND,
        run: |stage| parts_are_selected(stage, Roofs::Hidden),
    },
    Test {
        name: "click-finishes",
        opening: ASKERSUND,
        run: finishes,
    },
    Test {
        name: "hover-layer",
        opening: ASKERSUND,
        run: hovered_layer,
    },
    Test {
        name: "hover-circuit",
        opening: ASKERSUND,
        run: hovered_circuit,
    },
    Test {
        name: "click-installation-tabs",
        opening: ASKERSUND,
        run: installation_tabs,
    },
    Test {
        name: "click-plumbing-tabs",
        opening: ASKERSUND,
        run: plumbing_tabs,
    },
    Test {
        name: "click-land-tabs",
        opening: TURAIDA,
        run: land_tabs,
    },
    Test {
        name: "click-land-tools",
        opening: BALTEZERS,
        run: land_tools,
    },
];

fn expect(is_met: bool, problem: impl Into<String>) -> Result {
    if is_met {
        Ok(())
    } else {
        Err(problem.into().into())
    }
}

fn expect_state<R: Resource + PartialEq>(stage: &Stage, expected: &R, step: &str) -> Result {
    let found = stage.get::<R>()?;
    expect(
        found == expected,
        format!("{step:?} did not change {}", type_name::<R>()),
    )
}

// why: menus and panels change on every click, so only the view between them tells what the click did
fn view_in(picture: &Picture) -> Picture {
    picture.cropped(VIEW)
}

fn area_of(control: &Control) -> URect {
    control.area.as_urect()
}

fn hover_all(stage: &mut Stage) -> Result {
    let controls = stage.controls();
    let highlighted = controls.iter().filter(|control| {
        !control.is_checked
            && !TABS.contains(&control.name.as_str())
            && !control.name.starts_with("Time of day")
            && !control.name.starts_with("Day of the year")
    });
    for control in highlighted {
        stage.move_to(AWAY_FROM_CONTROLS)?;
        let control = stage.reach(control)?;
        let idle = stage.picture()?.cropped(area_of(&control));
        stage.point_at(&control)?;
        let hovered = stage.picture()?.cropped(area_of(&control));
        stage.move_to(AWAY_FROM_CONTROLS)?;
        let left = stage.picture()?.cropped(area_of(&control));
        let name = &control.name;
        expect(
            hovered.difference(&idle)?.changed_pixels >= LEAST_HIGHLIGHTED_PIXELS,
            format!("{name:?} looks the same under the mouse"),
        )?;
        expect(
            left.difference(&idle)?.changed_pixels == 0,
            format!("{name:?} stays lit after the mouse left"),
        )?;
    }
    Ok(())
}

fn buttons_light_up(stage: &mut Stage) -> Result {
    hover_all(stage)?;
    for menu in ["House and land", "Show", "Time and date"] {
        stage.click(menu)?;
        hover_all(stage)?;
        stage.click(menu)?;
    }
    Ok(())
}

fn tabs_switch_the_view(stage: &mut Stage) -> Result {
    stage.click("Plan")?;
    expect_state(stage, &View::Plan, "Plan")?;
    stage.click("3D")?;
    expect_state(stage, &View::Orbit, "3D")
}

fn toggle_twice<R: Resource + PartialEq>(
    stage: &mut Stage,
    name: &str,
    changed: &R,
    restored: &R,
) -> Result {
    let was_checked = stage.control(name)?.is_checked;
    let before = view_in(&stage.picture()?);
    stage.click(name)?;
    expect_state(stage, changed, name)?;
    let is_checked = stage.control(name)?.is_checked;
    expect(
        is_checked != was_checked,
        format!("the switch {name:?} did not move"),
    )?;
    let pixels = view_in(&stage.picture()?)
        .difference(&before)?
        .changed_pixels;
    expect(
        pixels >= LEAST_CHANGED_PIXELS,
        format!("{name:?} changed only {pixels} pixels of the view"),
    )?;
    stage.click(name)?;
    expect_state(stage, restored, name)
}

fn switches_of_the_show_menu(stage: &mut Stage) -> Result {
    let electrics = Selection(Some(Paintable::Installation(Installation::Electrics)));
    let plumbing = Selection(Some(Paintable::Installation(Installation::Plumbing)));
    stage.click("Show")?;
    toggle_twice(stage, "Roofs", &Roofs::Hidden, &Roofs::Shown)?;
    // why: with the roofs shown, no open door can be seen from outside
    stage.click("Roofs")?;
    toggle_twice(stage, "Open doors", &Doors::Open, &Doors::Closed)?;
    toggle_twice(stage, "Electrics", &electrics, &Selection(None))?;
    toggle_twice(stage, "Water and sewage", &plumbing, &Selection(None))?;
    toggle_twice(stage, "Wall types", &WallTypes::Shown, &WallTypes::Hidden)?;
    stage.click("Wall types")?;
    stage.click("Hide the wall types")?;
    expect_state(stage, &WallTypes::Hidden, "Hide the wall types")?;
    stage.click("Plan")?;
    stage.click("Show")?;
    toggle_twice(stage, "Textures", &PlanStyle::Textured, &PlanStyle::Drawing)
}

fn debug_info(stage: &mut Stage) -> Result {
    let name = "Debug info";
    stage.click("Show")?;
    toggle_twice(stage, name, &DebugInfo::Shown, &DebugInfo::Hidden)?;
    stage.click(name)?;
    for fact in [
        "shadow 35 m",
        "shadow 132 m",
        "shadow 500 m",
        "4096 px",
        "MSAA 4x",
        "plain",
    ] {
        expect(stage.is_shown(fact), format!("{fact:?} is not shown"))?;
    }
    stage.picture()?.save(&picture_path("seen", "debug-info"))
}

fn switch_for_cleared_plants(stage: &mut Stage) -> Result {
    let name = "Hide cleared plants";
    stage.click("Show")?;
    toggle_twice(stage, name, &ClearedPlants::Hidden, &ClearedPlants::Shown)
}

fn project_menu(stage: &mut Stage) -> Result {
    let menu = "House and land";
    for (choice, house, land) in [
        ("Maja 80", "houses/maja_80.ron", None),
        ("Turaida", "houses/maja_80.ron", Some("lands/turaida")),
        ("Baltezers", "houses/maja_80.ron", Some("lands/baltezers")),
        ("Dzidrinas", "houses/maja_80.ron", Some("lands/dzidrinas")),
        ("Askersund", "houses/askersund.ron", Some("lands/dzidrinas")),
        ("No land", "houses/askersund.ron", None),
    ] {
        let before = stage.picture()?;
        stage.click(menu)?;
        stage.click(choice)?;
        expect_state(stage, &HouseFile(house.into()), choice)?;
        expect_state(stage, &LandFolder(land.map(Into::into)), choice)?;
        expect(
            stage.app.world().contains_resource::<Land>() == land.is_some(),
            format!("{choice:?} did not load or unload the land"),
        )?;
        let pixels = view_in(&stage.picture()?)
            .difference(&view_in(&before))?
            .changed_pixels;
        expect(
            pixels >= LEAST_CHANGED_PIXELS,
            format!("{choice:?} did not change the view"),
        )?;
    }
    Ok(())
}

fn clock_controls(stage: &mut Stage) -> Result {
    let menu = "Time and date";
    stage.click(menu)?;
    let before = view_in(&stage.picture()?);
    stage.click_slider("Time of day", 0.25)?;
    let morning = *stage.get::<Clock>()?;
    expect(
        (330.0..390.0).contains(&morning.minute),
        format!("a quarter of the day is {}", morning.time_text()),
    )?;
    let pixels = view_in(&stage.picture()?)
        .difference(&before)?
        .changed_pixels;
    expect(
        pixels >= LEAST_CHANGED_PIXELS,
        "the light is the same in the morning",
    )?;
    stage.click_slider("Day of the year", 0.5)?;
    let summer = *stage.get::<Clock>()?;
    expect(
        (170..195).contains(&summer.day),
        format!("the middle of the year is {}", summer.date_text()),
    )?;

    stage.click("Play the day")?;
    expect_state(stage, &Playback::Playing, "Play the day")?;
    stage.click("Fast forward")?;
    expect_state(stage, &Playback::FastForward, "Fast forward")?;
    stage.click("Pause the day")?;
    expect_state(stage, &Playback::Paused, "Pause the day")?;
    let paused = *stage.get::<Clock>()?;
    expect(paused != summer, "the clock did not run")?;
    stage.settle()?;
    expect_state(stage, &paused, "Pause the day")?;

    if stage.control("Now").is_err() {
        stage.click(menu)?;
    }
    stage.click("Now")?;
    let (shown, now) = (*stage.get::<Clock>()?, Clock::now()?);
    let days_apart = (now.days_since_2000() - shown.days_since_2000()).abs();
    expect(
        days_apart < 0.01,
        format!("now is {} {}", shown.date_text(), shown.time_text()),
    )
}

fn compass(stage: &mut Stage) -> Result {
    let away_from_north = |stage: &mut Stage| -> Result<f32> {
        let north = stage.get::<Sky>()?.north;
        let world = stage.app.world_mut();
        let mut cameras = world.query_filtered::<&Transform, With<Camera3d>>();
        let forward = cameras.single(world)?.forward().with_y(0.0);
        Ok(forward.angle_between(north))
    };
    expect(
        away_from_north(stage)? > 0.1,
        "the view faces the north already",
    )?;
    stage.click("Turn the view to the north")?;
    expect(
        away_from_north(stage)? < 0.01,
        "the view does not face the north",
    )
}

fn help(stage: &mut Stage) -> Result {
    let hint = "Shift + right-drag";
    expect(!stage.is_shown(hint), "the help is open from the start")?;
    stage.click("Mouse and keys")?;
    expect(stage.is_shown(hint), "the help did not open")?;
    stage.click("Mouse and keys")?;
    expect(!stage.is_shown(hint), "the help did not close")
}

fn panel(stage: &mut Stage) -> Result {
    for (group, row) in [
        ("Walls", "Windows"),
        ("Slabs and floors", "Foundation"),
        ("Installations", "Heat pump"),
    ] {
        let before = stage.shown_text_count();
        stage.click(group)?;
        let unfolded = stage.shown_text_count();
        expect(
            unfolded > before,
            format!("{group:?} did not unfold rows such as {row:?}"),
        )?;
        stage.click(group)?;
        expect(
            stage.shown_text_count() == before,
            format!("{group:?} did not fold"),
        )?;
    }
    stage.click("Close the panel")?;
    expect_state(stage, &PanelState::Closed, "Close the panel")?;
    stage.click("Open the panel")?;
    expect_state(stage, &PanelState::Open, "Open the panel")
}

fn click_all_links(stage: &mut Stage) -> Result<usize> {
    let stub = Path::new(PROJECT_FOLDER).join("scripts/visual_stubs");
    let path = env::var_os("PATH").unwrap_or_default();
    // why: without the stub every link would open in the user's browser
    expect(
        env::split_paths(&path).next() == Some(stub),
        "scripts/visual_stubs does not come first in PATH, so run scripts/visual.sh",
    )?;
    let links = stage.controls();
    let mut clicked = 0;
    for control in links.iter().filter(|control| control.name == "Link") {
        let link = stage.app.world().get::<Link>(control.entity).cloned();
        let link = link.ok_or("a link has no address")?;
        fs::File::create(OPENED_PAGE_FILE)?;
        stage.click_control(control)?;
        stage.settle()?;
        let opened = fs::read_to_string(OPENED_PAGE_FILE)?;
        expect(
            !opened.is_empty() && format!("{link:?}").contains(&opened),
            format!("{link:?} opened {opened:?}"),
        )?;
        clicked += 1;
    }
    Ok(clicked)
}

fn links(stage: &mut Stage) -> Result {
    expect(click_all_links(stage)? == 1, "the maker's page has no link")?;
    stage.click("Listing")?;
    expect(click_all_links(stage)? == 1, "the listing has no link")?;
    let wall = find_part(stage, |part| {
        matches!(part, Paintable::Finish(Finish::Roof))
    })?;
    select(stage, wall)?;
    expect(click_all_links(stage)? > 1, "the layers have no links")
}

fn find_part(
    stage: &mut Stage,
    is_wanted: impl Fn(Paintable) -> bool,
) -> Result<(Paintable, Vec2)> {
    let parts = stage.parts_in_view()?;
    let found = parts.into_iter().find(|(part, _)| is_wanted(*part));
    Ok(found.ok_or("a wanted part is not in view")?)
}

fn select(stage: &mut Stage, (part, place): (Paintable, Vec2)) -> Result {
    stage.click_at(place)?;
    stage.settle()?;
    let found = stage.get::<Selection>()?.0;
    expect(
        found == Some(part),
        format!("a click on {part:?} at {place} selected {found:?}"),
    )
}

fn deselect(stage: &mut Stage) -> Result {
    stage.click("Deselect")?;
    expect_state(stage, &Selection(None), "Deselect")
}

fn parts_are_selected(stage: &mut Stage, roofs: Roofs) -> Result {
    let is_inside = roofs == Roofs::Hidden;
    stage.app.insert_resource(roofs);
    stage.settle()?;
    let parts = stage.parts_in_view()?;
    let has = |is_wanted: fn(&Paintable) -> bool| parts.iter().any(|(part, _)| is_wanted(part));
    let has_expected = if is_inside {
        has(|part| matches!(part, Paintable::Floor(_)))
            && has(|part| matches!(part, Paintable::Lining(_)))
            && has(|part| matches!(part, Paintable::Finish(Finish::Entrance)))
    } else {
        has(|part| matches!(part, Paintable::Wall(_)))
            && has(|part| matches!(part, Paintable::Slab(_)))
            && has(|part| matches!(part, Paintable::Finish(Finish::Roof)))
            && has(|part| matches!(part, Paintable::Finish(Finish::Frames)))
    };
    expect(has_expected, format!("only {parts:?} are in view"))?;
    for part in parts {
        let before = view_in(&stage.picture()?);
        select(stage, part)?;
        expect_state(stage, &Page::Part(part.0), "a click on a part")?;
        let pixels = view_in(&stage.picture()?)
            .difference(&before)?
            .changed_pixels;
        expect(
            pixels > 0 || !VIEW.contains(part.1.as_uvec2()),
            format!("the selected {:?} looks like before", part.0),
        )?;
        deselect(stage)?;
    }
    Ok(())
}

fn finishes(stage: &mut Stage) -> Result {
    let house = stage.get::<House>()?;
    let lining = (0..house.walls.len())
        .map(Paintable::Lining)
        .find(|part| part.surface(house) == Some(Surface::Plaster))
        .ok_or("no wall has plaster")?;
    let finishes = [
        Finish::Roof,
        Finish::FlatRoof,
        Finish::Frames,
        Finish::Posts,
        Finish::Doors,
    ];
    let slabs = (0..house.slabs.len()).map(Paintable::Slab);
    let parts = [Paintable::Wall(0), lining, Paintable::Floor(0)]
        .into_iter()
        .chain(slabs)
        .chain(finishes.map(Paintable::Finish));
    for part in parts {
        stage.app.insert_resource(Selection(Some(part)));
        stage.settle()?;
        let choices = part.choices(stage.get::<House>()?);
        for surface in choices {
            stage.click(surface.name())?;
            let painted = part.surface(stage.get::<House>()?);
            expect(
                painted == Some(surface),
                format!("{surface:?} on {part:?} gave {painted:?}"),
            )?;
            expect(
                stage.control(surface.name())?.is_checked,
                format!("{surface:?} is not marked as chosen"),
            )?;
        }
    }
    Ok(())
}

fn is_highlight_blue([red, green, blue]: [u8; 3]) -> bool {
    blue > 150 && blue > red.saturating_add(90) && blue > green.saturating_add(40)
}

fn hovered_layer(stage: &mut Stage) -> Result {
    let wall = find_part(stage, |part| {
        matches!(part, Paintable::Finish(Finish::Roof))
    })?;
    select(stage, wall)?;
    stage.move_to(AWAY_FROM_CONTROLS.with_y(740.0))?;
    let blue_pixels =
        |stage: &mut Stage| Ok::<_, BevyError>(view_in(&stage.picture()?).count(is_highlight_blue));
    let idle = blue_pixels(stage)?;
    let rows = stage.places_of_rows::<LayerNumber>();
    expect(rows.len() > 2, "the roof shows no layers")?;
    let mut most_blue = 0;
    for row in rows {
        stage.move_to(row)?;
        most_blue = blue_pixels(stage)?.max(most_blue);
    }
    expect(
        most_blue > idle + LEAST_CHANGED_PIXELS,
        format!("a hovered layer has {most_blue} blue pixels, and {idle} without the mouse"),
    )
}

fn hovered_circuit(stage: &mut Stage) -> Result {
    stage.click("Show")?;
    stage.click("Electrics")?;
    expect(
        stage.get::<Selection>()?.is_of(Installation::Electrics),
        "the electrics are not shown",
    )?;
    stage.click("Circuits")?;
    stage.move_to(AWAY_FROM_CONTROLS.with_y(740.0))?;
    let all = view_in(&stage.picture()?);
    let rows = stage.places_of_rows::<CircuitRow>();
    let row = *rows.first().ok_or("no circuit has a row")?;
    stage.move_to(row)?;
    let alone = view_in(&stage.picture()?).difference(&all)?.changed_pixels;
    expect(
        alone >= LEAST_CHANGED_PIXELS,
        format!("a hovered circuit changed only {alone} pixels"),
    )?;
    stage.click("Summary")?;
    expect(stage.is_shown("Checks"), "the summary did not open")
}

fn installation_tabs(stage: &mut Stage) -> Result {
    let ventilation = Paintable::Installation(Installation::Ventilation);
    stage.app.insert_resource(Selection(Some(ventilation)));
    stage.settle()?;
    stage.click("Rooms")?;
    expect_state(stage, &VentilationTab::Rooms, "Rooms")?;
    stage.click("Unit")?;
    expect_state(stage, &VentilationTab::Unit, "Unit")
}

fn plumbing_tabs(stage: &mut Stage) -> Result {
    stage.click("Show")?;
    stage.click("Water and sewage")?;
    expect(
        stage.get::<Selection>()?.is_of(Installation::Plumbing),
        "the water and sewage pipes are not shown",
    )?;
    for (name, tab, text) in [
        ("Fixtures", PlumbingTab::Fixtures, "Hot water"),
        ("Outside", PlumbingTab::Outside, "Outside"),
        ("Summary", PlumbingTab::Summary, "Checks"),
    ] {
        stage.click(name)?;
        expect_state(stage, &tab, name)?;
        expect(
            stage.is_shown(text),
            format!("{name:?} does not show {text:?}"),
        )?;
    }
    Ok(())
}

fn land_tabs(stage: &mut Stage) -> Result {
    for (name, tab, text) in [
        ("Land", HouseTab::Land, "Soil to dig"),
        ("Listing", HouseTab::Listing, "Price per m²"),
        ("Costs", HouseTab::Costs, "House materials"),
    ] {
        stage.click(name)?;
        expect_state(stage, &tab, name)?;
        expect(
            stage.is_shown(text),
            format!("{name:?} does not show {text:?}"),
        )?;
    }
    Ok(())
}

fn land_tools(stage: &mut Stage) -> Result {
    let middle = SIZE.as_vec2() / 2.0;
    stage.click("Move house")?;
    expect_state(stage, &ClickMode::MoveHouse, "Move house")?;
    let start = stage.get::<Site>()?.clone();
    let before = view_in(&stage.picture()?);
    stage.drag(MouseButton::Left, middle, middle + Vec2::new(-60.0, 30.0))?;
    let moved = stage.get::<Site>()?.clone();
    expect(
        moved.position.distance(start.position) > 1.0,
        "the drag did not move the house",
    )?;
    let pixels = view_in(&stage.picture()?)
        .difference(&before)?
        .changed_pixels;
    expect(pixels >= LEAST_CHANGED_PIXELS, "the land did not follow")?;

    let floor = |stage: &Stage| Ok::<_, BevyError>(stage.get::<HousePlace>()?.floor());
    for (name, degrees) in [("Turn right", 5.0), ("Turn left", -5.0)] {
        let before = stage.get::<Site>()?.rotation;
        stage.click(name)?;
        let turned = (stage.get::<Site>()?.rotation - before).rem_euclid(360.0);
        expect(
            (turned - f32::rem_euclid(degrees, 360.0)).abs() < 0.01,
            format!("{name:?} turned the house by {turned}°"),
        )?;
    }
    for (name, meters) in [("Raise the floor", 0.1), ("Lower the floor", -0.1)] {
        let before = floor(stage)?;
        stage.click(name)?;
        let raised = floor(stage)? - before;
        expect(
            (raised - meters).abs() < 0.001,
            format!("{name:?} moved the floor by {raised} m"),
        )?;
    }
    expect(
        stage.get::<Site>()?.floor.is_some(),
        "the floor has no fixed height",
    )?;
    stage.click("Auto")?;
    expect(
        stage.get::<Site>()?.floor.is_none(),
        "the floor does not follow the ground",
    )?;

    stage.click("Driveway")?;
    expect_state(stage, &ClickMode::ChooseEntry, "Driveway")?;
    let entry = stage.get::<Site>()?.driveway_entry;
    stage.click_at(Vec2::new(300.0, 200.0))?;
    stage.settle()?;
    expect(
        stage.get::<Site>()?.driveway_entry != entry,
        "the click did not move the driveway",
    )?;

    stage.click("Trees")?;
    expect_state(stage, &ClickMode::EditTrees, "Trees")?;
    let whole = stage.get::<Site>()?.clone();
    let trees = stage.places_of::<LandTree>()?;
    let (_, tree) = *trees.first().ok_or("no tree is in view")?;
    stage.click_at(tree)?;
    stage.settle()?;
    expect(
        stage.get::<Site>()?.gone_trees.len() == whole.gone_trees.len() + 1,
        "the clicked tree is not gone",
    )?;
    stage.click("Undo")?;
    expect_state(stage, &whole, "Undo")?;
    stage.click("Select")?;
    expect_state(stage, &ClickMode::Look, "Select")
}

fn save_names(folder: &str, test: &str, names: &BTreeSet<String>) -> Result {
    let folder = output_folder().join(folder);
    fs::create_dir_all(&folder)?;
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    files::replace_file(&folder.join(test), &names.join("\n"))?;
    Ok(())
}

fn read_names(folder: &str) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for test in TESTS {
        let path = output_folder().join(folder).join(test.name);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("{:?} left no list of controls: {error}", test.name))?;
        names.extend(text.lines().map(str::to_owned));
    }
    Ok(names)
}

fn run_test(test: &Test) -> Result {
    let mut stage = Stage::open(test.opening)?;
    let result = (test.run)(&mut stage);
    save_names(SEEN_FOLDER, test.name, &stage.seen_controls)?;
    save_names(CLICKED_FOLDER, test.name, &stage.clicked_controls)?;
    if let Err(error) = result {
        let path = picture_path("failed", test.name);
        stage.picture()?.save(&path)?;
        return Err(format!("{}, see {}", error.to_string().trim(), path.display()).into());
    }
    fail_on_problems(&mut stage)
}

// why: a new button must get its own test instead of being missed
fn check_coverage() -> Result {
    let seen = read_names(SEEN_FOLDER)?;
    let clicked = read_names(CLICKED_FOLDER)?;
    let missed: Vec<_> = seen.difference(&clicked).collect();
    expect(missed.is_empty(), format!("no test clicks {missed:?}"))
}

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    TESTS.iter().map(|test| test.name)
}

pub(super) fn check(report: &mut Report, name: &str) {
    for test in TESTS.iter().filter(|test| test.name == name) {
        report.check(test.name, || run_test(test));
    }
    if name == COVERAGE {
        report.check(COVERAGE, check_coverage);
    }
}
