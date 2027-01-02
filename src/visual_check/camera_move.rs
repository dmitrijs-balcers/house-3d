use crate::{
    house::{paintable::Installation, roof::Roofs},
    inspect::selection::Selection,
    installations::overlays::Overlays,
    land::tree::ClearedPlants,
    sky::{clock::Clock, playback::Playback},
    view::camera::View,
    visual_check::{
        ASKERSUND, BALTEZERS, Report, TURAIDA, fail_if_blank, fail_on_problems, picture_path,
        stage::{Opening, Stage},
    },
};
use bevy::{input::ButtonState, prelude::*};

const FRAME_COUNT: usize = 40;
const DRAG_PIXELS_PER_FRAME: f32 = 1.0;
const CLEARLY_A_DRAG_PIXELS: f32 = 10.0;
// why: a lamp close to the camera would jump past its own thin rim in one frame, which looks like a flash
const CLOSE_UP_DRAG_PIXELS_PER_FRAME: f32 = 0.15;
// why: a cable close to the camera is thinner than two pixels, and a faster one would jump past its own width
const CLOSE_CABLE_DRAG_PIXELS_PER_FRAME: f32 = 0.08;
// why: trees in front of the house move several times as far as the cursor, and their thin leaves would seem to flash
const FOREGROUND_DRAG_PIXELS_PER_FRAME: f32 = 0.25;
// why: here the corners of the rooms are shaded
const CLOSE_UP_METERS: f32 = 8.0;
// why: the shading of the corners switches on at 16 m, which the film must cross
const BEFORE_SHADING_METERS: f32 = 16.2;
// why: brings the camera 16 mm nearer per frame, toward a roof 11 m away
const ACROSS_SHADING_LINES: f32 = 0.0145;
const APPROACH_LINES: f32 = 0.1;
const LONGEST_APPROACH_STEPS: usize = 500;
const MOST_JUMPING_PIXELS: usize = 9000;
const MOST_FLASHING_PIXELS: usize = 12;

#[derive(Clone, Copy)]
enum Motion {
    Turn { pixels: f32 },
    Zoom { lines: f32 },
    Rest,
}

impl Motion {
    fn start(self, stage: &mut Stage) -> Result {
        match self {
            Self::Turn { .. } => {
                stage.press(MouseButton::Right, ButtonState::Pressed)?;
                // why: the first pixels of a drag only tell it from a click, and then move the view all at once
                for pixels in [Vec2::X, Vec2::NEG_X] {
                    stage.drag_by(pixels * CLEARLY_A_DRAG_PIXELS)?;
                    stage.update()?;
                }
                Ok(())
            }
            Self::Zoom { .. } | Self::Rest => Ok(()),
        }
    }

    fn stop(self, stage: &mut Stage) -> Result {
        match self {
            Self::Turn { .. } => stage.press(MouseButton::Right, ButtonState::Released),
            Self::Zoom { .. } | Self::Rest => Ok(()),
        }
    }

    fn apply(self, stage: &mut Stage) -> Result {
        match self {
            Self::Turn { pixels } => stage.drag_by(Vec2::X * pixels)?,
            Self::Zoom { lines } => stage.scroll(lines)?,
            Self::Rest => {}
        }
        Ok(())
    }
}

struct Move {
    name: &'static str,
    opening: Opening,
    motion: Motion,
    prepare: fn(&mut Stage) -> Result,
}

const MOVES: &[Move] = &[
    Move {
        name: "camera-move-day",
        opening: ASKERSUND,
        motion: Motion::Turn {
            pixels: DRAG_PIXELS_PER_FRAME,
        },
        prepare: |_| Ok(()),
    },
    Move {
        name: "camera-move-night",
        opening: ASKERSUND,
        motion: Motion::Turn {
            pixels: DRAG_PIXELS_PER_FRAME,
        },
        prepare: |stage| {
            let mut clock = stage.app.world_mut().resource_mut::<Clock>();
            clock.minute = 23.9 * 60.0;
            Ok(())
        },
    },
    Move {
        name: "camera-move-close",
        opening: ASKERSUND,
        motion: Motion::Turn {
            pixels: CLOSE_UP_DRAG_PIXELS_PER_FRAME,
        },
        prepare: |stage| {
            stage.app.insert_resource(Roofs::Hidden);
            approach(stage, CLOSE_UP_METERS)
        },
    },
    Move {
        name: "camera-move-plan",
        opening: ASKERSUND,
        motion: Motion::Turn {
            pixels: DRAG_PIXELS_PER_FRAME,
        },
        prepare: |stage| {
            stage.app.insert_resource(View::Plan);
            Ok(())
        },
    },
    Move {
        name: "camera-move-land",
        opening: TURAIDA,
        motion: Motion::Turn {
            pixels: DRAG_PIXELS_PER_FRAME,
        },
        prepare: |_| Ok(()),
    },
    Move {
        name: "camera-move-connections",
        opening: BALTEZERS,
        motion: Motion::Turn {
            pixels: FOREGROUND_DRAG_PIXELS_PER_FRAME,
        },
        prepare: |stage| {
            stage.app.insert_resource(ClearedPlants::Hidden);
            stage
                .app
                .insert_resource(Selection::of(Installation::Plumbing));
            Ok(())
        },
    },
    Move {
        name: "camera-move-installations",
        opening: ASKERSUND,
        motion: Motion::Turn {
            pixels: DRAG_PIXELS_PER_FRAME,
        },
        prepare: |stage| {
            stage
                .app
                .insert_resource(Overlays(Installation::ALL.into()));
            Ok(())
        },
    },
    Move {
        name: "camera-move-close-installations",
        opening: ASKERSUND,
        motion: Motion::Turn {
            pixels: CLOSE_CABLE_DRAG_PIXELS_PER_FRAME,
        },
        prepare: |stage| {
            stage
                .app
                .insert_resource(Overlays(Installation::ALL.into()));
            stage.app.insert_resource(Roofs::Hidden);
            approach(stage, CLOSE_UP_METERS)
        },
    },
    Move {
        name: "camera-zoom-shading",
        opening: ASKERSUND,
        motion: Motion::Zoom {
            lines: ACROSS_SHADING_LINES,
        },
        prepare: |stage| approach(stage, BEFORE_SHADING_METERS),
    },
    Move {
        name: "camera-zoom-land",
        opening: TURAIDA,
        motion: Motion::Zoom { lines: 0.03 },
        prepare: |stage| stage.zoom_in(3.0),
    },
    Move {
        name: "clock-plays-land",
        opening: TURAIDA,
        motion: Motion::Rest,
        prepare: |stage| {
            stage.app.insert_resource(Playback::Playing);
            Ok(())
        },
    },
];

// why: how far one line of scrolling goes depends on what is under the cursor
fn approach(stage: &mut Stage, meters_to_house: f32) -> Result {
    for _ in 0..LONGEST_APPROACH_STEPS {
        let world = stage.app.world_mut();
        let mut cameras = world.query_filtered::<&Transform, With<Camera3d>>();
        if cameras.single(world)?.translation.length() <= meters_to_house {
            return stage.settle();
        }
        stage.scroll(APPROACH_LINES)?;
        stage.update()?;
    }
    Err(format!("the camera never came within {meters_to_house} m of the house").into())
}

fn largest_jump(steps: &[usize]) -> usize {
    let jumps = steps.windows(3).map(|steps| match *steps {
        [before, step, after] => step.saturating_sub(before.max(after)),
        _ => 0,
    });
    jumps.max().unwrap_or_default()
}

fn check_move(case: &Move) -> Result {
    let mut stage = Stage::open(case.opening)?;
    stage.move_to(Vec2::new(640.0, 400.0))?;
    (case.prepare)(&mut stage)?;
    case.motion.start(&mut stage)?;
    let frames = stage.film(FRAME_COUNT, |stage| case.motion.apply(stage))?;
    stage.app.insert_resource(Playback::Paused);
    case.motion.stop(&mut stage)?;
    stage.settle()?;
    fail_on_problems(&mut stage)?;

    // why: from the first frame of the film on, because the name of a part goes away when a drag starts
    let (first, last) = frames
        .first()
        .zip(frames.last())
        .ok_or("no frame arrived")?;
    if last.difference(first)?.changed_pixels == 0 {
        return Err("nothing moved".into());
    }
    let steps = frames.iter().zip(frames.iter().skip(1));
    let steps = steps.map(|(before, after)| Ok(after.difference(before)?.changed_pixels));
    let jump = largest_jump(&steps.collect::<Result<Vec<_>>>()?);
    println!(
        "      at most {jump} more pixels change at once in {}",
        case.name
    );
    if jump > MOST_JUMPING_PIXELS {
        return Err(format!("one frame changes {jump} more pixels than its neighbors").into());
    }
    let mut most_flashing = 0;
    for (number, frame) in frames.iter().enumerate() {
        fail_if_blank(frame, &format!("{}-{number}", case.name))?;
    }
    for (number, frame) in frames.iter().enumerate().skip(1) {
        let (Some(before), Some(after)) = (frames.get(number - 1), frames.get(number + 1)) else {
            continue;
        };
        let flashes = frame.flashes_between(before, after)?;
        most_flashing = most_flashing.max(flashes.changed_pixels);
        if flashes.changed_pixels > MOST_FLASHING_PIXELS {
            let path = picture_path("diff", case.name);
            flashes.picture.save(&path)?;
            for (name, picture) in [("before", before), ("flash", frame), ("after", after)] {
                picture.save(&picture_path("failed", &format!("{}-{name}", case.name)))?;
            }
            return Err(format!(
                "{} pixels flash in frame {number}, see {}",
                flashes.changed_pixels,
                path.display()
            )
            .into());
        }
    }
    println!(
        "      at most {most_flashing} pixels flash in {}",
        case.name
    );

    let resting = stage.film(3, |_| Ok(()))?;
    if let [first, others @ ..] = resting.as_slice() {
        for other in others {
            if other.difference(first)?.changed_pixels > 0 {
                return Err("the picture flickers while the camera rests".into());
            }
        }
    }
    Ok(())
}

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    MOVES.iter().map(|case| case.name)
}

pub(super) fn check(report: &mut Report, name: &str) {
    for case in MOVES.iter().filter(|case| case.name == name) {
        report.check(case.name, || check_move(case));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_frame_that_stands_out_from_its_neighbors_is_a_jump() {
        assert_eq!(largest_jump(&[90_000, 95_000, 100_000]), 0);
        assert_eq!(largest_jump(&[100_000, 120_000, 90_000]), 20_000);
    }
}
