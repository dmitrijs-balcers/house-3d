use crate::{
    geometry::{
        mesh::{grid_triangles, only_for_drawing, triangle_mesh},
        outline::{self, Outline, points_along},
        placement::at_level,
        polygon::{nearest_on_side, pairs},
    },
    land::{
        Ground, Land, LandRoot, LandSystems,
        grading::{Driveway, ElevationGrid, Pad},
        survey::Road,
    },
    surfaces::surface::{Surface, Surfaces, matte},
    view::layers::LAWN_LAYER,
};
use bevy::prelude::*;

const ASPHALT: Color = Color::srgb(0.2, 0.2, 0.21);
const DRIVEWAY_WIDTH_METERS: f32 = 3.5;
// why: a road farther from the parcel is not the one that the entry opens to
const ROAD_REACH_METERS: f32 = 15.0;
const SHORTEST_DRIVEWAY_METERS: f32 = 0.1;
const STRIP_SPACING_METERS: f32 = 0.25;
const STRIP_COLUMNS: u16 = 24;
const ROAD_LIFT_METERS: f32 = 0.05;
// why: the end of a slanted driveway overlaps the road, and equal heights would flicker
const DRIVEWAY_LIFT_METERS: f32 = 0.07;
const LONGEST_MITER: f32 = 2.0;

#[derive(Component)]
struct Roads;

#[derive(Component)]
struct DrivewayStrip;

pub fn plugin(app: &mut App) {
    app.add_observer(spawn).add_systems(
        PostUpdate,
        ((drape_roads, drape_driveway)
            .run_if(resource_exists_and_changed::<Ground>)
            .in_set(LandSystems::Drape),),
    );
}

fn spawn(
    root: On<Add<LandRoot>>,
    surfaces: Res<Surfaces>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let asphalt = materials.add(matte(ASPHALT, 0.95));
    let strip = || {
        (
            LAWN_LAYER,
            Transform::default(),
            Visibility::default(),
            Pickable::IGNORE,
            ChildOf(root.entity),
        )
    };
    commands.spawn((Roads, strip(), MeshMaterial3d(asphalt)));
    commands.spawn((DrivewayStrip, strip(), surfaces.material(Surface::Paving)));
}

fn drape_roads(
    land: Res<Land>,
    ground: Res<Ground>,
    strip: Single<Entity, With<Roads>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) -> Result {
    let roads = land.survey.roads.iter();
    // why: a miter can push a corner of the strip as far as its whole width away from the middle
    if !(roads.clone()).any(|road| ground.has_changed_along(pairs(&road.line), road.width)) {
        return Ok(());
    }
    let strips =
        roads.map(|road| strip_mesh(&road.line, road.width, &ground.graded, ROAD_LIFT_METERS));
    if let Some(mesh) = outline::merged(strips)? {
        commands
            .entity(*strip)
            .insert(Mesh3d(meshes.add(only_for_drawing(mesh))));
    }
    Ok(())
}

fn drape_driveway(
    ground: Res<Ground>,
    strip: Single<Entity, With<DrivewayStrip>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let mut strip = commands.entity(*strip);
    let Some(driveway) = ground.driveway() else {
        strip.remove::<Mesh3d>();
        return;
    };
    let mesh = strip_mesh(
        &driveway.middle_line(),
        driveway.width,
        &ground.graded,
        DRIVEWAY_LIFT_METERS,
    );
    strip.insert(Mesh3d(
        meshes.add(only_for_drawing(Surface::Paving.wrap_from_above(mesh))),
    ));
}

pub(super) fn driveway_to_house(
    land: &Land,
    wanted_entry: Option<Vec2>,
    pad: &Pad,
    natural: &ElevationGrid,
) -> Option<Driveway> {
    let entry = entry(&land.survey.road_edges, wanted_entry, pad)?;
    let start = side_of_road(&land.survey.roads, entry)
        .filter(|&side| !land.parcel.contains(side))
        .unwrap_or(entry);
    let bend = if pad.distance_to(entry) > 0.0 {
        entry
    } else {
        start
    };
    let mut line = vec![start, bend, side_of_pad(pad, bend)?];
    line.dedup_by(|point, previous| point.distance(*previous) < SHORTEST_DRIVEWAY_METERS);
    let length: f32 = pairs(&line).map(|(from, to)| from.distance(to)).sum();
    if length < SHORTEST_DRIVEWAY_METERS {
        return None;
    }
    let start_level = natural.height(start);
    let mut gone = 0.0;
    let mut previous = start;
    let line = line
        .into_iter()
        .map(|point| {
            gone += previous.distance(point);
            previous = point;
            at_level(point, start_level.lerp(pad.level, gone / length))
        })
        .collect();
    Some(Driveway {
        line,
        width: DRIVEWAY_WIDTH_METERS,
    })
}

fn entry(road_edges: &[(Vec2, Vec2)], wanted: Option<Vec2>, pad: &Pad) -> Option<Vec2> {
    if let Some(wanted) = wanted.filter(|wanted| wanted.is_finite()) {
        return nearest_entry(road_edges, wanted);
    }
    let edges = || {
        let edges = road_edges.iter().filter(|(from, to)| from != to);
        edges.copied().map(without_ends)
    };
    // why: the shortest way between two straight sides starts or ends at a corner
    let corners = || pad.outlines.iter().flat_map(Outline::points);
    edges()
        .flat_map(|(from, to)| {
            corners()
                .map(move |&corner| nearest_on_side(from, to, corner))
                .chain([from, to])
        })
        .map(|point| (point, pad.distance_to(point)))
        .min_by(|(_, distance), (_, other)| distance.total_cmp(other))
        .map(|(point, _)| point)
}

pub(crate) fn nearest_entry(road_edges: &[(Vec2, Vec2)], point: Vec2) -> Option<Vec2> {
    nearest_on(road_edges.iter().copied().map(without_ends), point)
}

// why: a driveway at the very end of the edge would reach over the neighboring parcel, but a curved road has short edges
fn without_ends((from, to): (Vec2, Vec2)) -> (Vec2, Vec2) {
    let end = (DRIVEWAY_WIDTH_METERS / 2.0).min(from.distance(to) / 4.0);
    (from.move_towards(to, end), to.move_towards(from, end))
}

fn nearest_on(sides: impl Iterator<Item = (Vec2, Vec2)>, point: Vec2) -> Option<Vec2> {
    sides
        .filter(|(from, to)| from != to)
        .map(|(from, to)| nearest_on_side(from, to, point))
        .min_by(|a, b| point.distance(*a).total_cmp(&point.distance(*b)))
}

fn side_of_road(roads: &[Road], entry: Vec2) -> Option<Vec2> {
    roads
        .iter()
        .filter_map(|road| {
            let middle = nearest_on(pairs(&road.line), entry)?;
            Some((middle, entry.distance(middle) - road.width / 2.0))
        })
        .min_by(|(_, gap), (_, other)| gap.total_cmp(other))
        .filter(|&(_, gap)| 0.0 < gap && gap < ROAD_REACH_METERS)
        .map(|(middle, gap)| entry.move_towards(middle, gap))
}

fn side_of_pad(pad: &Pad, from: Vec2) -> Option<Vec2> {
    let wall = nearest_on(pad.outlines.iter().flat_map(Outline::sides), from)?;
    Some(from.move_towards(wall, pad.distance_to(from)))
}

fn borders(line: &[Vec2], width: f32) -> Vec<(Vec2, Vec2)> {
    let mut points = line.to_vec();
    points.dedup();
    let directions: Vec<Vec2> = pairs(&points)
        .map(|(from, to)| (to - from).normalize_or_zero())
        .collect();
    let arriving = directions.first().into_iter().chain(&directions);
    let leaving = directions.iter().chain(directions.last());
    points
        .iter()
        .zip(arriving.zip(leaving))
        .map(|(&point, (&arriving, &leaving))| {
            let across = (arriving + leaving).normalize_or(arriving).perp();
            let miter = across.dot(arriving.perp()).recip().min(LONGEST_MITER);
            let to_side = across * miter * width / 2.0;
            (point - to_side, point + to_side)
        })
        .collect()
}

pub(super) fn strip_rows(line: &[Vec2], width: f32) -> Vec<(Vec2, Vec2)> {
    let borders = borders(line, width);
    pairs(&borders)
        .flat_map(|((left, right), (next_left, next_right))| {
            let length = left.distance(next_left).max(right.distance(next_right));
            points_along(Vec2::ZERO, Vec2::X * length, STRIP_SPACING_METERS)
                .map(move |along| along.x / length)
                .filter(|&share| share < 1.0)
                .map(move |share| (left.lerp(next_left, share), right.lerp(next_right, share)))
        })
        .chain(borders.last().copied())
        .collect()
}

pub(super) fn strip_mesh(line: &[Vec2], width: f32, ground: &ElevationGrid, lift: f32) -> Mesh {
    let rows = strip_rows(line, width);
    let positions: Vec<Vec3> = rows
        .iter()
        .flat_map(|&(left, right)| {
            (0..=STRIP_COLUMNS)
                .map(move |column| left.lerp(right, f32::from(column) / f32::from(STRIP_COLUMNS)))
        })
        .map(|point| ground.on_surface(point, lift))
        .collect();
    let row_count = u32::try_from(rows.len()).unwrap_or_default();
    let triangles = grid_triangles(row_count, u32::from(STRIP_COLUMNS) + 1);
    triangle_mesh(positions, triangles).with_computed_smooth_normals()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::outline::rectangle,
        land::{
            grading::{Earthworks, sloping_ground},
            survey::Survey,
        },
    };

    const TOLERANCE: f32 = 1e-3;

    // why: the pad reaches 1 m beyond the walls, so its sides lie 5 m from the middle
    fn pad(middle: Vec2) -> Pad {
        Pad {
            outlines: vec![rectangle(middle - 4.0, middle + 4.0)],
            level: 11.0,
        }
    }

    // why: the parcel ends 20 m west of the middle, and the road surface lies from 23 to 27 m
    fn survey() -> Survey {
        Survey {
            outlines: vec![
                rectangle(Vec2::splat(-20.0), Vec2::splat(20.0))
                    .points()
                    .to_vec(),
            ],
            road_edges: vec![(Vec2::new(-20.0, -20.0), Vec2::new(-20.0, 20.0))],
            roads: vec![Road {
                name: String::new(),
                width: 4.0,
                line: vec![Vec2::new(-25.0, -40.0), Vec2::new(-25.0, 40.0)],
            }],
            ..default()
        }
    }

    fn driveway(survey: &Survey, wanted: Option<Vec2>, house: Vec2) -> Option<Driveway> {
        let land = Land::new(survey.clone()).unwrap();
        driveway_to_house(&land, wanted, &pad(house), &sloping_ground(0.1))
    }

    fn assert_line(driveway: &Driveway, expected: &[Vec3]) {
        assert_eq!(driveway.line.len(), expected.len(), "{driveway:?}");
        for (point, expected) in driveway.line.iter().zip(expected) {
            assert!(point.abs_diff_eq(*expected, TOLERANCE), "{driveway:?}");
        }
    }

    #[test]
    fn driveway_runs_from_the_road_surface_to_the_pad_with_an_even_slope() {
        let driveway = driveway(&survey(), None, Vec2::ZERO).unwrap();
        let [start, entry, end] = driveway.line.as_slice() else {
            panic!("{driveway:?}");
        };
        assert!((start.x + 23.0).abs() < TOLERANCE && (start.y - 7.7).abs() < TOLERANCE);
        assert!((entry.x + 20.0).abs() < TOLERANCE && (entry.y - 8.25).abs() < TOLERANCE);
        assert!((end.x + 5.0).abs() < TOLERANCE && (end.y - 11.0).abs() < TOLERANCE);
        assert!((driveway.length() - 18.0).abs() < TOLERANCE);
        assert!((driveway.slope_percent() - 3.3 / 18.0 * 100.0).abs() < 0.01);
    }

    #[test]
    fn wanted_entry_snaps_onto_the_road_edge() {
        let driveway = driveway(&survey(), Some(Vec2::new(-12.0, 1.0)), Vec2::ZERO).unwrap();
        assert_line(
            &driveway,
            &[
                Vec3::new(-23.0, 7.7, 1.0),
                Vec3::new(-20.0, 8.25, 1.0),
                Vec3::new(-5.0, 11.0, 1.0),
            ],
        );
    }

    #[test]
    fn entry_keeps_the_whole_driveway_on_the_road_edge() {
        let edges = [(Vec2::new(-20.0, -20.0), Vec2::new(-20.0, 20.0))];
        let entry = nearest_entry(&edges, Vec2::new(-20.0, 50.0)).unwrap();
        let expected = Vec2::new(-20.0, 20.0 - DRIVEWAY_WIDTH_METERS / 2.0);
        assert!(entry.abs_diff_eq(expected, TOLERANCE), "{entry}");
        assert_eq!(nearest_entry(&[], Vec2::ZERO), None);
    }

    #[test]
    fn driveway_starts_at_the_parcel_without_a_road_beside_it() {
        let mut far = survey();
        for point in &mut far.roads[0].line {
            point.x -= 30.0;
        }
        let mut inside = survey();
        for point in &mut inside.roads[0].line {
            point.x += 4.0;
        }
        for survey in [far, inside] {
            let driveway = driveway(&survey, Some(Vec2::new(-20.0, 0.0)), Vec2::ZERO).unwrap();
            assert_line(
                &driveway,
                &[Vec3::new(-20.0, 8.0, 0.0), Vec3::new(-5.0, 11.0, 0.0)],
            );
        }
    }

    #[test]
    fn there_is_no_driveway_without_a_way_to_go() {
        let mut landlocked = survey();
        landlocked.road_edges.clear();
        assert_eq!(driveway(&landlocked, None, Vec2::ZERO), None);

        let on_the_road = Vec2::new(-21.0, 0.0);
        assert_eq!(driveway(&survey(), None, on_the_road), None);

        let mut roadless = survey();
        roadless.roads.clear();
        let on_the_entry = Vec2::new(-18.0, 0.0);
        assert_eq!(driveway(&roadless, None, on_the_entry), None);
    }

    #[test]
    fn house_on_the_entry_is_reached_straight_from_the_road() {
        let entry = Some(Vec2::new(-20.0, 0.0));
        let driveway = driveway(&survey(), entry, Vec2::new(-16.0, 0.0)).unwrap();
        assert_line(
            &driveway,
            &[Vec3::new(-23.0, 7.7, 0.0), Vec3::new(-21.0, 11.0, 0.0)],
        );
    }

    #[test]
    fn strip_keeps_its_width_around_a_bend() {
        let bend = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)];
        let borders = borders(&bend, 2.0);
        let expected = [
            ((0.0, -1.0), (0.0, 1.0)),
            ((11.0, -1.0), (9.0, 1.0)),
            ((11.0, 10.0), (9.0, 10.0)),
        ];
        assert_eq!(borders.len(), expected.len());
        for ((left, right), (expected_left, expected_right)) in borders.into_iter().zip(expected) {
            assert!(left.abs_diff_eq(expected_left.into(), TOLERANCE), "{left}");
            assert!(
                right.abs_diff_eq(expected_right.into(), TOLERANCE),
                "{right}"
            );
        }
    }

    #[test]
    fn strip_faces_up_and_stays_above_graded_ground() {
        let ground = sloping_ground(0.1).refined().graded(&Earthworks {
            pad: pad(Vec2::ZERO),
            driveway: driveway(&survey(), None, Vec2::ZERO),
        });
        let line = [
            Vec2::new(-30.0, -7.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(8.0, 25.0),
        ];
        let mesh = strip_mesh(&line, 5.5, &ground, ROAD_LIFT_METERS);
        for triangle in mesh.triangles().unwrap() {
            assert!(triangle.normal().unwrap().y > 0.5);
            let [a, b, c] = triangle.vertices;
            for point in [
                (a + b) / 2.0,
                (b + c) / 2.0,
                (c + a) / 2.0,
                (a + b + c) / 3.0,
            ] {
                assert!(point.y > ground.height(point.xz()), "{point}");
            }
        }
    }
}
