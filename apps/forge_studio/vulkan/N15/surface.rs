//! C2 reconstruction of the flood surface. Only the render adapter sees
//! subdivisions. The solver, contact probes and volume ledger use metre cells.
use super::*;
use bevy::mesh::Indices;
use std::collections::BTreeSet;
const SUB: usize = 3;
fn basis(t: f32) -> [f32; 4] {
    let s = 1. - t;
    [
        s * s * s / 6.,
        (4. - 6. * t * t + 3. * t * t * t) / 6.,
        (4. - 6. * s * s + 3. * s * s * s) / 6.,
        t * t * t / 6.,
    ]
}
fn mix(p: [Vec3; 4], b: [f32; 4]) -> Vec3 {
    p[0] * b[0] + p[1] * b[1] + p[2] * b[2] + p[3] * b[3]
}
fn sample(model: &Model, g: &hydraulic::plain::Grid, i: usize) -> Vec3 {
    let (p, d, a) = g.feather(model, i);
    if !p[1].is_finite() || d < 0.002 {
        return Vec3::ZERO;
    }
    let tone = (d / 0.32).clamp(0., 1.);
    let alpha = if a < 0. {
        (d / 0.045).min(1.).sqrt() * (0.62 + 0.31 * tone)
    } else {
        a
    };
    // Premultiply both height and tint so dry or unvisited neighbours cannot
    // pull the surface underground or imprint squares of dry colour.
    Vec3::new(p[1] * alpha, tone * alpha, alpha)
}
pub(super) fn build(model: &Model, g: &hydraulic::plain::Grid, quads: &BTreeSet<usize>) -> Mesh {
    let mut support = Vec::with_capacity(quads.len());
    let mut marked = vec![false; N * N];
    for &i in quads {
        let x = i % N;
        let z = i / N;
        for v in z.saturating_sub(1)..=(z + 1).min(N - 2) {
            for u in x.saturating_sub(1)..=(x + 1).min(N - 2) {
                let j = v * N + u;
                if !marked[j] {
                    marked[j] = true;
                    support.push(j);
                }
            }
        }
    }
    support.sort_unstable();
    // Row-major traversal needs only four source rows. Each entry is tagged
    // with its absolute index so gaps and disconnected ponds cannot alias.
    let mut cache = vec![(usize::MAX, Vec3::ZERO); 4 * N];
    let mut north = vec![(usize::MAX, [u32::MAX; SUB + 1]); N];
    let mut west = (usize::MAX, [u32::MAX; SUB + 1]);
    let mut positions = Vec::with_capacity(support.len() * (SUB * SUB + 2));
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(positions.capacity());
    let mut triangles = Vec::with_capacity(support.len() * 6 * SUB * SUB);
    let weights: [_; SUB + 1] = std::array::from_fn(|i| basis(i as f32 / SUB as f32));
    for i in support {
        let x = i % N;
        let z = i / N;
        let mut kernel = [[Vec3::ZERO; 4]; 4];
        for (dz, row) in kernel.iter_mut().enumerate() {
            let v = (z + dz).saturating_sub(1).min(N - 1);
            for (dx, value) in row.iter_mut().enumerate() {
                let u = (x + dx).saturating_sub(1).min(N - 1);
                let j = v * N + u;
                let entry = &mut cache[j % (4 * N)];
                if entry.0 != j {
                    *entry = (j, sample(model, g, j));
                }
                *value = entry.1;
            }
        }
        let mut ids = [[u32::MAX; SUB + 1]; SUB + 1];
        let fallback = kernel
            .iter()
            .flatten()
            .filter(|v| v.z > 0.)
            .map(|v| v.x / v.z)
            .fold(f32::NEG_INFINITY, f32::max);
        if !fallback.is_finite() {
            continue;
        }
        let columns = weights.map(|b| kernel.map(|row| mix(row, b)));
        for (v, b) in weights.iter().enumerate() {
            for (u, col) in columns.iter().enumerate() {
                // Surface samples coincide at cell edges. Keep independent
                // vertices at dry edges where the fallback height is local.
                let shared = if v == 0 && north[x].0 == i {
                    north[x].1[u]
                } else if u == 0 && west.0 == i {
                    west.1[v]
                } else {
                    u32::MAX
                };
                if shared != u32::MAX && colors[shared as usize][3] > 0.000001 {
                    ids[v][u] = shared;
                    continue;
                }
                ids[v][u] = positions.len() as u32;
                let a = mix(*col, *b);
                let (height, t) = if a.z > 1e-6 {
                    (a.x / a.z, a.y / a.z)
                } else {
                    (fallback, 0.)
                };
                let opacity = a.z.clamp(0., 1.);
                let alpha = opacity * opacity * (3. - 2. * opacity);
                colors.push([
                    0.041 - 0.027 * t,
                    0.235 - 0.135 * t,
                    0.238 - 0.102 * t,
                    alpha,
                ]);
                positions.push([
                    (x * SUB + u) as f32 / SUB as f32 - 256.,
                    height,
                    (z * SUB + v) as f32 / SUB as f32 - 256.,
                ]);
            }
        }
        north[x] = (i + N, ids[SUB]);
        west = (i + 1, ids.map(|row| row[SUB]));
        for rows in ids.windows(2) {
            for u in 0..SUB {
                let (a, b, c, d) = (rows[0][u], rows[0][u + 1], rows[1][u], rows[1][u + 1]);
                triangles.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }
    #[cfg(studio24)]
    let normals = model.water_finish(&mut positions, &mut colors, &mut triangles);
    #[cfg(not(studio24))]
    let normals = vec![[0., 1., 0.]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(triangles))
}
