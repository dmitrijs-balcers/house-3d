use crate::{
    geometry::mesh::only_for_drawing,
    land::{
        Land, LandSystems,
        foliage::{self, Palette},
        survey::Tree,
        tree::Fate,
        tree_model::{Detail, SHAPES, Shape, bush},
    },
    view::{
        layers::{LAWN_LAYER, SHADOW_LAYER},
        shading::ShadingSystems,
    },
};
use bevy::{
    asset::AssetEventSystems,
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::VisibilityRange,
    },
    light::NotShadowCaster,
    picking::mesh_picking::ray_cast::SimplifiedMesh,
    prelude::*,
};
use std::ops::Range;

// why: below the 63 m between the ground and the first camera on a land, so that it sees only distant models
const DISTANT_FROM_METERS: Range<f32> = 45.0..55.0;
// why: the same as Bevy's cutoff in the multisampled picture, so that trees keep their size
const LEAF_CUTOFF: f32 = 0.5;
const AT_RISK_COLOR: Color = Color::srgb(0.95, 0.5, 0.05);
const REMOVED_COLOR: Color = Color::srgb(0.8, 0.08, 0.06);
const BUSH_MODELS: u8 = 5;

#[derive(Component)]
pub(crate) struct Leaves;

pub(crate) struct BushModel {
    pub(crate) mesh: Mesh,
    pub(crate) shadow: Mesh,
}

struct TreeModel {
    shape: &'static Shape,
    near: Handle<Mesh>,
    distant: Handle<Mesh>,
    shadow: Handle<Mesh>,
    hull: Handle<Mesh>,
    bounds: Aabb,
}

impl TreeModel {
    fn new(shape: &'static Shape, meshes: &mut Assets<Mesh>) -> Result<Self> {
        let distant = shape.grown(Detail::Distant);
        let hull = shape.hull()?;
        Ok(Self {
            shape,
            // why: shadows cannot fade from one model to another, so a second one would make them jump
            shadow: meshes.add(only_for_drawing(distant.shadow_mesh())),
            near: meshes.add(only_for_drawing(shape.grown(Detail::Near).mesh())),
            distant: meshes.add(only_for_drawing(distant.mesh())),
            bounds: hull.get_aabb().ok_or("a tree needs a hull")?,
            hull: meshes.add(hull),
        })
    }
}

pub(crate) struct LeafMaterials {
    pub(crate) keep: Handle<StandardMaterial>,
    pub(crate) at_risk: Handle<StandardMaterial>,
    pub(crate) remove: Handle<StandardMaterial>,
}

impl LeafMaterials {
    fn of(&self, fate: Option<Fate>) -> &Handle<StandardMaterial> {
        match fate {
            None | Some(Fate::Keep) => &self.keep,
            Some(Fate::AtRisk) => &self.at_risk,
            Some(Fate::Remove) => &self.remove,
        }
    }
}

#[derive(Resource)]
pub(crate) struct TreeModels {
    trees: Vec<TreeModel>,
    bushes: Vec<BushModel>,
    leaves: LeafMaterials,
    shadow: Handle<StandardMaterial>,
}

impl TreeModels {
    pub(crate) fn new(
        meshes: &mut Assets<Mesh>,
        leaves: LeafMaterials,
        shadow: Handle<StandardMaterial>,
    ) -> Result<Self> {
        let trees = SHAPES.iter().map(|shape| TreeModel::new(shape, meshes));
        let bushes = (0..BUSH_MODELS).map(|seed| {
            let plant = bush(seed.into());
            BushModel {
                shadow: plant.shadow_mesh(),
                mesh: plant.mesh(),
            }
        });
        Ok(Self {
            trees: trees.collect::<Result<_>>()?,
            bushes: bushes.collect(),
            leaves,
            shadow,
        })
    }

    pub(crate) fn bushes(&self) -> &[BushModel] {
        &self.bushes
    }

    pub(crate) fn material(&self, fate: Option<Fate>) -> MeshMaterial3d<StandardMaterial> {
        MeshMaterial3d(self.leaves.of(fate).clone())
    }

    pub(crate) fn leaves(&self, mesh: Handle<Mesh>, fate: Option<Fate>) -> impl Bundle + use<> {
        (
            Leaves,
            LAWN_LAYER,
            Pickable::IGNORE,
            Mesh3d(mesh),
            NotShadowCaster,
            self.material(fate),
        )
    }

    pub(crate) fn shadow(&self, mesh: Handle<Mesh>) -> impl Bundle + use<> {
        (
            SHADOW_LAYER,
            Pickable::IGNORE,
            Mesh3d(mesh),
            MeshMaterial3d(self.shadow.clone()),
        )
    }

    pub(crate) fn tree(&self, tree: &Tree, fate: Option<Fate>) -> Option<impl Bundle + use<>> {
        let model = (self.trees.iter())
            .min_by(|a, b| (a.shape.difference(tree)).total_cmp(&b.shape.difference(tree)))?;
        let near = VisibilityRange {
            start_margin: 0.0..0.0,
            end_margin: DISTANT_FROM_METERS,
            use_aabb: false,
        };
        let distant = VisibilityRange {
            start_margin: DISTANT_FROM_METERS,
            end_margin: f32::MAX..f32::MAX,
            use_aabb: false,
        };
        Some((
            // why: clicks need one entity that stays in view at every distance, unlike the models
            SimplifiedMesh(model.hull.clone()),
            model.bounds,
            children![
                (self.leaves(model.near.clone(), fate), near),
                (self.leaves(model.distant.clone(), fate), distant),
                self.shadow(model.shadow.clone()),
            ],
        ))
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            prepare_models
                .run_if(resource_exists::<Land>.and_then(not(resource_exists::<TreeModels>)))
                .before(LandSystems::Place),
            fit_leaf_edges
                .run_if(resource_exists::<TreeModels>.and_then(any_match_filter::<Changed<Msaa>>))
                .after(ShadingSystems)
                .before(AssetEventSystems),
        )
            .chain(),
    );
}

fn prepare_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    msaa: Single<&Msaa, With<Camera3d>>,
) -> Result {
    let [natural, pale] =
        foliage::atlases([Palette::Natural, Palette::Pale]).map(|atlas| images.add(atlas));
    let mut leaves = |atlas: &Handle<Image>, color| {
        materials.add(StandardMaterial {
            base_color: color,
            base_color_texture: Some(atlas.clone()),
            alpha_mode: leaf_edges(**msaa),
            cull_mode: None,
            perceptual_roughness: 1.0,
            reflectance: 0.2,
            ..default()
        })
    };
    let leaves = LeafMaterials {
        keep: leaves(&natural, Color::WHITE),
        at_risk: leaves(&pale, AT_RISK_COLOR),
        remove: leaves(&pale, REMOVED_COLOR),
    };
    let shadow = materials.add(StandardMaterial {
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(TreeModels::new(&mut meshes, leaves, shadow)?);
    Ok(())
}

fn leaf_edges(msaa: Msaa) -> AlphaMode {
    match msaa {
        // why: Bevy's prepass keeps fainter leaf edges than its main pass, which shows as sky between the leaves
        Msaa::Off => AlphaMode::Mask(LEAF_CUTOFF),
        // why: a mask would leave jagged edges in a multisampled picture
        Msaa::Sample2 | Msaa::Sample4 | Msaa::Sample8 => AlphaMode::AlphaToCoverage,
    }
}

fn fit_leaf_edges(
    msaa: Single<&Msaa, With<Camera3d>>,
    models: Res<TreeModels>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let LeafMaterials {
        keep,
        at_risk,
        remove,
    } = &models.leaves;
    for leaves in [keep, at_risk, remove] {
        let mut leaves = materials.get_mut(leaves).ok_or("leaves need a material")?;
        leaves.alpha_mode = leaf_edges(**msaa);
    }
    Ok(())
}
