use crate::{Result, bytes::u32_le};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const CACHE: &str = "target/land-cache";
const USER_AGENT: &str = "land-import/1.0";
const MAX_FILE_BYTES: &str = "2000000000";
const DIRECTORY_END: &[u8] = b"PK\x05\x06";
const DIRECTORY_END_BYTES: u32 = 22;
const USUAL_DIRECTORY_BYTES: u32 = 60_000;
const MAX_DIRECTORY_BYTES: u32 = 20_000_000;

pub(crate) fn cached(name: &str) -> PathBuf {
    Path::new(CACHE).join(name)
}

pub(crate) fn cached_names() -> Result<Vec<String>> {
    fs::create_dir_all(CACHE)?;
    let mut names = Vec::new();
    for entry in fs::read_dir(CACHE)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

// why: the file gets its final name only when complete, so a broken download is never reused
pub(crate) fn download(url: &str, name: &str) -> Result<PathBuf> {
    let file = cached(name);
    if !file.exists() {
        fs::create_dir_all(CACHE)?;
        println!("downloading {url}");
        let part = cached(&format!("{name}.part"));
        let target = part.to_str().ok_or("the cache path is not text")?;
        curl(&["--max-filesize", MAX_FILE_BYTES, "-o", target, "--", url])?;
        fs::rename(&part, &file)?;
    }
    Ok(file)
}

pub(crate) fn is_missing(problem: &dyn Error) -> bool {
    problem.to_string().contains("returned error: 404")
}

pub(crate) fn text(url: &str, form: Option<&str>) -> Result<String> {
    let answer = match form {
        Some(form) => curl(&["--data-urlencode", form, "--", url])?,
        None => curl(&["--", url])?,
    };
    Ok(String::from_utf8(answer)?)
}

pub(crate) fn zip_names(file: &Path) -> Result<String> {
    let names = output(Command::new("unzip").arg("-Z1").arg(file))?;
    Ok(String::from_utf8_lossy(&names).into_owned())
}

pub(crate) fn zip_member(file: &Path, member: &str) -> Result<Vec<u8>> {
    output(Command::new("unzip").arg("-p").arg(file).arg(member))
}

// why: a zip lists its files at the end, so one can look inside without downloading all of it
pub(crate) fn distant_zip_has(url: &str, folder: &str) -> Result<bool> {
    let mut tail = url_tail(url, USUAL_DIRECTORY_BYTES)?;
    let needed = directory_bytes(&tail)?;
    if needed > USUAL_DIRECTORY_BYTES {
        tail = url_tail(url, needed)?;
    }
    Ok(contains(&tail, folder.as_bytes()))
}

fn url_tail(url: &str, bytes: u32) -> Result<Vec<u8>> {
    curl(&["-r", &format!("-{bytes}"), "--", url])
}

fn directory_bytes(tail: &[u8]) -> Result<u32> {
    let end = tail
        .windows(DIRECTORY_END.len())
        .rposition(|window| window == DIRECTORY_END)
        .ok_or("the end of the zip file is missing")?;
    let size = u32_le(tail, end + 12)?;
    if size > MAX_DIRECTORY_BYTES {
        return Err("the zip file lists too many files".into());
    }
    Ok(size + DIRECTORY_END_BYTES)
}

fn contains(data: &[u8], part: &[u8]) -> bool {
    data.windows(part.len()).any(|window| window == part)
}

fn curl(arguments: &[&str]) -> Result<Vec<u8>> {
    output(
        Command::new("curl")
            .args(["-sS", "--fail", "--location", "--proto", "=https"])
            .args(["--retry", "2", "--connect-timeout", "30", "-A", USER_AGENT])
            .args(arguments),
    )
}

fn output(command: &mut Command) -> Result<Vec<u8>> {
    let result = command.output()?;
    if result.status.success() {
        Ok(result.stdout)
    } else {
        let program = command.get_program().to_string_lossy();
        let problem = String::from_utf8_lossy(&result.stderr);
        Err(format!("{program} failed: {}", problem.trim()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zip_tail_tells_how_long_its_listing_is() {
        let mut tail = b"ExportCadGroup_8044013/".to_vec();
        tail.extend(DIRECTORY_END);
        tail.extend([0; 8]);
        tail.extend(70_000_u32.to_le_bytes());
        tail.extend([0; 6]);
        assert_eq!(directory_bytes(&tail).unwrap(), 70_022);
        assert!(contains(&tail, b"ExportCadGroup_8044013/"));
        assert!(!contains(&tail, b"ExportCadGroup_8044014/"));
        assert!(directory_bytes(b"PK").is_err());
    }
}
