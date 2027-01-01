use crate::{inspect::selection::ClickMode, ui::widget};
use bevy::{
    ecs::entity::EntityHashMap,
    input::{ButtonState, InputSystems},
    picking::{
        PickingSystems,
        backend::HitData,
        hover::{HoverMap, PreviousHoverMap},
        pointer::PointerId,
    },
    platform::{collections::HashMap, time::Instant},
    prelude::*,
    time::TimeUpdateStrategy,
    window::{WindowEvent, WindowFocused},
};
use std::time::Duration;

const DRAG_START_PIXELS: f32 = 4.0;
const DOUBLE_CLICK_PIXELS: f32 = 6.0;
const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(500);
const DRAG_BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Middle, MouseButton::Right];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PressOwner {
    Interface,
    House,
    Camera(DragKind),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DragKind {
    Turn,
    Pan,
}

impl PressOwner {
    pub(super) fn of(
        button: MouseButton,
        is_shift_held: bool,
        tool: ClickMode,
        is_over_card: bool,
    ) -> Self {
        if is_over_card {
            Self::Interface
        } else if is_shift_held {
            Self::Camera(DragKind::Pan)
        } else if button == MouseButton::Right {
            Self::Camera(DragKind::Turn)
        } else if button == MouseButton::Left && tool == ClickMode::MoveHouse {
            Self::House
        } else {
            Self::Camera(DragKind::Pan)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Click {
    at: Vec2,
    pressed_at: Option<Instant>,
}

impl Click {
    fn is_followed_by(self, next: Self) -> bool {
        let pause = next
            .pressed_at
            .zip(self.pressed_at)
            .map(|(next, before)| next.saturating_duration_since(before));
        self.at.distance(next.at) <= DOUBLE_CLICK_PIXELS
            && pause.is_some_and(|pause| pause <= DOUBLE_CLICK_TIME)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ClickCount {
    First,
    Second,
}

#[derive(Debug, Clone, Copy)]
struct Held {
    button: MouseButton,
    owner: Option<PressOwner>,
    grabbed: Option<Vec3>,
    start: Vec2,
    pressed_at: Option<Instant>,
    // why: until the press is a drag this stays at its start, so that no part of the way is lost
    followed_to: Vec2,
    reached: Vec2,
    is_new: bool,
    is_drag: bool,
    is_over: bool,
    count: ClickCount,
}

#[derive(Resource, Default)]
pub(crate) struct Press {
    cursor: Option<Vec2>,
    // why: stays until the next frame after the button went up, because the last movement often comes with it
    held: Option<Held>,
    prevents_click: bool,
    now: Option<Instant>,
    last_click: Option<Click>,
}

impl Press {
    pub(crate) fn owner(&self) -> Option<PressOwner> {
        self.held.and_then(|held| held.owner)
    }

    pub(crate) fn just_started_at(&self) -> Option<Vec2> {
        self.held.filter(|held| held.is_new).map(|held| held.start)
    }

    // why: may lie outside the window, where the window itself knows no cursor
    pub(crate) fn dragged_to(&self) -> Option<Vec2> {
        self.held
            .filter(|held| held.is_drag)
            .map(|held| held.reached)
    }

    pub(crate) fn is_over(&self) -> bool {
        self.held.is_none_or(|held| held.is_over)
    }

    pub(crate) fn prevents_click(&self) -> bool {
        self.prevents_click
    }

    pub(super) fn is_dragging(&self) -> bool {
        self.held.is_some_and(|held| held.is_drag && !held.is_over)
    }

    // why: Bevy counts clicks for each entity, but the first click may replace the wall with its layers
    pub(crate) fn double_clicked_at(&self) -> Option<Vec2> {
        self.held
            .filter(|held| held.is_over && held.count == ClickCount::Second && !self.prevents_click)
            .map(|held| held.start)
    }

    pub(super) fn cursor(&self) -> Option<Vec2> {
        self.cursor
    }

    pub(super) fn grabbed(&self) -> Option<Vec3> {
        self.held.and_then(|held| held.grabbed)
    }

    pub(super) fn moved_from(&self) -> Option<Vec2> {
        self.held
            .filter(|held| held.is_drag)
            .map(|held| held.followed_to)
    }

    pub(super) fn moved(&self) -> Vec2 {
        self.held
            .filter(|held| held.is_drag)
            .map_or(Vec2::ZERO, |held| held.reached - held.followed_to)
    }

    fn start_frame(&mut self) {
        self.forget_finished();
        if let Some(held) = &mut self.held {
            held.is_new = false;
            if held.is_drag {
                held.followed_to = held.reached;
            }
        }
    }

    fn forget_finished(&mut self) {
        if let Some(held) = self.held.take_if(|held| held.is_over) {
            let is_click = held.button == MouseButton::Left
                && matches!(held.owner, Some(PressOwner::Camera(_)))
                && held.count == ClickCount::First
                && !self.prevents_click;
            self.last_click = is_click.then_some(Click {
                at: held.start,
                pressed_at: held.pressed_at,
            });
        }
    }

    fn read(&mut self, event: &WindowEvent) {
        if let WindowEvent::CursorMoved(moved) = event {
            self.move_to(moved.position);
        } else if let WindowEvent::MouseButtonInput(input) = event {
            match input.state {
                ButtonState::Pressed => self.start(input.button),
                ButtonState::Released => self.release(input.button),
            }
        } else if let WindowEvent::WindowFocused(WindowFocused { focused: false, .. }) = event {
            self.abandon();
        }
    }

    fn move_to(&mut self, position: Vec2) {
        self.cursor = Some(position);
        if let Some(held) = self.held.as_mut().filter(|held| !held.is_over) {
            held.reached = position;
            if held.start.distance(position) >= DRAG_START_PIXELS {
                held.is_drag = true;
                self.prevents_click = true;
            }
        }
    }

    fn start(&mut self, button: MouseButton) {
        // why: the same button goes down twice only if the system never told that it went up
        let is_other_held = self
            .held
            .is_some_and(|held| !held.is_over && held.button != button);
        if !DRAG_BUTTONS.contains(&button) {
            return;
        }
        if is_other_held {
            // why: nothing follows this button, so nobody could tell its click from a drag later
            self.prevents_click = true;
            return;
        }
        self.forget_finished();
        self.prevents_click = false;
        let last_click = self.last_click.take();
        let now = self.now;
        self.held = self.cursor.map(|cursor| Held {
            button,
            pressed_at: now,
            count: match last_click {
                Some(last)
                    if button == MouseButton::Left
                        && last.is_followed_by(Click {
                            at: cursor,
                            pressed_at: now,
                        }) =>
                {
                    ClickCount::Second
                }
                Some(_) | None => ClickCount::First,
            },
            owner: None,
            grabbed: None,
            start: cursor,
            followed_to: cursor,
            reached: cursor,
            is_new: true,
            is_drag: false,
            is_over: false,
        });
    }

    fn release(&mut self, button: MouseButton) {
        if let Some(held) = self.held.as_mut().filter(|held| held.button == button) {
            held.is_over = true;
        }
    }

    fn abandon(&mut self) {
        if let Some(held) = self.held.as_mut().filter(|held| !held.is_over) {
            held.is_over = true;
            // why: the button may still go up over the same part later
            self.prevents_click = true;
        }
    }
}

pub(crate) fn nearest_hit(hovered: &HashMap<PointerId, EntityHashMap<HitData>>) -> Option<Vec3> {
    hovered
        .values()
        .flat_map(|hits| hits.values())
        .filter(|hit| hit.position.is_some())
        .min_by(|one, other| one.depth.total_cmp(&other.depth))
        .and_then(|hit| hit.position)
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Press>().add_systems(
        PreUpdate,
        (
            // why: clicks are sent while hovering is worked out, and must know by then whether this was a drag
            follow.after(InputSystems).before(PickingSystems::Hover),
            decide_owner.in_set(PickingSystems::PostHover),
        )
            .chain(),
    );
}

// why: only this stream keeps the order of movements and buttons within a frame
fn follow(
    mut events: MessageReader<WindowEvent>,
    mut press: ResMut<Press>,
    time: Res<Time<Real>>,
    strategy: Res<TimeUpdateStrategy>,
) {
    press.now = now(&time, &strategy);
    press.start_frame();
    for event in events.read() {
        press.read(event);
    }
}

// why: Bevy's clock shows the time of the last frame, which may be long ago because the app sleeps between inputs
pub(super) fn now(time: &Time<Real>, strategy: &TimeUpdateStrategy) -> Option<Instant> {
    if matches!(strategy, TimeUpdateStrategy::Automatic) {
        Some(Instant::now())
    } else {
        time.last_update()
    }
}

fn decide_owner(
    mut press: ResMut<Press>,
    keys: Res<ButtonInput<KeyCode>>,
    tool: Res<ClickMode>,
    hovered: Res<HoverMap>,
    hovered_before: Res<PreviousHoverMap>,
    interface: Query<(), With<Node>>,
) {
    let cursor = press.cursor;
    let Some(held) = press.held.as_mut().filter(|held| held.owner.is_none()) else {
        return;
    };
    // why: in a slow frame the cursor may have left the place of the press already
    let under_press = if cursor == Some(held.start) {
        &hovered.0
    } else {
        &hovered_before.0
    };
    held.grabbed = nearest_hit(under_press);
    held.owner = Some(PressOwner::of(
        held.button,
        keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
        *tool,
        widget::is_over_card(under_press, &interface),
    ));
}

#[cfg(test)]
impl Press {
    pub(crate) fn after_drag() -> Self {
        Self::dragged(Vec2::ZERO, Vec2::X * DRAG_START_PIXELS, None)
    }

    pub(super) fn dragged(from: Vec2, to: Vec2, grabbed: Option<Vec3>) -> Self {
        let mut press = Self::default();
        press.move_to(from);
        press.start(MouseButton::Left);
        if let Some(held) = &mut press.held {
            held.grabbed = grabbed;
        }
        press.move_to(to);
        press.release(MouseButton::Left);
        press
    }

    pub(super) fn drag_on_to(&mut self, place: Vec2) {
        self.start_frame();
        self.move_to(place);
    }

    pub(super) fn held_at(place: Vec2) -> Self {
        let mut press = Self::default();
        press.move_to(place);
        press.start(MouseButton::Right);
        press
    }

    pub(super) fn held_drag() -> Self {
        let mut press = Self::default();
        press.move_to(Vec2::ZERO);
        press.start(MouseButton::Left);
        press.move_to(Vec2::X * DRAG_START_PIXELS);
        press
    }

    pub(crate) fn double_clicked(at: Vec2, grabbed: Option<Vec3>) -> Self {
        let mut press = Self {
            now: Some(Instant::now()),
            ..default()
        };
        press.move_to(at);
        for _ in 0..2 {
            press.start(MouseButton::Left);
            if let Some(held) = &mut press.held {
                held.owner = Some(PressOwner::Camera(DragKind::Pan));
                held.grabbed = grabbed;
            }
            press.release(MouseButton::Left);
        }
        press
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MouseButton::{Back, Left, Right};
    use bevy::time::TimePlugin;

    const START: Vec2 = Vec2::new(100.0, 50.0);

    fn pressed(button: MouseButton) -> Press {
        let mut press = Press::default();
        press.move_to(START);
        press.start(button);
        press
    }

    #[test]
    fn a_press_becomes_a_drag_only_after_a_few_pixels_and_loses_none_of_them() {
        let mut press = pressed(Left);
        press.start_frame();
        press.move_to(START + Vec2::X * 3.0);
        assert_eq!((press.moved(), press.prevents_click()), (Vec2::ZERO, false));
        press.start_frame();
        press.move_to(START + Vec2::X * 5.0);
        assert_eq!(
            (press.moved(), press.prevents_click()),
            (Vec2::X * 5.0, true)
        );
        press.start_frame();
        assert_eq!(press.moved(), Vec2::ZERO);
        press.move_to(START);
        assert_eq!(press.moved(), Vec2::X * -5.0);
    }

    #[test]
    fn a_drag_keeps_the_movement_that_comes_with_the_release_and_none_after_it() {
        let mut press = pressed(Left);
        press.move_to(START + Vec2::Y * 30.0);
        press.release(Left);
        press.move_to(START + Vec2::Y * 90.0);
        assert_eq!(press.moved(), Vec2::Y * 30.0);
        assert!(press.is_over());
        press.start_frame();
        press.move_to(START);
        assert_eq!((press.moved(), press.dragged_to()), (Vec2::ZERO, None));
        assert!(press.prevents_click());
        press.start(Left);
        assert!(!press.prevents_click());
    }

    #[test]
    fn a_second_button_neither_takes_over_a_press_nor_ends_it() {
        let mut press = pressed(Right);
        press.start_frame();
        press.start(Left);
        press.release(Left);
        assert!(!press.is_over());
        press.move_to(START + Vec2::X * 9.0);
        assert_eq!(press.moved(), Vec2::X * 9.0);
        press.release(Right);
        assert!(press.is_over());

        let mut press = pressed(Right);
        assert!(!press.prevents_click());
        press.start(Left);
        press.release(Right);
        press.start_frame();
        press.move_to(START + Vec2::X * 60.0);
        press.release(Left);
        assert!(press.prevents_click());
        press.start(Left);
        assert!(!press.prevents_click());

        let mut press = pressed(Back);
        assert!(press.is_over());
        press.start(Left);
        assert!(!press.is_over());
    }

    #[test]
    fn a_button_whose_release_was_lost_starts_a_new_press() {
        let mut press = pressed(Left);
        press.move_to(START * 2.0);
        press.start_frame();
        press.start(Left);
        assert_eq!(press.just_started_at(), Some(START * 2.0));
        assert!(!press.prevents_click());
    }

    #[test]
    fn losing_the_focus_ends_the_press_without_a_click() {
        let window = Entity::PLACEHOLDER;
        let focus = |focused| WindowEvent::WindowFocused(WindowFocused { window, focused });
        let mut press = pressed(Left);
        press.read(&focus(true));
        assert!(!press.is_over());
        press.read(&focus(false));
        press.move_to(START * 2.0);
        assert!(press.is_over() && press.prevents_click());
        assert_eq!(press.moved(), Vec2::ZERO);

        let mut press = pressed(Left);
        press.release(Left);
        press.read(&focus(false));
        assert!(!press.prevents_click());
    }

    #[test]
    fn a_button_pressed_at_an_unknown_place_starts_nothing() {
        let mut press = Press::default();
        press.start(Left);
        press.move_to(START);
        assert_eq!((press.moved(), press.is_over()), (Vec2::ZERO, true));
    }

    fn click(press: &mut Press, button: MouseButton, place: Vec2, owner: PressOwner) {
        press.start_frame();
        press.move_to(place);
        press.start(button);
        if let Some(held) = &mut press.held {
            held.owner = Some(owner);
        }
        press.release(button);
    }

    #[test]
    fn only_two_quick_left_clicks_in_one_place_of_the_view_are_a_double_click() {
        let view = PressOwner::Camera(DragKind::Pan);
        let card = PressOwner::Interface;
        for (pause, moved, first_button, first_owner, is_double) in [
            (200, 0.0, Left, view, true),
            (200, 3.0, Left, view, true),
            (200, 30.0, Left, view, false),
            (900, 0.0, Left, view, false),
            (200, 0.0, Right, view, false),
            (200, 0.0, Left, card, false),
        ] {
            let start = Instant::now();
            let mut press = Press {
                now: Some(start),
                ..default()
            };
            click(&mut press, first_button, START, first_owner);
            assert_eq!(press.double_clicked_at(), None);
            press.now = Some(start + Duration::from_millis(pause));
            let place = START + Vec2::X * moved;
            click(&mut press, Left, place, view);
            let case = format!("{pause} {moved} {first_button:?} {first_owner:?}");
            assert_eq!(
                press.double_clicked_at(),
                is_double.then_some(place),
                "{case}"
            );
            press.start_frame();
            assert_eq!(press.double_clicked_at(), None, "{case}");
        }
    }

    #[test]
    fn a_third_click_and_a_drag_are_no_double_click() {
        let view = PressOwner::Camera(DragKind::Pan);
        let mut press = Press {
            now: Some(Instant::now()),
            ..default()
        };
        for is_double in [false, true, false, true] {
            click(&mut press, Left, START, view);
            assert_eq!(press.double_clicked_at().is_some(), is_double);
        }

        click(&mut press, Left, START, view);
        press.start_frame();
        press.start(Left);
        press.move_to(START + Vec2::X * 30.0);
        press.move_to(START);
        press.release(Left);
        assert_eq!(press.double_clicked_at(), None);
        click(&mut press, Left, START, view);
        assert_eq!(press.double_clicked_at(), None);
    }

    #[test]
    fn a_press_belongs_to_what_was_under_it_even_if_the_cursor_left_in_the_same_frame() {
        let mut app = App::new();
        app.add_plugins((TimePlugin, plugin))
            .add_message::<WindowEvent>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ClickMode>();
        let world = app.world_mut();
        let card = world.spawn(Node::default()).id();
        let wall = world.spawn_empty().id();
        let over = |entity| {
            let position = (entity == wall).then_some(Vec3::Y);
            let hit = HitData::new(entity, 0.0, position, None);
            [(PointerId::Mouse, [(entity, hit)].into_iter().collect())]
                .into_iter()
                .collect()
        };
        let pan = PressOwner::Camera(DragKind::Pan);
        for (before, now, moved, expected) in [
            (wall, card, Vec2::ZERO, PressOwner::Interface),
            (card, wall, Vec2::ZERO, pan),
            (card, wall, Vec2::X * 90.0, PressOwner::Interface),
            (wall, card, Vec2::X * 90.0, pan),
        ] {
            app.insert_resource(PreviousHoverMap(over(before)))
                .insert_resource(HoverMap(over(now)))
                .insert_resource(pressed(Left));
            let mut press = app.world_mut().resource_mut::<Press>();
            press.move_to(START + moved);
            app.update();
            let press = app.world().resource::<Press>();
            assert_eq!(press.owner(), Some(expected));
            let has_grabbed_wall = expected == pan;
            assert_eq!(press.grabbed(), has_grabbed_wall.then_some(Vec3::Y));
            app.insert_resource(HoverMap(over(card)))
                .insert_resource(PreviousHoverMap(over(card)));
            app.update();
            assert_eq!(app.world().resource::<Press>().owner(), Some(expected));
        }
    }

    #[test]
    fn of_several_hits_the_nearest_with_a_place_counts() {
        let hit = |number, depth, position| {
            let entity = Entity::from_raw_u32(number).unwrap();
            (entity, HitData::new(entity, depth, position, None))
        };
        let hits = [
            hit(1, 7.0, Some(Vec3::X)),
            hit(2, 3.0, Some(Vec3::Y)),
            hit(3, 1.0, None),
        ];
        let hovered = [(PointerId::Mouse, hits.into_iter().collect())];
        assert_eq!(nearest_hit(&hovered.into_iter().collect()), Some(Vec3::Y));
        assert_eq!(nearest_hit(&HashMap::default()), None);
    }
}
