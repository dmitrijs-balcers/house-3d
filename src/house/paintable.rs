use crate::{
    house::{House, layer::MaterialLayer},
    surfaces::surface::Surface,
};
use bevy::prelude::*;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Paintable {
    Wall(usize),
    Lining(usize),
    Floor(usize),
    Slab(usize),
    Finish(Finish),
    Installation(Installation),
}

// why: outlining every seam would cover the texture being chosen
#[derive(Component, Default)]
pub(crate) struct WithoutEdges;

// why: these can be selected, but have no surface to choose and no layers
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Installation {
    HeatPump,
    Ventilation,
    Electrics,
    Appliance(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Finish {
    Roof,
    FlatRoof,
    Trim,
    Posts,
    Frames,
    Entrance,
    Doors,
}

impl Finish {
    pub(crate) fn field(self) -> &'static str {
        match self {
            Self::Roof => "roof",
            Self::FlatRoof => "flat_roof",
            Self::Trim => "trim",
            Self::Posts => "posts",
            Self::Frames => "frames",
            Self::Entrance => "entrance",
            Self::Doors => "doors",
        }
    }
}

// why: these lists hold only what https://modern-house.lv/en/privatmajas/askersund specifies or pictures
const OUTER_WALLS: &[Surface] = &[Surface::Timber, Surface::StandingSeam];
const INNER_WALLS: &[Surface] = &[Surface::Plaster, Surface::BathroomTiles];
const ROOFS: &[Surface] = &[Surface::RoofTiles, Surface::StandingSeam];
const FLAT_ROOFS: &[Surface] = &[Surface::RoofingFelt];
const DARK_PARTS: &[Surface] = &[Surface::Anthracite];
const INNER_DOORS: &[Surface] = &[Surface::Wood, Surface::Anthracite];
const NO_ALTERNATIVES: &[Surface] = &[];

pub(crate) struct Description<'a> {
    pub(crate) name: &'a str,
    pub(crate) extent: &'static str,
}

impl Paintable {
    pub(crate) fn surface(self, house: &House) -> Option<Surface> {
        let finishes = house.finishes;
        match self {
            Self::Wall(number) => house.walls.get(number).map(|wall| wall.surface),
            Self::Lining(number) => house.walls.get(number).map(|wall| wall.lining_surface),
            Self::Floor(number) => house.rooms.get(number).map(|room| room.floor),
            Self::Slab(number) => house.slabs.get(number).map(|slab| slab.surface),
            Self::Finish(Finish::Roof) => Some(finishes.roof),
            Self::Finish(Finish::FlatRoof) => Some(finishes.flat_roof),
            Self::Finish(Finish::Trim) => Some(finishes.trim),
            Self::Finish(Finish::Posts) => Some(finishes.posts),
            Self::Finish(Finish::Frames) => Some(finishes.frames),
            Self::Finish(Finish::Entrance) => Some(finishes.entrance),
            Self::Finish(Finish::Doors) => Some(finishes.doors),
            Self::Installation(_) => None,
        }
    }

    // why: from outside to inside, and from top to bottom
    pub(crate) fn layers(self, house: &House) -> &[MaterialLayer] {
        match self {
            Self::Wall(number) | Self::Lining(number) => house
                .walls
                .get(number)
                .map_or(&[], |wall| wall.layers.as_slice()),
            Self::Slab(number) => house
                .slabs
                .get(number)
                .map_or(&[], |slab| slab.layers.as_slice()),
            Self::Finish(Finish::Roof | Finish::Trim) => house.gable_layers(),
            Self::Finish(Finish::FlatRoof) => &house.flat_layers,
            Self::Finish(_) | Self::Floor(_) | Self::Installation(_) => &[],
        }
    }

    pub(crate) fn choices(self, house: &House) -> Vec<Surface> {
        let suitable = match self {
            Self::Wall(number) => match house.walls.get(number) {
                // why: porch walls stand outdoors but have no lining
                Some(wall) if wall.lining.is_none() && INNER_WALLS.contains(&wall.surface) => {
                    INNER_WALLS
                }
                _ => OUTER_WALLS,
            },
            Self::Lining(_) => INNER_WALLS,
            Self::Floor(_) | Self::Slab(_) | Self::Installation(_) => NO_ALTERNATIVES,
            Self::Finish(Finish::Roof) => ROOFS,
            Self::Finish(Finish::FlatRoof) => FLAT_ROOFS,
            Self::Finish(Finish::Trim | Finish::Posts | Finish::Frames | Finish::Entrance) => {
                DARK_PARTS
            }
            Self::Finish(Finish::Doors) => INNER_DOORS,
        };
        // why: a house file may use any surface, and the list must show the one in use
        let unusual = self
            .surface(house)
            .filter(|current| !suitable.contains(current));
        suitable.iter().copied().chain(unusual).collect()
    }

    pub(crate) fn describe(self, house: &House) -> Option<Description<'_>> {
        let (name, extent) = match self {
            Self::Wall(number) => {
                let wall = house.walls.get(number)?;
                let extent = match wall.lining {
                    Some(_) => "Outer side",
                    None => "Both sides",
                };
                (wall.name(), extent)
            }
            Self::Lining(number) => (house.walls.get(number)?.name(), "Inner side"),
            Self::Floor(number) => (house.rooms.get(number)?.name.as_str(), "Floor"),
            Self::Slab(number) => (house.slabs.get(number)?.name.as_str(), "This part"),
            Self::Finish(Finish::Roof) => ("Roof", "All gable roofs"),
            Self::Finish(Finish::FlatRoof) => ("Flat roof", "All flat roofs"),
            Self::Finish(Finish::Trim) => ("Trim", "All gable roof edges"),
            Self::Finish(Finish::Posts) => ("Posts", "All posts"),
            Self::Finish(Finish::Frames) => ("Window frames", "All windows"),
            Self::Finish(Finish::Entrance) => ("Front door", "All front doors"),
            Self::Finish(Finish::Doors) => ("Doors", "All inside doors"),
            Self::Installation(_) => return None,
        };
        Some(Description { name, extent })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn walls_offer_the_finishes_of_their_side_of_the_house() {
        let house = house::askersund();
        for (number, wall) in house.walls.iter().enumerate() {
            let is_indoors = wall.lining.is_none() && wall.surface == Surface::Plaster;
            let choices = Paintable::Wall(number).choices(&house);
            assert_eq!(
                choices.contains(&Surface::BathroomTiles),
                is_indoors,
                "wall {number}"
            );
            assert_eq!(
                choices.contains(&Surface::Timber),
                !is_indoors,
                "wall {number}"
            );
        }
    }
}
