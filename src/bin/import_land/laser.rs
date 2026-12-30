use crate::{
    Result,
    bytes::{f64_le, i32_le, slice, u8_at, u16_le, u32_le},
    fetch,
    geometry::{grid_box, on_survey, overlap},
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

const TILES: &str = "https://s3.storage.pub.lvdc.gov.lv/lgia-opendata/las";
const TILE_METERS: f64 = 1000.0;
const COUNTRY_LOW: DVec2 = DVec2::new(300_000.0, 100_000.0);
const COUNTRY_HIGH: DVec2 = DVec2::new(800_000.0, 500_000.0);
const HEADER_BYTES: usize = 227;
const RECORD_BYTES: usize = 20;
const LAST_KNOWN_FORMAT: u8 = 5;
const CLASS_BITS: u8 = 0b1_1111;
const HEIGHTS_ABOVE_SEA_METERS: std::ops::Range<f32> = -20.0..500.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Ground,
    LowPlant,
    HighPlant,
    Building,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ScanPoint {
    pub(crate) at: Vec2,
    pub(crate) height: f32,
    pub(crate) class: Class,
}

// why: one plot may lie on tiles of different years, and the oldest one is the safe thing to say
pub(crate) struct Scan {
    pub(crate) year: u16,
    pub(crate) points: Vec<ScanPoint>,
}

struct Header {
    year: u16,
    first_point: u64,
    record_bytes: usize,
    count: u32,
    scale: DVec3,
    offset: DVec3,
}

pub(crate) fn scan(origin: DVec2, plot: Rect, area: Rect) -> Result<Scan> {
    let (low, high) = grid_box(origin, area);
    let plot = grid_box(origin, plot);
    let mut year: Option<u16> = None;
    let mut points = Vec::new();
    for corner in tile_corners(low, high) {
        let name = tile_name(corner)?;
        let sheet = name.get(..4).unwrap_or_default();
        let url = format!("{TILES}/{sheet}/{name}.las");
        let file = match fetch::download(&url, &format!("{name}.las")) {
            Err(problem) if fetch::is_missing(problem.as_ref()) => {
                println!(
                    "there is no laser scan of the square {name}, as at the sea or the border, so its ground is a guess and it has no plants"
                );
                continue;
            }
            file => file?,
        };
        let tile_year = read_tile(&file, corner, origin, area, &mut points)
            .map_err(|problem| format!("{}: {problem}", file.display()))?;
        if overlap(plot, (corner, corner + TILE_METERS)) {
            year = Some(year.map_or(tile_year, |year| year.min(tile_year)));
        }
    }
    let year = year.ok_or("there is no laser scan of this parcel")?;
    Ok(Scan { year, points })
}

fn tile_corners(low: DVec2, high: DVec2) -> Vec<DVec2> {
    let mut corners = Vec::new();
    let first = (low / TILE_METERS).floor() * TILE_METERS;
    let mut corner = first;
    while corner.y < high.y {
        corner.x = first.x;
        while corner.x < high.x {
            corners.push(corner);
            corner.x += TILE_METERS;
        }
        corner.y += TILE_METERS;
    }
    corners
}

// why: digits count rows and columns of 100 km, quarters of 50 and 25 km, then rows and columns of 5 and 1 km
fn tile_name(corner: DVec2) -> Result<String> {
    if corner.cmplt(COUNTRY_LOW).any() || corner.cmpge(COUNTRY_HIGH).any() {
        return Err(format!("{corner} is outside the laser scan of Latvia").into());
    }
    let place = corner / TILE_METERS;
    let digit = |size: f64, count: f64| (place / size).floor().rem_euclid(DVec2::splat(count));
    let hundred = (place / 100.0).floor() + DVec2::new(-2.0, 1.0);
    let quarter = |size: f64| {
        let half = digit(size, 2.0);
        2.0 * half.y + half.x + 1.0
    };
    let block = digit(5.0, 5.0) + 1.0;
    let tile = digit(1.0, 5.0) + 1.0;
    Ok(format!(
        "{}{}{}{}-{}{}-{}{}",
        hundred.y,
        hundred.x,
        quarter(50.0),
        quarter(25.0),
        block.y,
        block.x,
        tile.y,
        tile.x
    ))
}

fn read_tile(
    file: &Path,
    corner: DVec2,
    origin: DVec2,
    area: Rect,
    points: &mut Vec<ScanPoint>,
) -> Result<u16> {
    let mut file = File::open(file)?;
    let bytes = file.metadata()?.len();
    let mut start = Vec::new();
    Read::by_ref(&mut file).take(400).read_to_end(&mut start)?;
    let header = header(&start, bytes)?;
    file.seek(SeekFrom::Start(header.first_point))?;
    let mut reader = BufReader::with_capacity(1 << 20, file);
    let mut record = vec![0; header.record_bytes];
    let tile = (corner, corner + TILE_METERS);
    let mut misplaced: u32 = 0;
    for _ in 0..header.count {
        reader.read_exact(&mut record)?;
        let (place, class) = point(&record, &header)?;
        let grid = place.truncate();
        if grid.cmplt(tile.0).any() || grid.cmpgt(tile.1).any() {
            misplaced += 1;
            continue;
        }
        let at = on_survey(origin, grid);
        let height = place.as_vec3().z;
        if let Some(class) = class
            && area.contains(at)
            && HEIGHTS_ABOVE_SEA_METERS.contains(&height)
        {
            points.push(ScanPoint { at, height, class });
        }
    }
    if misplaced > header.count / 2 {
        return Err("the points lie outside the tile, so its name was worked out wrongly".into());
    }
    Ok(header.year)
}

fn header(start: &[u8], file_bytes: u64) -> Result<Header> {
    let start = slice(start, 0, HEADER_BYTES)?;
    if !start.starts_with(b"LASF") {
        return Err("this is not a LAS file".into());
    }
    let format = u8_at(start, 104)?;
    if format > LAST_KNOWN_FORMAT {
        return Err(format!("LAS point format {format} is not supported").into());
    }
    let triple = |at: usize| -> Result<DVec3> {
        Ok(DVec3::new(
            f64_le(start, at)?,
            f64_le(start, at + 8)?,
            f64_le(start, at + 16)?,
        ))
    };
    let header = Header {
        year: u16_le(start, 92)?,
        first_point: u32_le(start, 96)?.into(),
        record_bytes: u16_le(start, 105)?.into(),
        count: u32_le(start, 107)?,
        scale: triple(131)?,
        offset: triple(155)?,
    };
    if header.record_bytes < RECORD_BYTES {
        return Err("LAS point records are too short".into());
    }
    let points = u64::from(header.count) * u64::try_from(header.record_bytes)?;
    if header.first_point + points > file_bytes {
        return Err("the LAS file is cut off".into());
    }
    Ok(header)
}

fn point(record: &[u8], header: &Header) -> Result<(DVec3, Option<Class>)> {
    let raw = DVec3::new(
        i32_le(record, 0)?.into(),
        i32_le(record, 4)?.into(),
        i32_le(record, 8)?.into(),
    );
    let code = u8_at(record, 15)?;
    let class = match code & CLASS_BITS {
        2 | 9 => Some(Class::Ground),
        3 => Some(Class::LowPlant),
        4 | 5 => Some(Class::HighPlant),
        6 => Some(Class::Building),
        _ => None,
    };
    Ok((raw * header.scale + header.offset, class))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_file() -> Vec<u8> {
        let mut file = vec![0; HEADER_BYTES];
        file[..4].copy_from_slice(b"LASF");
        file[92..94].copy_from_slice(&2015_u16.to_le_bytes());
        file[96..100].copy_from_slice(&227_u32.to_le_bytes());
        file[104] = 1;
        file[105..107].copy_from_slice(&28_u16.to_le_bytes());
        file[107..111].copy_from_slice(&1_u32.to_le_bytes());
        for at in [131, 139, 147] {
            file[at..at + 8].copy_from_slice(&0.01_f64.to_le_bytes());
        }
        file[155..163].copy_from_slice(&500_000_f64.to_le_bytes());
        let mut record = [0; 28];
        record[..4].copy_from_slice(&150_i32.to_le_bytes());
        record[4..8].copy_from_slice(&30_000_000_i32.to_le_bytes());
        record[8..12].copy_from_slice(&725_i32.to_le_bytes());
        record[15] = 0b0010_0010;
        file.extend(record);
        file
    }

    fn file_length(file: &[u8]) -> u64 {
        u64::try_from(file.len()).unwrap()
    }

    #[test]
    fn tiles_are_named_by_their_corner() {
        for (east, north, name) in [
            (517.0, 321.0, "4311-54-23"),
            (500.0, 300.0, "4311-11-11"),
            (525.0, 300.0, "4312-11-11"),
            (500.0, 325.0, "4313-11-11"),
            (549.0, 349.0, "4314-55-55"),
            (500.0, 350.0, "4331-11-11"),
            (649.0, 175.0, "2434-15-15"),
            (725.0, 275.0, "3534-11-11"),
        ] {
            let corner = DVec2::new(east, north) * TILE_METERS;
            assert_eq!(tile_name(corner).unwrap(), name);
        }
        assert!(tile_name(DVec2::new(100_000.0, 300_000.0)).is_err());
    }

    #[test]
    fn an_area_may_need_several_tiles() {
        let low = DVec2::new(517_900.0, 321_950.0);
        assert_eq!(tile_corners(low, low + 40.0).len(), 1);
        assert_eq!(tile_corners(low, low + 200.0).len(), 4);
    }

    #[test]
    fn points_are_scaled_and_classified() {
        let file = small_file();
        let header = header(&file, file_length(&file)).unwrap();
        assert_eq!((header.year, header.count), (2015, 1));
        let (place, class) = point(&file[227..], &header).unwrap();
        assert!(place.distance(DVec3::new(500_001.5, 300_000.0, 7.25)) < 1e-6);
        assert_eq!(class, Some(Class::Ground));
    }

    #[test]
    fn damaged_files_are_errors() {
        let file = small_file();
        for length in 0..file.len() {
            assert!(header(&file[..length], file_length(&file[..length])).is_err());
        }
        for (at, value) in [(0, 0), (104, 6), (105, 8), (110, 200)] {
            let mut wrong = file.clone();
            wrong[at] = value;
            assert!(header(&wrong, file_length(&wrong)).is_err());
        }
        assert!(point(&[0; 12], &header(&file, 1000).unwrap()).is_err());
    }
}
