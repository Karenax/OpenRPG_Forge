//! Signed velocity at the feet from the same discharges that move water.
use super::{Grid, LAND, Model, N, xz};
impl Grid {
    #[cfg(not(swim))]
    pub(crate) fn overlay_weight(&self, i: usize) -> f32 {
        if self.owner[i] == LAND { 1. } else { 0. }
    }
    pub(super) fn record(&mut self, i: usize, j: usize, q: f64, both: bool) {
        let a = xz(i);
        let b = xz(j);
        for k in 0..2 {
            // Mean of the fluxes on the two opposite one-metre faces.
            let v = 0.5 * q * f64::from(b[k] - a[k]);
            self.flux[j][k] += v;
            if both {
                self.flux[i][k] += v;
            }
        }
    }
    // Sample only reached land cells. Closed banks must not be tinted by
    // a rise in the channel alone.
    pub(crate) fn shore_depth(&self, [x, z]: [f32; 2]) -> f32 {
        let mut depth = 0.;
        let mut weight = 0.;
        for v in z.round() as i32 - 1..=z.round() as i32 + 1 {
            for u in x.round() as i32 - 1..=x.round() as i32 + 1 {
                if u.abs() > 256 || v.abs() > 256 {
                    continue;
                }
                let i = (v + 256) as usize * N + (u + 256) as usize;
                if self.owner[i] != LAND {
                    continue;
                }
                let w = (1.65 - (u as f32 - x).abs()) * (1.65 - (v as f32 - z).abs());
                weight += w;
                depth += w * self.depth[i] as f32;
            }
        }
        depth / weight.max(0.5)
    }
}
impl Model {
    fn node(&self, g: &Grid, i: usize) -> Option<(f32, [f32; 2])> {
        let id = g.owner[i];
        if id == LAND {
            return (g.depth[i] >= 0.002).then(|| {
                (
                    (g.bed[i] + g.depth[i]) as f32,
                    g.flux[i].map(|q| (q / g.depth[i].max(0.02)) as f32),
                )
            });
        }
        let c = &self.cells[id];
        let r = self
            .reaches
            .iter()
            .find(|r| (r.first..r.first + r.len).contains(&id))?;
        let mut velocity = [0.; 2];
        if let Some(last) = r.face {
            let k = id - r.first;
            let face = last + 1 - r.len + k;
            let f = &self.faces[face];
            let along = (k as f64 + 0.5) * f.dx;
            let n = r
                .chain
                .partition_point(|s| *s <= along)
                .clamp(1, r.axis.len() - 1);
            let ds = (r.chain[n] - r.chain[n - 1]).max(1e-6);
            let incoming = if k == 0 {
                c.source * self.scale
            } else {
                self.faces[face - 1].q
            };
            let speed = (f.q + incoming) * 0.5 / (f.width * (c.volume / c.area).max(0.02));
            velocity =
                std::array::from_fn(|j| ((r.axis[n][j] - r.axis[n - 1][j]) * speed / ds) as f32);
        }
        (c.volume > 0.).then_some((c.level() as f32, velocity))
    }
    pub(crate) fn contact(&self, [x, z]: [f32; 2], feet: f32) -> (f32, [f32; 2]) {
        let mut depth = 0.;
        let mut flow = [0.; 2];
        let Some(g) = self.plain.as_ref() else {
            return (depth, flow);
        };
        for u in [x.floor(), x.floor() + 1.] {
            for v in [z.floor(), z.floor() + 1.] {
                if u.abs() > 256. || v.abs() > 256. {
                    continue;
                }
                let i = (v + 256.) as usize * N + (u + 256.) as usize;
                if let Some((level, speed)) = self.node(g, i) {
                    let d = (level - feet).max(0.) * (1. - (x - u).abs()) * (1. - (z - v).abs());
                    depth += d;
                    for k in 0..2 {
                        flow[k] += speed[k] * d;
                    }
                }
            }
        }
        (depth, flow.map(|q| q / depth.max(0.01)))
    }
    pub(crate) fn station(&self, clear: impl Fn([f32; 2]) -> bool) -> Option<([f32; 2], f32)> {
        let g = self.plain.as_ref()?;
        let mut best = None;
        let mut score = 0.;
        let mut try_point = |p: [f32; 2]| {
            let Ok(y) = g.plan.surface_height_at(p[0], p[1]) else {
                return;
            };
            let (d, [vx, vz]) = self.contact(p, y);
            let speed = vx.hypot(vz);
            let value = speed * d.min(0.85);
            if (0.08..=1.42).contains(&d) && speed > 0.06 && value > score && clear(p) {
                best = Some((p, y));
                score = value;
            }
        };
        for r in &self.reaches {
            if r.face.is_none() {
                continue;
            }
            for p in r.axis.windows(2) {
                let count = super::super::dist(p[0], p[1]).ceil() as usize;
                for k in 0..count {
                    try_point(std::array::from_fn(|j| {
                        (p[0][j] + (p[1][j] - p[0][j]) * (k as f64 + 0.5) / count as f64) as f32
                    }))
                }
            }
        }
        if best.is_none() {
            return g
                .active()
                .filter_map(|i| {
                    let p = xz(i);
                    let d = g.depth[i];
                    let speed = g.flux[i][0].hypot(g.flux[i][1]) / d;
                    ((0.08..=1.42).contains(&d) && speed > 0.06 && clear(p)).then_some((
                        p,
                        g.bed[i] as f32,
                        speed * d,
                    ))
                })
                .max_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(p, y, _)| (p, y));
        }
        best
    }
}
