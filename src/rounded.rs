use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

pub(crate) fn rounded_box(size: Vec3, rounding: f32) -> Mesh {
    let (mesh, rounded_normals) = rounded_block(size / 2.0, rounding);
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, rounded_normals)
}

pub(crate) fn rounded_block(half_size: Vec3, rounding: f32) -> (Mesh, Vec<Vec3>) {
    const SIDES: [(Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y),
        (Vec3::Y, Vec3::Z),
        (Vec3::NEG_Y, Vec3::Z),
        (Vec3::Z, Vec3::X),
        (Vec3::NEG_Z, Vec3::X),
    ];
    const LINES: u32 = 6;
    let radius = rounding.min(half_size.min_element());
    let core = half_size - radius;
    let lines = |axis: Vec3| {
        let half = half_size.dot(axis.abs());
        let flat = half - radius;
        let bend = half - radius / 2.0;
        [-half, -bend, -flat, flat, bend, half].map(|distance| axis * distance)
    };
    let mut positions = Vec::new();
    let mut flat_normals = Vec::new();
    let mut rounded_normals = Vec::new();
    let mut indices = Vec::new();
    for (side, (normal, across)) in (0_u32..).zip(SIDES) {
        for up in lines(normal.cross(across)) {
            for along in lines(across) {
                let on_box = normal * half_size + up + along;
                let inner = on_box.clamp(-core, core);
                let outward = (on_box - inner).normalize_or(normal);
                positions.push(inner + outward * radius);
                flat_normals.push(normal);
                rounded_normals.push(outward);
            }
        }
        for row in 0..LINES - 1 {
            for column in 0..LINES - 1 {
                let corner = (side * LINES + row) * LINES + column;
                let above = corner + LINES;
                indices.extend([corner, corner + 1, above + 1, corner, above + 1, above]);
            }
        }
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, flat_normals)
    .with_inserted_indices(Indices::U32(indices));
    (mesh, rounded_normals)
}
