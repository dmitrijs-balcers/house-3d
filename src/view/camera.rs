use crate::{
    ui::widget,
    view::orbit::{MAX_DISTANCE, Orbit},
};
use bevy::{
    camera::{CameraUpdateSystems, visibility::VisibilitySystems},
    core_pipeline::tonemapping::Tonemapping,
    input::{
        common_conditions::input_just_pressed,
        mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    },
    picking::hover::HoverMap,
    prelude::*,
    render::view::NoIndirectDrawing,
};
use std::mem;

const VIEW_KEY: KeyCode = KeyCode::KeyP;
// why: trackpads report scrolling in pixels, mouse wheels in lines
const PIXELS_PER_LINE: f32 = 100.0;
const MAX_LAND_DISTANCE: f32 = 400.0;

#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub(crate) enum View {
    #[default]
    Orbit,
    Plan,
}

impl View {
    pub(super) fn toggled(self) -> Self {
        match self {
            Self::Orbit => Self::Plan,
            Self::Plan => Self::Orbit,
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
            _ => MAX_DISTANCE,
        }
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CameraSystems {
    Place,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<View>()
        .init_resource::<Surroundings>()
        .add_systems(Startup, spawn)
        .add_systems(
            Update,
            (
                toggle_view.run_if(input_just_pressed(VIEW_KEY)),
                control,
                start_over.run_if(resource_changed::<Surroundings>),
            )
                .chain(),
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
        // why: without it the walk wander-turaida-5, which is by day, ends with stray triangles in Bevy 0.20.1
        NoIndirectDrawing,
    ));
}

fn start_over(surroundings: Res<Surroundings>, mut orbit: Single<&mut Orbit>) {
    **orbit = surroundings.start();
}

fn toggle_view(mut view: ResMut<View>) {
    *view = view.toggled();
}

pub(crate) fn control(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    hovered: Res<HoverMap>,
    interface: Query<(), With<Node>>,
    view: Res<View>,
    surroundings: Res<Surroundings>,
    mut far_from_house: Local<Option<Orbit>>,
    mut orbit: Single<&mut Orbit>,
) {
    let right = buttons.pressed(MouseButton::Right);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let pan = buttons.pressed(MouseButton::Middle) || (right && (shift || *view == View::Plan));
    let dragging = (right || pan) && motion.delta != Vec2::ZERO;
    let scrolled = if widget::is_over_card(&hovered, &interface) {
        0.0
    } else {
        scroll.delta.y
    };
    if !dragging && scrolled == 0.0 && !view.is_changed() {
        return;
    }

    // why: the plan shows only the house, which may be out of sight on the land
    if *surroundings == Surroundings::Land && view.is_changed() {
        match *view {
            View::Plan if orbit.has_lost_house() => {
                *far_from_house = Some(mem::replace(&mut **orbit, Orbit::START));
            }
            View::Orbit => {
                if let Some(before) = far_from_house.take() {
                    **orbit = before;
                }
            }
            View::Plan => {}
        }
    }
    if dragging && pan {
        orbit.pan_along_floor(motion.delta, *view);
    } else if dragging {
        orbit.rotate(motion.delta);
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scrolled,
        MouseScrollUnit::Pixel => scrolled / PIXELS_PER_LINE,
    };
    orbit.zoom(lines, surroundings.farthest(*view));
}

fn place(view: Res<View>, camera: Single<(&Orbit, &mut Transform, &mut Projection)>) {
    let (orbit, mut transform, mut projection) = camera.into_inner();
    *transform = orbit.transform(*view);
    *projection = orbit.projection(*view);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;

    fn placed(app: &mut App) -> (Transform, bool) {
        let world = app.world_mut();
        let mut cameras = world.query::<(&Transform, &Projection)>();
        let (transform, projection) = cameras.single(world).unwrap();
        let has_perspective = matches!(projection, Projection::Perspective(_));
        (*transform, has_perspective)
    }

    #[test]
    fn camera_is_placed_only_when_its_orbit_or_the_view_changes() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, plugin))
            .init_resource::<HoverMap>();
        app.update();
        let start = placed(&mut app);
        assert_eq!(start, (Orbit::START.transform(View::Orbit), true));

        let world = app.world_mut();
        let mut transforms = world.query_filtered::<&mut Transform, With<Orbit>>();
        let elsewhere = Transform::from_xyz(1.0, 2.0, 3.0);
        *transforms.single_mut(world).unwrap() = elsewhere;
        app.update();
        assert_eq!(placed(&mut app).0, elsewhere);

        let world = app.world_mut();
        let mut orbits = world.query::<&mut Orbit>();
        let mut orbit = orbits.single_mut(world).unwrap();
        orbit.rotate(Vec2::new(40.0, 0.0));
        let turned = orbit.transform(View::Orbit);
        app.update();
        assert_eq!(placed(&mut app), (turned, true));

        app.insert_resource(View::Plan);
        app.update();
        let (transform, has_perspective) = placed(&mut app);
        assert!(transform.forward().abs_diff_eq(Vec3::NEG_Y, 1e-5));
        assert!(!has_perspective);
    }
}
