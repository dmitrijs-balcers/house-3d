pub(crate) mod edit;
pub(crate) mod facts;
pub(crate) mod foliage;
pub(crate) mod grading;
pub(crate) mod listing;
pub(crate) mod neighbor;
pub(crate) mod offer;
pub(crate) mod parcel;
mod pipe_route;
pub(crate) mod road;
pub(crate) mod scene;
pub(crate) mod site;
pub(crate) mod stream;
pub(crate) mod survey;
pub(crate) mod terrain;
pub(crate) mod tool_options;
pub(crate) mod toolbar;
pub(crate) mod tree;
pub(crate) mod tree_bar;
pub(crate) mod tree_look;
pub(crate) mod tree_model;
pub(crate) mod utilities;
mod utilities_model;
mod utilities_panel;
mod utilities_places;
mod utilities_plan;

use crate::{
    files,
    land::{
        grading::{Driveway, Earthworks, ElevationGrid, Soil},
        offer::Offer,
        parcel::Parcel,
        survey::{SURVEY_FILE, Survey},
        utilities::{Connections, UtilitiesFile},
    },
    view::{
        camera::{self, Surroundings},
        layers::Scenery,
    },
};
use bevy::prelude::*;
use serde::de::DeserializeOwned;
use std::{
    env, io,
    path::{Path, PathBuf},
};

#[derive(Resource, PartialEq)]
pub(crate) struct LandFolder(pub(crate) Option<PathBuf>);

#[derive(Resource)]
pub(crate) struct Land {
    pub(crate) survey: Survey,
    pub(crate) parcel: Parcel,
}

impl Land {
    fn new(survey: Survey) -> io::Result<Self> {
        let parcel = Parcel::try_from(survey.outlines.clone()).map_err(io::Error::other)?;
        Ok(Self { survey, parcel })
    }
}

// why: Place runs on every frame of a move, and the rest only once the house rests
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum LandSystems {
    Place,
    Grade,
    Drape,
}

// why: changes only when the house rests, so everything that lies on the ground can follow it
#[derive(Resource)]
pub(crate) struct Ground {
    pub(crate) natural: ElevationGrid,
    pub(crate) graded: ElevationGrid,
    pub(crate) soil: Soil,
    works: Option<Earthworks>,
    // why: whatever lies on other ground keeps its mesh
    changed_areas: Vec<Rect>,
}

// why: children use land coordinates, with x to the east, z to the south and y above sea level
#[derive(Component)]
#[require(Scenery)]
pub(crate) struct LandRoot;

impl Ground {
    fn new(natural: ElevationGrid) -> Self {
        Self {
            graded: natural.clone(),
            natural,
            soil: Soil::default(),
            works: None,
            changed_areas: Vec::new(),
        }
    }

    fn regrade(&mut self, works: Earthworks) {
        let before = self.works.as_ref();
        let graded = before.map_or_else(
            || self.natural.graded(&works),
            |before| self.natural.regraded(&self.graded, before, &works),
        );
        self.changed_areas = if before.is_some() {
            graded.areas_changed_since(&self.graded)
        } else {
            vec![graded.area()]
        };
        self.soil = self.natural.soil_moved_to(&graded);
        self.graded = graded;
        self.works = Some(works);
    }

    // why: ground beyond the survey continues at the height of its edge, so an area there follows the edge
    fn has_changed_in(&self, area: Rect) -> bool {
        let known = self.graded.area();
        let min = area.min.max(known.min).min(known.max);
        let max = area.max.max(known.min).min(known.max);
        self.changed_areas
            .iter()
            .any(|changed| changed.min.cmple(max).all() && min.cmple(changed.max).all())
    }

    fn has_changed_along(
        &self,
        mut sides: impl Iterator<Item = (Vec2, Vec2)>,
        margin: f32,
    ) -> bool {
        sides.any(|(from, to)| self.has_changed_in(Rect::from_corners(from, to).inflate(margin)))
    }

    fn driveway(&self) -> Option<&Driveway> {
        self.works.as_ref()?.driveway.as_ref()
    }
}

pub fn plugin(app: &mut App) {
    open(app, env::args_os().nth(2).map(PathBuf::from));
    app.add_plugins((
        scene::plugin,
        site::plugin,
        tree::plugin,
        tree_look::plugin,
        road::plugin,
        stream::plugin,
        neighbor::plugin,
        edit::plugin,
        toolbar::plugin,
        tool_options::plugin,
        facts::plugin,
        tree_bar::plugin,
        listing::plugin,
        utilities::plugin,
        utilities_model::plugin,
    ));
}

fn open(app: &mut App, folder: Option<PathBuf>) {
    app.insert_resource(LandFolder(folder))
        .init_resource::<Surroundings>()
        .add_plugins(terrain::plugin)
        .add_systems(
            Update,
            load.run_if(resource_changed::<LandFolder>)
                .before(camera::control),
        );
}

pub(crate) fn is_land(folder: &Path) -> bool {
    files::is_file(&folder.join(SURVEY_FILE))
}

fn load(
    folder: Res<LandFolder>,
    previous: Query<Entity, With<LandRoot>>,
    mut surroundings: ResMut<Surroundings>,
    mut commands: Commands,
) {
    for root in &previous {
        commands.entity(root).despawn();
    }
    commands.remove_resource::<Land>();
    commands.remove_resource::<Ground>();
    commands.remove_resource::<Offer>();
    commands.remove_resource::<UtilitiesFile>();
    commands.remove_resource::<Connections>();

    let Some(folder) = &folder.0 else {
        surroundings.set_if_neq(Surroundings::Lawn);
        return;
    };
    let path = folder.join(SURVEY_FILE);
    match read(&path) {
        Ok((land, ground)) => {
            offer::load(folder, &mut commands);
            utilities::load(folder, &mut commands);
            commands.insert_resource(land);
            commands.insert_resource(ground);
            commands.spawn((LandRoot, Transform::default()));
            // why: the camera starts over on every land, even when it comes from another one
            *surroundings = Surroundings::Land;
        }
        Err(error) => {
            surroundings.set_if_neq(Surroundings::Lawn);
            error!("Cannot open {}: {error}", path.display());
        }
    }
}

fn read_ron<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    ron::from_str(&files::read(path)?).map_err(io::Error::other)
}

fn read(path: &Path) -> io::Result<(Land, Ground)> {
    let survey: Survey = read_ron(path)?;
    let natural = ElevationGrid::from_survey(&survey.heights)
        .map_err(io::Error::other)?
        .refined();
    Ok((Land::new(survey)?, Ground::new(natural)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::outline::{Outline, rectangle},
        history::{self, History, Undo},
        house::{self, HouseFile, roof::Roofs},
        inspect::selection::{ClickMode, Selection},
        land::{
            site::{HousePlace, Site},
            survey::Heights,
            terrain::Boundary,
        },
        sky,
        surfaces::surface::Surfaces,
        view::{
            camera::View, emphasis::Emphasis, flight, gesture, layers::LAWN_LAYER, orbit::Orbit,
            press,
        },
    };
    use bevy::{
        camera::{RenderTargetInfo, visibility::RenderLayers},
        input::{
            ButtonState, InputPlugin,
            keyboard::{Key, KeyboardInput, NativeKey},
            mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel},
            touch::TouchPhase,
        },
        light::DirectionalLightShadowMap,
        picking::{
            backend::{
                PointerHits,
                ray::{RayId, RayMap},
            },
            hover::{HoverMap, PreviousHoverMap},
            pointer::PointerId,
        },
        window::{CursorMoved, PrimaryWindow, RequestRedraw, WindowEvent},
    };
    use std::fs;

    fn survey() -> Survey {
        Survey {
            name: "Test".into(),
            parcel: "0".into(),
            outlines: vec![
                rectangle(Vec2::splat(-20.0), Vec2::splat(20.0))
                    .points()
                    .to_vec(),
            ],
            heights: Heights {
                corner: Vec2::splat(-30.0),
                step: 1.0,
                columns: 61,
                centimeters: (0..61)
                    .flat_map(|_| 0..61)
                    .map(|east| 500 + east * 10)
                    .collect(),
            },
            ..default()
        }
    }

    fn app_without_land() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            InputPlugin,
            TransformPlugin,
            AssetPlugin::default(),
        ))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<GizmoAsset>()
        .init_resource::<DirectionalLightShadowMap>()
        .init_resource::<HoverMap>()
        .init_resource::<PreviousHoverMap>()
        .add_message::<WindowEvent>()
        .init_resource::<RayMap>()
        .add_message::<PointerHits>()
        .init_resource::<Selection>()
        .init_resource::<Roofs>()
        .init_resource::<Emphasis>()
        .init_resource::<ClickMode>()
        .init_resource::<Surfaces>()
        .add_message::<RequestRedraw>()
        .insert_resource(house::askersund())
        .add_plugins((
            press::plugin,
            gesture::plugin,
            camera::plugin,
            flight::plugin,
            scene::plugin,
            site::plugin,
            sky::plugin,
        ));
        app
    }

    fn app_on_land(test: &str) -> (App, PathBuf) {
        let folder = env::temp_dir().join(format!("house-3d-{test}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let contents = ron::to_string(&survey()).unwrap();
        files::replace_file(&folder.join(SURVEY_FILE), &contents).unwrap();

        let mut app = app_without_land();
        open(&mut app, Some(folder.clone()));
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        (app, folder)
    }

    #[test]
    fn grass_catches_the_mouse_and_the_boundary_is_drawn_only_while_the_land_is_shown() {
        let (mut app, folder) = app_on_land("mouse");
        fs::remove_dir_all(&folder).unwrap();
        let world = app.world_mut();
        let mut lands = world.query_filtered::<Entity, With<LandRoot>>();
        let land = lands.single(world).unwrap();
        let mut boundaries = world.query_filtered::<&RenderLayers, With<Boundary>>();
        let lawn =
            world.resource::<HousePlace>().pad.level - world.resource::<HousePlace>().floor();
        let above_house = Ray3d::new(Vec3::Y * 10.0, Dir3::NEG_Y);
        let id = RayId::new(Entity::PLACEHOLDER, PointerId::Mouse);
        world.resource_mut::<RayMap>().map.insert(id, above_house);

        for (visibility, inherited, layer, hit_count) in [
            (
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
                LAWN_LAYER,
                1,
            ),
            (
                Visibility::Hidden,
                InheritedVisibility::HIDDEN,
                RenderLayers::none(),
                0,
            ),
            (
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
                LAWN_LAYER,
                1,
            ),
        ] {
            let world = app.world_mut();
            world.entity_mut(land).insert((visibility, inherited));
            world.resource_mut::<Messages<PointerHits>>().clear();
            app.update();
            assert_eq!(*boundaries.single(app.world()).unwrap(), layer);
            let hits: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<PointerHits>>()
                .drain()
                .collect();
            assert_eq!(hits.len(), hit_count);
            for (entity, hit) in hits.iter().flat_map(|hit| &hit.picks) {
                assert_eq!(*entity, land);
                assert!((hit.depth - 10.0 + lawn).abs() < 0.01, "{hit:?}");
            }
        }
    }

    #[test]
    fn moving_the_house_regrades_and_saves_while_the_land_stays_still_on_screen() {
        let (mut app, folder) = app_on_land("move");
        let mut lands = app
            .world_mut()
            .query_filtered::<&Transform, With<LandRoot>>();
        let mut cameras = app.world_mut().query_filtered::<&Transform, With<Orbit>>();
        let mut lawns = app.world_mut().query_filtered::<(), With<scene::Lawn>>();
        let mut camera_on_land = |world: &World| {
            let land = lands.single(world).unwrap().to_isometry();
            land.inverse() * cameras.single(world).unwrap().translation
        };
        let before = camera_on_land(app.world());
        let soil = app.world().resource::<Ground>().soil;
        assert_eq!(lawns.iter(app.world()).count(), 0);
        assert!(soil.dig > 1.0 && soil.fill > 1.0, "{soil:?}");
        assert!(!folder.join("site.ron").exists());

        let mut site = app.world_mut().resource_mut::<Site>();
        site.position = Vec2::new(5.0, -3.0);
        site.turn(30.0);
        app.update();
        let after = camera_on_land(app.world());
        let place = app.world().resource::<HousePlace>();
        let ground = app.world().resource::<Ground>();
        let is_saved = folder.join("site.ron").exists();
        fs::remove_dir_all(&folder).unwrap();
        assert!(after.abs_diff_eq(before, 1e-3), "{before} {after}");
        let under_house = ground.graded.height(Vec2::new(5.0, -3.0));
        assert!((under_house - place.pad.level).abs() < 1e-3);
        assert!(is_saved);
    }

    const SCREEN: Vec2 = Vec2::new(1280.0, 720.0);

    // why: without a renderer nothing else tells the camera the size of its picture
    fn give_camera_a_screen(world: &mut World) {
        let mut cameras = world.query::<(&mut Camera, &Projection)>();
        let (mut camera, projection) = cameras.single_mut(world).unwrap();
        let mut projection = projection.clone();
        projection.update(SCREEN.x, SCREEN.y);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: SCREEN.as_uvec2(),
            scale_factor: 1.0,
        });
    }

    fn window(world: &mut World) -> Entity {
        let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
        windows.single(world).unwrap()
    }

    fn point_at(world: &mut World, position: Vec2) {
        let window = window(world);
        world.write_message(WindowEvent::from(CursorMoved {
            window,
            position,
            delta: None,
        }));
    }

    fn use_left_button(world: &mut World, state: ButtonState) {
        let window = window(world);
        world.write_message(WindowEvent::from(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window,
        }));
    }

    #[test]
    fn a_dragged_house_keeps_the_grabbed_point_under_the_cursor_on_a_slope() {
        const MOST_PIXELS_APART: f32 = 0.5;
        const OUTSIDE_WINDOW: Vec2 = Vec2::new(-700.0, 30.0);
        let (mut app, folder) = app_on_land("drag");
        let world = app.world_mut();
        give_camera_a_screen(world);
        world.insert_resource(ClickMode::MoveHouse);

        let grabbed_at = SCREEN / 2.0 + Vec2::new(30.0, 20.0);
        let window = window(world);
        point_at(world, grabbed_at);
        use_left_button(world, ButtonState::Pressed);
        app.update();
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<(&Camera, &Transform), With<Orbit>>();
        let camera = cameras.single(world).unwrap();
        let place = world.resource::<HousePlace>();
        let ground = &world.resource::<Ground>().natural;
        let point = place.point_under(grabbed_at, camera, ground).unwrap();
        // why: the house stands still in the world, so the grabbed point of it does too
        let grabbed = place.to_house() * ground.on_surface(point, 0.0);
        let start = place.clone();

        for (step, lines) in [
            (Vec2::new(-40.0, 15.0), 0.0),
            (Vec2::new(-90.0, 30.0), 0.0),
            (Vec2::new(-90.0, 30.0), 2.0),
            (Vec2::new(110.0, -55.0), -1.0),
            (Vec2::new(110.0, -55.0), 12.0),
            (OUTSIDE_WINDOW, 1.0),
        ] {
            let cursor = grabbed_at + step;
            point_at(app.world_mut(), cursor);
            app.world_mut().write_message(MouseWheel {
                unit: MouseScrollUnit::Line,
                x: 0.0,
                y: lines,
                window,
                phase: TouchPhase::Moved,
            });
            app.update();
            let (camera, transform) = cameras.single(app.world()).unwrap();
            let shown = camera
                .world_to_viewport(&(*transform).into(), grabbed)
                .unwrap();
            assert!(
                shown.distance(cursor) < MOST_PIXELS_APART,
                "{shown} {cursor}"
            );
            let place = app.world().resource::<HousePlace>();
            let climbed = (place.floor() - start.floor()).abs();
            assert!(climbed > 0.1, "{climbed}");
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_whole_drag_is_undone_at_once_and_a_press_without_a_drag_is_no_edit() {
        let (mut app, folder) = app_on_land("undo-drag");
        app.insert_resource(HouseFile("house.ron".into()))
            .add_plugins(history::plugin);
        give_camera_a_screen(app.world_mut());
        press(&mut app, KeyCode::KeyG);
        let start = app.world().resource::<Site>().clone();

        let way = Vec2::new(-40.0, 15.0);
        for (steps, is_edit) in [(0_u8, false), (3, true)] {
            point_at(app.world_mut(), SCREEN / 2.0);
            use_left_button(app.world_mut(), ButtonState::Pressed);
            app.update();
            for step in 1..=steps {
                point_at(app.world_mut(), SCREEN / 2.0 + way * f32::from(step));
                app.update();
                app.world_mut().trigger(Undo);
                assert_ne!(*app.world().resource::<Site>(), start);
                assert!(app.world().resource::<History>().is_empty());
            }
            use_left_button(app.world_mut(), ButtonState::Released);
            app.update();
            assert_eq!(!app.world().resource::<History>().is_empty(), is_edit);
        }

        app.world_mut().trigger(Undo);
        app.update();
        let site = app.world().resource::<Site>().clone();
        let is_empty = app.world().resource::<History>().is_empty();
        let saved = Site::read(&folder.join("site.ron")).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(site, start);
        assert_eq!(saved, start);
        assert!(is_empty);
    }

    #[test]
    fn keys_turn_and_raise_the_house_only_with_the_tool_that_moves_it() {
        let (mut app, folder) = app_on_land("keys");
        for (tool, is_moving) in [
            (None, false),
            (Some(KeyCode::KeyD), false),
            (Some(KeyCode::KeyF), false),
            (Some(KeyCode::KeyG), true),
        ] {
            if let Some(tool) = tool {
                press(&mut app, tool);
            }
            for key in [
                KeyCode::KeyQ,
                KeyCode::KeyR,
                KeyCode::ArrowUp,
                KeyCode::ArrowDown,
            ] {
                let before = app.world().resource::<Site>().clone();
                press(&mut app, key);
                let has_changed = *app.world().resource::<Site>() != before;
                assert_eq!(has_changed, is_moving, "{tool:?} {key:?}");
            }
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn connections_follow_the_house_and_leave_with_the_land() {
        let (mut app, folder) = app_on_land("connections");
        app.add_plugins(utilities::plugin);
        let street = "Street(operator: \"A\", price_per_cubic_meter: 2, at: Some((-20, 0)))";
        let sewer = street.replace("at:", "main_depth: 2, at:");
        let text = format!("(water: {street}, sewage: {sewer})");
        files::replace_file(&folder.join("utilities.ron"), &text).unwrap();
        app.insert_resource(LandFolder(Some(folder.clone())));
        app.update();
        let plan = |app: &App| format!("{:?}", app.world().resource::<Connections>());
        let before = plan(&app);
        assert!(before.contains("route"), "{before}");
        app.world_mut().resource_mut::<Site>().position = Vec2::new(5.0, -3.0);
        app.update();
        assert_ne!(plan(&app), before);
        app.insert_resource(LandFolder(None));
        app.update();
        assert!(!app.world().contains_resource::<Connections>());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_land_opened_again_lies_where_it_lay_before() {
        let (mut app, folder) = app_on_land("again");
        let mut lands = app
            .world_mut()
            .query_filtered::<&Transform, With<LandRoot>>();
        let before = *lands.single(app.world()).unwrap();
        assert_ne!(before, Transform::default());
        app.insert_resource(LandFolder(None));
        app.update();
        app.insert_resource(LandFolder(Some(folder.clone())));
        app.update();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(*lands.single(app.world()).unwrap(), before);
    }

    #[test]
    fn a_site_change_that_leaves_the_house_in_place_does_not_touch_the_land() {
        let (mut app, folder) = app_on_land("same-place");
        let mut lands = app
            .world_mut()
            .query_filtered::<Ref<Transform>, With<LandRoot>>();
        let mut changes = |world: &World| {
            (
                world.resource_ref::<HousePlace>().last_changed(),
                world.resource_ref::<Ground>().last_changed(),
                lands.single(world).unwrap().last_changed(),
            )
        };
        let before = changes(app.world());
        let mut site = app.world_mut().resource_mut::<Site>();
        site.gone_trees.push(Vec2::ZERO);
        app.update();
        let after = changes(app.world());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn a_tool_is_left_with_escape_and_with_the_plan() {
        let (mut app, folder) = app_on_land("tools");
        fs::remove_dir_all(&folder).unwrap();
        press(&mut app, KeyCode::KeyG);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::MoveHouse);
        press(&mut app, KeyCode::Escape);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::Look);

        press(&mut app, KeyCode::KeyF);
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::EditTrees);
        app.insert_resource(View::Plan);
        app.update();
        assert_eq!(*app.world().resource::<ClickMode>(), ClickMode::Look);
    }

    fn press(app: &mut App, key_code: KeyCode) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
        }
    }

    #[test]
    fn leaving_a_land_takes_everything_of_it_away_and_entering_it_again_brings_it_back() {
        let (mut app, folder) = app_on_land("switch");
        let mut lands = app.world_mut().query_filtered::<(), With<LandRoot>>();
        let mut lawns = app.world_mut().query_filtered::<(), With<scene::Lawn>>();
        let mut suns = app
            .world_mut()
            .query_filtered::<(), With<DirectionalLight>>();
        for (chosen, land_count) in [(None, 0), (Some(folder.clone()), 1), (None, 0)] {
            app.insert_resource(LandFolder(chosen));
            app.update();
            let world = app.world();
            assert_eq!(lands.iter(world).count(), land_count);
            assert_eq!(lawns.iter(world).count(), 1 - land_count);
            assert_eq!(suns.iter(world).count(), 1);
            let is_loaded = land_count == 1;
            assert_eq!(world.contains_resource::<Land>(), is_loaded);
            assert_eq!(world.contains_resource::<Ground>(), is_loaded);
            assert_eq!(world.contains_resource::<Site>(), is_loaded);
            assert_eq!(world.contains_resource::<site::SiteFile>(), is_loaded);
            assert_eq!(world.contains_resource::<HousePlace>(), is_loaded);
        }
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_sun_lights_the_same_layers_however_a_land_was_left() {
        let (mut app, folder) = app_on_land("sun");
        let mut suns = app
            .world_mut()
            .query_filtered::<Option<&RenderLayers>, With<DirectionalLight>>();
        let mut lit_after = |folder: Option<PathBuf>, view: View| {
            app.insert_resource(LandFolder(folder))
                .insert_resource(view);
            app.update();
            suns.single(app.world())
                .unwrap()
                .cloned()
                .unwrap_or_default()
        };
        let on_land = lit_after(Some(folder.clone()), View::Orbit);
        let without_land = lit_after(None, View::Orbit);
        assert_ne!(on_land, without_land);

        lit_after(Some(folder.clone()), View::Orbit);
        lit_after(Some(folder.clone()), View::Plan);
        lit_after(None, View::Plan);
        assert_eq!(lit_after(None, View::Orbit), without_land);
        assert_eq!(lit_after(Some(folder.clone()), View::Orbit), on_land);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn house_without_a_land_stands_on_the_flat_lawn() {
        let mut app = app_without_land();
        app.add_plugins((
            tree::plugin,
            tree_look::plugin,
            road::plugin,
            neighbor::plugin,
            edit::plugin,
            toolbar::plugin,
            tool_options::plugin,
        ));
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.update();
        app.update();
        let mut lawns = app.world_mut().query_filtered::<(), With<scene::Lawn>>();
        assert_eq!(lawns.iter(app.world()).count(), 1);
    }

    #[test]
    fn every_land_opens() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("lands");
        let mut lands = 0;
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path().join(SURVEY_FILE);
            if !path.exists() {
                continue;
            }
            let (land, ground) =
                read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let area = ground.natural.area();
            let corners = land.parcel.sides().map(|(corner, _)| corner);
            let trees = land.survey.trees.iter().map(|tree| tree.at);
            for point in corners.chain(trees) {
                assert!(area.contains(point), "{}: {point}", path.display());
            }
            for building in &land.survey.buildings {
                if let Err(error) = Outline::try_from(building.outline.clone()) {
                    panic!("{}: {error}", path.display());
                }
            }
            lands += 1;
        }
        assert!(lands > 0);
    }
}
