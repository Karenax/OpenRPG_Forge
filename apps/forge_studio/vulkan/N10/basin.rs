//! A closed, still WaterDocument describes the perimeter. The interior, shore,
//! vegetation exclusion and water mesh are rebuilt, never stored as extra objects.
use super::*;
use bevy::{
    asset::RenderAssetUsages, mesh::VertexAttributeValues,
    render::render_resource::PrimitiveTopology,
};
pub(super) fn closed(r: &AuthoredRiver) -> bool {
    let p = &r.water.river.control_points;
    water_kind(r) == Kind::Lake && p.len() >= 4 && p.first() == p.last()
}
pub(super) fn contour(line: &[[f32; 2]]) -> Answer<Vec<[f32; 2]>> {
    if !(3..=127).contains(&line.len()) {
        return Err("Placez de 3 à 127 points autour de l’eau.".into());
    }
    let mut p = line.to_vec();
    p.push(p[0]);
    let v = p.iter().copied().map(Vec2::from).collect::<Vec<_>>();
    let mut area = 0.;
    for (i, s) in v.windows(2).enumerate() {
        let a = s[0];
        let b = s[1];
        let d = b - a;
        if d.length() < 0.5 {
            return Err("Espacez les points de la rive d’au moins 50 cm.".into());
        }
        area += a.perp_dot(b - a);
        let turn = v[(i + 2) % line.len()] - b;
        if d.normalize().dot(turn.normalize_or_zero()) < -0.995 {
            return Err("Écartez les deux côtés de la pointe.".into());
        }
        for (j, t) in v.windows(2).enumerate().skip(i + 2) {
            if i == 0 && j == line.len() - 1 {
                continue;
            }
            let e = t[1] - t[0];
            if a.min(b).cmple(t[0].max(t[1])).all()
                && t[0].min(t[1]).cmple(a.max(b)).all()
                && d.perp_dot(t[0] - a) * d.perp_dot(t[1] - a) <= 0.
                && e.perp_dot(a - t[0]) * e.perp_dot(b - t[0]) <= 0.
            {
                return Err("Les rives se croisent. Déplacez un point du contour.".into());
            }
        }
    }
    if area.abs() < 8. {
        return Err("Agrandissez le plan d’eau à au moins 4 m².".into());
    }
    Ok(p)
}
fn ring(r: &AuthoredRiver) -> Vec<Vec2> {
    r.water
        .river
        .control_points
        .iter()
        .map(|p| Vec2::new(p.center_m.x, p.center_m.z))
        .collect()
}
fn inside(p: &[Vec2], q: Vec2) -> bool {
    p.windows(2)
        .filter(|s| {
            let [a, b] = [s[0], s[1]];
            (a.y > q.y) != (b.y > q.y) && q.x < a.x + (b.x - a.x) * (q.y - a.y) / (b.y - a.y)
        })
        .count()
        % 2
        == 1
}
fn cells(p: &[Vec2], side: u16) -> impl Iterator<Item = (u16, u16, Vec2)> + '_ {
    let step = 512. / f32::from(side - 1);
    let at = move |v: f32| ((v + 256.) / step).ceil() as u16;
    let lo = p.iter().copied().fold(Vec2::INFINITY, Vec2::min);
    let hi = p.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max);
    (at(lo.y)..=at(hi.y).min(side - 1)).flat_map(move |z| {
        (at(lo.x)..=at(hi.x).min(side - 1)).filter_map(move |x| {
            let q = Vec2::new(f32::from(x), f32::from(z)) * step - Vec2::splat(256.);
            inside(p, q).then_some((x, z, q))
        })
    })
}
pub(super) fn clear_interior(
    plants: &mut forge_project::VegetationDocument,
    rivers: &[AuthoredRiver],
) {
    for r in rivers.iter().filter(|r| closed(r)) {
        let p = ring(r);
        for layer in &mut plants.layers {
            let mask =
                layer
                    .density_mask
                    .get_or_insert_with(|| forge_project::VegetationDensityMask {
                        vertices_per_axis: 257,
                        samples_u8: vec![255; 257 * 257],
                    });
            let n = mask.vertices_per_axis;
            for (x, z, _) in cells(&p, n) {
                mask.samples_u8[usize::from(z) * usize::from(n) + usize::from(x)] = 0
            }
        }
    }
}
pub(super) struct Fill {
    start: Vec3,
    end: Vec3,
    next: Vec2,
    mesh: Mesh,
}
pub(super) fn prepare(
    doc: &mut TerrainDocument,
    rivers: &[AuthoredRiver],
    smoothed: &[AuthoredRiver],
) -> Answer<(Vec<Fill>, Option<Mesh>)> {
    for r in rivers.iter().filter(|r| closed(r)) {
        let p = ring(r);
        contour(
            &p[..p.len() - 1]
                .iter()
                .map(|q| q.to_array())
                .collect::<Vec<_>>(),
        )?;
        let source = r.water.river.control_points[0];
        let y = source.center_m.y;
        let depth = source.bed_depth_m;
        let plan = TerrainGenerationPlan::from_document(doc).map_err(err)?;
        let mut cuts = vec![];
        for (x, z, q) in cells(&p, 257) {
            let h = plan.height_at(q.x, q.y).map_err(err)?;
            let dist = shore(&p, q);
            let floor = y - depth * (0.35 + 0.65 * (dist / 2.).min(1.));
            if floor < h {
                cuts.push(TerrainHeightDelta::new(x, z, floor - h))
            }
        }
        doc.height_deltas = combine(&doc.height_deltas, &cuts, 1.);
        doc.validate().map_err(err)?;
    }
    tiles(doc, rivers, smoothed)
}
fn shore(p: &[Vec2], q: Vec2) -> f32 {
    p.windows(2)
        .map(|s| {
            let v = s[1] - s[0];
            q.distance_squared(s[0] + v * ((q - s[0]).dot(v) / v.length_squared()).clamp(0., 1.))
        })
        .fold(f32::INFINITY, f32::min)
        .sqrt()
}
pub(super) fn publish(w: &mut World, fills: Vec<Fill>) -> Answer<()> {
    if fills.is_empty() {
        return Ok(());
    }
    let mut handles = w
        .query::<(Entity, &Mesh3d)>()
        .iter(w)
        .filter(|(e, _)| forge_engine::authoring_water::owns_surface(w, *e))
        .map(|(_, m)| m.0.clone())
        .collect::<Vec<_>>();
    let mut meshes = w.resource_mut::<Assets<Mesh>>();
    let mut replacements = Vec::new();
    for f in fills {
        let index = handles
            .iter()
            .position(|h| {
                let Some(VertexAttributeValues::Float32x3(p)) = meshes
                    .get(h)
                    .and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION))
                else {
                    return false;
                };
                p.len() >= 6
                    && Vec3::from(p[1]).distance(f.start) < 0.001
                    && Vec3::from(p[p.len() - 2]).distance(f.end) < 0.001
                    && (Vec3::from(p[4]) - f.start)
                        .xz()
                        .normalize_or_zero()
                        .distance(f.next)
                        < 0.001
            })
            .ok_or("Surface d’eau introuvable.")?;
        replacements.push((handles.swap_remove(index), f.mesh));
    }
    for (h, mesh) in replacements {
        *meshes.get_mut(&h).ok_or("Maillage d’eau absent.")? = mesh;
    }
    Ok(())
}

// Sample the union once. Triangles keep their dominant water material, but all
// neighbours share the same heights, flow, depth and shoreline intersections.
#[derive(Clone, Copy)]
struct Sample {
    p: Vec3,
    margin: f32,
    flow: Vec2,
    depth: f32,
    id: usize,
}
impl Sample {
    fn cut(self, b: Self) -> Self {
        let t = self.margin / (self.margin - b.margin);
        Self {
            p: self.p.lerp(b.p, t),
            margin: 0.,
            flow: self.flow.lerp(b.flow, t),
            depth: 0.,
            id: self.id,
        }
    }
    fn merge(self, b: Self) -> Self {
        let (a, b) = if self.margin >= b.margin {
            (self, b)
        } else {
            (b, self)
        };
        let t = ((1. - (a.margin - b.margin) / 1.8) * 0.5).max(0.);
        if t == 0. {
            return a;
        }
        let mut p = a.p.lerp(b.p, t);
        // Keep still water level across a mouth.
        if a.flow == Vec2::ZERO && a.margin >= 0. {
            p.y = a.p.y
        }
        Self {
            p,
            margin: a.margin + 1.8 * t * t,
            flow: a.flow.lerp(b.flow, t),
            depth: a.depth + (b.depth - a.depth) * t,
            id: a.id,
        }
    }
}
struct Body<'a> {
    r: &'a AuthoredRiver,
    points: Vec<Vec2>,
    id: usize,
    level: f32,
    depth: f32,
    free: bool,
    lo: Vec2,
    hi: Vec2,
}
impl Body<'_> {
    fn sample(&self, q: Vec2) -> Option<Sample> {
        if q.cmplt(self.lo).any() || q.cmpgt(self.hi).any() {
            return None;
        }
        let base = Sample {
            p: Vec3::new(q.x, self.level, q.y),
            margin: f32::NEG_INFINITY,
            flow: Vec2::ZERO,
            depth: self.depth,
            id: self.id,
        };
        if self.free {
            let d = shore(&self.points, q);
            return Some(Sample {
                margin: 0.65 + if inside(&self.points, q) { d } else { -d },
                ..base
            });
        }
        let mut best = base;
        for (pair, cp) in self
            .points
            .windows(2)
            .zip(self.r.water.river.control_points.windows(2))
        {
            let delta = pair[1] - pair[0];
            let t = ((q - pair[0]).dot(delta) / delta.length_squared()).clamp(0., 1.);
            let radius =
                (cp[0].surface_width_m + (cp[1].surface_width_m - cp[0].surface_width_m) * t) * 0.5;
            let d = radius + 0.78 - q.distance(pair[0] + delta * t);
            if d > best.margin {
                best.margin = d;
                best.p.y = cp[0].center_m.y + (cp[1].center_m.y - cp[0].center_m.y) * t;
                if self.r.water.surface.flow_speed_mps > 0. {
                    best.flow = delta.normalize()
                }
            }
        }
        Some(best)
    }
}
#[derive(Default)]
struct Patch {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
}
impl Patch {
    fn push(&mut self, v: Sample) {
        self.positions.push(v.p.to_array());
        let d = v.depth * (v.margin / 2.5).clamp(0., 1.);
        self.colors.push([d, v.flow.x, v.flow.y, 1.]);
        self.uv.push(v.p.xz().to_array())
    }
    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![[0., 1., 0.]; self.positions.len()],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
    }
}
fn tile(
    tri: [Sample; 3],
    out: &mut [Patch],
    bank: &mut Patch,
    plan: &TerrainGenerationPlan,
) -> Answer<()> {
    let mut pts = [tri[0]; 4];
    let mut len = 0;
    let mut cuts = [tri[0]; 2];
    let mut count = 0;
    let mut owner = tri[0];
    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        if a.margin > owner.margin {
            owner = a
        }
        if a.margin >= 0. {
            pts[len] = a;
            len += 1
        }
        if (a.margin >= 0.) != (b.margin >= 0.) {
            let v = a.cut(b);
            pts[len] = v;
            len += 1;
            cuts[count] = v;
            count += 1
        }
    }
    if len < 3 {
        return Ok(());
    }
    for i in 2..len {
        for v in [pts[0], pts[i - 1], pts[i]] {
            out[owner.id].push(v)
        }
    }
    if count == 2 {
        let [a, b] = cuts;
        let mut dir = (b.p - a.p).xz().normalize_or_zero().perp();
        if dir.dot((owner.p - a.p).xz()) > 0. {
            dir = -dir
        }
        let foot = |mut v: Sample| -> Answer<Sample> {
            let q = (v.p.xz() + dir * 0.68).clamp(Vec2::splat(-256.), Vec2::splat(256.));
            v.p = Vec3::new(
                q.x,
                plan.surface_height_at(q.x, q.y).map_err(err)? - 0.09,
                q.y,
            );
            Ok(v)
        };
        let c = foot(a)?;
        let d = foot(b)?;
        for v in [a, b, c, c, b, d] {
            bank.push(v)
        }
    }
    Ok(())
}
fn tiles(
    doc: &TerrainDocument,
    original: &[AuthoredRiver],
    rivers: &[AuthoredRiver],
) -> Answer<(Vec<Fill>, Option<Mesh>)> {
    let plan = TerrainGenerationPlan::from_document(doc).map_err(err)?;
    let mut bodies = vec![];
    let mut patches = vec![];
    let mut rows = std::collections::BTreeMap::<i32, Vec<(i32, i32)>>::new();
    for (id, r) in rivers.iter().enumerate() {
        let points = ring(r);
        let source = original[id].water.river.control_points[0];
        let pad = Vec2::splat(
            r.water
                .river
                .control_points
                .iter()
                .map(|p| p.surface_width_m * 0.5)
                .fold(0., f32::max)
                + 4.,
        );
        let lo = points.iter().copied().fold(Vec2::INFINITY, Vec2::min) - pad;
        let hi = points.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max) + pad;
        let a = (lo * 2.).floor().max(Vec2::splat(-512.)).as_ivec2();
        let b = (hi * 2.).ceil().min(Vec2::splat(512.)).as_ivec2();
        for z in a.y..b.y {
            rows.entry(z).or_default().push((a.x, b.x))
        }
        bodies.push(Body {
            r,
            points,
            id,
            level: source.center_m.y,
            depth: source.bed_depth_m,
            free: closed(r),
            lo,
            hi,
        });
        patches.push(Patch::default())
    }
    let sample = |x: i32, z: i32| {
        let q = Vec2::new(x as f32, z as f32) * 0.5;
        bodies
            .iter()
            .filter_map(|b| b.sample(q))
            .reduce(Sample::merge)
            .unwrap_or(Sample {
                p: Vec3::new(q.x, 0., q.y),
                margin: -4.,
                flow: Vec2::ZERO,
                depth: 0.,
                id: 0,
            })
    };
    let mut bank = Patch::default();
    for (z, mut runs) in rows {
        runs.sort_unstable();
        let mut done = -512;
        for (start, end) in runs {
            if end <= done {
                continue;
            }
            let start = start.max(done);
            let (mut a, mut b) = (sample(start, z), sample(start, z + 1));
            for x in start..end {
                let (c, d) = (sample(x + 1, z), sample(x + 1, z + 1));
                tile([a, b, c], &mut patches, &mut bank, &plan)?;
                tile([c, b, d], &mut patches, &mut bank, &plan)?;
                a = c;
                b = d;
            }
            done = end;
        }
    }
    let mut fills = vec![];
    for (body, patch) in bodies.into_iter().zip(patches) {
        if patch.positions.is_empty() {
            return Err(format!(
                "{} est entièrement recouvert. Décalez le tracé.",
                body.r.water.name
            ));
        }
        let cp = &body.r.water.river.control_points;
        let at = |i: usize| Vec3::new(cp[i].center_m.x, cp[i].center_m.y, cp[i].center_m.z);
        let start = at(0);
        let end = at(cp.len() - 1);
        let next = (at(1) - start).xz().normalize();
        if fills.iter().any(|f: &Fill| {
            f.start.distance(start) < 0.002
                && f.end.distance(end) < 0.002
                && f.next.distance(next) < 0.002
        }) {
            return Err("Deux tracés ont les mêmes extrémités. Décalez leur départ.".into());
        }
        fills.push(Fill {
            start,
            end,
            next,
            mesh: patch.mesh(),
        })
    }
    bank.colors.fill([1.; 4]);
    // A non-indexed triangle list shares the engine's material layout.
    Ok((fills, (!bank.positions.is_empty()).then(|| bank.mesh())))
}
