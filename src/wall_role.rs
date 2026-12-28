use crate::{
    camera::View,
    cutaway::LayerBlock,
    house::House,
    hud,
    paintable::Paintable,
    price::{self, Coverage, Estimate},
    roof::Roofs,
    surface::Surfaces,
    wall::WallRole,
    widget,
};
use bevy::{
    camera::visibility::VisibilitySystems, input::common_conditions::input_just_pressed,
    platform::collections::HashMap, prelude::*, ui::UiSystems, window::RequestRedraw,
};

const WALL_TYPES_KEY: KeyCode = KeyCode::KeyW;
// why: the longest name must fit beside its swatch
const CARD_WIDTH_PIXELS: f32 = 232.0;
const CARD_GAP_PIXELS: f32 = 8.0;

impl WallRole {
    const ALL: [Self; 4] = [
        Self::Exterior,
        Self::LoadBearing,
        Self::Partition,
        Self::Outdoor,
    ];

    // why: from the Okabe-Ito palette, which stays distinct for color-blind people
    fn color(self) -> Color {
        match self {
            Self::Exterior => Color::srgb_u8(0, 114, 178),
            Self::LoadBearing => Color::srgb_u8(213, 94, 0),
            Self::Partition => Color::srgb_u8(240, 228, 66),
            Self::Outdoor => Color::srgb_u8(204, 121, 167),
        }
    }
}

#[derive(Resource, Default, Clone, Copy, PartialEq)]
pub(crate) enum WallTypes {
    #[default]
    Hidden,
    Shown,
}

impl WallTypes {
    pub(crate) fn toggle(&mut self, roofs: &mut ResMut<Roofs>) {
        *self = match self {
            Self::Hidden => Self::Shown,
            Self::Shown => Self::Hidden,
        };
        if *self == Self::Shown {
            // why: roofs cover the interior walls
            roofs.set_if_neq(Roofs::Hidden);
        }
    }

    fn are_visible_in(self, view: View) -> bool {
        self == Self::Shown && view == View::Orbit
    }
}

#[derive(Resource)]
struct RoleMaterials(HashMap<WallRole, Handle<StandardMaterial>>);

impl RoleMaterials {
    fn material(&self, role: WallRole) -> MeshMaterial3d<StandardMaterial> {
        MeshMaterial3d(self.0.get(&role).cloned().unwrap_or_default())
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

#[derive(Component)]
struct Legend;

pub fn plugin(app: &mut App) {
    app.init_resource::<WallTypes>()
        .init_resource::<RoleMaterials>()
        .add_systems(
            Update,
            toggle_wall_types
                .run_if(input_just_pressed(WALL_TYPES_KEY).and_then(resource_equals(View::Orbit))),
        )
        .add_systems(
            // why: after Update, where a changed house spawns its walls anew
            PostUpdate,
            (color_walls, show_legend)
                .run_if(
                    resource_exists::<House>.and_then(
                        resource_changed::<WallTypes>
                            .or_else(resource_changed::<View>)
                            .or_else(resource_changed::<House>),
                    ),
                )
                .before(VisibilitySystems::VisibilityPropagate)
                .before(UiSystems::Prepare),
        );
}

fn toggle_wall_types(mut wall_types: ResMut<WallTypes>, mut roofs: ResMut<Roofs>) {
    wall_types.toggle(&mut roofs);
}

fn color_walls(
    wall_types: Res<WallTypes>,
    view: Res<View>,
    house: Res<House>,
    surfaces: Res<Surfaces>,
    role_materials: Res<RoleMaterials>,
    mut walls: Query<(&Paintable, &mut MeshMaterial3d<StandardMaterial>), Without<LayerBlock>>,
) {
    let are_visible = wall_types.are_visible_in(*view);
    for (part, mut material) in &mut walls {
        let (Paintable::Wall(number) | Paintable::Lining(number)) = *part else {
            continue;
        };
        let role = house.walls.get(number).and_then(|wall| wall.role);
        let look = match role.filter(|_| are_visible) {
            Some(role) => Some(role_materials.material(role)),
            None => part
                .surface(&house)
                .map(|surface| surfaces.material(surface)),
        };
        if let Some(look) = look {
            material.set_if_neq(look);
        }
    }
}

struct RoleSummary {
    role: WallRole,
    count: usize,
    thinnest: f32,
    thickest: f32,
    price: Estimate,
}

impl RoleSummary {
    fn of(role: WallRole, house: &House) -> Option<Self> {
        let walls = || {
            house
                .walls
                .iter()
                .enumerate()
                .filter(|(_, wall)| wall.role == Some(role))
        };
        let thicknesses = || walls().map(|(_, wall)| wall.thickness());
        Some(Self {
            role,
            count: walls().count(),
            thinnest: thicknesses().reduce(f32::min)?,
            thickest: thicknesses().reduce(f32::max)?,
            price: walls()
                .filter_map(|(number, _)| price::of_part(Paintable::Wall(number), house))
                .sum(),
        })
    }

    fn size_text(&self) -> String {
        let walls = if self.count == 1 { "wall" } else { "walls" };
        let [thinnest, thickest] =
            [self.thinnest, self.thickest].map(|meters| format!("{:.0}", meters * 1000.0));
        if thinnest == thickest {
            format!("{} {walls} · {thinnest} mm", self.count)
        } else {
            format!("{} {walls} · {thinnest}–{thickest} mm", self.count)
        }
    }
}

fn show_legend(
    wall_types: Res<WallTypes>,
    view: Res<View>,
    house: Res<House>,
    previous: Query<Entity, With<Legend>>,
    mut commands: Commands,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // why: the backgrounds of a new card appear one frame late, and the app sleeps until input arrives
    redraw.write(RequestRedraw);
    for legend in &previous {
        commands.entity(legend).despawn();
    }
    let summaries: Vec<_> = WallRole::ALL
        .into_iter()
        .filter_map(|role| RoleSummary::of(role, &house))
        .collect();
    if summaries.is_empty() || !wall_types.are_visible_in(*view) {
        return;
    }
    commands
        .spawn((
            Legend,
            Node {
                position_type: PositionType::Absolute,
                top: px(widget::SCREEN_EDGE_PIXELS),
                left: px(widget::SCREEN_EDGE_PIXELS + hud::CARD_WIDTH_PIXELS + CARD_GAP_PIXELS),
                ..default()
            },
        ))
        .with_children(|corner| {
            corner
                .spawn(widget::card(CARD_WIDTH_PIXELS))
                .with_children(|card| {
                    card.spawn(widget::title("Wall types"));
                    for summary in &summaries {
                        card.spawn(widget::separator());
                        card.spawn(name_row(summary.role));
                        card.spawn((
                            widget::row(),
                            children![
                                widget::muted_text(&summary.size_text()),
                                widget::label(&summary.price.text()),
                            ],
                        ));
                    }
                    if summaries
                        .iter()
                        .any(|summary| summary.price.coverage == Coverage::Partial)
                    {
                        card.spawn(widget::muted_text("Some parts have no price"));
                    }
                });
        });
}

fn name_row(role: WallRole) -> impl Bundle {
    (
        Node {
            justify_content: JustifyContent::Start,
            column_gap: px(8),
            ..widget::row()
        },
        children![
            widget::swatch(
                widget::SMALL_SWATCH_PIXELS,
                ImageNode::solid_color(role.color())
            ),
            widget::label(role.name()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    #[test]
    fn askersund_walls_are_summed_up_by_role() {
        let house = house::parse(include_str!("../houses/askersund.ron")).unwrap();
        let summaries = WallRole::ALL.map(|role| RoleSummary::of(role, &house).unwrap());
        assert_eq!(
            summaries.each_ref().map(RoleSummary::size_text),
            [
                "8 walls · 345 mm",
                "4 walls · 170–233 mm",
                "11 walls · 140–141 mm",
                "6 walls · 100–345 mm",
            ]
        );
        let counted: usize = summaries.iter().map(|summary| summary.count).sum();
        assert_eq!(counted, house.walls.len());
        assert!(summaries.iter().all(|summary| summary.price.euros > 0.0));
    }

    #[test]
    fn missing_role_has_no_summary() {
        let house = house::parse(
            "House(name: \"Test\", walls: [
                Wall(start: (0, 0), end: (1, 0), thickness: 0.1, height: 3),
            ])",
        )
        .unwrap();
        assert!(RoleSummary::of(WallRole::Exterior, &house).is_none());
    }
}
