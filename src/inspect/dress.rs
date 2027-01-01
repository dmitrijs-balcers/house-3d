use crate::{
    house::{House, HouseRoot, paintable::Paintable, wall::WallRole},
    inspect::{reveal::Revealed, wall_role::WallTypes},
    view::camera::View,
};
use bevy::{asset::AssetEventSystems, platform::collections::HashMap, prelude::*};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Dress {
    Own,
    Role(WallRole),
}

impl Dress {
    fn of(part: Option<Paintable>, house: &House, wall_types: WallTypes, view: View) -> Self {
        let Some(Paintable::Wall(number) | Paintable::Lining(number)) = part else {
            return Self::Own;
        };
        (house.walls.get(number))
            .and_then(|wall| wall.role)
            .filter(|_| wall_types.are_visible_in(view))
            .map_or(Self::Own, Self::Role)
    }
}

#[derive(Component)]
struct OwnMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct RoleMaterials(HashMap<WallRole, Handle<StandardMaterial>>);

impl RoleMaterials {
    fn material(&self, role: WallRole) -> Handle<StandardMaterial> {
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

pub fn plugin(app: &mut App) {
    app.init_resource::<RoleMaterials>().add_systems(
        // why: after Update and SpawnScene, where a changed house and loaded models spawn their parts
        PostUpdate,
        (
            remember,
            apply.run_if(
                resource_exists::<House>.and_then(
                    resource_changed::<WallTypes>
                        .or_eager(resource_changed::<View>)
                        .or_eager(resource_changed::<House>)
                        .or_eager(any_match_filter::<Added<OwnMaterial>>),
                ),
            ),
        )
            .chain()
            // why: Bevy looks for changed materials after this set, and the app may sleep after this frame
            .before(AssetEventSystems),
    );
}

fn remember(
    new_parts: Query<
        (
            Entity,
            &MeshMaterial3d<StandardMaterial>,
            Option<&Paintable>,
        ),
        (Added<MeshMaterial3d<StandardMaterial>>, Without<Revealed>),
    >,
    parents: Query<&ChildOf>,
    roots: Query<(), With<HouseRoot>>,
    mut commands: Commands,
) {
    for (entity, material, part) in &new_parts {
        let is_equipment = matches!(part, Some(Paintable::Installation(_)));
        let is_in_house =
            || (parents.iter_ancestors(entity)).any(|ancestor| roots.contains(ancestor));
        if !is_equipment && is_in_house() {
            commands
                .entity(entity)
                .insert(OwnMaterial(material.0.clone()));
        }
    }
}

fn apply(
    wall_types: Res<WallTypes>,
    view: Res<View>,
    house: Res<House>,
    role_materials: Res<RoleMaterials>,
    mut parts: Query<(
        Option<&Paintable>,
        &OwnMaterial,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    for (part, own, mut material) in &mut parts {
        let shown = match Dress::of(part.copied(), &house, *wall_types, *view) {
            Dress::Own => own.0.clone(),
            Dress::Role(role) => role_materials.material(role),
        };
        material.set_if_neq(MeshMaterial3d(shown));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::{
        self,
        paintable::{Finish, Installation},
    };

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
            assert_eq!(Dress::of(part, &house, wall_types, view), expected);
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
                .insert_resource(house::askersund())
                .add_plugins(plugin);
            let root = app.world_mut().spawn(HouseRoot).id();
            Self { app, root }
        }

        fn look(&mut self) -> MeshMaterial3d<StandardMaterial> {
            let mut materials = self
                .app
                .world_mut()
                .resource_mut::<Assets<StandardMaterial>>();
            MeshMaterial3d(materials.add(StandardMaterial::default()))
        }

        fn material_of(&self, part: Entity) -> MeshMaterial3d<StandardMaterial> {
            self.app.world().get(part).cloned().unwrap()
        }

        fn is_remembered(&self, part: Entity) -> bool {
            self.app.world().get::<OwnMaterial>(part).is_some()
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
    fn equipment_revealed_parts_and_the_land_are_left_alone() {
        let mut scene = Scene::open();
        let root = scene.root;
        let look = scene.look();
        let world = scene.app.world_mut();
        let equipment = Paintable::Installation(Installation::HeatPump);
        let others = [
            world.spawn((look.clone(), equipment, ChildOf(root))).id(),
            world.spawn((look.clone(), Revealed, ChildOf(root))).id(),
            world.spawn(look).id(),
        ];
        scene.app.update();
        for other in others {
            assert!(!scene.is_remembered(other));
        }
    }
}
