use crate::{
    geometry::{outline::Outline, placement::at_level},
    house::{
        House, HouseRoot, fixture::Fixture, opening::Opening, roof::Roof, room::Room, slab::Slab,
        wall::Wall,
    },
    installations::{electrics_plan, heat_pump::HeatPump, plan_lines::PlanText},
    surfaces::surface::Surface,
    view::{
        camera::{PlanStyle, View},
        layers::{DRAWING_LAYER, IN_FRONT_OF_EVERYTHING, LAWN_LAYER, NOTES_LAYER},
    },
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    core_pipeline::tonemapping::Tonemapping,
    input::common_conditions::input_just_pressed,
    mesh::MeshMergeError,
    platform::collections::{HashMap, hash_map::Entry},
    prelude::*,
};
use std::f32::consts::FRAC_PI_2;

const STYLE_KEY: KeyCode = KeyCode::KeyT;
const PAPER_COLOR: Color = Color::WHITE;
const LINE_LIFT_METERS: f32 = 0.002;
// why: a floor level with the slab below it would be hidden by the slab
const FLOOR_LEVEL_METERS: f32 = 0.01;
// why: walls must cover the furniture that touches them
const WALL_LEVEL_METERS: f32 = 3.0;
const DECK_BOARD_METERS: f32 = 0.145;
const PAVING_STONE_METERS: f32 = 0.3;
const GLASS_LINE_SPACING_METERS: f32 = 0.05;
const NAME_HEIGHT_METERS: f32 = 0.2;
const AREA_HEIGHT_METERS: f32 = 0.17;
const LABEL_LINE_METERS: f32 = 0.32;
const LONGEST_NAME_LINE: usize = 14;
const DIMENSION_HEIGHT_METERS: f32 = 0.16;
const DIMENSION_TEXT_OFFSET_METERS: f32 = 0.16;
const DIMENSION_OFFSET_METERS: f32 = 0.8;
const ROOM_DIMENSION_INSET_METERS: f32 = 0.35;
// why: in a narrower strip the dimension would run through the room name
const NARROWEST_NAMED_STRIP_METERS: f32 = 1.4;
const HALF_TICK_METERS: f32 = 0.1;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Shade {
    Paper,
    Floor,
    Wall,
}

impl Shade {
    fn color(self) -> Color {
        match self {
            Self::Paper => PAPER_COLOR,
            Self::Floor => Color::srgb(0.91, 0.91, 0.91),
            Self::Wall => Color::srgb(0.22, 0.22, 0.22),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pen {
    Hatch,
    Edge,
    Dimension,
    Label,
}

impl Pen {
    fn color(self) -> Color {
        match self {
            Self::Hatch => Color::srgb(0.88, 0.88, 0.88),
            Self::Edge => Color::srgb(0.3, 0.3, 0.3),
            Self::Dimension => Color::srgb(0.5, 0.5, 0.5),
            Self::Label => Color::BLACK,
        }
    }

    fn width_pixels(self) -> f32 {
        match self {
            Self::Hatch | Self::Edge | Self::Dimension => 1.0,
            Self::Label => 2.5,
        }
    }

    fn layer(self) -> RenderLayers {
        match self {
            Self::Hatch | Self::Edge => DRAWING_LAYER,
            Self::Dimension | Self::Label => NOTES_LAYER,
        }
    }

    fn depth_bias(self) -> f32 {
        match self {
            Self::Hatch | Self::Edge => 0.0,
            Self::Dimension | Self::Label => IN_FRONT_OF_EVERYTHING,
        }
    }
}

#[derive(Default)]
struct Drawing {
    fills: HashMap<Shade, Mesh>,
    lines: HashMap<Pen, GizmoAsset>,
}

impl Drawing {
    fn fill(&mut self, shade: Shade, level: f32, area: &Outline) -> Result<(), MeshMergeError> {
        let mesh = area.surface_mesh().translated_by(Vec3::Y * level);
        match self.fills.entry(shade) {
            Entry::Occupied(mut fill) => fill.get_mut().merge(&mesh)?,
            Entry::Vacant(empty) => {
                empty.insert(mesh);
            }
        }
        Ok(())
    }

    fn line(&mut self, pen: Pen, level: f32, from: Vec2, to: Vec2) {
        let level = level + LINE_LIFT_METERS;
        self.lines.entry(pen).or_default().line(
            at_level(from, level),
            at_level(to, level),
            pen.color(),
        );
    }

    fn shape(&mut self, shade: Shade, level: f32, area: &Outline) -> Result<(), MeshMergeError> {
        for (from, to) in area.sides() {
            self.line(Pen::Edge, level, from, to);
        }
        self.fill(shade, level, area)
    }

    fn text(&mut self, pen: Pen, text: &PlanText) {
        text.draw(self.lines.entry(pen).or_default(), pen.color());
    }

    fn house(house: &House) -> Result<Self, MeshMergeError> {
        let mut drawing = Self::default();
        for slab in &house.slabs {
            drawing.slab(slab)?;
        }
        for room in &house.rooms {
            drawing.fill(Shade::Floor, FLOOR_LEVEL_METERS, &room.outline)?;
            for line in label(room) {
                drawing.text(Pen::Label, &line);
            }
        }
        for fixture in &house.fixtures {
            drawing.fixture(fixture)?;
        }
        for (level, footprint) in house.heat_pump.iter().flat_map(HeatPump::footprints) {
            drawing.shape(Shade::Paper, level, &footprint)?;
        }
        if let Some(ventilation) = &house.ventilation {
            let (level, footprint) = ventilation.footprint();
            drawing.shape(Shade::Paper, level, &footprint)?;
        }
        if let Some(plumbing) = &house.plumbing {
            let (level, footprint) = plumbing.footprint();
            drawing.shape(Shade::Paper, level, &footprint)?;
        }
        for wall in &house.walls {
            drawing.wall(wall, &house.roofs)?;
        }
        if let Some(electrics) = &house.electrics {
            drawing.shape(
                Shade::Paper,
                WALL_LEVEL_METERS,
                &electrics.board_footprint(),
            )?;
            for (from, to) in electrics_plan::symbols(electrics) {
                drawing.line(Pen::Edge, WALL_LEVEL_METERS, from, to);
            }
        }
        for fence in &house.fences {
            drawing.shape(Shade::Paper, WALL_LEVEL_METERS, &fence.footprint())?;
        }
        for post in &house.posts {
            let footprint = post.footprint();
            drawing.shape(Shade::Paper, WALL_LEVEL_METERS, &footprint)?;
            if let &[a, b, c, d] = footprint.points() {
                drawing.line(Pen::Edge, WALL_LEVEL_METERS, a, c);
                drawing.line(Pen::Edge, WALL_LEVEL_METERS, b, d);
            }
        }
        for dimension in Dimension::all(house) {
            drawing.dimension(&dimension);
        }
        Ok(drawing)
    }

    fn slab(&mut self, slab: &Slab) -> Result<(), MeshMergeError> {
        let outline = &slab.outline;
        let hatch = if slab.surface == Surface::Deck {
            outline.level_lines(DECK_BOARD_METERS)
        } else if slab.surface == Surface::Paving {
            let mut stones = outline.level_lines(PAVING_STONE_METERS);
            stones.extend(outline.upright_lines(PAVING_STONE_METERS));
            stones
        } else {
            Vec::new()
        };
        for (from, to) in hatch {
            self.line(Pen::Hatch, slab.top, from, to);
        }
        self.shape(Shade::Paper, slab.top, &slab.outline)
    }

    fn fixture(&mut self, fixture: &Fixture) -> Result<(), MeshMergeError> {
        let view = fixture.top_view();
        let top = view
            .faces
            .iter()
            .map(|(level, _)| *level)
            .fold(0.0, f32::max);
        for (level, face) in &view.faces {
            self.shape(Shade::Paper, *level, face)?;
        }
        for (from, to) in view.strokes {
            self.line(Pen::Edge, top, from, to);
        }
        Ok(())
    }

    fn wall(&mut self, wall: &Wall, roofs: &[Roof]) -> Result<(), MeshMergeError> {
        let openings = wall.check_openings(roofs).fitting;
        for solid in wall.solid_footprints(&openings) {
            self.fill(Shade::Wall, WALL_LEVEL_METERS, &solid)?;
        }
        for opening in openings {
            let hole = opening.hole();
            let footprint = wall.footprint_between(hole.left, hole.right);
            match opening {
                Opening::Window { columns, .. } => {
                    self.shape(Shade::Paper, WALL_LEVEL_METERS, &footprint)?;
                    self.panes(wall, hole.left, hole.right, columns);
                }
                Opening::Door { .. } | Opening::Gap { .. } => {
                    self.fill(Shade::Floor, FLOOR_LEVEL_METERS, &footprint)?;
                }
            }
            if let Some(swing) = opening.swing(wall.thickness()) {
                let on_plan = |point: Vec2| wall.plan_point(point.x, point.y);
                self.line(
                    Pen::Edge,
                    WALL_LEVEL_METERS,
                    on_plan(swing.hinge),
                    on_plan(swing.open),
                );
                for (from, to) in swing.arc().zip(swing.arc().skip(1)) {
                    self.line(Pen::Edge, WALL_LEVEL_METERS, on_plan(from), on_plan(to));
                }
            }
        }
        Ok(())
    }

    fn panes(&mut self, wall: &Wall, left: f32, right: f32, columns: u8) {
        let half_glass = GLASS_LINE_SPACING_METERS / 2.0;
        for side in [-half_glass, half_glass] {
            let (from, to) = (wall.plan_point(left, side), wall.plan_point(right, side));
            self.line(Pen::Edge, WALL_LEVEL_METERS, from, to);
        }
        let half_wall = wall.thickness() / 2.0;
        for column in 1..columns {
            let x = left + (right - left) * f32::from(column) / f32::from(columns);
            let (from, to) = (
                wall.plan_point(x, -half_wall),
                wall.plan_point(x, half_wall),
            );
            self.line(Pen::Edge, WALL_LEVEL_METERS, from, to);
        }
    }

    fn dimension(&mut self, dimension: &Dimension) {
        let Dimension { from, to, reading } = *dimension;
        let along = (to - from).normalize_or_zero();
        let text_side = reading.text_side();
        self.line(Pen::Dimension, 0.0, from, to);
        let tick = (along + text_side).normalize_or_zero() * HALF_TICK_METERS;
        for end in [from, to] {
            self.line(Pen::Dimension, 0.0, end - tick, end + tick);
        }
        self.text(Pen::Dimension, &dimension.text());
    }
}

pub(crate) fn texts(house: &House) -> impl Iterator<Item = PlanText> {
    let names = house.rooms.iter().flat_map(label);
    names.chain(Dimension::all(house).map(|dimension| dimension.text()))
}

fn label(room: &Room) -> Vec<PlanText> {
    let Some(middle) = room.outline.label_point() else {
        return Vec::new();
    };
    let names = name_lines(&room.name.to_uppercase());
    let area = format!("{:.1} m2", room.outline.area());
    let below = middle + Vec2::Y * LABEL_LINE_METERS / 2.0;
    let mut line = middle - Vec2::Y * LABEL_LINE_METERS / 2.0;
    let mut texts = Vec::new();
    for name in names.into_iter().rev() {
        texts.push(PlanText::level(name, NAME_HEIGHT_METERS, line));
        line.y -= LABEL_LINE_METERS;
    }
    texts.push(PlanText::level(area, AREA_HEIGHT_METERS, below));
    texts
}

#[derive(Clone, Copy)]
enum Reading {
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

struct Dimension {
    from: Vec2,
    to: Vec2,
    reading: Reading,
}

impl Dimension {
    fn all(house: &House) -> impl Iterator<Item = Self> {
        let of_rooms = (house.rooms.iter()).flat_map(|room| Self::of_room(&room.outline));
        let of_house = house.bounds().map(|walls| {
            let corners = (house.slabs.iter()).flat_map(|slab| slab.outline.points());
            let outer_corner = corners.fold(walls.min, |corner, &point| corner.min(point));
            Self::of_house(walls, outer_corner)
        });
        of_rooms.chain(of_house.into_iter().flatten())
    }

    fn text(&self) -> PlanText {
        let Self { from, to, reading } = *self;
        PlanText {
            text: millimeters(from.distance(to)),
            middle: from.midpoint(to) + reading.text_side() * DIMENSION_TEXT_OFFSET_METERS,
            height_meters: DIMENSION_HEIGHT_METERS,
            yaw: reading.yaw(),
        }
    }

    fn of_house(walls: Rect, outer_corner: Vec2) -> [Self; 2] {
        let line = outer_corner - DIMENSION_OFFSET_METERS;
        [
            Self {
                from: walls.min.with_y(line.y),
                to: walls.max.with_y(line.y),
                reading: Reading::Across,
            },
            Self {
                from: walls.min.with_x(line.x),
                to: walls.max.with_x(line.x),
                reading: Reading::Upwards,
            },
        ]
    }

    fn of_room(outline: &Outline) -> impl Iterator<Item = Self> {
        let inside = |strip: Rect| {
            let line = strip.min.y + ROOM_DIMENSION_INSET_METERS.min(strip.height() / 2.0);
            (strip.min.with_y(line), strip.max.with_y(line))
        };
        let named = outline
            .widest_strip()
            .filter(|strip| strip.height() > NARROWEST_NAMED_STRIP_METERS);
        let width = named.map(inside).map(|(from, to)| Self {
            from,
            to,
            reading: Reading::Across,
        });
        let depth = outline.transposed().widest_strip().map(inside);
        let depth = depth.map(|(from, to)| Self {
            from: from.yx(),
            to: to.yx(),
            reading: Reading::Upwards,
        });
        width.into_iter().chain(depth)
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<PlanStyle>()
        .add_observer(spawn_drawing)
        .add_systems(Update, toggle_style.run_if(input_just_pressed(STYLE_KEY)))
        .add_systems(
            // why: after Update, where the view and style are switched
            PostUpdate,
            aim_at_layers
                .run_if(resource_changed::<View>.or_else(resource_changed::<PlanStyle>))
                .before(VisibilitySystems::VisibilityPropagate),
        );
}

fn spawn_drawing(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) -> Result {
    let Drawing { fills, lines } = Drawing::house(&house)?;
    for (shade, mesh) in fills {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: shade.color(),
                unlit: true,
                ..default()
            })),
            DRAWING_LAYER,
            ChildOf(root.entity),
        ));
    }
    for (pen, lines) in lines {
        commands.spawn((
            Gizmo {
                handle: gizmos.add(lines),
                line_config: GizmoLineConfig {
                    width: pen.width_pixels(),
                    ..default()
                },
                depth_bias: pen.depth_bias(),
            },
            pen.layer(),
            ChildOf(root.entity),
        ));
    }
    Ok(())
}

fn toggle_style(mut style: ResMut<PlanStyle>) {
    *style = style.toggled();
}

fn aim_at_layers(
    view: Res<View>,
    style: Res<PlanStyle>,
    camera: Single<(Entity, &mut Camera)>,
    mut commands: Commands,
) {
    let (entity, mut camera) = camera.into_inner();
    let model = RenderLayers::default();
    // why: tone mapping would turn the white paper gray
    let paper = (Tonemapping::Linear, ClearColorConfig::Custom(PAPER_COLOR));
    let scenery = (Tonemapping::KhronosPbrNeutral, ClearColorConfig::Default);
    let (layers, (tonemapping, background)) = match (*view, *style) {
        (View::Orbit, _) => (model | LAWN_LAYER, scenery),
        (View::Plan, PlanStyle::Drawing) => (DRAWING_LAYER | NOTES_LAYER, paper),
        (View::Plan, PlanStyle::Textured) => (model | NOTES_LAYER, scenery),
    };
    camera.clear_color = background;
    commands.entity(entity).insert((layers, tonemapping));
}

fn name_lines(name: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in name.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= LONGEST_NAME_LINE => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.into()),
        }
    }
    lines
}

fn millimeters(meters: f32) -> String {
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
    fn long_names_wrap_between_words() {
        assert_eq!(
            name_lines("LIVING ROOM AND KITCHEN"),
            ["LIVING ROOM", "AND KITCHEN"]
        );
        assert_eq!(name_lines("TECHNICAL ROOM"), ["TECHNICAL ROOM"]);
    }
}
