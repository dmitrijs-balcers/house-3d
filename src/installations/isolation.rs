use crate::{
    house::House,
    inspect::{
        reveal::Reveal,
        selection::{self, DESELECT_KEY, Selection},
    },
    installations::{fixture_runs, overlays::Overlays},
    panel::PanelSystems,
    ui::{popover, widget},
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    input::common_conditions::input_just_pressed,
    picking::hover::Hovered,
    prelude::*,
    ui::Checked,
    ui_widgets::Activate,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunId {
    Circuit(u16),
    Fixture(usize),
}

#[derive(Component, Debug, Clone, PartialEq)]
pub(crate) enum Serves {
    // why: a part that all runs share, so it belongs to whichever run is looked at
    Every,
    Runs(Vec<RunId>),
}

impl Serves {
    // why: no row names these, so they only step back while another run is looked at
    pub(crate) const UNLISTED: Self = Self::Runs(Vec::new());

    pub(crate) fn includes(&self, run: RunId) -> bool {
        match self {
            Self::Every => true,
            Self::Runs(runs) => runs.contains(&run),
        }
    }
}

#[derive(Component)]
pub(crate) struct RunRow(pub(crate) RunId);

#[derive(Component)]
struct OwnLayers(RenderLayers);

// why: the lines of the plan are gizmos, which ignore visibility but not layers
pub(crate) fn dimmable(serves: Serves, layers: RenderLayers) -> impl Bundle {
    (serves, OwnLayers(layers.clone()), layers)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct HoveredRun(Option<RunId>);

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct PinnedRun(Option<RunId>);

impl PinnedRun {
    fn toggled(self, run: RunId) -> Self {
        Self((self.0 != Some(run)).then_some(run))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Standing {
    Usual,
    Isolated,
    Dimmed,
}

// why: empty while nothing is isolated, and with several runs for a selected fixture
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(crate) struct Isolation(Vec<RunId>);

impl Isolation {
    // why: a run that is not drawn, or is gone since a reload, would only dim all the others
    fn of(
        hovered: HoveredRun,
        pinned: PinnedRun,
        selected: Vec<RunId>,
        is_drawn: impl Fn(RunId) -> bool,
    ) -> Self {
        let drawn = |runs: Vec<RunId>| -> Vec<RunId> {
            runs.into_iter().filter(|run| is_drawn(*run)).collect()
        };
        let choices = [
            Vec::from_iter(hovered.0),
            Vec::from_iter(pinned.0),
            selected,
        ];
        let isolated = choices.into_iter().map(drawn).find(|runs| !runs.is_empty());
        Self(isolated.unwrap_or_default())
    }

    #[cfg(test)]
    pub(crate) fn to(runs: Vec<RunId>) -> Self {
        Self(runs)
    }

    pub(crate) fn standing(&self, serves: &Serves) -> Standing {
        match serves {
            Serves::Every => Standing::Usual,
            Serves::Runs(_) if self.0.is_empty() => Standing::Usual,
            Serves::Runs(runs) if runs.iter().any(|run| self.0.contains(run)) => Standing::Isolated,
            Serves::Runs(_) => Standing::Dimmed,
        }
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Isolate;

pub fn plugin(app: &mut App) {
    app.init_resource::<PinnedRun>()
        .init_resource::<Isolation>()
        .add_observer(toggle)
        .add_systems(
            Update,
            release_with_key
                .run_if(input_just_pressed(DESELECT_KEY))
                // why: the key then only closes the menu
                .run_if(not(popover::is_any_open))
                .before(popover::close_on_outside_click)
                .before(selection::deselect),
        )
        .add_systems(
            PostUpdate,
            (release, isolate, (dim, mark_pinned_rows))
                .chain()
                .in_set(Isolate)
                // why: another view or page brings new drawings and rows while the run stays isolated
                .after(Reveal)
                .after(PanelSystems::Summary)
                .before(widget::Style)
                .before(VisibilitySystems::VisibilityPropagate),
        );
}

fn toggle(activated: On<Activate>, rows: Query<&RunRow>, mut pinned: ResMut<PinnedRun>) {
    if let Ok(row) = rows.get(activated.entity) {
        *pinned = pinned.toggled(row.0);
    }
}

// why: a pin stays when its page closes, so a second Escape must bring all runs back
pub(crate) fn release_with_key(selection: Res<Selection>, mut pinned: ResMut<PinnedRun>) {
    if selection.0.is_none() {
        pinned.set_if_neq(PinnedRun(None));
    }
}

fn is_drawn(run: RunId, drawings: &Query<&Serves>) -> bool {
    drawings.iter().any(|serves| match serves {
        Serves::Every => false,
        Serves::Runs(runs) => runs.contains(&run),
    })
}

fn selected_runs(selection: Selection, house: Option<&House>) -> Vec<RunId> {
    house.map_or_else(Vec::new, |house| {
        fixture_runs::of_selected(selection, house)
    })
}

fn release(
    overlays: Res<Overlays>,
    selection: Res<Selection>,
    house: Option<Res<House>>,
    drawings: Query<&Serves>,
    mut pinned: ResMut<PinnedRun>,
) {
    let Some(run) = pinned.0 else {
        return;
    };
    // why: a fixture that is clicked now shows its own runs, which an older pin would dim
    let is_other_chosen =
        selection.is_changed() && !selected_runs(*selection, house.as_deref()).is_empty();
    if overlays.is_changed() || is_other_chosen || !is_drawn(run, &drawings) {
        *pinned = PinnedRun(None);
    }
}

fn isolate(
    rows: Query<(&RunRow, &Hovered)>,
    pinned: Res<PinnedRun>,
    selection: Res<Selection>,
    house: Option<Res<House>>,
    drawings: Query<&Serves>,
    mut isolation: ResMut<Isolation>,
) {
    let mut rows = rows.iter();
    let hovered = rows.find_map(|(row, hovered)| hovered.get().then_some(row.0));
    isolation.set_if_neq(Isolation::of(
        HoveredRun(hovered),
        *pinned,
        selected_runs(*selection, house.as_deref()),
        |run| is_drawn(run, &drawings),
    ));
}

fn dim(isolation: Res<Isolation>, mut drawings: Query<(&Serves, &OwnLayers, &mut RenderLayers)>) {
    for (serves, own, mut layers) in &mut drawings {
        layers.set_if_neq(match isolation.standing(serves) {
            Standing::Usual | Standing::Isolated => own.0.clone(),
            Standing::Dimmed => RenderLayers::none(),
        });
    }
}

fn mark_pinned_rows(
    pinned: Res<PinnedRun>,
    rows: Query<(Entity, &RunRow, Has<Checked>)>,
    mut commands: Commands,
) {
    for (entity, row, is_checked) in &rows {
        let is_pinned = pinned.0 == Some(row.0);
        if is_pinned != is_checked {
            widget::check(&mut commands, entity, is_pinned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::{
        self,
        paintable::{Installation, Paintable},
    };

    const FIRST: RunId = RunId::Circuit(1);
    const SECOND: RunId = RunId::Circuit(2);
    const PIPES: RunId = RunId::Fixture(1);

    #[test]
    fn the_hovered_run_wins_over_the_pinned_one_and_that_over_the_selected_fixture() {
        let all = [FIRST, SECOND, PIPES];
        for (hovered, pinned, selected, drawn, expected) in [
            (None, None, vec![], &all[..], vec![]),
            (Some(FIRST), None, vec![], &all, vec![FIRST]),
            (Some(FIRST), Some(SECOND), vec![PIPES], &all, vec![FIRST]),
            (None, Some(SECOND), vec![PIPES], &all, vec![SECOND]),
            (None, None, vec![FIRST, PIPES], &all, vec![FIRST, PIPES]),
            (None, None, vec![FIRST, PIPES], &[FIRST], vec![FIRST]),
            (Some(PIPES), Some(SECOND), vec![], &[SECOND], vec![SECOND]),
            (Some(PIPES), Some(PIPES), vec![PIPES], &[FIRST], vec![]),
        ] {
            let case = format!("{hovered:?} {pinned:?} {selected:?} {drawn:?}");
            let isolation =
                Isolation::of(HoveredRun(hovered), PinnedRun(pinned), selected, |run| {
                    drawn.contains(&run)
                });
            assert_eq!(isolation, Isolation(expected), "{case}");
        }
    }

    #[test]
    fn shared_parts_stay_and_all_runs_but_the_isolated_ones_step_back() {
        let isolation = Isolation(vec![FIRST, PIPES]);
        for (serves, expected) in [
            (Serves::Every, Standing::Usual),
            (Serves::Runs(vec![FIRST]), Standing::Isolated),
            (Serves::Runs(vec![SECOND, PIPES]), Standing::Isolated),
            (Serves::Runs(vec![SECOND]), Standing::Dimmed),
            (Serves::UNLISTED, Standing::Dimmed),
        ] {
            assert_eq!(isolation.standing(&serves), expected, "{serves:?}");
            assert_eq!(Isolation::default().standing(&serves), Standing::Usual);
        }
    }

    struct Scene {
        app: App,
        drawings: Vec<(RunId, Entity)>,
        rows: Vec<(RunId, Entity)>,
    }

    impl Scene {
        fn open(runs: &[RunId]) -> Self {
            let mut app = App::new();
            app.init_resource::<Overlays>()
                .init_resource::<Selection>()
                .init_resource::<ButtonInput<KeyCode>>()
                .insert_resource(house::askersund())
                .add_systems(
                    Update,
                    selection::deselect.run_if(input_just_pressed(DESELECT_KEY)),
                )
                .add_plugins(plugin);
            let world = app.world_mut();
            let drawings = runs.iter().map(|&run| {
                let serves = Serves::Runs(vec![run]);
                let drawing = world.spawn(dimmable(serves, RenderLayers::default()));
                (run, drawing.id())
            });
            let drawings = drawings.collect();
            let rows = runs.iter().map(|&run| {
                let row = world.spawn((RunRow(run), Hovered(false)));
                (run, row.id())
            });
            let rows = rows.collect();
            app.update();
            Self {
                app,
                drawings,
                rows,
            }
        }

        fn row(&self, run: RunId) -> Entity {
            self.rows.iter().find(|(of, _)| *of == run).unwrap().1
        }

        fn click(&mut self, run: RunId) {
            let entity = self.row(run);
            self.app.world_mut().trigger(Activate { entity });
            self.app.update();
        }

        fn hover(&mut self, run: RunId, is_hovered: bool) {
            let row = self.row(run);
            self.app
                .world_mut()
                .entity_mut(row)
                .insert(Hovered(is_hovered));
            self.app.update();
        }

        fn press_escape(&mut self) {
            let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(DESELECT_KEY);
            self.app.update();
            let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
        }

        fn shown(&self) -> Vec<RunId> {
            let world = self.app.world();
            let is_shown =
                |entity| *world.get::<RenderLayers>(entity).unwrap() != RenderLayers::none();
            let drawings = self.drawings.iter();
            drawings
                .filter(|(_, entity)| is_shown(*entity))
                .map(|(run, _)| *run)
                .collect()
        }

        fn checked(&self) -> Vec<RunId> {
            let world = self.app.world();
            let rows = self.rows.iter();
            rows.filter(|(_, row)| world.get::<Checked>(*row).is_some())
                .map(|(run, _)| *run)
                .collect()
        }
    }

    #[test]
    fn a_row_that_is_left_returns_to_the_pinned_run_until_it_is_clicked_again() {
        let all = [FIRST, SECOND, PIPES];
        let mut scene = Scene::open(&all);
        assert_eq!(scene.shown(), all);
        scene.click(FIRST);
        assert_eq!((scene.shown(), scene.checked()), (vec![FIRST], vec![FIRST]));
        scene.hover(PIPES, true);
        assert_eq!((scene.shown(), scene.checked()), (vec![PIPES], vec![FIRST]));
        scene.hover(PIPES, false);
        assert_eq!(scene.shown(), [FIRST]);
        scene.click(SECOND);
        assert_eq!(
            (scene.shown(), scene.checked()),
            (vec![SECOND], vec![SECOND])
        );
        scene.click(SECOND);
        assert_eq!((scene.shown(), scene.checked()), (all.to_vec(), vec![]));
    }

    #[test]
    fn a_pin_ends_with_its_drawing_and_with_any_switch_of_an_overlay() {
        let all = [FIRST, SECOND];
        let lose_drawing = |scene: &mut Scene| {
            let (_, first) = scene.drawings.remove(0);
            scene.app.world_mut().despawn(first);
        };
        let switch = |scene: &mut Scene| {
            let on = Overlays([Installation::Plumbing].into());
            scene.app.insert_resource(on);
        };
        let keep = |scene: &mut Scene| {
            scene
                .app
                .insert_resource(Selection(Some(Paintable::Wall(0))));
        };
        for (change, expected) in [
            (lose_drawing as fn(&mut Scene), None),
            (switch, None),
            (keep, Some(FIRST)),
        ] {
            let mut scene = Scene::open(&all);
            scene.click(FIRST);
            change(&mut scene);
            scene.app.update();
            let world = scene.app.world();
            assert_eq!(*world.resource::<PinnedRun>(), PinnedRun(expected));
            let isolated = Isolation(Vec::from_iter(expected));
            assert_eq!(*world.resource::<Isolation>(), isolated);
        }
    }

    #[test]
    fn a_second_escape_releases_a_pin_whose_page_is_closed() {
        let mut scene = Scene::open(&[FIRST, SECOND]);
        let page = Selection::of(Installation::Electrics);
        scene.app.insert_resource(page);
        scene.click(FIRST);
        scene.press_escape();
        assert_eq!(*scene.app.world().resource::<Selection>(), Selection(None));
        assert_eq!(scene.shown(), [FIRST]);
        scene.press_escape();
        assert_eq!(scene.shown(), [FIRST, SECOND]);
    }

    #[test]
    fn an_escape_that_closes_a_menu_keeps_the_pin() {
        let mut scene = Scene::open(&[FIRST, SECOND]);
        scene.app.add_systems(
            Update,
            popover::close_on_outside_click.run_if(input_just_pressed(DESELECT_KEY)),
        );
        let anchor = scene.app.world_mut().spawn(popover::Anchor).id();
        let menu = (popover::Popover, Node::default(), ChildOf(anchor));
        scene.app.world_mut().spawn(menu);
        scene.click(FIRST);
        scene.press_escape();
        assert_eq!(scene.shown(), [FIRST]);
        scene.press_escape();
        assert_eq!(scene.shown(), [FIRST, SECOND]);
    }

    #[test]
    fn a_selected_fixture_isolates_all_its_runs_in_place_of_an_older_pin() {
        let house = house::askersund();
        let (fixture, runs) = (0..house.fixtures.len())
            .map(|number| (number, fixture_runs::of_fixture(number, &house)))
            .max_by_key(|(_, runs)| runs.len())
            .unwrap();
        assert!(runs.len() > 1);
        let other = RunId::Circuit(u16::MAX);
        let all: Vec<_> = runs.iter().copied().chain([other]).collect();
        let mut scene = Scene::open(&all);
        scene.click(other);
        scene
            .app
            .insert_resource(Selection(Some(Paintable::Fixture(fixture))));
        scene.app.update();
        assert_eq!((scene.shown(), scene.checked()), (runs.clone(), vec![]));
        scene.click(runs[0]);
        assert_eq!(scene.shown(), [runs[0]]);
        scene.click(runs[0]);
        assert_eq!(scene.shown(), runs);
        scene.app.insert_resource(Selection(None));
        scene.app.update();
        assert_eq!(scene.shown(), all);
    }
}
