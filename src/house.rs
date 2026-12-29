use crate::{
    build_up::Part,
    electrics::{Electrics, ElectricsEntry},
    fence::Fence,
    fixture::Fixture,
    heat_pump::HeatPump,
    layer::{self, Material, MaterialLayer, RoofLayers},
    opening::{DoorKind, Opening},
    paintable::{Finish, Paintable},
    post::Post,
    price::Prices,
    roof::{Roof, RoofEntry},
    room::Room,
    slab::{Slab, SlabEntry, SlabType},
    surface::Surface,
    ventilation::Ventilation,
    wall::{Wall, WallEntry, WallType},
};
use bevy::{
    prelude::*,
    window::PrimaryWindow,
    winit::{EventLoopProxyWrapper, WinitUserEvent},
};
use ron::{error::SpannedResult, extensions::Extensions};
use serde::Deserialize;
use std::{
    collections::HashMap,
    env, fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};

const DEFAULT_HOUSE: &str = "houses/askersund.ron";
const USUAL_GROUND_METERS: f32 = -0.3;
const FILE_CHECK_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Resource, Deserialize, Debug)]
#[serde(try_from = "HouseEntry")]
pub(crate) struct House {
    pub(crate) name: String,
    pub(crate) ground: f32,
    pub(crate) finishes: Finishes,
    pub(crate) prices: Prices,
    pub(crate) walls: Vec<Wall>,
    pub(crate) slabs: Vec<Slab>,
    pub(crate) rooms: Vec<Room>,
    pub(crate) roofs: Vec<Roof>,
    tile_layers: Vec<MaterialLayer>,
    metal_layers: Vec<MaterialLayer>,
    pub(crate) flat_layers: Vec<MaterialLayer>,
    pub(crate) window_parts: Vec<Part>,
    pub(crate) posts: Vec<Post>,
    pub(crate) fences: Vec<Fence>,
    pub(crate) fixtures: Vec<Fixture>,
    pub(crate) heat_pump: Option<HeatPump>,
    pub(crate) ventilation: Option<Ventilation>,
    pub(crate) electrics: Option<Electrics>,
}

#[derive(Deserialize)]
#[serde(rename = "House", deny_unknown_fields)]
struct HouseEntry {
    name: String,
    // why: the height of the lawn, where 0 is the floor
    #[serde(default = "usual_ground")]
    ground: f32,
    #[serde(default)]
    finishes: Finishes,
    #[serde(default)]
    prices: Prices,
    wall_height: Option<f32>,
    #[serde(default)]
    materials: HashMap<String, Material>,
    #[serde(default)]
    wall_types: HashMap<String, WallType>,
    walls: Vec<WallEntry>,
    #[serde(default)]
    slab_types: HashMap<String, SlabType>,
    #[serde(default)]
    slabs: Vec<SlabEntry>,
    #[serde(default)]
    rooms: Vec<Room>,
    #[serde(default)]
    roofs: Vec<RoofEntry>,
    #[serde(default)]
    roof_layers: RoofLayers,
    #[serde(default)]
    window_parts: Vec<Part>,
    #[serde(default)]
    posts: Vec<Post>,
    #[serde(default)]
    fences: Vec<Fence>,
    #[serde(default)]
    fixtures: Vec<Fixture>,
    heat_pump: Option<HeatPump>,
    ventilation: Option<Ventilation>,
    electrics: Option<ElectricsEntry>,
}

fn usual_ground() -> f32 {
    USUAL_GROUND_METERS
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Finishes {
    pub(crate) roof: Surface,
    pub(crate) flat_roof: Surface,
    pub(crate) trim: Surface,
    pub(crate) posts: Surface,
    pub(crate) frames: Surface,
    pub(crate) entrance: Surface,
    pub(crate) doors: Surface,
}

impl Default for Finishes {
    fn default() -> Self {
        Self {
            roof: Surface::RoofTiles,
            flat_roof: Surface::RoofingFelt,
            trim: Surface::Anthracite,
            posts: Surface::Anthracite,
            frames: Surface::Anthracite,
            entrance: Surface::Anthracite,
            doors: Surface::Wood,
        }
    }
}

impl TryFrom<HouseEntry> for House {
    type Error = String;

    fn try_from(entry: HouseEntry) -> Result<Self, String> {
        let metal_price = entry.prices.surface_price(Surface::StandingSeam);
        let walls = entry
            .walls
            .into_iter()
            .map(|wall| {
                wall.resolve(
                    &entry.wall_types,
                    &entry.materials,
                    entry.wall_height,
                    metal_price,
                )
            })
            .collect::<Result<Vec<Wall>, _>>()?;
        let electrics = entry
            .electrics
            .map(|electrics| electrics.resolve(&walls))
            .transpose()?;
        let slabs = entry
            .slabs
            .into_iter()
            .map(|slab| slab.resolve(&entry.slab_types, &entry.materials))
            .collect::<Result<_, _>>()?;
        let roof_stack = |layers| layer::resolve_stack("a roof", layers, &entry.materials);
        let mut house = Self {
            name: entry.name,
            ground: entry.ground,
            finishes: entry.finishes,
            prices: entry.prices,
            walls,
            slabs,
            rooms: entry.rooms,
            roofs: Vec::new(),
            tile_layers: roof_stack(&entry.roof_layers.gable)?,
            metal_layers: roof_stack(&entry.roof_layers.metal)?,
            flat_layers: roof_stack(&entry.roof_layers.flat)?,
            window_parts: entry.window_parts,
            posts: entry.posts,
            fences: entry.fences,
            fixtures: entry.fixtures,
            heat_pump: entry.heat_pump,
            ventilation: entry.ventilation,
            electrics,
        };
        house.roofs = entry
            .roofs
            .into_iter()
            .map(|roof| roof.resolve(house.gable_layers(), &house.flat_layers))
            .collect::<Result<_, _>>()?;
        Ok(house)
    }
}

impl House {
    pub(crate) fn bounds(&self) -> Option<Rect> {
        let corners = || self.walls.iter().flat_map(Wall::footprint);
        corners()
            .reduce(Vec2::min)
            .zip(corners().reduce(Vec2::max))
            .map(|(min, max)| Rect { min, max })
    }

    pub(crate) fn floor_area(&self) -> f32 {
        self.rooms.iter().map(|room| room.outline.area()).sum()
    }

    pub(crate) fn gable_layers(&self) -> &[MaterialLayer] {
        if self.finishes.roof == Surface::StandingSeam && !self.metal_layers.is_empty() {
            &self.metal_layers
        } else {
            &self.tile_layers
        }
    }

    pub(crate) fn openings(&self, finish: Finish) -> Vec<Opening> {
        self.walls
            .iter()
            .flat_map(|wall| wall.check_openings(&self.roofs).fitting)
            .filter(|opening| {
                let own_finish = match opening {
                    Opening::Window { .. } => Finish::Frames,
                    Opening::Door {
                        kind: DoorKind::Entrance,
                        ..
                    } => Finish::Entrance,
                    Opening::Door {
                        kind: DoorKind::Interior,
                        ..
                    } => Finish::Doors,
                    Opening::Gap { .. } => return false,
                };
                own_finish == finish
            })
            .collect()
    }

    fn center(&self) -> Vec2 {
        self.bounds().map_or(Vec2::ZERO, |bounds| bounds.center())
    }
}

#[derive(Component)]
pub(crate) struct HouseRoot;

#[derive(Resource)]
pub(crate) struct HouseFile(PathBuf);

impl HouseFile {
    pub(crate) fn repaint(&self, part: Paintable, surface: Surface) -> io::Result<()> {
        let repainted = part
            .repainted(&fs::read_to_string(&self.0)?, surface)
            .ok_or_else(|| io::Error::other("the part was not found"))?;
        let house = parse(&repainted).map_err(io::Error::other)?;
        // why: a file written in an unexpected way must stay as it is
        if part.surface(&house) != Some(surface) {
            return Err(io::Error::other("the surface was not found"));
        }
        fs::write(&self.0, repainted)
    }
}

#[derive(Resource, Default)]
struct UnreadChange(Arc<AtomicBool>);

pub fn plugin(app: &mut App) {
    let path = env::args_os()
        .nth(1)
        .map_or_else(|| DEFAULT_HOUSE.into(), PathBuf::from);
    app.insert_resource(HouseFile(path))
        .init_resource::<UnreadChange>()
        .add_systems(Startup, (watch_file, load).chain())
        .add_systems(
            Update,
            (
                load.run_if(file_changed),
                show.run_if(resource_exists_and_changed::<House>),
            )
                .chain(),
        );
}

fn watch_file(
    file: Res<HouseFile>,
    change: Res<UnreadChange>,
    event_loop: Res<EventLoopProxyWrapper>,
) -> Result {
    let path = file.0.clone();
    let change = change.0.clone();
    let event_loop = event_loop.clone();
    let mut seen = modified_at(&path);
    thread::Builder::new()
        .name("house file watcher".into())
        .spawn(move || {
            loop {
                thread::sleep(FILE_CHECK_INTERVAL);
                let current = modified_at(&path);
                // why: some editors remove the file for a moment while saving
                if current.is_none() || current == seen {
                    continue;
                }
                seen = current;
                change.store(true, Ordering::Release);
                // why: the app sleeps until input arrives, so it would not notice the change
                if event_loop.send_event(WinitUserEvent::WakeUp).is_err() {
                    break;
                }
            }
        })?;
    Ok(())
}

fn modified_at(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn file_changed(change: Res<UnreadChange>) -> bool {
    change.0.swap(false, Ordering::AcqRel)
}

fn load(mut commands: Commands, file: Res<HouseFile>) {
    match read(&file.0) {
        Ok(house) => commands.insert_resource(house),
        Err(error) => error!("Cannot open {}: {error}", file.0.display()),
    }
}

fn read(path: &Path) -> io::Result<House> {
    parse(&fs::read_to_string(path)?).map_err(io::Error::other)
}

#[cfg(test)]
pub(crate) fn askersund() -> House {
    parse(include_str!("../houses/askersund.ron")).unwrap()
}

pub(crate) fn parse(text: &str) -> SpannedResult<House> {
    ron::Options::default()
        // why: optional values can then be written plainly, without Some(...)
        .with_default_extension(Extensions::IMPLICIT_SOME)
        // why: a roof's fields can then be written directly inside Gable(...) and Flat(...)
        .with_default_extension(Extensions::UNWRAP_VARIANT_NEWTYPES)
        .from_str(text)
}

fn show(
    mut commands: Commands,
    house: Res<House>,
    previous: Query<Entity, With<HouseRoot>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    for root in &previous {
        commands.entity(root).despawn();
    }
    let center = house.center();
    commands.spawn((
        HouseRoot,
        Transform::from_xyz(-center.x, 0.0, -center.y),
        Visibility::default(),
    ));
    window.title = format!("{} - House 3D", house.name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_house_file_loads() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("houses");
        let mut files = 0;
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "ron") {
                continue;
            }
            let house = read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(!house.walls.is_empty(), "{} has no walls", path.display());
            for wall in &house.walls {
                let rejected = wall.check_openings(&house.roofs).rejected;
                assert!(rejected.is_empty(), "{}: {rejected:?}", path.display());
            }
            let slabs = house.slabs.iter().map(|slab| &slab.outline);
            let rooms = house.rooms.iter().map(|room| &room.outline);
            for outline in slabs.chain(rooms) {
                assert_eq!(outline.check(), Ok(()), "{}: {outline:?}", path.display());
            }
            for roof in &house.roofs {
                assert_eq!(roof.check(), Ok(()), "{}: {roof:?}", path.display());
            }
            for fixture in &house.fixtures {
                assert_eq!(fixture.check(), Ok(()), "{}: {fixture:?}", path.display());
            }
            files += 1;
        }
        assert!(files > 0);
    }

    #[test]
    fn askersund_rooms_match_the_printed_areas() {
        let printed_areas = [
            ("Bedroom 1", 10.9),
            ("Bedroom 2", 10.0),
            ("Bedroom 3", 10.0),
            ("Bedroom 4", 10.0),
            ("Bedroom 5", 10.0),
            ("Corridor", 10.4),
            ("Closet", 6.5),
            ("Bathroom 1", 4.8),
            ("Bathroom 2", 4.3),
            // why: 10.7 is printed, but the walls leave less floor than the hall and corridor claim together
            ("Entrance hall", 10.25),
            ("Technical room", 5.6),
            ("Living room and kitchen", 36.0),
        ];
        let house = read(&Path::new(env!("CARGO_MANIFEST_DIR")).join(DEFAULT_HOUSE)).unwrap();
        assert_eq!(house.rooms.len(), printed_areas.len());
        for (room, (name, printed)) in house.rooms.iter().zip(printed_areas) {
            assert_eq!(room.name, name);
            let area = room.outline.area();
            assert!((area - printed).abs() < 0.1, "{name}: {area}");
        }
    }

    #[test]
    fn misspelled_field_is_reported_with_its_line() {
        let error = parse("House(\n  name: \"Test\",\n  wals: [],\n)").unwrap_err();
        assert_eq!(error.span.start.line, 3);
        assert!(error.to_string().contains("wals"));
    }

    #[test]
    fn unknown_wall_type_stops_the_house_from_loading() {
        let error = parse(
            "House(name: \"Test\", wall_height: 3, walls: [
                Wall(start: (0, 0), end: (1, 0), type: \"outer\"),
            ])",
        )
        .unwrap_err();
        assert!(error.to_string().contains("outer"), "{error}");
    }

    #[test]
    fn center_is_the_middle_of_the_outer_wall_faces() {
        let house = parse(
            "House(name: \"L\", walls: [
                Wall(start: (0, 1), end: (10, 1), thickness: 2, height: 3),
                Wall(start: (9, 2), end: (9, 6), thickness: 2, height: 3),
            ])",
        )
        .unwrap();
        assert!(house.center().distance(Vec2::new(5.0, 3.0)) < 1e-5);
    }

    #[test]
    fn house_without_walls_stays_at_the_origin() {
        let house = parse("House(name: \"Empty\", walls: [])").unwrap();
        assert_eq!(house.center(), Vec2::ZERO);
    }
}
