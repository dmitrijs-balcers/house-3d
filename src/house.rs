use crate::wall::Wall;
use bevy::{input::common_conditions::input_just_pressed, prelude::*, window::PrimaryWindow};
use serde::Deserialize;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const DEFAULT_HOUSE: &str = "houses/askersund.ron";
const RELOAD_KEY: KeyCode = KeyCode::KeyR;

#[derive(Resource, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct House {
    name: String,
    pub(crate) walls: Vec<Wall>,
}

impl House {
    fn center(&self) -> Vec2 {
        let corners = || self.walls.iter().flat_map(Wall::footprint);
        corners()
            .reduce(Vec2::min)
            .zip(corners().reduce(Vec2::max))
            .map_or(Vec2::ZERO, |(min, max)| min.midpoint(max))
    }
}

#[derive(Component)]
pub(crate) struct HouseRoot;

#[derive(Resource)]
struct HouseFile(PathBuf);

pub fn plugin(app: &mut App) {
    let path = env::args_os()
        .nth(1)
        .map_or_else(|| DEFAULT_HOUSE.into(), PathBuf::from);
    app.insert_resource(HouseFile(path))
        .add_systems(Startup, load)
        .add_systems(
            Update,
            (
                load.run_if(input_just_pressed(RELOAD_KEY)),
                show.run_if(resource_exists_and_changed::<House>),
            )
                .chain(),
        );
}

fn load(mut commands: Commands, file: Res<HouseFile>) {
    match read(&file.0) {
        Ok(house) => commands.insert_resource(house),
        Err(error) => error!("Cannot open {}: {error}", file.0.display()),
    }
}

fn read(path: &Path) -> io::Result<House> {
    ron::from_str(&fs::read_to_string(path)?).map_err(io::Error::other)
}

fn show(
    mut commands: Commands,
    house: Res<House>,
    previous: Query<Entity, With<HouseRoot>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    for root in &previous {
        commands.entity(root).despawn();
    }
    let center = house.center();
    commands.spawn((
        HouseRoot,
        Transform::from_xyz(-center.x, 0.0, -center.y),
        Visibility::default(),
    ));
    window.title = format!("{} - House 3D", house.name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_house_file_loads() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("houses");
        let mut files = 0;
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "ron") {
                continue;
            }
            let house = read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(!house.walls.is_empty(), "{} has no walls", path.display());
            for wall in &house.walls {
                let rejected = wall.check_openings().rejected;
                assert!(rejected.is_empty(), "{}: {rejected:?}", path.display());
            }
            files += 1;
        }
        assert!(files > 0);
    }

    #[test]
    fn misspelled_field_is_reported_with_its_line() {
        let error =
            ron::from_str::<House>("House(\n  name: \"Test\",\n  wals: [],\n)").unwrap_err();
        assert_eq!(error.span.start.line, 3);
        assert!(error.to_string().contains("wals"));
    }

    #[test]
    fn center_is_the_middle_of_the_outer_wall_faces() {
        let house: House = ron::from_str(
            "House(name: \"L\", walls: [
                Wall(start: (0, 1), end: (10, 1), thickness: 2, height: 3),
                Wall(start: (9, 2), end: (9, 6), thickness: 2, height: 3),
            ])",
        )
        .unwrap();
        assert!(house.center().distance(Vec2::new(5.0, 3.0)) < 1e-5);
    }

    #[test]
    fn house_without_walls_stays_at_the_origin() {
        let house: House = ron::from_str("House(name: \"Empty\", walls: [])").unwrap();
        assert_eq!(house.center(), Vec2::ZERO);
    }
}
