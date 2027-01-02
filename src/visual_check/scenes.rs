use crate::{
    house::{
        door::Doors,
        opening::Side,
        paintable::{Finish, Installation, Paintable},
        roof::Roofs,
    },
    inspect::selection::Selection,
    installations::{
        overlays::Overlays, plumbing_panel::PlumbingTab, ventilation_panel::VentilationTab,
    },
    land::tree::ClearedPlants,
    sky::clock::Clock,
    view::camera::{PlanStyle, View},
    visual_check::{
        ASKERSUND, BALTEZERS, DZIDRINAS, MAJA_80, PROJECT_FOLDER, Report, TURAIDA, fail_if_blank,
        fail_on_problems,
        picture::Picture,
        picture_path,
        stage::{Opening, Stage},
    },
};
use bevy::prelude::*;
use std::path::Path;

const MOST_CHANGED_PIXELS: usize = 60;
const VIEW_CENTER: Vec2 = Vec2::new(640.0, 400.0);
// why: their numbers in houses/askersund.ron
const LIVING_ROOM: usize = 11;
const WASHING_MACHINE: usize = 32;
const TIMBER_WALL: usize = 2;
const GABLE_WALL: usize = 8;
const MANIFOLD_WALL: usize = 28;
// why: its number in houses/maja_80.ron
const KITCHEN_WALL: usize = 1;

#[derive(Clone, Copy, PartialEq)]
enum Subject {
    House,
    Interface,
}

struct Scene {
    name: &'static str,
    subject: Subject,
    opening: Opening,
    prepare: fn(&mut Stage) -> Result,
}

fn set<R: Resource>(stage: &mut Stage, value: R) {
    stage.app.insert_resource(value);
}

fn set_time(stage: &mut Stage, day: u16, hour: f32) {
    let mut clock = stage.app.world_mut().resource_mut::<Clock>();
    clock.day = day;
    clock.minute = hour * 60.0;
}

pub(super) fn look(stage: &mut Stage, from: Vec3, at: Vec3) -> Result {
    let world = stage.app.world_mut();
    let mut cameras = world.query_filtered::<&mut Transform, With<Camera3d>>();
    *cameras.single_mut(world)? = Transform::from_translation(from).looking_at(at, Vec3::Y);
    Ok(())
}

fn look_into_living_room(stage: &mut Stage) -> Result {
    look(stage, Vec3::new(3.5, 3.5, 7.5), Vec3::new(-0.5, 0.3, 3.0))
}

fn low_sun(stage: &mut Stage) {
    set_time(stage, 171, 21.0);
}

pub(super) fn night(stage: &mut Stage) {
    set_time(stage, 356, 22.0);
}

fn select(stage: &mut Stage, part: Paintable) -> Result {
    // why: the app clears the selection when the roofs change
    stage.settle()?;
    set(stage, Selection(Some(part)));
    stage.settle()?;
    if stage.get::<Selection>()?.0 == Some(part) {
        Ok(())
    } else {
        Err(format!("{part:?} did not stay selected").into())
    }
}

fn pin_run(stage: &mut Stage, number: usize) -> Result {
    let rows = stage.run_rows();
    stage.click_control(rows.get(number).ok_or("no run has a row")?)?;
    stage.leave_window()
}

fn show_in_plan(stage: &mut Stage, installations: &[Installation]) -> Result {
    set(stage, View::Plan);
    set(stage, Overlays(installations.iter().copied().collect()));
    stage.settle()
}

// why: with water and electrics, because their places on the wall are what the drawing is for
fn show_front(stage: &mut Stage, wall: usize, side: Side) -> Result {
    set(
        stage,
        Overlays([Installation::Plumbing, Installation::Electrics].into()),
    );
    set(stage, View::Wall { wall, side });
    stage.settle()
}

fn show_connections(stage: &mut Stage, from: Vec3, at: Vec3) -> Result {
    set(stage, PlumbingTab::Outside);
    select(stage, Paintable::Installation(Installation::Plumbing))?;
    look(stage, from, at)
}

const SCENES: &[Scene] = &[
    Scene {
        name: "askersund-day",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |_| Ok(()),
    },
    Scene {
        name: "askersund-roofs-off",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            Ok(())
        },
    },
    Scene {
        name: "askersund-doors-open",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            set(stage, Doors::Open);
            Ok(())
        },
    },
    Scene {
        name: "askersund-plan",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, View::Plan);
            Ok(())
        },
    },
    Scene {
        name: "askersund-plan-textured",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, View::Plan);
            set(stage, PlanStyle::Textured);
            Ok(())
        },
    },
    Scene {
        name: "askersund-plan-water",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| show_in_plan(stage, &[Installation::Plumbing]),
    },
    Scene {
        name: "askersund-plan-water-and-electrics",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| show_in_plan(stage, &[Installation::Plumbing, Installation::Electrics]),
    },
    Scene {
        name: "askersund-plan-water-close",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            show_in_plan(stage, &[Installation::Plumbing])?;
            stage.move_to(Vec2::new(780.0, 300.0))?;
            stage.zoom_in(20.0)?;
            stage.leave_window()
        },
    },
    Scene {
        name: "turaida-trees-close",
        subject: Subject::House,
        opening: TURAIDA,
        prepare: |stage| {
            look(
                stage,
                Vec3::new(-9.0, 10.0, 0.0),
                Vec3::new(-20.0, 1.0, 0.0),
            )
        },
    },
    Scene {
        name: "askersund-living-room",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: look_into_living_room,
    },
    Scene {
        name: "askersund-living-room-night",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            night(stage);
            look_into_living_room(stage)
        },
    },
    Scene {
        name: "askersund-sofa-corner-night",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            night(stage);
            look(stage, Vec3::new(0.0, 2.5, 5.7), Vec3::new(-2.4, 1.2, 2.9))
        },
    },
    Scene {
        name: "askersund-low-sun",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            low_sun(stage);
            Ok(())
        },
    },
    Scene {
        name: "askersund-night",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            night(stage);
            Ok(())
        },
    },
    Scene {
        name: "maja-80-day",
        subject: Subject::House,
        opening: MAJA_80,
        prepare: |_| Ok(()),
    },
    Scene {
        name: "maja-80-roofs-off",
        subject: Subject::House,
        opening: MAJA_80,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            Ok(())
        },
    },
    Scene {
        name: "maja-80-plan",
        subject: Subject::House,
        opening: MAJA_80,
        prepare: |stage| {
            set(stage, View::Plan);
            Ok(())
        },
    },
    Scene {
        name: "maja-80-plan-water",
        subject: Subject::House,
        opening: MAJA_80,
        prepare: |stage| show_in_plan(stage, &[Installation::Plumbing]),
    },
    Scene {
        name: "askersund-wall-outside",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| show_front(stage, TIMBER_WALL, Side::Left),
    },
    Scene {
        name: "askersund-wall-inside",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| show_front(stage, TIMBER_WALL, Side::Right),
    },
    Scene {
        name: "askersund-wall-gable",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| show_front(stage, GABLE_WALL, Side::Left),
    },
    Scene {
        name: "askersund-wall-manifold",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| show_front(stage, MANIFOLD_WALL, Side::Left),
    },
    Scene {
        name: "maja-80-wall",
        subject: Subject::House,
        opening: MAJA_80,
        prepare: |stage| show_front(stage, KITCHEN_WALL, Side::Right),
    },
    Scene {
        name: "turaida-trees-day",
        subject: Subject::House,
        opening: TURAIDA,
        prepare: |_| Ok(()),
    },
    Scene {
        name: "turaida-trees-night",
        subject: Subject::House,
        opening: TURAIDA,
        prepare: |stage| {
            night(stage);
            Ok(())
        },
    },
    Scene {
        name: "baltezers-low-sun",
        subject: Subject::House,
        opening: BALTEZERS,
        prepare: |stage| {
            low_sun(stage);
            Ok(())
        },
    },
    Scene {
        name: "baltezers-connections",
        subject: Subject::House,
        opening: BALTEZERS,
        prepare: |stage| {
            set(stage, ClearedPlants::Hidden);
            show_connections(stage, Vec3::new(8.0, 70.0, 32.0), Vec3::new(8.0, 0.0, 24.0))
        },
    },
    Scene {
        name: "dzidrinas-day",
        subject: Subject::House,
        opening: DZIDRINAS,
        prepare: |_| Ok(()),
    },
    Scene {
        name: "dzidrinas-connections",
        subject: Subject::House,
        opening: DZIDRINAS,
        prepare: |stage| {
            show_connections(
                stage,
                Vec3::new(0.0, 60.0, -24.0),
                Vec3::new(0.0, 0.0, -2.0),
            )
        },
    },
    Scene {
        name: "turaida-connections",
        subject: Subject::House,
        opening: TURAIDA,
        prepare: |stage| {
            show_connections(stage, Vec3::new(8.0, 50.0, 30.0), Vec3::new(8.0, 0.0, 2.0))
        },
    },
    Scene {
        name: "widget-project-menu",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| stage.click("House and land"),
    },
    Scene {
        name: "widget-show-menu",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| stage.click("Show"),
    },
    Scene {
        name: "widget-help",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| stage.click("Mouse and keys"),
    },
    Scene {
        name: "widget-clock",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| stage.click("Time and date"),
    },
    Scene {
        name: "widget-panel-closed",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| stage.click("Close the panel"),
    },
    Scene {
        name: "widget-wall-types",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            stage.click("Show")?;
            stage.click("Wall types")
        },
    },
    Scene {
        name: "widget-roof-layers",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| select(stage, Paintable::Finish(Finish::Roof)),
    },
    Scene {
        name: "widget-wall-layers",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            let parts = stage.parts_in_view()?;
            let wall = parts
                .into_iter()
                .filter(|(part, _)| matches!(part, Paintable::Wall(_)))
                .min_by(|(_, a), (_, b)| {
                    a.distance(VIEW_CENTER).total_cmp(&b.distance(VIEW_CENTER))
                });
            let (_, place) = wall.ok_or("no wall is in view")?;
            stage.click_at(place)?;
            stage.leave_window()
        },
    },
    Scene {
        name: "widget-heat-pump",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            select(stage, Paintable::Installation(Installation::HeatPump))
        },
    },
    Scene {
        name: "widget-ventilation",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            set(stage, VentilationTab::Rooms);
            select(stage, Paintable::Installation(Installation::Ventilation))
        },
    },
    Scene {
        name: "widget-plumbing",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            select(stage, Paintable::Installation(Installation::Plumbing))
        },
    },
    Scene {
        name: "widget-plumbing-maja-80",
        subject: Subject::Interface,
        opening: MAJA_80,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            set(stage, PlumbingTab::Fixtures);
            select(stage, Paintable::Installation(Installation::Plumbing))
        },
    },
    Scene {
        name: "askersund-water-and-electrics",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            for installation in [Installation::Plumbing, Installation::Electrics] {
                select(stage, Paintable::Installation(installation))?;
            }
            Ok(())
        },
    },
    Scene {
        name: "askersund-all-installations",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Overlays(Installation::ALL.into()));
            Ok(())
        },
    },
    Scene {
        name: "askersund-all-installations-night",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            night(stage);
            set(stage, Overlays(Installation::ALL.into()));
            Ok(())
        },
    },
    Scene {
        name: "askersund-installations-inside",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Overlays(Installation::ALL.into()));
            look(stage, Vec3::new(3.5, 1.6, 4.5), Vec3::new(-2.0, 0.8, 0.0))
        },
    },
    Scene {
        name: "maja-80-all-installations",
        subject: Subject::House,
        opening: MAJA_80,
        prepare: |stage| {
            set(stage, Overlays(Installation::ALL.into()));
            Ok(())
        },
    },
    Scene {
        name: "askersund-electrics-night",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            night(stage);
            select(stage, Paintable::Installation(Installation::Electrics))
        },
    },
    Scene {
        name: "askersund-electrics-and-selected-floor",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            select(stage, Paintable::Installation(Installation::Electrics))?;
            select(stage, Paintable::Floor(LIVING_ROOM))?;
            look_into_living_room(stage)
        },
    },
    Scene {
        name: "askersund-water-in-foundation",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            select(stage, Paintable::Installation(Installation::Plumbing))?;
            select(stage, Paintable::Slab(0))
        },
    },
    Scene {
        name: "askersund-water-entry",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            look(
                stage,
                Vec3::new(-0.9, 1.7, 1.25),
                Vec3::new(-1.45, 1.0, 2.95),
            )
        },
    },
    Scene {
        name: "widget-electrics",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            stage.click("Show")?;
            stage.click("Electrics")?;
            stage.click("Circuits")
        },
    },
    Scene {
        name: "widget-circuits-maja-80",
        subject: Subject::Interface,
        opening: MAJA_80,
        prepare: |stage| {
            stage.click("Show")?;
            stage.click("Electrics")?;
            stage.click("Circuits")
        },
    },
    Scene {
        name: "widget-pinned-circuit",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            stage.click("Show")?;
            stage.click("Electrics")?;
            stage.click("Circuits")?;
            pin_run(stage, 2)
        },
    },
    Scene {
        name: "askersund-pinned-pipes",
        subject: Subject::House,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Overlays(Installation::ALL.into()));
            set(stage, PlumbingTab::Fixtures);
            select(stage, Paintable::Installation(Installation::Plumbing))?;
            pin_run(stage, 0)
        },
    },
    Scene {
        name: "widget-fixture-with-circuits-and-pipes",
        subject: Subject::Interface,
        opening: ASKERSUND,
        prepare: |stage| {
            set(stage, Roofs::Hidden);
            select(stage, Paintable::Fixture(WASHING_MACHINE))
        },
    },
    Scene {
        name: "widget-land-facts",
        subject: Subject::Interface,
        opening: TURAIDA,
        prepare: |stage| {
            stage.click("Move house")?;
            stage.move_to(VIEW_CENTER)
        },
    },
    Scene {
        name: "widget-listing",
        subject: Subject::Interface,
        opening: TURAIDA,
        prepare: |stage| stage.click("Listing"),
    },
    Scene {
        name: "widget-undo",
        subject: Subject::Interface,
        opening: BALTEZERS,
        prepare: |stage| {
            stage.click("Move house")?;
            stage.click("Turn right")?;
            stage.move_to(VIEW_CENTER)
        },
    },
];

fn reference_path(name: &str) -> std::path::PathBuf {
    Path::new(PROJECT_FOLDER)
        .join("visual/references")
        .join(format!("{name}.png"))
}

fn compare(name: &str, picture: &Picture) -> Result {
    let reference = reference_path(name);
    if !reference.exists() {
        return Err("no approved reference picture".into());
    }
    let difference = picture.difference(&Picture::read(&reference)?)?;
    if difference.changed_pixels <= MOST_CHANGED_PIXELS {
        return Ok(());
    }
    let path = picture_path("diff", name);
    difference.picture.save(&path)?;
    Err(format!(
        "{} pixels differ from the reference, see {}",
        difference.changed_pixels,
        path.display()
    )
    .into())
}

fn check_scene(scene: &Scene) -> Result {
    let mut stage = Stage::open(scene.opening)?;
    (scene.prepare)(&mut stage)?;
    stage.settle()?;
    // why: a new button would otherwise change the pictures of every house and land
    if scene.subject == Subject::House {
        stage.hide_interface();
    }
    let picture = stage.picture()?;
    picture.save(&picture_path("actual", scene.name))?;
    fail_on_problems(&mut stage)?;
    fail_if_blank(&picture, scene.name)?;
    compare(scene.name, &picture)
}

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    SCENES.iter().map(|scene| scene.name)
}

pub(super) fn check(report: &mut Report, name: &str) {
    for scene in SCENES.iter().filter(|scene| scene.name == name) {
        report.check(scene.name, || check_scene(scene));
    }
}
