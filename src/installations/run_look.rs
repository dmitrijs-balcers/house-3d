use crate::{
    house::paintable::Paintable,
    inspect::reveal,
    installations::{
        circuit::Kind,
        floor_heating::Flow,
        isolation::{self, Isolate, Isolation, Serves, Standing},
        plumbing::PipeKind,
        ventilation::Air,
    },
};
use bevy::{
    asset::AssetEventSystems,
    camera::visibility::RenderLayers,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin,
    },
    prelude::*,
    render::render_resource::{
        AsBindGroup, DepthBiasState, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
};

// why: depth is 0.1 m divided by the distance, so this covers all that is more than 0.2 m from the camera
const STEP_TO_CAMERA: f32 = 0.5;
// why: light and glow together give the color of the legend, and a run in the dark keeps the glow
const SOLID_COLOR_SHARE: f32 = 0.45;
const SOLID_GLOW_SHARE: f32 = 0.3;
const TINT_ALPHA: f32 = 0.35;
const ISOLATED_TINT_ALPHA: f32 = 0.9;
const DIMMED_TINT_ALPHA: f32 = 0.2;
// why: Bevy sorts see-through meshes by distance plus bias, and no distance in a view may change the order of two kinds
const BIAS_BETWEEN_KINDS: f32 = 1000.0;

type TintMaterial = ExtendedMaterial<StandardMaterial, OverHouse>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct OverHouse {}

impl MaterialExtension for OverHouse {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.bias = DepthBiasState {
                // why: this number alone grows with the depth of each triangle, but the limit is the same for all
                constant: i32::MAX,
                slope_scale: 0.0,
                clamp: STEP_TO_CAMERA,
            };
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RunKind {
    Duct(Air),
    Heating(Flow),
    Pipe(PipeKind),
    Cable(Kind),
}

impl RunKind {
    // why: later kinds are drawn over earlier ones, so thin cables come after wide ducts
    fn in_drawing_order() -> impl Iterator<Item = Self> {
        (Air::ALL.into_iter().map(Self::Duct))
            .chain(Flow::ALL.into_iter().map(Self::Heating))
            .chain(PipeKind::ALL.into_iter().map(Self::Pipe))
            .chain(Kind::ALL.into_iter().map(Self::Cable))
    }

    fn color(self) -> Color {
        match self {
            Self::Duct(air) => air.color(),
            Self::Heating(flow) => flow.color(),
            Self::Pipe(kind) => kind.color(),
            Self::Cable(kind) => kind.color(),
        }
    }
}

fn tint_biases() -> impl Iterator<Item = f32> {
    (1_u16..).map(|place| f32::from(place) * BIAS_BETWEEN_KINDS)
}

fn solid(color: Color) -> StandardMaterial {
    let color = color.to_linear();
    StandardMaterial {
        base_color: (color * SOLID_COLOR_SHARE).with_alpha(1.0).into(),
        emissive: color * SOLID_GLOW_SHARE,
        perceptual_roughness: 1.0,
        reflectance: 0.1,
        ..default()
    }
}

// why: unlit, because a run inside a wall or the ground gets no light and would lose its color
fn tint(color: Color, alpha: f32, depth_bias: f32) -> TintMaterial {
    TintMaterial {
        base: StandardMaterial {
            base_color: color.with_alpha(alpha),
            alpha_mode: AlphaMode::Blend,
            depth_bias,
            unlit: true,
            ..default()
        },
        extension: OverHouse {},
    }
}

struct RunLook {
    kind: RunKind,
    solid: Handle<StandardMaterial>,
    usual_tint: Handle<TintMaterial>,
    isolated_tint: Handle<TintMaterial>,
    dimmed_tint: Handle<TintMaterial>,
}

impl RunLook {
    fn tint(&self, standing: Standing) -> &Handle<TintMaterial> {
        match standing {
            Standing::Usual => &self.usual_tint,
            Standing::Isolated => &self.isolated_tint,
            Standing::Dimmed => &self.dimmed_tint,
        }
    }
}

#[derive(Component)]
struct Tint(RunKind);

#[derive(Resource)]
pub(crate) struct RunLooks(Vec<RunLook>);

impl RunLooks {
    fn of(&self, kind: RunKind) -> Result<&RunLook> {
        let mut looks = self.0.iter();
        let look = looks.find(|look| look.kind == kind);
        Ok(look.ok_or_else(|| format!("{kind:?} has no place in the drawing order"))?)
    }

    // why: the solid run shows its depth behind clear walls, and the tint over everything shows it in the ground too
    pub(crate) fn spawn(
        &self,
        commands: &mut Commands,
        root: Entity,
        part: Paintable,
        kind: RunKind,
        mesh: Handle<Mesh>,
        serves: Serves,
    ) -> Result {
        let look = self.of(kind)?;
        let drawn = || {
            (
                reveal::in_overlay(),
                Mesh3d(mesh.clone()),
                NotShadowCaster,
                NotShadowReceiver,
                ChildOf(root),
            )
        };
        commands.spawn((
            drawn(),
            Tint(kind),
            serves.clone(),
            MeshMaterial3d(look.usual_tint.clone()),
            Pickable::IGNORE,
        ));
        commands.spawn((
            drawn(),
            part,
            isolation::dimmable(serves, RenderLayers::default()),
            MeshMaterial3d(look.solid.clone()),
            Pickable::default(),
        ));
        Ok(())
    }
}

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<TintMaterial>::default())
        .add_systems(Startup, create_looks)
        .add_systems(
            PostUpdate,
            tint_runs
                .after(Isolate)
                // why: Bevy looks for changed materials after this set, and the app may sleep after this frame
                .before(AssetEventSystems),
        );
}

fn create_looks(
    mut solids: ResMut<Assets<StandardMaterial>>,
    mut tints: ResMut<Assets<TintMaterial>>,
    mut commands: Commands,
) {
    let looks = (RunKind::in_drawing_order().zip(tint_biases())).map(|(kind, bias)| {
        let mut tint = |alpha| tints.add(tint(kind.color(), alpha, bias));
        RunLook {
            kind,
            solid: solids.add(solid(kind.color())),
            usual_tint: tint(TINT_ALPHA),
            isolated_tint: tint(ISOLATED_TINT_ALPHA),
            dimmed_tint: tint(DIMMED_TINT_ALPHA),
        }
    });
    commands.insert_resource(RunLooks(looks.collect()));
}

fn tint_runs(
    isolation: Res<Isolation>,
    looks: Res<RunLooks>,
    mut runs: Query<(&Tint, &Serves, &mut MeshMaterial3d<TintMaterial>)>,
) -> Result {
    for (Tint(kind), serves, mut material) in &mut runs {
        let tint = looks.of(*kind)?.tint(isolation.standing(serves));
        material.set_if_neq(MeshMaterial3d(tint.clone()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{house::paintable::Installation, installations::isolation::RunId};

    const FIRST: RunId = RunId::Circuit(1);
    const WATER: RunKind = RunKind::Pipe(PipeKind::ColdWater);

    #[test]
    fn no_distance_in_a_view_changes_the_order_of_two_kinds() {
        const FARTHEST_METERS: f32 = 800.0;
        let kinds = RunKind::in_drawing_order().count();
        let biases: Vec<f32> = tint_biases().take(kinds).collect();
        assert!(biases[0] > FARTHEST_METERS);
        for pair in biases.windows(2) {
            assert!(pair[0] + FARTHEST_METERS < pair[1], "{pair:?}");
        }
    }

    fn spawn_three_runs(looks: Res<RunLooks>, mut commands: Commands) -> Result {
        let root = commands.spawn_empty().id();
        for serves in [Serves::Every, Serves::Runs(vec![FIRST]), Serves::UNLISTED] {
            looks.spawn(
                &mut commands,
                root,
                Paintable::Installation(Installation::Plumbing),
                WATER,
                Handle::default(),
                serves,
            )?;
        }
        Ok(())
    }

    #[test]
    fn the_tint_tells_the_isolated_run_from_shared_ones_and_from_those_that_step_back() {
        use Standing::{Dimmed, Isolated, Usual};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .add_plugins(plugin)
            .add_systems(PostStartup, spawn_three_runs);
        for (isolated, expected) in [
            (vec![], [Usual, Usual, Usual]),
            (vec![FIRST], [Usual, Isolated, Dimmed]),
            (vec![], [Usual, Usual, Usual]),
        ] {
            app.insert_resource(Isolation::to(isolated));
            app.update();
            let world = app.world_mut();
            let look = world.resource::<RunLooks>().of(WATER).unwrap();
            let tints = expected.map(|standing| look.tint(standing).clone());
            let mut drawn = world.query::<(&MeshMaterial3d<TintMaterial>, &Pickable)>();
            let drawn: Vec<_> = drawn.iter(world).collect();
            assert_eq!(drawn.len(), tints.len());
            for ((material, pickable), tint) in drawn.into_iter().zip(tints) {
                assert_eq!((&material.0, *pickable), (&tint, Pickable::IGNORE));
            }
        }
    }
}
