use bevy::{light::PointLightShadowMap, prelude::*};

const GRID_CELLS: u32 = 20;
const GRID_CELL_METERS: f32 = 1.0;
const GROUND_HEIGHT_METERS: f32 = -0.3;
// why: Bevy's default of 80 leaves walls facing away from the light almost black
const AMBIENT_BRIGHTNESS: f32 = 400.0;

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.93, 0.94, 0.95)))
        .insert_resource(GlobalAmbientLight {
            brightness: AMBIENT_BRIGHTNESS,
            ..default()
        })
        // why: Bevy reserves 24 MB for this texture even with no point lights
        .insert_resource(PointLightShadowMap { size: 1 })
        .add_systems(Startup, spawn);
}

fn spawn(mut commands: Commands, mut gizmos: ResMut<Assets<GizmoAsset>>) {
    // why: a stored gizmo is built once, not every frame
    let mut grid = GizmoAsset::new();
    grid.grid(
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        UVec2::splat(GRID_CELLS),
        Vec2::splat(GRID_CELL_METERS),
        Color::srgb(0.7, 0.72, 0.75),
    )
    .outer_edges();
    commands.spawn((
        Gizmo {
            handle: gizmos.add(grid),
            line_config: GizmoLineConfig {
                width: 1.0,
                ..default()
            },
            ..default()
        },
        Transform::from_xyz(0.0, GROUND_HEIGHT_METERS, 0.0),
    ));

    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(3.0, 8.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}
