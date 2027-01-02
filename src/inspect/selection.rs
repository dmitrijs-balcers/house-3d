use crate::{
    house::{
        House,
        door::Doors,
        paintable::{self, Installation, Paintable, WithoutEdges},
        roof::{self, Roofs},
    },
    ui::popover,
    view::{
        camera::{PlanStyle, View},
        press::Press,
    },
};
use bevy::{
    camera::visibility::VisibilitySystems, ecs::system::SystemParam,
    input::common_conditions::input_just_pressed, picking::pointer::PointerId,
    platform::collections::HashMap, prelude::*,
};

pub(crate) const DESELECT_KEY: KeyCode = KeyCode::Escape;
const EDGE_COLOR: Color = Color::srgb(0.15, 0.45, 1.0);
const EDGE_WIDTH_PIXELS: f32 = 3.0;
// why: edges lie exactly on the faces, which would hide parts of them
const TOWARDS_CAMERA: f32 = -0.0001;
const EDGE_MATCHES_PER_METER: f32 = 1000.0;
const SAME_DIRECTION_COSINE: f32 = 0.999;

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Selection(pub(crate) Option<Paintable>);

impl Selection {
    pub(crate) fn of(installation: Installation) -> Self {
        Self(Some(Paintable::Installation(installation)))
    }

    // why: another view, style or roof may hide the selected part, but never the page of an installation
    pub(crate) fn after_change_of_view(self) -> Self {
        Self((self.0).filter(|part| matches!(part, Paintable::Installation(_))))
    }

    pub(crate) fn kept_by(self, house: &House) -> Self {
        Self(self.0.filter(|part| part.is_in(house)))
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

#[derive(SystemParam)]
pub(super) struct Clickable<'w, 's> {
    mode: Res<'w, ClickMode>,
    parts: Query<'w, 's, &'static Paintable>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl Clickable<'_, '_> {
    // why: nothing if a tool of the land takes the click, which is not the same as a click that deselects
    pub(super) fn selection_by(&self, clicked: Entity) -> Option<Selection> {
        let part = paintable::part_at(clicked, &self.parts, &self.parents);
        (*self.mode == ClickMode::Look).then_some(Selection(part))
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
        .add_systems(
            PostUpdate,
            (
                deselect_hidden
                    .run_if(
                        resource_changed::<View>
                            .or_eager(resource_changed::<PlanStyle>)
                            .or_eager(resource_changed::<Roofs>)
                            .or_eager(resource_changed::<Doors>),
                    )
                    .in_set(Deselect),
                deselect_missing
                    .run_if(resource_exists_and_changed::<House>)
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
    deselect_with_key(app);
}

pub(crate) fn deselect_with_key(app: &mut App) {
    app.add_systems(
        Update,
        deselect
            .run_if(input_just_pressed(DESELECT_KEY))
            // why: the key then only closes the menu
            .run_if(not(popover::is_any_open))
            .before(popover::close_on_outside_click),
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
    clickable: Clickable,
    interface: Query<(), With<Node>>,
    press: Res<Press>,
    mut selection: ResMut<Selection>,
) {
    // why: the first click has put the layers in place of the part, so the second would find nothing to select
    if press.double_clicked_at().is_some() {
        return;
    }
    let clicked = clicked_in_view(&click, &interface, &press);
    if let Some(next) = clicked.and_then(|clicked| clickable.selection_by(clicked)) {
        selection.set_if_neq(next);
    }
}

pub(crate) fn deselect(mut selection: ResMut<Selection>) {
    selection.set_if_neq(Selection(None));
}

fn deselect_hidden(mut selection: ResMut<Selection>) {
    let next = selection.after_change_of_view();
    selection.set_if_neq(next);
}

// why: a saved house file may have fewer walls than before, or no heat pump any more
pub(crate) fn deselect_missing(house: Res<House>, mut selection: ResMut<Selection>) {
    let next = selection.kept_by(&house);
    selection.set_if_neq(next);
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
