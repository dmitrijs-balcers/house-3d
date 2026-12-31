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

// why: a chunk is 32 m wide, so an edit rebuilds a few of them, and the camera and the sun skip those out of sight
const CHUNK_CELLS: u16 = 64;

#[derive(Component)]
struct TerrainChunk {
    nodes: URect,
}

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
                    .before(LandSystems::Grade),
                grade.in_set(LandSystems::Grade),
                (drape_terrain, drape_boundary)
                    .run_if(resource_exists_and_changed::<Ground>)
                    .in_set(LandSystems::Drape),
                show_boundary.after(Reveal),
            ),
        );
}

fn spawn(
    root: On<Add<LandRoot>>,
    ground: Res<Ground>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
) {
    for nodes in chunks(&ground.graded) {
        commands.spawn((
            TerrainChunk { nodes },
            LAWN_LAYER,
            Transform::default(),
            Visibility::default(),
            surfaces.material(Surface::Grass),
            // why: finding the mouse among all its triangles would slow down every movement, so find_mouse does it
            Pickable::IGNORE,
            ChildOf(root.entity),
        ));
    }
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
    // why: every write makes Bevy update the thousands of children of the land
    land.set_if_neq(Transform::from_isometry(to_house));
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
    ground.regrade(works);
    redraw.write(RequestRedraw);
}

fn drape_terrain(
    ground: Res<Ground>,
    chunks: Query<(Entity, &TerrainChunk)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    for (entity, chunk) in &chunks {
        if has_changed(&ground, chunk.nodes) {
            let mesh = chunk_mesh(&ground.graded, chunk.nodes);
            commands
                .entity(entity)
                .insert(Mesh3d(meshes.add(only_for_drawing(mesh))));
        }
    }
}

// why: neighboring chunks share the nodes on their border, so no crack can open between them
fn chunks(ground: &ElevationGrid) -> impl Iterator<Item = URect> {
    let last = ground.whole().max;
    let corners = |end: u32| (0..end).step_by(CHUNK_CELLS.into());
    corners(last.y)
        .flat_map(move |row| corners(last.x).map(move |column| UVec2::new(column, row)))
        .map(move |corner| URect::from_corners(corner, (corner + u32::from(CHUNK_CELLS)).min(last)))
}

fn has_changed(ground: &Ground, chunk: URect) -> bool {
    ground.has_changed_in(ground.graded.area_of(chunk))
}

fn chunk_mesh(ground: &ElevationGrid, chunk: URect) -> Mesh {
    let size = chunk.size() + 1;
    let mut triangles = grid_triangles(size.y, size.x);
    // why: rows run to the south, so the other winding faces up
    triangles.reverse();
    let normals: Vec<Vec3> = ground.normals(chunk).collect();
    let mesh = triangle_mesh(ground.nodes(chunk).collect(), triangles)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    Surface::Grass.wrap_from_above(mesh)
}

fn drape_boundary(
    land: Res<Land>,
    ground: Res<Ground>,
    boundary: Single<Entity, With<Boundary>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut commands: Commands,
) {
    let sides = || {
        let edges = land.survey.road_edges.iter().copied();
        land.parcel.sides().chain(edges)
    };
    if !ground.has_changed_along(sides(), 0.0) {
        return;
    }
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
    use crate::{
        geometry::outline::rectangle,
        land::grading::{Pad, sloping_ground},
    };

    fn works(middle: Vec2) -> Earthworks {
        Earthworks {
            pad: Pad {
                outlines: vec![rectangle(middle - 3.0, middle + 3.0)],
                level: 11.0,
            },
            driveway: None,
        }
    }

    fn vertices(mesh: &Mesh) -> Vec<Vec<u8>> {
        let mut vertices = vec![Vec::new(); mesh.count_vertices()];
        for (attribute, values) in mesh.attributes() {
            let size = usize::try_from(attribute.format.size()).unwrap();
            for (vertex, value) in vertices.iter_mut().zip(values.get_bytes().chunks(size)) {
                vertex.extend(value);
            }
        }
        vertices
    }

    #[test]
    fn terrain_faces_up_along_the_slope() {
        let ground = sloping_ground(0.5);
        let expected = Vec3::new(-0.5, 1.0, 0.0).normalize();
        for chunk in chunks(&ground) {
            for triangle in chunk_mesh(&ground, chunk).triangles().unwrap() {
                assert!(triangle.normal().unwrap().abs_diff_eq(expected, 1e-3));
            }
            for normal in ground.normals(chunk) {
                assert!(normal.abs_diff_eq(expected, 1e-3));
            }
        }
    }

    #[test]
    fn chunks_together_have_the_triangles_and_vertices_of_the_whole_terrain() {
        // why: the pad lies across the corner where four chunks meet
        let ground = sloping_ground(0.1)
            .refined()
            .graded(&works(Vec2::splat(-8.0)));
        let whole = ground.whole();
        let whole_vertices = vertices(&chunk_mesh(&ground, whole));
        let mut cells = 0;
        for chunk in chunks(&ground) {
            let mesh = chunk_mesh(&ground, chunk);
            let columns = chunk.width() + 1;
            for (number, vertex) in (0..).zip(vertices(&mesh)) {
                let node = chunk.min + UVec2::new(number % columns, number / columns);
                let index = node.y * (whole.width() + 1) + node.x;
                assert_eq!(vertex, whole_vertices[index as usize], "{node}");
            }
            cells += chunk.size().element_product();
        }
        assert_eq!(chunks(&ground).count(), 9);
        assert_eq!(cells, whole.size().element_product());
    }

    #[test]
    fn an_edit_rebuilds_exactly_the_chunks_whose_vertices_change() {
        let mut ground = Ground::new(sloping_ground(0.0).refined());
        ground.regrade(works(Vec2::splat(-30.0)));
        let chunks: Vec<URect> = chunks(&ground.graded).collect();
        assert!(chunks.iter().all(|&chunk| has_changed(&ground, chunk)));

        // why: the second bank ends right on the border, where the heights stay and only the slopes change
        for (middle, rebuilt) in [
            (Vec2::new(-24.0, -30.0), 1),
            (Vec2::new(-14.0, -24.0), 2),
            (Vec2::new(-8.0, -8.0), 4),
            (Vec2::new(8.0, 8.0), 4),
        ] {
            let before: Vec<Mesh> = (chunks.iter())
                .map(|&chunk| chunk_mesh(&ground.graded, chunk))
                .collect();
            ground.regrade(works(middle));
            for (&chunk, before) in chunks.iter().zip(&before) {
                let is_different = vertices(&chunk_mesh(&ground.graded, chunk)) != vertices(before);
                assert_eq!(
                    has_changed(&ground, chunk),
                    is_different,
                    "{middle} {chunk:?}"
                );
            }
            let count = chunks.iter().filter(|&&chunk| has_changed(&ground, chunk));
            assert_eq!(count.count(), rebuilt, "{middle}");
        }
    }

    #[test]
    fn roads_beyond_the_survey_follow_its_edge() {
        let mut ground = Ground::new(sloping_ground(0.0).refined());
        ground.regrade(works(Vec2::ZERO));
        ground.regrade(works(Vec2::new(38.0, 0.0)));
        let road = |y| std::iter::once((Vec2::new(60.0, y), Vec2::new(70.0, y)));
        assert!(ground.has_changed_along(road(0.0), 1.0));
        assert!(!ground.has_changed_along(road(20.0), 1.0));
    }
}
