use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

pub(crate) fn triangle_mesh(positions: Vec<Vec3>, indices: Vec<u32>) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

// why: vertices run along each row, and the front faces the side from which the rows go up and the columns right
pub(crate) fn grid_triangles(rows: u32, columns: u32) -> Vec<u32> {
    (1..rows)
        .flat_map(|above| (1..columns).map(move |right| (above, right)))
        .flat_map(|(above, right)| {
            let corner = (above - 1) * columns + right - 1;
            let above = corner + columns;
            [corner, corner + 1, above, corner + 1, above + 1, above]
        })
        .collect()
}

// why: large meshes that nothing reads again would otherwise stay in memory twice
pub(crate) fn only_for_drawing(mut mesh: Mesh) -> Mesh {
    mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
    mesh
}
