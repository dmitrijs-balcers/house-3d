use crate::{
    house::{
        House, HouseRoot,
        paintable::{Paintable, WithoutEdges},
        roof::RoofPart,
    },
    inspect::{
        exposure::Exposure,
        selection::{Deselect, Selection},
    },
    installations::overlays::Overlays,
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

pub(crate) fn in_color(
    part: Paintable,
    color: Color,
    mesh: Mesh,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> impl Bundle + use<> {
    seen_through_house(part, color, 0.0, mesh, meshes, materials)
}

// why: the layers of a selected slab hide the house, but not the installations that are on
pub(crate) fn in_overlay(part: Paintable) -> impl Bundle {
    (Revealed, part, Visibility::Visible)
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
        in_overlay(part),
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

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
struct Expose;

// why: these systems run when the selection, an overlay, the view or the house changes, after the house is cut open for them
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Reveal;

pub fn plugin(app: &mut App) {
    app.configure_sets(
        PostUpdate,
        (Restore, Expose, Reveal)
            .chain()
            .run_if(
                // why: a new view changes the selection too, and both changes must count as one
                resource_changed::<Selection>
                    .or_eager(resource_changed::<Overlays>)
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
    .configure_sets(
        PostUpdate,
        (Expose, Reveal).run_if(resource_exists::<House>),
    )
    .add_systems(PostUpdate, (restore.in_set(Restore), apply.in_set(Expose)));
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

fn apply(
    selection: Res<Selection>,
    overlays: Res<Overlays>,
    house: Res<House>,
    view: Res<View>,
    root: Single<Entity, With<HouseRoot>>,
    parts: Query<(Entity, &Paintable, Has<RoofPart>), Without<Revealed>>,
    mut scenery: Query<&mut Visibility, With<Scenery>>,
    surfaces: Res<Surfaces>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let is_drawn = |installation| overlays.draw(installation, *view);
    let exposure = Exposure::of(&selection, is_drawn, &house, *view);
    spawn_clear_slabs(
        &exposure,
        &house,
        *root,
        &surfaces,
        &mut commands,
        &mut meshes,
        &mut materials,
    )?;
    for (entity, &part, is_roof_part) in &parts {
        if exposure.hides(part, is_roof_part) {
            commands.entity(entity).insert(replaced());
        }
    }
    if exposure.is_scenery_hidden {
        for mut visibility in &mut scenery {
            *visibility = Visibility::Hidden;
        }
    }
    Ok(())
}

// why: shows the pipes in the foundation under clear concrete
fn spawn_clear_slabs(
    exposure: &Exposure,
    house: &House,
    root: Entity,
    surfaces: &Surfaces,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Result {
    if exposure.opened_slabs.is_empty() {
        return Ok(());
    }
    let clear_concrete = materials.add(StandardMaterial {
        base_color: CLEAR_CONCRETE_COLOR,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.95,
        ..default()
    });
    for (number, slab) in house.slabs.iter().enumerate() {
        let Some(&depth) = exposure.opened_slabs.get(&number) else {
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
