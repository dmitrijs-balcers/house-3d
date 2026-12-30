mod replace;

pub(crate) use replace::replace_file;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) fn read(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
}

pub(crate) fn list(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect()
}

pub(crate) fn is_file(path: &Path) -> bool {
    path.is_file()
}
