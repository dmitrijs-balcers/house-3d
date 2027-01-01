use crate::{house::paintable::Paintable, surfaces::surface::Surface};
use std::ops::Range;

// why: writing the whole house anew would lose the comments and layout of a file edited by hand
pub(crate) fn repainted(part: Paintable, house_text: &str, surface: Surface) -> Option<String> {
    let code = without_strings_and_comments(house_text);
    let house = 0..code.len();
    let surface = format!("{surface:?}");
    let (list, number, field) = match part {
        Paintable::Wall(number) => ("walls", number, "surface"),
        Paintable::Lining(number) => ("walls", number, "lining_surface"),
        Paintable::Floor(number) => ("rooms", number, "floor"),
        Paintable::Slab(number) => ("slabs", number, "surface"),
        Paintable::Installation(_) | Paintable::Fixture(_) => return None,
        Paintable::Finish(finish) => {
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
    use crate::house::paintable::Finish;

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
            let changed = repainted(part, HOUSE, Surface::Deck).unwrap();
            assert_eq!(changed, HOUSE.replace(old, new), "{part:?}");
        }
    }

    #[test]
    fn repainting_an_existing_finish_keeps_the_others() {
        let house = "(finishes: (roof: Wood, trim: Wood), walls: [])";
        assert_eq!(
            repainted(Paintable::Finish(Finish::Trim), house, Surface::Deck).unwrap(),
            "(finishes: (roof: Wood, trim: Deck), walls: [])"
        );
    }

    #[test]
    fn missing_part_cannot_be_repainted() {
        assert_eq!(repainted(Paintable::Wall(2), HOUSE, Surface::Deck), None);
    }
}
