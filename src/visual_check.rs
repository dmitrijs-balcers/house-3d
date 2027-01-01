mod camera_move;
mod interactions;
mod log;
mod picture;
mod scenes;
mod stage;
mod wander;

use crate::visual_check::{
    picture::Picture,
    stage::{Opening, Stage},
};
use bevy::prelude::*;
use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
};

const PROJECT_FOLDER: &str = env!("CARGO_MANIFEST_DIR");
const ASKERSUND: Opening = Opening {
    house: "houses/askersund.ron",
    land: None,
};
const MAJA_80: Opening = Opening {
    house: "houses/maja_80.ron",
    land: None,
};
const TURAIDA: Opening = Opening {
    house: "houses/askersund.ron",
    land: Some("lands/turaida"),
};
const BALTEZERS: Opening = Opening {
    house: "houses/askersund.ron",
    land: Some("lands/baltezers"),
};
const DZIDRINAS: Opening = Opening {
    house: "houses/askersund.ron",
    land: Some("lands/dzidrinas"),
};

fn output_folder() -> PathBuf {
    Path::new(PROJECT_FOLDER).join("target/visual")
}

#[derive(Default)]
struct Report {
    checked: usize,
    failed: usize,
}

impl Report {
    fn check(&mut self, name: &str, check: impl FnOnce() -> Result) {
        self.checked += 1;
        match check() {
            Ok(()) => println!("ok    {name}"),
            Err(error) => {
                // why: Bevy adds an empty line to its errors
                println!("FAIL  {name}: {}", error.to_string().trim());
                self.failed += 1;
            }
        }
    }
}

fn fail_on_problems(stage: &mut Stage) -> Result {
    let problems = stage.problems();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n      ").into())
    }
}

fn picture_path(folder: &str, name: &str) -> PathBuf {
    output_folder().join(folder).join(format!("{name}.png"))
}

fn fail_if_blank(picture: &Picture, name: &str) -> Result {
    if picture.is_blank() {
        let path = picture_path("failed", name);
        picture.save(&path)?;
        return Err(format!("the frame is blank, see {}", path.display()).into());
    }
    Ok(())
}

// why: a script runs each check in its own process, so that they can run side by side
pub fn run() -> ExitCode {
    let mut names = env::args().skip(1).peekable();
    if names.peek().is_none() {
        // why: the script starts them in this order, and a long check that starts last would run alone
        let others = interactions::names()
            .chain(camera_move::names())
            .chain(scenes::names());
        let all = wander::names().chain(others.map(str::to_owned));
        for name in all.chain([interactions::COVERAGE.to_owned()]) {
            println!("{name}");
        }
        return ExitCode::SUCCESS;
    }
    log::collect_errors();
    let mut has_failed = false;
    for name in names {
        let mut report = Report::default();
        scenes::check(&mut report, &name);
        interactions::check(&mut report, &name);
        camera_move::check(&mut report, &name);
        wander::check(&mut report, &name);
        if report.checked == 0 {
            println!("FAIL  there is no check called {name:?}");
        }
        has_failed |= report.checked == 0 || report.failed > 0;
    }
    if has_failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
