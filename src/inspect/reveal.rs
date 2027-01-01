use crate::{
    house::{
        House,
        paintable::{Finish, Paintable, WithoutEdges},
        roof::RoofPart,
        slab::Slab,
    },
    inspect::selection::{Deselect, Selection},
    surfaces::surface::Surfaces,
    ui::widget,
    view::{
        camera::{CameraSystems, View},
        layers::Scenery,
    },
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    light::NotShadowCaster,
    prelude::*,
    ui::UiSystems,
    window::RequestRedraw,
};

const CLEAR_CONCRETE_COLOR: Color = Color::srgba(0.66, 0.66, 0.65, 0.3);

// why: cards and insides of the selected part, which go away with the selection
#[derive(Component, Default)]
#[require(WithoutEdges)]
pub(crate) struct Revealed;

#[derive(Component)]
pub(crate) struct Replaced;

// why: roof parts get their visibility anew on every update, so layers hide the parts instead
pub(crate) fn replaced() -> impl Bundle {
    (Replaced, RenderLayers::none())
}

pub(crate) fn uncover_rooms(
    parts: &Query<(Entity, &Paintable), With<RoofPart>>,
    commands: &mut Commands,
) {
    for (entity, part) in parts {
        if *part != Paintable::Finish(Finish::FlatRoof) {
            commands.entity(entity).insert(replaced());
        }
    }
}

// why: shows the pipes in the foundation under clear concrete
pub(crate) fn open_slabs(
    house: &House,
    clear_depth: impl Fn(&Slab) -> Option<f32>,
    root: Entity,
    parts: &Query<(Entity, &Paintable), Without<Revealed>>,
    surfaces: &Surfaces,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Result {
    for (entity, &part) in parts {
        let is_opened = match part {
            Paintable::Floor(_) => true,
            Paintable::Slab(number) => {
                (house.slabs.get(number)).is_some_and(|slab| clear_depth(slab).is_some())
            }
            Paintable::Wall(_)
            | Paintable::Lining(_)
            | Paintable::Finish(_)
            | Paintable::Installation(_) => false,
        };
        if is_opened {
            commands.entity(entity).insert(replaced());
        }
    }
    let clear_concrete = materials.add(StandardMaterial {
        base_color: CLEAR_CONCRETE_COLOR,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.95,
        ..default()
    });
    for (number, slab) in house.slabs.iter().enumerate() {
        let Some(depth) = clear_depth(slab) else {
            continue;
        };
        let below = slab.outline.solid_mesh_below(slab.thickness - depth);
        commands.spawn((
            Revealed,
            Paintable::Slab(number),
            Mesh3d(meshes.add(slab.surface.wrap(below)?)),
            surfaces.material(slab.surface),
            Transform::from_xyz(0.0, slab.top - depth, 0.0),
            ChildOf(root),
        ));
        commands.spawn((
            Revealed,
            Paintable::Slab(number),
            // why: the shadow of clear concrete would darken the pipes in it
            NotShadowCaster,
            Mesh3d(meshes.add(slab.outline.solid_mesh_below(depth))),
            MeshMaterial3d(clear_concrete.clone()),
            Transform::from_xyz(0.0, slab.top, 0.0),
            ChildOf(root),
        ));
    }
    Ok(())
}

pub(crate) fn in_color(
    part: Paintable,
    color: Color,
    mesh: Mesh,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> impl Bundle + use<> {
    seen_through_house(part, color, 0.0, mesh, meshes, materials)
}

// why: a larger bias draws the mesh as if it were nearer, through what covers it
pub(crate) fn seen_through_house(
    part: Paintable,
    color: Color,
    depth_bias: f32,
    mesh: Mesh,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> impl Bundle + use<> {
    (
        Revealed,
        part,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: 0.6,
            depth_bias,
            ..default()
        })),
    )
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct Restore;

// why: these systems run when the selection, the view or the house changes, after the previous part is closed
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Reveal;

pub fn plugin(app: &mut App) {
    app.configure_sets(
        PostUpdate,
        (Restore, Reveal)
            .chain()
            .run_if(
                // why: a new view changes the selection too, and both changes must count as one
                resource_changed::<Selection>
                    .or_eager(resource_changed::<View>)
                    .or_eager(resource_exists_and_changed::<House>),
            )
            .after(Deselect)
            .after(CameraSystems::Place)
            .before(widget::Style)
            .before(UiSystems::Prepare)
            .before(VisibilitySystems::VisibilityPropagate)
            .before(TransformSystems::Propagate),
    )
    .configure_sets(PostUpdate, Reveal.run_if(resource_exists::<House>))
    .add_systems(PostUpdate, restore.in_set(Restore));
}

fn restore(
    revealed: Query<Entity, With<Revealed>>,
    replaced: Query<Entity, With<Replaced>>,
    mut scenery: Query<&mut Visibility, With<Scenery>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    widget::clear(&revealed, &mut commands, &mut redraw);
    for part in &replaced {
        commands.entity(part).remove::<(Replaced, RenderLayers)>();
    }
    for mut visibility in &mut scenery {
        visibility.set_if_neq(Visibility::Inherited);
    }
}
