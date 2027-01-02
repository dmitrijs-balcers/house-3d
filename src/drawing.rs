use crate::{
    geometry::{outline::Outline, placement::at_level, polygon::area_around},
    view::layers::{DRAWING_LAYER, ELEVATION_LAYER, IN_FRONT_OF_EVERYTHING, NOTES_LAYER},
};
use bevy::{
    camera::visibility::RenderLayers, mesh::MeshMergeError, platform::collections::HashMap,
    prelude::*,
};
use std::f32::consts::FRAC_PI_2;

const LINE_LIFT_METERS: f32 = 0.002;
const DIMENSION_HEIGHT_METERS: f32 = 0.16;
const DIMENSION_TEXT_OFFSET_METERS: f32 = 0.16;
const HALF_TICK_METERS: f32 = 0.1;

#[derive(Clone, Copy)]
pub(crate) enum Sheet {
    Plan,
    Wall,
}

impl Sheet {
    fn layer_of_fills(self) -> RenderLayers {
        match self {
            Self::Plan => DRAWING_LAYER,
            Self::Wall => ELEVATION_LAYER,
        }
    }

    pub(crate) fn layer_of_notes(self) -> RenderLayers {
        match self {
            Self::Plan => NOTES_LAYER,
            Self::Wall => ELEVATION_LAYER,
        }
    }

    fn layer_of(self, pen: Pen) -> RenderLayers {
        match pen {
            Pen::Hatch | Pen::Edge => self.layer_of_fills(),
            Pen::Dimension | Pen::Label | Pen::Note => self.layer_of_notes(),
        }
    }

    // why: on a wall the lines lie in layers, so that a number can interrupt those below it
    pub(crate) fn depth_bias_of_runs(self) -> f32 {
        match self {
            Self::Plan => IN_FRONT_OF_EVERYTHING,
            Self::Wall => 0.0,
        }
    }

    fn depth_bias_of(self, pen: Pen) -> f32 {
        match (self, pen) {
            (Self::Plan | Self::Wall, Pen::Hatch | Pen::Edge) | (Self::Wall, Pen::Dimension) => 0.0,
            (Self::Plan, Pen::Dimension) | (Self::Plan | Self::Wall, Pen::Label | Pen::Note) => {
                IN_FRONT_OF_EVERYTHING
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Shade {
    Paper,
    Floor,
    Wall,
}

impl Shade {
    pub(crate) fn color(self) -> Color {
        match self {
            Self::Paper => Color::WHITE,
            Self::Floor => Color::srgb(0.91, 0.91, 0.91),
            Self::Wall => Color::srgb(0.22, 0.22, 0.22),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Pen {
    Hatch,
    Edge,
    Dimension,
    Label,
    // why: small letters drawn as wide as a label would run together
    Note,
}

impl Pen {
    fn color(self) -> Color {
        match self {
            Self::Hatch => Color::srgb(0.88, 0.88, 0.88),
            Self::Edge => Color::srgb(0.3, 0.3, 0.3),
            Self::Dimension => Color::srgb(0.5, 0.5, 0.5),
            Self::Label | Self::Note => Color::BLACK,
        }
    }

    fn width_pixels(self) -> f32 {
        match self {
            Self::Hatch | Self::Edge | Self::Dimension => 1.0,
            Self::Note => 1.5,
            Self::Label => 2.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lettering {
    pub(crate) text: String,
    middle: Vec2,
    height_meters: f32,
    yaw: f32,
}

impl Lettering {
    pub(crate) fn level(text: impl Into<String>, height_meters: f32, middle: Vec2) -> Self {
        Self {
            text: text.into(),
            middle,
            height_meters,
            yaw: 0.0,
        }
    }

    pub(crate) fn moved_to(self, middle: Vec2) -> Self {
        Self { middle, ..self }
    }

    pub(crate) fn draw(&self, lines: &mut GizmoAsset, color: Color) {
        let lying_flat = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(-FRAC_PI_2);
        lines.text(
            Isometry3d::new(at_level(self.middle, 0.0), lying_flat),
            &self.text,
            self.height_meters,
            Vec2::ZERO,
            color,
        );
    }

    // why: Bevy does not tell the widths of its letters, but it draws them as lines
    pub(crate) fn area(&self) -> Option<Rect> {
        let mut lines = GizmoAsset::new();
        self.draw(&mut lines, Color::BLACK);
        let drawn = lines.buffer();
        let points = drawn
            .list_positions
            .iter()
            .chain(drawn.strip_positions.iter());
        area_around(
            points
                .filter(|point| point.is_finite())
                .map(|point| point.xz()),
        )
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Reading {
    Across,
    Upwards,
}

impl Reading {
    fn text_side(self) -> Vec2 {
        match self {
            Self::Across => Vec2::NEG_Y,
            Self::Upwards => Vec2::NEG_X,
        }
    }

    fn yaw(self) -> f32 {
        match self {
            Self::Across => 0.0,
            Self::Upwards => FRAC_PI_2,
        }
    }
}

pub(crate) struct Dimension {
    pub(crate) from: Vec2,
    pub(crate) to: Vec2,
    pub(crate) reading: Reading,
}

impl Dimension {
    pub(crate) fn text(&self) -> Lettering {
        let Self { from, to, reading } = *self;
        Lettering {
            text: millimeters(from.distance(to)),
            middle: from.midpoint(to) + reading.text_side() * DIMENSION_TEXT_OFFSET_METERS,
            height_meters: DIMENSION_HEIGHT_METERS,
            yaw: reading.yaw(),
        }
    }
}

pub(crate) fn touch(a: Rect, b: Rect) -> bool {
    a.min.cmple(b.max).all() && b.min.cmple(a.max).all()
}

pub(crate) fn millimeters(meters: f32) -> String {
    let digits = format!("{:.0}", meters * 1000.0);
    match digits
        .len()
        .checked_sub(3)
        .and_then(|at| digits.split_at_checked(at))
    {
        Some((thousands, rest)) if !thousands.is_empty() => format!("{thousands} {rest}"),
        _ => digits,
    }
}

#[derive(Debug, PartialEq)]
struct Fill {
    level: f32,
    area: Outline,
}

#[derive(Debug, PartialEq)]
enum Mark {
    Line([Vec3; 2]),
    Text(Lettering),
}

impl Mark {
    fn area(&self) -> Option<Rect> {
        match self {
            Self::Line([from, to]) => Some(Rect::from_corners(from.xz(), to.xz())),
            Self::Text(text) => text.area(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Drawing {
    fills: HashMap<Shade, Vec<Fill>>,
    marks: HashMap<Pen, Vec<Mark>>,
}

impl Drawing {
    pub(crate) fn fill(&mut self, shade: Shade, level: f32, area: &Outline) {
        let area = area.clone();
        self.fills
            .entry(shade)
            .or_default()
            .push(Fill { level, area });
    }

    pub(crate) fn line(&mut self, pen: Pen, level: f32, from: Vec2, to: Vec2) {
        let ends = [from, to].map(|end| at_level(end, level + LINE_LIFT_METERS));
        self.mark(pen, Mark::Line(ends));
    }

    pub(crate) fn shape(&mut self, shade: Shade, level: f32, area: &Outline) {
        for (from, to) in area.sides() {
            self.line(Pen::Edge, level, from, to);
        }
        self.fill(shade, level, area);
    }

    pub(crate) fn text(&mut self, pen: Pen, text: Lettering) {
        self.mark(pen, Mark::Text(text));
    }

    pub(crate) fn dimension(&mut self, dimension: &Dimension) {
        self.dimension_line(dimension);
        self.text(Pen::Dimension, dimension.text());
    }

    pub(crate) fn dimension_line(&mut self, dimension: &Dimension) {
        let Dimension { from, to, reading } = *dimension;
        let along = (to - from).normalize_or_zero();
        self.line(Pen::Dimension, 0.0, from, to);
        let tick = (along + reading.text_side()).normalize_or_zero() * HALF_TICK_METERS;
        for end in [from, to] {
            self.line(Pen::Dimension, 0.0, end - tick, end + tick);
        }
    }

    pub(crate) fn shade_at(&self, place: Vec2) -> Option<Shade> {
        let fills = (self.fills.iter())
            .flat_map(|(shade, fills)| fills.iter().map(move |fill| (*shade, fill)));
        fills
            .filter(|(_, fill)| fill.area.contains(place))
            .max_by(|(_, a), (_, b)| a.level.total_cmp(&b.level))
            .map(|(shade, _)| shade)
    }

    pub(crate) fn area(&self) -> Option<Rect> {
        let fills = self.fills.values().flatten();
        let of_fills = fills.filter_map(|fill| area_around(fill.area.points().iter().copied()));
        let of_marks = self.marks.values().flatten().filter_map(Mark::area);
        of_fills.chain(of_marks).reduce(|all, area| all.union(area))
    }

    pub(crate) fn lines(&self) -> impl Iterator<Item = (Vec2, Vec2)> {
        let marks = self.marks.values().flatten();
        marks.filter_map(|mark| match mark {
            Mark::Line([from, to]) => Some((from.xz(), to.xz())),
            Mark::Text(_) => None,
        })
    }

    pub(crate) fn texts(&self) -> impl Iterator<Item = &Lettering> {
        let marks = self.marks.values().flatten();
        marks.filter_map(|mark| match mark {
            Mark::Text(text) => Some(text),
            Mark::Line(_) => None,
        })
    }

    fn mark(&mut self, pen: Pen, mark: Mark) {
        self.marks.entry(pen).or_default().push(mark);
    }
}

pub(crate) fn spawn(
    drawing: Drawing,
    sheet: Sheet,
    root: Entity,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    gizmos: &mut Assets<GizmoAsset>,
) -> Result {
    let Drawing { fills, marks } = drawing;
    let mut surfaces = Vec::new();
    for (shade, fills) in &fills {
        surfaces.extend(surface_of(fills)?.map(|surface| (*shade, surface)));
    }
    for (shade, surface) in surfaces {
        commands.spawn((
            Mesh3d(meshes.add(surface)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: shade.color(),
                unlit: true,
                ..default()
            })),
            sheet.layer_of_fills(),
            ChildOf(root),
        ));
    }
    for (pen, marks) in marks {
        commands.spawn((
            Gizmo {
                handle: gizmos.add(lines_of(&marks, pen.color())),
                line_config: GizmoLineConfig {
                    width: pen.width_pixels(),
                    ..default()
                },
                depth_bias: sheet.depth_bias_of(pen),
            },
            sheet.layer_of(pen),
            ChildOf(root),
        ));
    }
    Ok(())
}

fn surface_of(fills: &[Fill]) -> Result<Option<Mesh>, MeshMergeError> {
    let mut parts =
        (fills.iter()).map(|fill| (fill.area.surface_mesh()).translated_by(Vec3::Y * fill.level));
    let Some(mut surface) = parts.next() else {
        return Ok(None);
    };
    for part in parts {
        surface.merge(&part)?;
    }
    Ok(Some(surface))
}

fn lines_of(marks: &[Mark], color: Color) -> GizmoAsset {
    let mut lines = GizmoAsset::new();
    for mark in marks {
        match mark {
            Mark::Line([from, to]) => lines.line(*from, *to, color),
            Mark::Text(text) => text.draw(&mut lines, color),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_are_whole_millimeters_with_spaced_thousands() {
        for (meters, expected) in [(0.345, "345"), (4.007, "4 007"), (10.72, "10 720")] {
            assert_eq!(millimeters(meters), expected);
        }
    }

    #[test]
    fn area_of_a_text_covers_its_letters_and_turns_with_them() {
        let middle = Vec2::new(3.0, 4.0);
        let mut text = Lettering::level("2 369", 0.2, middle);
        let level = text.area().unwrap();
        assert!(level.contains(middle));
        assert!((level.height() - 0.2).abs() < 0.02, "{level:?}");
        assert!(level.width() > 3.0 * level.height(), "{level:?}");
        text.yaw = FRAC_PI_2;
        let upright = text.area().unwrap();
        assert!((upright.size() - level.size().yx()).length() < 1e-3);
        assert!(Lettering::level("", 0.2, middle).area().is_none());
    }

    #[test]
    fn a_dimension_is_a_line_with_a_tick_at_each_end_and_its_length_beside_it() {
        for (to, reading, text_at) in [
            (Vec2::X * 4.0, Reading::Across, Vec2::new(2.0, -0.16)),
            (Vec2::Y * 4.0, Reading::Upwards, Vec2::new(-0.16, 2.0)),
        ] {
            let mut drawing = Drawing::default();
            drawing.dimension(&Dimension {
                from: Vec2::ZERO,
                to,
                reading,
            });
            let [
                Mark::Line(line),
                Mark::Line(first_tick),
                Mark::Line(last_tick),
                Mark::Text(text),
            ] = drawing.marks[&Pen::Dimension].as_slice()
            else {
                panic!("{:?}", drawing.marks);
            };
            assert_eq!(line.map(Vec3Swizzles::xz), [Vec2::ZERO, to]);
            for ([from, until], end) in [(first_tick, Vec2::ZERO), (last_tick, to)] {
                assert!((from.midpoint(*until).xz() - end).length() < 1e-6);
                assert!((from.distance(*until) - 2.0 * HALF_TICK_METERS).abs() < 1e-6);
            }
            assert_eq!(text.text, "4 000");
            assert!((text.middle - text_at).length() < 1e-6, "{text:?}");
        }
    }
}
