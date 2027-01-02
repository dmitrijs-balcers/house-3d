use crate::{
    house::{House, HouseFile},
    hud::choice::{self, Choice},
    inspect::selection::Selection,
    installations::isolation::PinnedRun,
    land::{Land, LandFolder},
    ui::{
        icon::Icon,
        popover::{Align, Anchor, ClosePopovers, Opened, Side, Trigger, popover},
        widget::{self, label, muted_text, small_muted_text, strong_text},
    },
    view::camera::View,
};
use bevy::{
    ecs::system::{SystemChangeTick, SystemParam},
    prelude::*,
    ui::{Checked, UiSystems},
    ui_widgets::Activate,
};
use std::io;

const MENU_WIDTH_PIXELS: f32 = 248.0;
const ROW_PADDING_PIXELS: f32 = 6.0;

#[derive(Component)]
struct ProjectMenu;

#[derive(Component, Clone, Copy)]
enum Line {
    House,
    Land,
}

#[derive(SystemParam)]
struct Project<'w> {
    house: Option<Res<'w, House>>,
    file: Res<'w, HouseFile>,
    land: Option<Res<'w, Land>>,
    folder: Res<'w, LandFolder>,
    ticks: SystemChangeTick,
}

impl Project<'_> {
    // why: the previous house stays when the chosen file cannot be opened
    fn opened_house(&self) -> Option<&House> {
        let house = self.house.as_ref()?;
        let is_previous = self
            .file
            .last_changed()
            .is_newer_than(house.last_changed(), self.ticks.this_run());
        (!is_previous).then_some(house)
    }

    fn line(&self, line: Line) -> String {
        match line {
            Line::House => self.opened_house().map_or_else(
                || format!("{} cannot be opened", choice::name_of(&self.file.0)),
                |house| house.name.clone(),
            ),
            Line::Land => match (&self.folder.0, &self.land) {
                (None, _) => "on a flat lawn".to_owned(),
                (Some(folder), Some(_)) => format!("on {}", choice::name_of(folder)),
                (Some(folder), None) => format!("{} cannot be opened", choice::name_of(folder)),
            },
        }
    }

    fn is_current(&self, choice: &Choice) -> bool {
        match choice {
            Choice::House(path) => *path == self.file.0,
            Choice::Land(folder) => *folder == self.folder.0,
        }
    }

    // why: the facts of the other files are unknown until they are opened
    fn fact(&self, choice: &Choice) -> Option<String> {
        if *choice == Choice::Land(None) {
            return Some("Flat lawn".to_owned());
        }
        if !self.is_current(choice) {
            return None;
        }
        let fact = match choice {
            Choice::House(_) => self
                .opened_house()
                .map(|house| format!("{:.1} m² of rooms", house.floor_area())),
            Choice::Land(_) => self
                .land
                .as_ref()
                .map(|land| format!("{:.0} m² of land", land.parcel.area())),
        };
        Some(fact.unwrap_or_else(|| "Cannot be opened".to_owned()))
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(fill_menu)
        .add_observer(choose)
        .add_systems(
            // why: after Update, where the house and the land are loaded
            PostUpdate,
            describe
                .run_if(
                    resource_exists_and_changed::<House>
                        .or_eager(resource_changed::<HouseFile>)
                        .or_eager(resource_changed::<LandFolder>)
                        .or_eager(any_match_filter::<Added<Line>>),
                )
                .before(UiSystems::Prepare),
        );
}

pub(super) fn project_button() -> impl Bundle {
    (
        Anchor,
        Node::default(),
        children![
            (
                Trigger,
                widget::bar_button(),
                children![
                    (Line::House, strong_text("")),
                    (Line::Land, muted_text("")),
                    widget::icon(Icon::ChevronDown),
                ],
            ),
            (
                ProjectMenu,
                popover(Side::Below, Align::Left, MENU_WIDTH_PIXELS),
            ),
        ],
    )
}

fn describe(project: Project, mut lines: Query<(&Line, &mut Text)>) {
    for (line, mut text) in &mut lines {
        text.set_if_neq(Text(project.line(*line)));
    }
}

fn fill_menu(
    opened: On<Opened>,
    menus: Query<(), With<ProjectMenu>>,
    project: Project,
    mut commands: Commands,
) {
    if !menus.contains(opened.popover) {
        return;
    }
    commands
        .entity(opened.popover)
        .despawn_children()
        .with_children(|menu| {
            spawn_choices(menu, "House", choice::houses(), &project);
            menu.spawn(widget::separator());
            spawn_choices(menu, "Land", choice::lands(), &project);
        });
}

fn spawn_choices(
    menu: &mut ChildSpawnerCommands,
    section: &str,
    choices: io::Result<Vec<Choice>>,
    project: &Project,
) {
    menu.spawn((section_row(), children![small_muted_text(section)]));
    match choices {
        Ok(choices) => {
            for choice in choices {
                spawn_choice(menu, choice, project);
            }
        }
        Err(error) => {
            error!("Cannot list the files under {section}: {error}");
            menu.spawn((
                section_row(),
                children![widget::warning("Cannot be listed")],
            ));
        }
    }
}

fn section_row() -> Node {
    Node {
        padding: UiRect::axes(px(ROW_PADDING_PIXELS), px(4)),
        ..default()
    }
}

fn spawn_choice(menu: &mut ChildSpawnerCommands, choice: Choice, project: &Project) {
    let is_current = project.is_current(&choice);
    menu.spawn(widget::item())
        .insert_if(Checked, || is_current)
        .with_children(|item| {
            item.spawn(widget::check_mark(is_current));
            item.spawn((
                Node {
                    flex_grow: 1.0,
                    // why: a long name must not push away the fact beside it
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                children![label(&choice.name())],
            ));
            if let Some(fact) = project.fact(&choice) {
                item.spawn(muted_text(&fact));
            }
        })
        .insert(choice);
}

fn choose(
    activated: On<Activate>,
    choices: Query<&Choice>,
    mut file: ResMut<HouseFile>,
    mut folder: ResMut<LandFolder>,
    mut selection: ResMut<Selection>,
    mut pinned: ResMut<PinnedRun>,
    mut view: ResMut<View>,
    mut commands: Commands,
) {
    let Ok(choice) = choices.get(activated.entity) else {
        return;
    };
    commands.trigger(ClosePopovers);
    selection.set_if_neq(Selection(None));
    pinned.set_if_neq(PinnedRun::default());
    match choice {
        Choice::House(path) => {
            let is_other = file.set_if_neq(HouseFile(path.clone()));
            // why: the same number is another wall in another house
            if is_other && let View::Wall { .. } = *view {
                *view = View::Orbit;
            }
        }
        Choice::Land(path) => {
            // why: the flat views do not show the land
            view.set_if_neq(View::Orbit);
            folder.set_if_neq(LandFolder(path.clone()));
        }
    }
}
