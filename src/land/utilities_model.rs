use crate::{
    geometry::{
        mesh::only_for_drawing,
        outline::{Outline, merged},
        polygon::pairs,
    },
    house::paintable::{Installation, Paintable, WithoutEdges},
    inspect::selection::Deselect,
    installations::{
        equipment::{self, Equipment, Finish},
        overlays::Overlays,
    },
    land::{
        Ground, LandRoot, LandSystems,
        grading::ElevationGrid,
        road::strip_mesh,
        utilities::{self, Connections},
        utilities_plan::{End, Line, Plan},
    },
    view::layers::LAWN_LAYER,
};
use bevy::{
    camera::visibility::VisibilitySystems, light::NotShadowCaster, mesh::MeshMergeError, prelude::*,
};

const WATER_COLOR: Color = Color::srgb(0.1, 0.45, 0.95);
const SEWAGE_COLOR: Color = Color::srgb(0.62, 0.43, 0.25);
const BAND_WIDTH_METERS: f32 = 0.4;
// why: higher than the driveway and the paving, and different so that crossing bands do not flicker
const SEWAGE_LIFT_METERS: f32 = 0.12;
const WATER_LIFT_METERS: f32 = 0.14;
const COVER_TO_STREET_METERS: f32 = 1.5;
// why: on a slope the lower side of a part would hang in the air
const BELOW_GROUND_METERS: f32 = 0.4;

#[derive(Component)]
struct UtilityPart;

#[derive(Component)]
#[require(Visibility)]
struct BuriedPipe;

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            draw.run_if(
                resource_changed_or_removed::<Connections>
                    .or_eager(resource_exists_and_changed::<Ground>),
            )
            .after(utilities::connect)
            .in_set(LandSystems::Drape),
            show_pipes
                .run_if(
                    resource_changed::<Overlays>.or_eager(any_match_filter::<Added<BuriedPipe>>),
                )
                .after(Deselect)
                .after(LandSystems::Drape)
                .before(VisibilitySystems::VisibilityPropagate),
        ),
    );
}

fn show_pipes(overlays: Res<Overlays>, mut pipes: Query<&mut Visibility, With<BuriedPipe>>) {
    let shown = if overlays.are_on(Installation::Plumbing) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut pipes {
        visibility.set_if_neq(shown);
    }
}

fn draw(
    connections: Option<Res<Connections>>,
    ground: Res<Ground>,
    root: Single<Entity, With<LandRoot>>,
    previous: Query<Entity, With<UtilityPart>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) -> Result {
    let (parts, bands) = match connections.as_deref() {
        Some(Connections(Ok(plan))) => (
            surface_parts(plan, &ground.graded)?,
            vec![
                (water_bands(plan, &ground.graded)?, WATER_COLOR),
                (sewage_bands(plan, &ground.graded)?, SEWAGE_COLOR),
            ],
        ),
        Some(Connections(Err(_))) | None => (Equipment::default(), Vec::new()),
    };
    for part in &previous {
        commands.entity(part).despawn();
    }
    let part = || {
        (
            UtilityPart,
            Paintable::Installation(Installation::Plumbing),
            WithoutEdges,
            LAWN_LAYER,
            ChildOf(*root),
        )
    };
    for piece in equipment::pieces(
        [(parts, vec![Transform::IDENTITY])],
        &mut meshes,
        &mut materials,
    ) {
        commands.spawn((part(), piece));
    }
    for (mesh, color) in bands {
        let Some(mesh) = mesh else {
            continue;
        };
        commands.spawn((
            part(),
            BuriedPipe,
            NotShadowCaster,
            Pickable::IGNORE,
            Mesh3d(meshes.add(only_for_drawing(mesh))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                unlit: true,
                ..default()
            })),
        ));
    }
    Ok(())
}

fn water_bands(plan: &Plan, ground: &ElevationGrid) -> Result<Option<Mesh>, MeshMergeError> {
    let routes = plan.water.iter().map(|line| line.route.as_slice());
    merged(routes.map(|route| strip_mesh(route, BAND_WIDTH_METERS, ground, WATER_LIFT_METERS)))
}

fn sewage_bands(plan: &Plan, ground: &ElevationGrid) -> Result<Option<Mesh>, MeshMergeError> {
    let Ok(line) = &plan.sewage else {
        return Ok(None);
    };
    let field = line.field().map(closed).unwrap_or_default();
    let bands = [line.route.as_slice(), line.outflow(), &field];
    merged(
        (bands.into_iter().filter(|band| band.len() > 1))
            .map(|band| strip_mesh(band, BAND_WIDTH_METERS, ground, SEWAGE_LIFT_METERS)),
    )
}

// why: the first side comes twice, so that the band has no gap at the first corner
fn closed(outline: &Outline) -> Vec<Vec2> {
    let points = outline.points();
    points
        .iter()
        .chain(points.iter().take(2))
        .copied()
        .collect()
}

fn surface_parts(plan: &Plan, ground: &ElevationGrid) -> Result<Equipment, MeshMergeError> {
    let mut parts = Equipment::default();
    for (line, lid) in [
        (&plan.water, Finish::BluePlastic),
        (&plan.sewage, Finish::BlackPlastic),
    ] {
        let Ok(line) = line else {
            continue;
        };
        let Some(&end) = line.route.last() else {
            continue;
        };
        match &line.end {
            End::Street { .. } => {
                let at = before_end(line, COVER_TO_STREET_METERS).unwrap_or(end);
                add_cover(&mut parts, lid, ground.on_surface(at, 0.0))?;
            }
            End::Well { .. } => add_well_head(&mut parts, ground.on_surface(end, 0.0))?,
            End::Plant { field, outflow, .. } => {
                add_plant(&mut parts, ground.on_surface(end, 0.0))?;
                let inlet = outflow.last().copied().unwrap_or(end);
                for corner in far_corners(field, inlet) {
                    add_vent(&mut parts, ground.on_surface(corner, 0.0))?;
                }
            }
        }
    }
    Ok(parts)
}

fn before_end(line: &Line, distance: f32) -> Option<Vec2> {
    let (from, end) = pairs(&line.route).last()?;
    Some(end.move_towards(from, distance))
}

fn far_corners(field: &Outline, from: Vec2) -> impl Iterator<Item = Vec2> {
    let mut corners = field.points().to_vec();
    corners.sort_by(|a, b| from.distance(*b).total_cmp(&from.distance(*a)));
    corners.into_iter().take(2)
}

fn upright(
    parts: &mut Equipment,
    finish: Finish,
    at: Vec3,
    [from, to]: [f32; 2],
    radius: f32,
) -> Result<(), MeshMergeError> {
    parts.rod(finish, [at + Vec3::Y * from, at + Vec3::Y * to], radius)
}

fn add_cover(parts: &mut Equipment, lid: Finish, at: Vec3) -> Result<(), MeshMergeError> {
    upright(
        parts,
        Finish::Concrete,
        at,
        [-BELOW_GROUND_METERS, 0.22],
        0.45,
    )?;
    upright(parts, lid, at, [0.0, 0.27], 0.32)
}

fn add_well_head(parts: &mut Equipment, at: Vec3) -> Result<(), MeshMergeError> {
    const SLAB_METERS: f32 = 1.2;
    const SLAB_TOP_METERS: f32 = 0.1;
    let thickness = SLAB_TOP_METERS + BELOW_GROUND_METERS;
    parts.block(
        Finish::Concrete,
        at + Vec3::Y * (SLAB_TOP_METERS - thickness / 2.0),
        Vec3::new(SLAB_METERS, thickness, SLAB_METERS),
    )?;
    upright(parts, Finish::Steel, at, [0.0, 0.6], 0.1)?;
    upright(parts, Finish::BluePlastic, at, [0.6, 0.7], 0.14)
}

fn add_plant(parts: &mut Equipment, at: Vec3) -> Result<(), MeshMergeError> {
    upright(
        parts,
        Finish::AnthraciteShell,
        at,
        [-BELOW_GROUND_METERS, 0.35],
        0.8,
    )?;
    upright(parts, Finish::BlackPlastic, at, [0.35, 0.43], 0.65)
}

fn add_vent(parts: &mut Equipment, at: Vec3) -> Result<(), MeshMergeError> {
    upright(
        parts,
        Finish::WhitePlastic,
        at,
        [-BELOW_GROUND_METERS, 0.7],
        0.055,
    )?;
    upright(parts, Finish::AnthraciteShell, at, [0.7, 0.8], 0.09)
}
