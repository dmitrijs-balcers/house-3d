use crate::{
    house::House,
    land::Land,
    surfaces::surface::{Surface, Surfaces},
    view::layers::{LAWN_LAYER, Scenery},
};
use bevy::{camera::visibility::VisibilitySystems, prelude::*};

const GROUND_SIZE_METERS: f32 = 80.0;

#[derive(Component)]
#[require(Scenery)]
pub(crate) struct Lawn;

pub fn plugin(app: &mut App) {
    // why: after Update, where the house and the land are loaded
    app.add_systems(
        PostUpdate,
        (
            spawn_lawn
                .run_if(not(resource_exists::<Land>).and_then(not(any_with_component::<Lawn>))),
            remove_lawn.run_if(resource_exists::<Land>),
            level_lawn.run_if(resource_exists::<House>).run_if(
                resource_exists_and_changed::<House>.or_eager(any_match_filter::<Added<Lawn>>),
            ),
        )
            .chain()
            .before(TransformSystems::Propagate)
            .before(VisibilitySystems::VisibilityPropagate),
    );
}

fn spawn_lawn(
    mut commands: Commands,
    surfaces: Res<Surfaces>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    let ground = Plane3d::default()
        .mesh()
        .size(GROUND_SIZE_METERS, GROUND_SIZE_METERS)
        .build();
    commands.spawn((
        Lawn,
        LAWN_LAYER,
        Mesh3d(meshes.add(Surface::Grass.wrap(ground)?)),
        surfaces.material(Surface::Grass),
    ));
    Ok(())
}

fn remove_lawn(lawn: Single<Entity, With<Lawn>>, mut commands: Commands) {
    commands.entity(*lawn).despawn();
}

fn level_lawn(house: Res<House>, mut lawn: Single<&mut Transform, With<Lawn>>) {
    lawn.translation.y = house.ground;
}
