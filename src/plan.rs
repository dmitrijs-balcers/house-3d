use crate::{
    camera::View,
    house::{House, HouseRoot},
    room::Room,
};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

const INK_COLOR: Color = Color::srgb(0.12, 0.12, 0.14);
const LINE_WIDTH_PIXELS: f32 = 1.5;
const IN_FRONT_OF_EVERYTHING: f32 = -1.0;
const TEXT_HEIGHT_METERS: f32 = 0.18;
const HALF_LINE_SPACING_METERS: f32 = 0.16;
const DIMENSION_OFFSET_METERS: f32 = 1.0;
const DIMENSION_TEXT_OFFSET_METERS: f32 = 0.25;
const EXTENSION_GAP_METERS: f32 = 0.1;
const EXTENSION_OVERSHOOT_METERS: f32 = 0.15;
const HALF_TICK_METERS: f32 = 0.15;

struct Dimension {
    from: Vec2,
    to: Vec2,
    outward: Vec2,
    text_yaw: f32,
}

impl Dimension {
    fn overall(walls: Rect) -> [Self; 2] {
        let width = Self {
            from: walls.min,
            to: Vec2::new(walls.max.x, walls.min.y),
            outward: Vec2::NEG_Y,
            text_yaw: 0.0,
        };
        let depth = Self {
            from: walls.min,
            to: Vec2::new(walls.min.x, walls.max.y),
            outward: Vec2::NEG_X,
            text_yaw: FRAC_PI_2,
        };
        [width, depth]
    }

    fn draw(&self, drawing: &mut GizmoAsset) {
        let line_offset = self.outward * DIMENSION_OFFSET_METERS;
        let tick = (self.outward + (self.to - self.from).normalize_or_zero()).normalize_or_zero()
            * HALF_TICK_METERS;
        draw_line(drawing, self.from + line_offset, self.to + line_offset);
        for corner in [self.from, self.to] {
            draw_line(
                drawing,
                corner + self.outward * EXTENSION_GAP_METERS,
                corner + line_offset + self.outward * EXTENSION_OVERSHOOT_METERS,
            );
            draw_line(
                drawing,
                corner + line_offset - tick,
                corner + line_offset + tick,
            );
        }
        let middle = self.from.midpoint(self.to);
        draw_text(
            drawing,
            middle + line_offset + self.outward * DIMENSION_TEXT_OFFSET_METERS,
            self.text_yaw,
            &format!("{:.2}", self.from.distance(self.to)),
        );
    }
}

#[derive(Component)]
struct PlanDrawing(Handle<GizmoAsset>);

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_drawing)
        // why: after Update, where the view is switched
        .add_systems(PostUpdate, switch_drawing.run_if(resource_changed::<View>));
}

fn spawn_drawing(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    view: Res<View>,
    mut commands: Commands,
    mut assets: ResMut<Assets<GizmoAsset>>,
) {
    let mut drawing = GizmoAsset::new();
    for room in &house.rooms {
        draw_label(&mut drawing, room);
    }
    for dimension in house.bounds().into_iter().flat_map(Dimension::overall) {
        dimension.draw(&mut drawing);
    }
    let drawing = PlanDrawing(assets.add(drawing));
    let mut entity = commands.spawn((Transform::default(), ChildOf(root.entity)));
    show_in(*view, &drawing, &mut entity);
    entity.insert(drawing);
}

fn switch_drawing(
    view: Res<View>,
    drawings: Query<(Entity, &PlanDrawing)>,
    mut commands: Commands,
) {
    for (entity, drawing) in &drawings {
        show_in(*view, drawing, &mut commands.entity(entity));
    }
}

// why: Bevy draws stored gizmos even when their entity is hidden
fn show_in(view: View, drawing: &PlanDrawing, entity: &mut EntityCommands) {
    match view {
        View::Orbit => entity.remove::<Gizmo>(),
        View::Plan => entity.insert(Gizmo {
            handle: drawing.0.clone(),
            line_config: GizmoLineConfig {
                width: LINE_WIDTH_PIXELS,
                ..default()
            },
            depth_bias: IN_FRONT_OF_EVERYTHING,
        }),
    };
}

fn draw_label(drawing: &mut GizmoAsset, room: &Room) {
    if room.outline.check().is_err() {
        return;
    }
    let Some(middle) = room.outline.label_point() else {
        return;
    };
    let half_line = Vec2::Y * HALF_LINE_SPACING_METERS;
    let area = format!("{:.1} m2", room.outline.area());
    draw_text(drawing, middle - half_line, 0.0, &room.name);
    draw_text(drawing, middle + half_line, 0.0, &area);
}

fn draw_line(drawing: &mut GizmoAsset, from: Vec2, to: Vec2) {
    drawing.line(on_floor(from), on_floor(to), INK_COLOR);
}

fn draw_text(drawing: &mut GizmoAsset, middle: Vec2, yaw: f32, text: &str) {
    let lying_flat = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-FRAC_PI_2);
    drawing.text(
        Isometry3d::new(on_floor(middle), lying_flat),
        text,
        TEXT_HEIGHT_METERS,
        Vec2::ZERO,
        INK_COLOR,
    );
}

fn on_floor(point: Vec2) -> Vec3 {
    Vec3::new(point.x, 0.0, point.y)
}
