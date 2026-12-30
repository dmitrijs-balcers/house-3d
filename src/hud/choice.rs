use crate::land::{self, survey::LANDS_FOLDER};
use bevy::prelude::*;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const HOUSES_FOLDER: &str = "houses";

#[derive(Component, Clone, PartialEq)]
pub(super) enum Choice {
    House(PathBuf),
    Land(Option<PathBuf>),
}

impl Choice {
    pub(super) fn name(&self) -> String {
        match self {
            Self::House(path) | Self::Land(Some(path)) => name_of(path),
            Self::Land(None) => "No land".to_owned(),
        }
    }
}

pub(super) fn houses() -> io::Result<Vec<Choice>> {
    let is_house = |path: &Path| path.extension().is_some_and(|extension| extension == "ron");
    Ok(paths_in(HOUSES_FOLDER, is_house)?
        .into_iter()
        .map(Choice::House)
        .collect())
}

pub(super) fn lands() -> io::Result<Vec<Choice>> {
    let lands = paths_in(LANDS_FOLDER, land::is_land)?;
    Ok(lands
        .into_iter()
        .map(Some)
        .chain([None])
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

pub(super) fn name_of(path: &Path) -> String {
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
