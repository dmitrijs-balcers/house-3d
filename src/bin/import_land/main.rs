mod bytes;
mod cadastre;
mod fetch;
#[path = "../../files/replace.rs"]
mod files;
mod geometry;
mod ground;
mod laser;
mod plants;
#[path = "../../geometry/polygon.rs"]
mod polygon;
#[path = "../../geometry/projection.rs"]
mod projection;
mod raster;
mod roads;
mod shapefile;
mod streams;
mod street_map;
#[path = "../../land/survey.rs"]
mod survey;

use bevy::{math::DVec2, prelude::*};
use cadastre::Municipality;
use geometry::{grid_box, inside_rings, middle, on_survey, shared_edges};
use laser::{Class, ScanPoint};
use plants::Plants;
use polygon::{area_around, contains, grid_points};
use raster::Raster;
use ron::ser::PrettyConfig;
use std::{env, error::Error, fs, path::Path};
use survey::{Building, Bush, Heights, LANDS_FOLDER, Road, SURVEY_FILE, Stream, Survey, Tree};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const USAGE: &str = "usage: cargo run --release --bin import_land -- <cadastral number> <folder name> [planned street that exists]..., e.g. 80440130409 baltezers";
const SURROUNDINGS_METERS: f32 = 100.0;
const SCAN_MARGIN_METERS: f32 = 3.0;
const USUAL_BUILDING_METERS: f32 = 4.0;
const MIN_BUILDING_METERS: f32 = 2.0;
const GAP_SAMPLE_METERS: f32 = 10.0;
const NOTABLE_GAP_SHARE: f32 = 0.05;
const MIN_ROOF_POINTS: usize = 10;

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [parcel, name, built_streets @ ..] = arguments.as_slice() else {
        return Err(USAGE.into());
    };
    if name.is_empty() || !name.bytes().all(is_folder_letter) {
        return Err("the folder name may only have letters, digits, - and _".into());
    }
    let survey = import(parcel, name, built_streets)?;
    let folder = Path::new(LANDS_FOLDER).join(name);
    let style = PrettyConfig::new()
        .depth_limit(2)
        .new_line("\n")
        .indentor("  ");
    let text = ron::ser::to_string_pretty(&survey, style)?;
    fs::create_dir_all(&folder)?;
    files::replace_file(&folder.join(SURVEY_FILE), &(text + "\n"))?;
    println!("{}", summary(&survey));
    Ok(())
}

fn is_folder_letter(letter: u8) -> bool {
    letter.is_ascii_alphanumeric() || letter == b'-' || letter == b'_'
}

fn import(parcel: &str, name: &str, built_streets: &[String]) -> Result<Survey> {
    let municipality = Municipality::with_parcel(parcel)?;
    let rings = municipality.parcel(parcel)?;
    let origin = origin(rings.first().ok_or("the parcel has no corners")?)?;
    let local = |ring: &Vec<DVec2>| -> Vec<Vec2> {
        ring.iter()
            .map(|&corner| on_survey(origin, corner))
            .collect()
    };
    let all_local =
        |rings: &Vec<Vec<DVec2>>| -> Vec<Vec<Vec2>> { rings.iter().map(local).collect() };
    let outlines = all_local(&rings);
    let parcel_box = area_around(outlines.concat()).ok_or("the parcel has no corners")?;
    let area = Rect::from_corners(
        (parcel_box.min - SURROUNDINGS_METERS).floor(),
        (parcel_box.max + SURROUNDINGS_METERS).ceil(),
    );
    let surroundings = municipality.around(parcel, grid_box(origin, area))?;
    let road_parcels: Vec<Vec<Vec2>> = surroundings
        .road_parcels
        .iter()
        .flat_map(all_local)
        .collect();
    let other_parcels: Vec<Vec<Vec<Vec2>>> =
        surroundings.other_parcels.iter().map(all_local).collect();
    let known = outlines
        .iter()
        .chain(&road_parcels)
        .chain(other_parcels.iter().flatten());
    let gap = share_without_parcels(&known.cloned().collect::<Vec<_>>(), area);
    if gap > NOTABLE_GAP_SHARE {
        println!(
            "{:.0} % of the surroundings is in no parcel of this municipality. Houses and roads of a neighboring municipality are missing there",
            gap * 100.0
        );
    }
    let scan = laser::scan(origin, parcel_box, area.inflate(SCAN_MARGIN_METERS))?;
    let ground = ground::ground(&scan.points, area)?;
    let points = above_ground(&scan.points, &ground);
    let ways = street_map::ways(origin, area)?;
    let roads = roads::roads(&ways, built_streets, origin, area)?;
    let streams = streams::streams(&ways, origin, area, &ground);
    let streets = other_parcels
        .iter()
        .filter(|rings| !shared_edges(&outlines, rings).is_empty())
        .filter(|rings| roads::is_street(rings, &roads, area))
        .flatten();
    let road_parcels: Vec<Vec<Vec2>> = road_parcels.iter().chain(streets).cloned().collect();
    let buildings: Vec<Building> = surroundings
        .buildings
        .iter()
        .map(|ring| building(local(ring), &points))
        .collect();
    let Plants { trees, bushes } = plants::plants(&points, area, &buildings, &roads);
    let year = scan.year;
    Ok(Survey {
        name: name.to_owned(),
        parcel: parcel.to_owned(),
        origin: (origin.x, origin.y),
        scan_year: year,
        sources: vec![
            "Parcels and buildings: State Land Service of Latvia, cadastre, CC BY 4.0".to_owned(),
            format!(
                "Ground, trees and bushes: Latvian Geospatial Information Agency (LGIA), laser scan {year}, CC0 1.0"
            ),
            "Roads and streams: OpenStreetMap contributors, ODbL".to_owned(),
        ],
        road_edges: shared_edges(&outlines, &road_parcels)
            .into_iter()
            .map(|(from, to)| (rounded(from), rounded(to)))
            .collect(),
        outlines: outlines
            .into_iter()
            .map(|ring| ring.into_iter().map(rounded).collect())
            .collect(),
        roads: roads.into_iter().map(rounded_road).collect(),
        streams: streams.into_iter().map(rounded_stream).collect(),
        buildings: buildings.into_iter().map(rounded_building).collect(),
        trees: trees.into_iter().map(rounded_tree).collect(),
        bushes: bushes.into_iter().map(rounded_bush).collect(),
        heights: heights(&ground),
    })
}

fn share_without_parcels(rings: &[Vec<Vec2>], area: Rect) -> f32 {
    let (mut empty, mut all) = (0.0, 0.0);
    for point in grid_points(area, GAP_SAMPLE_METERS) {
        all += 1.0;
        empty += if rings.iter().any(|ring| contains(ring, point)) {
            0.0
        } else {
            1.0
        };
    }
    empty / all
}

// why: the sum over corners loses precision with coordinates in the millions, so it starts at one of them
fn origin(ring: &[DVec2]) -> Result<DVec2> {
    let start = ring.first().copied().ok_or("the parcel has no corners")?;
    let near: Vec<Vec2> = ring
        .iter()
        .map(|&corner| (corner - start).as_vec2())
        .collect();
    let middle = middle(&near).ok_or("the parcel has no area")?;
    Ok(((start + middle.as_dvec2()) * 100.0).round() / 100.0)
}

fn above_ground(points: &[ScanPoint], ground: &Raster<f32>) -> Vec<ScanPoint> {
    points
        .iter()
        .map(|point| ScanPoint {
            height: point.height - ground.between(point.at),
            ..*point
        })
        .collect()
}

fn building(outline: Vec<Vec2>, points: &[ScanPoint]) -> Building {
    let bounds = area_around(outline.iter().copied()).unwrap_or_default();
    let mut roof: Vec<f32> = points
        .iter()
        .filter(|point| point.class == Class::Building && bounds.contains(point.at))
        .filter(|point| contains(&outline, point.at))
        .map(|point| point.height)
        .collect();
    roof.sort_by(f32::total_cmp);
    // why: the topmost tenth is left out because chimneys and masts are not the roof
    let height = roof
        .get(roof.len() * 9 / 10)
        .filter(|_| roof.len() >= MIN_ROOF_POINTS)
        .map_or(USUAL_BUILDING_METERS, |top| top.max(MIN_BUILDING_METERS));
    Building { outline, height }
}

fn heights(ground: &Raster<f32>) -> Heights {
    Heights {
        corner: ground.corner,
        step: ground.step,
        columns: ground.columns(),
        centimeters: ground
            .values()
            .iter()
            .map(|height| Vec2::splat(height * 100.0).round().as_ivec2().x)
            .collect(),
    }
}

fn rounded(point: Vec2) -> Vec2 {
    (point * 100.0).round() / 100.0
}

fn rounded_length(length: f32) -> f32 {
    (length * 100.0).round() / 100.0
}

fn rounded_road(road: Road) -> Road {
    Road {
        line: road.line.into_iter().map(rounded).collect(),
        ..road
    }
}

fn rounded_stream(stream: Stream) -> Stream {
    Stream {
        line: stream.line.into_iter().map(rounded).collect(),
        ..stream
    }
}

fn rounded_building(building: Building) -> Building {
    Building {
        outline: building.outline.into_iter().map(rounded).collect(),
        height: rounded_length(building.height),
    }
}

fn rounded_tree(tree: Tree) -> Tree {
    Tree {
        at: rounded(tree.at),
        height: rounded_length(tree.height),
        crown: rounded_length(tree.crown),
        crown_start: rounded_length(tree.crown_start),
    }
}

fn rounded_bush(bush: Bush) -> Bush {
    Bush {
        at: rounded(bush.at),
        height: rounded_length(bush.height),
    }
}

fn summary(survey: &Survey) -> String {
    let trees = survey
        .trees
        .iter()
        .filter(|tree| inside_rings(&survey.outlines, tree.at));
    let bushes = survey
        .bushes
        .iter()
        .filter(|bush| inside_rings(&survey.outlines, bush.at));
    let road = match survey.road_edges.len() {
        0 => "no road parcel touches it".to_owned(),
        count => format!("{count} edges on a road parcel"),
    };
    format!(
        "{LANDS_FOLDER}/{}/{SURVEY_FILE}: {} trees and {} m2 of bushes on the parcel, {road}; {} trees, {} roads, {} streams and {} buildings in all",
        survey.name,
        trees.count(),
        bushes.count(),
        survey.trees.len(),
        survey.roads.len(),
        survey.streams.len(),
        survey.buildings.len()
    )
}
