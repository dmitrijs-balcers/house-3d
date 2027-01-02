use super::{GUIDE_LEVEL_METERS, NUMBER_LEVEL_METERS, front::Front};
use crate::{
    drawing::{Dimension, Drawing, Lettering, Pen, Reading, Shade, millimeters, touch},
    geometry::{outline::rectangle, polygon::pairs},
    house::wall::Seen,
};
use bevy::prelude::*;

const HEIGHT_TEXT_METERS: f32 = 0.15;
const HEIGHT_FROM_DEVICE_METERS: f32 = 0.05;
const FARTHEST_HEIGHT_METERS: f32 = 0.9;
const SHORTEST_LEADER_METERS: f32 = 0.1;
const LEADER_ACROSS_LINE_WORTH_METERS: f32 = 0.1;
// why: a leader that runs through another device or number seems to belong to it
const LEADER_ACROSS_MARK_WORTH_METERS: f32 = 1.0;
const FIRST_ROW_BELOW_FLOOR_METERS: f32 = 0.45;
const ROW_METERS: f32 = 0.36;
const SPACE_BETWEEN_METERS: f32 = 0.1;
const SPACE_AROUND_TEXT_METERS: f32 = 0.04;
const SPACE_IN_LINE_METERS: f32 = 0.025;
// why: a number beside a line is easier to read, even if a leader must show where it belongs
const LINE_WORTH_METERS: f32 = 0.5;
// why: a number interrupts the line behind it, which would hide where a window or the wall ends
const EDGE_WORTH_METERS: f32 = 2.0;
// why: without a leader, a reader takes a number for the device that is nearest to it
const WRONG_DEVICE_WORTH_METERS: f32 = 0.3;
// why: leaves space for the height of a device near the end of the wall
const WALL_HEIGHT_FROM_WALL_METERS: f32 = 1.0;
const SAME_PLACE_METERS: f32 = 0.0015;

struct Distance {
    corner: f32,
    place: f32,
}

// why: several devices above each other have one distance
fn distances(places: &[Seen], corners: &[f32]) -> Vec<Distance> {
    let mut across: Vec<f32> = places.iter().map(|place| place.from_left).collect();
    across.sort_by(f32::total_cmp);
    across.dedup_by(|a, b| (*a - *b).abs() < SAME_PLACE_METERS);
    let mut distances: Vec<Distance> = across
        .into_iter()
        .filter_map(|place| {
            let to = |corner: &f32| (place - corner).abs();
            let corner = *(corners.iter()).min_by(|a, b| to(a).total_cmp(&to(b)))?;
            (to(&corner) > SAME_PLACE_METERS).then_some(Distance { corner, place })
        })
        .collect();
    // why: a short distance then stands above the longer ones from the same corner
    distances.sort_by(|a, b| {
        let meters = |distance: &Distance| (distance.place - distance.corner).abs();
        meters(a).total_cmp(&meters(b))
    });
    distances
}

// why: each goes to the first row where it keeps its space to the others
fn rows(spans: &[(f32, f32)]) -> Vec<usize> {
    let mut taken: Vec<Vec<(f32, f32)>> = Vec::new();
    spans
        .iter()
        .map(|&(from, to)| {
            let is_free = |row: &Vec<(f32, f32)>| {
                row.iter().all(|(other_from, other_to)| {
                    from > other_to + SPACE_BETWEEN_METERS || to < other_from - SPACE_BETWEEN_METERS
                })
            };
            let row = taken.iter().position(is_free).unwrap_or(taken.len());
            match taken.get_mut(row) {
                Some(others) => others.push((from, to)),
                None => taken.push(vec![(from, to)]),
            }
            row
        })
        .collect()
}

fn row_level(floor: f32, row: usize) -> f32 {
    let rows_above = (0..row).map(|_| ROW_METERS).sum::<f32>();
    floor + FIRST_ROW_BELOW_FLOOR_METERS + rows_above
}

// why: a number between two ends that are closer than its letters would run through both guides
fn number_of(line: &Dimension, corner: Vec2) -> Option<(Lettering, Rect)> {
    let text = line.text();
    let area = text.area()?;
    let needed = area.width() + 2.0 * SPACE_AROUND_TEXT_METERS;
    if needed < line.from.distance(line.to) {
        return Some((text, area));
    }
    let outwards = (corner - line.from.midpoint(line.to)).normalize_or_zero();
    let middle = corner + outwards * (SPACE_BETWEEN_METERS + area.width() / 2.0);
    let text = text.moved_to(middle);
    let area = text.area()?;
    Some((text, area))
}

fn across(front: &Front, from: f32, to: f32, level: f32) -> Dimension {
    let [from, to] = [from.min(to), from.max(to)].map(|x| front.point(x, 0.0).with_y(level));
    Dimension {
        from,
        to,
        reading: Reading::Across,
    }
}

pub(super) struct Marked {
    pub(super) seen: Seen,
    pub(super) symbol: Rect,
}

// why: runs are drawn on their own, and here only keep the numbers off them where there is space
pub(super) fn draw(
    drawing: &mut Drawing,
    front: &Front,
    marked: &[Marked],
    runs: impl Iterator<Item = (Vec2, Vec2)>,
) {
    let edges: Vec<Rect> = (drawing.lines())
        .map(|(from, to)| Rect::from_corners(from, to))
        .collect();
    let size = front.size();
    let floor = front.point(0.0, 0.0).y;
    let seen: Vec<Seen> = marked.iter().map(|marked| marked.seen).collect();
    let distances = distances(&seen, &front.corners());
    let spans: Vec<(f32, f32)> = (distances.iter())
        .map(|Distance { corner, place }| {
            let line = across(front, *corner, *place, 0.0);
            let number = number_of(&line, front.point(*corner, 0.0).with_y(0.0));
            number.map_or((line.from.x, line.to.x), |(_, area)| {
                (area.min.x.min(line.from.x), area.max.x.max(line.to.x))
            })
        })
        .collect();
    let rows = rows(&spans);
    let last_row = rows.iter().max().map_or(0, |row| row + 1);

    for (Distance { corner, place }, row) in distances.iter().zip(rows) {
        let level = row_level(floor, row);
        let line = across(front, *corner, *place, level);
        drawing.dimension_line(&line);
        if let Some((text, _)) = number_of(&line, front.point(*corner, 0.0).with_y(level)) {
            drawing.text(Pen::Dimension, text);
        }
        let highest = (seen.iter())
            .filter(|seen| (seen.from_left - place).abs() < SAME_PLACE_METERS)
            .map(|seen| seen.height)
            .fold(0.0, f32::max);
        for (x, top) in [(*place, highest), (*corner, 0.0)] {
            let (from, to) = (front.point(x, top), front.point(x, 0.0).with_y(level));
            drawing.line(Pen::Dimension, GUIDE_LEVEL_METERS, from, to);
        }
    }

    drawing.dimension(&across(front, 0.0, size.x, row_level(floor, last_row)));
    let beside_wall = front.point(-WALL_HEIGHT_FROM_WALL_METERS, 0.0);
    drawing.dimension(&Dimension {
        from: front.point(-WALL_HEIGHT_FROM_WALL_METERS, size.y),
        to: beside_wall,
        reading: Reading::Upwards,
    });
    let lines = (drawing.lines().chain(runs))
        .map(|(from, to)| Rect::from_corners(from, to))
        .collect();
    let numbers = drawing.texts().filter_map(Lettering::area).collect();
    let crowd = Crowd {
        symbols: marked.iter().map(|marked| marked.symbol).collect(),
        edges,
        numbers,
        lines,
    };
    for Height {
        text,
        area,
        links,
        leader,
    } in heights(marked, front, crowd)
    {
        for (from, to) in links {
            drawing.line(Pen::Dimension, GUIDE_LEVEL_METERS, from, to);
        }
        // why: a line that runs on through a number makes it hard to read
        let behind = drawing.shade_at(area.center()).unwrap_or(Shade::Paper);
        let patch = area.inflate(SPACE_IN_LINE_METERS);
        let patch = rectangle(patch.min, patch.max);
        drawing.fill(behind, NUMBER_LEVEL_METERS, &patch);
        drawing.text(Pen::Note, text);
        if let Some((from, to)) = leader {
            drawing.line(Pen::Note, NUMBER_LEVEL_METERS, from, to);
        }
    }
}

struct Height {
    text: Lettering,
    area: Rect,
    links: Vec<(Vec2, Vec2)>,
    leader: Option<(Vec2, Vec2)>,
}

// why: devices too close for a number between them share one, and a wall between them means another room
fn groups_of_one_height<'a>(
    marked: &'a [Marked],
    faces: &[f32],
    widest: f32,
) -> Vec<Vec<&'a Marked>> {
    let mut sorted: Vec<&Marked> = marked.iter().collect();
    sorted.sort_by(|a, b| {
        let by_height = millimeters(a.seen.height).cmp(&millimeters(b.seen.height));
        by_height.then(a.seen.from_left.total_cmp(&b.seen.from_left))
    });
    let mut groups: Vec<Vec<&Marked>> = Vec::new();
    for next in sorted {
        let group = groups.last_mut().filter(|group| {
            group.last().is_some_and(|last| {
                let between = last.seen.from_left..next.seen.from_left;
                millimeters(last.seen.height) == millimeters(next.seen.height)
                    && next.symbol.min.x - last.symbol.max.x < widest
                    && !faces.iter().any(|face| between.contains(face))
            })
        });
        match group {
            Some(group) => group.push(next),
            None => groups.push(vec![next]),
        }
    }
    groups
}

fn heights(marked: &[Marked], front: &Front, mut crowd: Crowd) -> Vec<Height> {
    let widest = Lettering::level(millimeters(1.0), HEIGHT_TEXT_METERS, Vec2::ZERO)
        .area()
        .map_or(0.0, |area| area.width() + 2.0 * HEIGHT_FROM_DEVICE_METERS);
    let mut heights = Vec::new();
    for group in groups_of_one_height(marked, &front.faces_of_others(), widest) {
        let Some(first) = group.first() else {
            continue;
        };
        let links: Vec<(Vec2, Vec2)> = pairs(&group)
            .map(|(left, right)| {
                let ends = [left.symbol.max.x, right.symbol.min.x];
                let level = front.point(0.0, first.seen.height).y;
                ends.map(|x| Vec2::new(x, level)).into()
            })
            .filter(|(from, to)| from.x < to.x)
            .collect();
        crowd.lines.extend(
            links
                .iter()
                .map(|(from, to)| Rect::from_corners(*from, *to)),
        );
        let own: Vec<Rect> = group.iter().map(|marked| marked.symbol).collect();
        let Some((text, area, leader)) = crowd.place(&own, &millimeters(first.seen.height)) else {
            continue;
        };
        crowd.numbers.push(area);
        if let Some((from, to)) = leader {
            crowd.lines.push(Rect::from_corners(from, to));
        }
        heights.push(Height {
            text,
            area,
            links,
            leader,
        });
    }
    heights
}

// why: from flush with the symbol outwards, and along the symbol in the middle
fn offsets(flush: f32) -> impl Iterator<Item = f32> + Clone {
    const STEPS: u8 = 10;
    let share = |step: u8| f32::from(step) / f32::from(STEPS);
    let along = (0..STEPS).map(move |step| flush * share(step));
    let outwards = (0..=STEPS).map(move |step| flush + FARTHEST_HEIGHT_METERS * share(step));
    along.chain(outwards).flat_map(|offset| [offset, -offset])
}

fn nearest_points(a: Rect, b: Rect) -> (Vec2, Vec2) {
    let shared = a.center().max(b.min).min(b.max).max(a.min).min(a.max);
    let on_b = shared.max(b.min).min(b.max);
    (shared, on_b)
}

fn gap_between(a: Rect, b: Rect) -> f32 {
    let (from, to) = nearest_points(a, b);
    from.distance(to)
}

fn leader_between(symbol: Rect, area: Rect) -> Option<(Vec2, Vec2)> {
    let (from, to) = nearest_points(symbol, area);
    (from.distance(to) > SHORTEST_LEADER_METERS).then_some((from, to))
}

struct Crowd {
    symbols: Vec<Rect>,
    edges: Vec<Rect>,
    numbers: Vec<Rect>,
    lines: Vec<Rect>,
}

type Placed = (Lettering, Rect, Option<(Vec2, Vec2)>);

impl Crowd {
    fn place(&self, own: &[Rect], text: &str) -> Option<Placed> {
        let text = Lettering::level(text, HEIGHT_TEXT_METERS, Vec2::ZERO);
        let area_at_origin = text.area()?;
        let half = area_at_origin.half_size() + HEIGHT_FROM_DEVICE_METERS;
        let places = own.iter().flat_map(|symbol| {
            let flush = symbol.half_size() + half;
            offsets(flush.x).flat_map(move |x| {
                offsets(flush.y)
                    .filter(move |y| x.abs() >= flush.x || y.abs() >= flush.y)
                    .map(move |y| (*symbol, symbol.center() + Vec2::new(x, y)))
            })
        });
        let best = places.min_by(|(symbol_a, a), (symbol_b, b)| {
            let cost = |symbol: Rect, middle: Vec2| {
                let area = Rect::from_center_size(middle, area_at_origin.size());
                self.cost(own, symbol, area)
            };
            let ((covered_by_a, a), (covered_by_b, b)) = (cost(*symbol_a, *a), cost(*symbol_b, *b));
            // why: where a wall is too crowded, a number over another one is better than a missing height
            covered_by_a.cmp(&covered_by_b).then(a.total_cmp(&b))
        });
        let (symbol, middle) = best?;
        let area = Rect::from_center_size(middle, area_at_origin.size());
        let leader = leader_between(symbol, area);
        Some((text.moved_to(middle), area, leader))
    }

    fn cost_of_leader(&self, own: &[Rect], symbol: Rect, area: Rect) -> f32 {
        let Some((from, to)) = leader_between(symbol, area) else {
            return 0.0;
        };
        let leader = Rect::from_corners(from, to);
        let crosses = |other: &&Rect| touch(leader, **other);
        let lines = self.lines.iter().filter(crosses);
        let symbols = self.symbols.iter().filter(|other| !own.contains(other));
        let marks = symbols.chain(&self.numbers).filter(crosses);
        lines.map(|_| LEADER_ACROSS_LINE_WORTH_METERS).sum::<f32>()
            + marks.map(|_| LEADER_ACROSS_MARK_WORTH_METERS).sum::<f32>()
    }

    fn cost(&self, own: &[Rect], symbol: Rect, area: Rect) -> (usize, f32) {
        let kept_free = area.inflate(SPACE_AROUND_TEXT_METERS);
        let taken = self.symbols.iter().chain(&self.numbers);
        let covered = taken.filter(|other| touch(kept_free, **other)).count();
        let crossed = self.lines.iter().filter(|line| touch(area, **line));
        let gap = gap_between(symbol, area);
        let mut others = self.symbols.iter().filter(|other| !own.contains(other));
        let wrong = if others.any(|other| gap_between(*other, area) <= gap) {
            WRONG_DEVICE_WORTH_METERS
        } else {
            0.0
        };
        let aside = (area.center().y - symbol.center().y).abs();
        let of_lines = crossed.map(|_| LINE_WORTH_METERS).sum::<f32>();
        let patch = area.inflate(SPACE_IN_LINE_METERS);
        let hidden = self.edges.iter().filter(|edge| touch(patch, **edge));
        let of_edges = hidden.map(|_| EDGE_WORTH_METERS).sum::<f32>();
        (
            covered,
            gap + aside / 4.0
                + of_lines
                + of_edges
                + self.cost_of_leader(own, symbol, area)
                + wrong,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(from_left: f32, height: f32) -> Seen {
        Seen {
            from_left,
            height,
            in_front: 0.0,
        }
    }

    #[test]
    fn close_equal_and_distant_distances_share_rows_only_where_there_is_space() {
        for (spans, expected) in [
            (&[(0.0, 1.0), (2.0, 3.0)][..], &[0, 0][..]),
            (&[(0.0, 1.0), (1.05, 3.0)], &[0, 1]),
            (&[(0.0, 1.0), (0.0, 1.0)], &[0, 1]),
            (
                &[(0.0, 1.0), (0.0, 2.0), (0.0, 3.0), (2.5, 4.0)],
                &[0, 1, 2, 0],
            ),
            (&[], &[]),
        ] {
            assert_eq!(rows(spans), expected, "{spans:?}");
        }
    }

    fn square(x: f32, y: f32) -> Rect {
        Rect::from_center_size(Vec2::new(x, y), Vec2::splat(0.1))
    }

    fn placed(symbols: &[Rect], numbers: &[Rect], lines: &[Rect]) -> Placed {
        let crowd = Crowd {
            symbols: symbols.to_vec(),
            edges: Vec::new(),
            numbers: numbers.to_vec(),
            lines: lines.to_vec(),
        };
        crowd.place(&symbols[..1], "300").unwrap()
    }

    #[test]
    fn a_height_is_written_even_where_no_place_is_free() {
        let everywhere = Rect::from_center_size(Vec2::ZERO, Vec2::splat(9.0));
        let on_the_right = Rect::new(0.0, -9.0, 9.0, 9.0);
        let (text, ..) = placed(&[square(0.0, 0.0)], &[everywhere], &[]);
        assert_eq!(text.text, "300");
        let (_, area, _) = placed(&[square(0.0, 0.0)], &[everywhere, on_the_right], &[]);
        assert!(area.max.x < 0.0, "{area:?}");
    }

    #[test]
    fn a_height_leaves_a_line_and_a_leader_shows_where_it_belongs() {
        let (_, free, leader) = placed(&[square(0.0, 0.0)], &[], &[]);
        assert!(free.center().y.abs() < 1e-3 && leader.is_none());

        let lines = [-0.1, 0.1].map(|x| Rect::new(x, -2.0, x, 2.0));
        let (_, area, leader) = placed(&[square(0.0, 0.0)], &[], &lines);
        assert!(lines.iter().all(|line| !touch(area, *line)), "{area:?}");
        let (from, to) = leader.unwrap();
        assert!(square(0.0, 0.0).contains(from) && area.contains(to));
    }

    #[test]
    fn close_devices_of_one_height_share_a_number_unless_a_wall_stands_between() {
        let marked: Vec<Marked> = [(1.0, 0.3), (3.0, 0.3), (1.2, 0.3), (1.1, 1.05)]
            .map(|(from_left, height)| Marked {
                seen: at(from_left, height),
                symbol: square(from_left, -height),
            })
            .into();
        let sizes = |faces: &[f32]| {
            let groups = groups_of_one_height(&marked, faces, 0.5);
            groups.iter().map(Vec::len).collect::<Vec<_>>()
        };
        assert_eq!(sizes(&[]), [1, 2, 1]);
        assert_eq!(sizes(&[1.1]), [1, 1, 1, 1]);
    }

    #[test]
    fn a_distance_starts_at_the_nearest_corner_and_is_written_once() {
        let places = [at(1.0, 0.3), at(4.5, 0.3), at(1.0, 1.05), at(5.0, 1.0)];
        let found: Vec<(f32, f32)> = distances(&places, &[0.0, 5.0])
            .iter()
            .map(|distance| (distance.corner, distance.place))
            .collect();
        assert_eq!(found, [(5.0, 4.5), (0.0, 1.0)]);
        assert!(distances(&places, &[]).is_empty());
    }
}
