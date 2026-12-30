use crate::{
    house::{House, paintable::Paintable, roof::Roofs, wall::WallRole},
    inspect::cutaway::LayerBlock,
    surfaces::surface::Surfaces,
    view::camera::View,
};
use bevy::{
    camera::visibility::VisibilitySystems, input::common_conditions::input_just_pressed,
    platform::collections::HashMap, prelude::*,
};

const WALL_TYPES_KEY: KeyCode = KeyCode::KeyW;

impl WallRole {
    pub(crate) const ALL: [Self; 4] = [
        Self::Exterior,
        Self::LoadBearing,
        Self::Partition,
        Self::Outdoor,
    ];

    // why: from the Okabe-Ito palette, which stays distinct for color-blind people
    pub(crate) fn color(self) -> Color {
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

    pub(crate) fn are_visible_in(self, view: View) -> bool {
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
            color_walls
                .run_if(
                    resource_exists::<House>.and_then(
                        resource_changed::<WallTypes>
                            .or_else(resource_changed::<View>)
                            .or_else(resource_changed::<House>),
                    ),
                )
                .before(VisibilitySystems::VisibilityPropagate),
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
