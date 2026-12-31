//! Bidirectional coupling between the 1D reaches and the 1 m terrain grid.
//! Store depths (equal to cubic metres on a square metre) outside the authored
//! waters only. The map perimeter is closed. No elapsed time or GPU state here.
use super::{Answer, Cell, Link, Model};
use forge_project::TerrainDocument;
use forge_world::TerrainGenerationPlan;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) const N: usize = 513;
#[cfg(swim)]
#[path = "../N14/blend.rs"]
mod blend;
#[cfg(current)]
#[path = "../N13/current.rs"]
mod current;
const COUNT: usize = N * N;
const LAND: usize = usize::MAX;
const WET: f64 = 0.01;
fn xz(i: usize) -> [f32; 2] {
    [(i % N) as f32 - 256., (i / N) as f32 - 256.]
}
fn adjacent(i: usize) -> impl Iterator<Item = usize> {
    let x = i % N;
    [
        i.wrapping_sub(N),
        i + N,
        if x == 0 { COUNT } else { i - 1 },
        if x == N - 1 { COUNT } else { i + 1 },
    ]
    .into_iter()
    .filter(|j| *j < COUNT)
}
struct Bank {
    #[cfg(current)]
    source: usize,
    reach: usize,
    ground: usize,
    crest: f64,
    width: f64,
    transfer: f64,
}
pub(crate) struct Grid {
    #[cfg(current)]
    flux: Vec<[f64; 2]>,
    plan: TerrainGenerationPlan,
    bed: Vec<f64>,
    depth: Vec<f64>,
    delta: Vec<f64>,
    owner: Vec<usize>,
    visited: Vec<bool>,
    active: Vec<usize>,
    banks: Vec<Bank>,
    demands: Vec<f64>,
    pub spilled: f64,
    pub returned: f64,
    pub peak_area: usize,
}
impl Model {
    pub(crate) fn attach(
        &mut self,
        doc: &TerrainDocument,
        samples: &BTreeMap<[i32; 2], Link>,
    ) -> Answer<()> {
        let plan = TerrainGenerationPlan::from_document(doc).map_err(|e| e.to_string())?;
        let mut grid = Grid {
            #[cfg(current)]
            flux: vec![[0.; 2]; COUNT],
            plan,
            bed: vec![f64::NAN; COUNT],
            depth: vec![0.; COUNT],
            delta: vec![0.; COUNT],
            owner: vec![LAND; COUNT],
            visited: vec![false; COUNT],
            active: vec![],
            banks: vec![],
            demands: vec![0.; self.cells.len()],
            spilled: 0.,
            returned: 0.,
            peak_area: 0,
        };
        // Surface tessellation already includes every whole metre inside the
        // actual perimeter, including tapered ends and concave bays.
        let mut inside = vec![];
        for (&[x, z], link) in samples {
            if x % 1000 != 0 || z % 1000 != 0 {
                continue;
            }
            if !(-256000..=256000).contains(&x) || !(-256000..=256000).contains(&z) {
                return Err("Le cours d’eau sort du terrain.".into());
            }
            let i = (256 + z / 1000) as usize * N + (256 + x / 1000) as usize;
            grid.owner[i] = if link.main.t < 0.5 {
                link.main.a
            } else {
                link.main.b
            };
            inside.push(i);
        }
        let mut lengths = vec![0usize; self.cells.len()];
        for i in inside {
            let reach = grid.owner[i];
            for j in adjacent(i) {
                if grid.owner[j] != LAND {
                    continue;
                }
                let [x, z] = xz(i);
                let [u, v] = xz(j);
                let ridge = grid
                    .plan
                    .surface_height_at((x + u) * 0.5, (z + v) * 0.5)
                    .map_err(|e| e.to_string())? as f64;
                let crest = (self.cells[reach].reference + 0.25)
                    .max(grid.height(j)?)
                    .max(ridge);
                grid.banks.push(Bank {
                    #[cfg(current)]
                    source: i,
                    reach,
                    ground: j,
                    crest,
                    width: 0.,
                    transfer: 0.,
                });
                lengths[reach] += 1;
            }
        }
        for b in &mut grid.banks {
            b.width = (self.cells[b.reach].crest_length / lengths[b.reach] as f64).min(1.);
        }
        self.plain = Some(grid);
        Ok(())
    }
}
impl Grid {
    fn height(&mut self, i: usize) -> Answer<f64> {
        if self.bed[i].is_nan() {
            let [x, z] = xz(i);
            self.bed[i] = self
                .plan
                .surface_height_at(x, z)
                .map_err(|e| e.to_string())? as f64;
        }
        Ok(self.bed[i])
    }
    fn activate(&mut self, i: usize) -> Answer<()> {
        if !self.visited[i] {
            self.visited[i] = true;
            self.active.push(i);
            // Diagonals are needed by the render adapter, but cannot carry flux.
            for j in adjacent(i) {
                self.height(j)?;
                for k in adjacent(j) {
                    self.height(k)?;
                }
            }
        }
        Ok(())
    }
    #[cfg(dry)]
    pub(crate) fn dry_patch(&self, [x, z]: [f32; 2], radius: f32) -> bool {
        if x.abs().max(z.abs()) + radius > 256. {
            return false;
        }
        let mut clean = true;
        for v in (z - radius).floor() as i32..=(z + radius).ceil() as i32 {
            for u in (x - radius).floor() as i32..=(x + radius).ceil() as i32 {
                let i = (v + 256) as usize * N + (u + 256) as usize;
                if self.owner[i] != LAND || self.depth[i] > 0.000001 {
                    clean = false;
                    break;
                }
            }
            if !clean {
                break;
            }
        }
        clean
    }
    pub fn volume(&self) -> f64 {
        self.active.iter().map(|&i| self.depth[i]).sum()
    }
    pub fn area(&self) -> usize {
        self.active
            .iter()
            .filter(|&&i| self.depth[i] >= WET)
            .count()
    }
    pub fn remote_area(&self) -> usize {
        self.active
            .iter()
            .filter(|&&i| self.depth[i] >= WET && adjacent(i).all(|j| self.owner[j] == LAND))
            .count()
    }
    pub fn report(&self) -> Value {
        let max = self
            .active
            .iter()
            .map(|&i| self.depth[i])
            .fold(0., f64::max);
        json!({"area":self.area(),"peak":self.peak_area,"stored":self.volume(),"max":max,"spill":self.spilled,"return":self.returned})
    }
    pub(super) fn advance(&mut self, cells: &mut [Cell], dt: f64) -> Answer<()> {
        // Compute all signed exchanges before mutating either reservoir.
        #[cfg(current)]
        for &i in &self.active {
            self.flux[i] = [0.; 2];
        }
        self.demands.fill(0.);
        for face in &mut self.banks {
            let i = face.ground;
            let c = &cells[face.reach];
            let h = (c.level() - face.crest).max(0.);
            let back = (self.bed[i] + self.depth[i] - face.crest).max(0.);
            face.transfer = dt * 1.65 * face.width * (h * h.sqrt() - back * back.sqrt());
            if face.transfer > 0. {
                self.demands[face.reach] += face.transfer
            } else {
                self.delta[i] -= face.transfer
            }
        }
        for (c, demand) in cells.iter().zip(&mut self.demands) {
            *demand = if *demand > c.volume {
                c.volume / *demand
            } else {
                1.
            };
        }
        for face in &mut self.banks {
            let i = face.ground;
            face.transfer *= if face.transfer >= 0. {
                self.demands[face.reach]
            } else if self.delta[i] > self.depth[i] {
                self.depth[i] / self.delta[i]
            } else {
                1.
            };
        }
        for face in &self.banks {
            self.delta[face.ground] = 0.;
        }
        for k in 0..self.banks.len() {
            let b = &self.banks[k];
            let i = b.ground;
            let q = b.transfer;
            if q == 0. {
                continue;
            }
            cells[b.reach].volume -= q;
            #[cfg(current)]
            self.record(b.source, i, q / dt, false);
            self.spilled += q.max(0.);
            self.returned += (-q).max(0.);
            self.depth[i] = (self.depth[i] + q).max(0.);
            self.activate(i)?;
        }
        // Manning diffusive wave over the four terrain faces. Each face only
        // transfers from the higher head. Limit each flux by equalization and
        // the sum of all withdrawals by the water available before the step.
        let len = self.active.len();
        for n in 0..len {
            let i = self.active[n];
            let d = self.depth[i];
            if d < 1e-8 {
                continue;
            }
            let level = self.bed[i] + d;
            let mut flux = [(0usize, 0.); 4];
            let mut sum = 0.;
            for (k, j) in adjacent(i).enumerate() {
                if self.owner[j] != LAND {
                    continue;
                }
                let slope = level - (self.bed[j] + self.depth[j]);
                let mobile = level - self.bed[i].max(self.bed[j]);
                if slope <= 0. || mobile <= 0. {
                    continue;
                }
                let amount = (dt * mobile.powf(5. / 3.) * slope.sqrt() / 0.055)
                    .min(slope * 0.25)
                    .min(mobile * 0.25);
                flux[k] = (j, amount);
                sum += amount
            }
            if sum == 0. {
                continue;
            }
            let scale = (d / sum).min(1.);
            for (j, q) in flux {
                if q == 0. {
                    continue;
                }
                self.activate(j)?;
                #[cfg(current)]
                self.record(i, j, q * scale / dt, true);
                self.delta[i] -= q * scale;
                self.delta[j] += q * scale
            }
        }
        let mut area = 0;
        for &i in &self.active {
            let d = self.depth[i] + self.delta[i];
            self.delta[i] = 0.;
            if !d.is_finite() || d < -1e-8 {
                return Err("Le volume d’eau sur le terrain est incohérent.".into());
            }
            self.depth[i] = d.max(0.);
            area += usize::from(d >= WET)
        }
        self.peak_area = self.peak_area.max(area);
        Ok(())
    }
    pub fn active(&self) -> impl Iterator<Item = usize> + '_ {
        self.active
            .iter()
            .copied()
            .filter(|&i| self.depth[i] >= 0.002)
    }
}
impl Model {
    // Geometry consumes the same grid, never an elevation threshold across
    // the whole valley. An unwetted depression therefore remains dry.
    pub(crate) fn sample_ground(&self, i: usize) -> ([f32; 3], f32) {
        let Some(g) = self.plain.as_ref() else {
            return ([0.; 3], 0.);
        };
        let [x, z] = xz(i);
        let (y, d) = if g.owner[i] != LAND {
            let c = &self.cells[g.owner[i]];
            (c.level() - 0.012, (c.level() - c.reference).max(0.))
        } else {
            (g.bed[i] + g.depth[i] + 0.012, g.depth[i])
        };
        ([x, y as f32, z], d as f32)
    }
}
