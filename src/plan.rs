use crate::{
    drawing::{self, Dimension, Drawing, Lettering, Pen, Reading, Shade, Sheet},
    geometry::outline::Outline,
    house::{
        House, HouseRoot,
        fixture::Fixture,
        opening::{Hole, Opening},
        roof::Roof,
        room::Room,
        slab::Slab,
        wall::Wall,
    },
    installations::{electrics_plan, heat_pump::HeatPump},
    surfaces::surface::Surface,
    view::{
        camera::{PlanStyle, View},
        layers::{DRAWING_LAYER, ELEVATION_LAYER, LAWN_LAYER, NOTES_LAYER},
    },
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    core_pipeline::tonemapping::Tonemapping,
    input::common_conditions::input_just_pressed,
    prelude::*,
};

const STYLE_KEY: KeyCode = KeyCode::KeyT;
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
const DIMENSION_OFFSET_METERS: f32 = 0.8;
const ROOM_DIMENSION_INSET_METERS: f32 = 0.35;
// why: in a narrower strip the dimension would run through the room name
const NARROWEST_NAMED_STRIP_METERS: f32 = 1.4;

fn draw_house(house: &House) -> Drawing {
    let mut drawing = Drawing::default();
    for slab in &house.slabs {
        draw_slab(&mut drawing, slab);
    }
    for room in &house.rooms {
        drawing.fill(Shade::Floor, FLOOR_LEVEL_METERS, &room.outline);
        for line in label(room) {
            drawing.text(Pen::Label, line);
        }
    }
    for fixture in &house.fixtures {
        draw_fixture(&mut drawing, fixture);
    }
    for (level, footprint) in house.heat_pump.iter().flat_map(HeatPump::footprints) {
        drawing.shape(Shade::Paper, level, &footprint);
    }
    if let Some(ventilation) = &house.ventilation {
        let (level, footprint) = ventilation.footprint();
        drawing.shape(Shade::Paper, level, &footprint);
    }
    if let Some(plumbing) = &house.plumbing {
        let (level, footprint) = plumbing.footprint();
        drawing.shape(Shade::Paper, level, &footprint);
    }
    for wall in &house.walls {
        draw_wall(&mut drawing, wall, &house.roofs);
    }
    if let Some(electrics) = &house.electrics {
        drawing.shape(
            Shade::Paper,
            WALL_LEVEL_METERS,
            &electrics.board_footprint(),
        );
        for (from, to) in electrics_plan::symbols(electrics) {
            drawing.line(Pen::Edge, WALL_LEVEL_METERS, from, to);
        }
    }
    for fence in &house.fences {
        drawing.shape(Shade::Paper, WALL_LEVEL_METERS, &fence.footprint());
    }
    for post in &house.posts {
        let footprint = post.footprint();
        drawing.shape(Shade::Paper, WALL_LEVEL_METERS, &footprint);
        if let &[a, b, c, d] = footprint.points() {
            drawing.line(Pen::Edge, WALL_LEVEL_METERS, a, c);
            drawing.line(Pen::Edge, WALL_LEVEL_METERS, b, d);
        }
    }
    for dimension in dimensions(house) {
        drawing.dimension(&dimension);
    }
    drawing
}

fn draw_slab(drawing: &mut Drawing, slab: &Slab) {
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
        drawing.line(Pen::Hatch, slab.top, from, to);
    }
    drawing.shape(Shade::Paper, slab.top, &slab.outline);
}

fn draw_fixture(drawing: &mut Drawing, fixture: &Fixture) {
    let view = fixture.top_view();
    let top = view
        .faces
        .iter()
        .map(|(level, _)| *level)
        .fold(0.0, f32::max);
    for (level, face) in &view.faces {
        drawing.shape(Shade::Paper, *level, face);
    }
    for (from, to) in view.strokes {
        drawing.line(Pen::Edge, top, from, to);
    }
}

fn draw_wall(drawing: &mut Drawing, wall: &Wall, roofs: &[Roof]) {
    let openings = wall.check_openings(roofs).fitting;
    for solid in wall.solid_footprints(&openings) {
        drawing.fill(Shade::Wall, WALL_LEVEL_METERS, &solid);
    }
    for opening in openings {
        let hole = opening.hole();
        let footprint = wall.footprint_between(hole.left, hole.right);
        match opening {
            Opening::Window { columns, .. } => {
                drawing.shape(Shade::Paper, WALL_LEVEL_METERS, &footprint);
                draw_panes(drawing, wall, &hole, columns);
            }
            Opening::Door { .. } | Opening::Gap { .. } => {
                drawing.fill(Shade::Floor, FLOOR_LEVEL_METERS, &footprint);
            }
        }
        if let Some(swing) = opening.swing(wall.thickness()) {
            let on_plan = |point: Vec2| wall.plan_point(point.x, point.y);
            drawing.line(
                Pen::Edge,
                WALL_LEVEL_METERS,
                on_plan(swing.hinge),
                on_plan(swing.open),
            );
            for (from, to) in swing.arc().zip(swing.arc().skip(1)) {
                drawing.line(Pen::Edge, WALL_LEVEL_METERS, on_plan(from), on_plan(to));
            }
        }
    }
}

fn draw_panes(drawing: &mut Drawing, wall: &Wall, hole: &Hole, columns: u8) {
    let half_glass = GLASS_LINE_SPACING_METERS / 2.0;
    for side in [-half_glass, half_glass] {
        let (from, to) = (
            wall.plan_point(hole.left, side),
            wall.plan_point(hole.right, side),
        );
        drawing.line(Pen::Edge, WALL_LEVEL_METERS, from, to);
    }
    let half_wall = wall.thickness() / 2.0;
    for x in hole.column_borders(columns) {
        let (from, to) = (
            wall.plan_point(x, -half_wall),
            wall.plan_point(x, half_wall),
        );
        drawing.line(Pen::Edge, WALL_LEVEL_METERS, from, to);
    }
}

pub(crate) fn texts(house: &House) -> impl Iterator<Item = Lettering> {
    let names = house.rooms.iter().flat_map(label);
    names.chain(dimensions(house).map(|dimension| dimension.text()))
}

fn label(room: &Room) -> Vec<Lettering> {
    let Some(middle) = room.outline.label_point() else {
        return Vec::new();
    };
    let names = name_lines(&room.name.to_uppercase());
    let area = format!("{:.1} m2", room.outline.area());
    let below = middle + Vec2::Y * LABEL_LINE_METERS / 2.0;
    let mut line = middle - Vec2::Y * LABEL_LINE_METERS / 2.0;
    let mut texts = Vec::new();
    for name in names.into_iter().rev() {
        texts.push(Lettering::level(name, NAME_HEIGHT_METERS, line));
        line.y -= LABEL_LINE_METERS;
    }
    texts.push(Lettering::level(area, AREA_HEIGHT_METERS, below));
    texts
}

fn dimensions(house: &House) -> impl Iterator<Item = Dimension> {
    let of_rooms = (house.rooms.iter()).flat_map(|room| room_dimensions(&room.outline));
    let of_house = house.bounds().map(|walls| {
        let corners = (house.slabs.iter()).flat_map(|slab| slab.outline.points());
        let outer_corner = corners.fold(walls.min, |corner, &point| corner.min(point));
        house_dimensions(walls, outer_corner)
    });
    of_rooms.chain(of_house.into_iter().flatten())
}

fn house_dimensions(walls: Rect, outer_corner: Vec2) -> [Dimension; 2] {
    let line = outer_corner - DIMENSION_OFFSET_METERS;
    [
        Dimension {
            from: walls.min.with_y(line.y),
            to: walls.max.with_y(line.y),
            reading: Reading::Across,
        },
        Dimension {
            from: walls.min.with_x(line.x),
            to: walls.max.with_x(line.x),
            reading: Reading::Upwards,
        },
    ]
}

fn room_dimensions(outline: &Outline) -> impl Iterator<Item = Dimension> {
    let inside = |strip: Rect| {
        let line = strip.min.y + ROOM_DIMENSION_INSET_METERS.min(strip.height() / 2.0);
        (strip.min.with_y(line), strip.max.with_y(line))
    };
    let named = outline
        .widest_strip()
        .filter(|strip| strip.height() > NARROWEST_NAMED_STRIP_METERS);
    let width = named.map(inside).map(|(from, to)| Dimension {
        from,
        to,
        reading: Reading::Across,
    });
    let depth = outline.transposed().widest_strip().map(inside);
    let depth = depth.map(|(from, to)| Dimension {
        from: from.yx(),
        to: to.yx(),
        reading: Reading::Upwards,
    });
    width.into_iter().chain(depth)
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
    drawing::spawn(
        draw_house(&house),
        Sheet::Plan,
        root.entity,
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut gizmos,
    )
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
    let paper = (
        Tonemapping::Linear,
        ClearColorConfig::Custom(Shade::Paper.color()),
    );
    let scenery = (Tonemapping::KhronosPbrNeutral, ClearColorConfig::Default);
    let (layers, (tonemapping, background)) = match (*view, *style) {
        (View::Orbit, _) => (model | LAWN_LAYER, scenery),
        (View::Plan, PlanStyle::Drawing) => (DRAWING_LAYER | NOTES_LAYER, paper),
        (View::Plan, PlanStyle::Textured) => (model | NOTES_LAYER, scenery),
        (View::Wall { .. }, _) => (ELEVATION_LAYER, paper),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_wrap_between_words() {
        assert_eq!(
            name_lines("LIVING ROOM AND KITCHEN"),
            ["LIVING ROOM", "AND KITCHEN"]
        );
        assert_eq!(name_lines("TECHNICAL ROOM"), ["TECHNICAL ROOM"]);
    }
}
