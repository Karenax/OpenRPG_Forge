//! The flood sheet crosses the old waterline, then fades inside the bed.
//! These extra vertices carry no simulated mass.
use super::{Grid, LAND, Model, N, xz};
use std::collections::BTreeSet;

fn neighborhood(i: usize, r: usize) -> impl Iterator<Item = (usize, usize)> {
    let (u, v) = (i % N, i / N);
    (v.saturating_sub(r)..=(v + r).min(N - 1)).flat_map(move |z| {
        (u.saturating_sub(r)..=(u + r).min(N - 1))
            .map(move |x| (z * N + x, u.abs_diff(x).pow(2) + v.abs_diff(z).pow(2)))
    })
}
impl Grid {
    pub(crate) fn extend_bed(&self, i: usize, quads: &mut BTreeSet<usize>) {
        if !neighborhood(i, 1).any(|(j, _)| self.owner[j] != LAND) {
            return;
        }
        // Every nonzero vertex must have all four incident quads, including
        // diagonal contacts. Otherwise the blend stops in a visible staircase.
        for (k, _) in neighborhood(i, 3).filter(|&(j, _)| self.owner[j] != LAND) {
            let x = k % N;
            let z = k / N;
            if x > 0 && z > 0 {
                quads.insert(k - N - 1);
            }
            if x + 1 < N && z > 0 {
                quads.insert(k - N);
            }
            if x > 0 && z + 1 < N {
                quads.insert(k - 1);
            }
            if x + 1 < N && z + 1 < N {
                quads.insert(k);
            }
        }
    }
    pub(crate) fn feather(&self, model: &Model, i: usize) -> ([f32; 3], f32, f32) {
        let (mut p, d) = model.sample_ground(i);
        let inside = self.owner[i] != LAND;
        if !inside && d < 0.002 {
            return (p, 0., 0.);
        }
        let mut high = f32::NEG_INFINITY;
        for (j, _) in neighborhood(i, 1) {
            if self.owner[j] != LAND {
                high = high.max(model.cells[self.owner[j]].level() as f32);
            }
        }
        // Keep the entire interface triangle above the rendered river, not
        // just its inner vertex. Water drops outside that row as before.
        if high.is_finite() {
            p[1] = p[1].max(high + 0.045);
        }
        if !inside {
            return (
                p,
                d,
                if high.is_finite() {
                    (d / 0.09).min(1.)
                } else {
                    -1.
                },
            );
        }
        let mut sum = 0.;
        let mut zone = 0.;
        let mut depth = 0.;
        for (j, dist) in neighborhood(i, 3) {
            let weight = (1. - dist as f32 / 12.).max(0.).powi(2);
            if self.owner[j] != LAND {
                continue;
            }
            let h = self.depth[j] as f32;
            sum += weight * (h / 0.05).min(1.);
            zone += weight;
            depth += weight * h;
        }
        let mix = (sum / 2.5).clamp(0., 1.);
        let opacity = mix * mix * (3. - 2. * mix);
        (p, (depth / zone.max(0.01)).clamp(0.08, 0.42), opacity)
    }
}
impl Model {
    pub(crate) fn column(&self, p: [f32; 2]) -> Option<(f32, f32, [f32; 2])> {
        let g = self.plain.as_ref()?;
        let bed = g.plan.surface_height_at(p[0], p[1]).ok()?;
        let (depth, flow) = self.contact(p, bed);
        Some((bed, bed + depth, flow))
    }
    pub(crate) fn pool(&self, clear: impl Fn([f32; 2]) -> bool) -> Option<([f32; 2], f32)> {
        let g = self.plain.as_ref()?;
        let mut best = None;
        let mut high = 0.;
        for (i, &id) in g.owner.iter().enumerate() {
            if id == LAND && g.depth[i] < 1.25 {
                continue;
            }
            let p = xz(i);
            let Some((bed, level, [vx, vz])) = self.column(p) else {
                continue;
            };
            let depth = level - bed;
            if depth < 1.25 {
                continue;
            }
            let score = depth - 0.65 * vx.hypot(vz);
            if score > high && clear(p) {
                best = Some((p, bed));
                high = score;
            }
        }
        best
    }
}
