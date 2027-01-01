use crate::{
    house::{HouseFile, paintable::Paintable},
    inspect::selection::ClickMode,
    land::{
        LandFolder, LandSystems,
        site::{self, Site},
    },
    surfaces::surface::Surface,
};
use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
    window::RequestRedraw,
};
use std::{collections::VecDeque, io, path::PathBuf};

const UNDO_KEY: KeyCode = KeyCode::KeyZ;
const MOST_EDITS: usize = 100;

// why: Ctrl works in every browser, and a Mac app is used with Cmd, though both work in both
pub(crate) const SHORTCUT: &str = if cfg!(target_arch = "wasm32") {
    "Ctrl + Z"
} else {
    "Cmd + Z"
};

#[derive(Debug, Clone, PartialEq)]
enum Edit {
    // why: the whole state before the edit, so that no kind of edit needs its own way back
    Site(Site),
    Finish {
        part: Paintable,
        before: Surface,
        after: Surface,
    },
}

#[derive(Resource, Debug, Default, PartialEq)]
pub(crate) struct History {
    edits: VecDeque<Edit>,
    noted_site: Option<Site>,
}

#[derive(Event)]
pub(crate) struct Undo;

impl History {
    pub(crate) fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    pub(crate) fn note_finish(&mut self, part: Paintable, before: Surface, after: Surface) {
        if before != after {
            self.push(Edit::Finish {
                part,
                before,
                after,
            });
        }
    }

    fn note_site(&mut self, site: &Site) {
        if let Some(before) = self.noted_site.replace(site.clone())
            && before != *site
        {
            self.push(Edit::Site(before));
        }
    }

    fn push(&mut self, edit: Edit) {
        if self.edits.len() == MOST_EDITS {
            self.edits.pop_front();
        }
        self.edits.push_back(edit);
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<History>()
        .add_observer(undo.run_if(site::is_at_rest))
        .add_systems(
            Update,
            (
                forget
                    .run_if(resource_changed::<HouseFile>.or_eager(resource_changed::<LandFolder>)),
                undo_with_key,
            )
                .chain(),
        )
        .add_systems(
            PostUpdate,
            // why: this set waits until the house rests, so a whole drag is one edit
            note_site
                .run_if(resource_exists::<Site>)
                .in_set(LandSystems::Drape),
        );
}

// why: a repainted house is read again from the same file, which is no reason to forget
fn forget(
    file: Res<HouseFile>,
    folder: Res<LandFolder>,
    mut known_house: Local<Option<PathBuf>>,
    mut history: ResMut<History>,
) {
    let is_other_house = known_house.as_ref() != Some(&file.0);
    if is_other_house {
        *known_house = Some(file.0.clone());
    }
    if folder.is_changed() {
        history.set_if_neq(History::default());
    } else if is_other_house && !history.is_empty() {
        // why: the land stays as it was noted, and is not noted again if the other house cannot be read
        history.edits.clear();
    }
}

fn note_site(site: Res<Site>, mut history: ResMut<History>) {
    history.note_site(&site);
}

fn asks_for_undo(keys: &ButtonInput<KeyCode>, mode: ClickMode) -> bool {
    // why: a slow frame can hold the whole shortcut, up to the release of Cmd
    let was_held =
        |key_codes: [KeyCode; 2]| keys.any_pressed(key_codes) || keys.any_just_released(key_codes);
    let has_command = was_held([KeyCode::SuperLeft, KeyCode::SuperRight])
        || was_held([KeyCode::ControlLeft, KeyCode::ControlRight]);
    // why: with Shift this shortcut means redo everywhere else
    let has_shift = was_held([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if has_command {
        !has_shift
    } else {
        mode == ClickMode::EditTrees
    }
}

// why: browsers on macOS never report the release of a letter pressed with Cmd, so ButtonInput would miss the next press
fn undo_with_key(
    mut presses: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<ClickMode>,
    mut commands: Commands,
) {
    for press in presses.read() {
        let is_new_press = press.state == ButtonState::Pressed && !press.repeat;
        if is_new_press && press.key_code == UNDO_KEY && asks_for_undo(&keys, *mode) {
            commands.trigger(Undo);
        }
    }
}

fn undo(
    _: On<Undo>,
    mut history: ResMut<History>,
    site: Option<ResMut<Site>>,
    mut file: ResMut<HouseFile>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // why: an edit of this very frame is not noted yet, and would be lost
    if let Some(site) = &site {
        history.note_site(site);
    }
    let Some(edit) = history.edits.back().cloned() else {
        return;
    };
    match edit {
        Edit::Site(before) => {
            if let Some(mut site) = site {
                // why: the way back must not count as a new edit
                history.noted_site = Some(before.clone());
                *site = before;
            } else {
                warn!("Cannot undo an edit of a land that is not open");
            }
        }
        Edit::Finish {
            part,
            before,
            after,
        } => match restore_finish(&file, part, before, after) {
            // why: the house is read again, so that it always shows what the file says
            Ok(Restored::Yes) => file.set_changed(),
            Ok(Restored::ChangedSince) => {
                warn!("Cannot undo the finish {after:?} of {part:?}, which has changed since");
            }
            Err(error) => {
                error!("Cannot undo the finish {after:?} of {part:?}: {error}");
                return;
            }
        },
    }
    history.edits.pop_back();
    redraw.write(RequestRedraw);
}

enum Restored {
    Yes,
    ChangedSince,
}

// why: asks the file and not the shown house, because the user may have edited it a moment ago
fn restore_finish(
    file: &HouseFile,
    part: Paintable,
    before: Surface,
    after: Surface,
) -> io::Result<Restored> {
    if file.surface(part)? != Some(after) {
        return Ok(Restored::ChangedSince);
    }
    file.repaint(part, before)?;
    Ok(Restored::Yes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{files, house::paintable::Finish, land::site::Drag};
    use bevy::input::{
        InputPlugin,
        keyboard::{Key, NativeKey},
    };
    use std::{env, fs};

    const HOUSE: &str = "House(name: \"Test\", walls: [], finishes: Finishes(roof: RoofTiles))";
    const ROOF: Paintable = Paintable::Finish(Finish::Roof);
    const POSTS: Paintable = Paintable::Finish(Finish::Posts);

    struct Project {
        app: App,
        folder: PathBuf,
    }

    impl Drop for Project {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.folder).unwrap();
        }
    }

    impl Project {
        fn open(test: &str) -> Self {
            let name = format!("house-3d-history-{test}-{}", std::process::id());
            let folder = env::temp_dir().join(name);
            fs::create_dir_all(&folder).unwrap();
            let house = folder.join("house.ron");
            files::replace_file(&house, HOUSE).unwrap();
            let mut app = App::new();
            app.add_plugins(InputPlugin)
                .init_resource::<ClickMode>()
                .init_resource::<Drag>()
                .init_resource::<Site>()
                .insert_resource(HouseFile(house))
                .insert_resource(LandFolder(None))
                .add_message::<RequestRedraw>()
                .configure_sets(
                    PostUpdate,
                    LandSystems::Drape.run_if(resource_exists_and_changed::<Site>),
                )
                .add_plugins(plugin);
            app.update();
            Self { app, folder }
        }

        fn turn(&mut self, degrees: f32) {
            self.app.world_mut().resource_mut::<Site>().turn(degrees);
            self.app.update();
        }

        fn rotation(&self) -> f32 {
            self.app.world().resource::<Site>().rotation
        }

        fn file(&self) -> &HouseFile {
            self.app.world().resource::<HouseFile>()
        }

        fn surface(&self, part: Paintable) -> Surface {
            self.file().surface(part).unwrap().unwrap()
        }

        fn paint(&mut self, part: Paintable, after: Surface) {
            let before = self.surface(part);
            self.file().repaint(part, after).unwrap();
            let world = self.app.world_mut();
            world
                .resource_mut::<History>()
                .note_finish(part, before, after);
            world.resource_mut::<HouseFile>().set_changed();
            self.app.update();
        }

        fn undo(&mut self) {
            self.app.world_mut().trigger(Undo);
            self.app.update();
        }

        fn send_key(&mut self, key_code: KeyCode, state: ButtonState, repeat: bool) {
            self.app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat,
                window: Entity::PLACEHOLDER,
            });
        }

        fn edit_count(&self) -> usize {
            self.app.world().resource::<History>().edits.len()
        }
    }

    #[test]
    fn edits_are_undone_in_reverse_order_and_undoing_is_no_edit() {
        let mut project = Project::open("order");
        let (roof, posts) = (project.surface(ROOF), project.surface(POSTS));
        project.turn(5.0);
        project.paint(ROOF, Surface::SteelTiles);
        project.turn(5.0);
        project.paint(POSTS, Surface::WeatheredWood);
        assert_ne!((roof, posts), (Surface::SteelTiles, Surface::WeatheredWood));
        for (edits_left, rotation, roof, posts) in [
            (3, 10.0, Surface::SteelTiles, posts),
            (2, 5.0, Surface::SteelTiles, posts),
            (1, 5.0, roof, posts),
            (0, 0.0, roof, posts),
            (0, 0.0, roof, posts),
        ] {
            project.undo();
            assert_eq!(project.edit_count(), edits_left);
            assert!((project.rotation() - rotation).abs() < 1e-4);
            assert_eq!(project.surface(ROOF), roof);
            assert_eq!(project.surface(POSTS), posts);
        }
    }

    #[test]
    fn an_edit_that_changes_nothing_is_not_kept() {
        let mut project = Project::open("same");
        project.turn(0.0);
        let roof = project.surface(ROOF);
        project.paint(ROOF, roof);
        assert_eq!(project.edit_count(), 0);
    }

    #[test]
    fn an_edit_and_undo_in_the_same_frame_leave_nothing_behind() {
        let mut project = Project::open("same-frame");
        project.turn(5.0);
        project.app.world_mut().resource_mut::<Site>().turn(20.0);
        project.undo();
        assert!((project.rotation() - 5.0).abs() < 1e-4);
        assert_eq!(project.edit_count(), 1);
    }

    #[test]
    fn a_finish_that_changed_since_is_dropped_and_stays() {
        let mut project = Project::open("stale");
        project.turn(5.0);
        project.paint(ROOF, Surface::SteelTiles);
        project.file().repaint(ROOF, Surface::StandingSeam).unwrap();
        project.undo();
        assert_eq!(project.surface(ROOF), Surface::StandingSeam);
        assert_eq!(project.edit_count(), 1);
        assert!((project.rotation() - 5.0).abs() < 1e-4);
    }

    #[test]
    fn a_failed_write_keeps_the_edit() {
        let mut project = Project::open("failed");
        let roof = project.surface(ROOF);
        project.paint(ROOF, Surface::SteelTiles);
        let in_the_way = project.folder.join("house.ron.part");
        fs::create_dir(&in_the_way).unwrap();
        project.undo();
        assert_eq!(project.surface(ROOF), Surface::SteelTiles);
        assert_eq!(project.edit_count(), 1);

        fs::remove_dir(&in_the_way).unwrap();
        project.undo();
        assert_eq!(project.surface(ROOF), roof);
        assert_eq!(project.edit_count(), 0);
    }

    #[test]
    fn another_house_or_land_clears_the_history_but_the_same_house_read_again_does_not() {
        let mut project = Project::open("other");
        let reload = |world: &mut World| world.resource_mut::<HouseFile>().set_changed();
        let other_house = |world: &mut World| {
            world.insert_resource(HouseFile("other.ron".into()));
        };
        let other_land = |world: &mut World| {
            world.insert_resource(LandFolder(Some("other".into())));
            world.insert_resource(Site {
                position: Vec2::ONE,
                ..default()
            });
        };
        for (change, edits_left) in [
            (reload as fn(&mut World), 1),
            (other_house, 0),
            (other_land, 0),
        ] {
            project.turn(5.0);
            assert_eq!(project.edit_count(), 1);
            change(project.app.world_mut());
            project.app.update();
            assert_eq!(project.edit_count(), edits_left);
            project.undo();
            assert_eq!(project.edit_count(), 0);
        }
        assert_eq!(
            project.app.world().resource::<Site>().position,
            Vec2::ONE,
            "the first place on a land is no edit"
        );
    }

    #[test]
    fn a_house_that_cannot_be_read_does_not_cost_the_next_edit() {
        let mut project = Project::open("unreadable");
        project.turn(5.0);
        project.app.insert_resource(HouseFile("broken.ron".into()));
        project.app.update();
        assert_eq!(project.edit_count(), 0);
        project.turn(5.0);
        assert_eq!(project.edit_count(), 1);
        project.undo();
        assert!((project.rotation() - 5.0).abs() < 1e-4);
    }

    #[test]
    fn the_shortcut_works_again_without_a_release_but_not_while_the_key_repeats() {
        let mut project = Project::open("no-release");
        for _ in 0..3 {
            project.turn(5.0);
        }
        project.send_key(KeyCode::SuperLeft, ButtonState::Pressed, false);
        for (repeat, edits_left) in [(false, 2), (true, 2), (false, 1)] {
            project.send_key(UNDO_KEY, ButtonState::Pressed, repeat);
            project.app.update();
            assert_eq!(project.edit_count(), edits_left);
        }
    }

    #[test]
    fn a_shortcut_within_one_slow_frame_still_undoes() {
        let mut project = Project::open("slow");
        project.turn(5.0);
        project.send_key(KeyCode::SuperLeft, ButtonState::Pressed, false);
        project.send_key(UNDO_KEY, ButtonState::Pressed, false);
        project.send_key(KeyCode::SuperLeft, ButtonState::Released, false);
        project.app.update();
        assert_eq!(project.edit_count(), 0);
    }

    #[test]
    fn only_the_newest_edits_are_kept() {
        let mut project = Project::open("newest");
        for _ in 0..MOST_EDITS + 3 {
            project.turn(1.0);
        }
        assert_eq!(project.edit_count(), MOST_EDITS);
        for _ in 0..MOST_EDITS {
            project.undo();
        }
        assert_eq!(project.edit_count(), 0);
        assert!((project.rotation() - 3.0).abs() < 1e-3);
    }

    #[test]
    fn a_shortcut_undoes_one_edit_with_any_tool_and_the_plain_key_only_with_trees() {
        use ClickMode::{ChooseEntry, EditTrees, Look, MoveHouse};
        use KeyCode::{ControlLeft, ShiftLeft, SuperRight};
        for (held, undoing_modes) in [
            (&[][..], &[EditTrees][..]),
            (&[SuperRight], &[Look, MoveHouse, ChooseEntry, EditTrees]),
            (&[ControlLeft], &[Look, MoveHouse, ChooseEntry, EditTrees]),
            (&[SuperRight, ShiftLeft], &[]),
        ] {
            for mode in [Look, MoveHouse, ChooseEntry, EditTrees] {
                let mut project = Project::open("keys");
                project.turn(5.0);
                project.turn(5.0);
                project.app.insert_resource(mode);
                for &key in held {
                    project.send_key(key, ButtonState::Pressed, false);
                }
                project.send_key(UNDO_KEY, ButtonState::Pressed, false);
                project.app.update();
                let undone = 2 - project.edit_count();
                let expected = usize::from(undoing_modes.contains(&mode));
                assert_eq!(undone, expected, "{held:?} {mode:?}");
            }
        }
    }
}
