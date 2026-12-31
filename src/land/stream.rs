use crate::{
    geometry::{
        mesh::{grid_triangles, only_for_drawing, triangle_mesh},
        outline,
        polygon::pairs,
    },
    land::{Ground, Land, LandRoot, LandSystems, grading::ElevationGrid, road::strip_rows},
    view::layers::LAWN_LAYER,
};
use bevy::prelude::*;

const WATER: Color = Color::srgb(0.1, 0.14, 0.13);
const WATER_ROUGHNESS: f32 = 0.12;
const DEPTH_METERS: f32 = 0.15;

#[derive(Component)]
struct Streams;

pub fn plugin(app: &mut App) {
    app.add_observer(spawn).add_systems(
        PostUpdate,
        fill_streams
            .run_if(resource_exists_and_changed::<Ground>)
            .in_set(LandSystems::Drape),
    );
}

fn spawn(
    root: On<Add<LandRoot>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    commands.spawn((
        Streams,
        LAWN_LAYER,
        Transform::default(),
        Visibility::default(),
        Pickable::IGNORE,
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: WATER,
            perceptual_roughness: WATER_ROUGHNESS,
            ..default()
        })),
        ChildOf(root.entity),
    ));
}

fn fill_streams(
    land: Res<Land>,
    ground: Res<Ground>,
    streams: Single<Entity, With<Streams>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) -> Result {
    let streams_on_land = land.survey.streams.iter();
    if !(streams_on_land.clone()).any(|stream| ground.has_changed_along(pairs(&stream.line), 0.0)) {
        return Ok(());
    }
    let surfaces =
        streams_on_land.map(|stream| water_mesh(&stream.line, stream.width, &ground.graded));
    if let Some(mesh) = outline::merged(surfaces)? {
        commands
            .entity(*streams)
            .insert(Mesh3d(meshes.add(only_for_drawing(mesh))));
    }
    Ok(())
}

// why: water is level from bank to bank, so the banks cover its sides where the channel is narrower
fn water_mesh(line: &[Vec2], width: f32, ground: &ElevationGrid) -> Mesh {
    let rows = strip_rows(line, width);
    let positions: Vec<Vec3> = rows
        .iter()
        .flat_map(|&(left, right)| {
            let level = ground.height(left.midpoint(right)) + DEPTH_METERS;
            [left, right].map(|side| side.extend(level).xzy())
        })
        .collect();
    let row_count = u32::try_from(rows.len()).unwrap_or_default();
    triangle_mesh(positions, grid_triangles(row_count, 2)).with_computed_smooth_normals()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::grading::sloping_ground;

    #[test]
    fn water_faces_up_and_is_level_from_bank_to_bank() {
        let line = [Vec2::new(3.0, -10.0), Vec2::new(3.0, 10.0)];
        let mesh = water_mesh(&line, 4.0, &sloping_ground(0.5));
        let level = sloping_ground(0.5).height(line[0]) + DEPTH_METERS;
        for triangle in mesh.triangles().unwrap() {
            assert!(triangle.normal().unwrap().abs_diff_eq(Vec3::Y, 1e-3));
            for corner in triangle.vertices {
                assert!((corner.y - level).abs() < 1e-3, "{corner}");
            }
        }
    }
}
