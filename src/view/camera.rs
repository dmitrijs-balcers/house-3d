use crate::{
    house::opening::Side,
    inspect::selection::ClickMode,
    land::LandRoot,
    view::{
        flight::Flight,
        gesture::Gesture,
        orbit::{MAX_DISTANCE, MAX_LAND_DISTANCE, Orbit, Sight},
        press::{self, Press, PressOwner},
    },
};
use bevy::{
    camera::{CameraUpdateSystems, visibility::VisibilitySystems},
    core_pipeline::tonemapping::Tonemapping,
    ecs::system::SystemParam,
    input::common_conditions::input_just_pressed,
    picking::{
        backend::PointerHits,
        hover::HoverMap,
        mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings},
    },
    prelude::*,
};
use std::mem;

const VIEW_KEY: KeyCode = KeyCode::KeyP;

#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) enum View {
    #[default]
    Orbit,
    Plan,
    // why: the number of a wall of the house, which may be gone after the house file is saved
    Wall {
        wall: usize,
        side: Side,
    },
}

impl View {
    pub(super) fn toggled(self) -> Self {
        match self {
            Self::Orbit => Self::Plan,
            Self::Plan | Self::Wall { .. } => Self::Orbit,
        }
    }
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum PlanStyle {
    #[default]
    Drawing,
    Textured,
}

impl PlanStyle {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Drawing => Self::Textured,
            Self::Textured => Self::Drawing,
        }
    }
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum Surroundings {
    #[default]
    Lawn,
    Land,
}

impl Surroundings {
    fn start(self) -> Orbit {
        match self {
            Self::Lawn => Orbit::START,
            Self::Land => Orbit::LAND_START,
        }
    }

    fn farthest(self, view: View) -> f32 {
        match (self, view) {
            (Self::Land, View::Orbit) => MAX_LAND_DISTANCE,
            (Self::Lawn, View::Orbit)
            | (Self::Lawn | Self::Land, View::Plan | View::Wall { .. }) => MAX_DISTANCE,
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct Middle<'w, 's> {
    ray_cast: MeshRayCast<'w, 's>,
    pickables: Query<'w, 's, &'static Pickable>,
    surroundings: Res<'w, Surroundings>,
}

impl Middle<'_, '_> {
    pub(crate) fn aim(&mut self, orbit: &mut Orbit) {
        let pickables = &self.pickables;
        let is_found = |entity| pickables.get(entity).map_or(true, |part| part.is_hoverable);
        let settings = MeshRayCastSettings::default().with_filter(&is_found);
        let hits = self.ray_cast.cast_ray(orbit.middle_ray(), &settings);
        let seen = hits.first().map(|(_, hit)| hit.point);
        orbit.aim_at_middle(seen, self.surroundings.farthest(View::Orbit));
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CameraSystems {
    Control,
    Fly,
    Place,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<View>()
        .init_resource::<Surroundings>()
        .add_systems(Startup, spawn)
        .configure_sets(Update, (CameraSystems::Control, CameraSystems::Fly).chain())
        .add_systems(
            Update,
            (
                toggle_view.run_if(input_just_pressed(VIEW_KEY)),
                control,
                start_over.run_if(resource_changed::<Surroundings>),
                focus.run_if(resource_equals(ClickMode::Look)),
            )
                .chain()
                .in_set(CameraSystems::Control),
        )
        .add_systems(
            PostUpdate,
            place
                .run_if(resource_changed::<View>.or_eager(any_match_filter::<Changed<Orbit>>))
                .in_set(CameraSystems::Place)
                .before(CameraUpdateSystems)
                .before(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        );
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        // why: keeps colors true, while Bevy's default needs an extra lookup texture
        Tonemapping::KhronosPbrNeutral,
        Orbit::START,
    ));
}

fn start_over(surroundings: Res<Surroundings>, mut orbit: Single<&mut Orbit>) {
    **orbit = surroundings.start();
}

pub(super) fn toggle_view(mut view: ResMut<View>) {
    *view = view.toggled();
}

pub(crate) fn control(
    mut gestures: MessageReader<Gesture>,
    view: Res<View>,
    surroundings: Res<Surroundings>,
    mut kept: Local<Option<Orbit>>,
    mut previous_view: Local<View>,
    mut grabbed: Local<Option<Vec3>>,
    mut middle: Middle,
    press: Res<Press>,
    hovered: Res<HoverMap>,
    mut hits: MessageReader<PointerHits>,
    lands: Query<(), With<LandRoot>>,
    camera: Single<(&Camera, &mut Orbit)>,
) {
    let (camera, mut orbit) = camera.into_inner();
    let picks = hits.read().flat_map(|hits| &hits.picks);
    // why: a tree or a building may hide the ground from the hover map, and a step past it would end below the grass
    let ground = picks
        .filter(|(entity, _)| lands.contains(*entity))
        .last()
        .and_then(|(_, hit)| hit.position);
    // why: a place on one land means nothing on the next
    if surroundings.is_changed() {
        *kept = None;
    }
    if *previous_view != *view {
        // why: the plan must show what the middle of the picture showed, and not what was grabbed last
        if *previous_view == View::Orbit {
            middle.aim(&mut orbit);
        }
        if let Some(before) = kept.take() {
            *orbit = before;
        }
        match *view {
            View::Orbit => {}
            View::Plan => {
                // why: the plan shows only the house, which may be out of sight
                if orbit.has_lost_house() {
                    *kept = Some(mem::replace(&mut *orbit, Orbit::START));
                }
            }
            // why: a place on the drawing of a wall means nothing in the house
            View::Wall { .. } => *kept = Some(*orbit),
        }
        *previous_view = *view;
    }
    let is_same_drag = press.moved_from().is_some() && press.just_started_at().is_none();
    if !is_same_drag || view.is_changed() || surroundings.is_changed() {
        *grabbed = None;
    }
    let Some(screen) = camera.logical_viewport_size() else {
        gestures.clear();
        return;
    };
    let view = *view;
    let farthest = surroundings.farthest(view);
    let drag_by = |pixels| {
        let from = press.moved_from()?;
        Some((Sight::at(from, screen)?, Sight::at(from + pixels, screen)?))
    };
    for gesture in gestures.read() {
        match *gesture {
            Gesture::Turn(pixels) => {
                if let Some((from, to)) = drag_by(pixels) {
                    let anchor = orbit.anchor(from, grabbed.or(press.grabbed()), view, farthest);
                    *grabbed = Some(anchor.point());
                    orbit.turn(pixels, anchor, to, farthest);
                }
            }
            Gesture::Pan(pixels) => {
                if let Some((from, to)) = drag_by(pixels) {
                    let anchor = orbit.anchor(from, grabbed.or(press.grabbed()), view, farthest);
                    *grabbed = Some(anchor.point());
                    orbit.pan(anchor, to, view, farthest);
                }
            }
            Gesture::Zoom(lines) => {
                let cursor = press.cursor().unwrap_or(screen / 2.0);
                if let Some(at) = Sight::at(cursor, screen) {
                    let hit = press::nearest_hit(&hovered);
                    let mut anchor = orbit.anchor(at, hit, view, farthest);
                    if let Some(ground) = ground {
                        anchor = anchor.above_ground(orbit.depth_of(ground));
                    }
                    orbit.zoom(lines, anchor, view, farthest);
                }
            }
        }
    }
}

// why: a tool of the land needs both clicks for itself
fn focus(
    press: Res<Press>,
    view: Res<View>,
    surroundings: Res<Surroundings>,
    camera: Single<(&Camera, &Orbit)>,
    mut flight: ResMut<Flight>,
) {
    let (camera, orbit) = *camera;
    let is_in_view = matches!(press.owner(), Some(PressOwner::Camera(_)));
    let (Some(place), Some(screen), true) = (
        press.double_clicked_at(),
        camera.logical_viewport_size(),
        is_in_view,
    ) else {
        return;
    };
    // why: there is nothing to look at in the sky, while the plan may have nothing for the mouse to find
    if *view == View::Orbit && press.grabbed().is_none() {
        return;
    }
    if let Some(at) = Sight::at(place, screen) {
        let farthest = surroundings.farthest(*view);
        let anchor = orbit.anchor(at, press.grabbed(), *view, farthest);
        flight.start(orbit, orbit.focused_on(anchor, farthest), *view);
    }
}

fn place(view: Res<View>, camera: Single<(&Orbit, &mut Transform, &mut Projection)>) {
    let (orbit, mut transform, mut projection) = camera.into_inner();
    *transform = orbit.transform(*view);
    *projection = orbit.projection(*view);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::flight;
    use bevy::{
        camera::RenderTargetInfo,
        input::InputPlugin,
        picking::{backend::HitData, pointer::PointerId},
        time::TimeUpdateStrategy,
        window::RequestRedraw,
    };
    use std::time::Duration;

    const SCREEN: Vec2 = Vec2::new(1280.0, 500.0);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, plugin))
            .add_message::<Gesture>()
            .add_message::<PointerHits>()
            .init_resource::<Press>()
            .init_resource::<Flight>()
            .init_resource::<ClickMode>()
            .init_resource::<HoverMap>()
            .init_resource::<Assets<Mesh>>();
        app.update();
        app
    }

    fn orbit(app: &mut App) -> Mut<'_, Orbit> {
        let world = app.world_mut();
        world.query::<&mut Orbit>().single_mut(world).unwrap()
    }

    fn change_view(app: &mut App, view: View) {
        app.insert_resource(view);
        app.update();
    }

    // why: without a renderer nothing else tells the camera the size of its picture
    fn place_shown(app: &mut App, point: Vec3) -> Vec2 {
        let world = app.world_mut();
        let mut cameras = world.query::<(&mut Camera, &Projection, &Transform)>();
        let (mut camera, projection, transform) = cameras.single_mut(world).unwrap();
        let mut projection = projection.clone();
        projection.update(SCREEN.x, SCREEN.y);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: SCREEN.as_uvec2(),
            scale_factor: 1.0,
        });
        camera
            .world_to_viewport(&(*transform).into(), point)
            .unwrap()
    }

    fn placed(app: &mut App) -> (Transform, bool) {
        let world = app.world_mut();
        let mut cameras = world.query::<(&Transform, &Projection)>();
        let (transform, projection) = cameras.single(world).unwrap();
        let has_perspective = matches!(projection, Projection::Perspective(_));
        (*transform, has_perspective)
    }

    const WALL: View = View::Wall {
        wall: 0,
        side: Side::Left,
    };

    #[test]
    fn the_key_leads_to_the_plan_and_from_every_flat_view_back_to_the_house() {
        for (view, expected) in [
            (View::Orbit, View::Plan),
            (View::Plan, View::Orbit),
            (WALL, View::Orbit),
        ] {
            assert_eq!(view.toggled(), expected);
        }
    }

    #[test]
    fn camera_is_placed_only_when_its_orbit_or_the_view_changes() {
        let mut app = app();
        let start = placed(&mut app);
        assert_eq!(start, (Orbit::START.transform(View::Orbit), true));

        let world = app.world_mut();
        let mut transforms = world.query_filtered::<&mut Transform, With<Orbit>>();
        let elsewhere = Transform::from_xyz(1.0, 2.0, 3.0);
        *transforms.single_mut(world).unwrap() = elsewhere;
        app.update();
        assert_eq!(placed(&mut app).0, elsewhere);

        let mut orbit = orbit(&mut app);
        orbit.face(Vec3::X);
        let turned = orbit.transform(View::Orbit);
        app.update();
        assert_eq!(placed(&mut app), (turned, true));

        app.insert_resource(View::Plan);
        app.update();
        let (transform, has_perspective) = placed(&mut app);
        assert!(transform.forward().abs_diff_eq(Vec3::NEG_Y, 1e-5));
        assert!(!has_perspective);
    }

    #[test]
    fn a_gesture_keeps_the_point_that_the_mouse_found_under_the_cursor() {
        const MOST_PIXELS_APART: f32 = 0.5;
        let point = Vec3::new(3.0, 2.0, -1.0);
        let way = Vec2::new(90.0, -40.0);
        for view in [View::Orbit, View::Plan, WALL] {
            for gesture in [Gesture::Turn(way), Gesture::Pan(way), Gesture::Zoom(3.0)] {
                if view != View::Orbit && gesture == Gesture::Turn(way) {
                    continue;
                }
                let mut app = app();
                change_view(&mut app, view);
                let from = place_shown(&mut app, point);
                let to = from + way;
                hover(&mut app, Entity::PLACEHOLDER, point);
                let (press, expected) = if let Gesture::Zoom(_) = gesture {
                    (Press::dragged(to, from, None), from)
                } else {
                    (Press::dragged(from, to, Some(point)), to)
                };
                app.insert_resource(press);
                let before = *orbit(&mut app);
                app.world_mut().write_message(gesture);
                app.update();
                assert_ne!(*orbit(&mut app), before);
                let shown = place_shown(&mut app, point);
                assert!(
                    shown.distance(expected) < MOST_PIXELS_APART,
                    "{gesture:?} in {view:?}: {shown} instead of {expected}"
                );
            }
        }
    }

    fn hover(app: &mut App, entity: Entity, point: Vec3) {
        let hit = HitData::new(entity, 1.0, Some(point), None);
        let hits = [(entity, hit)].into_iter().collect();
        app.insert_resource(HoverMap([(PointerId::Mouse, hits)].into_iter().collect()));
    }

    #[test]
    fn scrolling_passes_a_wall_but_not_the_ground_of_a_land() {
        let way = Orbit::START.middle_ray();
        let ahead = way.get_point(3.0);
        for (ground, is_passed) in [(None, true), (Some(3.0), false), (Some(3.1), false)] {
            let mut app = app();
            let place = place_shown(&mut app, ahead);
            let wall = app.world_mut().spawn_empty().id();
            let land = app.world_mut().spawn(LandRoot).id();
            hover(&mut app, wall, ahead);
            app.insert_resource(Press::held_at(place));
            for _ in 0..20 {
                if let Some(depth) = ground {
                    let hit = HitData::new(land, depth, Some(way.get_point(depth)), None);
                    let hits = PointerHits::new(PointerId::Mouse, vec![(land, hit)], 0.0);
                    app.world_mut().write_message(hits);
                }
                app.world_mut().write_message(Gesture::Zoom(1.0));
                app.update();
            }
            let (camera, _) = placed(&mut app);
            let has_passed = (ahead - camera.translation).dot(*camera.forward()) < 0.0;
            assert_eq!(has_passed, is_passed, "{ground:?}");
        }
    }

    #[test]
    fn the_plan_and_back_keep_a_camera_inside_a_room() {
        let mut app = app();
        orbit(&mut app).lower_to_horizon();
        orbit(&mut app).carry(Isometry3d::from_xyz(0.0, -4.0, -25.0));
        app.update();
        let (inside, _) = placed(&mut app);
        assert!(inside.translation.y < 2.0);
        change_view(&mut app, View::Plan);
        change_view(&mut app, View::Orbit);
        let (after, _) = placed(&mut app);
        assert!(after.translation.abs_diff_eq(inside.translation, 1e-3));
        assert_eq!(after.rotation, inside.rotation);
    }

    #[test]
    fn a_drag_from_the_sky_keeps_its_first_depth_below_the_horizon() {
        const MOST_METERS_PER_STEP: f32 = 2.0;
        for turns in [true, false] {
            let mut app = app();
            orbit(&mut app).lower_to_horizon();
            place_shown(&mut app, Vec3::ZERO);
            app.insert_resource(Press::held_at(Vec2::new(640.0, 20.0)));
            app.update();
            let mut eye = placed(&mut app).0.translation;
            for step in 1..=30_u8 {
                let way = Vec2::new(4.0, 5.0);
                let place = Vec2::new(640.0, 20.0) + way * f32::from(step);
                app.world_mut().resource_mut::<Press>().drag_on_to(place);
                app.world_mut().write_message(if turns {
                    Gesture::Turn(way)
                } else {
                    Gesture::Pan(way)
                });
                app.update();
                let next = placed(&mut app).0.translation;
                let meters = next.distance(eye);
                assert!(meters < MOST_METERS_PER_STEP, "{step}: {meters} m");
                eye = next;
            }
        }
    }

    #[test]
    fn a_double_click_flies_to_its_point_unless_a_tool_or_the_sky_is_clicked() {
        let point = Vec3::new(3.0, 2.0, -1.0);
        for (view, mode, grabbed, is_flight) in [
            (View::Orbit, ClickMode::Look, Some(point), true),
            (View::Orbit, ClickMode::Look, None, false),
            (View::Orbit, ClickMode::EditTrees, Some(point), false),
            (View::Plan, ClickMode::Look, None, true),
            (WALL, ClickMode::Look, None, true),
        ] {
            let mut app = app();
            app.add_plugins(flight::plugin)
                .add_message::<RequestRedraw>()
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                    33,
                )));
            change_view(&mut app, view);
            let place = place_shown(&mut app, point);
            let before = *orbit(&mut app);
            app.insert_resource(mode)
                .insert_resource(Press::double_clicked(place, grabbed));
            app.update();
            app.insert_resource(Press::default());
            for _ in 0..10 {
                app.update();
            }
            assert_eq!(*orbit(&mut app) != before, is_flight, "{view:?} {mode:?}");
            if is_flight {
                let shown = place_shown(&mut app, point);
                assert!(shown.distance(SCREEN / 2.0) < 0.5, "{shown}");
            }
        }
    }

    #[test]
    fn the_plan_starts_over_far_from_the_house_and_the_camera_comes_back_after_it() {
        for surroundings in [Surroundings::Lawn, Surroundings::Land] {
            let mut app = app();
            app.insert_resource(surroundings);
            app.update();
            orbit(&mut app).carry(Isometry3d::from_xyz(40.0, 0.0, 0.0));
            let far = *orbit(&mut app);
            change_view(&mut app, View::Plan);
            assert_eq!(*orbit(&mut app), Orbit::START);
            change_view(&mut app, View::Orbit);
            assert_eq!(*orbit(&mut app), far);
        }
    }

    #[test]
    fn a_camera_place_kept_on_one_land_is_forgotten_on_the_next() {
        let mut app = app();
        app.insert_resource(Surroundings::Land);
        app.update();
        orbit(&mut app).carry(Isometry3d::from_xyz(40.0, 0.0, 0.0));
        change_view(&mut app, View::Plan);

        // why: the menu leaves the plan and the land in one frame
        app.insert_resource(Surroundings::Lawn);
        change_view(&mut app, View::Orbit);
        app.insert_resource(Surroundings::Land);
        app.update();
        assert_eq!(*orbit(&mut app), Orbit::LAND_START);

        let mut near_house = Orbit::START;
        near_house.carry(Isometry3d::from_xyz(1.0, 0.0, 0.0));
        *orbit(&mut app) = near_house;
        change_view(&mut app, View::Plan);
        change_view(&mut app, View::Orbit);
        assert_eq!(*orbit(&mut app), near_house);
    }
}
