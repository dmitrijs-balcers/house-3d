//! Starting scene: a floor grid, a sun, and one sample wall for scale.

use bevy::{light::PointLightShadowMap, prelude::*};

const GRID_CELLS: u32 = 20; // 1 m each
const WALL: Vec3 = Vec3::new(4.0, 2.7, 0.2); // length, height, thickness

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.93, 0.94, 0.95)))
        // Bevy reserves this texture even with no point lights: 24 MB by default.
        .insert_resource(PointLightShadowMap { size: 1 })
        .add_systems(Startup, spawn);
}

fn spawn(
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // A stored gizmo is built once, not every frame.
    let mut grid = GizmoAsset::new();
    grid.grid(
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        UVec2::splat(GRID_CELLS),
        Vec2::ONE,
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
        Mesh3d(meshes.add(Cuboid::from_size(WALL))),
        MeshMaterial3d(materials.add(Color::srgb(0.9, 0.87, 0.8))),
        Transform::from_xyz(0.0, WALL.y / 2.0, 0.0),
    ));
}
