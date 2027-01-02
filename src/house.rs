pub(crate) mod door;
pub(crate) mod fence;
pub(crate) mod fixture;
pub(crate) mod layer;
pub(crate) mod opening;
pub(crate) mod paintable;
pub(crate) mod panel;
pub(crate) mod post;
pub(crate) mod price;
mod repaint;
pub(crate) mod roof;
pub(crate) mod room;
pub(crate) mod slab;
pub(crate) mod wall;
#[cfg(not(target_arch = "wasm32"))]
mod watcher;

use crate::{
    files,
    geometry::polygon::area_around,
    house::{
        fence::Fence,
        fixture::Fixture,
        layer::{Material, MaterialLayer, Part, RoofLayers},
        opening::{DoorKind, Opening},
        paintable::{Finish, Paintable},
        post::Post,
        price::Prices,
        roof::{Roof, RoofEntry},
        room::Room,
        slab::{Slab, SlabEntry, SlabType},
        wall::{Wall, WallEntry, WallType},
    },
    installations::{
        clashes,
        electrics::{Electrics, ElectricsEntry},
        floor_heating::FloorHeating,
        heat_pump::{HeatPump, HeatPumpEntry},
        plumbing::{Plumbing, PlumbingEntry},
        ventilation::{Ventilation, VentilationEntry},
    },
    surfaces::surface::Surface,
    ui::link::Link,
    view::layers::Scenery,
};
use bevy::{prelude::*, window::PrimaryWindow};
use repaint::repainted;
use ron::{error::SpannedResult, extensions::Extensions};
use serde::Deserialize;
use std::{
    collections::HashMap,
    env, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const DEFAULT_HOUSE: &str = "houses/askersund.ron";
const USUAL_GROUND_METERS: f32 = -0.3;

#[derive(Resource, Deserialize, Debug)]
#[serde(try_from = "HouseEntry")]
pub(crate) struct House {
    pub(crate) name: String,
    pub(crate) link: Option<Link>,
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
    pub(crate) ceiling_layers: Vec<MaterialLayer>,
    pub(crate) window_parts: Vec<Part>,
    pub(crate) posts: Vec<Post>,
    pub(crate) fences: Vec<Fence>,
    pub(crate) fixtures: Vec<Fixture>,
    pub(crate) heat_pump: Option<HeatPump>,
    pub(crate) floor_heating: Option<FloorHeating>,
    pub(crate) ventilation: Option<Ventilation>,
    pub(crate) plumbing: Option<Plumbing>,
    pub(crate) electrics: Option<Electrics>,
}

#[derive(Deserialize)]
#[serde(rename = "House", deny_unknown_fields)]
struct HouseEntry {
    name: String,
    link: Option<Link>,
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
    heat_pump: Option<HeatPumpEntry>,
    ventilation: Option<VentilationEntry>,
    plumbing: Option<PlumbingEntry>,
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
    pub(crate) ceiling: Surface,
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
            ceiling: Surface::Plaster,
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
        if !entry.ground.is_finite() {
            return Err("the ground has no height".into());
        }
        entry.fixtures.iter().try_for_each(Fixture::validate)?;
        entry.posts.iter().try_for_each(Post::validate)?;
        entry.fences.iter().try_for_each(Fence::validate)?;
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
            .collect::<Result<Vec<Slab>, _>>()?;
        let heat_pump = entry
            .heat_pump
            .map(|heat_pump| heat_pump.resolve(&slabs))
            .transpose()?;
        let ventilation = entry
            .ventilation
            .map(|ventilation| ventilation.resolve(&entry.rooms))
            .transpose()?;
        let roof_stack = |layers| layer::resolve_stack("a roof", layers, &entry.materials);
        let mut house = Self {
            name: entry.name,
            ground: entry.ground,
            finishes: entry.finishes,
            link: entry.link,
            prices: entry.prices,
            walls,
            slabs,
            rooms: entry.rooms,
            roofs: Vec::new(),
            tile_layers: roof_stack(&entry.roof_layers.gable)?,
            metal_layers: roof_stack(&entry.roof_layers.metal)?,
            flat_layers: roof_stack(&entry.roof_layers.flat)?,
            ceiling_layers: roof_stack(&entry.roof_layers.ceiling)?,
            window_parts: entry.window_parts,
            posts: entry.posts,
            fences: entry.fences,
            fixtures: entry.fixtures,
            heat_pump,
            floor_heating: None,
            ventilation,
            plumbing: None,
            electrics,
        };
        house.roofs = entry
            .roofs
            .into_iter()
            .map(|roof| {
                roof.resolve(
                    house.gable_layers(),
                    &house.flat_layers,
                    &house.ceiling_layers,
                )
            })
            .collect::<Result<_, _>>()?;
        house.plumbing = entry
            .plumbing
            .map(|plumbing| plumbing.resolve(&house))
            .transpose()?;
        // why: its loops keep clear of the water and sewage pipes
        house.floor_heating =
            (house.heat_pump.as_ref()).and_then(|heat_pump| FloorHeating::of(&house, heat_pump));
        clashes::check(&house)?;
        Ok(house)
    }
}

impl House {
    pub(crate) fn bounds(&self) -> Option<Rect> {
        area_around(self.walls.iter().flat_map(Wall::footprint))
    }

    pub(crate) fn top(&self) -> f32 {
        let walls = self.walls.iter().map(Wall::height);
        let roofs = self.roofs.iter().map(Roof::top);
        walls.chain(roofs).fold(0.0, f32::max)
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

    pub(crate) fn center(&self) -> Vec2 {
        self.bounds().map_or(Vec2::ZERO, |bounds| bounds.center())
    }
}

#[derive(Component)]
#[require(Scenery)]
pub(crate) struct HouseRoot;

// why: a view of one wall must end before the camera moves if the new house has no such wall
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct LoadHouse;

#[derive(Resource, PartialEq)]
pub(crate) struct HouseFile(pub(crate) PathBuf);

impl HouseFile {
    pub(crate) fn surface(&self, part: Paintable) -> io::Result<Option<Surface>> {
        Ok(part.surface(&read(&self.0)?))
    }

    pub(crate) fn repaint(&self, part: Paintable, surface: Surface) -> io::Result<()> {
        let repainted = repainted(part, &files::read(&self.0)?, surface)
            .ok_or_else(|| io::Error::other("the part was not found"))?;
        let house = parse(&repainted).map_err(io::Error::other)?;
        // why: a file written in an unexpected way must stay as it is
        if part.surface(&house) != Some(surface) {
            return Err(io::Error::other("the surface was not found"));
        }
        files::replace_file(&self.0, &repainted)
    }
}

#[derive(Resource, Default)]
struct UnreadChange(Arc<AtomicBool>);

pub fn plugin(app: &mut App) {
    let path = env::args_os()
        .nth(1)
        .map_or_else(|| DEFAULT_HOUSE.into(), PathBuf::from);
    app.add_plugins((
        wall::plugin,
        opening::plugin,
        door::plugin,
        slab::plugin,
        room::plugin,
        roof::plugin,
        post::plugin,
        fence::plugin,
        fixture::plugin,
    ))
    .insert_resource(HouseFile(path))
    .init_resource::<UnreadChange>()
    .add_systems(
        Update,
        (
            load.run_if(resource_changed::<HouseFile>.or_eager(file_changed)),
            show.run_if(resource_exists_and_changed::<House>),
        )
            .chain()
            .in_set(LoadHouse),
    );
    // why: in the browser nothing but the app itself can change the file
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(watcher::plugin);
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
    parse(&files::read(path)?).map_err(io::Error::other)
}

#[cfg(test)]
pub(crate) fn askersund() -> House {
    parse(include_str!("../houses/askersund.ron")).unwrap()
}

#[cfg(test)]
pub(crate) fn maja_80() -> House {
    parse(include_str!("../houses/maja_80.ron")).unwrap()
}

#[cfg(test)]
pub(crate) fn askersund_error(from: &str, to: &str) -> String {
    let text = include_str!("../houses/askersund.ron");
    assert!(text.contains(from), "{from}");
    let changed = text.replacen(from, to, 1);
    parse(&changed).unwrap_err().to_string()
}

#[cfg(test)]
pub(crate) fn all() -> [House; 2] {
    [askersund(), maja_80()]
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
        let mut read_files = 0;
        for path in files::list(&folder).unwrap() {
            if path.extension().is_none_or(|extension| extension != "ron") {
                continue;
            }
            let house = read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(!house.walls.is_empty(), "{} has no walls", path.display());
            for wall in &house.walls {
                let rejected = wall.check_openings(&house.roofs).rejected;
                assert!(rejected.is_empty(), "{}: {rejected:?}", path.display());
            }
            read_files += 1;
        }
        assert!(read_files > 0);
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
    fn every_house_links_to_its_maker() {
        for house in all() {
            assert!(house.link.is_some(), "{}", house.name);
        }
    }

    #[test]
    fn maja_80_has_the_advertised_area() {
        let area = maja_80().floor_area();
        assert!((area - 80.0).abs() < 1.0, "{area}");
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
    fn impossible_parts_stop_the_house_from_loading() {
        for (part, problem) in [
            (
                "slabs: [Slab(outline: [(0, 0), (1, 0)], thickness: 1, surface: Deck)]",
                "TooFewPoints",
            ),
            (
                "rooms: [Room(name: \"Hall\", outline: [(0, 0), (1, 1), (1, 0), (0, 1)])]",
                "TouchesItself",
            ),
            (
                "roofs: [Gable(ridge: ((0, 0), (9, 0)), width: 8, eaves: 3, pitch: 95, overhang: 0, thickness: 1)]",
                "PitchOutOfRange",
            ),
            ("fixtures: [Fixture(kind: Bed, at: (NaN, 0))]", "NotFinite"),
            (
                "posts: [Post(at: (0, 0), bottom: 1, top: 0, size: 1)]",
                "post",
            ),
            (
                "fences: [Fence(start: (0, 0), end: (0, 0), height: 1)]",
                "fence",
            ),
            ("ground: inf", "ground"),
        ] {
            let error = parse(&format!("House(name: \"Test\", walls: [], {part})")).unwrap_err();
            assert!(error.to_string().contains(problem), "{error}");
        }
        for size in [
            "end: (0, 0), thickness: 1, height: 3",
            "end: (1, 0), thickness: -1, height: 3",
        ] {
            let error = parse(&format!(
                "House(name: \"Test\", walls: [Wall(start: (0, 0), {size})])"
            ));
            assert!(error.unwrap_err().to_string().contains("no size"), "{size}");
        }
    }

    #[test]
    fn impossible_numbers_of_installations_are_refused() {
        for (from, to, problem) in [
            (
                "indoor: Placement(at: (3.186,",
                "indoor: Placement(at: (NaN,",
                "not a place",
            ),
            ("(2.944, 10.77, 0.0)", "(1e12, 10.77, 0.0)", "not a place"),
            (
                "(3.925, 11.46), rotation: 180",
                "(3.925, 11.46), rotation: NaN",
                "rotation",
            ),
            (
                "line: ColdWater",
                "line: HotWater",
                "two pipes for HotWater",
            ),
            (
                "\"heating_pipe\", thickness",
                "\"rebar\", thickness",
                "heating pipes",
            ),
            ("watts: 9600", "watts: -9600", "impossible numbers"),
            ("peak_share: 0.35", "peak_share: -5", "impossible numbers"),
            (
                "height: 1.45, modules",
                "height: NaN, modules",
                "not a place",
            ),
        ] {
            let error = askersund_error(from, to);
            assert!(error.contains(problem), "{to}: {error}");
        }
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
