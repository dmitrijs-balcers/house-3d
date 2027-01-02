use crate::{
    inspect::selection::{Clickable, Selection},
    ui::widget,
    view::{camera::CameraSystems, press::Press},
};
use bevy::{
    ecs::system::SystemParam,
    picking::{hover::HoverMap, pointer::PointerId},
    prelude::*,
    window::{CursorIcon, PrimaryWindow, RequestRedraw, SystemCursorIcon},
};

// why: a click on it would select a part
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
enum UnderMouse {
    Part,
    #[default]
    Nothing,
}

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
    app.init_resource::<UnderMouse>().add_systems(
        PostUpdate,
        (
            find_part,
            show_cursor.run_if(resource_changed::<UnderMouse>),
            look_again_after_camera.after(CameraSystems::Place),
        )
            .chain(),
    );
}

fn find_part(mouse: Mouse, clickable: Clickable, mut under_mouse: ResMut<UnderMouse>) {
    let selection = (mouse.target()).and_then(|target| clickable.selection_by(target));
    under_mouse.set_if_neq(match selection {
        Some(Selection(Some(_))) => UnderMouse::Part,
        Some(Selection(None)) | None => UnderMouse::Nothing,
    });
}

fn show_cursor(
    under_mouse: Res<UnderMouse>,
    window: Single<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
) {
    let icon = match *under_mouse {
        UnderMouse::Part => SystemCursorIcon::Pointer,
        UnderMouse::Nothing => SystemCursorIcon::Default,
    };
    commands.entity(*window).insert(CursorIcon::from(icon));
}

// why: the mouse finds parts with the camera of the last frame, and the app then sleeps until input arrives
fn look_again_after_camera(
    under_mouse: Res<UnderMouse>,
    moved_cameras: Query<(), (With<Camera3d>, Changed<Transform>)>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if *under_mouse == UnderMouse::Part && !moved_cameras.is_empty() {
        redraw.write(RequestRedraw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{house::paintable::Paintable, inspect::selection::ClickMode};
    use bevy::{picking::backend::HitData, platform::collections::HashMap};

    const WALL: Paintable = Paintable::Wall(0);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(plugin)
            .add_message::<RequestRedraw>()
            .init_resource::<HoverMap>()
            .init_resource::<Press>()
            .init_resource::<ClickMode>();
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

    fn shows_hand(app: &mut App) -> bool {
        app.update();
        let world = app.world_mut();
        let icon = world.query::<&CursorIcon>().single(world).unwrap();
        *icon == CursorIcon::from(SystemCursorIcon::Pointer)
    }

    #[test]
    fn only_a_part_that_a_click_would_select_shows_a_hand() {
        let mut app = app();
        let wall = app.world_mut().spawn(WALL).id();
        let model = app.world_mut().spawn(ChildOf(wall)).id();
        let lawn = app.world_mut().spawn_empty().id();
        let card = app.world_mut().spawn(Node::default()).id();
        for (hits, expected) in [
            (vec![], false),
            (vec![(wall, 1.0)], true),
            (vec![(lawn, 1.0)], false),
            (vec![(model, 1.0)], true),
            (vec![(card, 0.0), (wall, 1.0)], false),
            (vec![(lawn, 2.0), (wall, 1.0)], true),
            (vec![(lawn, 1.0), (wall, 2.0)], false),
        ] {
            hover(&mut app, &hits);
            assert_eq!(shows_hand(&mut app), expected, "{hits:?}");
        }

        hover(&mut app, &[(wall, 1.0)]);
        for (mode, expected) in [
            (ClickMode::MoveHouse, false),
            (ClickMode::ChooseEntry, false),
            (ClickMode::EditTrees, false),
            (ClickMode::Look, true),
        ] {
            app.insert_resource(mode);
            assert_eq!(shows_hand(&mut app), expected, "{mode:?}");
        }
        app.insert_resource(Press::held_drag());
        assert!(!shows_hand(&mut app));
        app.insert_resource(Press::after_drag());
        assert!(shows_hand(&mut app));

        let world = app.world_mut();
        let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
        window.set_cursor_position(None);
        assert!(!shows_hand(&mut app));
    }

    #[test]
    fn a_part_that_went_away_with_the_old_house_shows_no_hand() {
        let mut app = app();
        let wall = app.world_mut().spawn(WALL).id();
        hover(&mut app, &[(wall, 1.0)]);
        assert!(shows_hand(&mut app));
        app.world_mut().despawn(wall);
        assert!(!shows_hand(&mut app));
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
}
