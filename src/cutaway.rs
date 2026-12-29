use crate::{
    build_up::{Bars, HoveredLayer, LayerNumber, MaterialLayer, Run, STUD_COLOR},
    camera::View,
    house::{House, HouseRoot},
    outline::{Outline, merged},
    paintable::{Finish, Paintable},
    roof::{Roof, Roofs},
    scene::Lawn,
    selection::{Deselect, Selection, WithoutEdges},
};
use bevy::{
    camera::visibility::{RenderLayers, VisibilitySystems},
    mesh::MeshMergeError,
    prelude::*,
};
use std::iter;

const HOVERED_COLOR: Color = Color::srgb(0.25, 0.55, 1.0);
// why: a real membrane is under 1 mm, which is too thin to draw without flicker
const MEMBRANE_METERS: f32 = 0.003;
// why: studs fill the whole depth of the insulation, so they would flicker or stay hidden in it
const STUD_RISE_METERS: f32 = 0.001;

// why: outlines lie on the XZ plane of the frame, and deeper layers move along `below` per meter
pub(crate) struct Panel {
    pub(crate) outlines: Vec<Outline>,
    pub(crate) frame: Transform,
    pub(crate) below: Vec3,
    pub(crate) steps_along: Vec2,
}

impl Panel {
    fn extent_along(&self, direction: Vec2) -> Option<(f32, f32)> {
        let places = || {
            self.outlines
                .iter()
                .flat_map(Outline::points)
                .map(|point| point.dot(direction))
        };
        places()
            .reduce(f32::min)
            .zip(places().reduce(f32::max))
            .filter(|(first, last)| last > first)
    }

    // why: layers end in steps, and the deepest one reaches closest to the viewer
    fn steps(&self, layer_count: usize, viewer: Vec3) -> Vec<Vec<Outline>> {
        let viewer = self
            .frame
            .compute_affine()
            .inverse()
            .transform_point3(viewer);
        let Some((first, last)) = self.extent_along(self.steps_along) else {
            return Vec::new();
        };
        let is_past_middle = viewer.xz().dot(self.steps_along) > first.midpoint(last);
        let (away, start, length) = if is_past_middle {
            (-self.steps_along, -last, last - first)
        } else {
            (self.steps_along, first, last - first)
        };
        let step = length / f32::from(u16::try_from(layer_count).unwrap_or(u16::MAX));
        let mut starts: Vec<f32> = iter::successors(Some(start), |from| Some(from + step))
            .take(layer_count)
            .collect();
        starts.reverse();
        starts
            .into_iter()
            .map(|from| {
                self.outlines
                    .iter()
                    .filter_map(|outline| outline.beyond(away, from))
                    .collect()
            })
            .collect()
    }
}

struct Cutaway<'a> {
    panels: Vec<Panel>,
    layers: Vec<(LayerNumber, &'a MaterialLayer)>,
}

impl<'a> Cutaway<'a> {
    fn of(part: Paintable, house: &'a House, roofs: Roofs, viewer: Vec3) -> Option<Self> {
        let numbered =
            |layers: &'a [MaterialLayer]| (0..).map(LayerNumber).zip(layers).collect::<Vec<_>>();
        let cutaway = match part {
            Paintable::Wall(number) | Paintable::Lining(number) => {
                let wall = house.walls.get(number)?;
                let side = wall.side_facing(viewer);
                let mut layers = numbered(&wall.layers);
                if side != wall.outer_side() {
                    layers.reverse();
                }
                let gables = match roofs {
                    Roofs::Shown => house.roofs.as_slice(),
                    Roofs::Hidden => &[],
                };
                Self {
                    panels: vec![wall.panel(side, &house.roofs, gables)],
                    layers,
                }
            }
            Paintable::Slab(number) => {
                let slab = house.slabs.get(number)?;
                Self {
                    panels: vec![slab.panel()],
                    layers: numbered(&slab.layers),
                }
            }
            Paintable::Finish(Finish::Roof | Finish::Trim) => {
                let layers = house.gable_layers();
                let thickness = layers.iter().map(|layer| layer.thickness).sum();
                Self {
                    panels: (house.roofs.iter())
                        .flat_map(|roof| roof.slope_panels(thickness))
                        .collect(),
                    layers: numbered(layers),
                }
            }
            Paintable::Finish(Finish::FlatRoof) => Self {
                panels: house.roofs.iter().filter_map(Roof::flat_panel).collect(),
                layers: numbered(&house.flat_layers),
            },
            Paintable::Floor(_) | Paintable::Finish(_) | Paintable::HeatPump => return None,
        };
        (!cutaway.layers.is_empty()).then_some(cutaway)
    }
}

fn takes_place_of(selected: Paintable, part: Paintable) -> bool {
    match (selected, part) {
        (
            Paintable::Wall(number) | Paintable::Lining(number),
            Paintable::Wall(other) | Paintable::Lining(other),
        ) => number == other,
        (
            Paintable::Finish(Finish::Roof | Finish::Trim),
            Paintable::Finish(Finish::Roof | Finish::Trim),
        ) => true,
        _ => selected == part,
    }
}

// why: these show the inside of the selected part and go away with the selection
#[derive(Component, Default)]
pub(crate) struct Revealed;

#[derive(Component)]
#[require(Revealed)]
pub(crate) struct LayerBlock {
    idle: Handle<StandardMaterial>,
}

#[derive(Component)]
pub(crate) struct Replaced;

// why: roof parts get their visibility anew on every update, so layers hide the parts instead
pub(crate) fn replaced() -> impl Bundle {
    (Replaced, RenderLayers::none())
}

#[derive(Resource)]
struct HoveredMaterial(Handle<StandardMaterial>);

impl FromWorld for HoveredMaterial {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        Self(materials.add(dull(HOVERED_COLOR)))
    }
}

fn dull(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        perceptual_roughness: 0.95,
        reflectance: 0.1,
        ..default()
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<HoveredMaterial>().add_systems(
        PostUpdate,
        (
            (restore, open)
                .chain()
                .run_if(resource_changed::<Selection>.or_else(resource_exists_and_changed::<House>))
                .after(Deselect)
                .before(TransformSystems::Propagate),
            color_hovered.run_if(resource_changed::<HoveredLayer>),
        )
            .chain()
            .before(VisibilitySystems::VisibilityPropagate),
    );
}

pub(crate) fn restore(
    revealed: Query<Entity, With<Revealed>>,
    replaced: Query<Entity, With<Replaced>>,
    mut hidden: Query<&mut Visibility, Or<(With<HouseRoot>, With<Lawn>)>>,
    mut commands: Commands,
) {
    for inside in &revealed {
        commands.entity(inside).despawn();
    }
    for part in &replaced {
        commands.entity(part).remove::<(Replaced, RenderLayers)>();
    }
    for mut visibility in &mut hidden {
        visibility.set_if_neq(Visibility::Inherited);
    }
}

fn open(
    selection: Res<Selection>,
    house: Option<Res<House>>,
    roofs: Res<Roofs>,
    view: Res<View>,
    camera: Single<&Transform, With<Camera3d>>,
    root: Single<(Entity, &Transform), With<HouseRoot>>,
    parts: Query<(Entity, &Paintable), Without<Revealed>>,
    mut surroundings: Query<&mut Visibility, Or<(With<HouseRoot>, With<Lawn>)>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some((house, selected)) = house.zip(selection.0) else {
        return Ok(());
    };
    let (root, root_place) = root.into_inner();
    let viewer = camera.translation - root_place.translation;
    let Some(cutaway) = Cutaway::of(selected, &house, *roofs, viewer) else {
        return Ok(());
    };
    if *view == View::Plan {
        return Ok(());
    }
    // why: the house stands on its slabs and the lawn covers them
    if matches!(selected, Paintable::Slab(_)) {
        for mut visibility in &mut surroundings {
            *visibility = Visibility::Hidden;
        }
    }
    for (entity, &part) in &parts {
        if takes_place_of(selected, part) {
            commands.entity(entity).insert(replaced());
        }
    }
    let stud_material = materials.add(dull(STUD_COLOR));
    let layer_materials: Vec<_> = (cutaway.layers.iter())
        .map(|(_, layer)| materials.add(dull(layer.color)))
        .collect();
    for panel in &cutaway.panels {
        let steps = panel.steps(cutaway.layers.len(), viewer);
        let mut depth = 0.0;
        for (((number, layer), own_material), outlines) in
            cutaway.layers.iter().zip(&layer_materials).zip(steps)
        {
            let sheet = sheet_mesh(layer, &outlines)?.map(|mesh| (mesh, own_material));
            let bar_material = if layer.is_sheet() {
                &stud_material
            } else {
                own_material
            };
            let bars = bars_mesh(layer, &outlines)?.map(|mesh| (mesh, bar_material));
            for (mesh, material) in sheet.into_iter().chain(bars) {
                commands.spawn((
                    LayerBlock {
                        idle: material.clone(),
                    },
                    *number,
                    selected,
                    WithoutEdges,
                    // why: the layers of a slab show while the rest of the house is hidden
                    Visibility::Visible,
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    panel.frame * Transform::from_translation(panel.below * depth),
                    ChildOf(root),
                ));
            }
            depth += layer.thickness;
        }
    }
    Ok(())
}

fn color_hovered(
    hovered: Res<HoveredLayer>,
    highlight: Res<HoveredMaterial>,
    mut blocks: Query<(
        &LayerNumber,
        &LayerBlock,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    for (number, block, mut material) in &mut blocks {
        let shown = if hovered.0 == Some(*number) {
            &highlight.0
        } else {
            &block.idle
        };
        material.set_if_neq(MeshMaterial3d(shown.clone()));
    }
}

fn sheet_mesh(layer: &MaterialLayer, outlines: &[Outline]) -> Result<Option<Mesh>, MeshMergeError> {
    if !layer.is_sheet() {
        return Ok(None);
    }
    let thickness = layer.thickness.max(MEMBRANE_METERS);
    let rise = (thickness - layer.thickness) / 2.0;
    merged(outlines.iter().map(|outline| {
        outline
            .solid_mesh_below(thickness)
            .translated_by(Vec3::Y * rise)
    }))
}

fn bars_mesh(layer: &MaterialLayer, outlines: &[Outline]) -> Result<Option<Mesh>, MeshMergeError> {
    let Some(bars) = layer.bars() else {
        return Ok(None);
    };
    let thickness = if layer.is_sheet() {
        layer.thickness + 2.0 * STUD_RISE_METERS
    } else if layer.thickness > 0.0 {
        layer.thickness
    } else {
        bars.width
    };
    let rise = (thickness - layer.thickness) / 2.0;
    merged(
        outlines
            .iter()
            .flat_map(|outline| bar_footprints(outline, bars))
            .map(|bar| {
                let size = bar.size();
                let middle = bar.center();
                Mesh::from(Cuboid::new(size.x, thickness, size.y)).translated_by(Vec3::new(
                    middle.x,
                    rise - thickness / 2.0,
                    middle.y,
                ))
            }),
    )
}

fn bar_footprints(outline: &Outline, bars: Bars) -> Vec<Rect> {
    let half_width = Vec2::Y * bars.width / 2.0;
    let level = |outline: &Outline| -> Vec<Rect> {
        outline
            .level_lines(bars.spacing)
            .into_iter()
            .map(|(from, to)| Rect::from_corners(from - half_width, to + half_width))
            .collect()
    };
    let upright = || {
        level(&outline.transposed())
            .into_iter()
            .map(|bar| Rect::from_corners(bar.min.yx(), bar.max.yx()))
    };
    match bars.run {
        Run::Level => level(outline),
        Run::Upright => upright().collect(),
        Run::Both => upright().chain(level(outline)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    const FROM_ABOVE: Vec3 = Vec3::new(30.0, 20.0, 30.0);

    fn askersund() -> House {
        house::parse(include_str!("../houses/askersund.ron")).unwrap()
    }

    fn cutaways(house: &House, viewer: Vec3) -> Vec<Cutaway<'_>> {
        let walls = (0..house.walls.len()).map(Paintable::Wall);
        let slabs = (0..house.slabs.len()).map(Paintable::Slab);
        let roofs = [Finish::Roof, Finish::FlatRoof].map(Paintable::Finish);
        walls
            .chain(slabs)
            .chain(roofs)
            .map(|part| Cutaway::of(part, house, Roofs::Shown, viewer).unwrap())
            .collect()
    }

    fn area(outlines: &[Outline]) -> f32 {
        outlines.iter().map(Outline::area).sum()
    }

    #[test]
    fn every_deeper_layer_shows_more_and_the_deepest_is_whole() {
        let house = askersund();
        for viewer in [FROM_ABOVE, -FROM_ABOVE.with_y(-20.0)] {
            for cutaway in cutaways(&house, viewer) {
                for panel in &cutaway.panels {
                    let steps = panel.steps(cutaway.layers.len(), viewer);
                    assert_eq!(steps.len(), cutaway.layers.len());
                    for (upper, lower) in steps.iter().zip(steps.iter().skip(1)) {
                        assert!(area(upper) < area(lower));
                    }
                    let whole = area(&panel.outlines);
                    let deepest = area(steps.last().unwrap());
                    assert!((whole - deepest).abs() < 1e-2, "{whole} {deepest}");
                }
            }
        }
    }

    #[test]
    fn wall_layers_fill_the_wall_from_the_side_of_the_viewer() {
        let house = askersund();
        for wall in &house.walls {
            for viewer in [FROM_ABOVE, -FROM_ABOVE] {
                let side = wall.side_facing(viewer);
                let panel = wall.panel(side, &house.roofs, &[]);
                let to_wall = wall.transform().compute_affine().inverse();
                for (depth, expected) in [(0.0, 0.5), (wall.thickness(), -0.5)] {
                    let place = panel.frame.transform_point(panel.below * depth);
                    let across = to_wall.transform_point3(place).z;
                    let expected = side.sign() * expected * wall.thickness();
                    assert!((across - expected).abs() < 1e-3, "{across} {expected}");
                }
            }
        }
    }

    #[test]
    fn slopes_meet_at_the_ridge_at_every_depth() {
        let house = askersund();
        let thickness = 0.5;
        for roof in &house.roofs {
            let panels = roof.slope_panels(thickness);
            let [left, right] = panels.as_slice() else {
                continue;
            };
            for depth in [0.0, 0.2, thickness] {
                let ridge = |panel: &Panel| panel.frame.transform_point(panel.below * depth);
                assert!(ridge(left).abs_diff_eq(ridge(right), 1e-3));
            }
        }
    }

    #[test]
    fn bars_run_the_given_way() {
        let outline = Outline::new(vec![
            Vec2::ZERO,
            Vec2::new(3.0, 0.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(0.0, 1.0),
        ]);
        for (run, count, size) in [
            (Run::Level, 2, Vec2::new(3.0, 0.1)),
            (Run::Upright, 6, Vec2::new(0.1, 1.0)),
        ] {
            let bars = Bars {
                width: 0.1,
                spacing: 0.5,
                run,
            };
            let footprints = bar_footprints(&outline, bars);
            assert_eq!(footprints.len(), count);
            for bar in footprints {
                assert!(bar.size().abs_diff_eq(size, 1e-4), "{bar:?}");
            }
        }
    }
}
