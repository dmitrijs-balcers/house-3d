use crate::{
    house::{House, paintable::Paintable},
    inspect::selection::Clickable,
    ui::widget::{self, shown_if},
    view::{camera::CameraSystems, press::Press},
};
use bevy::{
    ecs::system::SystemParam,
    picking::{hover::HoverMap, pointer::PointerId},
    prelude::*,
    ui::UiSystems,
    window::{CursorIcon, PrimaryWindow, RequestRedraw, SystemCursorIcon},
};

// why: far enough from the tip of the hand that the hand does not cover the name
const GAP_PIXELS: f32 = 16.0;
const LARGEST_WIDTH_PIXELS: f32 = 260.0;
const HEIGHT_PIXELS: f32 = 32.0;

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
struct HoveredPart(Option<Paintable>);

#[derive(Component)]
struct Label;

#[derive(Component)]
struct LabelText;

#[derive(SystemParam)]
struct Mouse<'w, 's> {
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    hovered: Res<'w, HoverMap>,
    press: Res<'w, Press>,
    interface: Query<'w, 's, (), With<Node>>,
}

impl Mouse<'_, '_> {
    fn target(&self) -> Option<Entity> {
        // why: Bevy keeps the last place of a mouse that left the window, and what was under it there
        if self.window.cursor_position().is_none()
            || self.press.is_dragging()
            || widget::is_over_card(&self.hovered, &self.interface)
        {
            return None;
        }
        let hits = self.hovered.get(&PointerId::Mouse)?;
        let nearest = hits.iter().min_by(|a, b| a.1.depth.total_cmp(&b.1.depth));
        nearest.map(|(entity, _)| *entity)
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<HoveredPart>()
        .add_systems(Startup, spawn_label)
        .add_systems(
            PostUpdate,
            (
                find_part,
                (
                    show_cursor.run_if(resource_changed::<HoveredPart>),
                    write_name.run_if(
                        resource_changed::<HoveredPart>
                            .or_eager(resource_exists_and_changed::<House>),
                    ),
                    place_label,
                    look_again_after_camera.after(CameraSystems::Place),
                ),
            )
                .chain()
                .before(widget::Style)
                .before(UiSystems::Prepare),
        );
}

fn spawn_label(mut commands: Commands) {
    commands.spawn((
        Label,
        Pickable::IGNORE,
        widget::tooltip_surface(Node {
            display: Display::None,
            overflow: Overflow::clip(),
            ..default()
        }),
        children![(LabelText, Pickable::IGNORE, widget::label(""))],
    ));
}

fn find_part(mouse: Mouse, clickable: Clickable, mut part: ResMut<HoveredPart>) {
    let selection = (mouse.target()).and_then(|target| clickable.selection_by(target));
    part.set_if_neq(HoveredPart(selection.and_then(|selection| selection.0)));
}

fn show_cursor(
    part: Res<HoveredPart>,
    window: Single<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    let icon = if part.0.is_some() {
        SystemCursorIcon::Pointer
    } else {
        SystemCursorIcon::Default
    };
    commands.entity(*window).insert(CursorIcon::from(icon));
}

fn write_name(
    part: Res<HoveredPart>,
    house: Option<Res<House>>,
    mut text: Single<&mut Text, With<LabelText>>,
) {
    let name = (part.0.zip(house.as_deref())).and_then(|(part, house)| part.name(house));
    if let Some(name) = name {
        text.set_if_neq(Text::new(name));
    }
}

fn place_label(
    part: Res<HoveredPart>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut label: Single<&mut Node, With<Label>>,
) {
    let cursor = window.cursor_position().filter(|_| part.0.is_some());
    let mut next = label.clone();
    next.display = shown_if(cursor.is_some());
    if let Some(cursor) = cursor {
        let across = Span::beside(cursor.x, LARGEST_WIDTH_PIXELS, window.width());
        let down = Span::beside(cursor.y, HEIGHT_PIXELS, window.height());
        (next.left, next.right) = (across.start, across.end);
        (next.top, next.bottom) = (down.start, down.end);
        next.max_width = px(LARGEST_WIDTH_PIXELS.min(across.room));
    }
    label.set_if_neq(next);
}

// why: the mouse finds parts with the camera of the last frame, and the app then sleeps until input arrives
fn look_again_after_camera(
    part: Res<HoveredPart>,
    moved_cameras: Query<(), (With<Camera3d>, Changed<Transform>)>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if part.0.is_some() && !moved_cameras.is_empty() {
        redraw.write(RequestRedraw);
    }
}

// why: held by the edge next to the cursor, so the label needs no frame to find out its own size
#[derive(Debug, PartialEq)]
struct Span {
    start: Val,
    end: Val,
    room: f32,
}

impl Span {
    fn beside(cursor: f32, largest: f32, window: f32) -> Self {
        let room_before = cursor - GAP_PIXELS;
        let room_after = window - cursor - GAP_PIXELS;
        if room_after >= largest || room_after >= room_before {
            Self {
                start: px(cursor + GAP_PIXELS),
                end: auto(),
                room: room_after,
            }
        } else {
            Self {
                start: auto(),
                end: px(window - cursor + GAP_PIXELS),
                room: room_before,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{house, inspect::selection::ClickMode};
    use bevy::{picking::backend::HitData, platform::collections::HashMap};

    const WALL: Paintable = Paintable::Wall(0);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(plugin)
            .add_message::<RequestRedraw>()
            .init_resource::<HoverMap>()
            .init_resource::<Press>()
            .init_resource::<ClickMode>()
            .insert_resource(house::askersund());
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::splat(100.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app
    }

    fn hover(app: &mut App, hits: &[(Entity, f32)]) {
        let hits = hits
            .iter()
            .map(|&(entity, depth)| (entity, HitData::new(entity, depth, None, None)))
            .collect();
        app.insert_resource(HoverMap(HashMap::from_iter([(PointerId::Mouse, hits)])));
    }

    fn shown(app: &mut App) -> Option<String> {
        app.update();
        let world = app.world_mut();
        let node = world.query_filtered::<&Node, With<Label>>().single(world);
        let is_shown = node.unwrap().display != Display::None;
        let mut texts = world.query_filtered::<&Text, With<LabelText>>();
        let text = texts.single(world).unwrap().0.clone();
        let icon = world.query::<&CursorIcon>().single(world).unwrap();
        assert_eq!(
            *icon == CursorIcon::from(SystemCursorIcon::Pointer),
            is_shown
        );
        is_shown.then_some(text)
    }

    #[test]
    fn only_a_part_that_a_click_would_select_shows_its_name() {
        let mut app = app();
        let wall = app.world_mut().spawn(WALL).id();
        let model = app.world_mut().spawn(ChildOf(wall)).id();
        let roof = app
            .world_mut()
            .spawn(Paintable::Finish(house::paintable::Finish::Roof))
            .id();
        let lawn = app.world_mut().spawn_empty().id();
        let card = app.world_mut().spawn(Node::default()).id();
        let name = WALL.name(&house::askersund()).map(str::to_owned);
        assert!(name.is_some());
        for (hits, expected) in [
            (vec![], None),
            (vec![(wall, 1.0)], name.clone()),
            (vec![(lawn, 1.0)], None),
            (vec![(model, 1.0)], name.clone()),
            (vec![(card, 0.0), (wall, 1.0)], None),
            (vec![(roof, 2.0), (wall, 1.0)], name.clone()),
            (vec![(roof, 1.0), (wall, 2.0)], Some("Roof".into())),
        ] {
            hover(&mut app, &hits);
            assert_eq!(shown(&mut app), expected, "{hits:?}");
        }

        hover(&mut app, &[(wall, 1.0)]);
        for (mode, expected) in [
            (ClickMode::MoveHouse, None),
            (ClickMode::ChooseEntry, None),
            (ClickMode::EditTrees, None),
            (ClickMode::Look, name.clone()),
        ] {
            app.insert_resource(mode);
            assert_eq!(shown(&mut app), expected, "{mode:?}");
        }
        app.insert_resource(Press::held_drag());
        assert_eq!(shown(&mut app), None);
        app.insert_resource(Press::after_drag());
        assert_eq!(shown(&mut app), name);

        let world = app.world_mut();
        let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
        window.set_cursor_position(None);
        assert_eq!(shown(&mut app), None);
    }

    #[test]
    fn a_part_that_went_away_with_the_old_house_shows_nothing() {
        let mut app = app();
        let wall = app.world_mut().spawn(WALL).id();
        hover(&mut app, &[(wall, 1.0)]);
        assert!(shown(&mut app).is_some());
        app.world_mut().despawn(wall);
        assert_eq!(shown(&mut app), None);
    }

    #[test]
    fn the_label_changes_only_with_the_part_or_the_place_of_the_mouse() {
        #[derive(Resource, Default, Debug, PartialEq)]
        struct Changes {
            texts: usize,
            nodes: usize,
        }
        fn count(
            texts: Query<(), (With<LabelText>, Changed<Text>)>,
            nodes: Query<(), (With<Label>, Changed<Node>)>,
            mut changes: ResMut<Changes>,
        ) {
            changes.texts += texts.iter().count();
            changes.nodes += nodes.iter().count();
        }
        let mut app = app();
        app.init_resource::<Changes>().add_systems(Last, count);
        let wall = app.world_mut().spawn(WALL).id();
        hover(&mut app, &[(wall, 1.0)]);
        app.update();
        let shown = Changes { texts: 1, nodes: 1 };
        assert_eq!(*app.world().resource::<Changes>(), shown);
        app.update();
        assert_eq!(*app.world().resource::<Changes>(), shown);

        let world = app.world_mut();
        let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
        window.set_cursor_position(Some(Vec2::splat(120.0)));
        app.update();
        let moved = Changes { texts: 1, nodes: 2 };
        assert_eq!(*app.world().resource::<Changes>(), moved);
    }

    #[test]
    fn another_frame_is_asked_for_only_when_the_camera_moved_over_a_part() {
        let mut app = app();
        let wall = app.world_mut().spawn(WALL).id();
        let camera = app.world_mut().spawn(Camera3d::default()).id();
        app.update();
        for (hits, is_moved, expected) in [
            (vec![(wall, 1.0)], false, 0),
            (vec![(wall, 1.0)], true, 1),
            (vec![(wall, 1.0)], false, 0),
            (vec![], true, 0),
        ] {
            hover(&mut app, &hits);
            if is_moved {
                let mut camera = app.world_mut().entity_mut(camera);
                camera.get_mut::<Transform>().unwrap().translation.x += 1.0;
            }
            app.insert_resource(Messages::<RequestRedraw>::default());
            app.update();
            let requests = app.world().resource::<Messages<RequestRedraw>>();
            assert_eq!(requests.len(), expected, "{hits:?} {is_moved}");
        }
    }

    #[test]
    fn the_label_stays_inside_the_window() {
        for window in [1280.0, 500.0, 200.0] {
            for cursor in [0.0, 1.0, 90.0, 110.0, 190.0, 499.0, 700.0, 1100.0, 1279.0] {
                if cursor >= window {
                    continue;
                }
                let span = Span::beside(cursor, LARGEST_WIDTH_PIXELS, window);
                let width = LARGEST_WIDTH_PIXELS.min(span.room);
                let (from, to) = match (span.start, span.end) {
                    (Val::Px(start), _) => (start, start + width),
                    (_, Val::Px(end)) => (window - end - width, window - end),
                    other => panic!("{other:?} has no place"),
                };
                let case = format!("{cursor} in {window}: {span:?}");
                assert!(width > 0.0 && from >= 0.0 && to <= window, "{case}");
                assert!(to <= cursor || from >= cursor, "{case}");
            }
        }
        let low = Span::beside(790.0, HEIGHT_PIXELS, 800.0);
        assert_eq!((low.start, low.end), (auto(), px(26.0)));
    }
}
