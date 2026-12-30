use crate::{
    Result,
    bytes::{f64_le, slice, u8_at, u16_le, u32_be, u32_le},
};
use bevy::math::DVec2;
use std::collections::HashMap;

const FILE_CODE: u32 = 9994;
const HEADER_BYTES: usize = 100;
const LENGTH_AT: usize = 24;
const RECORD_HEADER_BYTES: usize = 8;
const RING_STARTS_AT: usize = 44;
const POINT_BYTES: usize = 16;
const EMPTY_SHAPE: u32 = 0;
const POLYGON: u32 = 5;
const FIELD_BYTES: usize = 32;
const FIELDS_END: u8 = 13;

pub(crate) type Ring = Vec<DVec2>;

#[derive(Debug)]
pub(crate) struct Feature {
    fields: HashMap<String, String>,
    pub(crate) rings: Vec<Ring>,
}

impl Feature {
    pub(crate) fn field(&self, name: &str) -> &str {
        self.fields.get(name).map_or("", String::as_str)
    }
}

pub(crate) fn bounds(shapes: &[u8]) -> Result<(DVec2, DVec2)> {
    if u32_be(shapes, 0)? != FILE_CODE {
        return Err("this is not a shapefile".into());
    }
    Ok((point(shapes, 36)?, point(shapes, 52)?))
}

pub(crate) fn features(shapes: &[u8], table: &[u8]) -> Result<Vec<Feature>> {
    let rings = polygons(shapes)?;
    let rows = rows(table)?;
    if rings.len() != rows.len() {
        return Err("the shapefile and its table differ in length".into());
    }
    Ok(rings
        .into_iter()
        .zip(rows)
        .map(|(rings, fields)| Feature { fields, rings })
        .collect())
}

fn polygons(shapes: &[u8]) -> Result<Vec<Vec<Ring>>> {
    bounds(shapes)?;
    let length = 2 * usize::try_from(u32_be(shapes, LENGTH_AT)?)?;
    let shapes = slice(shapes, 0, length)?;
    let mut polygons = Vec::new();
    let mut at = HEADER_BYTES;
    while at < shapes.len() {
        let length = 2 * usize::try_from(u32_be(shapes, at + 4)?)?;
        let start = at + RECORD_HEADER_BYTES;
        polygons.push(polygon(slice(shapes, start, length)?)?);
        at = start + length;
    }
    Ok(polygons)
}

fn polygon(record: &[u8]) -> Result<Vec<Ring>> {
    match u32_le(record, 0)? {
        EMPTY_SHAPE => return Ok(Vec::new()),
        POLYGON => {}
        other => return Err(format!("shape type {other} is not a polygon").into()),
    }
    let ring_count = usize::try_from(u32_le(record, 36)?)?;
    let point_count = usize::try_from(u32_le(record, 40)?)?;
    let starts = slice(record, RING_STARTS_AT, 4 * ring_count)?;
    let points = slice(
        record,
        RING_STARTS_AT + starts.len(),
        POINT_BYTES * point_count,
    )?;
    let points = (0..point_count)
        .map(|index| point(points, POINT_BYTES * index))
        .collect::<Result<Vec<_>>>()?;
    let mut starts = (0..ring_count)
        .map(|index| Ok(usize::try_from(u32_le(starts, 4 * index)?)?))
        .collect::<Result<Vec<_>>>()?;
    starts.push(point_count);
    starts
        .iter()
        .zip(starts.iter().skip(1))
        .map(|(&from, &to)| {
            let ring = points.get(from..to).ok_or("a ring has no valid range")?;
            Ok(without_closing_point(ring))
        })
        .collect()
}

fn without_closing_point(ring: &[DVec2]) -> Ring {
    match ring {
        [first, rest @ .., last] if first == last => {
            [*first].into_iter().chain(rest.iter().copied()).collect()
        }
        _ => ring.to_vec(),
    }
}

fn point(data: &[u8], at: usize) -> Result<DVec2> {
    Ok(DVec2::new(f64_le(data, at)?, f64_le(data, at + 8)?))
}

fn rows(table: &[u8]) -> Result<Vec<HashMap<String, String>>> {
    let count = usize::try_from(u32_le(table, 4)?)?;
    let header = usize::from(u16_le(table, 8)?);
    let width = usize::from(u16_le(table, 10)?);
    let mut fields = Vec::new();
    let mut at = FIELD_BYTES;
    while slice(table, at, 1)? != [FIELDS_END] {
        let field = slice(table, at, FIELD_BYTES)?;
        let name = field.split(|&byte| byte == 0).next().unwrap_or_default();
        let length = u8_at(field, 16)?;
        fields.push((text(name), usize::from(length)));
        at += FIELD_BYTES;
    }
    let used: usize = 1 + fields.iter().map(|(_, length)| length).sum::<usize>();
    if used > width {
        return Err("the table's fields do not fit its rows".into());
    }
    let body = slice(table, header, count * width)?;
    body.chunks_exact(width)
        .map(|row| {
            let mut at = 1;
            fields
                .iter()
                .map(|(name, length)| {
                    let value = slice(row, at, *length)?;
                    at += length;
                    Ok((name.clone(), text(value)))
                })
                .collect()
        })
        .collect()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_file() -> Vec<u8> {
        let corners = [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 0.0), (0.0, 0.0)];
        let mut record = [0; 44];
        record[0] = 5;
        record[36] = 1;
        record[40] = 5;
        let mut record = record.to_vec();
        record.extend(0_u32.to_le_bytes());
        for (x, y) in corners {
            record.extend(f64::to_le_bytes(x));
            record.extend(f64::to_le_bytes(y));
        }
        let mut file = vec![0; HEADER_BYTES];
        file[..4].copy_from_slice(&FILE_CODE.to_be_bytes());
        file[52..60].copy_from_slice(&f64::to_le_bytes(2.0));
        file.extend(1_u32.to_be_bytes());
        file.extend(u32::try_from(record.len() / 2).unwrap().to_be_bytes());
        file.extend(record);
        let words = u32::try_from(file.len() / 2).unwrap();
        file[LENGTH_AT..LENGTH_AT + 4].copy_from_slice(&words.to_be_bytes());
        file
    }

    fn table_file() -> Vec<u8> {
        let mut file = vec![0; FIELD_BYTES];
        file[4] = 1;
        file[8] = 65;
        file[10] = 6;
        let mut field = [0; FIELD_BYTES];
        field[..4].copy_from_slice(b"CODE");
        field[16] = 5;
        file.extend(field);
        file.push(FIELDS_END);
        file.extend(b" 804  ");
        file
    }

    #[test]
    fn polygons_get_their_fields_and_lose_the_repeated_corner() {
        let features = features(&square_file(), &table_file()).unwrap();
        assert_eq!(features[0].field("CODE"), "804");
        assert_eq!(features[0].field("OTHER"), "");
        assert_eq!(
            features[0].rings,
            [[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 0.0)].map(DVec2::from)]
        );
        assert_eq!(bounds(&square_file()).unwrap().1, DVec2::new(2.0, 0.0));
    }

    #[test]
    fn damaged_files_are_errors() {
        let (shapes, table) = (square_file(), table_file());
        for length in 0..shapes.len() {
            assert!(polygons(&shapes[..length]).is_err(), "{length} bytes");
        }
        for length in 0..table.len() {
            assert!(rows(&table[..length]).is_err(), "{length} bytes");
        }
        let mut wild = square_file();
        wild[HEADER_BYTES + RECORD_HEADER_BYTES + 44] = 200;
        assert!(polygons(&wild).is_err());
        let mut endless = table_file();
        endless[4..8].fill(255);
        assert!(rows(&endless).is_err());
    }

    #[test]
    fn a_table_without_width_is_an_error() {
        let mut table = table_file();
        table[10] = 0;
        assert!(rows(&table).is_err());
    }
}
