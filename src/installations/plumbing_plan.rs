use crate::{
    geometry::{
        placement::at_level,
        polygon::{area_around, pairs},
    },
    house::{House, HouseRoot, paintable::Installation},
    inspect::{reveal::Reveal, selection::Selection},
    installations::{
        electrics_plan,
        overlays::Overlays,
        plan_lines::{self, PlanText, on_plan},
        plumbing::{self, PipeKind, ShownPipe, ShownSize},
        water_grid::PITCH_METERS,
    },
    plan,
    view::camera::View,
};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

const SIZE_HEIGHT_METERS: f32 = 0.13;
// why: small letters drawn as wide as a pipe would run together
const SIZE_WIDTH_PIXELS: f32 = 1.5;
const SIZE_FROM_PIPE_METERS: f32 = 0.03;
const SPACE_AROUND_TEXT_METERS: f32 = 0.03;
// why: a pipe that only changes its level in the concrete is no riser
const LEAST_RISE_METERS: f32 = 0.1;
const SHORTEST_SHARED_METERS: f32 = 0.005;

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, show_pipes.in_set(Reveal));
}

impl ShownSize {
    fn line_width_pixels(self) -> f32 {
        match self {
            // why: neighboring water pipes are 0.05 m apart, which is 2 pixels in a view of the whole house
            Self::Water => 1.5,
            Self::Mains => 2.5,
            Self::Drain(_) => 3.0,
        }
    }

    fn dot_radius_meters(self) -> f32 {
        match self {
            Self::Water => 0.02,
            Self::Mains => 0.03,
            Self::Drain(size) => size.radius(),
        }
    }
}

fn show_pipes(
    selection: Res<Selection>,
    overlays: Res<Overlays>,
    view: Res<View>,
    house: Res<House>,
    root: Single<Entity, With<HouseRoot>>,
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    if *view != View::Plan {
        return;
    }
    let Some(plumbing) = &house.plumbing else {
        return;
    };
    let is_drawn = overlays.draw(Installation::Plumbing, *view);
    let Some((_, mut pipes)) = plumbing::drawn_pipes(*selection, is_drawn, plumbing) else {
        return;
    };
    // why: later lines cover earlier ones, and a wide drain would hide the water pipes above it
    pipes.sort_by(|a, b| {
        let width = |pipe: &ShownPipe| pipe.size.line_width_pixels();
        width(b).total_cmp(&width(a))
    });
    part_cold_and_hot(&mut pipes);
    let sizes = drain_sizes(&pipes, &kept_free(&house));
    for (pipe, size) in pipes.into_iter().zip(sizes) {
        let mut draw = |drawing: GizmoAsset, width_pixels: f32| {
            let serves = pipe.serves.clone();
            plan_lines::spawn(
                &mut commands,
                &mut gizmos,
                *root,
                drawing,
                width_pixels,
                serves,
            );
        };
        draw(draw_pipe(&pipe), pipe.size.line_width_pixels());
        if let Some(size) = size {
            draw(size.draw(pipe.kind.color()), SIZE_WIDTH_PIXELS);
        }
    }
}

// why: pipes at two levels of the concrete may run above each other, and a plan would show only one of them
fn part_cold_and_hot(pipes: &mut [ShownPipe]) {
    let cold: Vec<(Vec2, Vec2)> = (pipes.iter())
        .filter(|pipe| pipe.kind == PipeKind::ColdWater)
        .flat_map(|pipe| on_plan(&pipe.path))
        .collect();
    for pipe in pipes
        .iter_mut()
        .filter(|pipe| pipe.kind == PipeKind::HotWater)
    {
        let is_covered = on_plan(&pipe.path).any(|hot| {
            cold.iter()
                .any(|cold| shared_way_meters(hot, *cold) > SHORTEST_SHARED_METERS)
        });
        if is_covered {
            // why: half a step of their grid leads between all other pipes
            let aside = PITCH_METERS / 2.0;
            for corner in &mut pipe.path {
                *corner += Vec3::new(aside, 0.0, aside);
            }
        }
    }
}

fn shared_way_meters(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> f32 {
    const SAME_LINE_METERS: f32 = 0.01;
    let [a, b] = [a, b].map(|(from, to)| Rect::from_corners(from, to));
    let shared = a.max.min(b.max) - a.min.max(b.min);
    if shared.min_element() < -SAME_LINE_METERS {
        0.0
    } else {
        shared.max_element()
    }
}

fn draw_pipe(pipe: &ShownPipe) -> GizmoAsset {
    // why: gizmos have no filled circle, and these rings lie closer than the width of a line
    const RINGS: u8 = 6;
    let color = pipe.kind.color();
    let mut drawing = GizmoAsset::new();
    for (from, to) in on_plan(&pipe.path) {
        drawing.line(at_level(from, 0.0), at_level(to, 0.0), color);
    }
    for place in risers(&pipe.path) {
        let lying_flat = Quat::from_rotation_x(-FRAC_PI_2);
        for ring in 1..=RINGS {
            let radius = pipe.size.dot_radius_meters() * f32::from(ring) / f32::from(RINGS);
            drawing.circle(
                Isometry3d::new(at_level(place, 0.0), lying_flat),
                radius,
                color,
            );
        }
    }
    drawing
}

fn risers(path: &[Vec3]) -> impl Iterator<Item = Vec2> {
    pairs(path)
        .filter(|(from, to)| {
            let rise = (to.y - from.y).abs();
            rise > LEAST_RISE_METERS && rise > from.xz().distance(to.xz())
        })
        .map(|(from, _)| from.xz())
}

// why: words over each other or over a dark wall cannot be read
fn kept_free(house: &House) -> Vec<Rect> {
    let texts = plan::texts(house).chain(electrics_plan::numbers(house));
    let walls = house.walls.iter().filter_map(|wall| {
        let footprint = wall.footprint_between(0.0, wall.length());
        area_around(footprint.points().iter().copied())
    });
    texts.filter_map(|text| text.area()).chain(walls).collect()
}

#[derive(Debug)]
struct SizeNote {
    text: PlanText,
    area: Rect,
    from_pipe_meters: f32,
    pointer: Option<(Vec2, Vec2)>,
}

impl SizeNote {
    fn draw(&self, color: Color) -> GizmoAsset {
        let mut drawing = GizmoAsset::new();
        self.text.draw(&mut drawing, color);
        if let Some((from, to)) = self.pointer {
            drawing.line(at_level(from, 0.0), at_level(to, 0.0), color);
        }
        drawing
    }

    // why: a size far from its pipe is worse than one that a few lines run through
    fn cost(&self, lines: &[Rect]) -> f32 {
        const LINES_WORTH_A_METER: f32 = 20.0;
        let crossed = lines.iter().filter(|line| touch(self.area, **line));
        crossed.map(|_| 1.0).sum::<f32>() + self.from_pipe_meters * LINES_WORTH_A_METER
    }
}

// why: a size that finds no free place is left out, because the panel lists it too
fn drain_sizes(pipes: &[ShownPipe], kept_free: &[Rect]) -> Vec<Option<SizeNote>> {
    let lines: Vec<Rect> = (pipes.iter())
        .flat_map(|pipe| on_plan(&pipe.path))
        .map(|(from, to)| Rect::from_corners(from, to))
        .collect();
    let mut taken = kept_free.to_vec();
    let mut sizes: Vec<_> = pipes.iter().map(|_| None).collect();
    let mut drains: Vec<_> = (pipes.iter().zip(&mut sizes))
        .filter_map(|(pipe, note)| match pipe.size {
            ShownSize::Drain(size) => Some((pipe, size, note)),
            ShownSize::Water | ShownSize::Mains => None,
        })
        .collect();
    // why: a short pipe has few places beside it, so longer ones must leave them free
    drains.sort_by(|(a, ..), (b, ..)| length_on_plan(a).total_cmp(&length_on_plan(b)));
    for (pipe, size, note) in drains {
        *note = places_beside(&pipe.path, &size.millimeters().to_string())
            .into_iter()
            .filter(|place| !taken.iter().any(|other| touch(place.area, *other)))
            .min_by(|a, b| a.cost(&lines).total_cmp(&b.cost(&lines)));
        taken.extend(note.iter().map(|note| note.area));
    }
    sizes
}

fn length_on_plan(pipe: &ShownPipe) -> f32 {
    on_plan(&pipe.path)
        .map(|(from, to)| from.distance(to))
        .sum()
}

// why: the first is at the middle of the longest part of the pipe, and the others go on from there
fn places_beside(path: &[Vec3], text: &str) -> Vec<SizeNote> {
    const STEPS: u8 = 20;
    const FARTHER_METERS: [f32; 9] = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
    let at = |middle: Vec2| PlanText::level(text, SIZE_HEIGHT_METERS, middle);
    let Some(area) = at(Vec2::ZERO).area() else {
        return Vec::new();
    };
    let area = area.inflate(SPACE_AROUND_TEXT_METERS);
    let mut lines: Vec<_> = on_plan(path).collect();
    lines.sort_by(|a, b| b.0.distance(b.1).total_cmp(&a.0.distance(a.1)));
    let shares = (0..=STEPS).map(|step| {
        let from_middle = f32::from(step.div_ceil(2)) / f32::from(STEPS);
        if step % 2 == 0 {
            0.5 + from_middle
        } else {
            0.5 - from_middle
        }
    });
    let mut notes = Vec::new();
    for (from, to) in lines {
        let aside = (to - from).normalize_or_zero().perp();
        let half_size = area.half_size().dot(aside.abs());
        for place in shares.clone().map(|share| from.lerp(to, share)) {
            for (farther, side) in (FARTHER_METERS.into_iter())
                .flat_map(|farther| [(farther, -aside), (farther, aside)])
            {
                let to_text = SIZE_FROM_PIPE_METERS + farther;
                let middle = place + side * (to_text + half_size);
                notes.push(SizeNote {
                    text: at(middle),
                    area: Rect::from_corners(area.min + middle, area.max + middle),
                    from_pipe_meters: farther,
                    pointer: (farther > 0.0).then_some((place, place + side * to_text)),
                });
            }
        }
    }
    notes
}

fn touch(a: Rect, b: Rect) -> bool {
    a.min.cmple(b.max).all() && b.min.cmple(a.max).all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        house,
        installations::{drains::DrainSize, isolation::Serves},
    };

    fn pipes(house: &House) -> Vec<ShownPipe> {
        house.plumbing.as_ref().unwrap().shown_pipes()
    }

    #[test]
    fn a_dot_marks_each_place_where_a_pipe_rises_but_no_change_of_level() {
        let path = [
            Vec3::new(1.0, 0.95, 2.0),
            Vec3::new(1.0, -0.105, 2.0),
            Vec3::new(1.0, -0.155, 2.0),
            Vec3::new(5.0, -0.155, 2.0),
            Vec3::new(5.0, 0.6, 2.0),
            Vec3::new(5.0, 0.6, 2.1),
        ];
        let places: Vec<_> = risers(&path).collect();
        assert_eq!(places, [Vec2::new(1.0, 2.0), Vec2::new(5.0, 2.0)]);
        for house in house::all() {
            for pipe in pipes(&house) {
                let low = pipe.path.iter().map(|point| point.y).reduce(f32::min);
                let high = pipe.path.iter().map(|point| point.y).reduce(f32::max);
                let rises = high.unwrap() - low.unwrap() > LEAST_RISE_METERS;
                assert_eq!(risers(&pipe.path).count() > 0, rises, "{:?}", pipe.path);
            }
        }
    }

    fn lines(pipes: &[ShownPipe], kind: PipeKind) -> Vec<(Vec2, Vec2)> {
        let pipes = pipes.iter().filter(|pipe| pipe.kind == kind);
        pipes.flat_map(|pipe| on_plan(&pipe.path)).collect()
    }

    fn covered_meters(pipes: &[ShownPipe]) -> f32 {
        let hot = lines(pipes, PipeKind::HotWater);
        let cold = lines(pipes, PipeKind::ColdWater);
        let pairs = hot
            .iter()
            .flat_map(|hot| cold.iter().map(move |cold| (*hot, *cold)));
        pairs.map(|(hot, cold)| shared_way_meters(hot, cold)).sum()
    }

    #[test]
    fn hot_water_never_runs_over_cold_water() {
        for house in house::all() {
            let mut pipes = pipes(&house);
            assert!(covered_meters(&pipes) > 0.04, "{}", house.name);
            part_cold_and_hot(&mut pipes);
            assert!(covered_meters(&pipes) < 1e-3, "{}", house.name);
        }
    }

    #[test]
    fn only_lines_along_each_other_share_a_way() {
        let line = |from: [f32; 2], to: [f32; 2]| (Vec2::from(from), Vec2::from(to));
        let along_x = line([0.0, 0.0], [2.0, 0.0]);
        for (other, expected) in [
            (line([3.0, 0.0], [1.5, 0.0]), 0.5),
            (line([1.0, -1.0], [1.0, 1.0]), 0.0),
            (line([0.0, 0.05], [2.0, 0.05]), 0.0),
            (line([2.0, 0.0], [3.0, 0.0]), 0.0),
            (line([4.0, 0.0], [5.0, 0.0]), 0.0),
        ] {
            assert_eq!(shared_way_meters(along_x, other), expected, "{other:?}");
        }
    }

    #[test]
    fn every_drain_shows_its_size_and_no_size_covers_another_text() {
        for house in house::all() {
            let pipes = pipes(&house);
            let kept_free = kept_free(&house);
            let sizes = drain_sizes(&pipes, &kept_free);
            let mut taken = kept_free;
            for (pipe, size) in pipes.iter().zip(&sizes) {
                let expected = match pipe.size {
                    ShownSize::Water | ShownSize::Mains => None,
                    ShownSize::Drain(size) => Some(size.millimeters().to_string()),
                }
                .filter(|_| on_plan(&pipe.path).next().is_some());
                let found = size.as_ref().map(|size| size.text.text.clone());
                assert_eq!(found, expected, "{}: {:?}", house.name, pipe.path);
                let Some(area) = size.as_ref().and_then(|size| size.text.area()) else {
                    continue;
                };
                assert!(!taken.iter().any(|other| touch(area, *other)), "{size:?}");
                taken.push(area);
            }
        }
    }

    #[test]
    fn a_size_is_left_out_when_every_place_beside_the_pipe_is_taken() {
        let pipe = ShownPipe {
            kind: PipeKind::Sewage,
            size: ShownSize::Drain(DrainSize::Mm110),
            serves: Serves::Every,
            path: vec![Vec3::ZERO, Vec3::X],
        };
        let pipes = [pipe];
        assert!(drain_sizes(&pipes, &[])[0].is_some());
        let everywhere = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(5.0));
        assert!(drain_sizes(&pipes, &[everywhere])[0].is_none());
        assert!(drain_sizes(&pipes, &[])[0].is_some());
    }
}
