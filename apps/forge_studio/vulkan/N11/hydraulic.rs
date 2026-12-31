//! Conservative local-inertial open-channel model. SI units, positive discharge
//! points downstream. This transient experiment does not rewrite a water recipe.
use super::{Answer, AuthoredRiver, Kind, ZoneAuthoringHead, basin, shapes, water_kind, waters};
use serde_json::{Value, json};
#[cfg(flood)]
#[path = "../N12/plain.rs"]
pub(super) mod plain;

#[cfg(studio24)]
#[path = "../N24/water.rs"]
mod falls;
const G: f64 = 9.81;
const MANNING: f64 = 0.038;
#[derive(Clone)]
struct Cell {
    bed: f64,
    reference: f64,
    area: f64,
    volume: f64,
    source: f64,
    crest_length: f64,
    delta: f64,
    demand: f64,
}
impl Cell {
    fn level(&self) -> f64 {
        self.bed + self.volume / self.area
    }
}
struct Face {
    a: usize,
    b: Option<usize>,
    width: f64,
    dx: f64,
    q: f64,
    velocity: f64,
}
struct Reach {
    name: String,
    first: usize,
    len: usize,
    face: Option<usize>,
    axis: Vec<[f64; 2]>,
    chain: Vec<f64>,
    radius: f64,
    closed: bool,
}
fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn xy(c: &forge_project::RiverControlPoint) -> [f64; 2] {
    [c.center_m.x.into(), c.center_m.z.into()]
}
impl Reach {
    fn new(r: &AuthoredRiver, first: usize, width: f64) -> Self {
        let axis = r
            .water
            .river
            .control_points
            .iter()
            .map(xy)
            .collect::<Vec<_>>();
        let mut chain = vec![0.];
        for (i, p) in axis.windows(2).enumerate() {
            chain.push(chain[i] + dist(p[0], p[1]))
        }
        let len = if water_kind(r) == Kind::Lake {
            1
        } else {
            (chain[axis.len() - 1] / 2.0).ceil().max(2.) as usize
        };
        Self {
            name: r.water.name.clone(),
            first,
            len,
            face: None,
            axis,
            chain,
            radius: width * 0.5,
            closed: basin::closed(r),
        }
    }
    fn length(&self) -> f64 {
        self.chain[self.axis.len() - 1]
    }
    fn nearest(&self, p: [f64; 2]) -> (f64, f64) {
        let mut d = f64::INFINITY;
        let mut along = 0.;
        let mut inside = false;
        for (i, s) in self.axis.windows(2).enumerate() {
            let [x, z] = s[0];
            let dx = s[1][0] - x;
            let dz = s[1][1] - z;
            if self.closed && (z > p[1]) != (s[1][1] > p[1]) && p[0] < x + dx * (p[1] - z) / dz {
                inside = !inside
            }
            let t = (((p[0] - x) * dx + (p[1] - z) * dz) / (dx * dx + dz * dz)).clamp(0., 1.);
            let distance = dist([x + t * dx, z + t * dz], p);
            if distance < d {
                d = distance;
                along = self.chain[i] + t * (self.chain[i + 1] - self.chain[i])
            }
        }
        let margin = if self.closed {
            if inside { d } else { -d }
        } else if self.len == 1 {
            let t = along / self.length();
            self.radius * (4. * t * (1. - t)).sqrt() - d
        } else {
            self.radius - d
        };
        (margin, along / self.length())
    }
}
#[derive(Clone, Copy)]
pub(super) struct Weight {
    a: usize,
    b: usize,
    t: f32,
}
#[derive(Clone, Copy)]
pub(super) struct Link {
    main: Weight,
    other: Weight,
    t: f32,
}
pub(super) struct Model {
    cells: Vec<Cell>,
    faces: Vec<Face>,
    reaches: Vec<Reach>,
    start: f64,
    pub elapsed: f64,
    pub injected: f64,
    pub drained: f64,
    pub scale: f64,
    #[cfg(flood)]
    pub plain: Option<plain::Grid>,
}
impl Model {
    pub fn new(h: &ZoneAuthoringHead) -> Answer<Self> {
        if waters(h).is_empty() {
            return Err("Créez une rivière ou un plan d’eau.".into());
        }
        let mut cells = vec![];
        let mut faces = vec![];
        let mut reaches = vec![];
        let network = shapes::network(h);
        for (r, raw) in network.iter().zip(waters(h)) {
            let cp = &raw.water.river.control_points;
            let width = cp
                .iter()
                .map(|p| f64::from(p.surface_width_m))
                .fold(0., f64::max);
            let reach = Reach::new(r, cells.len(), width);
            let dx = reach.length() / reach.len as f64;
            let depth = f64::from(cp[0].bed_depth_m);
            let top = f64::from(cp[0].center_m.y);
            let fall = top - f64::from(cp[cp.len() - 1].center_m.y);
            let area = if reach.closed {
                reach
                    .axis
                    .windows(2)
                    .map(|p| p[0][0] * p[1][1] - p[0][1] * p[1][0])
                    .sum::<f64>()
                    .abs()
                    * 0.5
            } else if reach.len == 1 {
                std::f64::consts::PI * dx * width / 4.
            } else {
                width * dx
            };
            if area <= 0. {
                return Err("Agrandissez le plan d’eau.".into());
            }
            for j in 0..reach.len {
                let level = top - fall * (j as f64 + 0.5) / reach.len as f64;
                let source = if j == 0 {
                    width * depth * f64::from(r.water.surface.flow_speed_mps)
                } else {
                    0.
                };
                cells.push(Cell {
                    reference: level,
                    bed: level - depth,
                    area,
                    volume: depth * area,
                    source,
                    crest_length: if reach.len == 1 {
                        reach.length()
                    } else {
                        2. * dx
                    },
                    delta: 0.,
                    demand: 0.,
                });
            }
            reaches.push(reach)
        }
        for (i, r) in waters(h).iter().enumerate() {
            let channel = &reaches[i];
            if channel.len == 1 {
                continue;
            }
            let dx = channel.length() / channel.len as f64;
            let width = channel.radius * 2.;
            let end = channel.axis[channel.axis.len() - 1];
            let arrival = shapes::receiver(h, r)
                .and_then(|id| waters(h).iter().position(|o| o.id == id))
                .map(|k| {
                    let receive = &reaches[k];
                    let t = receive.nearest(end).1;
                    receive.first + ((t * receive.len as f64) as usize).min(receive.len - 1)
                });
            for j in 0..channel.len {
                let a = channel.first + j;
                let b = if j + 1 == channel.len {
                    arrival
                } else {
                    Some(a + 1)
                };
                faces.push(Face {
                    a,
                    b,
                    width,
                    dx,
                    q: 0.,
                    velocity: r.water.surface.flow_speed_mps.into(),
                });
            }
            reaches[i].face = Some(faces.len() - 1)
        }
        let start = cells.iter().map(|c| c.volume).sum();
        Ok(Self {
            cells,
            faces,
            reaches,
            start,
            elapsed: 0.,
            injected: 0.,
            drained: 0.,
            scale: 1.,
            #[cfg(flood)]
            plain: None,
        })
    }
    pub fn link(&self, p: [f32; 3]) -> Link {
        let q = [p[0] as f64, p[2] as f64];
        let blank = Weight { a: 0, b: 0, t: 0. };
        let mut best = (f64::NEG_INFINITY, blank);
        let mut second = best;
        for r in &self.reaches {
            let (margin, along) = r.nearest(q);
            let x = (along * r.len as f64 - 0.5).clamp(0., (r.len - 1) as f64);
            let a = r.first + x as usize;
            let w = Weight {
                a,
                b: (a + 1).min(r.first + r.len - 1),
                t: x.fract() as f32,
            };
            if margin > best.0 {
                second = best;
                best = (margin, w)
            } else if margin > second.0 {
                second = (margin, w)
            }
        }
        Link {
            main: best.1,
            other: second.1,
            t: (0.5 - (best.0 - second.0) / 4.).max(0.) as f32,
        }
    }
    pub fn shift(&self, l: Link) -> f32 {
        let dh = |i: usize| (self.cells[i].level() - self.cells[i].reference) as f32;
        let v = |w: Weight| dh(w.a) + (dh(w.b) - dh(w.a)) * w.t;
        v(l.main) + (v(l.other) - v(l.main)) * l.t
    }
    pub fn volume(&self) -> f64 {
        let stored = self.cells.iter().map(|c| c.volume).sum::<f64>();
        #[cfg(flood)]
        let stored = stored + self.plain.as_ref().map_or(0., |p| p.volume());
        stored
    }
    pub fn error(&self) -> f64 {
        (self.volume() - self.start - self.injected + self.drained).abs()
    }
    pub fn received(&self) -> f64 {
        self.reaches
            .iter()
            .filter(|r| r.len == 1)
            .map(|r| {
                let c = &self.cells[r.first];
                (c.level() - c.reference) * c.area
            })
            .sum()
    }
    pub fn report(&self) -> Value {
        let rows = self
            .reaches
            .iter()
            .map(|r| {
                let c = &self.cells[r.first + r.len - 1];
                json!([
                    r.name,
                    c.level(),
                    r.face.map(|f| self.faces[f].q),
                    c.level() - c.reference
                ])
            })
            .collect::<Vec<_>>();
        let report = json!({"time":self.elapsed,"inlet":self.cells.iter().map(|c|c.source*self.scale).sum::<f64>(),"out":self.drained,"volume":self.volume()-self.start,"rows":rows});
        #[cfg(flood)]
        let report = {
            let mut r = report;
            r["plain"] = self.plain.as_ref().map_or(Value::Null, |p| p.report());
            r
        };
        report
    }
    pub fn advance(&mut self, seconds: f64) -> Answer<()> {
        let end = self.elapsed + seconds;
        while self.elapsed < end {
            // CFL on the shortest wet reach. Manning friction treated semi-implicitly.
            let dt = self
                .faces
                .iter()
                .map(|e| {
                    let a = &self.cells[e.a];
                    let depth = a.volume / a.area;
                    0.3 * e.dx / (G * depth.max(0.001)).sqrt()
                })
                .fold((end - self.elapsed).min(1. / 60.), f64::min);
            for c in &mut self.cells {
                c.demand = 0.;
                c.delta = c.source * self.scale * dt;
                self.injected += c.delta
            }
            for f in &mut self.faces {
                let a = &self.cells[f.a];
                if let Some(b) = f.b {
                    let b = &self.cells[b];
                    let depth = (a.level().max(b.level()) - a.bed.max(b.bed)).max(0.);
                    f.q = if depth < 0.0001 {
                        0.
                    } else {
                        let area = f.width * depth;
                        let radius = area / (f.width + 2. * depth);
                        let slope = (a.level() - b.level()) / f.dx;
                        (f.q + G * area * slope * dt)
                            / (1.
                                + dt * G * MANNING.powi(2) * f.q.abs()
                                    / (area * radius.powf(4. / 3.)))
                    }
                } else {
                    // Free outlet, normal velocity from the authored inlet.
                    let cell = &self.cells[f.a];
                    let normal_depth = cell.reference - cell.bed;
                    let depth = cell.volume / cell.area;
                    f.q = f.width * depth * f.velocity * (depth / normal_depth).sqrt();
                }
                let donor = if f.q >= 0. { f.a } else { f.b.unwrap_or(f.a) };
                self.cells[donor].demand += f.q.abs() * dt
            }
            // Every incident edge shares the donor budget, including backflow.
            for f in &mut self.faces {
                let donor = if f.q >= 0. { f.a } else { f.b.unwrap_or(f.a) };
                let c = &self.cells[donor];
                if c.demand > c.volume {
                    f.q *= c.volume / c.demand
                }
                let transfer = dt * f.q;
                self.cells[f.a].delta -= transfer;
                if let Some(b) = f.b {
                    self.cells[b].delta += transfer
                } else {
                    self.drained += transfer
                }
            }
            for c in &mut self.cells {
                c.volume += c.delta;
                if !c.volume.is_finite() || c.volume < -1e-8 {
                    return Err("Le calcul du débit a divergé. Réduisez l’apport.".into());
                }
                c.volume = c.volume.max(0.);
                #[cfg(not(flood))]
                {
                    // A lateral weir at 25 cm freeboard removes overflow from this 1D domain.
                    let spill = (1.65
                        * c.crest_length
                        * (c.level() - c.reference - 0.25).max(0.).powf(1.5)
                        * dt)
                        .min(c.volume);
                    c.volume -= spill;
                    self.drained += spill;
                }
            }
            #[cfg(flood)]
            self.plain
                .as_mut()
                .ok_or("La surface du terrain est absente.")?
                .advance(&mut self.cells, dt)?;
            self.elapsed += dt;
            if self.error() > 1e-7 * (1. + self.start + self.injected) {
                return Err("Le volume d’eau n’est plus conservé.".into());
            }
        }
        Ok(())
    }
}
