use crate::{
    geometry::{
        outline::{self, Outline},
        polygon::sides,
    },
    land::{Ground, Land, LandRoot, LandSystems, grading::ElevationGrid, survey::Building},
    surfaces::surface::matte,
    view::layers::LAWN_LAYER,
};
use bevy::prelude::*;

const BLOCK_COLOR: Color = Color::srgb(0.78, 0.78, 0.78);
const FOOT_SPACING_METERS: f32 = 0.5;

#[derive(Component)]
struct Neighbors;

pub fn plugin(app: &mut App) {
    app.add_observer(spawn).add_systems(
        PostUpdate,
        stand_on_ground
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
        Neighbors,
        LAWN_LAYER,
        Transform::default(),
        Visibility::default(),
        MeshMaterial3d(materials.add(matte(BLOCK_COLOR, 0.9))),
        ChildOf(root.entity),
    ));
}

fn stand_on_ground(
    land: Res<Land>,
    ground: Res<Ground>,
    neighbors: Single<Entity, With<Neighbors>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) -> Result {
    let buildings = land.survey.buildings.iter();
    if !(buildings.clone()).any(|building| ground.has_changed_along(sides(&building.outline), 0.0))
    {
        return Ok(());
    }
    let blocks = buildings.filter_map(|building| block(building, &ground.graded));
    if let Some(mesh) = outline::merged(blocks)? {
        commands.entity(*neighbors).insert(Mesh3d(meshes.add(mesh)));
    }
    Ok(())
}

fn block(building: &Building, ground: &ElevationGrid) -> Option<Mesh> {
    let outline = Outline::try_from(building.outline.clone()).ok()?;
    let foot = lowest_ground(&outline, ground)?;
    let top = Vec3::Y * (foot + building.height);
    Some(outline.solid_mesh_below(building.height).translated_by(top))
}

fn lowest_ground(outline: &Outline, ground: &ElevationGrid) -> Option<f32> {
    outline
        .points_around(FOOT_SPACING_METERS)
        .map(|point| ground.height(point))
        .reduce(f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::grading::sloping_ground;
    use bevy::camera::primitives::MeshAabb;

    #[test]
    fn block_stands_on_the_lowest_ground_under_it() {
        let building = Building {
            outline: [(10.0, 0.0), (20.0, 0.0), (20.0, 5.0), (10.0, 5.0)]
                .map(Vec2::from)
                .to_vec(),
            height: 6.0,
        };
        let block = block(&building, &sloping_ground(0.1)).unwrap();
        let bounds = block.get_aabb().unwrap();
        let (low, high) = (Vec3::from(bounds.min()), Vec3::from(bounds.max()));
        assert!(low.abs_diff_eq(Vec3::new(10.0, 11.0, 0.0), 1e-3), "{low}");
        assert!(high.abs_diff_eq(Vec3::new(20.0, 17.0, 5.0), 1e-3), "{high}");
    }
}
