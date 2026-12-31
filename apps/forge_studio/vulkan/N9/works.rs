//! Local N9 adapter. A draft belongs to this window. Only ZoneRequest edits persist.
use super::*;
use forge_project::{
    RiverControlPoint, RiverElevationPolicy, RiverPathAlgorithm, WaterRefractionProfile,
    zone_authoring::{
        paths::{AuthoredPath, PathEdit, PathPoint, PathVerticalProfileV1},
        rivers::{AuthoredRiver, RiverEdit},
    },
};
use forge_world::{TerrainGenerationPlan, path_stroke};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(simulation)]
#[path = "../N11/banks.rs"]
mod banks;
#[cfg(curves)]
#[path = "../N10/basin.rs"]
mod basin;
#[cfg(not(curves))]
mod check;
#[cfg(curves)]
#[path = "../N10/check.rs"]
mod check;
#[cfg(flood)]
#[path = "../N12/check.rs"]
mod check_flood;
#[cfg(all(simulation, not(flood)))]
#[path = "../N11/check.rs"]
mod check_simulation;
#[cfg(current)]
#[path = "../N13/drift.rs"]
mod drift;
#[cfg(dry)]
#[path = "../N15/exit.rs"]
mod exit;
#[cfg(flood)]
#[path = "../N12/surface.rs"]
mod flood_view;
#[cfg(simulation)]
#[path = "../N11/hydraulic.rs"]
mod hydraulic;
#[cfg(simulation)]
#[path = "../N11/preview.rs"]
mod preview;
#[cfg(detour)]
#[path = "../N16/probe.rs"]
mod probe;
mod projection;
#[cfg(studio24)]
#[path = "../N24/rig.rs"]
mod rig;
#[cfg(detour)]
#[path = "../N16/route.rs"]
mod route;
#[cfg(curves)]
#[path = "../N10/shapes.rs"]
mod shapes;
#[cfg(current)]
#[path = "../N13/shore.rs"]
mod shore;
#[cfg(swim)]
#[path = "../N14/swim.rs"]
mod swim;
#[cfg(simulation)]
#[path = "../N11/walk.rs"]
pub(super) mod walk;
#[derive(Default)]
pub(super) struct Civil {
    pub(super) active: bool,
    draft: Option<Draft>,
    handles: Vec<Vec3>,
    edges: Vec<(Vec3, Vec3)>,
    last: String,
    stage: Option<projection::Stage>,
    owned: Vec<Entity>,
    live_water: Option<ContentHash>,
    #[cfg(simulation)]
    demo: preview::Demo,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Road,
    River,
    Lake,
    Bridge,
}
impl Kind {
    fn linear(self) -> bool {
        !cfg!(curves) && matches!(self, Self::Bridge | Self::Lake)
    }
    fn title(self) -> &'static str {
        match self {
            Self::Road => "Route",
            Self::River => "Rivière",
            Self::Lake => "Plan d’eau",
            Self::Bridge => "Pont",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    name: String,
    width: f32,
    shoulder: f32,
    level: Option<f32>,
    depth: f32,
    flow: f32,
    drop: f32,
    #[serde(default)]
    free: bool,
    #[serde(default)]
    outlet: Option<EntityId>,
}
#[derive(Clone, Serialize)]
struct Draft {
    id: Option<EntityId>,
    kind: Kind,
    points: Vec<[f32; 2]>,
    form: Form,
    length: f32,
    auto: f32,
    base: ContentHash,
}
fn paths(h: &ZoneAuthoringHead) -> &[AuthoredPath] {
    h.corrections.paths.as_deref().unwrap_or_default()
}
fn waters(h: &ZoneAuthoringHead) -> &[AuthoredRiver] {
    h.corrections.rivers.as_deref().unwrap_or_default()
}
fn water_kind(r: &AuthoredRiver) -> Kind {
    if r.water.surface.flow_speed_mps == 0. {
        Kind::Lake
    } else {
        Kind::River
    }
}
fn path_kind(p: &AuthoredPath) -> Kind {
    if p.profile.is_some() {
        Kind::Bridge
    } else {
        Kind::Road
    }
}
fn distance(p: &[[f32; 2]]) -> f32 {
    p.windows(2)
        .map(|p| Vec2::from(p[0]).distance(Vec2::from(p[1])))
        .sum()
}
fn list(h: &ZoneAuthoringHead) -> Vec<(EntityId, Kind, &str)> {
    paths(h)
        .iter()
        .map(|p| (p.id, path_kind(p), p.name.as_str()))
        .chain(
            waters(h)
                .iter()
                .map(|r| (r.id, water_kind(r), r.water.name.as_str())),
        )
        .collect()
}
impl Draft {
    fn new(h: &ZoneAuthoringHead, kind: Kind) -> Answer<Self> {
        let mut i = 1;
        let name = loop {
            let s = format!("{} {i}", kind.title());
            if !list(h).iter().any(|t| t.2 == s) {
                break s;
            }
            i += 1;
        };
        let width = match kind {
            Kind::Road => 4.,
            Kind::River => 5.,
            Kind::Lake => 10.,
            Kind::Bridge => 3.,
        };
        Ok(Self {
            id: None,
            kind,
            form: Form {
                name,
                width,
                shoulder: 0.65,
                level: None,
                depth: 1.4,
                flow: 0.8,
                drop: 0.2,
                free: cfg!(curves) && kind == Kind::Lake,
                outlet: None,
            },
            points: vec![],
            length: 0.,
            auto: 0.,
            base: h.content_hash()?,
        })
    }
    fn load(h: &ZoneAuthoringHead, id: EntityId) -> Answer<Self> {
        if let Some(p) = paths(h).iter().find(|p| p.id == id) {
            let mut d = Self::new(h, path_kind(p))?;
            d.id = Some(id);
            d.form.name.clone_from(&p.name);
            d.form.width = p.width_m;
            d.form.shoulder = p.shoulder_m;
            d.form.level = p.profile.as_ref().map(|v| v.elevations_m[0]);
            d.points = p.points.iter().map(|p| [p.x_m, p.z_m]).collect();
            return Ok(d);
        }
        let r = waters(h)
            .iter()
            .find(|r| r.id == id)
            .ok_or("Tracé introuvable.")?;
        let mut d = Self::new(h, water_kind(r))?;
        let cp = &r.water.river.control_points;
        let first = cp.first().ok_or("Source absente.")?;
        let last = cp.last().ok_or("Arrivée absente.")?;
        d.id = Some(id);
        d.form.name.clone_from(&r.water.name);
        d.form.width = cp.iter().map(|p| p.surface_width_m).fold(0., f32::max);
        d.form.level = Some(first.center_m.y);
        d.form.depth = first.bed_depth_m;
        d.form.flow = r.water.surface.flow_speed_mps;
        d.form.drop = first.center_m.y - last.center_m.y;
        d.points = cp.iter().map(|p| [p.center_m.x, p.center_m.z]).collect();
        #[cfg(curves)]
        if basin::closed(r) {
            d.points.pop();
            d.form.width = 10.;
            return Ok(d);
        }
        #[cfg(curves)]
        {
            d.form.outlet = shapes::receiver(h, r);
        }
        d.form.free = false;
        if d.kind == Kind::Lake {
            d.points = vec![d.points[0], *d.points.last().ok_or("Axe absent.")?]
        }
        Ok(d)
    }
    fn linear(&self) -> bool {
        self.kind.linear() || (self.kind == Kind::Lake && !self.form.free)
    }
    fn controls(&self) -> Answer<Vec<[f32; 2]>> {
        let mut line = self.points.clone();
        if line.len() < 2 || line.len() > 128 {
            return Err("Tracez une ligne avec 2 à 128 points.".into());
        }
        #[cfg(curves)]
        if self.form.free {
            return basin::contour(&line);
        }
        if self.kind == Kind::Lake {
            if self.length < 4. {
                return Err("Allongez le bassin à au moins 4 m.".into());
            }
            let count = ((self.length / 1.1).floor() as usize).clamp(2, 32) * 2;
            let (a, b) = (Vec2::from(line[0]), Vec2::from(line[1]));
            line = (0..=count)
                .map(|i| a.lerp(b, i as f32 / count as f32).to_array())
                .collect()
        } else if self.kind == Kind::River {
            if line.len() == 2 {
                let (a, b) = (Vec2::from(line[0]), Vec2::from(line[1]));
                line = vec![
                    line[0],
                    a.lerp(b, 1. / 3.).to_array(),
                    a.lerp(b, 2. / 3.).to_array(),
                    line[1],
                ]
            } else if line.len() == 3 {
                let k = usize::from(distance(&line[1..]) > distance(&line[..2]));
                line = path_stroke::insert_midpoint(&line, k)?
            }
        }
        if line.windows(2).any(|p| distance(p) < 0.5) {
            return Err("Espacez davantage les points du tracé.".into());
        }
        Ok(line)
    }
    fn request(&self, h: &ZoneAuthoringHead, remove: bool) -> Answer<ZoneRequest> {
        let hash = h.content_hash()?;
        if self.base != hash {
            return Err("La scène a changé. Sélectionnez à nouveau le tracé.".into());
        }
        let key = format!(
            "n9:{hash}:{}",
            forge_core::canonical_json_sha256(&(self, remove)).map_err(err)?
        );
        let id = self.id.unwrap_or_else(|| EntityId::deterministic(&key));
        let c = CommandId::deterministic(&key);
        let road = matches!(self.kind, Kind::Road | Kind::Bridge);
        if remove {
            if self.id.is_none() {
                return Err("Choisissez un tracé enregistré.".into());
            }
            return if road {
                h.prepare_path(c, PathEdit::Remove { id })
            } else {
                h.prepare_river(c, RiverEdit::Remove { id })
            };
        }
        let f = &self.form;
        let name = f.name.trim().to_owned();
        if name.is_empty()
            || name.len() > 128
            || name.contains('|')
            || name.chars().any(char::is_control)
        {
            return Err("Saisissez un nom court sans barre verticale.".into());
        }
        if list(h)
            .iter()
            .any(|(i, _, n)| *i != id && n.to_lowercase() == name.to_lowercase())
        {
            return Err("Ce nom existe déjà dans la scène.".into());
        }
        let line = self.controls()?;
        let y = f.level.unwrap_or(self.auto);
        if road {
            let bridge = self.kind == Kind::Bridge;
            let path = AuthoredPath {
                id,
                name,
                points: line
                    .iter()
                    .map(|&[x_m, z_m]| PathPoint { x_m, z_m })
                    .collect(),
                width_m: f.width,
                shoulder_m: if bridge { 0. } else { f.shoulder },
                profile: bridge.then(|| PathVerticalProfileV1 {
                    elevations_m: vec![y; line.len()],
                    crossfall_ratio: 0.,
                    maximum_cut_fill_m: 32.,
                }),
                locked: false,
            };
            return h.prepare_path(
                c,
                if self.id.is_some() {
                    PathEdit::Replace { path }
                } else {
                    PathEdit::Insert { path }
                },
            );
        }
        let lake = self.kind == Kind::Lake;
        if !lake && (!(0.01..=20.).contains(&f.flow) || f.drop < 0.) {
            return Err("Choisissez un courant positif et une descente positive ou nulle.".into());
        }
        let mut water = forge_world::embedded_visual_valley_water_document().map_err(err)?;
        water.name = name;
        water.revision = h.revision;
        water.project_id = h.base.terrain.project_id;
        water.area_id = h.base.terrain.area_id;
        water.river.algorithm = RiverPathAlgorithm::PiecewiseLinearV1;
        water.river.elevation_policy = RiverElevationPolicy::AuthoredSurfaceV1;
        water.river.sample_spacing_m = 0.5;
        water.river.control_points = line
            .iter()
            .enumerate()
            .map(|(i, &[x, z])| {
                let t = if lake {
                    i as f32 / (line.len() - 1) as f32
                } else {
                    distance(&line[..=i]) / distance(&line)
                };
                RiverControlPoint {
                    center_m: Point::new(x, if lake { y } else { y - f.drop * t }, z),
                    surface_width_m: if f.free {
                        0.6
                    } else if lake {
                        f.width * (4. * t * (1. - t)).sqrt().max(0.035)
                    } else {
                        f.width
                    },
                    bed_depth_m: f.depth,
                }
            })
            .collect();
        water.surface.flow_speed_mps = if lake { 0. } else { f.flow };
        water.surface.wave_amplitude_m = if lake { 0.02 } else { 0.06 };
        water.banks.shoulder_width_m = 1.;
        water.banks.blend_width_m = 1.5;
        water.banks.wet_margin_m = 0.45;
        water.banks.erosion_amplitude_m = 0.05;
        if let WaterRefractionProfile::ScreenSpace { max_depth_m, .. } =
            &mut water.optics.refraction
        {
            *max_depth_m = f.depth.min(*max_depth_m)
        }
        let river = AuthoredRiver {
            id,
            water,
            // The vegetation adapter validates a positive legacy marker even though
            // the actual river projection derives the cut without a cap.
            maximum_cut_m: 64.,
            locked: false,
        };
        h.prepare_river(
            c,
            if self.id.is_some() {
                RiverEdit::Replace { river }
            } else {
                RiverEdit::Insert { river }
            },
        )
    }
}
impl Editor {
    pub(super) fn works_state(&self, mut s: Value) -> Value {
        s["works9"] = json!(list(self.session.head()));
        s["draft9"] = json!(self.civil.draft);
        s
    }
    pub(super) fn works_action(
        &mut self,
        w: &mut World,
        cmd: &str,
        hits: &[Vec3],
    ) -> Option<Answer<()>> {
        let (op, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
        if !matches!(
            op,
            "new9"
                | "load9"
                | "change9"
                | "save9"
                | "erase9"
                | "sketch9"
                | "move9"
                | "minus9"
                | "split9"
                | "cancel9"
        ) {
            return None;
        }
        Some(self.edit_work(w, op, body, hits))
    }
    fn edit_work(&mut self, w: &mut World, op: &str, body: &str, hits: &[Vec3]) -> Answer<()> {
        let h = self.session.head();
        if op == "cancel9" {
            self.civil.clear();
            self.refresh = true;
            return Ok(());
        }
        let mut draft = match op {
            "new9" => Draft::new(h, serde_json::from_str(body).map_err(err)?)?,
            "load9" => Draft::load(h, serde_json::from_str(body).map_err(err)?)?,
            _ => self
                .civil
                .draft
                .clone()
                .ok_or("Choisissez le type de tracé.")?,
        };
        let (index, form) = if matches!(op, "minus9" | "split9" | "move9") {
            let (a, b) = body.split_once(' ').ok_or("Point absent.")?;
            (a.parse::<usize>().map_err(err)?, b)
        } else {
            (0, body)
        };
        if !matches!(op, "new9" | "load9" | "erase9") {
            draft.form = serde_json::from_str(form).map_err(err)?
        }
        #[cfg(curves)]
        if draft.form.free && draft.kind != Kind::Lake {
            return Err("Choisissez un plan d’eau pour tracer un contour.".into());
        }
        match op {
            "sketch9" => {
                let mut line = hits.iter().map(|v| [v.x, v.z]).collect::<Vec<_>>();
                let end = *line.last().ok_or("Visez le terrain.")?;
                if line.len() > 1 && distance(&line) > 0.25 {
                    line = if draft.linear() {
                        vec![line[0], end]
                    } else {
                        path_stroke::simplify(&line, 0.65)?
                    };
                    draft.points = line;
                } else if draft.linear() && draft.points.len() == 2 {
                    draft.points[1] = end;
                } else {
                    draft.points.push(end)
                }
            }
            "move9" => {
                *draft.points.get_mut(index).ok_or("Point absent.")? =
                    hits.last().ok_or("Visez le terrain.")?.xz().to_array()
            }
            "minus9" => {
                if index >= draft.points.len() {
                    return Err("Point absent.".into());
                }
                draft.points.remove(index);
            }
            "split9" => {
                if draft.linear() {
                    return Err("Ce tracé utilise deux extrémités.".into());
                }
                if draft.form.free && index + 1 == draft.points.len() && draft.points.len() >= 3 {
                    let p = Vec2::from(draft.points[index]).midpoint(draft.points[0].into());
                    draft.points.push(p.to_array());
                } else {
                    draft.points = path_stroke::insert_midpoint(&draft.points, index)?
                }
            }
            "save9" | "erase9" => {
                #[cfg(curves)]
                if op == "save9" {
                    shapes::join(h, &mut draft)?;
                }
                let r = draft.request(h, op == "erase9")?;
                #[cfg(studio24)]
                if h.base.terrain.sampled_source.is_some() {
                    return self.review31(&r);
                }
                let label = if op == "erase9" {
                    "Tracé retiré"
                } else if draft.id.is_some() {
                    "Tracé modifié"
                } else {
                    "Tracé créé"
                };
                return self.apply(w, Change::Edit(r), self.selected, label);
            }
            _ => {}
        }
        #[cfg(curves)]
        if draft.form.free
            && draft.points.len() > 3
            && Vec2::from(draft.points[0]).distance(draft.points[draft.points.len() - 1].into())
                < 0.5
            && op == "sketch9"
        {
            draft.points.pop();
        }
        if draft.form.free && draft.points.len() > 127 {
            return Err("Limitez la rive à 127 points.".into());
        }
        if draft.points.len() > 128 {
            return Err("Limitez le tracé à 128 points.".into());
        }
        #[cfg(curves)]
        shapes::join(h, &mut draft)?;
        draft.length = distance(&draft.points);
        if draft.form.free && draft.points.len() > 2 {
            draft.length +=
                Vec2::from(draft.points[0]).distance(draft.points[draft.points.len() - 1].into());
        }
        if let Some(t) = w.get_resource::<forge_engine::cell_streaming::ResidentSampledTerrain>() {
            self.civil.preview(draft, |x, z| {
                t.plan()
                    .height_at(x.into(), z.into())
                    .map(|y| y as f32)
                    .map_err(err)
            })?;
        } else {
            let plan = TerrainGenerationPlan::from_document(
                w.resource::<TerrainRuntimeState>().document(),
            )
            .map_err(err)?;
            self.civil
                .preview(draft, |x, z| plan.surface_height_at(x, z).map_err(err))?;
        }
        self.refresh = true;
        Ok(())
    }
}
impl Civil {
    fn clear(&mut self) {
        self.draft = None;
        self.edges.clear();
        self.handles.clear()
    }
    fn preview(&mut self, mut d: Draft, height: impl Fn(f32, f32) -> Answer<f32>) -> Answer<()> {
        let ground =
            |v: Vec2| -> Answer<Vec3> { Ok(Vec3::new(v.x, height(v.x, v.y)? + 0.20, v.y)) };
        let handles = d
            .points
            .iter()
            .map(|p| ground(Vec2::from(*p)))
            .collect::<Answer<Vec<_>>>()?;
        let bridge = d.kind == Kind::Bridge;
        if !handles.is_empty() {
            d.auto = if bridge {
                handles
                    .iter()
                    .map(|a| a.y)
                    .fold(f32::NEG_INFINITY, f32::max)
                    + 0.14
            } else {
                handles.iter().map(|a| a.y).fold(f32::INFINITY, f32::min) - 0.44
            };
        }
        let mut edges = vec![];
        #[cfg(curves)]
        let outline = shapes::outline(&d);
        #[cfg(not(curves))]
        let outline = d.points.clone();
        #[cfg(curves)]
        if bridge {
            d.length = distance(&outline);
        }
        for pair in outline.windows(2) {
            let a = Vec2::from(pair[0]);
            let b = Vec2::from(pair[1]);
            let normal = (b - a).normalize_or_zero().perp();
            let steps = a.distance(b).ceil().max(4.) as usize;
            let mut last: Option<[Vec3; 3]> = None;
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let mid = a.lerp(b, t);
                if d.form.free {
                    let p = ground(mid)?;
                    let level = d.form.level.unwrap_or(d.auto);
                    let p = Vec3::new(p.x, p.y.max(level + 0.12), p.z);
                    if let Some([q, _, _]) = last {
                        edges.push((q, p))
                    }
                    last = Some([p; 3]);
                    continue;
                }
                let r = d.form.width
                    * 0.5
                    * if d.kind == Kind::Lake {
                        (4. * t * (1. - t)).sqrt()
                    } else {
                        1.
                    };
                let mut row = [
                    ground(mid - normal * r)?,
                    ground(mid)?,
                    ground(mid + normal * r)?,
                ];
                if bridge {
                    for pt in &mut row {
                        pt.y = d.form.level.unwrap_or(d.auto) + 0.1
                    }
                }
                if let Some(prev) = last {
                    for (x, y) in row.into_iter().zip(prev) {
                        edges.push((x, y))
                    }
                }
                last = Some(row);
            }
        }
        self.edges = edges;
        self.handles = handles;
        if cfg!(curves) && (bridge || d.form.free) {
            for p in &mut self.handles {
                p.y = p.y.max(d.form.level.unwrap_or(d.auto) + 0.15)
            }
        }
        self.draft = Some(d);
        Ok(())
    }
}
impl Editor {
    pub(super) fn works_outline(&self, g: &mut Gizmos) {
        for (i, &(a, b)) in self.civil.edges.iter().enumerate() {
            g.line(
                a,
                b,
                if i % 3 == 1 {
                    Color::srgb(1., 0.76, 0.32)
                } else {
                    Color::srgb(0.38, 1., 0.84)
                },
            )
        }
    }
    pub(super) fn draw_works(&mut self, w: &mut World, web: &wry::WebView) -> Answer<()> {
        let mut marks = vec![];
        if self.civil.active && !self.civil.handles.is_empty() {
            let (camera, t) = w
                .query_filtered::<(&Camera, &GlobalTransform), (
                    With<Camera3d>,
                    Without<forge_engine::scene_camera::OffscreenSceneCamera>,
                )>()
                .single(w)
                .map_err(err)?;
            if let Some(size) = camera.logical_viewport_size() {
                for (i, &p) in self.civil.handles.iter().enumerate() {
                    if let Ok(v) = camera.world_to_viewport(t, p) {
                        marks.push((i, (v / size).to_array()))
                    }
                }
            }
        }
        let data = json!(marks).to_string();
        if data != self.civil.last {
            web.evaluate_script(&format!("marks9({data})"))
                .map_err(err)?;
            self.civil.last = data
        }
        Ok(())
    }
}
