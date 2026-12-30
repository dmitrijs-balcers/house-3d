use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

// why: a crash or a full disk in the middle of a plain write would leave only half of the user's file
pub(crate) fn replace_file(path: &Path, text: &str) -> io::Result<()> {
    // why: replacing a link would leave the file behind it unchanged
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut part = path.clone().into_os_string();
    part.push(".part");
    let mut file = File::create(&part)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&part, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_save_keeps_the_old_file() {
        let folder = std::env::temp_dir().join(format!("house-3d-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("house.ron");
        replace_file(&path, "old").unwrap();
        replace_file(&path, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

        fs::create_dir(folder.join("house.ron.part")).unwrap();
        let result = replace_file(&path, "newer");
        let kept = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert!(result.is_err());
        assert_eq!(kept, "new");
    }
}
