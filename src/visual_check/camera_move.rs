use crate::{
    house::roof::Roofs,
    sky::clock::Clock,
    view::camera::View,
    visual_check::{
        ASKERSUND, Report, TURAIDA, fail_if_blank, fail_on_problems, picture_path,
        stage::{Opening, Stage},
    },
};
use bevy::{input::ButtonState, prelude::*};

const FRAME_COUNT: usize = 40;
const DRAG_PIXELS_PER_FRAME: f32 = 1.0;
// why: a lamp close to the camera would jump past its own thin rim in one frame, which looks like a flash
const CLOSE_UP_DRAG_PIXELS_PER_FRAME: f32 = 0.15;
// why: from 27 m to about 8 m, where the corners of the rooms are shaded
const CLOSE_UP_LINES: f32 = 12.0;
const MOST_FLASHING_PIXELS: usize = 12;

struct Move {
    name: &'static str,
    opening: Opening,
    drag_pixels_per_frame: f32,
    prepare: fn(&mut Stage) -> Result,
}

const MOVES: &[Move] = &[
    Move {
        name: "camera-move-day",
        opening: ASKERSUND,
        drag_pixels_per_frame: DRAG_PIXELS_PER_FRAME,
        prepare: |_| Ok(()),
    },
    Move {
        name: "camera-move-night",
        opening: ASKERSUND,
        drag_pixels_per_frame: DRAG_PIXELS_PER_FRAME,
        prepare: |stage| {
            let mut clock = stage.app.world_mut().resource_mut::<Clock>();
            clock.minute = 23.9 * 60.0;
            Ok(())
        },
    },
    Move {
        name: "camera-move-close",
        opening: ASKERSUND,
        drag_pixels_per_frame: CLOSE_UP_DRAG_PIXELS_PER_FRAME,
        prepare: |stage| {
            stage.app.insert_resource(Roofs::Hidden);
            stage.zoom_in(CLOSE_UP_LINES)
        },
    },
    Move {
        name: "camera-move-plan",
        opening: ASKERSUND,
        drag_pixels_per_frame: DRAG_PIXELS_PER_FRAME,
        prepare: |stage| {
            stage.app.insert_resource(View::Plan);
            Ok(())
        },
    },
    Move {
        name: "camera-move-land",
        opening: TURAIDA,
        drag_pixels_per_frame: DRAG_PIXELS_PER_FRAME,
        prepare: |_| Ok(()),
    },
];

fn check_move(case: &Move) -> Result {
    let mut stage = Stage::open(case.opening)?;
    stage.move_to(Vec2::new(640.0, 400.0))?;
    (case.prepare)(&mut stage)?;
    let start = stage.picture()?;
    stage.press(MouseButton::Right, ButtonState::Pressed)?;
    let frames = stage.film(FRAME_COUNT, |stage| {
        stage.turn_view(Vec2::X * case.drag_pixels_per_frame);
    })?;
    stage.press(MouseButton::Right, ButtonState::Released)?;
    stage.settle()?;
    fail_on_problems(&mut stage)?;

    let last = frames.last().ok_or("no frame arrived")?;
    if last.difference(&start)?.changed_pixels == 0 {
        return Err("the drag did not move the camera".into());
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

    let resting = stage.film(3, |_| {})?;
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
