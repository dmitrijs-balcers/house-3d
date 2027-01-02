use crate::{
    debug_info::DebugInfo,
    files,
    history::History,
    house::{
        House, HouseFile,
        door::Doors,
        paintable::{Installation, Paintable},
        roof::Roofs,
    },
    inspect::{
        reveal::{Replaced, Revealed},
        selection::Selection,
        wall_role::WallTypes,
    },
    installations::{
        isolation::{Isolation, PinnedRun},
        overlays::{Overlays, SwitchOverlay},
        plumbing_panel::PlumbingTab,
    },
    land::tree::ClearedPlants,
    panel::HouseTab,
    view::{
        camera::{PlanStyle, View},
        orbit::Orbit,
    },
    visual_check::{
        ASKERSUND, BALTEZERS, MAJA_80, PROJECT_FOLDER, Report, TURAIDA, fail_on_problems,
        picture::Picture,
        picture_path, scenes,
        stage::{GRIPS, Grip, Opening, Stage},
    },
};
use bevy::{ecs::component::Mutable, prelude::*};
use std::{
    any::type_name,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

const PREFIX: &str = "wander-";
const STEPS_ANYWHERE: usize = 100;
// why: a house or land that loads again takes the traces of earlier steps away with it
const STEPS_AT_HOME: usize = 50;
const PROJECT_MENU: &str = "House and land";
const NO_LAND: &str = "No land";
const HOUSES: [&str; 2] = [ASKERSUND.house, MAJA_80.house];
const CHOICES: [&str; 5] = ["Askersund", "Maja 80", "Turaida", "Baltezers", NO_LAND];
const KEYS: [KeyCode; 11] = [
    KeyCode::KeyA,
    KeyCode::KeyC,
    KeyCode::KeyE,
    KeyCode::KeyH,
    KeyCode::KeyM,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyW,
    KeyCode::Escape,
];
const MOVE_HOUSE_KEY: KeyCode = KeyCode::KeyG;
const MOST_ZOOM_LINES: f32 = 10.0;
// why: no card covers this part of the window, so a click here never presses a button
const FREE_VIEW: Rect = Rect {
    min: Vec2::new(300.0, 80.0),
    max: Vec2::new(780.0, 720.0),
};
// why: a drag may end over a card or outside the window of 1280 by 800 pixels
const DRAG_ENDS: Rect = Rect {
    min: Vec2::new(-200.0, -200.0),
    max: Vec2::new(1480.0, 1000.0),
};

#[derive(Clone, Copy, PartialEq)]
enum Light {
    Day,
    Night,
}

struct Walk {
    name: &'static str,
    opening: Opening,
    house: &'static str,
    land: &'static str,
    light: Light,
    seeds: &'static [u64],
}

const WALKS: &[Walk] = &[
    Walk {
        name: "askersund",
        opening: ASKERSUND,
        house: "Askersund",
        land: NO_LAND,
        light: Light::Day,
        seeds: &[1, 2],
    },
    Walk {
        name: "maja-80",
        opening: MAJA_80,
        house: "Maja 80",
        land: NO_LAND,
        light: Light::Day,
        seeds: &[3, 4],
    },
    Walk {
        name: "turaida",
        opening: TURAIDA,
        house: "Askersund",
        land: "Turaida",
        light: Light::Day,
        seeds: &[5, 6],
    },
    Walk {
        name: "baltezers",
        opening: BALTEZERS,
        house: "Askersund",
        land: "Baltezers",
        light: Light::Day,
        seeds: &[8, 11],
    },
    Walk {
        name: "askersund-night",
        opening: ASKERSUND,
        house: "Askersund",
        land: NO_LAND,
        light: Light::Night,
        seeds: &[2],
    },
    Walk {
        name: "maja-80-night",
        opening: MAJA_80,
        house: "Maja 80",
        land: NO_LAND,
        light: Light::Night,
        seeds: &[3],
    },
    Walk {
        name: "turaida-night",
        opening: TURAIDA,
        house: "Askersund",
        land: "Turaida",
        light: Light::Night,
        seeds: &[5],
    },
];

impl Walk {
    fn seed_in(&self, check: &str) -> Option<u64> {
        let seed = check
            .strip_prefix(PREFIX)?
            .strip_prefix(self.name)?
            .strip_prefix('-')?;
        seed.parse().ok()
    }

    fn stages(&self) -> [(Reach, usize); 2] {
        let home = if self.land == NO_LAND {
            Reach::House
        } else {
            Reach::HouseOnLand
        };
        [(Reach::Anywhere, STEPS_ANYWHERE), (home, STEPS_AT_HOME)]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Press(KeyCode),
    Switch(Installation),
    TurnHouse,
    Undo,
    ClickRun(usize),
    FrontView(usize),
    Select(Paintable),
    Click(Vec2),
    DoubleClick(Vec2),
    Drag(Grip, Vec2, Vec2),
    DragFromCard(Grip, Vec2),
    Zoom(f32),
    SaveAs(&'static str),
    Open(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Reach {
    Anywhere,
    House,
    HouseOnLand,
}

// why: the same seed must give the same walk on every machine
struct Random(u64);

impl Random {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn pick<T: Copy>(&mut self, options: &[T]) -> Option<T> {
        let count = u64::try_from(options.len()).ok()?;
        let number = self.roll().checked_rem(count)?;
        options.get(usize::try_from(number).ok()?).copied()
    }

    fn whole_between(&mut self, low: f32, high: f32) -> f32 {
        const SHARES: u16 = 1000;
        let share = u16::try_from(self.roll() % u64::from(SHARES)).unwrap_or_default();
        low.lerp(high, f32::from(share) / f32::from(SHARES)).round()
    }

    fn place_in(&mut self, area: Rect) -> Vec2 {
        Vec2::new(
            self.whole_between(area.min.x, area.max.x),
            self.whole_between(area.min.y, area.max.y),
        )
    }

    fn step(&mut self, reach: Reach, parts: &[Paintable]) -> Option<Step> {
        let kinds = match reach {
            Reach::Anywhere => 16,
            Reach::House | Reach::HouseOnLand => 13,
        };
        let roll = self.roll();
        Some(match roll % kinds {
            // why: the unused part of the roll decides, so that every seed keeps its other steps
            0..=4 => {
                let key = self.pick(&KEYS)?;
                let other = (roll / kinds)
                    .is_multiple_of(2)
                    .then(|| instead_of(key, reach, roll / kinds / 2));
                other.flatten().unwrap_or(Step::Press(key))
            }
            5 | 6 => Step::Select(self.pick(parts)?),
            7 => Step::Click(self.place_in(FREE_VIEW)),
            8 | 9 => Step::Drag(
                self.pick(&GRIPS)?,
                self.place_in(FREE_VIEW),
                self.place_in(DRAG_ENDS),
            ),
            10 => Step::DragFromCard(self.pick(&GRIPS)?, self.place_in(FREE_VIEW)),
            11 => Step::Zoom(self.whole_between(-MOST_ZOOM_LINES, MOST_ZOOM_LINES)),
            12 => Step::DoubleClick(self.place_in(FREE_VIEW)),
            13 => Step::SaveAs(self.pick(&HOUSES)?),
            _ => Step::Open(self.pick(&CHOICES)?),
        })
    }
}

// why: a step of a newer feature takes half of the presses of a key, so that every seed keeps its other steps
fn instead_of(key: KeyCode, reach: Reach, rest: u64) -> Option<Step> {
    const MOST_ROWS: u64 = 60;
    // why: a walk takes the remainder, as houses differ in their numbers of rows and walls
    let number = usize::try_from(rest % MOST_ROWS).ok()?;
    let steps = [
        (KeyCode::KeyE, Step::Switch(Installation::HeatPump)),
        (KeyCode::KeyU, Step::Switch(Installation::Ventilation)),
        (KeyCode::KeyC, Step::TurnHouse),
        (KeyCode::KeyM, Step::Undo),
        (KeyCode::KeyT, Step::ClickRun(number)),
        (KeyCode::KeyW, Step::FrontView(number)),
    ];
    let (_, step) = steps.into_iter().find(|(replaced, _)| *replaced == key)?;
    // why: without a land there is nothing to edit, and undo cannot reach the file of a land that is left
    let is_edit = matches!(step, Step::TurnHouse | Step::Undo);
    (reach == Reach::HouseOnLand || !is_edit).then_some(step)
}

type Camera = (Orbit, Transform, Projection);

struct Home {
    walk: &'static Walk,
    camera: Camera,
    picture: Picture,
}

impl Home {
    fn of(walk: &'static Walk, stage: &mut Stage) -> Result<Self> {
        open_home(walk, stage)?;
        stage.move_to(FREE_VIEW.center())?;
        let picture = stage.picture()?;
        let world = stage.app.world_mut();
        let mut cameras = world.query::<(&Orbit, &Transform, &Projection)>();
        let (orbit, transform, projection) = cameras.single(world)?;
        Ok(Self {
            walk,
            camera: (*orbit, *transform, projection.clone()),
            picture,
        })
    }

    fn return_from(&self, reach: Reach, stage: &mut Stage) -> Result {
        if reach == Reach::Anywhere {
            open_home(self.walk, stage)?;
        }
        let world = stage.app.world_mut();
        let camera = world
            .query_filtered::<Entity, With<Orbit>>()
            .single(world)?;
        world.entity_mut(camera).insert(self.camera.clone());
        stage.move_to(FREE_VIEW.center())
    }

    fn compare(&self, stage: &mut Stage, name: &str) -> Result {
        let difference = stage.picture()?.difference(&self.picture)?;
        if difference.changed_pixels == 0 {
            return Ok(());
        }
        let path = picture_path("diff", name);
        difference.picture.save(&path)?;
        Err(format!(
            "{} pixels differ from the start after everything was turned off, see {}",
            difference.changed_pixels,
            path.display()
        )
        .into())
    }
}

pub(super) fn save_as(house: &str, path: &Path) -> Result {
    let text = files::read(&Path::new(PROJECT_FOLDER).join(house))?;
    files::replace_file(path, &text)?;
    Ok(())
}

// why: without a window nothing watches the file, and this makes the app read it again in the same way
pub(super) fn reload_house(stage: &mut Stage) -> Result {
    stage
        .app
        .world_mut()
        .resource_mut::<HouseFile>()
        .set_changed();
    stage.settle()
}

fn open(stage: &mut Stage, choice: &str) -> Result {
    stage.click(PROJECT_MENU)?;
    stage.click(choice)
}

fn open_home(walk: &Walk, stage: &mut Stage) -> Result {
    for house in HOUSES {
        save_as(house, Path::new(house))?;
    }
    open(stage, walk.house)?;
    open(stage, walk.land)?;
    reload_house(stage)
}

// why: a model that loads at another moment must not change which part a seed selects
fn parts(stage: &mut Stage) -> Vec<Paintable> {
    let world = stage.app.world_mut();
    let mut parts: Vec<_> = world.query::<&Paintable>().iter(world).copied().collect();
    parts.sort_by_cached_key(|part| format!("{part:?}"));
    parts.dedup();
    parts
}

fn take(step: Step, stage: &mut Stage) -> Result {
    match step {
        Step::Press(key) => stage.press_key(key),
        Step::Switch(installation) => {
            stage.app.world_mut().trigger(SwitchOverlay(installation));
            stage.settle()
        }
        Step::TurnHouse => {
            for key in [MOVE_HOUSE_KEY, KeyCode::KeyR, MOVE_HOUSE_KEY] {
                stage.press_key(key)?;
            }
            Ok(())
        }
        Step::Undo => undo(stage),
        Step::ClickRun(number) => click_run(stage, number),
        Step::FrontView(number) => show_front_view(stage, number),
        Step::Select(part) => {
            stage.app.insert_resource(Selection(Some(part)));
            stage.settle()
        }
        Step::Click(place) => {
            stage.click_at(place)?;
            stage.settle()
        }
        Step::DoubleClick(place) => stage.double_click_at(place),
        Step::Drag(grip, from, to) => stage.drag(grip, from, to),
        Step::DragFromCard(grip, to) => {
            let card = stage.control(PROJECT_MENU)?;
            stage.drag(grip, card.area.center(), to)
        }
        Step::Zoom(lines) => {
            stage.move_to(FREE_VIEW.center())?;
            stage.zoom_in(lines)
        }
        Step::SaveAs(house) => {
            let path = stage.get::<HouseFile>()?.0.clone();
            save_as(house, &path)?;
            reload_house(stage)
        }
        Step::Open(choice) => open(stage, choice),
    }
}

// why: every other time the pinned row if there is one, as a random row would hardly ever release it
fn click_run(stage: &mut Stage, number: usize) -> Result {
    if stage.run_rows().is_empty() {
        stage.app.insert_resource(PlumbingTab::Fixtures);
        stage
            .app
            .insert_resource(Selection::of(Installation::Plumbing));
        stage.settle()?;
    }
    let rows = stage.run_rows();
    let pinned = rows.iter().find(|row| row.is_checked);
    let any = (number.checked_rem(rows.len())).and_then(|number| rows.get(number));
    let row = pinned.filter(|_| number.is_multiple_of(2)).or(any);
    stage.click_control(row.ok_or("no run has a row")?)?;
    stage.settle()
}

fn show_front_view(stage: &mut Stage, number: usize) -> Result {
    let walls = stage.get::<House>()?.walls.len();
    let wall = number.checked_rem(walls).ok_or("the house has no walls")?;
    stage
        .app
        .insert_resource(Selection(Some(Paintable::Wall(wall))));
    stage.settle()?;
    stage.click("Front view")
}

fn undo(stage: &mut Stage) -> Result {
    stage.press_key_with(KeyCode::SuperLeft, KeyCode::KeyZ)
}

fn undo_everything(stage: &mut Stage) -> Result {
    // why: an edit that cannot be undone stays, and would be tried forever
    for _ in 0..STEPS_AT_HOME {
        if stage.get::<History>()?.is_empty() {
            return Ok(());
        }
        undo(stage)?;
    }
    Err("an edit is still not undone".into())
}

fn fail_if_unhealthy(stage: &mut Stage) -> Result {
    fail_on_problems(stage)?;
    let world = stage.app.world_mut();
    let camera = world
        .query_filtered::<&Transform, With<Camera3d>>()
        .single(world)?;
    if camera.is_finite() {
        Ok(())
    } else {
        Err(format!("the camera is at {camera:?}").into())
    }
}

// why: a change that changes nothing would still make the app clean up, and hide what Escape left behind
fn reset<R: Resource<Mutability = Mutable> + Default + PartialEq>(world: &mut World) {
    world.resource_mut::<R>().set_if_neq(R::default());
}

fn turn_off<R: Resource<Mutability = Mutable> + Default + PartialEq>(stage: &mut Stage) -> Result {
    reset::<R>(stage.app.world_mut());
    stage.settle()
}

fn fail_if_left<C: Component>(stage: &mut Stage) -> Result {
    let count = stage.count::<C>();
    if count == 0 {
        return Ok(());
    }
    let name = type_name::<C>();
    Err(format!("{count} entities are still {name} after Escape and without overlays").into())
}

fn fail_if_isolated(stage: &Stage) -> Result {
    let (isolation, pinned) = (stage.get::<Isolation>()?, stage.get::<PinnedRun>()?);
    if *isolation == Isolation::default() && *pinned == PinnedRun::default() {
        return Ok(());
    }
    Err(format!("{isolation:?} and {pinned:?} are left without overlays").into())
}

// why: in the view of a wall the first presses close an open page and release a pinned run
fn leave_with_escape(stage: &mut Stage) -> Result {
    const MOST_PRESSES: usize = 3;
    for _ in 0..MOST_PRESSES {
        stage.press_key(KeyCode::Escape)?;
        if !matches!(stage.get::<View>()?, View::Wall { .. }) {
            return Ok(());
        }
    }
    Err("Escape does not lead out of the view of a wall".into())
}

fn turn_everything_off(stage: &mut Stage) -> Result {
    leave_with_escape(stage)?;
    turn_off::<Overlays>(stage)?;
    fail_if_left::<Revealed>(stage)?;
    fail_if_left::<Replaced>(stage)?;
    fail_if_isolated(stage)?;
    turn_off::<View>(stage)?;
    turn_off::<PlanStyle>(stage)?;
    turn_off::<WallTypes>(stage)?;
    turn_off::<Roofs>(stage)?;
    turn_off::<Doors>(stage)?;
    turn_off::<ClearedPlants>(stage)?;
    turn_off::<DebugInfo>(stage)?;
    // why: a tool of the land opens the page of the land
    turn_off::<HouseTab>(stage)?;
    undo_everything(stage)?;
    fail_if_unhealthy(stage)
}

fn wander(
    walk: &'static Walk,
    check: &str,
    seed: u64,
    stage: &mut Stage,
    steps: &mut Vec<Step>,
) -> Result {
    let mut random = Random(seed);
    let home = Home::of(walk, stage)?;
    for (reach, count) in walk.stages() {
        for _ in 0..count {
            let parts = parts(stage);
            let step = random.step(reach, &parts).ok_or("the house has no parts")?;
            steps.push(step);
            take(step, stage)?;
            fail_if_unhealthy(stage)?;
        }
        turn_everything_off(stage)?;
        home.return_from(reach, stage)?;
        home.compare(stage, check)?;
    }
    Ok(())
}

fn list(steps: &[Step]) -> String {
    let lines = (1..).zip(steps);
    let lines: Vec<_> = lines
        .map(|(number, step)| format!("      {number:3}. {step:?}"))
        .collect();
    lines.join("\n")
}

fn check_walk(walk: &'static Walk, check: &str, seed: u64) -> Result {
    let mut steps = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut stage = Stage::open(walk.opening)?;
        if walk.light == Light::Night {
            scenes::night(&mut stage);
            stage.settle()?;
        }
        let result = wander(walk, check, seed, &mut stage, &mut steps);
        if result.is_err() {
            stage.picture()?.save(&picture_path("failed", check))?;
        }
        result
    }));
    // why: a panic would end the process before the steps that led to it are printed
    let problem = match result {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "the app panicked, see target/visual/log.txt".to_owned(),
    };
    Err(format!(
        "{}\n      with seed {seed} after {} steps:\n{}",
        problem.trim(),
        steps.len(),
        list(&steps)
    )
    .into())
}

pub(super) fn names() -> impl Iterator<Item = String> {
    WALKS.iter().flat_map(|walk| {
        walk.seeds
            .iter()
            .map(|seed| format!("{PREFIX}{}-{seed}", walk.name))
    })
}

// why: a name may end with any seed, so that a walk can be tried without changing the code
pub(super) fn check(report: &mut Report, name: &str) {
    for walk in WALKS {
        if let Some(seed) = walk.seed_in(name) {
            report.check(name, || check_walk(walk, name, seed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, mem};

    const PARTS: [Paintable; 2] = [Paintable::Wall(0), Paintable::Slab(1)];

    fn steps(seed: u64, reach: Reach) -> Vec<Step> {
        take_steps(&mut Random(seed), reach, 300)
    }

    fn take_steps(random: &mut Random, reach: Reach, count: usize) -> Vec<Step> {
        (0..count)
            .map(|_| random.step(reach, &PARTS).unwrap())
            .collect()
    }

    fn steps_of(walk: &Walk, seed: u64) -> Vec<Step> {
        let mut random = Random(seed);
        let stages = walk.stages().into_iter();
        stages
            .flat_map(|(reach, count)| take_steps(&mut random, reach, count))
            .collect()
    }

    fn undoes_a_turn(walk: &Walk, seed: u64) -> bool {
        let steps = steps_of(walk, seed);
        let mut after_turn = steps.iter().skip_while(|step| **step != Step::TurnHouse);
        after_turn.any(|step| *step == Step::Undo)
    }

    #[test]
    fn a_standard_walk_on_every_land_undoes_a_turn_of_the_house() {
        for walk in WALKS.iter().filter(|walk| walk.land != NO_LAND) {
            let found = walk.seeds.iter().any(|&seed| undoes_a_turn(walk, seed));
            assert!(found, "{}", walk.name);
        }
    }

    #[test]
    fn standard_walks_pin_runs_and_click_again_to_release_them() {
        let clicks = |(walk, seed): (&Walk, u64)| -> Vec<usize> {
            let steps = steps_of(walk, seed).into_iter();
            let rows = steps.filter_map(|step| {
                if let Step::ClickRun(row) = step {
                    Some(row)
                } else {
                    None
                }
            });
            rows.collect()
        };
        let walks = WALKS
            .iter()
            .flat_map(|walk| walk.seeds.iter().map(move |&seed| (walk, seed)));
        let clicks: Vec<_> = walks.map(clicks).collect();
        assert!(clicks.iter().filter(|rows| !rows.is_empty()).count() > 3);
        let releases = |rows: &&Vec<usize>| rows.iter().skip(1).any(|row| row.is_multiple_of(2));
        assert!(clicks.iter().any(|rows| releases(&rows)));
    }

    #[test]
    fn a_seed_always_gives_the_same_steps_and_another_seed_others() {
        assert_eq!(steps(7, Reach::Anywhere), steps(7, Reach::Anywhere));
        assert_ne!(steps(7, Reach::Anywhere), steps(8, Reach::Anywhere));
    }

    #[test]
    fn a_walk_takes_every_kind_of_step_but_stays_at_home_when_asked() {
        let kinds = |reach| {
            let steps = steps(1, reach);
            steps.iter().map(mem::discriminant).collect::<HashSet<_>>()
        };
        assert_eq!(kinds(Reach::Anywhere).len(), 12);
        assert_eq!(kinds(Reach::House).len(), 10);
        assert_eq!(kinds(Reach::HouseOnLand).len(), 12);
        let leaves = |step: &Step| matches!(step, Step::SaveAs(_) | Step::Open(_));
        let edits = |step: &Step| matches!(step, Step::TurnHouse | Step::Undo);
        for (reach, can_leave, can_edit) in [
            (Reach::Anywhere, true, false),
            (Reach::House, false, false),
            (Reach::HouseOnLand, false, true),
        ] {
            let steps = steps(1, reach);
            assert_eq!(steps.iter().any(leaves), can_leave);
            assert_eq!(steps.iter().any(edits), can_edit);
        }
    }

    #[test]
    fn a_reset_counts_as_a_change_only_when_the_value_was_another() {
        let mut world = World::new();
        for (view, is_change) in [(View::default(), false), (View::Plan, true)] {
            world.insert_resource(view);
            world.clear_trackers();
            reset::<View>(&mut world);
            assert_eq!(*world.resource::<View>(), View::default());
            assert_eq!(world.is_resource_changed::<View>(), is_change, "{view:?}");
        }
    }

    #[test]
    fn places_stay_in_the_free_part_of_the_window() {
        let mut random = Random(3);
        assert!((0..300).all(|_| FREE_VIEW.contains(random.place_in(FREE_VIEW))));
    }

    #[test]
    fn a_check_can_be_named_with_any_seed() {
        let seeds = |name: &str| -> Vec<_> {
            let seeds = WALKS.iter().filter_map(|walk| walk.seed_in(name));
            seeds.collect()
        };
        assert_eq!(seeds("wander-maja-80-4711"), [4711]);
        for name in ["wander-maja-80", "wander-askersund-x", "askersund-day"] {
            assert!(seeds(name).is_empty(), "{name}");
        }
        for name in names() {
            assert_eq!(seeds(&name).len(), 1, "{name}");
        }
    }
}
