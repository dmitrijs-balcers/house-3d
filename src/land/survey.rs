use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub(crate) const LANDS_FOLDER: &str = "lands";
pub(crate) const SURVEY_FILE: &str = "survey.ron";

// why: points are meters from the middle of the parcel, x to the east and y to the south, as on a house plan
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Survey {
    pub(crate) name: String,
    pub(crate) parcel: String,
    // why: easting and northing of the middle in the Latvian grid, which f32 cannot hold precisely
    pub(crate) origin: (f64, f64),
    pub(crate) scan_year: u16,
    pub(crate) sources: Vec<String>,
    // why: the outer border comes first, and any others go around holes or separate pieces of the parcel
    pub(crate) outlines: Vec<Vec<Vec2>>,
    pub(crate) road_edges: Vec<(Vec2, Vec2)>,
    pub(crate) roads: Vec<Road>,
    // why: a survey imported before streams were read has none
    #[serde(default)]
    pub(crate) streams: Vec<Stream>,
    pub(crate) buildings: Vec<Building>,
    pub(crate) trees: Vec<Tree>,
    pub(crate) bushes: Vec<Bush>,
    pub(crate) heights: Heights,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Road {
    pub(crate) name: String,
    pub(crate) width: f32,
    pub(crate) line: Vec<Vec2>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stream {
    pub(crate) width: f32,
    pub(crate) line: Vec<Vec2>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Building {
    pub(crate) outline: Vec<Vec2>,
    pub(crate) height: f32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tree {
    pub(crate) at: Vec2,
    pub(crate) height: f32,
    pub(crate) crown: f32,
    // why: height of the lowest living branches, which tells a bare pine trunk from a spruce green to the ground
    pub(crate) crown_start: f32,
}

// why: single bushes cannot be told apart in the scan, so each entry is one covered square meter
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bush {
    pub(crate) at: Vec2,
    pub(crate) height: f32,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Heights {
    pub(crate) corner: Vec2,
    pub(crate) step: f32,
    pub(crate) columns: usize,
    // why: above sea level, row by row from north to south, and whole numbers keep the file small
    pub(crate) centimeters: Vec<i32>,
}
