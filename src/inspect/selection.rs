use crate::{
    house::{
        House,
        paintable::{Installation, Paintable, WithoutEdges},
        roof::{self, Roofs},
    },
    view::{
        camera::{PlanStyle, View},
        press::Press,
    },
};
use bevy::{
    camera::visibility::VisibilitySystems, input::common_conditions::input_just_pressed,
    picking::pointer::PointerId, platform::collections::HashMap, prelude::*,
};
use std::iter;

const DESELECT_KEY: KeyCode = KeyCode::Escape;
const EDGE_COLOR: Color = Color::srgb(0.15, 0.45, 1.0);
const EDGE_WIDTH_PIXELS: f32 = 3.0;
// why: edges lie exactly on the faces, which would hide parts of them
const TOWARDS_CAMERA: f32 = -0.0001;
const EDGE_MATCHES_PER_METER: f32 = 1000.0;
const SAME_DIRECTION_COSINE: f32 = 0.999;

#[derive(Resource, Default, PartialEq)]
pub(crate) struct Selection(pub(crate) Option<Paintable>);

impl Selection {
    pub(crate) fn is_of(&self, installation: Installation) -> bool {
        self.0 == Some(Paintable::Installation(installation))
    }

    pub(crate) fn toggle(&mut self, installation: Installation) {
        self.0 = (!self.is_of(installation)).then_some(Paintable::Installation(installation));
    }
}

// why: a click selects parts of the house only while no tool of the land needs it
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClickMode {
    #[default]
    Look,
    MoveHouse,
    ChooseEntry,
    EditTrees,
}

impl ClickMode {
    pub(crate) fn toggle(&mut self, mode: Self) {
        *self = if *self == mode { Self::Look } else { mode };
    }
}

#[derive(Component)]
struct SelectionEdges;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Deselect;

pub fn plugin(app: &mut App) {
    app.add_plugins(MeshPickingPlugin)
        // why: a mesh without it does not end the search for the mouse, so every mesh behind it would be searched too
        .register_required_components::<Mesh3d, Pickable>()
        .init_resource::<Selection>()
        .init_resource::<ClickMode>()
        .add_observer(select)
        .add_systems(Update, deselect.run_if(input_just_pressed(DESELECT_KEY)))
        .add_systems(
            PostUpdate,
            (
                deselect_hidden
                    .run_if(
                        resource_changed::<View>
                            .or_else(resource_changed::<PlanStyle>)
                            .or_else(resource_changed::<Roofs>),
                    )
                    .in_set(Deselect),
                draw_edges
                    .run_if(
                        resource_changed::<Selection>.or_else(resource_exists_and_changed::<House>),
                    )
                    .after(roof::show_parts)
                    .before(VisibilitySystems::VisibilityPropagate)
                    .before(TransformSystems::Propagate),
            )
                .chain(),
        );
}

pub(crate) fn clicked_in_view(
    click: &On<PointerClick>,
    interface: &Query<(), With<Node>>,
    press: &Press,
) -> Option<Entity> {
    // why: Bevy sends a click after a drag too, and a touch does not go through the press of the mouse
    if click.pointer.id == PointerId::Mouse && press.prevents_click() {
        return None;
    }
    let clicked = click.original_event_target();
    let is_bubbling = click.entity != clicked;
    (!is_bubbling && click.button == PointerButton::Primary && !interface.contains(clicked))
        .then_some(clicked)
}

fn select(
    click: On<PointerClick>,
    parts: Query<&Paintable>,
    parents: Query<&ChildOf>,
    interface: Query<(), With<Node>>,
    press: Res<Press>,
    mode: Res<ClickMode>,
    mut selection: ResMut<Selection>,
) {
    // why: the first click has put the layers in place of the part, so the second would find nothing to select
    if *mode != ClickMode::Look || press.double_clicked_at().is_some() {
        return;
    }
    let Some(clicked) = clicked_in_view(&click, &interface, &press) else {
        return;
    };
    // why: the meshes of a loaded model lie below the entity that is the part
    let part = iter::once(clicked)
        .chain(parents.iter_ancestors(clicked))
        .find_map(|entity| parts.get(entity).ok());
    selection.set_if_neq(Selection(part.copied()));
}

fn deselect(mut selection: ResMut<Selection>) {
    selection.set_if_neq(Selection(None));
}

// why: another view or style may hide the selected part, but electrics are drawn anew in each
fn deselect_hidden(mut selection: ResMut<Selection>) {
    if !selection.is_of(Installation::Electrics) {
        selection.set_if_neq(Selection(None));
    }
}

fn draw_edges(
    selection: Res<Selection>,
    previous: Query<Entity, With<SelectionEdges>>,
    parts: Query<(Entity, &Paintable, &Mesh3d, &Visibility), Without<WithoutEdges>>,
    meshes: Res<Assets<Mesh>>,
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    for edges in &previous {
        commands.entity(edges).despawn();
    }
    let Some(selected) = selection.0 else {
        return;
    };
    for (entity, part, mesh, visibility) in &parts {
        if *part != selected || *visibility == Visibility::Hidden {
            continue;
        }
        let mut lines = GizmoAsset::new();
        for (from, to) in meshes.get(&mesh.0).map(sharp_edges).unwrap_or_default() {
            lines.line(from, to, EDGE_COLOR);
        }
        commands.spawn((
            SelectionEdges,
            Gizmo {
                handle: gizmos.add(lines),
                line_config: GizmoLineConfig {
                    width: EDGE_WIDTH_PIXELS,
                    ..default()
                },
                depth_bias: TOWARDS_CAMERA,
            },
            // why: the edges then follow a door while it swings
            ChildOf(entity),
        ));
    }
}

struct Edge {
    ends: (Vec3, Vec3),
    normal: Vec3,
    is_flat: bool,
}

fn sharp_edges(mesh: &Mesh) -> Vec<(Vec3, Vec3)> {
    let mut edges = HashMap::<[IVec3; 2], Edge>::new();
    let place = |point: Vec3| (point * EDGE_MATCHES_PER_METER).round().as_ivec3();
    for triangle in mesh.triangles().into_iter().flatten() {
        let Ok(normal) = triangle.normal() else {
            continue;
        };
        let [a, b, c] = triangle.vertices;
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let mut key = [place(from), place(to)];
            key.sort_by_key(IVec3::to_array);
            edges
                .entry(key)
                .and_modify(|edge| edge.is_flat = edge.normal.dot(*normal) > SAME_DIRECTION_COSINE)
                .or_insert(Edge {
                    ends: (from, to),
                    normal: *normal,
                    is_flat: false,
                });
        }
    }
    edges
        .into_values()
        .filter(|edge| !edge.is_flat)
        .map(|edge| edge.ends)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        camera::{ImageRenderTarget, NormalizedRenderTarget},
        picking::{backend::HitData, events::Pointer, pointer::Location},
    };
    use std::time::Duration;

    #[test]
    fn clicks_select_parts_only_while_looking_and_not_after_a_drag_or_twice() {
        let mut app = App::new();
        app.init_resource::<Selection>()
            .init_resource::<ClickMode>()
            .init_resource::<Press>()
            .add_observer(select);
        let wall = app.world_mut().spawn(Paintable::Wall(0)).id();
        let click = PointerClick {
            entity: wall,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::Image(ImageRenderTarget::from(
                        Handle::<Image>::default(),
                    )),
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(wall, 0.0, None, None),
            duration: Duration::ZERO,
            count: 1,
        };
        for (mode, expected) in [
            (ClickMode::MoveHouse, None),
            (ClickMode::ChooseEntry, None),
            (ClickMode::EditTrees, None),
            (ClickMode::Look, Some(Paintable::Wall(0))),
        ] {
            app.insert_resource(mode);
            app.world_mut().trigger(click.clone());
            assert_eq!(app.world().resource::<Selection>().0, expected, "{mode:?}");
        }
        for press in [Press::after_drag(), Press::double_clicked(Vec2::ZERO, None)] {
            app.insert_resource(Selection(None)).insert_resource(press);
            app.world_mut().trigger(click.clone());
            assert_eq!(app.world().resource::<Selection>().0, None);
        }
    }

    #[test]
    fn box_has_twelve_sharp_edges_without_face_diagonals() {
        let edges = sharp_edges(&Cuboid::new(1.0, 2.0, 3.0).into());
        assert_eq!(edges.len(), 12);
        for (from, to) in edges {
            let along = (to - from).abs();
            assert!((along.max_element() - along.element_sum()).abs() < 1e-5);
        }
    }

    #[test]
    fn flat_face_has_only_its_border() {
        let face = Plane3d::default().mesh().size(1.0, 1.0).build();
        assert_eq!(sharp_edges(&face).len(), 4);
    }
}
