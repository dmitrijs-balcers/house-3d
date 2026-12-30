use crate::{
    geometry::mesh::only_for_drawing,
    sky::{Sky, SkySystems},
    view::layers::LAWN_LAYER,
};
use bevy::{light::NotShadowCaster, mesh::VertexAttributeValues, prelude::*};

const DISTANCE_METERS: f32 = 800.0;
// why: about three times their real size, which would be only a few pixels wide
const RADIUS_METERS: f32 = 11.0;
const SUN_COLOR: LinearRgba = LinearRgba::rgb(4.0, 3.5, 2.2);
const MOON_COLOR: [f32; 4] = [0.9, 0.9, 0.85, 1.0];
const LOWEST_VISIBLE: f32 = -0.02;

#[derive(Component, Clone, Copy)]
enum Body {
    Sun,
    Moon,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn)
        .add_systems(PostUpdate, follow_camera.in_set(SkySystems));
}

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let sphere = Sphere::new(RADIUS_METERS).mesh().uv(48, 32);
    let mut shining = |body, mesh, material| {
        commands.spawn((
            body,
            Mesh3d(meshes.add(only_for_drawing(mesh))),
            MeshMaterial3d(materials.add(StandardMaterial {
                unlit: true,
                ..material
            })),
            // why: only the 3D view shows this layer
            LAWN_LAYER,
            NotShadowCaster,
            Pickable::IGNORE,
            Visibility::Hidden,
        ));
    };
    shining(
        Body::Sun,
        sphere.clone(),
        StandardMaterial {
            base_color: SUN_COLOR.into(),
            ..default()
        },
    );
    shining(
        Body::Moon,
        lit_from_front(sphere),
        StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            ..default()
        },
    );
}

// why: the dark side of the moon has the color of the sky around it
fn lit_from_front(sphere: Mesh) -> Mesh {
    let colors: Vec<[f32; 4]> = match sphere.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(normals)) => normals
            .iter()
            .map(
                |&[_, _, front]| {
                    if front > 0.0 { MOON_COLOR } else { [0.0; 4] }
                },
            )
            .collect(),
        _ => Vec::new(),
    };
    sphere.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

fn follow_camera(
    sky: Res<Sky>,
    camera: Single<&Transform, (With<Camera3d>, Without<Body>)>,
    mut bodies: Query<(&Body, &mut Transform, &mut Visibility)>,
) {
    for (body, mut transform, mut visibility) in &mut bodies {
        let direction = match body {
            Body::Sun => sky.sun,
            Body::Moon => sky.moon,
        };
        transform.set_if_neq(
            Transform::from_translation(camera.translation + direction * DISTANCE_METERS)
                .with_rotation(Quat::from_rotation_arc(Vec3::Z, sky.sun)),
        );
        // why: the ground ends before the horizon, so a body below it would still be seen
        visibility.set_if_neq(if direction.y > LOWEST_VISIBLE {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}
