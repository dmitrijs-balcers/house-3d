use crate::{
    geometry::{mesh::only_for_drawing, outline::merged},
    land::{
        Ground, Land, LandRoot, LandSystems,
        foliage::{self, Palette},
        grading::{Earthworks, ElevationGrid},
        parcel::Parcel,
        site::Site,
        survey::{Bush, Tree},
        tree_model::{Detail, SHAPES, Shape, bush},
    },
    view::{
        camera::View,
        layers::{LAWN_LAYER, SHADOW_LAYER},
    },
};
use bevy::{
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::{VisibilityRange, VisibilitySystems},
    },
    input::common_conditions::input_just_pressed,
    light::NotShadowCaster,
    picking::mesh_picking::ray_cast::SimplifiedMesh,
    platform::collections::HashMap,
    prelude::*,
};
use std::ops::Range;

const CLEARED_PLANTS_KEY: KeyCode = KeyCode::KeyC;
// why: machines and foundation work need this much room around the building and the driveway
const WORKING_MARGIN_METERS: f32 = 3.0;
const SMALLEST_ROOT_RADIUS_METERS: f32 = 2.0;
// why: a new import may move a tree a little, while neighboring trees stand much farther apart
const SAME_TREE_METERS: f32 = 0.5;

// why: below the 63 m between the ground and the first camera on a land, so that it sees only distant models
const DISTANT_FROM_METERS: Range<f32> = 45.0..55.0;
// why: shadow maps cannot fade, so the shadow changes in the middle, where neither model stands out
const DISTANT_SHADOW_FROM_METERS: f32 = 50.0;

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

// why: only entities with a mesh of their own get Pickable by themselves, and this one has just a hull
#[derive(Component)]
#[require(Pickable)]
pub(crate) struct LandTree {
    pub(crate) at: Vec2,
}

// why: a tree that differs from the last one in its place must grow anew
#[derive(Component)]
struct Grown {
    tree: Tree,
    fate: Option<Fate>,
}

#[derive(Component)]
struct Leaves;

// why: merging them again is slow, and most edits change none of their places
#[derive(Component)]
struct Bushes {
    fate: Fate,
    places: Vec<Transform>,
}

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

impl Clearing {
    fn count(&mut self, fate: Option<Fate>) {
        match fate {
            Some(Fate::Remove) => self.trees_to_remove += 1,
            Some(Fate::AtRisk) => self.trees_at_risk += 1,
            Some(Fate::Keep) => self.trees_to_keep += 1,
            None => {}
        }
    }
}

struct BushModel {
    mesh: Mesh,
    shadow: Mesh,
}

struct Look {
    mesh: Handle<Mesh>,
    shadow: Handle<Mesh>,
}

struct TreeModel {
    shape: &'static Shape,
    near: Look,
    distant: Look,
    hull: Handle<Mesh>,
    bounds: Aabb,
}

impl TreeModel {
    fn new(shape: &'static Shape, meshes: &mut Assets<Mesh>) -> Result<Self> {
        let mut look = |detail| {
            let plant = shape.grown(detail);
            Look {
                shadow: meshes.add(only_for_drawing(plant.shadow_mesh())),
                mesh: meshes.add(only_for_drawing(plant.mesh())),
            }
        };
        let (near, distant) = (look(Detail::Near), look(Detail::Distant));
        let hull = shape.hull()?;
        Ok(Self {
            shape,
            near,
            distant,
            bounds: hull.get_aabb().ok_or("a tree needs a hull")?,
            hull: meshes.add(hull),
        })
    }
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

    fn leaves(&self, mesh: Handle<Mesh>, fate: Option<Fate>) -> impl Bundle + use<> {
        (
            Leaves,
            LAWN_LAYER,
            Pickable::IGNORE,
            Mesh3d(mesh),
            NotShadowCaster,
            self.material(fate),
        )
    }

    fn looks(&self, model: &TreeModel, fate: Option<Fate>) -> impl Bundle + use<> {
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
        children![
            (self.leaves(model.near.mesh.clone(), fate), near),
            (self.leaves(model.distant.mesh.clone(), fate), distant),
            (
                self.shadow(model.near.shadow.clone()),
                VisibilityRange::abrupt(0.0, DISTANT_SHADOW_FROM_METERS),
            ),
            (
                self.shadow(model.distant.shadow.clone()),
                VisibilityRange::abrupt(DISTANT_SHADOW_FROM_METERS, f32::MAX),
            ),
        ]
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
        visibility.set_if_neq(match *cleared {
            ClearedPlants::Shown => Visibility::Inherited,
            ClearedPlants::Hidden => Visibility::Hidden,
        });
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
    let trees = (SHAPES.iter()).map(|shape| TreeModel::new(shape, &mut meshes));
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
    mut grown: Query<(Entity, &mut Grown, &mut Transform, &Children)>,
    mut leaves: Query<&mut MeshMaterial3d<StandardMaterial>, With<Leaves>>,
    mut clearing: ResMut<Clearing>,
    mut commands: Commands,
) {
    let Some(works) = &ground.works else {
        return;
    };
    let mut previous = HashMap::new();
    for (entity, grown, ..) in &grown {
        if let Some(twin) = previous.insert(identity(&grown.tree), entity) {
            commands.entity(twin).despawn();
        }
    }
    let mut now = Clearing {
        bush_square_meters: clearing.bush_square_meters,
        ..default()
    };
    for tree in standing(&land.survey.trees, &site) {
        let fate = fate(tree, &land.parcel, works);
        now.count(fate);
        let place = planted(tree.at, tree.height, tree.crown, &ground.graded);
        let kept = previous.remove(&identity(tree));
        if let Some((entity, mut grown, mut transform, children)) =
            kept.and_then(|entity| grown.get_mut(entity).ok())
        {
            transform.set_if_neq(place);
            if grown.fate != fate {
                grown.fate = fate;
                let mut materials = leaves.iter_many_mut(children).matched();
                while let Some(mut material) = materials.fetch_next() {
                    *material = models.material(fate);
                }
                mark(&mut commands.entity(entity), fate);
            }
        } else if let Some(model) = models.nearest(tree) {
            let mut plant = commands.spawn((
                LandTree { at: tree.at },
                Grown { tree: *tree, fate },
                LAWN_LAYER,
                ChildOf(*root),
                // why: clicks need one entity that stays in view at every distance, unlike the models
                SimplifiedMesh(model.hull.clone()),
                model.bounds,
                place,
                models.looks(model, fate),
            ));
            mark(&mut plant, fate);
        }
    }
    for gone in previous.into_values() {
        commands.entity(gone).despawn();
    }
    clearing.set_if_neq(now);
}

fn identity(tree: &Tree) -> [u32; 5] {
    [
        tree.at.x,
        tree.at.y,
        tree.height,
        tree.crown,
        tree.crown_start,
    ]
    .map(f32::to_bits)
}

fn mark(plant: &mut EntityCommands, fate: Option<Fate>) {
    if fate == Some(Fate::Remove) {
        plant.insert(ToClear);
    } else {
        // why: the tree may have been hidden together with the others to remove
        plant.remove::<ToClear>().insert(Visibility::Inherited);
    }
}

fn grow_bushes(
    land: Res<Land>,
    ground: Res<Ground>,
    models: Res<TreeModels>,
    root: Single<Entity, With<LandRoot>>,
    previous: Query<(Entity, &Bushes)>,
    mut clearing: ResMut<Clearing>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) -> Result {
    let Some(works) = &ground.works else {
        return Ok(());
    };
    let (cleared, kept): (Vec<&Bush>, Vec<&Bush>) = land.survey.bushes.iter().partition(|bush| {
        land.parcel.contains(bush.at) && works.distance_to(bush.at) <= WORKING_MARGIN_METERS
    });
    if clearing.bush_square_meters != cleared.len() {
        clearing.bush_square_meters = cleared.len();
    }
    for (bushes, fate) in [(cleared, Fate::Remove), (kept, Fate::Keep)] {
        let places: Vec<Transform> = bushes
            .iter()
            .map(|bush| planted(bush.at, bush.height, BUSH_RADIUS_METERS, &ground.graded))
            .collect();
        let previous = previous.iter().find(|(_, bushes)| bushes.fate == fate);
        if previous.is_some_and(|(_, bushes)| bushes.places == places) {
            continue;
        }
        let clumps = || places.iter().zip(models.bushes.iter().cycle());
        let grown =
            merged(clumps().map(|(&place, model)| model.mesh.clone().transformed_by(place)))?;
        let shadows =
            merged(clumps().map(|(&place, model)| model.shadow.clone().transformed_by(place)))?;
        if let Some((entity, _)) = previous {
            commands.entity(entity).despawn();
        }
        if let (Some(mesh), Some(shadow)) = (grown, shadows) {
            let mut plants = commands.spawn((
                Bushes { fate, places },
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
        land::{
            grading::{Driveway, Pad},
            survey::{Heights, Survey},
        },
    };
    use bevy::{
        camera::CameraPlugin,
        ecs::system::RunSystemOnce,
        mesh::skinning::SkinnedMeshInverseBindposes,
        picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings},
    };

    fn tree(x: f32, y: f32, crown: f32) -> Tree {
        Tree {
            at: Vec2::new(x, y),
            height: 15.0,
            crown,
            crown_start: 5.0,
        }
    }

    fn parcel() -> Parcel {
        let outline = rectangle(Vec2::splat(-30.0), Vec2::splat(30.0));
        Parcel::try_from(vec![outline.points().to_vec()]).unwrap()
    }

    fn works_around(house: Vec2) -> Earthworks {
        Earthworks {
            pad: Pad {
                outlines: vec![rectangle(house - 5.0, house + 5.0)],
                level: 8.0,
            },
            driveway: None,
        }
    }

    fn fate_near_house(tree: &Tree, driveway: Option<&Driveway>) -> Option<Fate> {
        let works = Earthworks {
            driveway: driveway.cloned(),
            ..works_around(Vec2::ZERO)
        };
        fate(tree, &parcel(), &works)
    }

    fn flat_ground(house: Vec2, centimeters: i32) -> Ground {
        let heights = Heights {
            corner: Vec2::splat(-40.0),
            step: 40.0,
            columns: 3,
            centimeters: vec![centimeters; 9],
        };
        let natural = ElevationGrid::from_survey(&heights).unwrap();
        Ground {
            works: Some(works_around(house)),
            ..Ground::new(natural)
        }
    }

    // why: one tree to remove, one at risk and one to keep, while the house stands in the middle
    fn app_with_trees() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            CameraPlugin,
        ))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_resource::<Clearing>()
        .init_resource::<ClearedPlants>()
        .init_resource::<Site>()
        .insert_resource(flat_ground(Vec2::ZERO, 0))
        .insert_resource(Land {
            survey: Survey {
                trees: [0.0, 9.0, 20.0].map(|x| tree(x, 0.0, 4.0)).to_vec(),
                bushes: [0.0, 20.0]
                    .map(|x| Bush {
                        at: Vec2::new(x, 3.0),
                        height: 1.0,
                    })
                    .to_vec(),
                ..default()
            },
            parcel: parcel(),
        })
        .add_systems(
            Update,
            (
                grow_trees.run_if(
                    resource_exists_and_changed::<Ground>.or_eager(resource_changed::<Site>),
                ),
                grow_bushes.run_if(resource_exists_and_changed::<Ground>),
                show_cleared,
            )
                .chain(),
        );
        let world = app.world_mut();
        world.spawn((LandRoot, Transform::default()));
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let trees = SHAPES
            .iter()
            .map(|shape| TreeModel::new(shape, &mut meshes));
        let trees = trees.collect::<Result<_>>().unwrap();
        let plant = bush(0);
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let mut material = || materials.add(StandardMaterial::default());
        let models = TreeModels {
            trees,
            bushes: vec![BushModel {
                shadow: plant.shadow_mesh(),
                mesh: plant.mesh(),
            }],
            shadow_material: material(),
            keep: material(),
            at_risk: material(),
            remove: material(),
        };
        app.insert_resource(models);
        app.update();
        app
    }

    fn tree_at(app: &mut App, x: f32) -> Option<Entity> {
        let mut trees = app.world_mut().query::<(Entity, &LandTree)>();
        let mut trees = trees.iter(app.world());
        trees.find_map(|(entity, tree)| (tree.at.x.to_bits() == x.to_bits()).then_some(entity))
    }

    fn bush_entities(app: &mut App) -> Vec<Entity> {
        let mut bushes = app.world_mut().query_filtered::<Entity, With<Bushes>>();
        bushes.iter(app.world()).collect()
    }

    fn tree_counts(app: &App) -> [usize; 3] {
        let clearing = app.world().resource::<Clearing>();
        [
            clearing.trees_to_remove,
            clearing.trees_at_risk,
            clearing.trees_to_keep,
        ]
    }

    fn assert_look(app: &App, tree: Entity, fate: Fate) {
        let world = app.world();
        let expected = world.resource::<TreeModels>().material(Some(fate));
        let leaves: Vec<_> = (world.get::<Children>(tree).unwrap().iter())
            .filter(|&child| world.get::<Leaves>(child).is_some())
            .map(|child| {
                world
                    .get::<MeshMaterial3d<StandardMaterial>>(child)
                    .unwrap()
            })
            .collect();
        assert_eq!(leaves, [&expected, &expected]);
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

    #[test]
    fn adding_and_removing_a_tree_leaves_the_others_untouched() {
        #[derive(Resource, Default)]
        struct Touched(usize);
        let count =
            |changed: Query<
                (),
                Or<(
                    Changed<Transform>,
                    Changed<MeshMaterial3d<StandardMaterial>>,
                    Changed<Visibility>,
                    Changed<Grown>,
                )>,
            >,
             mut touched: ResMut<Touched>| touched.0 = changed.iter().count();
        let mut app = app_with_trees();
        app.init_resource::<Touched>().add_systems(Last, count);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Touched>().0, 0);
        let before = [0.0, 9.0, 20.0].map(|x| tree_at(&mut app, x));
        let bushes = bush_entities(&mut app);

        let added = tree(-20.0, 0.0, 4.0);
        app.world_mut().resource_mut::<Site>().added_trees = vec![added];
        app.update();
        assert_eq!(tree_counts(&app), [1, 1, 2]);
        assert!(tree_at(&mut app, -20.0).is_some());
        // why: the new tree with its two models and two shadows
        assert_eq!(app.world().resource::<Touched>().0, 5);

        let mut site = app.world_mut().resource_mut::<Site>();
        site.added_trees.clear();
        site.gone_trees = vec![Vec2::new(9.0, 0.0)];
        app.update();
        assert_eq!(app.world().resource::<Touched>().0, 0);
        assert_eq!(tree_counts(&app), [1, 0, 1]);
        assert_eq!(tree_at(&mut app, -20.0), None);
        let [removed, _, kept] = before;
        let after = [0.0, 9.0, 20.0].map(|x| tree_at(&mut app, x));
        assert_eq!(after, [removed, None, kept]);
        assert_eq!(bush_entities(&mut app), bushes);
    }

    #[test]
    fn trees_added_twice_in_one_place_both_count_and_never_pile_up() {
        let mut app = app_with_trees();
        let twin = tree(-20.0, 0.0, 4.0);
        app.world_mut().resource_mut::<Site>().added_trees = vec![twin, twin];
        for _ in 0..3 {
            app.world_mut().resource_mut::<Site>().set_changed();
            app.update();
            let mut trees = app.world_mut().query::<&LandTree>();
            assert_eq!(trees.iter(app.world()).count(), 5);
            assert_eq!(tree_counts(&app), [1, 1, 3]);
        }
    }

    #[test]
    fn moving_the_house_changes_the_fate_and_height_of_the_same_trees() {
        let mut app = app_with_trees();
        let [first, _, last] = [0.0, 9.0, 20.0].map(|x| tree_at(&mut app, x).unwrap());
        let bushes = bush_entities(&mut app);
        assert_look(&app, first, Fate::Remove);
        app.insert_resource(ClearedPlants::Hidden);
        app.update();
        let visibility = |app: &App, tree| *app.world().get::<Visibility>(tree).unwrap();
        assert_eq!(visibility(&app, first), Visibility::Hidden);
        assert_eq!(visibility(&app, last), Visibility::Inherited);

        app.insert_resource(flat_ground(Vec2::new(20.0, 0.0), 200));
        app.update();
        assert_eq!(tree_at(&mut app, 0.0), Some(first));
        assert_eq!(tree_at(&mut app, 20.0), Some(last));
        assert_look(&app, first, Fate::Keep);
        assert_look(&app, last, Fate::Remove);
        assert_eq!(visibility(&app, first), Visibility::Inherited);
        assert_eq!(visibility(&app, last), Visibility::Hidden);
        assert_eq!(tree_counts(&app), [1, 0, 2]);
        let height = app.world().get::<Transform>(first).unwrap().translation.y;
        assert!((height - 2.0).abs() < 1e-3, "{height}");
        let regrown = bush_entities(&mut app);
        assert_eq!(regrown.len(), 2);
        assert!(!regrown.iter().any(|entity| bushes.contains(entity)));
    }

    #[test]
    fn a_ray_hits_the_same_tree_from_every_distance_while_only_its_model_changes() {
        let mut app = app_with_trees();
        let tree = tree_at(&mut app, 20.0).unwrap();
        let camera = app
            .world_mut()
            .spawn((Camera3d::default(), LAWN_LAYER))
            .id();
        for (distance, expected) in [
            (20.0, [true, false]),
            (50.0, [true; 2]),
            (300.0, [false, true]),
        ] {
            let place = Transform::from_xyz(20.0, 0.0, distance);
            let place = place.looking_to(Vec3::new(0.0, 10.0 / distance, -1.0), Vec3::Y);
            app.world_mut().entity_mut(camera).insert(place);
            app.update();
            let shown: Vec<bool> = (app.world().get::<Children>(tree).unwrap().iter())
                .filter(|&child| app.world().get::<Leaves>(child).is_some())
                .map(|child| app.world().get::<ViewVisibility>(child).unwrap().get())
                .collect();
            assert_eq!(shown, expected, "{distance}");
            let ray = Ray3d::new(place.translation, place.forward());
            let trees_only = move |mut rays: MeshRayCast, trees: Query<(), With<LandTree>>| {
                let is_tree = |entity| trees.contains(entity);
                let settings = MeshRayCastSettings::default().with_filter(&is_tree);
                rays.cast_ray(ray, &settings).first().map(|(hit, _)| *hit)
            };
            let hit = app.world_mut().run_system_once(trees_only).unwrap();
            assert_eq!(hit, Some(tree), "{distance}");
        }
    }
}
