use bevy::{light::PointLightShadowMap, prelude::*};

const GRID_CELLS: u32 = 20;
const GRID_CELL_METERS: f32 = 1.0;
const WALL_LENGTH: f32 = 4.0;
const WALL_HEIGHT: f32 = 2.7;
const WALL_THICKNESS: f32 = 0.2;

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.93, 0.94, 0.95)))
        // why: Bevy reserves 24 MB for this texture even with no point lights
        .insert_resource(PointLightShadowMap { size: 1 })
        .add_systems(Startup, spawn);
}

fn spawn(
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // why: a stored gizmo is built once, not every frame
    let mut grid = GizmoAsset::new();
    grid.grid(
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        UVec2::splat(GRID_CELLS),
        Vec2::splat(GRID_CELL_METERS),
        Color::srgb(0.7, 0.72, 0.75),
    )
    .outer_edges();
    commands.spawn(Gizmo {
        handle: gizmos.add(grid),
        line_config: GizmoLineConfig {
            width: 1.0,
            ..default()
        },
        ..default()
    });

    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(3.0, 8.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(WALL_LENGTH, WALL_HEIGHT, WALL_THICKNESS))),
        MeshMaterial3d(materials.add(Color::srgb(0.9, 0.87, 0.8))),
        Transform::from_xyz(0.0, WALL_HEIGHT / 2.0, 0.0),
    ));
}
