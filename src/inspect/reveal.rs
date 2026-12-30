use crate::{
    house::{
        House,
        paintable::{Finish, Paintable, WithoutEdges},
        roof::RoofPart,
    },
    inspect::selection::{Deselect, Selection},
    ui::widget,
    view::{camera::View, layers::Scenery},
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    prelude::*,
    ui::UiSystems,
    window::RequestRedraw,
};

// why: cards and insides of the selected part, which go away with the selection
#[derive(Component, Default)]
#[require(WithoutEdges)]
pub(crate) struct Revealed;

#[derive(Component)]
struct Replaced;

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

pub(crate) fn in_color(
    part: Paintable,
    color: Color,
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
