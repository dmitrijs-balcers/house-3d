use crate::{
    camera::View,
    house::{House, HouseRoot},
    outline::{Outline, OutlineProblem},
};
use bevy::{
    camera::visibility::VisibilitySystems, input::common_conditions::input_just_pressed, prelude::*,
};
use serde::Deserialize;

const ANTHRACITE: Color = Color::srgb(0.2, 0.21, 0.23);
const ROOF_KEY: KeyCode = KeyCode::KeyH;
// why: wall ends and roof edges rarely match exactly in f32
const TOLERANCE_METERS: f32 = 0.001;

#[derive(Deserialize, Debug, Clone)]
pub(crate) enum Roof {
    Gable(Gable),
    Flat(Flat),
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gable {
    ridge: (Vec2, Vec2),
    width: f32,
    eaves: f32,
    pitch: f32,
    overhang: f32,
    thickness: f32,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flat {
    outline: Outline,
    top: f32,
    thickness: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RoofProblem {
    NotFinite,
    NoRidge,
    NoWidth,
    NoThickness,
    PitchOutOfRange,
    Outline(OutlineProblem),
}

pub(crate) fn matte_anthracite() -> StandardMaterial {
    StandardMaterial {
        base_color: ANTHRACITE,
        // why: Bevy's default gloss turns a dark roof white when seen at a low angle
        perceptual_roughness: 1.0,
        reflectance: 0.1,
        ..default()
    }
}

impl Roof {
    pub(crate) fn check(&self) -> Result<(), RoofProblem> {
        match self {
            Self::Gable(gable) => gable.check(),
            Self::Flat(flat) => flat.check(),
        }
    }

    pub(crate) fn infill_above(
        &self,
        from: Vec2,
        to: Vec2,
        base: f32,
        wall_thickness: f32,
    ) -> Option<Outline> {
        match self {
            Self::Gable(gable) => gable
                .raised_to_close_wall(to - from, wall_thickness)
                .infill_above(from, to, base),
            Self::Flat(_) => None,
        }
    }

    fn mesh_and_transform(&self) -> (Mesh, Transform) {
        match self {
            Self::Gable(gable) => (gable.mesh(), gable.transform()),
            Self::Flat(flat) => (
                flat.outline.solid_mesh_below(flat.thickness),
                Transform::from_xyz(0.0, flat.top, 0.0),
            ),
        }
    }
}

impl Flat {
    fn check(&self) -> Result<(), RoofProblem> {
        if !(self.top.is_finite() && self.thickness.is_finite()) {
            Err(RoofProblem::NotFinite)
        } else if self.thickness <= 0.0 {
            Err(RoofProblem::NoThickness)
        } else {
            self.outline.check().map_err(RoofProblem::Outline)
        }
    }
}

impl Gable {
    fn check(&self) -> Result<(), RoofProblem> {
        let (start, end) = self.ridge;
        let numbers = [
            self.width,
            self.eaves,
            self.pitch,
            self.overhang,
            self.thickness,
        ];
        if !(start.is_finite() && end.is_finite() && numbers.iter().all(|n| n.is_finite())) {
            Err(RoofProblem::NotFinite)
        } else if self.length() < TOLERANCE_METERS {
            Err(RoofProblem::NoRidge)
        } else if self.width <= 0.0 {
            Err(RoofProblem::NoWidth)
        } else if self.thickness <= 0.0 {
            Err(RoofProblem::NoThickness)
        } else if self.pitch <= 0.0 || self.pitch >= 90.0 {
            Err(RoofProblem::PitchOutOfRange)
        } else {
            Ok(())
        }
    }

    fn length(&self) -> f32 {
        self.ridge.0.distance(self.ridge.1)
    }

    fn direction(&self) -> Vec2 {
        (self.ridge.1 - self.ridge.0).normalize_or_zero()
    }

    fn rise_per_meter(&self) -> f32 {
        self.pitch.to_radians().tan()
    }

    fn height_beside_ridge(&self, distance: f32) -> f32 {
        self.eaves + (self.width / 2.0 - distance.abs()) * self.rise_per_meter()
    }

    fn vertical_thickness(&self) -> f32 {
        self.thickness / self.pitch.to_radians().cos()
    }

    // why: a flat wall top cut at the wall's middle would leave a gap under the slope at one face
    fn raised_to_close_wall(&self, wall: Vec2, wall_thickness: f32) -> Self {
        let slope_across_wall = self.direction().dot(wall.normalize_or_zero()).abs();
        let missing = wall_thickness / 2.0 * slope_across_wall * self.rise_per_meter();
        // why: the other face rises above the underside by twice as much and must stay inside the roof
        let hidden_limit = self.vertical_thickness() / 2.0;
        Self {
            eaves: self.eaves + missing.min(hidden_limit),
            ..*self
        }
    }

    fn underside_at(&self, point: Vec2) -> Option<f32> {
        let from_start = point - self.ridge.0;
        let along = self.direction().dot(from_start);
        let beside = self.direction().perp_dot(from_start);
        let covered = (-TOLERANCE_METERS..=self.length() + TOLERANCE_METERS).contains(&along)
            && beside.abs() <= self.width / 2.0 + TOLERANCE_METERS;
        covered.then(|| self.height_beside_ridge(beside))
    }

    fn infill_above(&self, from: Vec2, to: Vec2, base: f32) -> Option<Outline> {
        let line_length = from.distance(to);
        let line_direction = (to - from).normalize_or_zero();
        let along_at_from = self.direction().dot(from - self.ridge.0);
        let along_per_meter = self.direction().dot(line_direction);
        let beside_at_from = self.direction().perp_dot(from - self.ridge.0);
        let beside_per_meter = self.direction().perp_dot(line_direction);

        let below_base = ((base - self.eaves) / self.rise_per_meter()).max(0.0);
        let half_width_above_base = self.width / 2.0 - below_base;
        let part = clip(
            (0.0, line_length),
            along_at_from,
            along_per_meter,
            (0.0, self.length()),
        )?;
        let (first, last) = clip(
            part,
            beside_at_from,
            beside_per_meter,
            (-half_width_above_base, half_width_above_base),
        )?;

        let top = |distance: f32| {
            let height = self.underside_at(from + line_direction * distance)?;
            (height - base > TOLERANCE_METERS).then_some(Vec2::new(distance, height))
        };
        let under_ridge = (beside_per_meter.abs() > f32::EPSILON)
            .then_some(-beside_at_from / beside_per_meter)
            .filter(|&at| at > first + TOLERANCE_METERS && at < last - TOLERANCE_METERS);
        let mut points = vec![Vec2::new(first, base), Vec2::new(last, base)];
        points.extend(
            [Some(last), under_ridge, Some(first)]
                .into_iter()
                .flatten()
                .filter_map(top),
        );
        let profile = Outline::new(points);
        profile.check().is_ok().then_some(profile)
    }

    fn cross_section(&self) -> Outline {
        let half = self.width / 2.0 + self.overhang;
        let edge = self.height_beside_ridge(half);
        let ridge = self.height_beside_ridge(0.0);
        let up = self.vertical_thickness();
        Outline::new(vec![
            Vec2::new(-half, edge),
            Vec2::new(0.0, ridge),
            Vec2::new(half, edge),
            Vec2::new(half, edge + up),
            Vec2::new(0.0, ridge + up),
            Vec2::new(-half, edge + up),
        ])
    }

    fn mesh(&self) -> Mesh {
        self.cross_section()
            .upright_solid_mesh(self.length() + 2.0 * self.overhang)
    }

    fn transform(&self) -> Transform {
        let middle = self.ridge.0.midpoint(self.ridge.1);
        let direction = self.direction();
        Transform::from_xyz(middle.x, 0.0, middle.y)
            .with_rotation(Quat::from_rotation_y(direction.x.atan2(direction.y)))
    }
}

fn clip(
    (first, last): (f32, f32),
    value_at_zero: f32,
    value_per_meter: f32,
    (min, max): (f32, f32),
) -> Option<(f32, f32)> {
    let (first, last) = if value_per_meter.abs() > f32::EPSILON {
        let at_min = (min - value_at_zero) / value_per_meter;
        let at_max = (max - value_at_zero) / value_per_meter;
        (first.max(at_min.min(at_max)), last.min(at_min.max(at_max)))
    } else if (min - TOLERANCE_METERS..=max + TOLERANCE_METERS).contains(&value_at_zero) {
        (first, last)
    } else {
        return None;
    };
    (last - first > TOLERANCE_METERS).then_some((first, last))
}

#[derive(Resource, Default, Clone, Copy)]
pub(crate) enum Roofs {
    #[default]
    Shown,
    Hidden,
}

impl Roofs {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }

    pub(crate) fn visibility_in(self, view: View) -> Visibility {
        match (self, view) {
            (Self::Shown, View::Orbit) => Visibility::Inherited,
            _ => Visibility::Hidden,
        }
    }
}

#[derive(Component, Default)]
#[require(Visibility)]
pub(crate) struct RoofPart;

pub fn plugin(app: &mut App) {
    app.init_resource::<Roofs>()
        .add_observer(spawn_roofs)
        .add_systems(Update, toggle_roofs.run_if(input_just_pressed(ROOF_KEY)))
        .add_systems(
            PostUpdate,
            show_parts.before(VisibilitySystems::VisibilityPropagate),
        );
}

fn spawn_roofs(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(matte_anthracite());
    for (number, roof) in (1..).zip(&house.roofs) {
        if let Err(problem) = roof.check() {
            warn!("Skipping roof {number}: {problem:?}");
            continue;
        }
        let (mesh, transform) = roof.mesh_and_transform();
        commands.spawn((
            RoofPart,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            transform,
            ChildOf(root.entity),
        ));
    }
}

fn toggle_roofs(mut roofs: ResMut<Roofs>) {
    *roofs = roofs.toggled();
}

// why: runs on every update so parts spawned by a reload also follow the current state
fn show_parts(
    roofs: Res<Roofs>,
    view: Res<View>,
    mut parts: Query<&mut Visibility, With<RoofPart>>,
) {
    for mut visibility in &mut parts {
        visibility.set_if_neq(roofs.visibility_in(*view));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GABLE: Gable = Gable {
        ridge: (Vec2::ZERO, Vec2::new(10.0, 0.0)),
        width: 8.0,
        eaves: 2.7,
        pitch: 45.0,
        overhang: 0.5,
        thickness: 0.2,
    };

    fn assert_infill(from: (f32, f32), to: (f32, f32), base: f32, expected: &[(f32, f32)]) {
        let profile = GABLE.infill_above(from.into(), to.into(), base).unwrap();
        let points = profile.points();
        assert_eq!(points.len(), expected.len(), "{points:?}");
        for (point, &expected) in points.iter().zip(expected) {
            assert!(point.abs_diff_eq(expected.into(), 1e-4), "{points:?}");
        }
    }

    #[test]
    fn ridge_height_follows_width_and_pitch() {
        assert!((GABLE.height_beside_ridge(0.0) - 6.7).abs() < 1e-4);
        let shallow = Gable {
            pitch: 28.0,
            width: 8.2,
            ..GABLE
        };
        assert!((shallow.height_beside_ridge(0.0) - 4.88).abs() < 1e-3);
    }

    #[test]
    fn underside_slopes_down_to_the_eaves_at_the_wall_faces() {
        for (point, expected) in [
            ((5.0, 0.0), Some(6.7)),
            ((5.0, 1.0), Some(5.7)),
            ((5.0, -1.0), Some(5.7)),
            ((0.0, 4.0), Some(2.7)),
            ((10.0, -4.0), Some(2.7)),
            ((5.0, 4.1), None),
            ((-0.1, 0.0), None),
            ((10.1, 0.0), None),
        ] {
            let height = GABLE.underside_at(point.into());
            assert_eq!(height.is_some(), expected.is_some(), "{point:?}");
            let difference = height.unwrap_or_default() - expected.unwrap_or_default();
            assert!(difference.abs() < 1e-4, "{point:?}: {height:?}");
        }
    }

    #[test]
    fn wall_across_the_ridge_peaks_under_it() {
        let (from, to) = ((2.0, -4.0), (2.0, 4.0));
        assert_infill(from, to, 2.7, &[(0.0, 2.7), (8.0, 2.7), (4.0, 6.7)]);
        assert_infill(from, to, 3.7, &[(1.0, 3.7), (7.0, 3.7), (4.0, 6.7)]);
        assert_infill(
            from,
            to,
            2.0,
            &[(0.0, 2.0), (8.0, 2.0), (8.0, 2.7), (4.0, 6.7), (0.0, 2.7)],
        );
    }

    #[test]
    fn wall_along_the_ridge_gets_a_flat_top_under_the_covered_part() {
        assert_infill(
            (-2.0, 1.0),
            (12.0, 1.0),
            2.7,
            &[(2.0, 2.7), (12.0, 2.7), (12.0, 5.7), (2.0, 5.7)],
        );
    }

    #[test]
    fn wall_top_reaches_the_slope_at_both_faces_but_stays_inside_the_roof() {
        for (wall, thickness, expected_rise) in [
            (Vec2::X, 0.2, 0.1),
            (Vec2::NEG_X, 0.2, 0.1),
            (Vec2::Y, 0.2, 0.0),
            (Vec2::X, 5.0, GABLE.vertical_thickness() / 2.0),
        ] {
            let raised = GABLE.raised_to_close_wall(wall, thickness);
            let rise = raised.eaves - GABLE.eaves;
            assert!((rise - expected_rise).abs() < 1e-4, "{wall}: {rise}");
        }
    }

    #[test]
    fn diagonal_wall_is_cut_where_the_roof_ends() {
        let step = std::f32::consts::SQRT_2;
        assert_infill(
            (-1.0, -3.0),
            (3.0, 1.0),
            2.7,
            &[
                (step, 2.7),
                (4.0 * step, 2.7),
                (4.0 * step, 5.7),
                (3.0 * step, 6.7),
                (step, 4.7),
            ],
        );
    }

    #[test]
    fn wall_reaching_the_roof_needs_no_infill() {
        for (from, to, base) in [
            ((2.0, -4.0), (2.0, 4.0), 6.7),
            ((2.0, -4.0), (2.0, 4.0), 9.0),
            ((0.0, 4.0), (10.0, 4.0), 2.7),
            ((0.0, 5.0), (10.0, 5.0), 2.0),
            ((11.0, -4.0), (11.0, 4.0), 2.0),
        ] {
            let profile = GABLE.infill_above(from.into(), to.into(), base);
            assert!(profile.is_none(), "{from:?} {to:?} {base}: {profile:?}");
        }
    }

    #[test]
    fn impossible_gables_are_rejected() {
        for (gable, problem) in [
            (
                Gable {
                    ridge: (Vec2::ONE, Vec2::ONE),
                    ..GABLE
                },
                RoofProblem::NoRidge,
            ),
            (
                Gable {
                    width: 0.0,
                    ..GABLE
                },
                RoofProblem::NoWidth,
            ),
            (
                Gable {
                    thickness: -0.1,
                    ..GABLE
                },
                RoofProblem::NoThickness,
            ),
            (
                Gable {
                    pitch: 0.0,
                    ..GABLE
                },
                RoofProblem::PitchOutOfRange,
            ),
            (
                Gable {
                    pitch: 90.0,
                    ..GABLE
                },
                RoofProblem::PitchOutOfRange,
            ),
            (
                Gable {
                    eaves: f32::NAN,
                    ..GABLE
                },
                RoofProblem::NotFinite,
            ),
        ] {
            assert_eq!(gable.check(), Err(problem), "{gable:?}");
        }
        assert_eq!(GABLE.check(), Ok(()));
    }
}
