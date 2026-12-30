#[cfg_attr(target_arch = "wasm32", path = "files/bundle.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "files/disk.rs")]
mod storage;

pub(crate) use storage::{is_file, list, read, replace_file};
