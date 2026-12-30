use crate::{
    house::{House, HouseFile},
    inspect::selection::Selection,
    land::{self, Land, LandFolder, survey::LANDS_FOLDER},
    ui::widget::{self, label, muted_text},
    view::camera::View,
};
use bevy::{
    input::common_conditions::input_just_pressed,
    picking::hover::Hovered,
    prelude::*,
    ui::{Checked, UiSystems},
    ui_widgets::Activate,
    window::RequestRedraw,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const HOUSES_FOLDER: &str = "houses";
const CLOSE_KEY: KeyCode = KeyCode::Escape;
const LIST_WIDTH_PIXELS: f32 = 200.0;

#[derive(Component)]
struct Switcher;

#[derive(Component, Clone, Copy)]
enum Opens {
    Houses,
    Lands,
}

#[derive(Component)]
struct List;

#[derive(Component, Clone, PartialEq)]
enum Choice {
    House(PathBuf),
    Land(Option<PathBuf>),
}

impl Choice {
    fn name(&self) -> String {
        match self {
            Self::House(path) | Self::Land(Some(path)) => name_of(path),
            Self::Land(None) => "No land".to_owned(),
        }
    }
}

#[derive(Component, Clone, Copy)]
enum Line {
    HouseName,
    HouseArea,
    LandName,
    LandArea,
}

pub fn plugin(app: &mut App) {
    app.add_observer(open_list)
        .add_observer(choose)
        .add_systems(
            Update,
            close_list.run_if(
                input_just_pressed(MouseButton::Left)
                    .or_eager(input_just_pressed(MouseButton::Right))
                    .or_eager(input_just_pressed(CLOSE_KEY)),
            ),
        )
        .add_systems(
            // why: after Update, where the house and the land are loaded
            PostUpdate,
            describe
                .run_if(
                    resource_exists_and_changed::<House>
                        .or_eager(resource_changed::<LandFolder>)
                        .or_eager(any_match_filter::<Added<Line>>),
                )
                .before(UiSystems::Prepare),
        );
}

pub(crate) fn spawn(card: &mut ChildSpawnerCommands) {
    for (opens, name, area) in [
        (Opens::Houses, Line::HouseName, Line::HouseArea),
        (Opens::Lands, Line::LandName, Line::LandArea),
    ] {
        card.spawn((
            Switcher,
            Hovered::default(),
            Node {
                flex_direction: FlexDirection::Column,
                ..default()
            },
            children![(
                opens,
                widget::switcher_button(),
                children![
                    (
                        Node {
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::vertical(px(4)),
                            min_width: px(0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        children![(name, widget::title("")), (area, muted_text(""))],
                    ),
                    muted_text("↕"),
                ],
            )],
        ));
    }
}

fn describe(
    house: Option<Res<House>>,
    folder: Res<LandFolder>,
    land: Option<Res<Land>>,
    mut lines: Query<(&Line, &mut Text)>,
) {
    for (line, mut text) in &mut lines {
        let content = match line {
            Line::HouseName => house
                .as_ref()
                .map_or_else(|| "No house".to_owned(), |house| house.name.clone()),
            Line::HouseArea => house.as_ref().map_or_else(
                || "Cannot be opened".to_owned(),
                |house| format!("{:.1} m² of rooms", house.floor_area()),
            ),
            Line::LandName => Choice::Land(folder.0.clone()).name(),
            Line::LandArea => match (&land, &folder.0) {
                (Some(land), _) => format!("{:.0} m² of land", land.parcel.area()),
                (None, Some(_)) => "Cannot be opened".to_owned(),
                (None, None) => "Flat lawn".to_owned(),
            },
        };
        text.set_if_neq(Text(content));
    }
}

fn open_list(
    activated: On<Activate>,
    buttons: Query<(&Opens, &ChildOf)>,
    lists: Query<(Entity, &ChildOf), With<List>>,
    file: Res<HouseFile>,
    folder: Res<LandFolder>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) -> Result {
    let Ok((opens, switcher)) = buttons.get(activated.entity) else {
        return Ok(());
    };
    redraw.write(RequestRedraw);
    let mut was_open = false;
    for (list, parent) in &lists {
        was_open |= parent.parent() == switcher.parent();
        commands.entity(list).despawn();
    }
    if was_open {
        return Ok(());
    }
    let (current, choices) = match opens {
        Opens::Houses => (Choice::House(file.0.clone()), houses()?),
        Opens::Lands => (Choice::Land(folder.0.clone()), lands()?),
    };
    commands
        .spawn((
            List,
            ChildOf(switcher.parent()),
            widget::popover_beside_card(LIST_WIDTH_PIXELS),
        ))
        .with_children(|list| {
            for choice in choices {
                let is_current = choice == current;
                list.spawn((
                    widget::item(),
                    children![widget::check_mark(is_current), label(&choice.name())],
                    choice,
                ))
                .insert_if(Checked, || is_current);
            }
        });
    Ok(())
}

fn close_list(
    lists: Query<(Entity, &ChildOf), With<List>>,
    switchers: Query<&Hovered, With<Switcher>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
) {
    for (list, switcher) in &lists {
        let is_hovered = switchers.get(switcher.parent()).is_ok_and(Hovered::get);
        if !is_hovered || keys.just_pressed(CLOSE_KEY) {
            commands.entity(list).despawn();
        }
    }
}

fn choose(
    activated: On<Activate>,
    choices: Query<(&Choice, &ChildOf)>,
    mut file: ResMut<HouseFile>,
    mut folder: ResMut<LandFolder>,
    mut selection: ResMut<Selection>,
    mut view: ResMut<View>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let Ok((choice, list)) = choices.get(activated.entity) else {
        return;
    };
    redraw.write(RequestRedraw);
    commands.entity(list.parent()).despawn();
    selection.set_if_neq(Selection(None));
    match choice {
        Choice::House(path) => {
            file.set_if_neq(HouseFile(path.clone()));
        }
        Choice::Land(path) => {
            // why: the plan view does not show the land
            view.set_if_neq(View::Orbit);
            folder.set_if_neq(LandFolder(path.clone()));
        }
    }
}

fn houses() -> io::Result<Vec<Choice>> {
    let is_house = |path: &Path| path.extension().is_some_and(|extension| extension == "ron");
    Ok(paths_in(HOUSES_FOLDER, is_house)?
        .into_iter()
        .map(Choice::House)
        .collect())
}

fn lands() -> io::Result<Vec<Choice>> {
    let lands = paths_in(LANDS_FOLDER, land::is_land)?;
    Ok([None]
        .into_iter()
        .chain(lands.into_iter().map(Some))
        .map(Choice::Land)
        .collect())
}

fn paths_in(folder: &str, is_wanted: impl Fn(&Path) -> bool) -> io::Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.retain(|path| is_wanted(path));
    paths.sort();
    Ok(paths)
}

fn name_of(path: &Path) -> String {
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(['-', '_'], " ");
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_folders_have_readable_names() {
        for (path, name) in [
            ("houses/askersund.ron", "Askersund"),
            ("lands/my-first_land", "My first land"),
            ("lands/ādaži", "Ādaži"),
        ] {
            assert_eq!(name_of(Path::new(path)), name);
        }
    }
}
