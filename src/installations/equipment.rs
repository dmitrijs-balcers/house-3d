use crate::{
    geometry::{rounded::rounded_box, tube::Tube},
    house::paintable::{Paintable, WithoutEdges},
};
use bevy::{
    mesh::MeshMergeError,
    platform::collections::{HashMap, hash_map::Entry},
    prelude::*,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Finish {
    AnthraciteShell,
    WhiteShell,
    BlackGlass,
    BlackPlastic,
    FanPlastic,
    CoilFins,
    Display,
    Brass,
    Copper,
    Steel,
    Foam,
    WhiteFoam,
    Pex,
    RedPlastic,
    BluePlastic,
    WhitePlastic,
    Concrete,
}

impl Finish {
    fn material(self) -> StandardMaterial {
        let (base_color, perceptual_roughness, metallic) = match self {
            Self::AnthraciteShell => (Color::srgb(0.17, 0.175, 0.185), 0.5, 0.0),
            Self::WhiteShell => (Color::srgb(0.93, 0.93, 0.92), 0.35, 0.0),
            Self::BlackGlass => (Color::srgb(0.02, 0.02, 0.025), 0.12, 0.0),
            Self::BlackPlastic => (Color::srgb(0.035, 0.035, 0.04), 0.7, 0.0),
            Self::FanPlastic => (Color::srgb(0.1, 0.105, 0.115), 0.5, 0.0),
            Self::CoilFins => (Color::srgb(0.12, 0.2, 0.3), 0.45, 0.4),
            Self::Display => (Color::srgb(0.85, 0.95, 1.0), 0.5, 0.0),
            Self::Brass => (Color::srgb(0.8, 0.62, 0.32), 0.35, 0.8),
            Self::Copper => (Color::srgb(0.8, 0.45, 0.3), 0.3, 0.8),
            Self::Steel => (Color::srgb(0.75, 0.76, 0.78), 0.3, 0.8),
            Self::Foam => (Color::srgb(0.15, 0.15, 0.155), 0.95, 0.0),
            Self::WhiteFoam => (Color::srgb(0.85, 0.85, 0.83), 0.9, 0.0),
            Self::Pex => (Color::srgb(0.88, 0.87, 0.82), 0.4, 0.0),
            Self::RedPlastic => (Color::srgb(0.8, 0.1, 0.08), 0.45, 0.0),
            Self::BluePlastic => (Color::srgb(0.08, 0.25, 0.75), 0.45, 0.0),
            Self::WhitePlastic => (Color::srgb(0.9, 0.9, 0.9), 0.5, 0.0),
            Self::Concrete => (Color::srgb(0.6, 0.6, 0.58), 0.95, 0.0),
        };
        StandardMaterial {
            base_color,
            perceptual_roughness,
            metallic,
            emissive: if self == Self::Display {
                base_color.into()
            } else {
                LinearRgba::BLACK
            },
            ..default()
        }
    }
}

// why: one mesh per finish draws hundreds of small pieces at the cost of a few
#[derive(Default)]
pub(crate) struct Equipment {
    meshes: HashMap<Finish, Mesh>,
}

// why: blue edges around every small piece would cover the equipment, so plain hulls carry them
pub(crate) fn spawn(
    commands: &mut Commands,
    root: Entity,
    part: Paintable,
    models: impl IntoIterator<Item = (Equipment, Vec<Transform>)>,
    hulls: impl IntoIterator<Item = (Mesh, Transform)>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    for piece in pieces(models, meshes, materials) {
        commands.spawn((part, WithoutEdges, piece, ChildOf(root)));
    }
    for (hull, place) in hulls {
        commands.spawn((part, Mesh3d(meshes.add(hull)), place, ChildOf(root)));
    }
}

pub(crate) fn pieces(
    models: impl IntoIterator<Item = (Equipment, Vec<Transform>)>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Vec<impl Bundle> {
    let mut finishes = HashMap::new();
    let mut pieces = Vec::new();
    for (equipment, places) in models {
        for (finish, mesh) in equipment.meshes {
            let material: &Handle<StandardMaterial> = finishes
                .entry(finish)
                .or_insert_with(|| materials.add(finish.material()));
            let look = (Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()));
            pieces.extend(places.iter().map(|place| (look.clone(), *place)));
        }
    }
    pieces
}

impl Equipment {
    pub(crate) fn add(&mut self, finish: Finish, mut mesh: Mesh) -> Result<(), MeshMergeError> {
        // why: these finishes have no textures, and only meshes with the same attributes can merge
        mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
        match self.meshes.entry(finish) {
            Entry::Occupied(mut all) => all.get_mut().merge(&mesh)?,
            Entry::Vacant(empty) => {
                empty.insert(mesh);
            }
        }
        Ok(())
    }

    pub(crate) fn block(
        &mut self,
        finish: Finish,
        middle: Vec3,
        size: Vec3,
    ) -> Result<(), MeshMergeError> {
        self.add(
            finish,
            Mesh::from(Cuboid::from_size(size)).translated_by(middle),
        )
    }

    pub(crate) fn rounded(
        &mut self,
        finish: Finish,
        middle: Vec3,
        size: Vec3,
        rounding: f32,
    ) -> Result<(), MeshMergeError> {
        self.add(finish, rounded_box(size, rounding).translated_by(middle))
    }

    pub(crate) fn rod(
        &mut self,
        finish: Finish,
        [from, to]: [Vec3; 2],
        radius: f32,
    ) -> Result<(), MeshMergeError> {
        self.prism(finish, [from, to], radius, 24)
    }

    pub(crate) fn hex_nut(
        &mut self,
        finish: Finish,
        [from, to]: [Vec3; 2],
        radius: f32,
    ) -> Result<(), MeshMergeError> {
        self.prism(finish, [from, to], radius, 6)
    }

    fn prism(
        &mut self,
        finish: Finish,
        [from, to]: [Vec3; 2],
        radius: f32,
        sides: u32,
    ) -> Result<(), MeshMergeError> {
        let along = (to - from).normalize_or(Vec3::Y);
        let mesh = Cylinder::new(radius, from.distance(to))
            .mesh()
            .resolution(sides)
            .build()
            .rotated_by(Quat::from_rotation_arc(Vec3::Y, along))
            .translated_by(from.midpoint(to));
        self.add(finish, mesh)
    }

    pub(crate) fn pipe(
        &mut self,
        finish: Finish,
        corners: &[Vec3],
        radius: f32,
    ) -> Result<(), MeshMergeError> {
        const SIDES: u16 = 16;
        const BEND_RADII: f32 = 3.0;
        let tube = Tube {
            radius,
            bend: radius * BEND_RADII,
            sides: SIDES,
        };
        self.add(finish, tube.mesh(corners))
    }

    pub(crate) fn ball_valve(
        &mut self,
        handle: Finish,
        middle: Vec3,
        along: Vec3,
        pipe_radius: f32,
    ) -> Result<(), MeshMergeError> {
        const TOWARDS_HAND: Vec3 = Vec3::X;
        let half_length = along * pipe_radius * 1.6;
        let nut = along * pipe_radius * 0.6;
        self.rod(
            Finish::Brass,
            [middle - half_length, middle + half_length],
            pipe_radius * 1.25,
        )?;
        for end in [middle - half_length, middle + half_length] {
            self.hex_nut(Finish::Brass, [end - nut, end + nut], pipe_radius * 1.6)?;
        }
        let stem = middle + TOWARDS_HAND * pipe_radius * 2.0;
        self.rod(Finish::Brass, [middle, stem], pipe_radius * 0.4)?;
        let lever = along.abs() * pipe_radius * 4.0
            + TOWARDS_HAND.abs() * 0.006
            + along.cross(TOWARDS_HAND).abs() * 0.014;
        self.rounded(handle, stem + along * pipe_radius * 1.4, lever, 0.003)
    }
}
