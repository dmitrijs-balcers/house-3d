use crate::{house::House, layer::MaterialLayer, surface::Surface};
use bevy::prelude::*;
use std::ops::Range;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Paintable {
    Wall(usize),
    Lining(usize),
    Floor(usize),
    Slab(usize),
    Finish(Finish),
    Installation(Installation),
}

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
    fn field(self) -> &'static str {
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

    // why: writing the whole house anew would lose the comments and layout of a file edited by hand
    pub(crate) fn repainted(self, house_text: &str, surface: Surface) -> Option<String> {
        let code = without_strings_and_comments(house_text);
        let house = 0..code.len();
        let surface = format!("{surface:?}");
        let (list, number, field) = match self {
            Self::Wall(number) => ("walls", number, "surface"),
            Self::Lining(number) => ("walls", number, "lining_surface"),
            Self::Floor(number) => ("rooms", number, "floor"),
            Self::Slab(number) => ("slabs", number, "surface"),
            Self::Installation(_) => return None,
            Self::Finish(finish) => {
                let field = finish.field();
                return if let Some(finishes) = value_of(&code, house.clone(), "finishes") {
                    with_field(house_text, &code, finishes, field, &surface)
                } else {
                    let finishes = format!("Finishes({field}: {surface})");
                    with_field(house_text, &code, house, "finishes", &finishes)
                };
            }
        };
        let list = value_of(&code, house, list)?;
        let item = items(&code, list).into_iter().nth(number)?;
        with_field(house_text, &code, item, field, &surface)
    }
}

fn with_field(
    text: &str,
    code: &str,
    parent: Range<usize>,
    field: &str,
    value: &str,
) -> Option<String> {
    let mut changed = text.to_owned();
    if let Some(old_value) = value_of(code, parent.clone(), field) {
        changed.replace_range(old_value, value);
    } else {
        let end = items(code, parent).last()?.end;
        changed.insert_str(end, &format!(", {field}: {value}"));
    }
    Some(changed)
}

fn value_of(code: &str, parent: Range<usize>, field: &str) -> Option<Range<usize>> {
    items(code, parent).into_iter().find_map(|item| {
        let (name, _) = code.get(item.clone())?.split_once(':')?;
        let value = item.start + name.len() + 1..item.end;
        (name.trim() == field).then(|| trimmed(code, value))
    })
}

fn items(code: &str, parent: Range<usize>) -> Vec<Range<usize>> {
    let mut items = Vec::new();
    let mut depth = 0;
    let mut item_start = parent.start;
    let inside = code.get(parent.clone()).unwrap_or_default();
    for (offset, character) in inside.char_indices() {
        let at = parent.start + offset;
        match character {
            '(' | '[' | '{' => {
                depth += 1;
                if depth == 1 {
                    item_start = at + 1;
                }
            }
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    items.push(item_start..at);
                    break;
                }
            }
            ',' if depth == 1 => {
                items.push(item_start..at);
                item_start = at + 1;
            }
            _ => {}
        }
    }
    items
        .into_iter()
        .map(|item| trimmed(code, item))
        .filter(|item| !item.is_empty())
        .collect()
}

fn trimmed(code: &str, range: Range<usize>) -> Range<usize> {
    let content = code.get(range.clone()).unwrap_or_default();
    let start = range.start + content.len() - content.trim_start().len();
    start..start + content.trim().len()
}

// why: brackets and commas in names and comments must not count, while every byte keeps its place
fn without_strings_and_comments(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let (length, filler) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), Some(" "))
        } else if next == '"' {
            (string_length(rest), Some("_"))
        } else {
            (next.len_utf8(), None)
        };
        let (skipped, remaining) = rest.split_at(length);
        match filler {
            Some(filler) => code.push_str(&filler.repeat(length)),
            None => code.push_str(skipped),
        }
        rest = remaining;
    }
    code
}

fn string_length(text: &str) -> usize {
    let mut is_escaped = false;
    for (at, character) in text.char_indices().skip(1) {
        match character {
            '"' if !is_escaped => return at + 1,
            '\\' => is_escaped = !is_escaped,
            _ => is_escaped = false,
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    const HOUSE: &str = r#"House(
    name: "Ö \"(,", // why: walls: [ (
    materials: { "walls": Material(name: "a, (b", fill: Wood(0.13)) },
    wall_types: { "walls": WallType(surface: Wood, layers: [Layer(material: "walls", thickness: 0.1)]) },
    walls: [
        Wall(start: (0, 0), end: (1, 0), type: "a, (b", openings: [
            Gap(at: 1, width: 1, height: 2), // why: surface: Wood
        ]),
        // why: Wall(surface: Deck),
        Wall(start: (0, 0), end: (1, 0), surface: Timber, lining: Left),
    ],
    rooms: [
        Room(name: "Hall", outline: [(0, 0), (1, 0), (1, 1)]),
    ],
)"#;

    #[test]
    fn repainting_changes_only_the_surface_of_the_chosen_part() {
        for (part, old, new) in [
            (
                Paintable::Wall(0),
                "        ]),",
                "        ], surface: Deck),",
            ),
            (Paintable::Wall(1), "surface: Timber", "surface: Deck"),
            (
                Paintable::Lining(1),
                "lining: Left",
                "lining: Left, lining_surface: Deck",
            ),
            (
                Paintable::Finish(Finish::Roof),
                "    ],\n)",
                "    ], finishes: Finishes(roof: Deck),\n)",
            ),
        ] {
            assert_eq!(HOUSE.matches(old).count(), 1, "{old}");
            let repainted = part.repainted(HOUSE, Surface::Deck).unwrap();
            assert_eq!(repainted, HOUSE.replace(old, new), "{part:?}");
        }
    }

    #[test]
    fn repainting_an_existing_finish_keeps_the_others() {
        let house = "(finishes: (roof: Wood, trim: Wood), walls: [])";
        assert_eq!(
            Paintable::Finish(Finish::Trim)
                .repainted(house, Surface::Deck)
                .unwrap(),
            "(finishes: (roof: Wood, trim: Deck), walls: [])"
        );
    }

    #[test]
    fn missing_part_cannot_be_repainted() {
        assert_eq!(Paintable::Wall(2).repainted(HOUSE, Surface::Deck), None);
    }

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
