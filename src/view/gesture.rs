use crate::{
    ui::widget,
    view::{
        camera::{self, View},
        press::{DragKind, Press, PressOwner},
    },
};
use bevy::{
    input::{
        gestures::PinchGesture,
        mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    },
    picking::hover::HoverMap,
    prelude::*,
};

// why: trackpads report scrolling in pixels, mouse wheels in lines
const PIXELS_PER_LINE: f32 = 100.0;
// why: fingers that end twice as far apart then make everything about twice as large
const LINES_PER_PINCH: f32 = 10.0;

#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gesture {
    Turn(Vec2),
    Pan(Vec2),
    Zoom(f32),
}

pub fn plugin(app: &mut App) {
    app.add_message::<Gesture>().add_systems(
        Update,
        read_input
            .after(camera::toggle_view)
            .before(camera::control),
    );
}

fn read_input(
    press: Res<Press>,
    view: Res<View>,
    scroll: Res<AccumulatedMouseScroll>,
    mut pinch_steps: MessageReader<PinchGesture>,
    hovered: Res<HoverMap>,
    interface: Query<(), With<Node>>,
    mut gestures: MessageWriter<Gesture>,
) {
    let pinched = pinch_steps.read().map(|step| step.0).sum();
    let scrolled = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
    };
    let (scrolled, pinched) = if widget::is_over_card(&hovered, &interface) {
        (0.0, 0.0)
    } else {
        (scrolled, pinched)
    };
    gestures.write_batch(gestures_of(
        press.owner(),
        *view,
        press.moved(),
        scrolled,
        pinched,
    ));
}

fn gestures_of(
    owner: Option<PressOwner>,
    view: View,
    moved: Vec2,
    scrolled_lines: f32,
    pinched: f32,
) -> impl Iterator<Item = Gesture> {
    let drag = match owner {
        Some(PressOwner::Camera(DragKind::Turn)) if view == View::Orbit => {
            Some(Gesture::Turn(moved))
        }
        // why: the plan is always seen from above, so there is nothing to turn
        Some(PressOwner::Camera(DragKind::Turn | DragKind::Pan)) => Some(Gesture::Pan(moved)),
        Some(PressOwner::Interface | PressOwner::House) | None => None,
    };
    let lines = scrolled_lines + pinched * LINES_PER_PINCH;
    let zoom = (lines != 0.0).then_some(Gesture::Zoom(lines));
    drag.filter(|_| moved != Vec2::ZERO).into_iter().chain(zoom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspect::selection::ClickMode;

    const MOVED: Vec2 = Vec2::new(3.0, -2.0);
    const TURN: Option<Gesture> = Some(Gesture::Turn(MOVED));
    const PAN: Option<Gesture> = Some(Gesture::Pan(MOVED));

    #[test]
    fn each_drag_does_what_its_button_tool_and_view_ask_for() {
        use ClickMode::{ChooseEntry, EditTrees, Look, MoveHouse};
        use MouseButton::{Left, Middle, Right};
        for (button, is_shift_held, tool, in_orbit, in_plan) in [
            (Left, false, Look, PAN, PAN),
            (Left, false, ChooseEntry, PAN, PAN),
            (Left, false, EditTrees, PAN, PAN),
            (Left, false, MoveHouse, None, None),
            (Left, true, Look, PAN, PAN),
            (Left, true, ChooseEntry, PAN, PAN),
            (Left, true, EditTrees, PAN, PAN),
            (Left, true, MoveHouse, PAN, PAN),
            (Right, false, Look, TURN, PAN),
            (Right, false, ChooseEntry, TURN, PAN),
            (Right, false, EditTrees, TURN, PAN),
            (Right, false, MoveHouse, TURN, PAN),
            (Right, true, Look, PAN, PAN),
            (Right, true, MoveHouse, PAN, PAN),
            (Middle, false, Look, PAN, PAN),
            (Middle, false, MoveHouse, PAN, PAN),
            (Middle, true, Look, PAN, PAN),
        ] {
            for (view, expected) in [(View::Orbit, in_orbit), (View::Plan, in_plan)] {
                let gesture = |is_over_card| {
                    let owner = PressOwner::of(button, is_shift_held, tool, is_over_card);
                    gestures_of(Some(owner), view, MOVED, 0.0, 0.0).next()
                };
                let case = format!("{button:?} {is_shift_held} {tool:?} {view:?}");
                assert_eq!(gesture(false), expected, "{case}");
                assert_eq!(gesture(true), None, "{case} on a card");
            }
        }
    }

    #[test]
    fn scrolling_and_pinching_zoom_with_and_without_a_drag() {
        let turn = Some(PressOwner::Camera(DragKind::Turn));
        for (owner, moved, scrolled, pinched, expected) in [
            (None, MOVED, 0.0, 0.0, vec![]),
            (turn, Vec2::ZERO, 0.0, 0.0, vec![]),
            (None, Vec2::ZERO, 2.0, 0.0, vec![Gesture::Zoom(2.0)]),
            (None, Vec2::ZERO, 0.0, 0.5, vec![Gesture::Zoom(5.0)]),
            (
                Some(PressOwner::House),
                MOVED,
                -1.0,
                0.0,
                vec![Gesture::Zoom(-1.0)],
            ),
            (
                turn,
                MOVED,
                1.0,
                0.0,
                vec![Gesture::Turn(MOVED), Gesture::Zoom(1.0)],
            ),
        ] {
            let gestures = gestures_of(owner, View::Orbit, moved, scrolled, pinched);
            assert_eq!(gestures.collect::<Vec<_>>(), expected);
        }
    }
}
