use crate::{
    files,
    geometry::{
        outline::Outline,
        placement::{on_plan, placed},
    },
    house::{House, wall::Wall},
    inspect::selection::{ClickMode, Selection},
    land::{
        self, Ground, Land, LandFolder, LandSystems,
        grading::{ElevationGrid, Pad},
        parcel::Parcel,
        read_ron,
        survey::Tree,
    },
    ui::{icon::Icon, widget},
    view::{
        camera::{self, View},
        orbit::Orbit,
    },
};
use bevy::{
    camera::visibility::VisibilitySystems, picking::hover::HoverMap, prelude::*, ui::UiSystems,
    window::PrimaryWindow,
};
use ron::ser::PrettyConfig;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

const TURN_LEFT_KEY: KeyCode = KeyCode::KeyQ;
const TURN_RIGHT_KEY: KeyCode = KeyCode::KeyR;
const FLOOR_UP_KEY: KeyCode = KeyCode::ArrowUp;
const FLOOR_DOWN_KEY: KeyCode = KeyCode::ArrowDown;
pub(crate) const TURN_DEGREES: f32 = 5.0;
const FINE_TURN_DEGREES: f32 = 1.0;
pub(crate) const FLOOR_STEP_METERS: f32 = 0.1;
const FILE_NAME: &str = "site.ron";
const CLEARANCE_SPACING_METERS: f32 = 0.25;

pub(crate) struct Tool {
    pub(crate) mode: ClickMode,
    key: KeyCode,
    pub(crate) key_name: &'static str,
    pub(crate) name: &'static str,
    pub(crate) icon: Icon,
    // why: selecting is what a click does without a tool, so it needs no guidance
    pub(crate) hint: Option<&'static str>,
}

pub(crate) const TOOLS: [Tool; 4] = [
    Tool {
        mode: ClickMode::Look,
        key: KeyCode::Escape,
        key_name: "Esc",
        name: "Select",
        icon: Icon::Select,
        hint: None,
    },
    Tool {
        mode: ClickMode::MoveHouse,
        key: KeyCode::KeyG,
        key_name: "G",
        name: "Move house",
        icon: Icon::Move,
        hint: Some("Drag to move the house"),
    },
    Tool {
        mode: ClickMode::ChooseEntry,
        key: KeyCode::KeyD,
        key_name: "D",
        name: "Driveway",
        icon: Icon::Driveway,
        hint: Some("Click near the blue line"),
    },
    Tool {
        mode: ClickMode::EditTrees,
        key: KeyCode::KeyF,
        key_name: "F",
        name: "Trees",
        icon: Icon::Trees,
        hint: Some("Click a tree or empty ground"),
    },
];

// why: the user's decisions stay apart from the survey, so that a new import does not lose them
#[derive(Resource, Serialize, Deserialize, Debug, Default, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Site {
    // why: the middle of the house in meters from the middle of the parcel, x to the east and y to the south
    pub(crate) position: Vec2,
    // why: in degrees clockwise, where 0 puts the top of the plan to the north
    pub(crate) rotation: f32,
    // why: above sea level, and without it the lawn lies at the mean height of the ground
    #[serde(default)]
    pub(crate) floor: Option<f32>,
    #[serde(default)]
    pub(crate) driveway_entry: Option<Vec2>,
    #[serde(default)]
    pub(crate) gone_trees: Vec<Vec2>,
    #[serde(default)]
    pub(crate) added_trees: Vec<Tree>,
}

impl Site {
    fn on_parcel(parcel: &Parcel) -> Self {
        let middle = Some(Vec2::ZERO).filter(|&middle| parcel.contains(middle));
        Self {
            position: middle
                .or_else(|| parcel.roomiest_point())
                .unwrap_or_default(),
            ..default()
        }
    }

    pub(crate) fn turn(&mut self, clockwise_degrees: f32) {
        self.rotation = (self.rotation + clockwise_degrees).rem_euclid(360.0);
    }

    pub(crate) fn raise_floor(&mut self, place: &HousePlace, meters: f32) {
        self.floor = Some(place.floor() + meters);
    }

    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let site: Self = read_ron(path)?;
        let numbers = [site.position.x, site.position.y, site.rotation];
        if numbers.into_iter().chain(site.floor).all(f32::is_finite) {
            Ok(site)
        } else {
            Err(io::Error::other("the place of the house is not finite"))
        }
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        let text =
            ron::ser::to_string_pretty(self, PrettyConfig::default()).map_err(io::Error::other)?;
        files::replace_file(path, &(text + "\n"))
    }
}

#[derive(Resource)]
pub(crate) struct SiteFile {
    path: PathBuf,
    saved: Site,
}

fn load(folder: Res<LandFolder>, land: Option<Res<Land>>, mut commands: Commands) {
    // why: without a SiteFile, nothing of the next land can be saved into the file of this one
    commands.remove_resource::<Site>();
    commands.remove_resource::<SiteFile>();
    commands.remove_resource::<HousePlace>();
    commands.insert_resource(ClickMode::default());
    commands.insert_resource(Drag::default());

    let Some((folder, land)) = folder.0.as_ref().zip(land) else {
        return;
    };
    let path = folder.join(FILE_NAME);
    let site = match Site::read(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            // why: without a SiteFile nothing is saved, so the user can still repair the file
            error!(
                "Cannot open {}, so changes will not be saved: {error}",
                path.display()
            );
            Site::on_parcel(&land.parcel)
        }
        read => {
            let site = read.unwrap_or_else(|_| Site::on_parcel(&land.parcel));
            commands.insert_resource(SiteFile {
                path,
                saved: site.clone(),
            });
            site
        }
    };
    commands.insert_resource(site);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fit {
    Inside,
    Outside,
}

// why: follows the site and the house on every frame of a move, unlike the graded ground
#[derive(Resource, Debug, Clone, PartialEq)]
pub(crate) struct HousePlace {
    // why: from the world, where the house stands fixed, to the land with heights above sea level
    pub(crate) to_land: Isometry3d,
    pub(crate) pad: Pad,
    walls: Vec<Outline>,
}

impl HousePlace {
    pub(super) fn new(site: &Site, house: &House, natural: &ElevationGrid) -> Self {
        let center = house.center();
        let turned = on_plan(site.position, 0.0, site.rotation.to_radians());
        let on_land = |outline: Outline| {
            let points = outline
                .points()
                .iter()
                .map(|&point| placed(&turned, point - center));
            Outline::new(points.collect())
        };
        let walls: Vec<Outline> = house
            .walls
            .iter()
            .map(|wall| Outline::new(Wall::footprint(wall).to_vec()))
            .map(on_land)
            .collect();
        let slabs = house.slabs.iter().map(|slab| &slab.outline);
        let rooms = house.rooms.iter().map(|room| &room.outline);
        let floors = slabs.chain(rooms).cloned().map(on_land);
        let mut pad = Pad {
            outlines: walls.iter().cloned().chain(floors).collect(),
            level: 0.0,
        };
        pad.level = site.floor.map_or_else(
            || {
                pad.mean_height(natural)
                    .unwrap_or_else(|| natural.height(site.position))
            },
            |floor| floor + house.ground,
        );
        let floor = pad.level - house.ground;
        Self {
            to_land: turned
                .with_translation(turned.translation.with_y(floor))
                .to_isometry(),
            pad,
            walls,
        }
    }

    pub(crate) fn floor(&self) -> f32 {
        self.to_land.translation.y
    }

    pub(super) fn walls(&self) -> &[Outline] {
        &self.walls
    }

    pub(crate) fn to_house(&self) -> Isometry3d {
        self.to_land.inverse()
    }

    pub(crate) fn point_under(
        &self,
        cursor: Vec2,
        (camera, transform): (&Camera, &Transform),
        ground: &ElevationGrid,
    ) -> Option<Vec2> {
        let ray = camera
            .viewport_to_world(&(*transform).into(), cursor)
            .ok()?;
        self.ground_hit(ray, ground).map(Vec3::xz)
    }

    pub(crate) fn ground_hit(&self, ray: Ray3d, ground: &ElevationGrid) -> Option<Vec3> {
        ground.first_hit(Ray3d::new(
            self.to_land * ray.origin,
            self.to_land.rotation * ray.direction,
        ))
    }

    pub(crate) fn fit(&self, parcel: &Parcel) -> Fit {
        if clearance(&self.pad.outlines, parcel) >= 0.0 {
            Fit::Inside
        } else {
            Fit::Outside
        }
    }

    // why: building rules measure from the walls, and a negative distance means that they cross the boundary
    pub(crate) fn walls_to_boundary(&self, parcel: &Parcel) -> f32 {
        clearance(&self.walls, parcel)
    }
}

fn clearance(outlines: &[Outline], parcel: &Parcel) -> f32 {
    outlines
        .iter()
        .flat_map(|outline| outline.points_around(CLEARANCE_SPACING_METERS))
        .map(|point| {
            let distance = parcel.distance_to(point);
            if parcel.contains(point) {
                distance
            } else {
                -distance
            }
        })
        .fold(f32::INFINITY, f32::min)
}

#[derive(Resource, Default)]
struct Drag {
    from_cursor_to_house: Option<Vec2>,
}

pub fn plugin(app: &mut App) {
    let is_changed = resource_exists_and_changed::<HousePlace>
        .or_eager(resource_exists_and_changed::<Site>)
        // why: the house can move its pipes without moving itself
        .or_eager(resource_exists_and_changed::<House>)
        .or_eager(resource_changed::<Drag>);
    let is_at_rest = |drag: Res<Drag>| drag.from_cursor_to_house.is_none();
    app.init_resource::<Drag>()
        .configure_sets(
            PostUpdate,
            (
                LandSystems::Place,
                (LandSystems::Grade, LandSystems::Drape)
                    .chain()
                    .run_if(resource_exists::<HousePlace>)
                    .run_if(is_at_rest)
                    .run_if(is_changed),
            )
                .chain()
                .before(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate)
                .before(UiSystems::Prepare),
        )
        .add_systems(
            Update,
            load.run_if(resource_exists_and_changed::<LandFolder>)
                .after(land::load)
                .before(camera::control),
        )
        .add_systems(
            Update,
            (
                leave_mode.run_if(resource_changed::<View>.or_eager(is_part_selected)),
                toggle_mode.run_if(resource_equals(View::Orbit)),
                deselect.run_if(resource_changed::<ClickMode>),
                drag_house,
                (turn_house, raise_house)
                    .run_if(resource_equals(View::Orbit))
                    .run_if(resource_equals(Selection(None))),
            )
                .chain()
                .after(camera::control)
                .run_if(resource_exists::<HousePlace>),
        )
        .add_systems(
            PostUpdate,
            (
                place_house
                    .run_if(resource_exists::<House>.and_then(resource_exists::<Land>))
                    .run_if(
                        resource_exists_and_changed::<House>
                            .or_eager(resource_exists_and_changed::<Site>),
                    )
                    .in_set(LandSystems::Place),
                save.run_if(resource_exists::<SiteFile>)
                    .in_set(LandSystems::Drape),
            ),
        );
}

fn place_house(
    site: Res<Site>,
    house: Res<House>,
    ground: Res<Ground>,
    previous: Option<ResMut<HousePlace>>,
    mut commands: Commands,
) {
    let place = HousePlace::new(&site, &house, &ground.natural);
    if let Some(mut previous) = previous {
        previous.set_if_neq(place);
    } else {
        commands.insert_resource(place);
    }
}

fn save(site: Res<Site>, mut file: ResMut<SiteFile>) {
    if file.saved == *site {
        return;
    }
    match site.write(&file.path) {
        Ok(()) => file.saved = site.clone(),
        Err(error) => error!("Cannot save {}: {error}", file.path.display()),
    }
}

fn is_part_selected(selection: Res<Selection>) -> bool {
    selection.is_changed() && selection.0.is_some()
}

// why: neither the plan view nor the layers of a selected slab show the land
fn leave_mode(mut mode: ResMut<ClickMode>) {
    mode.set_if_neq(ClickMode::Look);
}

fn toggle_mode(keys: Res<ButtonInput<KeyCode>>, mut mode: ResMut<ClickMode>) {
    for tool in TOOLS {
        if keys.just_pressed(tool.key) {
            mode.toggle(tool.mode);
        }
    }
}

// why: the layers of a selected slab hide the land
fn deselect(mode: Res<ClickMode>, mut selection: ResMut<Selection>) {
    if *mode != ClickMode::Look {
        selection.set_if_neq(Selection(None));
    }
}

fn drag_house(
    mode: Res<ClickMode>,
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<HoverMap>,
    interface: Query<(), With<Node>>,
    window: Single<&Window, With<PrimaryWindow>>,
    view: Res<View>,
    camera: Single<(&Camera, &Orbit)>,
    ground: Res<Ground>,
    place: Res<HousePlace>,
    mut site: ResMut<Site>,
    mut drag: ResMut<Drag>,
) {
    if *mode != ClickMode::MoveHouse || !buttons.pressed(MouseButton::Left) {
        if drag.from_cursor_to_house.is_some() {
            drag.from_cursor_to_house = None;
        }
        return;
    }
    let (camera, orbit) = *camera;
    // why: the transform of the camera does not know yet how this frame zooms or turns
    let transform = orbit.transform(*view);
    let Some(under_cursor) = window
        .cursor_position()
        .and_then(|cursor| place.point_under(cursor, (camera, &transform), &ground.natural))
    else {
        return;
    };
    if buttons.just_pressed(MouseButton::Left) {
        if !widget::is_over_card(&hovered, &interface) {
            drag.from_cursor_to_house = Some(site.position - under_cursor);
        }
    } else if let Some(to_house) = drag.from_cursor_to_house {
        let area = ground.natural.area();
        let position = (under_cursor + to_house).clamp(area.min, area.max);
        if position != site.position {
            site.position = position;
        }
    }
}

fn turn_house(keys: Res<ButtonInput<KeyCode>>, mut site: ResMut<Site>) {
    // why: Command + Q quits the app
    if keys.any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight]) {
        return;
    }
    let degrees = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        FINE_TURN_DEGREES
    } else {
        TURN_DEGREES
    };
    if keys.just_pressed(TURN_RIGHT_KEY) {
        site.turn(degrees);
    }
    if keys.just_pressed(TURN_LEFT_KEY) {
        site.turn(-degrees);
    }
}

fn raise_house(keys: Res<ButtonInput<KeyCode>>, place: Res<HousePlace>, mut site: ResMut<Site>) {
    if keys.just_pressed(FLOOR_UP_KEY) {
        site.raise_floor(&place, FLOOR_STEP_METERS);
    }
    if keys.just_pressed(FLOOR_DOWN_KEY) {
        site.raise_floor(&place, -FLOOR_STEP_METERS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::outline::rectangle, house, land::grading::sloping_ground};
    use std::env;

    fn site(position: Vec2, rotation: f32) -> Site {
        Site {
            rotation,
            ..Site::on_parcel(&square(60.0)).at(position)
        }
    }

    impl Site {
        fn at(self, position: Vec2) -> Self {
            Self { position, ..self }
        }
    }

    fn square(side: f32) -> Parcel {
        let half = side / 2.0;
        Parcel::try_from(vec![
            rectangle(Vec2::splat(-half), Vec2::splat(half))
                .points()
                .to_vec(),
        ])
        .unwrap()
    }

    #[test]
    fn places_return_after_going_to_the_land_and_back() {
        let house = house::askersund();
        for rotation in [0.0, 35.0, 270.0] {
            let place = HousePlace::new(
                &site(Vec2::new(12.0, -7.0), rotation),
                &house,
                &sloping_ground(0.1),
            );
            for point in [Vec3::ZERO, Vec3::new(3.0, 1.5, -8.0)] {
                let back = place.to_house() * (place.to_land * point);
                assert!(back.abs_diff_eq(point, 1e-4), "{back}");
            }
        }
    }

    #[test]
    fn a_quarter_turn_clockwise_points_the_top_of_the_plan_to_the_east() {
        let position = Vec2::new(12.0, -7.0);
        let place = HousePlace::new(
            &site(position, 90.0),
            &house::askersund(),
            &sloping_ground(0.0),
        );
        let top_of_plan = place.to_land * Vec3::new(0.0, 0.0, -5.0);
        assert!(top_of_plan.xz().abs_diff_eq(position + Vec2::X * 5.0, 1e-4));
    }

    #[test]
    fn floor_follows_the_ground_until_it_is_chosen() {
        let house = house::askersund();
        let ground = sloping_ground(0.1);
        let mut site = site(Vec2::ZERO, 0.0);
        let low = HousePlace::new(&site, &house, &ground);
        site.position.x = 10.0;
        let high = HousePlace::new(&site, &house, &ground);
        assert!((high.floor() - low.floor() - 1.0).abs() < 0.05);
        assert!((high.pad.level - high.floor() - house.ground).abs() < 1e-4);

        site.raise_floor(&high, FLOOR_STEP_METERS);
        site.position.x = 0.0;
        let chosen = HousePlace::new(&site, &house, &ground);
        assert!((chosen.floor() - high.floor() - FLOOR_STEP_METERS).abs() < 1e-4);
    }

    #[test]
    fn house_fits_only_while_all_of_it_is_on_the_parcel() {
        let house = house::askersund();
        let ground = sloping_ground(0.0);
        let parcel = square(60.0);
        for (x, fit) in [
            (0.0, Fit::Inside),
            (25.0, Fit::Outside),
            (60.0, Fit::Outside),
        ] {
            let place = HousePlace::new(&site(Vec2::new(x, 0.0), 0.0), &house, &ground);
            assert_eq!(place.fit(&parcel), fit, "{x}");
        }
        let walls = |x| {
            HousePlace::new(&site(Vec2::new(x, 0.0), 0.0), &house, &ground)
                .walls_to_boundary(&parcel)
        };
        assert!(walls(0.0) > 0.0);
        assert!((walls(20.0) - walls(21.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn house_starts_on_a_parcel_that_is_bent_around_its_middle() {
        let bent = Parcel::try_from(vec![vec![
            Vec2::new(-20.0, -20.0),
            Vec2::new(20.0, -20.0),
            Vec2::new(20.0, -10.0),
            Vec2::new(-10.0, -10.0),
            Vec2::new(-10.0, 20.0),
            Vec2::new(-20.0, 20.0),
        ]])
        .unwrap();
        assert!(!bent.contains(Vec2::ZERO));
        assert!(bent.contains(Site::on_parcel(&bent).position));
    }

    #[test]
    fn saved_decisions_are_read_back() {
        let path = env::temp_dir().join(format!("house-3d-site-{}.ron", std::process::id()));
        let written = Site {
            floor: Some(5.25),
            driveway_entry: Some(Vec2::new(-20.5, 3.0)),
            gone_trees: vec![Vec2::ONE],
            added_trees: vec![Tree {
                at: Vec2::new(4.0, 5.0),
                height: 12.0,
                crown: 4.0,
                crown_start: 3.0,
            }],
            ..site(Vec2::new(1.5, -2.0), 15.0)
        };
        written.write(&path).unwrap();
        let read = Site::read(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read.unwrap(), written);
    }
}
