//! Join both incident shore segments at each waterline vertex. The wet strip
//! follows the water and the outer edge fades into the unmodified terrain.
use super::*;
use bevy::{
    asset::RenderAssetUsages, mesh::VertexAttributeValues,
    render::render_resource::PrimitiveTopology,
};
use std::collections::BTreeMap;
#[derive(Component)]
pub(super) struct Shore;
fn key(v: Vec3) -> (i32, i32) {
    ((v.x * 1000.).round() as i32, (v.z * 1000.).round() as i32)
}
fn noise(p: Vec2) -> f32 {
    (0.4 * (p.x * 1.77 + p.y * 0.91).sin()
        + 0.35 * (p.y * 4.12 - p.x * 0.83).cos()
        + 0.25 * (p.x * 8.6 + p.y * 6.4).sin())
        * 0.5
        + 0.5
}
pub(super) fn finish(input: &Mesh, doc: &TerrainDocument) -> Answer<Mesh> {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        input.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Err("Rive sans sommets.".into());
    };
    let plan = TerrainGenerationPlan::from_document(doc).map_err(err)?;
    let mut normals = BTreeMap::<_, Vec2>::new();
    for s in positions.as_chunks::<6>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(s[i]));
        let normal = (c - a).xz().normalize_or_zero();
        for q in [a, b] {
            *normals.entry(key(q)).or_default() += normal
        }
    }
    let mut pos = vec![];
    let mut colors = vec![];
    let mut uv = vec![];
    let station = |p: Vec3| -> Answer<[_; 5]> {
        let v = normals[&key(p)].normalize_or_zero();
        let n = noise(p.xz());
        let mut row = [(p, [0.; 4], p.xz()); 5];
        for (i, (t, tone, opacity)) in [
            (0., [0.065, 0.058, 0.035], 1.),
            (0.17, [0.145, 0.113, 0.062], 1.),
            (0.43, [0.23, 0.178, 0.088], 0.96),
            (0.73, [0.22, 0.201, 0.092], 0.6),
            (1., [0.19, 0.206, 0.079], 0.),
        ]
        .into_iter()
        .enumerate()
        {
            let q =
                (p.xz() + v * (0.62 + 0.74 * n) * t).clamp(Vec2::splat(-256.), Vec2::splat(256.));
            let ground = plan.surface_height_at(q.x, q.y).map_err(err)?;
            let y = p.y + (ground - p.y) * t + 0.035 * (t * std::f32::consts::PI).sin() + 0.009 * t;
            let tint = 0.63 + 0.60 * noise(q);
            row[i] = (
                Vec3::new(q.x, y, q.y),
                [tone[0] * tint, tone[1] * tint, tone[2] * tint, opacity],
                p.xz(),
            );
        }
        Ok(row)
    };
    for s in positions.as_chunks::<6>().0 {
        let a = station(s[0].into())?;
        let b = station(s[1].into())?;
        for j in 0..4 {
            for (p, c, anchor) in [a[j], b[j], a[j + 1], a[j + 1], b[j], b[j + 1]] {
                pos.push(p.to_array());
                colors.push(c);
                uv.push(anchor.to_array());
            }
        }
    }
    Ok(Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; pos.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv))
}
