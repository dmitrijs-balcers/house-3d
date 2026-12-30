use crate::{
    geometry::{
        mesh::{grid_triangles, only_for_drawing, triangle_mesh},
        outline::points_along,
    },
    inspect::reveal::Reveal,
    land::{
        Ground, Land, LandRoot, LandSystems,
        grading::{Earthworks, ElevationGrid},
        road,
        site::{HousePlace, Site},
    },
    surfaces::surface::{Surface, Surfaces},
    view::{
        camera::{Orbit, View},
        layers::LAWN_LAYER,
    },
};
use bevy::{
    camera::visibility::RenderLayers,
    picking::{
        PickingSystems,
        backend::{HitData, PointerHits, ray::RayMap},
    },
    prelude::*,
    window::RequestRedraw,
};

const BOUNDARY_COLOR: Color = Color::srgb(0.85, 0.1, 0.1);
const ROAD_ACCESS_COLOR: Color = Color::srgb(0.1, 0.35, 0.95);
const BOUNDARY_WIDTH_PIXELS: f32 = 3.0;
const BOUNDARY_SPACING_METERS: f32 = 0.5;
const BOUNDARY_LIFT_METERS: f32 = 0.15;
// why: the access lies on the boundary, and equal heights would hide it
const ROAD_ACCESS_LIFT_METERS: f32 = 0.3;
// why: Bevy gives hits on meshes the order of the camera, and only equal orders are compared by depth
const MESH_HIT_ORDER: f32 = 0.0;

#[derive(Component)]
struct Terrain;

#[derive(Component)]
pub(super) struct Boundary;

pub fn plugin(app: &mut App) {
    app.add_observer(spawn)
        .add_systems(
            PreUpdate,
            find_mouse
                .run_if(resource_equals(View::Orbit))
                .run_if(resource_exists::<HousePlace>)
                .in_set(PickingSystems::Backend),
        )
        .add_systems(
            PostUpdate,
            (
                move_land
                    .run_if(resource_exists_and_changed::<HousePlace>)
                    .after(LandSystems::Place)
                    .before(TransformSystems::Propagate),
                grade.in_set(LandSystems::Grade),
                (drape_terrain, drape_boundary)
                    .run_if(resource_exists_and_changed::<Ground>)
                    .in_set(LandSystems::Drape),
                show_boundary.after(Reveal),
            ),
        );
}

fn spawn(root: On<Add<LandRoot>>, surfaces: Res<Surfaces>, mut commands: Commands) {
    commands.spawn((
        Terrain,
        LAWN_LAYER,
        Transform::default(),
        Visibility::default(),
        surfaces.material(Surface::Grass),
        // why: finding the mouse among all its triangles would slow down every movement, so find_mouse does it
        Pickable::IGNORE,
        ChildOf(root.entity),
    ));
    commands.spawn((
        Boundary,
        LAWN_LAYER,
        Transform::default(),
        ChildOf(root.entity),
    ));
}

// why: the ground must catch the mouse, or clicks on grass would reach the foundation below it
fn find_mouse(
    rays: Res<RayMap>,
    place: Res<HousePlace>,
    ground: Res<Ground>,
    land: Single<(Entity, &InheritedVisibility), With<LandRoot>>,
    mut hits: MessageWriter<PointerHits>,
) {
    let (land, visibility) = *land;
    if !visibility.get() {
        return;
    }
    for (id, &ray) in rays.iter() {
        let hit = place
            .ground_hit(ray, &ground.graded)
            .filter(|hit| ground.graded.area().contains(hit.xz()))
            .map(|hit| place.to_house() * hit);
        if let Some(hit) = hit {
            let depth = ray.origin.distance(hit);
            let data = HitData::new(id.camera, depth, Some(hit), None);
            let picks = vec![(land, data)];
            hits.write(PointerHits::new(id.pointer, picks, MESH_HIT_ORDER));
        }
    }
}

// why: Bevy draws lines even when their parent is hidden
fn show_boundary(
    land: Single<&Visibility, (With<LandRoot>, Changed<Visibility>)>,
    boundary: Single<Entity, With<Boundary>>,
    mut commands: Commands,
) {
    let layer = match **land {
        Visibility::Hidden => RenderLayers::none(),
        Visibility::Inherited | Visibility::Visible => LAWN_LAYER,
    };
    commands.entity(*boundary).insert(layer);
}

// why: the house is fixed, so the camera moves with the land to make the house seem to move
fn move_land(
    place: Res<HousePlace>,
    view: Res<View>,
    mut previous: Local<Option<Isometry3d>>,
    land: Single<(&mut Transform, Ref<LandRoot>)>,
    camera: Single<(&mut Orbit, &mut Transform), Without<LandRoot>>,
) {
    let (mut land, root) = land.into_inner();
    let to_house = place.to_house();
    *land = Transform::from_isometry(to_house);
    if let Some(previous) = previous.replace(to_house)
        && *view == View::Orbit
        && !root.is_added()
    {
        let (mut orbit, mut transform) = camera.into_inner();
        orbit.carry(to_house * previous.inverse());
        *transform = orbit.transform(*view);
    }
}

fn grade(
    land: Res<Land>,
    site: Res<Site>,
    place: Res<HousePlace>,
    mut ground: ResMut<Ground>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let works = Earthworks {
        pad: place.pad.clone(),
        driveway: road::driveway_to_house(&land, site.driveway_entry, &place.pad, &ground.natural),
    };
    if ground.works.as_ref() == Some(&works) {
        return;
    }
    ground.graded = ground.natural.graded(&works);
    ground.soil = ground.natural.soil_moved_to(&ground.graded);
    ground.works = Some(works);
    redraw.write(RequestRedraw);
}

fn drape_terrain(
    ground: Res<Ground>,
    terrain: Single<Entity, With<Terrain>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let mesh = Surface::Grass.wrap_from_above(terrain_mesh(&ground.graded));
    commands
        .entity(*terrain)
        .insert(Mesh3d(meshes.add(only_for_drawing(mesh))));
}

fn terrain_mesh(ground: &ElevationGrid) -> Mesh {
    let size = ground.size();
    let mut triangles = grid_triangles(size.y, size.x);
    // why: rows run to the south, so the other winding faces up
    triangles.reverse();
    let normals: Vec<Vec3> = ground.normals().collect();
    triangle_mesh(ground.nodes().collect(), triangles)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

fn drape_boundary(
    land: Res<Land>,
    ground: Res<Ground>,
    boundary: Single<Entity, With<Boundary>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut commands: Commands,
) {
    let mut lines = GizmoAsset::new();
    let mut drape = |(from, to), lift: f32, color: Color| {
        let points = points_along(from, to, BOUNDARY_SPACING_METERS)
            .map(|point| ground.graded.on_surface(point, lift));
        lines.linestrip(points, color);
    };
    for side in land.parcel.sides() {
        drape(side, BOUNDARY_LIFT_METERS, BOUNDARY_COLOR);
    }
    for &edge in &land.survey.road_edges {
        drape(edge, ROAD_ACCESS_LIFT_METERS, ROAD_ACCESS_COLOR);
    }
    commands.entity(*boundary).insert(Gizmo {
        handle: gizmos.add(lines),
        line_config: GizmoLineConfig {
            width: BOUNDARY_WIDTH_PIXELS,
            ..default()
        },
        ..default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::grading::sloping_ground;

    #[test]
    fn terrain_faces_up_along_the_slope() {
        let ground = sloping_ground(0.5);
        let mesh = terrain_mesh(&ground);
        let expected = Vec3::new(-0.5, 1.0, 0.0).normalize();
        for triangle in mesh.triangles().unwrap() {
            assert!(triangle.normal().unwrap().abs_diff_eq(expected, 1e-3));
        }
        for normal in ground.normals() {
            assert!(normal.abs_diff_eq(expected, 1e-3));
        }
    }
}
