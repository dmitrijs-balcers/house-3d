use crate::{
    house::{
        House, HouseRoot,
        paintable::{self, Finish, Paintable},
        slab::Slab,
        wall::WallRole,
    },
    inspect::{reveal::Revealed, selection::Selection, wall_role::WallTypes},
    sky::{self, Sky},
    view::{
        camera::View,
        emphasis::{self, Emphasis},
        layers::{DRAWING_LAYER, ELEVATION_LAYER},
    },
};
use bevy::{
    asset::AssetEventSystems,
    camera::visibility::RenderLayers,
    platform::collections::{HashMap, HashSet, hash_map::Entry},
    prelude::*,
};

// why: a wall in front of a run makes it paler, and behind three walls a run must still show
const CLEAR_ALPHA: f32 = 0.25;
// why: a darker color under a white glow has less contrast, so the runs behind it stand out
const CLEAR_COLOR_SHARE: f32 = 0.65;
const CLEAR_GLOW_BY_DAY: f32 = 0.2;
// why: a clear wall in the dark would vanish, and with it the place of the runs
const CLEAR_GLOW_AT_NIGHT: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Dress {
    Own,
    Role(WallRole),
    Clear,
}

impl Dress {
    fn of(
        part: Option<Paintable>,
        house: &House,
        wall_types: WallTypes,
        view: View,
        emphasis: Emphasis,
        selection: Selection,
    ) -> Self {
        let role = part
            .and_then(|part| role_of(part, house))
            .filter(|_| wall_types.are_visible_in(view));
        if let Some(role) = role {
            return Self::Role(role);
        }
        let is_selected = part.is_some() && part == selection.0;
        match (emphasis, view) {
            (Emphasis::Services, View::Orbit) if !is_selected && !is_outdoors(part, house) => {
                Self::Clear
            }
            // why: the flat views draw the runs as lines over paper, which needs no clear house
            (
                Emphasis::House | Emphasis::Services,
                View::Orbit | View::Plan | View::Wall { .. },
            ) => Self::Own,
        }
    }
}

fn role_of(part: Paintable, house: &House) -> Option<WallRole> {
    if let Paintable::Wall(number) | Paintable::Lining(number) = part {
        house.walls.get(number)?.role
    } else {
        None
    }
}

// why: a terrace, a driveway and a carport hold no runs, and clear ones would seem to float over the lawn
fn is_outdoors(part: Option<Paintable>, house: &House) -> bool {
    match part {
        Some(Paintable::Slab(number)) => {
            (house.slabs.get(number)).is_some_and(|slab| !carries_rooms(slab, house))
        }
        Some(Paintable::Finish(finish)) => match finish {
            Finish::FlatRoof | Finish::Posts => true,
            Finish::Roof
            | Finish::Ceiling
            | Finish::Trim
            | Finish::Frames
            | Finish::Entrance
            | Finish::Doors => false,
        },
        Some(
            Paintable::Wall(_)
            | Paintable::Lining(_)
            | Paintable::Floor(_)
            | Paintable::Installation(_)
            | Paintable::Fixture(_),
        )
        | None => false,
    }
}

fn carries_rooms(slab: &Slab, house: &House) -> bool {
    let mut rooms = house.rooms.iter();
    rooms.any(|room| (room.outline.label_point()).is_some_and(|point| slab.outline.contains(point)))
}

#[derive(Component)]
struct OwnMaterial {
    part: Option<Paintable>,
    material: Handle<StandardMaterial>,
}

#[derive(Resource)]
struct RoleMaterials(HashMap<WallRole, Handle<StandardMaterial>>);

impl RoleMaterials {
    fn of(&self, role: WallRole) -> Handle<StandardMaterial> {
        self.0.get(&role).cloned().unwrap_or_default()
    }
}

impl FromWorld for RoleMaterials {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        Self(
            WallRole::ALL
                .map(|role| {
                    let material = StandardMaterial {
                        base_color: role.color(),
                        perceptual_roughness: 1.0,
                        ..default()
                    };
                    (role, materials.add(material))
                })
                .into_iter()
                .collect(),
        )
    }
}

fn is_see_through(alpha_mode: AlphaMode) -> bool {
    match alpha_mode {
        AlphaMode::Blend | AlphaMode::Premultiplied | AlphaMode::Add | AlphaMode::Multiply => true,
        AlphaMode::Opaque | AlphaMode::Mask(_) | AlphaMode::AlphaToCoverage => false,
    }
}

// why: at night a house that glows as by day would look lit from inside
fn clear_glow(sun_height_degrees: f32) -> f32 {
    CLEAR_GLOW_AT_NIGHT.lerp(
        CLEAR_GLOW_BY_DAY,
        sun_height_degrees.smoothstep(-12.0, 10.0),
    )
}

fn clear(own: &StandardMaterial, glow: f32) -> StandardMaterial {
    let color = own.base_color.to_linear() * CLEAR_COLOR_SHARE;
    StandardMaterial {
        base_color: color.with_alpha(CLEAR_ALPHA).into(),
        alpha_mode: AlphaMode::Blend,
        emissive: own.emissive + LinearRgba::rgb(glow, glow, glow),
        ..own.clone()
    }
}

#[derive(Resource, Default)]
struct ClearMaterials {
    glow: f32,
    by_own: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
}

impl ClearMaterials {
    fn of(
        &mut self,
        own: &Handle<StandardMaterial>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Result<Handle<StandardMaterial>> {
        let place = match self.by_own.entry(own.id()) {
            Entry::Occupied(known) => return Ok(known.get().clone()),
            Entry::Vacant(place) => place,
        };
        let look = (materials.get(own)).ok_or("a part of the house wears a missing material")?;
        let shown = if is_see_through(look.alpha_mode) {
            own.clone()
        } else {
            materials.add(clear(look, self.glow))
        };
        Ok(place.insert(shown).clone())
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<RoleMaterials>()
        .init_resource::<ClearMaterials>()
        .add_systems(
            // why: after Update and SpawnScene, where a changed house and loaded models spawn their parts
            PostUpdate,
            (
                remember,
                forget_unworn.run_if(any_component_removed::<OwnMaterial>),
                glow.run_if(
                    resource_equals(Emphasis::Services)
                        .and_then(resource_changed::<Sky>.or_eager(resource_changed::<Emphasis>)),
                ),
                apply.run_if(
                    resource_exists::<House>.and_then(
                        resource_changed::<WallTypes>
                            .or_eager(resource_changed::<View>)
                            .or_eager(resource_changed::<Emphasis>)
                            .or_eager(resource_changed::<Selection>)
                            .or_eager(resource_changed::<House>)
                            .or_eager(any_match_filter::<Added<OwnMaterial>>),
                    ),
                ),
            )
                .chain()
                .after(emphasis::choose)
                .after(sky::Turn)
                // why: Bevy looks for changed materials after this set, and the app may sleep after this frame
                .before(AssetEventSystems),
        );
}

fn remember(
    new_meshes: Query<
        (
            Entity,
            &MeshMaterial3d<StandardMaterial>,
            Option<&RenderLayers>,
        ),
        (Added<MeshMaterial3d<StandardMaterial>>, Without<Revealed>),
    >,
    parts: Query<&Paintable>,
    parents: Query<&ChildOf>,
    roots: Query<(), With<HouseRoot>>,
    mut commands: Commands,
) {
    for (entity, material, layers) in &new_meshes {
        let is_in_house = (parents.iter_ancestors(entity)).any(|ancestor| roots.contains(ancestor));
        // why: the fills of a drawing are paper and ink, not parts of the house
        let is_drawing =
            layers.is_some_and(|layers| layers.intersects(&(DRAWING_LAYER | ELEVATION_LAYER)));
        if !is_in_house || is_drawing {
            continue;
        }
        let part = paintable::part_at(entity, &parts, &parents);
        let is_equipment = matches!(part, Some(Paintable::Installation(_)));
        if !is_equipment {
            commands.entity(entity).insert(OwnMaterial {
                part,
                material: material.0.clone(),
            });
        }
    }
}

// why: a repainted or reloaded house wears new materials, and the old ones would stay in memory
fn forget_unworn(parts: Query<&OwnMaterial>, mut clears: ResMut<ClearMaterials>) {
    let worn: HashSet<_> = parts.iter().map(|own| own.material.id()).collect();
    clears.by_own.retain(|own, _| worn.contains(own));
}

fn glow(
    sky: Res<Sky>,
    mut clears: ResMut<ClearMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let glow = clear_glow(sky.sun_height_degrees());
    // why: most of the day and all night the glow rests at its highest or lowest value
    if clears.glow.to_bits() == glow.to_bits() {
        return;
    }
    clears.glow = glow;
    for (own, shown) in &clears.by_own {
        let is_clear = shown.id() != *own;
        let Some(look) = materials.get(*own).filter(|_| is_clear) else {
            continue;
        };
        let look = clear(look, glow);
        if let Some(mut shown) = materials.get_mut(shown) {
            *shown = look;
        }
    }
}

fn apply(
    wall_types: Res<WallTypes>,
    view: Res<View>,
    emphasis: Res<Emphasis>,
    selection: Res<Selection>,
    house: Res<House>,
    roles: Res<RoleMaterials>,
    mut clears: ResMut<ClearMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: Query<(&OwnMaterial, &mut MeshMaterial3d<StandardMaterial>)>,
) -> Result {
    for (own, mut material) in &mut meshes {
        let dress = Dress::of(own.part, &house, *wall_types, *view, *emphasis, *selection);
        let shown = match dress {
            Dress::Own => own.material.clone(),
            Dress::Role(role) => roles.of(role),
            Dress::Clear => clears.of(&own.material, &mut materials)?,
        };
        material.set_if_neq(MeshMaterial3d(shown));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::{self, paintable::Installation};

    #[test]
    fn only_walls_with_a_type_wear_its_color_and_only_while_types_show() {
        let house = house::askersund();
        let role = house.walls.first().unwrap().role.unwrap();
        let wall = Some(Paintable::Wall(0));
        for (part, wall_types, view, expected) in [
            (wall, WallTypes::Shown, View::Orbit, Dress::Role(role)),
            (
                Some(Paintable::Lining(0)),
                WallTypes::Shown,
                View::Orbit,
                Dress::Role(role),
            ),
            (wall, WallTypes::Shown, View::Plan, Dress::Own),
            (wall, WallTypes::Hidden, View::Orbit, Dress::Own),
            (
                Some(Paintable::Wall(house.walls.len())),
                WallTypes::Shown,
                View::Orbit,
                Dress::Own,
            ),
            (
                Some(Paintable::Finish(Finish::Roof)),
                WallTypes::Shown,
                View::Orbit,
                Dress::Own,
            ),
            (None, WallTypes::Shown, View::Orbit, Dress::Own),
        ] {
            for emphasis in [Emphasis::House, Emphasis::Services] {
                let dress = Dress::of(part, &house, wall_types, view, emphasis, Selection(None));
                let is_clear =
                    expected == Dress::Own && emphasis == Emphasis::Services && view == View::Orbit;
                let expected = if is_clear { Dress::Clear } else { expected };
                assert_eq!(dress, expected, "{part:?} {emphasis:?}");
            }
        }
    }

    const NOON_DEGREES: f32 = 50.0;
    const MIDNIGHT_DEGREES: f32 = -50.0;

    fn sky(sun_height_degrees: f32) -> Sky {
        let sun = Quat::from_rotation_z(sun_height_degrees.to_radians()) * Vec3::X;
        Sky {
            sun,
            moon: -sun,
            north: Vec3::NEG_Z,
        }
    }

    struct Scene {
        app: App,
        root: Entity,
    }

    impl Scene {
        fn open() -> Self {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, AssetPlugin::default()))
                .init_asset::<StandardMaterial>()
                .init_resource::<WallTypes>()
                .init_resource::<View>()
                .init_resource::<Emphasis>()
                .init_resource::<Selection>()
                .insert_resource(sky(NOON_DEGREES))
                .insert_resource(house::askersund())
                .add_plugins(plugin);
            let root = app.world_mut().spawn(HouseRoot).id();
            Self { app, root }
        }

        fn look(&mut self) -> MeshMaterial3d<StandardMaterial> {
            self.look_of(StandardMaterial::default())
        }

        fn look_of(&mut self, material: StandardMaterial) -> MeshMaterial3d<StandardMaterial> {
            let mut materials = self
                .app
                .world_mut()
                .resource_mut::<Assets<StandardMaterial>>();
            MeshMaterial3d(materials.add(material))
        }

        fn shown(&self, part: Entity) -> &StandardMaterial {
            let materials = self.app.world().resource::<Assets<StandardMaterial>>();
            materials.get(&self.material_of(part).0).unwrap()
        }

        fn material_count(&self) -> usize {
            let world = self.app.world();
            world.resource::<Assets<StandardMaterial>>().len()
        }

        fn add(&mut self, part: impl Bundle) -> Entity {
            let root = self.root;
            self.app.world_mut().spawn((part, ChildOf(root))).id()
        }

        fn material_of(&self, part: Entity) -> MeshMaterial3d<StandardMaterial> {
            self.app.world().get(part).cloned().unwrap()
        }

        fn is_remembered(&self, part: Entity) -> bool {
            self.app.world().get::<OwnMaterial>(part).is_some()
        }
    }

    #[test]
    fn only_the_selected_part_keeps_its_own_material_while_services_show() {
        let house = house::askersund();
        let selected = Paintable::Finish(Finish::Doors);
        for (part, selection, expected) in [
            (Some(selected), Some(selected), Dress::Own),
            (Some(Paintable::Wall(0)), Some(selected), Dress::Clear),
            (Some(selected), None, Dress::Clear),
            (None, Some(selected), Dress::Clear),
            (None, None, Dress::Clear),
        ] {
            let dress = |emphasis, view| {
                let selection = Selection(selection);
                Dress::of(part, &house, WallTypes::Hidden, view, emphasis, selection)
            };
            let services_first = dress(Emphasis::Services, View::Orbit);
            assert_eq!(services_first, expected, "{part:?}");
            let in_plan = dress(Emphasis::Services, View::Plan);
            assert_eq!(in_plan, Dress::Own, "{part:?}");
            let house_first = dress(Emphasis::House, View::Orbit);
            assert_eq!(house_first, Dress::Own, "{part:?}");
        }
    }

    #[test]
    fn only_slabs_under_rooms_are_clear_and_what_stands_outside_keeps_its_look() {
        let clear_slabs = house::all().map(|house| {
            let slabs = (0..house.slabs.len()).map(Paintable::Slab);
            let outside = [Finish::FlatRoof, Finish::Posts].map(Paintable::Finish);
            for part in outside {
                assert!(is_outdoors(Some(part), &house));
            }
            slabs
                .filter(|slab| !is_outdoors(Some(*slab), &house))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            clear_slabs,
            [vec![Paintable::Slab(0)], vec![Paintable::Slab(0)]]
        );
    }

    #[test]
    fn a_clear_part_keeps_its_texture_and_gets_back_its_own_material() {
        let mut scene = Scene::open();
        let texture = Some(Handle::<Image>::default());
        let own = scene.look_of(StandardMaterial {
            base_color_texture: texture.clone(),
            emissive: LinearRgba::rgb(0.5, 0.0, 0.0),
            ..default()
        });
        let wall = scene.add((Paintable::Wall(0), own.clone()));
        let lining = scene.add((Paintable::Lining(0), own.clone()));
        scene.app.insert_resource(Emphasis::Services);
        scene.app.update();
        assert_ne!(scene.material_of(wall), own);
        assert_eq!(scene.material_of(wall), scene.material_of(lining));
        let shown = scene.shown(wall);
        assert_eq!(shown.base_color_texture, texture);
        assert_eq!(shown.base_color.alpha(), CLEAR_ALPHA);
        assert!(is_see_through(shown.alpha_mode));
        assert!(shown.emissive.red > 0.5 && shown.emissive.blue > 0.0);
        scene.app.insert_resource(Emphasis::House);
        scene.app.update();
        assert_eq!(scene.material_of(wall), own);
    }

    #[test]
    fn glass_stays_as_it_is_while_services_show() {
        let mut scene = Scene::open();
        let glass = scene.look_of(StandardMaterial {
            alpha_mode: AlphaMode::Premultiplied,
            ..default()
        });
        let pane = scene.add((Paintable::Finish(Finish::Frames), glass.clone()));
        scene.app.insert_resource(Emphasis::Services);
        for sun_height in [NOON_DEGREES, MIDNIGHT_DEGREES] {
            scene.app.insert_resource(sky(sun_height));
            scene.app.update();
            assert_eq!(scene.material_of(pane), glass);
            assert_eq!(scene.shown(pane).emissive, LinearRgba::BLACK);
        }
    }

    #[test]
    fn the_glow_follows_the_sun_while_services_show_and_while_they_are_off() {
        let mut scene = Scene::open();
        let look = scene.look();
        let wall = scene.add((Paintable::Wall(0), look));
        scene.app.insert_resource(Emphasis::Services);
        scene.app.update();
        let clear = scene.material_of(wall);
        let by_day = scene.shown(wall).emissive.red;
        assert_eq!(by_day, CLEAR_GLOW_BY_DAY);
        scene.app.insert_resource(sky(MIDNIGHT_DEGREES));
        scene.app.update();
        assert_eq!(scene.shown(wall).emissive.red, CLEAR_GLOW_AT_NIGHT);

        scene.app.insert_resource(Emphasis::House);
        scene.app.insert_resource(sky(NOON_DEGREES));
        scene.app.update();
        scene.app.insert_resource(Emphasis::Services);
        scene.app.update();
        assert_eq!(scene.shown(wall).emissive.red, by_day);
        assert_eq!(scene.material_of(wall), clear);
    }

    #[test]
    fn a_reloaded_house_is_clear_again_and_leaves_no_old_materials() {
        let mut scene = Scene::open();
        scene.app.insert_resource(Emphasis::Services);
        scene.app.update();
        let before = scene.material_count();
        for _ in 0..3 {
            let root = scene.root;
            scene.app.world_mut().entity_mut(root).despawn();
            scene.root = scene.app.world_mut().spawn(HouseRoot).id();
            scene.app.insert_resource(house::askersund());
            let repainted = scene.look();
            let wall = scene.add((Paintable::Wall(0), repainted.clone()));
            scene.app.update();
            assert_ne!(scene.material_of(wall), repainted);
        }
        // why: assets without a handle go away one frame later
        scene.app.update();
        assert_eq!(scene.material_count(), before + 2);
    }

    #[test]
    fn a_selected_model_keeps_the_materials_of_its_meshes() {
        let mut scene = Scene::open();
        let own = scene.look();
        let model = scene.add(Paintable::Fixture(0));
        let mesh = scene.app.world_mut().spawn((own.clone(), ChildOf(model)));
        let mesh = mesh.id();
        scene.app.insert_resource(Emphasis::Services);
        for (selected, is_own) in [
            (None, false),
            (Some(Paintable::Fixture(0)), true),
            (Some(Paintable::Fixture(1)), false),
        ] {
            scene.app.insert_resource(Selection(selected));
            scene.app.update();
            assert_eq!(scene.material_of(mesh) == own, is_own, "{selected:?}");
        }
    }

    #[test]
    fn a_wall_gets_its_own_material_back() {
        let mut scene = Scene::open();
        let own = scene.look();
        let bundle = (Paintable::Wall(0), own.clone(), ChildOf(scene.root));
        let wall = scene.app.world_mut().spawn(bundle).id();
        for (wall_types, is_own) in [
            (WallTypes::Shown, false),
            (WallTypes::Hidden, true),
            (WallTypes::Shown, false),
            (WallTypes::Hidden, true),
        ] {
            scene.app.insert_resource(wall_types);
            scene.app.update();
            assert_eq!(scene.material_of(wall) == own, is_own);
        }
    }

    #[test]
    fn a_wall_hides_its_color_in_the_plan_and_shows_it_again_after() {
        let mut scene = Scene::open();
        let own = scene.look();
        let bundle = (Paintable::Wall(0), own.clone(), ChildOf(scene.root));
        let wall = scene.app.world_mut().spawn(bundle).id();
        scene.app.insert_resource(WallTypes::Shown);
        for (view, is_own) in [
            (View::Orbit, false),
            (View::Plan, true),
            (View::Orbit, false),
        ] {
            scene.app.insert_resource(view);
            scene.app.update();
            assert_eq!(scene.material_of(wall) == own, is_own);
        }
    }

    #[test]
    fn parts_of_a_model_that_loads_later_are_remembered() {
        let mut scene = Scene::open();
        let model = scene.app.world_mut().spawn(ChildOf(scene.root)).id();
        scene.app.update();
        let look = scene.look();
        let node = scene.app.world_mut().spawn(ChildOf(model)).id();
        let part = scene.app.world_mut().spawn((look, ChildOf(node))).id();
        scene.app.update();
        assert!(scene.is_remembered(part));
    }

    #[test]
    fn a_wall_that_appears_while_types_show_is_colored_at_once() {
        let mut scene = Scene::open();
        scene.app.insert_resource(WallTypes::Shown);
        scene.app.update();
        let own = scene.look();
        let bundle = (Paintable::Wall(0), own.clone(), ChildOf(scene.root));
        let wall = scene.app.world_mut().spawn(bundle).id();
        scene.app.update();
        assert_ne!(scene.material_of(wall), own);
    }

    #[test]
    fn equipment_revealed_parts_the_plan_and_the_land_are_left_alone() {
        let mut scene = Scene::open();
        let root = scene.root;
        let look = scene.look();
        let world = scene.app.world_mut();
        let equipment = Paintable::Installation(Installation::HeatPump);
        let others = [
            world.spawn((look.clone(), equipment, ChildOf(root))).id(),
            world.spawn((look.clone(), Revealed, ChildOf(root))).id(),
            world
                .spawn((look.clone(), DRAWING_LAYER, ChildOf(root)))
                .id(),
            world
                .spawn((look.clone(), ELEVATION_LAYER, ChildOf(root)))
                .id(),
            world.spawn(look).id(),
        ];
        scene.app.update();
        for other in others {
            assert!(!scene.is_remembered(other));
        }
    }
}
