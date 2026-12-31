//! Surface-only capillary waves, shore foam and short falls at flowing drops.
use super::{Model, Reach};
use bevy::prelude::*;
fn station(r: &Reach, index: usize) -> Vec2 {
    let distance = (index as f64 + 0.5) * r.length() / r.len as f64;
    let j = r
        .chain
        .partition_point(|s| *s <= distance)
        .clamp(1, r.chain.len() - 1);
    let at = |i: usize| Vec2::from_array(r.axis[i].map(|v| v as f32));
    at(j - 1).lerp(
        at(j),
        ((distance - r.chain[j - 1]) / (r.chain[j] - r.chain[j - 1]).max(1e-6)) as f32,
    )
}
impl Model {
    pub(crate) fn water_finish(
        &self,
        points: &mut Vec<[f32; 3]>,
        colors: &mut Vec<[f32; 4]>,
        indices: &mut Vec<u32>,
    ) -> Vec<[f32; 3]> {
        let t = self.elapsed as f32;
        let mut normals = Vec::with_capacity(points.len());
        for ([x, _, z], c) in points.iter().zip(colors.iter_mut()) {
            let a = (x * 3.2 + z * 2.7 - t * 3.1).sin();
            let b = (z * 6.8 - x * 1.9 + t * 2.5 + a * 0.52).cos();
            let d = (0.235 - c[1]) / 0.135;
            let foam = (1. - (d - 0.18).abs() * 6.).max(0.) * (a + b * 0.65 - 0.32).max(0.) * 0.31;
            let mix = Vec3::new(c[0], c[1], c[2]) * Vec3::new(0.73, 0.84, 0.94);
            let tint = mix.lerp(Vec3::new(0.72, 0.81, 0.79), foam);
            c[..3].copy_from_slice(&tint.to_array());
            // Preserve opaque coverage at the overlapping authored bed.
            c[3] *= 1. - 0.17 * (1. - c[3]);
            normals.push(
                Vec3::new(0.041 * a - 0.023 * b, 1., 0.034 * a + 0.056 * b)
                    .normalize()
                    .to_array(),
            );
        }
        for r in &self.reaches {
            let Some(last) = r.face else { continue };
            for j in 0..r.len.saturating_sub(1) {
                let face = &self.faces[last + 1 - r.len + j];
                let high = &self.cells[r.first + j];
                let low = &self.cells[r.first + j + 1];
                let drop = (high.level() - low.level()) as f32;
                if drop < 0.24 || face.q <= 0.01 || high.volume <= 0.01 {
                    continue;
                }
                let from = station(r, j);
                let to = station(r, j + 1);
                let tangent = (to - from).normalize_or_zero();
                let side = tangent.perp() * r.radius as f32 * 0.76;
                let start = points.len() as u32;
                for v in 0..=8 {
                    let f = v as f32 / 8.;
                    for u in 0..=12 {
                        let k = u as f32 / 6. - 1.;
                        let p = from.lerp(to, f) + side * k;
                        let streak =
                            (k * 21. + (k * 13.).sin() + f * 11. - t * 8.).cos() * 0.5 + 0.5;
                        let foam = f.powi(6) * 0.46 + streak * 0.29;
                        let y = high.level() as f32 - drop * f * f + 0.047 + streak * 0.026;
                        points.push([p.x, y, p.y]);
                        let rise = 2. * drop * f / from.distance(to).max(0.1);
                        normals.push(
                            Vec3::new(tangent.x * rise, 1., tangent.y * rise)
                                .normalize()
                                .to_array(),
                        );
                        colors.push([
                            0.11 + foam,
                            0.32 + foam * 0.71,
                            0.34 + foam * 0.72,
                            (0.73 + foam * 0.31) * (1. - k.abs().powi(8)),
                        ]);
                        if v < 8 && u < 12 {
                            let a = start + v * 13 + u;
                            indices.extend_from_slice(&[a, a + 1, a + 13, a + 1, a + 14, a + 13]);
                        }
                    }
                }
            }
        }
        normals
    }
}
