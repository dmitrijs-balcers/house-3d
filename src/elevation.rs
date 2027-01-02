mod front;
mod measures;
mod runs;

use crate::{
    drawing::{self, Drawing, Pen, Shade, Sheet},
    geometry::{outline, placement::at_level, polygon::area_around},
    house::{
        House, HouseRoot, LoadHouse,
        opening::{Opening, Side},
        paintable::{Installation, Paintable},
        roof::Roof,
    },
    inspect::{
        reveal::{Reveal, Revealed},
        selection::{self, DESELECT_KEY, Selection},
    },
    installations::{
        circuit::{Point, Stage},
        electrics,
        electrics_plan::symbol_at,
        isolation::{self, PinnedRun},
        overlays::Overlays,
        plumbing,
    },
    panel::{Page, PanelBody, PanelSystems},
    ui::{popover, widget},
    view::camera::{CameraSystems, View},
};
use bevy::{input::common_conditions::input_just_pressed, prelude::*, ui_widgets::Activate};
use front::Front;
use measures::Marked;

const BUTTON_NAME: &str = "Front view";
const BUTTON_MARGIN_PIXELS: f32 = 8.0;
const WALL_LEVEL_METERS: f32 = 0.0;
const OPENING_LEVEL_METERS: f32 = 0.01;
const DEVICE_LEVEL_METERS: f32 = 0.02;
const RUN_LEVEL_METERS: f32 = 0.03;
const GUIDE_LEVEL_METERS: f32 = 0.04;
const NUMBER_LEVEL_METERS: f32 = 0.05;

// why: lies on the floor plane around its origin with the top of the wall to the north, as a plan does
fn drawing_of(
    front: &Front,
    house: &House,
    selection: Selection,
    is_drawn: impl Fn(Installation) -> bool,
) -> Drawing {
    let mut drawing = Drawing::default();
    draw_wall(&mut drawing, front, &house.roofs);
    let mut marked = Vec::new();
    let mut runs: Vec<(Vec2, Vec2)> = electrics::drawn_routes(&selection, &is_drawn, house)
        .iter()
        .flat_map(|(_, route)| {
            route
                .cables()
                .flat_map(|cable| front.lines(cable))
                .collect::<Vec<_>>()
        })
        .collect();
    if let Some(electrics) = &house.electrics {
        let (place, size) = (electrics.board_place(), electrics.board_face());
        marked.extend(draw_cabinet(&mut drawing, front, place, size));
        let now = electrics.points_in(Stage::Now);
        // why: devices of later show only with the cables, as in the other views
        let later = is_drawn(Installation::Electrics).then(|| electrics.points_in(Stage::Later));
        for point in now.chain(later.into_iter().flatten()) {
            marked.extend(draw_device(&mut drawing, front, point));
        }
    }
    if let Some(plumbing) = &house.plumbing {
        let (place, size) = (plumbing.cabinet_back(), plumbing.cabinet_face());
        marked.extend(draw_cabinet(&mut drawing, front, place, size));
        let pipes = plumbing::drawn_pipes(selection, is_drawn(Installation::Plumbing), plumbing);
        for pipe in pipes.into_iter().flat_map(|(_, pipes)| pipes) {
            runs.extend(front.lines(&pipe.path));
            marked.extend(pipe.measured_end.and_then(|end| {
                let seen = front.pipe_end(end)?;
                let place = front.point(seen.from_left, seen.height);
                let radius = Vec2::splat(pipe.size.dot_radius_meters());
                let symbol = Rect::from_center_half_size(place, radius);
                Some(Marked { seen, symbol })
            }));
        }
    }
    measures::draw(&mut drawing, front, &marked, runs.into_iter());
    drawing
}

// why: with all that a key may switch on, so that the wall keeps its place on the screen
pub(crate) fn area_of(house: &House, wall: usize, side: Side) -> Option<Rect> {
    let front = Front::of(house, wall, side)?;
    drawing_of(&front, house, Selection(None), |_| true).area()
}

fn draw_wall(drawing: &mut Drawing, front: &Front, roofs: &[Roof]) {
    // why: lines and pipes would not stand out from the dark walls of the plan
    drawing.shape(Shade::Floor, WALL_LEVEL_METERS, &front.outline());
    for opening in front.wall().check_openings(roofs).fitting {
        let hole = opening.hole();
        let shape = front.shape(&hole.outline());
        drawing.shape(Shade::Paper, OPENING_LEVEL_METERS, &shape);
        if let Opening::Window { columns, .. } = opening {
            for line in hole.column_lines(columns) {
                let [bottom, top] = line.map(|end| front.point_on_wall(end));
                drawing.line(Pen::Edge, OPENING_LEVEL_METERS, bottom, top);
            }
        }
    }
    for x in front.faces_of_others() {
        let (bottom, top) = (front.point(x, 0.0), front.point(x, front.top_at(x)));
        drawing.line(Pen::Edge, OPENING_LEVEL_METERS, bottom, top);
    }
}

fn draw_cabinet(
    drawing: &mut Drawing,
    front: &Front,
    back: Transform,
    size: Vec2,
) -> Option<Marked> {
    let seen = front.device(back.translation, *back.local_z())?;
    let symbol = Rect::from_center_size(front.point(seen.from_left, seen.height), size);
    let face = outline::rectangle(symbol.min, symbol.max);
    drawing.shape(Shade::Paper, DEVICE_LEVEL_METERS, &face);
    Some(Marked { seen, symbol })
}

fn draw_device(drawing: &mut Drawing, front: &Front, point: &Point) -> Option<Marked> {
    let seen = front.device(point.place, point.facing)?;
    let place = front.point(seen.from_left, seen.height);
    let lines = symbol_at(point, place, Vec2::NEG_Y);
    let symbol = area_around(lines.iter().flat_map(|(from, to)| [*from, *to]))?;
    for (from, to) in lines {
        drawing.line(Pen::Edge, DEVICE_LEVEL_METERS, from, to);
    }
    Some(Marked { seen, symbol })
}

// why: the root moves the house to the origin, where the drawing lies already
fn paper(house: &House, root: Entity, level: f32) -> impl Bundle {
    (
        Revealed,
        Transform::from_translation(at_level(house.center(), level)),
        Visibility::default(),
        ChildOf(root),
    )
}

// why: an outer wall is clicked on a known side, but both sides of an inner wall are the same part
fn side_to_show(part: Paintable, house: &House, viewer: Vec3) -> Option<(usize, Side)> {
    match part {
        Paintable::Wall(number) => {
            let wall = house.walls.get(number)?;
            let side = if wall.lining.is_some() {
                wall.outer_side()
            } else {
                wall.side_facing(viewer)
            };
            Some((number, side))
        }
        Paintable::Lining(number) => Some((number, house.walls.get(number)?.lining?)),
        Paintable::Floor(_)
        | Paintable::Slab(_)
        | Paintable::Finish(_)
        | Paintable::Installation(_)
        | Paintable::Fixture(_) => None,
    }
}

#[derive(Component)]
struct FrontViewButton;

pub fn plugin(app: &mut App) {
    app.add_plugins(runs::plugin)
        .add_observer(open)
        .add_systems(
            Update,
            (
                leave_missing_wall
                    .run_if(resource_exists_and_changed::<House>)
                    .after(LoadHouse),
                leave_with_key
                    .run_if(input_just_pressed(DESELECT_KEY))
                    // why: one press closes only one thing, and the view is the last of them
                    .run_if(not(popover::is_any_open))
                    .run_if(resource_equals(Selection(None)))
                    .run_if(resource_equals(PinnedRun::default()))
                    .before(popover::close_on_outside_click)
                    .before(isolation::release_with_key)
                    .before(selection::deselect),
            )
                // why: after it, one frame would show the house with the camera of the drawing
                .before(CameraSystems::Control),
        )
        .add_systems(
            PostUpdate,
            (
                draw.in_set(Reveal),
                show_button
                    // why: right below the header, where a page with tabs would have them
                    .in_set(PanelSystems::Tabs)
                    .run_if(resource_exists::<House>),
            ),
        );
}

fn draw(
    selection: Res<Selection>,
    overlays: Res<Overlays>,
    view: Res<View>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) -> Result {
    let View::Wall { wall, side } = *view else {
        return Ok(());
    };
    let is_drawn = |installation| overlays.draw(installation, *view);
    let Some(front) = Front::of(&house, wall, side) else {
        return Ok(());
    };
    let paper = commands.spawn(paper(&house, *root, WALL_LEVEL_METERS)).id();
    drawing::spawn(
        drawing_of(&front, &house, *selection, is_drawn),
        Sheet::Wall,
        paper,
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut gizmos,
    )
}

fn leave_missing_wall(house: Res<House>, mut view: ResMut<View>) {
    if let View::Wall { wall, .. } = *view
        && house.walls.get(wall).is_none()
    {
        *view = View::Orbit;
    }
}

fn leave_with_key(mut view: ResMut<View>) {
    if let View::Wall { .. } = *view {
        *view = View::Orbit;
    }
}

fn show_button(page: Res<Page>, mut body: PanelBody) {
    if let Page::Part(Paintable::Wall(_) | Paintable::Lining(_)) = *page {
        body.fill(|panel| {
            let row = Node {
                margin: UiRect::top(px(BUTTON_MARGIN_PIXELS)),
                flex_shrink: 0.0,
                ..default()
            };
            panel.spawn((
                row,
                children![(FrontViewButton, widget::small_button(BUTTON_NAME))],
            ));
        });
    }
}

fn open(
    activated: On<Activate>,
    buttons: Query<(), With<FrontViewButton>>,
    selection: Res<Selection>,
    house: Option<Res<House>>,
    camera: Single<&Transform, With<Camera3d>>,
    mut view: ResMut<View>,
) {
    if !buttons.contains(activated.entity) {
        return;
    }
    let Some((part, house)) = selection.0.zip(house) else {
        return;
    };
    let viewer = camera.translation + at_level(house.center(), 0.0);
    if let Some((wall, side)) = side_to_show(part, &house, viewer) {
        view.set_if_neq(View::Wall { wall, side });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        drawing::{Lettering, millimeters, touch},
        house,
        inspect::selection::ClickMode,
        installations::isolation::{RunId, RunRow, Serves, dimmable},
        ui::popover::{Anchor, Popover},
        view::{camera, flight::Flight, gesture::Gesture, orbit::Orbit, press::Press},
    };
    use bevy::{
        camera::visibility::RenderLayers,
        input::{
            ButtonState, InputPlugin,
            keyboard::{Key, KeyboardInput, NativeKey},
        },
        picking::{
            backend::PointerHits,
            hover::{HoverMap, Hovered},
        },
        window::RequestRedraw,
    };

    const FRONT: View = View::Wall {
        wall: 0,
        side: Side::Left,
    };
    const RUN: RunId = RunId::Circuit(1);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            InputPlugin,
            camera::plugin,
            isolation::plugin,
            popover::plugin,
            plugin,
        ))
        .add_message::<RequestRedraw>()
        .add_message::<PointerHits>()
        .add_message::<Gesture>()
        .init_resource::<Press>()
        .init_resource::<Flight>()
        .init_resource::<ClickMode>()
        .init_resource::<HoverMap>()
        .init_resource::<Overlays>()
        .init_resource::<Selection>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<GizmoAsset>>()
        .insert_resource(Page::Closed)
        .insert_resource(house::askersund());
        selection::deselect_with_key(&mut app);
        app.update();
        app
    }

    fn show(app: &mut App, view: View) {
        app.insert_resource(view);
        app.update();
    }

    fn view(app: &App) -> View {
        *app.world().resource::<View>()
    }

    fn orbit(app: &mut App) -> Mut<'_, Orbit> {
        let world = app.world_mut();
        world.query::<&mut Orbit>().single_mut(world).unwrap()
    }

    fn press_escape(app: &mut App) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code: DESELECT_KEY,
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
    fn a_wall_with_a_lining_shows_the_side_that_was_clicked() {
        let house = house::askersund();
        let (mut lined, mut unlined) = (0, 0);
        for (number, wall) in house.walls.iter().enumerate() {
            let front = |part, viewer| side_to_show(part, &house, viewer).map(|(_, side)| side);
            let middle = wall.transform() * (Vec3::X * wall.length() / 2.0);
            let beside = |side: Side| middle + wall.transform().local_z() * side.sign() * 3.0;
            for viewer in [Side::Left, Side::Right] {
                let of_wall = front(Paintable::Wall(number), beside(viewer));
                let of_lining = front(Paintable::Lining(number), beside(viewer));
                assert_eq!(of_lining, wall.lining, "wall {number}");
                if let Some(lining) = wall.lining {
                    assert_eq!(of_wall, Some(lining.opposite()), "wall {number}");
                    lined += 1;
                } else {
                    assert_eq!(of_wall, Some(viewer), "wall {number}");
                    unlined += 1;
                }
            }
        }
        assert!(lined > 0 && unlined > 0);
        for part in [
            Paintable::Wall(house.walls.len()),
            Paintable::Lining(house.walls.len()),
            Paintable::Floor(0),
        ] {
            assert_eq!(side_to_show(part, &house, Vec3::ZERO), None);
        }
    }

    fn texts(house: &House, wall: usize, side: Side) -> Vec<Lettering> {
        let front = Front::of(house, wall, side).unwrap();
        let drawing = drawing_of(&front, house, Selection(None), |_| true);
        drawing.texts().cloned().collect()
    }

    #[test]
    fn every_wall_has_a_drawing_as_wide_as_the_wall_and_as_high_as_its_gable() {
        for house in house::all() {
            let mut has_gable = false;
            for (number, wall) in house.walls.iter().enumerate() {
                for side in [Side::Left, Side::Right] {
                    let size = Front::of(&house, number, side).unwrap().size();
                    assert!((size.x - wall.length()).abs() < 1e-3);
                    assert!(size.y > wall.height() - 1e-3 && size.y < house.top());
                    has_gable |= size.y > wall.height() + 1.0;
                    let area = area_of(&house, number, side).unwrap();
                    let face = Rect::from_center_size(Vec2::ZERO, size - 0.01);
                    assert_eq!(area.union(face), area, "wall {number}");
                }
            }
            assert!(has_gable);
            assert_eq!(area_of(&house, house.walls.len(), Side::Left), None);
        }
    }

    #[test]
    fn a_switch_has_the_height_and_distance_of_the_house_file_on_its_own_side_only() {
        // why: in houses/askersund.ron, the switch at (7.865, 7.25) on the wall from (7.9355, 2.983) to (7.9355, 11.54)
        const WALL: usize = 17;
        let house = house::askersund();
        let has = |side, text: &str| {
            let texts = texts(&house, WALL, side);
            texts.iter().any(|lettering| lettering.text == text)
        };
        for text in ["1 050", "4 267"] {
            assert!(has(Side::Right, text), "{text}");
            assert!(!has(Side::Left, text), "{text}");
        }
    }

    #[test]
    fn no_number_covers_another_and_each_marked_place_has_a_height() {
        for house in house::all() {
            let electrics = house.electrics.as_ref().unwrap();
            let pipes = house.plumbing.as_ref().unwrap().shown_pipes();
            for number in 0..house.walls.len() {
                for side in [Side::Left, Side::Right] {
                    let case = format!("{} wall {number} {side:?}", house.name);
                    let front = Front::of(&house, number, side).unwrap();
                    let texts = texts(&house, number, side);
                    let areas: Vec<Rect> = texts.iter().filter_map(Lettering::area).collect();
                    for (place, area) in areas.iter().enumerate() {
                        for other in areas.iter().skip(place + 1) {
                            assert!(!touch(*area, *other), "{case}: {texts:?}");
                        }
                    }
                    let points = [Stage::Now, Stage::Later].map(|stage| electrics.points_in(stage));
                    let devices = (points.into_iter().flatten())
                        .filter_map(|point| front.device(point.place, point.facing));
                    let ends = (pipes.iter()).filter_map(|pipe| front.pipe_end(pipe.measured_end?));
                    for seen in devices.chain(ends) {
                        let height = millimeters(seen.height);
                        let has_height = texts.iter().any(|text| text.text == height);
                        assert!(has_height, "{case}: {height} {texts:?}");
                        let place = front.point(seen.from_left, seen.height);
                        let is_near = |text: &Lettering| {
                            // why: close devices of one height share a number, which may stand beside the last of them
                            let reach = Vec2::new(1.5, 0.7);
                            let area = text.area().unwrap();
                            let area = Rect::from_center_half_size(
                                area.center(),
                                area.half_size() + reach,
                            );
                            text.text == height && area.contains(place)
                        };
                        assert!(texts.iter().any(is_near), "{case}: {height} at {place}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_way_out_of_a_wall_gives_the_camera_back() {
        let ways: [fn(&mut App); 4] = [
            |app| show(app, View::Orbit),
            press_escape,
            |app| {
                show(app, View::Plan);
                show(app, View::Orbit);
            },
            |app| {
                show(
                    app,
                    View::Wall {
                        wall: 1,
                        side: Side::Right,
                    },
                );
                show(app, View::Orbit);
            },
        ];
        for (number, leave) in ways.into_iter().enumerate() {
            for carried in [Vec3::X, Vec3::X * 40.0] {
                let mut app = app();
                orbit(&mut app).carry(Isometry3d::from_translation(carried));
                let before = *orbit(&mut app);
                show(&mut app, FRONT);
                orbit(&mut app).carry(Isometry3d::from_xyz(3.0, 1.0, 2.0));
                app.update();
                assert_ne!(*orbit(&mut app), before);
                leave(&mut app);
                assert_eq!(view(&app), View::Orbit, "way {number}");
                assert_eq!(*orbit(&mut app), before, "way {number}");
            }
        }
    }

    #[test]
    fn a_wall_that_is_gone_after_a_reload_returns_to_the_house_in_the_same_update() {
        let last = house::askersund().walls.len() - 1;
        for (wall, is_left) in [(last, true), (0, false)] {
            let mut app = app();
            let before = *orbit(&mut app);
            let front = View::Wall {
                wall,
                side: Side::Left,
            };
            show(&mut app, front);
            orbit(&mut app).carry(Isometry3d::from_xyz(3.0, 1.0, 2.0));
            let mut smaller = house::askersund();
            smaller.walls.pop();
            app.insert_resource(smaller);
            app.update();
            assert_eq!(view(&app), if is_left { View::Orbit } else { front });
            assert_eq!(*orbit(&mut app) == before, is_left);
        }
    }

    #[test]
    fn each_escape_closes_one_thing_and_the_wall_last() {
        let mut app = app();
        let world = app.world_mut();
        let anchor = world.spawn(Anchor).id();
        let menu = world
            .spawn((Popover, Node::default(), ChildOf(anchor)))
            .id();
        world.spawn(dimmable(Serves::Runs(vec![RUN]), RenderLayers::default()));
        let row = world.spawn((RunRow(RUN), Hovered(false))).id();
        show(&mut app, FRONT);
        app.insert_resource(Selection(Some(Paintable::Wall(0))));
        app.world_mut().trigger(Activate { entity: row });
        app.update();

        let state = |app: &App| {
            let world = app.world();
            [
                world.get::<Node>(menu).unwrap().display != Display::None,
                world.resource::<Selection>().0.is_some(),
                *world.resource::<PinnedRun>() != PinnedRun::default(),
                view(app) == FRONT,
            ]
        };
        assert_eq!(state(&app), [true; 4]);
        for expected in [
            [false, true, true, true],
            [false, false, true, true],
            [false, false, false, true],
            [false; 4],
        ] {
            press_escape(&mut app);
            assert_eq!(state(&app), expected);
        }
    }

    #[test]
    fn a_drawing_appears_with_its_wall_and_lies_at_the_origin() {
        let mut app = app();
        let center = app.world().resource::<House>().center();
        let place = Transform::from_translation(at_level(-center, 0.0));
        app.world_mut()
            .spawn((HouseRoot, place, Visibility::default()));
        show(&mut app, FRONT);
        let world = app.world_mut();
        let mut papers = world.query_filtered::<(&Transform, &Children), With<Revealed>>();
        let (paper, pieces) = papers.single(world).unwrap();
        assert!((place * *paper).translation.length() < 1e-5);
        assert!(!pieces.is_empty());
    }
}
