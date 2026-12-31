use crate::debug_info::DebugInfo;
use bevy::{
    camera::visibility::{CascadesVisibleEntities, VisibleEntities},
    diagnostic::{Diagnostic, DiagnosticsStore},
    light::{CascadeShadowConfig, DirectionalLightShadowMap},
    pbr::ScreenSpaceAmbientOcclusion,
    prelude::*,
    render::diagnostic::MeshAllocatorDiagnosticPlugin,
    window::RequestRedraw,
};
use std::any::TypeId;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cascade {
    pub(super) end_meters: f32,
    pub(super) meshes: usize,
}

#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub(super) struct SceneFacts {
    pub(super) meshes_in_view: usize,
    pub(super) shadow_map_pixels: usize,
    pub(super) cascades: Vec<Cascade>,
    pub(super) lamps: usize,
    pub(super) samples: u32,
    pub(super) has_shaded_corners: bool,
    pub(super) camera_meters: f32,
    pub(super) mesh_bytes: Option<f64>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<SceneFacts>()
        .add_plugins(MeshAllocatorDiagnosticPlugin)
        .add_systems(Last, observe.run_if(resource_equals(DebugInfo::Shown)));
}

fn observe(
    camera: Single<
        (
            Entity,
            &Transform,
            &VisibleEntities,
            &Msaa,
            Has<ScreenSpaceAmbientOcclusion>,
        ),
        With<Camera3d>,
    >,
    sun: Single<(
        &DirectionalLight,
        &CascadeShadowConfig,
        &CascadesVisibleEntities,
    )>,
    lamps: Query<&ViewVisibility, With<SpotLight>>,
    shadow_map: Res<DirectionalLightShadowMap>,
    diagnostics: Res<DiagnosticsStore>,
    mut facts: ResMut<SceneFacts>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let (camera, place, visible, msaa, has_shaded_corners) = camera.into_inner();
    let (light, config, casters) = sun.into_inner();
    let casters = casters
        .entities
        .get(&camera)
        .filter(|_| light.shadow_maps_enabled);
    let cascades = casters.into_iter().flatten().zip(&config.bounds);
    let now = SceneFacts {
        meshes_in_view: visible.len(TypeId::of::<Mesh3d>()),
        shadow_map_pixels: shadow_map.size,
        cascades: cascades
            .map(|(casters, &end_meters)| Cascade {
                end_meters,
                meshes: casters.entities.len(),
            })
            .collect(),
        lamps: lamps.iter().filter(|visibility| visibility.get()).count(),
        samples: msaa.samples(),
        has_shaded_corners,
        camera_meters: place.translation.length(),
        mesh_bytes: diagnostics
            .get(MeshAllocatorDiagnosticPlugin::slabs_size_diagnostic_path())
            .and_then(Diagnostic::value),
    };
    // why: the panel shows these facts one frame later, and equal facts must let the app sleep again
    if facts.set_if_neq(now) {
        redraw.write(RequestRedraw);
    }
}
