use crate::{land::read_ron, ui::link::Link};
use bevy::prelude::*;
use serde::Deserialize;
use std::{io, path::Path};

const FILE_NAME: &str = "offer.ron";

// why: written by hand, so it stays apart from the files that the importer and the app write
#[derive(Resource, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Offer {
    pub(crate) link: Link,
    // why: in euros for the whole parcel
    pub(crate) price: f32,
    pub(crate) updated: String,
    #[serde(default)]
    pub(crate) details: Vec<(String, String)>,
}

pub(crate) fn load(folder: &Path, commands: &mut Commands) {
    let path = folder.join(FILE_NAME);
    match read_ron(&path) {
        Ok(offer) => commands.insert_resource::<Offer>(offer),
        // why: not every land is for sale
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => error!("Cannot open {}: {error}", path.display()),
    }
}
