//! Preview lives only in this window. A commit, reset or tool change restores
//! authored water and removes the walker, with no simulation data in the undo stack.
use super::*;
use bevy::mesh::VertexAttributeValues;
use hydraulic::{Link, Model};
struct Surface {
    #[cfg(current)]
    strip: Option<shore::Strip>,
    handle: Handle<Mesh>,
    vertices: Vec<(f32, Link, f32)>,
}
struct WaterRun {
    pub model: Model,
    surfaces: Vec<Surface>,
    paused: bool,
    pending: f64,
    #[cfg(flood)]
    view: flood_view::View,
}
impl WaterRun {
    fn new(w: &mut World, h: &ZoneAuthoringHead) -> Answer<Self> {
        let model = Model::new(h)?;
        let mut surfaces = vec![];
        let mut samples = std::collections::BTreeMap::new();
        for (entity, mesh, shore) in w
            .query::<(Entity, &Mesh3d, Option<&banks::Shore>)>()
            .iter(w)
        {
            if shore.is_none() && !forge_engine::authoring_water::owns_surface(w, entity) {
                continue;
            }
            let m = w
                .resource::<Assets<Mesh>>()
                .get(&mesh.0)
                .ok_or("Surface en préparation.")?;
            let (
                Some(VertexAttributeValues::Float32x3(p)),
                Some(VertexAttributeValues::Float32x2(uv)),
            ) = (
                m.attribute(Mesh::ATTRIBUTE_POSITION),
                m.attribute(Mesh::ATTRIBUTE_UV_0),
            )
            else {
                return Err("Surface sans coordonnées.".into());
            };
            let vertices = p
                .iter()
                .zip(uv)
                .enumerate()
                .map(|(i, (point, anchor))| {
                    let key = anchor.map(|v| (v * 1000.).round() as i32);
                    let link = *samples
                        .entry(key)
                        .or_insert_with(|| model.link([anchor[0], point[1], anchor[1]]));
                    let amount = if shore.is_some() {
                        // banks::finish emits four quads from each edge, ordered inside to outside.
                        let k = i % 24 / 6 + usize::from(matches!(i % 6, 2 | 3 | 5));
                        [1., 0.83, 0.57, 0.27, 0.][k]
                    } else {
                        1.
                    };
                    (point[1], link, amount)
                })
                .collect();
            surfaces.push(Surface {
                #[cfg(current)]
                strip: shore
                    .is_some()
                    .then(|| shore::Strip::new(m, uv))
                    .transpose()?,
                handle: mesh.0.clone(),
                vertices,
            });
        }
        if surfaces.len() != waters(h).len() + 1 {
            return Err("Attendez la mise à jour des rives.".into());
        }
        #[cfg(flood)]
        let model = {
            let mut model = model;
            model.attach(w.resource::<TerrainRuntimeState>().document(), &samples)?;
            model
        };
        Ok(Self {
            #[cfg(flood)]
            view: default(),
            model,
            surfaces,
            paused: false,
            pending: 0.,
        })
    }
    fn apply(&mut self, w: &mut World, restore: bool) -> Answer<()> {
        #[cfg(flood)]
        if restore {
            self.view.clear(w)
        } else {
            self.view.update(w, &self.model)?
        }
        let mut meshes = w.resource_mut::<Assets<Mesh>>();
        for surface in &self.surfaces {
            let mut m = meshes
                .get_mut(&surface.handle)
                .ok_or("La surface d’eau a changé.")?;
            let Some(VertexAttributeValues::Float32x3(p)) =
                m.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            else {
                return Err("Surface absente.".into());
            };
            if p.len() != surface.vertices.len() {
                return Err("Le contour a changé.".into());
            }
            for (pt, &(y, link, amount)) in p.iter_mut().zip(&surface.vertices) {
                pt[1] = if restore {
                    y
                } else {
                    y + self.model.shift(link) * amount
                }
            }
            #[cfg(current)]
            if let Some(strip) = &surface.strip {
                strip.finish(&mut m, &self.model, restore)?;
            }
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Demo {
    water: Option<WaterRun>,
    last: String,
    interval: f32,
    follow: bool,
}
impl Demo {
    pub(super) fn model(&self) -> Option<&Model> {
        self.water.as_ref().map(|r| &r.model)
    }
}
impl Editor {
    pub(super) fn reset_demo(&mut self, w: &mut World) -> Answer<()> {
        walk::clear(w);
        self.civil.demo.follow = false;
        if let Some(mut run) = self.civil.demo.water.take() {
            run.apply(w, true)?
        }
        self.civil.demo.interval = 1.;
        Ok(())
    }
    pub(in super::super) fn demo_action(&mut self, w: &mut World, cmd: &str) -> Option<Answer<()>> {
        let (op, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
        #[cfg(current)]
        if op == "current13" || (cfg!(swim) && matches!(op, "pool14" | "swim14")) {
            return Some(self.demo_dispatch(w, op, body));
        }
        if !matches!(
            op,
            "flow11" | "pause11" | "reset11" | "walk11" | "clear11" | "follow11"
        ) {
            return None;
        }
        Some(self.demo_dispatch(w, op, body))
    }
    fn demo_dispatch(&mut self, w: &mut World, op: &str, body: &str) -> Answer<()> {
        #[cfg(detour)]
        if op == "swim14" && body == "shore" {
            w.insert_resource(route::Footprints(self.navigation_boxes()?));
        }
        let h = self.session.head();
        let demo = &mut self.civil.demo;
        demo.interval = 1.;
        match op {
            #[cfg(current)]
            #[cfg(swim)]
            "swim14" => {
                let model = demo.model().ok_or("Démarrez l’écoulement.")?;
                swim::command(w, model, body)?;
            }
            "current13" | "pool14" => {
                let run = demo
                    .water
                    .as_ref()
                    .filter(|run| !run.paused)
                    .ok_or("Démarrez l’écoulement pour placer le personnage.")?;
                #[cfg(swim)]
                drift::place(w, h, &run.model, op == "pool14")?;
                #[cfg(not(swim))]
                drift::place(w, h, &run.model)?;
                demo.follow = body == "1";
            }
            "flow11" => {
                let scale = body.parse::<f64>().map_err(err)?;
                if !(0.0..=2.).contains(&scale) {
                    return Err("Choisissez un apport de 0 à 200 %.".into());
                }
                if demo.water.is_none() {
                    demo.water = Some(WaterRun::new(w, h)?)
                }
                if let Some(run) = &mut demo.water {
                    run.model.scale = scale;
                    run.paused = false
                }
            }
            "pause11" => {
                if let Some(run) = &mut demo.water {
                    run.paused = true
                }
            }
            "reset11" => {
                #[cfg(current)]
                if w.resource::<walk::Trip>().water.standing {
                    walk::clear(w);
                    demo.follow = false;
                }
                if let Some(mut run) = demo.water.take() {
                    run.apply(w, true)?
                }
            }
            "walk11" => {
                #[cfg(flood)]
                let (id, reverse, follow, round): (EntityId, bool, bool, bool) =
                    serde_json::from_str(body).map_err(err)?;
                #[cfg(not(flood))]
                let round = false;
                #[cfg(not(flood))]
                let (id, reverse, follow): (EntityId, bool, bool) =
                    serde_json::from_str(body).map_err(err)?;
                walk::start(w, h, id, reverse, round)?;
                demo.follow = follow
            }
            "follow11" => demo.follow = body == "1",
            "clear11" => {
                walk::clear(w);
                demo.follow = false
            }
            _ => {}
        }
        Ok(())
    }
    pub(in super::super) fn tick_demo(&mut self, w: &mut World, web: &wry::WebView) -> Answer<()> {
        if !self.civil.active
            && (self.civil.demo.water.is_some() || w.resource::<walk::Trip>().actor.is_some())
        {
            self.reset_demo(w)?
        }
        let demo = &mut self.civil.demo;
        let dt = w.resource::<Time>().delta_secs();
        if let Some(run) = &mut demo.water
            && !run.paused
        {
            run.pending += f64::from(dt);
            if run.pending >= 1. / 20. {
                if let Err(error) = run.model.advance(run.pending) {
                    run.paused = true;
                    return Err(error);
                }
                run.pending = 0.;
                run.apply(w, false)?;
            }
        }
        #[cfg(current)]
        drift::sample(
            w,
            demo.water.as_ref().filter(|r| !r.paused).map(|r| &r.model),
        );
        #[cfg(dry)]
        if let Some(model) = demo.model() {
            exit::update(w, model);
        }
        if demo.follow
            && let Some(actor) = w.resource::<walk::Trip>().actor
            && let Some(t) = w.get::<Transform>(actor)
        {
            let at = t.translation;
            #[cfg(swim)]
            let radius = if w.resource::<walk::Trip>().water.standing {
                2.8
            } else {
                3.8
            };
            #[cfg(not(swim))]
            let radius = 3.8;
            #[cfg(detour)]
            let (radius, tilt) = if w.resource::<walk::Trip>().water.swimmer.goal.is_some() {
                (5.8, 0.93)
            } else {
                (radius, 0.46)
            };
            #[cfg(not(detour))]
            let tilt = 0.46;
            let mut orbit = w.resource_mut::<crate::Orbit>();
            orbit.tilt = tilt;
            orbit.frame(at, radius);
        }
        demo.interval += dt;
        if demo.interval >= 0.15 {
            demo.interval = 0.;
            #[cfg(not(current))]
            let info=json!({"walk":w.resource::<walk::Trip>().status(),"water":demo.model().map(Model::report),"paused":demo.water.as_ref().is_some_and(|r|r.paused)}).to_string();
            #[cfg(current)]
            let info=json!({"walk":w.resource::<walk::Trip>().status(),"water":demo.model().map(Model::report),"paused":demo.water.as_ref().is_some_and(|r|r.paused),"effect":w.resource::<walk::Trip>().water.report()}).to_string();
            if info != demo.last {
                web.evaluate_script(&format!("report11({info})"))
                    .map_err(err)?;
                demo.last = info
            }
        }
        Ok(())
    }
}
