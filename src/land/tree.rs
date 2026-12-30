use crate::{
    geometry::{mesh::only_for_drawing, outline::merged},
    land::{
        Ground, Land, LandRoot, LandSystems,
        foliage::{self, Palette},
        grading::{Earthworks, ElevationGrid},
        parcel::Parcel,
        site::Site,
        survey::{Bush, Tree},
        tree_model::{SHAPES, Shape, bush},
    },
    view::{
        camera::View,
        layers::{LAWN_LAYER, SHADOW_LAYER},
    },
};
use bevy::{
    camera::visibility::VisibilitySystems, input::common_conditions::input_just_pressed,
    light::NotShadowCaster, picking::mesh_picking::ray_cast::SimplifiedMesh, prelude::*,
};

const CLEARED_PLANTS_KEY: KeyCode = KeyCode::KeyC;
// why: machines and foundation work need this much room around the building and the driveway
const WORKING_MARGIN_METERS: f32 = 3.0;
const SMALLEST_ROOT_RADIUS_METERS: f32 = 2.0;
// why: a new import may move a tree a little, while neighboring trees stand much farther apart
const SAME_TREE_METERS: f32 = 0.5;

const AT_RISK_COLOR: Color = Color::srgb(0.95, 0.5, 0.05);
const REMOVED_COLOR: Color = Color::srgb(0.8, 0.08, 0.06);
const BUSH_MODELS: u8 = 5;
// why: wider than its square meter, so that neighboring clumps grow together
const BUSH_RADIUS_METERS: f32 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    Keep,
    AtRisk,
    Remove,
}

#[derive(Component)]
pub(crate) struct LandTree {
    pub(crate) at: Vec2,
}

#[derive(Component)]
struct Bushes;

// why: a tree or the bushes that the works need out of the way
#[derive(Component)]
#[require(Visibility)]
struct ToClear;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClearedPlants {
    #[default]
    Shown,
    Hidden,
}

impl ClearedPlants {
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }
}

// why: counts only what grows on the parcel
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub(crate) struct Clearing {
    pub(crate) trees_to_remove: usize,
    pub(crate) trees_at_risk: usize,
    pub(crate) trees_to_keep: usize,
    pub(crate) bush_square_meters: usize,
}

struct BushModel {
    mesh: Mesh,
    shadow: Mesh,
}

struct TreeModel {
    shape: &'static Shape,
    mesh: Handle<Mesh>,
    shadow: Handle<Mesh>,
    hull: Handle<Mesh>,
}

#[derive(Resource)]
struct TreeModels {
    trees: Vec<TreeModel>,
    bushes: Vec<BushModel>,
    shadow_material: Handle<StandardMaterial>,
    keep: Handle<StandardMaterial>,
    at_risk: Handle<StandardMaterial>,
    remove: Handle<StandardMaterial>,
}

impl TreeModels {
    fn nearest(&self, tree: &Tree) -> Option<&TreeModel> {
        self.trees
            .iter()
            .min_by(|a, b| (a.shape.difference(tree)).total_cmp(&b.shape.difference(tree)))
    }

    fn shadow(&self, mesh: Handle<Mesh>) -> impl Bundle + use<> {
        (
            SHADOW_LAYER,
            Pickable::IGNORE,
            Mesh3d(mesh),
            MeshMaterial3d(self.shadow_material.clone()),
        )
    }

    fn material(&self, fate: Option<Fate>) -> MeshMaterial3d<StandardMaterial> {
        MeshMaterial3d(match fate {
            None | Some(Fate::Keep) => self.keep.clone(),
            Some(Fate::AtRisk) => self.at_risk.clone(),
            Some(Fate::Remove) => self.remove.clone(),
        })
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Clearing>()
        .init_resource::<ClearedPlants>()
        .add_systems(
            PostUpdate,
            prepare_models
                .run_if(resource_exists::<Land>.and_then(not(resource_exists::<TreeModels>)))
                .before(LandSystems::Place),
        )
        .add_systems(
            PostUpdate,
            (
                grow_trees.run_if(
                    resource_exists_and_changed::<Ground>
                        .or_eager(resource_exists_and_changed::<Site>),
                ),
                grow_bushes.run_if(resource_exists_and_changed::<Ground>),
            )
                .in_set(LandSystems::Drape),
        )
        .add_systems(
            Update,
            toggle_cleared.run_if(
                input_just_pressed(CLEARED_PLANTS_KEY)
                    .and_then(resource_exists::<Land>)
                    .and_then(resource_equals(View::Orbit)),
            ),
        )
        .add_systems(
            PostUpdate,
            show_cleared
                .run_if(
                    resource_changed::<ClearedPlants>.or_eager(any_match_filter::<Added<ToClear>>),
                )
                .after(LandSystems::Drape)
                .before(VisibilitySystems::VisibilityPropagate),
        );
}

fn toggle_cleared(mut cleared: ResMut<ClearedPlants>) {
    *cleared = cleared.toggled();
}

fn show_cleared(cleared: Res<ClearedPlants>, mut plants: Query<&mut Visibility, With<ToClear>>) {
    for mut visibility in &mut plants {
        *visibility = match *cleared {
            ClearedPlants::Shown => Visibility::Inherited,
            ClearedPlants::Hidden => Visibility::Hidden,
        };
    }
}

fn prepare_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let [natural, pale] =
        foliage::atlases([Palette::Natural, Palette::Pale]).map(|atlas| images.add(atlas));
    let mut material = |atlas: &Handle<Image>, color| {
        materials.add(StandardMaterial {
            base_color: color,
            base_color_texture: Some(atlas.clone()),
            // why: unlike a mask, this keeps distant trees as dense as near ones
            alpha_mode: AlphaMode::AlphaToCoverage,
            cull_mode: None,
            perceptual_roughness: 1.0,
            reflectance: 0.2,
            ..default()
        })
    };
    let trees = SHAPES.iter().map(|shape| {
        let plant = shape.grown();
        Ok(TreeModel {
            shape,
            shadow: meshes.add(only_for_drawing(plant.shadow_mesh())),
            mesh: meshes.add(only_for_drawing(plant.mesh())),
            hull: meshes.add(shape.hull()?),
        })
    });
    commands.insert_resource(TreeModels {
        trees: trees.collect::<Result<_>>()?,
        bushes: (0..BUSH_MODELS)
            .map(|seed| {
                let plant = bush(seed.into());
                BushModel {
                    shadow: plant.shadow_mesh(),
                    mesh: plant.mesh(),
                }
            })
            .collect(),
        keep: material(&natural, Color::WHITE),
        at_risk: material(&pale, AT_RISK_COLOR),
        remove: material(&pale, REMOVED_COLOR),
        shadow_material: materials.add(StandardMaterial {
            cull_mode: None,
            ..default()
        }),
    });
    Ok(())
}

fn grow_trees(
    land: Res<Land>,
    site: Res<Site>,
    ground: Res<Ground>,
    models: Res<TreeModels>,
    root: Single<Entity, With<LandRoot>>,
    previous: Query<Entity, With<LandTree>>,
    mut clearing: ResMut<Clearing>,
    mut commands: Commands,
) {
    let Some(works) = &ground.works else {
        return;
    };
    for tree in &previous {
        commands.entity(tree).despawn();
    }
    let (mut remove, mut at_risk, mut keep) = (0, 0, 0);
    for tree in standing(&land.survey.trees, &site) {
        let fate = fate(tree, &land.parcel, works);
        match fate {
            Some(Fate::Remove) => remove += 1,
            Some(Fate::AtRisk) => at_risk += 1,
            Some(Fate::Keep) => keep += 1,
            None => {}
        }
        let Some(model) = models.nearest(tree) else {
            continue;
        };
        let mut plant = commands.spawn((
            LandTree { at: tree.at },
            LAWN_LAYER,
            ChildOf(*root),
            Mesh3d(model.mesh.clone()),
            SimplifiedMesh(model.hull.clone()),
            NotShadowCaster,
            models.material(fate),
            planted(tree.at, tree.height, tree.crown, &ground.graded),
            children![models.shadow(model.shadow.clone())],
        ));
        if fate == Some(Fate::Remove) {
            plant.insert(ToClear);
        }
    }
    clearing.trees_to_remove = remove;
    clearing.trees_at_risk = at_risk;
    clearing.trees_to_keep = keep;
}

fn grow_bushes(
    land: Res<Land>,
    ground: Res<Ground>,
    models: Res<TreeModels>,
    root: Single<Entity, With<LandRoot>>,
    previous: Query<Entity, With<Bushes>>,
    mut clearing: ResMut<Clearing>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) -> Result {
    let Some(works) = &ground.works else {
        return Ok(());
    };
    for bushes in &previous {
        commands.entity(bushes).despawn();
    }
    let (cleared, kept): (Vec<&Bush>, Vec<&Bush>) = land.survey.bushes.iter().partition(|bush| {
        land.parcel.contains(bush.at) && works.distance_to(bush.at) <= WORKING_MARGIN_METERS
    });
    clearing.bush_square_meters = cleared.len();
    for (bushes, fate) in [(cleared, Fate::Remove), (kept, Fate::Keep)] {
        let clumps = || bushes.iter().zip(models.bushes.iter().cycle());
        let grown = clumps().map(|(bush, model)| in_place(&model.mesh, bush, &ground));
        let shadows = clumps().map(|(bush, model)| in_place(&model.shadow, bush, &ground));
        if let (Some(mesh), Some(shadow)) = (merged(grown)?, merged(shadows)?) {
            let mut plants = commands.spawn((
                Bushes,
                LAWN_LAYER,
                ChildOf(*root),
                Pickable::IGNORE,
                Mesh3d(meshes.add(only_for_drawing(mesh))),
                models.material(Some(fate)),
                NotShadowCaster,
                children![models.shadow(meshes.add(only_for_drawing(shadow)))],
            ));
            if fate == Fate::Remove {
                plants.insert(ToClear);
            }
        }
    }
    Ok(())
}

fn in_place(model: &Mesh, bush: &Bush, ground: &Ground) -> Mesh {
    let place = planted(bush.at, bush.height, BUSH_RADIUS_METERS, &ground.graded);
    model.clone().transformed_by(place)
}

fn standing<'a>(surveyed: &'a [Tree], site: &'a Site) -> impl Iterator<Item = &'a Tree> {
    surveyed
        .iter()
        .filter(|tree| {
            !(site.gone_trees.iter()).any(|gone| gone.distance(tree.at) <= SAME_TREE_METERS)
        })
        .chain(&site.added_trees)
}

// why: trees outside the parcel belong to the neighbors, so nothing is decided about them
fn fate(tree: &Tree, parcel: &Parcel, works: &Earthworks) -> Option<Fate> {
    if !parcel.contains(tree.at) {
        return None;
    }
    let to_trunk = works.distance_to(tree.at) - WORKING_MARGIN_METERS;
    let root_radius = (tree.crown / 2.0).max(SMALLEST_ROOT_RADIUS_METERS);
    Some(if to_trunk <= 0.0 {
        Fate::Remove
    } else if to_trunk <= root_radius {
        Fate::AtRisk
    } else {
        Fate::Keep
    })
}

fn planted(at: Vec2, height: f32, width: f32, ground: &ElevationGrid) -> Transform {
    // why: the same model everywhere would look like a pattern, and each plant must look the same after a move
    let varied_turn = Quat::from_rotation_y(at.x * 7.0 + at.y * 13.0);
    Transform::from_translation(ground.on_surface(at, 0.0))
        .with_rotation(varied_turn)
        .with_scale(Vec3::new(width, height, width))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::outline::rectangle,
        land::grading::{Driveway, Pad},
    };

    fn tree(x: f32, y: f32, crown: f32) -> Tree {
        Tree {
            at: Vec2::new(x, y),
            height: 15.0,
            crown,
            crown_start: 5.0,
        }
    }

    fn fate_near_house(tree: &Tree, driveway: Option<&Driveway>) -> Option<Fate> {
        let parcel = Parcel::try_from(vec![
            rectangle(Vec2::splat(-30.0), Vec2::splat(30.0))
                .points()
                .to_vec(),
        ])
        .unwrap();
        let works = Earthworks {
            pad: Pad {
                outlines: vec![rectangle(Vec2::splat(-5.0), Vec2::splat(5.0))],
                level: 8.0,
            },
            driveway: driveway.cloned(),
        };
        fate(tree, &parcel, &works)
    }

    #[test]
    fn building_decides_about_trees_by_trunk_and_roots() {
        for (x, crown, expected) in [
            (0.0, 4.0, Some(Fate::Remove)),
            (7.9, 4.0, Some(Fate::Remove)),
            (8.1, 4.0, Some(Fate::AtRisk)),
            (9.9, 1.0, Some(Fate::AtRisk)),
            (10.1, 1.0, Some(Fate::Keep)),
            (12.9, 10.0, Some(Fate::AtRisk)),
            (13.1, 10.0, Some(Fate::Keep)),
            (30.1, 10.0, None),
        ] {
            assert_eq!(fate_near_house(&tree(x, 0.0, crown), None), expected, "{x}");
        }
    }

    #[test]
    fn driveway_decides_about_trees_from_its_edge() {
        let driveway = Driveway {
            line: vec![
                Vec3::new(5.0, 8.0, 0.0),
                Vec3::new(20.0, 8.0, 0.0),
                Vec3::new(20.0, 7.0, 40.0),
            ],
            width: 4.0,
        };
        for (y, expected) in [
            (-4.9, Fate::Remove),
            (-5.1, Fate::AtRisk),
            (-6.9, Fate::AtRisk),
            (-7.1, Fate::Keep),
        ] {
            let tree = tree(15.0, y, 4.0);
            assert_eq!(fate_near_house(&tree, None), Some(Fate::Keep));
            assert_eq!(fate_near_house(&tree, Some(&driveway)), Some(expected));
        }
        let beside_second_part = tree(24.0, 25.0, 4.0);
        assert_eq!(
            fate_near_house(&beside_second_part, Some(&driveway)),
            Some(Fate::Remove)
        );
    }

    #[test]
    fn gone_trees_are_left_out_even_after_a_slightly_different_import() {
        let surveyed = [tree(0.0, 0.0, 4.0), tree(2.0, 0.0, 4.0)];
        let added = tree(9.0, 9.0, 3.0);
        let site = Site {
            gone_trees: vec![Vec2::new(0.1, -0.2)],
            added_trees: vec![added],
            ..default()
        };
        let standing: Vec<Tree> = standing(&surveyed, &site).copied().collect();
        assert_eq!(standing, [surveyed[1], added]);
    }
}
