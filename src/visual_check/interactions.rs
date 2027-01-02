use crate::{
    debug_info::DebugInfo,
    files,
    house::{
        House, HouseFile,
        door::Doors,
        opening,
        paintable::{Finish, Installation, Paintable},
        roof::Roofs,
    },
    inspect::{
        build_up::LayerNumber,
        reveal::Revealed,
        selection::{ClickMode, Selection},
        wall_role::WallTypes,
    },
    installations::{
        fixture_runs,
        isolation::{Isolation, PinnedRun, RunRow},
        overlays::Overlays,
        plumbing_panel::PlumbingTab,
        ventilation_panel::VentilationTab,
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
    view::{
        camera::{PlanStyle, View},
        orbit::Orbit,
        press,
    },
    visual_check::{
        ASKERSUND, BALTEZERS, MAJA_80, PROJECT_FOLDER, Report, TURAIDA, fail_on_problems,
        output_folder,
        picture::Picture,
        picture_path, scenes,
        stage::{Control, GRIPS, Grip, Opening, SIZE, Stage},
        wander,
    },
};
use bevy::{input::ButtonState, picking::hover::HoverMap, prelude::*, window::SystemCursorIcon};
use std::{any::type_name, collections::BTreeSet, env, fs, ops::Range, path::Path};

// why: runs after all other checks, as it reads what they saw and clicked
pub(super) const COVERAGE: &str = "click-every-control";
const SEEN_FOLDER: &str = "controls/seen";
const CLICKED_FOLDER: &str = "controls/clicked";
const OPENED_PAGE_FILE: &str = "opened_page";
const LEAST_HIGHLIGHTED_PIXELS: usize = 40;
const LEAST_CHANGED_PIXELS: usize = 100;
const MOST_PIXELS_APART: f32 = 0.5;
// why: where two cables touch at a crossing, the one drawn later shows, and drawing them anew changes the order
const MOST_TIED_PIXELS: usize = 10;
const BELOW_CEILINGS_METERS: f32 = 2.6;
const AWAY_FROM_CONTROLS: Vec2 = Vec2::new(640.0, 500.0);
const VIEW: URect = URect {
    min: UVec2::new(0, 300),
    max: UVec2::new(780, 720),
};
// why: a wall fills the window up to the panel, and its cables may all be at one end
const WALL_VIEW: URect = URect {
    min: VIEW.min,
    max: UVec2::new(960, 720),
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
        name: "keep-overlays",
        opening: ASKERSUND,
        run: overlays_stay_on,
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
        name: "click-fit",
        opening: ASKERSUND,
        run: whole_house,
    },
    Test {
        name: "double-click",
        opening: ASKERSUND,
        run: double_clicks_fly_to_their_point,
    },
    Test {
        name: "zoom-into-house",
        opening: ASKERSUND,
        run: zooms_lead_into_the_house_and_out,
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
        name: "drag-view",
        opening: ASKERSUND,
        run: drags_move_the_view,
    },
    Test {
        name: "drag-plan",
        opening: ASKERSUND,
        run: drags_pan_the_plan,
    },
    Test {
        name: "click-wall-view",
        opening: ASKERSUND,
        run: wall_from_the_front,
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
        name: "hover-part",
        opening: ASKERSUND,
        run: hovered_part,
    },
    Test {
        name: "hover-circuit",
        opening: ASKERSUND,
        run: hovered_circuit,
    },
    Test {
        name: "pin-circuit",
        opening: ASKERSUND,
        run: pinned_circuit,
    },
    Test {
        name: "pin-pipes",
        opening: ASKERSUND,
        run: pinned_pipes,
    },
    Test {
        name: "select-fixture",
        opening: ASKERSUND,
        run: fixtures_with_water,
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
    Test {
        name: "undo",
        opening: BALTEZERS,
        run: edits_are_undone,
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

fn expect_unchanged<R: Resource + PartialEq>(stage: &Stage, before: &R, step: &str) -> Result {
    let found = stage.get::<R>()?;
    expect(
        found == before,
        format!("{step} changed {}", type_name::<R>()),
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
    stage.click("Show")?;
    toggle_twice(stage, "Roofs", &Roofs::Hidden, &Roofs::Shown)?;
    // why: with the roofs shown, no open door can be seen from outside
    stage.click("Roofs")?;
    toggle_twice(stage, "Open doors", &Doors::Open, &Doors::Closed)?;
    for (name, installation) in [
        ("Electrics", Installation::Electrics),
        ("Water and sewage", Installation::Plumbing),
        ("Heating", Installation::HeatPump),
        ("Ventilation", Installation::Ventilation),
    ] {
        toggle_twice(stage, name, &overlays(&[installation]), &overlays(&[]))?;
        expect_state(stage, &Selection(None), name)?;
    }
    toggle_twice(stage, "Wall types", &WallTypes::Shown, &WallTypes::Hidden)?;
    stage.click("Wall types")?;
    stage.click("Hide the wall types")?;
    expect_state(stage, &WallTypes::Hidden, "Hide the wall types")?;
    stage.click("Plan")?;
    stage.click("Show")?;
    let plumbing = overlays(&[Installation::Plumbing]);
    toggle_twice(stage, "Water and sewage", &plumbing, &overlays(&[]))?;
    toggle_twice(stage, "Textures", &PlanStyle::Textured, &PlanStyle::Drawing)
}

fn overlays(installations: &[Installation]) -> Overlays {
    Overlays(installations.iter().copied().collect())
}

fn overlays_stay_on(stage: &mut Stage) -> Result {
    let both = overlays(&[Installation::Plumbing, Installation::Electrics]);
    let electrics = Selection::of(Installation::Electrics);
    stage.press_key(KeyCode::KeyU)?;
    expect_state(stage, &Selection::of(Installation::Plumbing), "U")?;
    let pipes = stage.count::<Revealed>();
    expect(pipes > 0, "U draws no pipes")?;
    stage.press_key(KeyCode::KeyE)?;
    expect_state(stage, &electrics, "E")?;
    expect_state(stage, &both, "E")?;
    let drawn = stage.count::<Revealed>();
    expect(drawn > pipes, "E draws no cables")?;

    let wall = find_part(stage, |part| matches!(part, Paintable::Wall(_)))?;
    select(stage, wall)?;
    expect_unchanged(stage, &both, "a click on a wall")?;
    stage.press_key(KeyCode::KeyH)?;
    stage.leave_window()?;
    expect_state(stage, &Roofs::Hidden, "H")?;
    expect_state(stage, &Selection(None), "H")?;
    expect_unchanged(stage, &both, "H")?;
    expect(
        stage.count::<Revealed>() == drawn,
        "the pipes and cables are not the same after a click on a wall and H",
    )?;
    let before = view_in(&stage.picture()?);

    stage.click("Plan")?;
    expect_unchanged(stage, &both, "Plan")?;
    let with_cables = stage.picture()?;
    stage.press_key(KeyCode::KeyE)?;
    expect_state(stage, &overlays(&[Installation::Plumbing]), "E")?;
    let pipes = stage.count::<Revealed>();
    expect(pipes > 0, "the plan draws no water pipes")?;
    let cables = with_cables.difference(&stage.picture()?)?.changed_pixels;
    expect(
        cables >= LEAST_CHANGED_PIXELS,
        "the plan does not show the electrics",
    )?;
    let with_pipes = view_in(&stage.picture()?);
    stage.press_key(KeyCode::KeyU)?;
    expect_state(stage, &overlays(&[]), "U in the plan")?;
    expect(stage.count::<Revealed>() == 0, "U leaves pipes in the plan")?;
    expect_other_view(stage, &with_pipes, "U in the plan")?;
    stage.press_key(KeyCode::KeyU)?;
    expect_same_view(stage, &with_pipes, "U twice in the plan")?;
    stage.press_key(KeyCode::KeyE)?;
    expect_state(stage, &electrics, "E")?;
    stage.click("3D")?;
    expect_state(stage, &electrics, "3D")?;
    expect_unchanged(stage, &both, "3D")?;
    stage.press_key(KeyCode::Escape)?;
    expect_state(stage, &Selection(None), "Escape")?;
    expect_unchanged(stage, &both, "Escape")?;
    let changed = view_in(&stage.picture()?)
        .difference(&before)?
        .changed_pixels;
    expect(
        changed <= MOST_TIED_PIXELS,
        format!("{changed} pixels differ after the plan and back"),
    )?;

    stage.press_key(KeyCode::KeyU)?;
    stage.press_key(KeyCode::KeyE)?;
    stage.press_key(KeyCode::Escape)?;
    expect_state(stage, &overlays(&[]), "U and E")?;
    expect(
        stage.count::<Revealed>() == 0,
        "pipes or cables are left after both were turned off",
    )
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

fn shown_house(stage: &mut Stage) -> Result<Rect> {
    let house = stage.get::<House>()?;
    let size = house.bounds().ok_or("the house has no walls")?.size();
    let bounds = Rect::from_center_size(Vec2::ZERO, size);
    let heights = [0.0, house.top()];
    let world = stage.app.world_mut();
    let mut cameras = world.query::<(&Camera, &GlobalTransform)>();
    let (camera, transform) = cameras.single(world)?;
    let mut shown = Rect::EMPTY;
    for x in [bounds.min.x, bounds.max.x] {
        for z in [bounds.min.y, bounds.max.y] {
            for height in heights {
                let place = camera
                    .world_to_viewport(transform, Vec3::new(x, height, z))
                    .map_err(|error| format!("a corner of the house is not shown: {error:?}"))?;
                shown = shown.union_point(place);
            }
        }
    }
    Ok(shown)
}

fn expect_whole_house(stage: &mut Stage, right_edge: f32, step: &str) -> Result {
    const LEAST_SHARE: f32 = 0.6;
    let shown = shown_house(stage)?;
    let free = Rect::new(0.0, 0.0, right_edge, SIZE.as_vec2().y);
    expect(
        free.contains(shown.min) && free.contains(shown.max),
        format!("{step} shows the house in {shown:?}, which is not within {free:?}"),
    )?;
    let share = (shown.size() / free.size()).max_element();
    expect(
        share > LEAST_SHARE,
        format!("{step} shows the house too small, in {shown:?}"),
    )
}

fn whole_house(stage: &mut Stage) -> Result {
    let button = "Show everything";
    let right_edge = SIZE.as_vec2().x;
    let panel_left = stage.control("Walls")?.area.min.x;
    for tab in ["3D", "Plan"] {
        stage.click(tab)?;
        stage.drag(
            Grip::Right,
            AWAY_FROM_CONTROLS,
            AWAY_FROM_CONTROLS + Vec2::new(250.0, -150.0),
        )?;
        stage.zoom_in(5.0)?;
        let before = camera(stage)?;
        stage.click(button)?;
        let fitted = camera(stage)?;
        expect(fitted != before, format!("{button:?} did nothing in {tab}"))?;
        expect_whole_house(stage, panel_left, button)?;

        // why: over the bar with the button the wheel would not zoom
        stage.move_to(AWAY_FROM_CONTROLS)?;
        stage.zoom_in(-5.0)?;
        expect(camera(stage)? != fitted, "the wheel did not zoom")?;
        stage.press_key(KeyCode::KeyA)?;
        expect_whole_house(stage, panel_left, "A")?;
        let beside_panel = shown_house(stage)?;

        stage.click("Close the panel")?;
        stage.press_key(KeyCode::KeyA)?;
        expect_whole_house(stage, right_edge, "A without the panel")?;
        let shown = shown_house(stage)?;
        expect(
            shown.center().x > beside_panel.center().x + 50.0,
            format!("A does not use the place of the closed panel: {shown:?}"),
        )?;
        stage.click("Open the panel")?;
    }
    Ok(())
}

fn double_clicks_fly_to_their_point(stage: &mut Stage) -> Result {
    // why: the first click puts the layers of the wall in its place, and the second may find a deeper one
    const MOST_PIXELS_FROM_MIDDLE: f32 = 80.0;
    const CLOSE_METERS: Range<f32> = 5.0..7.0;
    let (part, place) = find_part(stage, |part| matches!(part, Paintable::Wall(_)))?;
    let point = point_under(stage, place)?;
    let before = camera(stage)?;
    stage.double_click_at(place)?;
    expect_state(stage, &Selection(Some(part)), "a double-click")?;
    let after = camera(stage)?;
    let meters = after.translation.distance(point);
    expect(
        CLOSE_METERS.contains(&meters) && !has_turned(before, after),
        format!("a double-click moved the camera from {before:?} to {after:?}"),
    )?;
    let shown = shown_at(stage, point)?;
    expect(
        shown.distance(SIZE.as_vec2() / 2.0) < MOST_PIXELS_FROM_MIDDLE,
        format!("a double-click brought its point to {shown}"),
    )?;
    deselect(stage)?;
    stage.click("Plan")?;
    let shown = shown_at(stage, point)?;
    expect(
        Rect::from_corners(Vec2::ZERO, SIZE.as_vec2()).contains(shown),
        format!("the plan shows the point of a double-click at {shown}"),
    )?;
    stage.click("3D")?;
    stage.click("Turn the view to the north")?;
    let north = camera(stage)?;
    expect(
        has_turned(after, north) && north.translation.distance(point) < 2.0 * CLOSE_METERS.end,
        format!("the compass moved the camera from {after:?} to {north:?}"),
    )?;
    stage.click("Plan")?;
    let place = AWAY_FROM_CONTROLS - Vec2::new(150.0, 120.0);
    let point = plan_point_at(stage, place)?;
    stage.double_click_at(place)?;
    expect_shown_at(stage, point, SIZE.as_vec2() / 2.0, "a double-click")
}

fn orbit(stage: &mut Stage) -> Result<Mut<'_, Orbit>> {
    let world = stage.app.world_mut();
    Ok(world.query::<&mut Orbit>().single_mut(world)?)
}

fn window_in_view(stage: &mut Stage) -> Result<Vec2> {
    const MOST_METERS_FROM_GLASS: f32 = 0.3;
    let house = stage.get::<House>()?;
    let center = Vec3::new(house.center().x, 0.0, house.center().y);
    let mut windows = Vec::new();
    for wall in &house.walls {
        for opening in wall.check_openings(&house.roofs).fitting {
            if let opening::Opening::Window { .. } = opening {
                let middle = opening.hole().bounds().center().extend(0.0);
                windows.push(wall.transform() * middle - center);
            }
        }
    }
    for window in windows {
        let Ok(place) = shown_at(stage, window) else {
            continue;
        };
        if point_under(stage, place).is_ok_and(|hit| hit.distance(window) < MOST_METERS_FROM_GLASS)
        {
            return Ok(place);
        }
    }
    Err("no window is in view".into())
}

fn is_camera_in_house(stage: &mut Stage) -> Result<bool> {
    let eye = camera(stage)?.translation;
    let house = stage.get::<House>()?;
    let bounds = house.bounds().ok_or("the house has no walls")?;
    Ok(eye.y < BELOW_CEILINGS_METERS && bounds.contains(eye.xz() + house.center()))
}

// why: one line per frame, as a wheel sends them
fn scroll_until(
    stage: &mut Stage,
    lines: f32,
    is_reached: fn(&mut Stage) -> Result<bool>,
) -> Result {
    const MOST_STEPS: usize = 90;
    for _ in 0..MOST_STEPS {
        if is_reached(stage)? {
            return stage.settle();
        }
        stage.scroll(lines)?;
        stage.update()?;
    }
    let eye = camera(stage)?.translation;
    Err(format!("the camera got stuck at {eye} while scrolling by {lines} lines").into())
}

fn camera_works_inside(stage: &mut Stage) -> Result {
    const MOST_METERS_APART: f32 = 0.001;
    const MOST_METERS_TO_LAYERS: f32 = 0.5;
    let before_drags = *orbit(stage)?;
    let middle = SIZE.as_vec2() / 2.0;
    let beside = middle + Vec2::new(-150.0, 80.0);
    for (grip, is_expected) in [
        (Grip::Right, has_turned as fn(_, _) -> _),
        (Grip::Left, has_panned),
    ] {
        let before = camera(stage)?;
        // why: close to a wall a short pan is only a few centimeters
        let way = Vec2::X * 300.0;
        let point = point_under(stage, middle)?;
        stage.drag(grip, middle, middle + way)?;
        expect_shown_at(stage, point, middle + way, &format!("a drag with {grip:?}"))?;
        let after = camera(stage)?;
        expect(
            is_expected(before, after),
            format!("{grip:?} moved the camera from {before:?} to {after:?}"),
        )?;
    }

    let before = camera(stage)?;
    for _ in 0..2 {
        stage.press_key(KeyCode::KeyP)?;
    }
    let after = camera(stage)?;
    expect(
        after.translation.distance(before.translation) < MOST_METERS_APART
            && !has_turned(before, after),
        format!("the plan and back moved the camera from {before:?} to {after:?}"),
    )?;

    let point = point_under(stage, beside)?;
    let farthest = before.translation.distance(point).max(1.0) + MOST_METERS_TO_LAYERS;
    stage.double_click_at(beside)?;
    let focused = camera(stage)?;
    expect(
        focused.translation != before.translation
            && !has_turned(before, focused)
            && focused.translation.distance(point) < farthest,
        format!("a double-click moved the camera from {before:?} to {focused:?}"),
    )?;
    deselect(stage)?;
    *orbit(stage)? = before_drags;
    stage.settle()
}

fn zooms_lead_into_the_house_and_out(stage: &mut Stage) -> Result {
    let (_, wall) = find_part(stage, |part| matches!(part, Paintable::Wall(_)))?;
    // why: a line through the ridge would leave the house again on the other side, without a room in between
    let roof = shown_at(stage, Vec3::ZERO)?;
    let on_roof = point_under(stage, roof)?;
    expect(
        on_roof.y > BELOW_CEILINGS_METERS,
        format!("no roof covers the middle of the house, but {on_roof}"),
    )?;
    let window = window_in_view(stage)?;
    let start = *orbit(stage)?;
    for (name, place) in [("wall", wall), ("window", window), ("roof", roof)] {
        *orbit(stage)? = start;
        stage.settle()?;
        stage.move_to(place)?;
        scroll_until(stage, 1.0, is_camera_in_house)
            .map_err(|error| format!("through the {name}: {error}"))?;
        let picture = picture_path("seen", &format!("zoomed-through-{name}"));
        stage.picture()?.save(&picture)?;

        camera_works_inside(stage).map_err(|error| format!("behind the {name}: {error}"))?;

        stage.move_to(place)?;
        scroll_until(stage, -1.0, |stage| Ok(!is_camera_in_house(stage)?))
            .map_err(|error| format!("out from behind the {name}: {error}"))?;
        expect_unchanged(stage, &Selection(None), "zooming")?;
    }
    Ok(())
}

fn help(stage: &mut Stage) -> Result {
    let hint = "Right-drag";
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
        stage.leave_window()?;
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

fn camera(stage: &mut Stage) -> Result<Transform> {
    let world = stage.app.world_mut();
    let mut cameras = world.query_filtered::<&Transform, With<Camera3d>>();
    Ok(*cameras.single(world)?)
}

fn has_turned(before: Transform, after: Transform) -> bool {
    before.rotation.angle_between(after.rotation) > 0.01
}

fn has_panned(before: Transform, after: Transform) -> bool {
    !has_turned(before, after) && before.translation.distance(after.translation) > 0.1
}

fn expect_same_camera(stage: &mut Stage, before: Transform, step: &str) -> Result {
    let after = camera(stage)?;
    expect(
        after == before,
        format!("{step} moved the camera from {before:?} to {after:?}"),
    )
}

fn point_under(stage: &mut Stage, place: Vec2) -> Result<Vec3> {
    stage.move_to(place)?;
    let hit = press::nearest_hit(stage.get::<HoverMap>()?);
    hit.ok_or_else(|| format!("nothing is under the mouse at {place}").into())
}

fn shown_at(stage: &mut Stage, point: Vec3) -> Result<Vec2> {
    let world = stage.app.world_mut();
    let mut cameras = world.query::<(&Camera, &GlobalTransform)>();
    let (camera, transform) = cameras.single(world)?;
    Ok(camera
        .world_to_viewport(transform, point)
        .map_err(|error| format!("the point {point} is not in the picture: {error:?}"))?)
}

fn expect_shown_at(stage: &mut Stage, point: Vec3, place: Vec2, step: &str) -> Result {
    let shown = shown_at(stage, point)?;
    expect(
        shown.distance(place) < MOST_PIXELS_APART,
        format!("{step} moved the point under the mouse to {shown} instead of {place}"),
    )
}

// why: the drawing may have nothing for the mouse to find, and seen from above every depth is the same
fn plan_point_at(stage: &mut Stage, place: Vec2) -> Result<Vec3> {
    const BELOW_CAMERA_METERS: f32 = 10.0;
    let world = stage.app.world_mut();
    let mut cameras = world.query::<(&Camera, &GlobalTransform)>();
    let (camera, transform) = cameras.single(world)?;
    let ray = camera
        .viewport_to_world(transform, place)
        .map_err(|error| format!("{place} is not in the plan: {error:?}"))?;
    Ok(ray.get_point(BELOW_CAMERA_METERS))
}

fn zoom_around(stage: &mut Stage, point: Vec3, place: Vec2) -> Result {
    stage.move_to(place)?;
    for lines in [3.0, -5.0, 2.0] {
        let before = camera(stage)?;
        stage.zoom_in(lines)?;
        expect_shown_at(stage, point, place, &format!("a zoom by {lines} lines"))?;
        expect(
            camera(stage)? != before,
            format!("a zoom by {lines} lines did nothing"),
        )?;
    }
    Ok(())
}

fn drag_from_card(stage: &mut Stage) -> Result {
    let card = stage.control("House and land")?.area.center();
    let before = camera(stage)?;
    for grip in GRIPS {
        stage.drag(grip, card, AWAY_FROM_CONTROLS)?;
        expect_same_camera(stage, before, &format!("a drag from a card with {grip:?}"))?;
    }
    Ok(())
}

// why: the same part is under the cursor at the end, so Bevy sends a click after this drag
fn drag_there_and_back(stage: &mut Stage, place: Vec2) -> Result {
    stage.move_to(place)?;
    stage.press(MouseButton::Left, ButtonState::Pressed)?;
    for pixels in [Vec2::X, Vec2::NEG_X] {
        stage.drag_by(pixels * 60.0)?;
        stage.update()?;
    }
    stage.press(MouseButton::Left, ButtonState::Released)?;
    stage.settle()
}

fn drags_move_the_view(stage: &mut Stage) -> Result {
    let wall = |stage: &mut Stage| find_part(stage, |part| matches!(part, Paintable::Wall(_)));
    let way = Vec2::new(60.0, 20.0);
    for (grip, is_expected) in [
        (Grip::Left, has_panned as fn(_, _) -> _),
        (Grip::ShiftAndLeft, has_panned),
        (Grip::Middle, has_panned),
        (Grip::Right, has_turned),
        (Grip::ShiftAndRight, has_panned),
    ] {
        let (_, place) = wall(stage)?;
        let point = point_under(stage, place)?;
        let before = camera(stage)?;
        stage.drag(grip, place, place + way)?;
        expect_shown_at(stage, point, place + way, &format!("a drag with {grip:?}"))?;
        let after = camera(stage)?;
        expect(
            is_expected(before, after),
            format!("{grip:?} moved the camera from {before:?} to {after:?}"),
        )?;
        expect_unchanged(stage, &Selection(None), &format!("a drag with {grip:?}"))?;
        stage.drag(grip, place + way, place)?;
    }
    let (_, place) = wall(stage)?;
    let point = point_under(stage, place)?;
    zoom_around(stage, point, place)?;
    let (_, place) = wall(stage)?;
    drag_there_and_back(stage, place)?;
    expect_unchanged(stage, &Selection(None), "a drag from a wall and back")?;
    drag_from_card(stage)?;
    expect_unchanged(stage, &Selection(None), "a drag from a card")?;

    let before = camera(stage)?;
    let half_way = Vec2::X * 450.0;
    let start = AWAY_FROM_CONTROLS;
    stage.drag(Grip::Right, start, start - 2.0 * half_way)?;
    expect(
        has_turned(before, camera(stage)?),
        "a drag out of the window did not turn the camera",
    )?;
    for _ in 0..2 {
        stage.drag(Grip::Right, start, start + half_way)?;
    }
    let after = camera(stage)?;
    expect(
        !has_turned(before, after),
        format!("a drag out of the window lost a part of its way: {before:?} became {after:?}"),
    )?;
    expect_unchanged(stage, &Selection(None), "a drag out of the window")?;

    let part = wall(stage)?;
    let before = camera(stage)?;
    stage.move_to(part.1)?;
    stage.press(MouseButton::Left, ButtonState::Pressed)?;
    stage.drag_by(Vec2::new(2.0, -2.0))?;
    stage.press(MouseButton::Left, ButtonState::Released)?;
    stage.settle()?;
    expect_state(stage, &Selection(Some(part.0)), "a click that shakes")?;
    expect_same_camera(stage, before, "a click that shakes")?;
    deselect(stage)?;

    stage.move_to(AWAY_FROM_CONTROLS)?;
    let before = camera(stage)?;
    stage.pinch(0.5)?;
    let after = camera(stage)?;
    expect(
        after.translation.length() < before.translation.length(),
        "a pinch did not zoom in",
    )
}

fn drags_pan_the_plan(stage: &mut Stage) -> Result {
    stage.click("Plan")?;
    flat_view_zooms_and_pans(stage)
}

fn flat_view_zooms_and_pans(stage: &mut Stage) -> Result {
    let middle = AWAY_FROM_CONTROLS;
    let beside = middle - Vec2::new(150.0, 120.0);
    let point = plan_point_at(stage, beside)?;
    zoom_around(stage, point, beside)?;
    let way = Vec2::new(60.0, 20.0);
    for grip in GRIPS {
        let point = plan_point_at(stage, middle)?;
        let before = camera(stage)?;
        stage.drag(grip, middle, middle + way)?;
        expect_shown_at(stage, point, middle + way, &format!("a drag with {grip:?}"))?;
        let after = camera(stage)?;
        expect(
            has_panned(before, after),
            format!("{grip:?} moved the camera from {before:?} to {after:?}"),
        )?;
        expect_unchanged(stage, &Selection(None), &format!("a drag with {grip:?}"))?;
    }
    drag_from_card(stage)
}

fn open_front_view(stage: &mut Stage, part: Paintable) -> Result<View> {
    set_selection(stage, Selection(Some(part)))?;
    stage.click("Front view")?;
    stage.move_to(AWAY_FROM_CONTROLS)?;
    expect_state(stage, &Selection(None), "Front view")?;
    let view = *stage.get::<View>()?;
    expect(
        matches!(view, View::Wall { .. }),
        format!("\"Front view\" of {part:?} opened {view:?}"),
    )?;
    Ok(view)
}

fn expect_camera_back(stage: &mut Stage, before: Transform, step: &str) -> Result {
    const MOST_METERS_APART: f32 = 0.001;
    expect_state(stage, &View::Orbit, step)?;
    let after = camera(stage)?;
    expect(
        after.translation.distance(before.translation) < MOST_METERS_APART
            && !has_turned(before, after),
        format!("{step} brought the camera from {before:?} to {after:?}"),
    )
}

fn runs_on_a_wall_follow_their_keys_and_rows(stage: &mut Stage) -> Result {
    let view = *stage.get::<View>()?;
    // why: the board and the manifolds are on this side, so every run starts here
    let wall = View::Wall {
        wall: 28,
        side: opening::Side::Left,
    };
    stage.app.insert_resource(wall);
    stage.move_to(AWAY_FROM_CONTROLS)?;
    let bare = stage.picture()?.cropped(WALL_VIEW);
    for (key, tab) in [(KeyCode::KeyE, "Circuits"), (KeyCode::KeyU, "Fixtures")] {
        stage.press_key(key)?;
        stage.click(tab)?;
        stage.move_to(AWAY_FROM_CONTROLS)?;
        expect_other_picture(stage, WALL_VIEW, &bare, &format!("{key:?} on a wall"))?;
        let all = stage.picture()?.cropped(WALL_VIEW);
        click_run(stage, 0)?;
        stage.move_to(AWAY_FROM_CONTROLS)?;
        expect_pinned(stage, true, &format!("a row of {tab} on a wall"))?;
        expect_other_picture(
            stage,
            WALL_VIEW,
            &all,
            &format!("a pinned row of {tab} on a wall"),
        )?;
        stage.press_key(key)?;
        expect_state(stage, &wall, &format!("{key:?} on a wall"))?;
        expect_same_picture(stage, WALL_VIEW, &bare, &format!("{key:?} again on a wall"))?;
    }
    stage.app.insert_resource(view);
    stage.settle()
}

fn wall_from_the_front(stage: &mut Stage) -> Result {
    const WITH_WINDOWS: usize = 0;
    const WITH_GABLE: usize = 8;
    const NORTH_BUTTON: &str = "Turn the view to the north";
    for part in [
        Paintable::Wall(WITH_WINDOWS),
        Paintable::Wall(WITH_GABLE),
        Paintable::Lining(WITH_GABLE),
    ] {
        open_front_view(stage, part)?;
        let picture = picture_path("seen", &format!("front-of-{part:?}"));
        stage.picture()?.save(&picture)?;
        stage.click("3D")?;
    }

    stage.move_to(AWAY_FROM_CONTROLS)?;
    stage.zoom_in(4.0)?;
    let before = camera(stage)?;
    let house = view_in(&stage.picture()?);
    let wall = find_part(stage, |part| matches!(part, Paintable::Wall(_)))?;
    select(stage, wall)?;
    let (part, _) = wall;
    let view = open_front_view(stage, part)?;
    expect(
        stage.control(NORTH_BUTTON).is_err(),
        "the compass shows beside a drawing of a wall",
    )?;
    let fitted = camera(stage)?;
    flat_view_zooms_and_pans(stage)?;
    stage.click("Show everything")?;
    expect_same_camera(stage, fitted, "fitting the wall again")?;
    let place = AWAY_FROM_CONTROLS - Vec2::new(150.0, 120.0);
    let point = plan_point_at(stage, place)?;
    stage.double_click_at(place)?;
    expect_shown_at(stage, point, SIZE.as_vec2() / 2.0, "a double-click")?;
    expect_state(stage, &view, "moving the drawing of a wall")?;

    runs_on_a_wall_follow_their_keys_and_rows(stage)?;

    stage.press_key(KeyCode::KeyE)?;
    stage.press_key(KeyCode::Escape)?;
    expect_state(stage, &Selection(None), "Escape")?;
    expect_state(stage, &view, "the Escape that closes a page")?;
    stage.press_key(KeyCode::Escape)?;
    expect_camera_back(stage, before, "Escape")?;
    stage.control(NORTH_BUTTON)?;
    // why: the cables stayed on, and would differ from the house before
    stage.press_key(KeyCode::KeyE)?;
    expect(
        stage.count::<Revealed>() == 0,
        "the drawing of a wall is left in the house",
    )?;
    stage.move_to(AWAY_FROM_CONTROLS)?;
    expect_same_view(stage, &house, "a drawing of a wall")?;

    open_front_view(stage, part)?;
    stage.press_key(KeyCode::KeyP)?;
    expect_camera_back(stage, before, "P")?;
    open_front_view(stage, part)?;
    stage.click("3D")?;
    expect_camera_back(stage, before, "3D")?;
    open_front_view(stage, part)?;
    stage.click("Plan")?;
    expect_state(stage, &View::Plan, "Plan")?;
    stage.click("3D")?;
    expect_camera_back(stage, before, "the plan and 3D")?;

    stage.click("Close the panel")?;
    open_front_view(stage, part)?;
    let fitted = camera(stage)?;
    stage.click("Show everything")?;
    expect_same_camera(stage, fitted, "fitting a wall beside no panel again")?;
    stage.click("3D")?;
    stage.click("Open the panel")?;

    let last = stage.get::<House>()?.walls.len() - 1;
    open_front_view(stage, Paintable::Wall(last))?;
    let path = stage.get::<HouseFile>()?.0.clone();
    wander::save_as(MAJA_80.house, &path)?;
    wander::reload_house(stage)?;
    expect(
        stage.get::<House>()?.walls.len() <= last,
        "the other house has as many walls",
    )?;
    expect_camera_back(stage, before, "a reload without the wall")?;

    open_front_view(stage, Paintable::Wall(0))?;
    stage.click("House and land")?;
    stage.click("Maja 80")?;
    expect_state(stage, &View::Orbit, "another house")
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
    stage.leave_window()?;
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

fn expect_hand(stage: &mut Stage, step: &str) -> Result {
    let icon = stage.cursor_icon()?;
    expect(
        icon == SystemCursorIcon::Pointer,
        format!("{step} shows {icon:?} instead of a hand"),
    )
}

fn expect_no_hand(stage: &mut Stage, step: &str) -> Result {
    let icon = stage.cursor_icon()?;
    expect(
        icon == SystemCursorIcon::Default,
        format!("{step} shows {icon:?} instead of an arrow"),
    )
}

fn hovered_part(stage: &mut Stage) -> Result {
    let wall = find_part(stage, |part| matches!(part, Paintable::Wall(_)))?;
    let (_, place) = wall;
    stage.move_to(place)?;
    expect_hand(stage, "the mouse over a wall")?;

    for (step, out) in [
        (
            "the mouse over a card",
            stage.control("Show")?.area.center(),
        ),
        ("the mouse over the lawn", Vec2::new(100.0, 600.0)),
        ("the mouse outside the window", Vec2::new(-20.0, 400.0)),
    ] {
        stage.move_to(out)?;
        expect_no_hand(stage, step)?;
        stage.move_to(place)?;
        expect_hand(stage, "the mouse back over the wall")?;
    }

    stage.press(MouseButton::Left, ButtonState::Pressed)?;
    for pixels in [Vec2::X, Vec2::NEG_X] {
        stage.drag_by(pixels * 30.0)?;
        stage.settle()?;
        expect_no_hand(stage, "a drag")?;
    }
    stage.press(MouseButton::Left, ButtonState::Released)?;
    expect_hand(stage, "the end of a drag")?;

    select(stage, wall)?;
    deselect(stage)
}

fn hovered_circuit(stage: &mut Stage) -> Result {
    stage.click("Show")?;
    stage.click("Electrics")?;
    expect_state(stage, &Selection::of(Installation::Electrics), "Electrics")?;
    stage.click("Circuits")?;
    stage.leave_window()?;
    let all = view_in(&stage.picture()?);
    let rows = stage.places_of_rows::<RunRow>();
    let row = *rows.first().ok_or("no circuit has a row")?;
    stage.move_to(row)?;
    let alone = view_in(&stage.picture()?).difference(&all)?.changed_pixels;
    expect(
        alone >= LEAST_CHANGED_PIXELS,
        format!("a hovered circuit changed only {alone} pixels"),
    )?;
    for house in ["Maja 80", "Askersund"] {
        stage.click("House and land")?;
        stage.click(house)?;
        // why: another house closes the page of the one before
        stage
            .app
            .insert_resource(Selection::of(Installation::Electrics));
        stage.settle()?;
        expect(
            stage.count::<RunRow>() > 20,
            format!("the circuits of {house} are not listed"),
        )?;
        let cut = stage.texts_outside_their::<RunRow>();
        expect(
            cut.is_empty(),
            format!("{cut:?} of {house} are wider than their rows"),
        )?;
    }
    stage.click("Summary")?;
    expect(stage.is_shown("Checks"), "the summary did not open")
}

fn click_run(stage: &mut Stage, number: usize) -> Result {
    let rows = stage.run_rows();
    let row = rows.get(number).ok_or("a run has no row")?;
    stage.click_control(row)?;
    stage.leave_window()
}

fn pinned_rows(stage: &mut Stage) -> usize {
    let rows = stage.run_rows();
    rows.iter().filter(|row| row.is_checked).count()
}

fn expect_pinned(stage: &mut Stage, is_expected: bool, step: &str) -> Result {
    let is_pinned = *stage.get::<PinnedRun>()? != PinnedRun::default();
    let is_isolated = *stage.get::<Isolation>()? != Isolation::default();
    expect(
        is_pinned == is_expected && is_isolated == is_expected,
        format!("{step}: pinned is {is_pinned} and isolated {is_isolated}"),
    )
}

fn changed_pixels(stage: &mut Stage, area: URect, before: &Picture) -> Result<usize> {
    let now = stage.picture()?.cropped(area);
    Ok(now.difference(before)?.changed_pixels)
}

fn expect_same_picture(stage: &mut Stage, area: URect, before: &Picture, step: &str) -> Result {
    let pixels = changed_pixels(stage, area, before)?;
    expect(
        pixels <= MOST_TIED_PIXELS,
        format!("{step} left {pixels} pixels different"),
    )
}

fn expect_other_picture(stage: &mut Stage, area: URect, before: &Picture, step: &str) -> Result {
    let pixels = changed_pixels(stage, area, before)?;
    expect(
        pixels >= LEAST_CHANGED_PIXELS,
        format!("{step} changed only {pixels} pixels"),
    )
}

fn expect_same_view(stage: &mut Stage, before: &Picture, step: &str) -> Result {
    expect_same_picture(stage, VIEW, before, step)
}

fn expect_other_view(stage: &mut Stage, before: &Picture, step: &str) -> Result {
    expect_other_picture(stage, VIEW, before, step)
}

fn set_selection(stage: &mut Stage, selection: Selection) -> Result {
    stage.app.insert_resource(selection);
    stage.settle()
}

fn pinned_circuit(stage: &mut Stage) -> Result {
    stage.click("Show")?;
    stage.click("Electrics")?;
    stage.click("Circuits")?;
    stage.leave_window()?;
    // why: a clear wall shows the outline of the selected board, which goes away with the page
    set_selection(stage, Selection(None))?;
    let all_without_page = view_in(&stage.picture()?);
    set_selection(stage, Selection::of(Installation::Electrics))?;
    let all = view_in(&stage.picture()?);
    click_run(stage, 0)?;
    expect_pinned(stage, true, "a click on a circuit")?;
    expect(pinned_rows(stage) == 1, "the pinned row is not marked")?;
    expect_other_view(stage, &all, "a pinned circuit")?;
    let first = view_in(&stage.picture()?);

    let rows = stage.run_rows();
    let other = rows.get(1).ok_or("only one circuit has a row")?;
    stage.point_at(other)?;
    expect_other_view(stage, &first, "a hovered circuit beside a pinned one")?;
    stage.leave_window()?;
    expect_same_view(stage, &first, "leaving another circuit")?;

    stage.click("Plan")?;
    expect_pinned(stage, true, "Plan")?;
    let in_plan = view_in(&stage.picture()?);
    click_run(stage, 0)?;
    expect_pinned(stage, false, "a second click on a circuit")?;
    expect_other_view(stage, &in_plan, "releasing a circuit in the plan")?;
    click_run(stage, 0)?;
    stage.click("3D")?;
    stage.leave_window()?;
    expect_same_view(stage, &first, "the plan and back")?;

    stage.press_key(KeyCode::Escape)?;
    expect_state(stage, &Selection(None), "Escape")?;
    expect_pinned(stage, true, "one Escape")?;
    stage.press_key(KeyCode::Escape)?;
    expect_pinned(stage, false, "a second Escape")?;
    expect_same_view(stage, &all_without_page, "a second Escape")?;

    for (step, key) in [
        ("turning electrics off", KeyCode::KeyE),
        ("water", KeyCode::KeyU),
    ] {
        stage
            .app
            .insert_resource(Selection::of(Installation::Electrics));
        stage.settle()?;
        click_run(stage, 0)?;
        expect_pinned(stage, true, step)?;
        stage.press_key(key)?;
        expect_pinned(stage, false, step)?;
    }
    for choice in ["Maja 80", "Turaida"] {
        stage
            .app
            .insert_resource(Selection::of(Installation::Electrics));
        stage.settle()?;
        click_run(stage, 0)?;
        expect_pinned(stage, true, choice)?;
        stage.click("House and land")?;
        stage.click(choice)?;
        expect_pinned(stage, false, choice)?;
    }
    Ok(())
}

fn pinned_pipes(stage: &mut Stage) -> Result {
    stage.click("Show")?;
    stage.click("Water and sewage")?;
    stage.click("Fixtures")?;
    stage.leave_window()?;
    let all = view_in(&stage.picture()?);
    let rows = stage.run_rows().len();
    expect(rows > 5, format!("only {rows} fixtures have a row"))?;
    click_run(stage, 0)?;
    expect_pinned(stage, true, "a click on a fixture")?;
    expect_other_view(stage, &all, "pinned pipes")?;
    click_run(stage, 0)?;
    expect_pinned(stage, false, "a second click on a fixture")?;
    expect_same_view(stage, &all, "released pipes")?;

    click_run(stage, 0)?;
    let pinned = view_in(&stage.picture()?);
    stage.click("Plan")?;
    stage.leave_window()?;
    expect_pinned(stage, true, "Plan")?;
    let in_plan = view_in(&stage.picture()?);
    stage.click("3D")?;
    stage.leave_window()?;
    expect_pinned(stage, true, "the plan and back")?;
    expect_same_view(stage, &pinned, "the plan and back")?;
    stage.click("Plan")?;
    click_run(stage, 0)?;
    expect_pinned(stage, false, "a second click on a fixture in the plan")?;
    expect_other_view(stage, &in_plan, "released pipes in the plan")
}

fn has_water(house: &House, number: usize) -> bool {
    let fixture = house.fixtures.get(number);
    fixture.is_some_and(|fixture| fixture.water_use().is_some())
}

fn pin_each_run_of(stage: &mut Stage, fixture: usize) -> Result {
    let runs = fixture_runs::of_fixture(fixture, stage.get::<House>()?);
    let rows = stage.run_rows();
    let listed: Vec<_> = (rows.iter())
        .filter_map(|row| stage.app.world().get::<RunRow>(row.entity))
        .map(|row| row.0)
        .collect();
    expect(
        listed == runs,
        format!("the page lists {listed:?} for a fixture with {runs:?}"),
    )?;
    let all = view_in(&stage.picture()?);
    for number in 0..runs.len() {
        click_run(stage, number)?;
        expect_pinned(stage, true, "a click on a run of a fixture")?;
        expect(pinned_rows(stage) == 1, "the pinned row is not marked")?;
        if runs.len() > 1 {
            expect_other_view(stage, &all, "one run of a fixture with several")?;
        }
        click_run(stage, number)?;
        let is_released = *stage.get::<PinnedRun>()? == PinnedRun::default();
        expect(is_released, "a second click on a run keeps it pinned")?;
        expect_same_view(stage, &all, "a released run of a fixture")?;
    }
    Ok(())
}

fn fixtures_with_water(stage: &mut Stage) -> Result {
    stage.app.insert_resource(Roofs::Hidden);
    stage.settle()?;
    // why: from the side the walls hide everything in the bathrooms
    scenes::look(stage, Vec3::new(4.0, 12.0, -2.0), Vec3::new(4.0, 0.0, -3.0))?;
    stage.settle()?;
    let house = stage.get::<House>()?;
    let wet: Vec<_> = (0..house.fixtures.len())
        .filter(|number| has_water(house, *number))
        .map(Paintable::Fixture)
        .collect();
    let (part, place) = find_part(stage, |part| wet.contains(&part))?;
    stage.move_to(place)?;
    expect_hand(stage, "the mouse over a fixture with water")?;
    stage.leave_window()?;
    let before = view_in(&stage.picture()?);
    select(stage, (part, place))?;
    stage.leave_window()?;
    expect_state(stage, &Page::Part(part), "a click on a fixture")?;
    expect(
        stage.is_shown("Water and sewage pipes"),
        "the page of a fixture does not list its pipes",
    )?;
    expect_other_view(stage, &before, "the pipes of a fixture")?;
    expect(
        *stage.get::<Isolation>()? != Isolation::default(),
        "a selected fixture does not isolate its pipes",
    )?;
    expect(stage.count::<Revealed>() > 0, "no pipes are drawn")?;
    if let Paintable::Fixture(number) = part {
        pin_each_run_of(stage, number)?;
    }
    deselect(stage)?;
    stage.leave_window()?;
    expect(stage.count::<Revealed>() == 0, "the pipes stay")?;
    expect_pinned(stage, false, "Deselect")?;
    expect_same_view(stage, &before, "Deselect")?;
    fixture_with_water_and_circuits(stage)
}

fn fixture_with_water_and_circuits(stage: &mut Stage) -> Result {
    let house = stage.get::<House>()?;
    let (number, fixture) = (house.fixtures.iter().enumerate())
        .find(|(number, _)| {
            has_water(house, *number) && fixture_runs::of_fixture(*number, house).len() > 1
        })
        .ok_or("no fixture has both water and a circuit")?;
    let place = fixture.place_behind(0.0, 0.0) - house.center();
    let at = Vec3::new(place.x, 0.0, place.y);
    scenes::look(stage, at + Vec3::new(0.0, 12.0, 1.0), at)?;
    stage
        .app
        .insert_resource(Selection(Some(Paintable::Fixture(number))));
    stage.settle()?;
    pin_each_run_of(stage, number)
}

fn installation_tabs(stage: &mut Stage) -> Result {
    stage
        .app
        .insert_resource(Selection::of(Installation::Ventilation));
    stage.settle()?;
    stage.click("Rooms")?;
    expect_state(stage, &VentilationTab::Rooms, "Rooms")?;
    stage.click("Unit")?;
    expect_state(stage, &VentilationTab::Unit, "Unit")
}

fn plumbing_tabs(stage: &mut Stage) -> Result {
    stage.click("Show")?;
    stage.click("Water and sewage")?;
    expect_state(
        stage,
        &Selection::of(Installation::Plumbing),
        "Water and sewage",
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
    let (_, place) = find_part(stage, |_| true)?;
    stage.move_to(place)?;
    expect_hand(stage, "the mouse over the house")?;
    stage.click("Move house")?;
    expect_state(stage, &ClickMode::MoveHouse, "Move house")?;
    stage.move_to(place)?;
    expect_no_hand(stage, "the tool Move house")?;
    let start = stage.get::<Site>()?.clone();
    let before = view_in(&stage.picture()?);
    let way = Vec2::new(-60.0, 30.0);
    stage.drag(Grip::Left, middle, middle + way)?;
    let moved = stage.get::<Site>()?.clone();
    expect(
        moved.position.distance(start.position) > 1.0,
        "the drag did not move the house",
    )?;
    let pixels = view_in(&stage.picture()?)
        .difference(&before)?
        .changed_pixels;
    expect(pixels >= LEAST_CHANGED_PIXELS, "the land did not follow")?;
    for (grip, way, is_expected) in [
        (Grip::ShiftAndLeft, way, has_panned as fn(_, _) -> _),
        (Grip::ShiftAndLeft, -way, has_panned),
        (Grip::Right, way, has_turned),
        (Grip::Right, -way, has_turned),
    ] {
        let before = camera(stage)?;
        stage.drag(grip, middle, middle + way)?;
        let after = camera(stage)?;
        expect(
            is_expected(before, after),
            format!("{grip:?} moved the camera from {before:?} to {after:?}"),
        )?;
        expect_unchanged(stage, &moved, &format!("a drag with {grip:?}"))?;
    }
    drag_from_card(stage)?;
    expect_unchanged(stage, &moved, "a drag from a card")?;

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
    drag_there_and_back(stage, tree)?;
    expect_unchanged(stage, &whole, "a drag from a tree")?;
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

fn undo_with_keys(stage: &mut Stage) -> Result {
    stage.press_key_with(KeyCode::SuperLeft, KeyCode::KeyZ)
}

fn undo_with_button(stage: &mut Stage) -> Result {
    stage.click("Undo")
}

fn expect_undo_offered(stage: &mut Stage, is_offered: bool, step: &str) -> Result {
    expect(
        stage.control("Undo").is_ok() == is_offered,
        format!("the button Undo is wrongly shown or hidden after {step}"),
    )
}

fn undo_moves(stage: &mut Stage) -> Result {
    let start = stage.get::<Site>()?.clone();
    for key in [KeyCode::KeyR, KeyCode::ArrowUp] {
        stage.press_key(key)?;
        expect_unchanged(stage, &start, &format!("{key:?} without a tool"))?;
    }
    expect_undo_offered(stage, false, "no edit")?;

    stage.click("Move house")?;
    let middle = SIZE.as_vec2() / 2.0;
    for undo in [undo_with_keys, undo_with_button] {
        stage.press_key(KeyCode::KeyR)?;
        let turned = stage.get::<Site>()?.clone();
        // why: the name of a button under the mouse would cover a part of the view
        stage.move_to(middle)?;
        let before = view_in(&stage.picture()?);
        stage.drag(Grip::Left, middle, middle + Vec2::new(-60.0, 30.0))?;
        expect(
            stage.get::<Site>()?.position != turned.position,
            "the drag did not move the house",
        )?;
        let moved = view_in(&stage.picture()?);
        undo(stage)?;
        expect_state(stage, &turned, "undoing a drag")?;
        stage.move_to(middle)?;
        let undone = view_in(&stage.picture()?);
        let from_moved = undone.difference(&moved)?.changed_pixels;
        let from_before = undone.difference(&before)?.changed_pixels;
        expect(
            from_moved >= LEAST_CHANGED_PIXELS && from_before < LEAST_CHANGED_PIXELS,
            format!("{from_before} pixels differ from before the drag, {from_moved} from after"),
        )?;
        undo(stage)?;
        expect_state(stage, &start, "undoing a turn")?;
        expect_undo_offered(stage, false, "everything is undone")?;
    }
    Ok(())
}

fn undo_trees(stage: &mut Stage) -> Result {
    let start = stage.get::<Site>()?.clone();
    stage.click("Trees")?;
    let trees = stage.places_of::<LandTree>()?;
    let [(_, first), .., (_, last)] = trees.as_slice() else {
        return Err("too few trees are in view".into());
    };
    let (first, last) = (*first, *last);
    stage.click_at(first)?;
    stage.settle()?;
    let one_gone = stage.get::<Site>()?.clone();
    stage.click_at(last)?;
    stage.settle()?;
    expect(
        one_gone != start && *stage.get::<Site>()? != one_gone,
        "the clicks did not change the trees",
    )?;
    undo_with_keys(stage)?;
    expect_state(stage, &one_gone, "undoing one tree with the shortcut")?;
    stage.press_key(KeyCode::KeyZ)?;
    expect_state(stage, &start, "undoing one tree with Z")?;
    stage.click("Select")
}

fn undo_finishes(stage: &mut Stage) -> Result {
    let roof = Paintable::Finish(Finish::Roof);
    let drawn = overlays(&[Installation::Plumbing, Installation::Electrics]);
    stage.app.insert_resource(drawn.clone());
    stage.app.insert_resource(Selection(Some(roof)));
    stage.settle()?;
    let surface = |stage: &Stage| Ok::<_, BevyError>(roof.surface(stage.get::<House>()?));
    let before = surface(stage)?;
    let other = roof
        .choices(stage.get::<House>()?)
        .into_iter()
        .find(|&choice| Some(choice) != before)
        .ok_or("the roof has no other finish")?;
    for undo in [undo_with_keys, undo_with_button] {
        stage.click(other.name())?;
        expect(
            surface(stage)? == Some(other),
            format!("{other:?} was not chosen"),
        )?;
        undo(stage)?;
        expect(
            surface(stage)? == before,
            format!("undoing {other:?} gave {:?}", surface(stage)?),
        )?;
        expect_undo_offered(stage, false, "the finish is undone")?;
        expect_unchanged(stage, &drawn, "undoing a finish")?;
        expect_unchanged(stage, &Selection(Some(roof)), "undoing a finish")?;
    }
    stage.click(other.name())?;
    expect_undo_offered(stage, true, "a finish is chosen")?;
    stage.click("House and land")?;
    stage.click("Maja 80")?;
    expect_state(stage, &Selection(None), "opening another house")?;
    expect_unchanged(stage, &drawn, "opening another house")?;
    expect_undo_offered(stage, false, "another house is opened")
}

fn edits_are_undone(stage: &mut Stage) -> Result {
    undo_moves(stage)?;
    undo_trees(stage)?;
    undo_finishes(stage)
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
