use include_dir::{Dir, DirEntry, include_dir};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

type Files = BTreeMap<PathBuf, Cow<'static, [u8]>>;

static HOUSES: Dir = include_dir!("$CARGO_MANIFEST_DIR/houses");
static LANDS: Dir = include_dir!("$CARGO_MANIFEST_DIR/lands");

// why: a browser has no folders to write to, so edits last until the page is reloaded
static FILES: LazyLock<Mutex<Files>> = LazyLock::new(|| {
    let mut files = Files::new();
    add(&mut files, Path::new("houses"), &HOUSES);
    add(&mut files, Path::new("lands"), &LANDS);
    Mutex::new(files)
});

fn add(files: &mut Files, folder: &Path, bundled: &Dir<'static>) {
    for entry in bundled.entries() {
        match entry {
            DirEntry::Dir(inner) => add(files, folder, inner),
            DirEntry::File(file) => {
                files.insert(folder.join(file.path()), Cow::Borrowed(file.contents()));
            }
        }
    }
}

fn files() -> MutexGuard<'static, Files> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn read(path: &Path) -> io::Result<String> {
    let files = files();
    let contents = files.get(path).ok_or(io::ErrorKind::NotFound)?;
    String::from_utf8(contents.to_vec())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "callers must handle the failures of a real disk too"
)]
pub(crate) fn replace_file(path: &Path, text: &str) -> io::Result<()> {
    files().insert(path.to_path_buf(), Cow::Owned(text.as_bytes().to_vec()));
    Ok(())
}

pub(crate) fn list(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries: BTreeSet<PathBuf> = files()
        .keys()
        .filter_map(|path| path.strip_prefix(folder).ok()?.components().next())
        .map(|name| folder.join(name))
        .collect();
    if entries.is_empty() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(entries.into_iter().collect())
}

pub(crate) fn is_file(path: &Path) -> bool {
    files().contains_key(path)
}
