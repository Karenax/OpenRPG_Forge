//! Landscape tools use the zone session, the current terrain and the live Forge renderer.
use super::*;
use forge_project::{VegetationKind, zone_authoring::vegetation_commands::VegetationEdit};
use forge_world::vegetation_density_brush::VegetationDensityBrushStroke;
#[path = "check.rs"]
mod check;
#[derive(Default)]
pub(super) struct Landscape {
    path: Vec<Vec2>,
    guide: Vec<Vec3>,
    pending: Vec<Part>,
    length: f32,
    projected: Option<(String, String)>,
    first_count: u32,
}
impl Landscape {
    pub(super) fn clear_path(&mut self) {
        self.path.clear();
        self.guide.clear();
        self.pending.clear();
        self.length = 0.;
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[cfg(works)]
    route: Option<EntityId>,
    step: f32,
    side: f32,
    start: f32,
    end: f32,
    follow: bool,
    angle: f32,
}
impl Part {
    fn turn_about(&mut self, pivot: Vec3, rotation: Quat, degrees: f32) {
        let at = match self {
            Part::Model(p, _) => {
                let t = render_pose(p);
                let q = (rotation * t.rotation).normalize();
                p.transform.rotation = forge_core::UnitQuaternion::new(q.x, q.y, q.z, q.w);
                t.translation
            }
            Part::House(b) => {
                b.yaw_degrees = (b.yaw_degrees + degrees).rem_euclid(360.);
                pos(b.origin_m)
            }
        };
        self.shift(pivot + rotation * (at - pivot) - at);
    }
}
fn fields<const N: usize>(body: &str) -> Answer<[f32; N]> {
    numbers(body)?
        .try_into()
        .map_err(|_| "Complétez les réglages du pinceau.".into())
}
impl Editor {
    pub(in super::super::super) fn project_land(&mut self, w: &mut World) -> Answer<()> {
        let doc = w.resource::<TerrainRuntimeState>().document().clone();
        #[cfg(studio24)]
        if self.session.head().base.vegetation.is_none() {
            return Ok(());
        }
        let mut plants = self
            .session
            .head()
            .effective()?
            .1
            .ok_or("Végétation absente.")?;
        // Pure object edits change the zone revision without changing the displayed ground.
        plants.revision = doc.revision;
        let key = (
            doc.content_hash().map_err(err)?.to_string(),
            plants.content_hash().map_err(err)?.to_string(),
        );
        #[cfg(works)]
        let key = self.project_corridors(w, &doc, &plants, key)?;
        let land = &mut self.atelier.batch.landscape;
        if land.projected.as_ref() != Some(&key) {
            #[cfg(not(works))]
            forge_engine::update_vegetation_sources(w, doc, plants)?;
            land.projected = Some(key);
        }
        Ok(())
    }
    pub(super) fn land_state(&self, s: &mut Value) {
        let h = self.session.head();
        if let Some(source) = &h.base.vegetation {
            s["flora8"] = json!(
                source
                    .layers
                    .iter()
                    .map(|l| {
                        let name = match l.kind {
                            VegetationKind::Tree => "Arbres",
                            VegetationKind::Shrub => "Arbustes",
                            VegetationKind::Fern => "Fougères",
                            VegetationKind::Grass => "Herbes",
                        };
                        json!([
                            name,
                            h.corrections.density.iter().any(|d| d.layer_id == l.id)
                        ])
                    })
                    .collect::<Vec<_>>()
            );
        }
        let land = &self.atelier.batch.landscape;
        s["trail8"] = json!([land.length, land.pending.len(), !land.path.is_empty()]);
    }
    pub(in super::super::super) fn land_outline(&self, gizmos: &mut Gizmos) {
        let land = &self.atelier.batch.landscape;
        for pair in land.guide.windows(2) {
            gizmos.line(pair[0], pair[1], Color::srgb(1., 0.74, 0.22))
        }
        for p in &land.pending {
            if let Ok(frame) = p.frame(&self.sizes) {
                gizmos.cube(frame, Color::srgb(0.35, 1., 0.88))
            }
        }
    }
    pub(in super::super::super) fn land_action(
        &mut self,
        w: &mut World,
        cmd: &str,
        hits: &[Vec3],
    ) -> Option<Answer<()>> {
        let (op, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match op {
            "trace8" | "route8" | "adjust8" | "plant8" | "cancel8" => {
                Some(self.trail(w, op, body, hits))
            }
            "leaf8" | "reset8" | "noise8" | "slope8" | "bench8" => {
                Some(self.land_brush(w, op, body, hits))
            }
            _ => None,
        }
    }
    fn land_brush(&mut self, w: &mut World, op: &str, body: &str, hits: &[Vec3]) -> Answer<()> {
        let h = self.session.head();
        let id = CommandId::deterministic(format!(
            "n8:{}:{}:{op}",
            h.content_hash()?,
            self.session.audit().len()
        ));
        let points = hits.iter().map(|p| [p.x, p.z]).collect::<Vec<_>>();
        let (request, label) = if matches!(op, "leaf8" | "reset8") {
            let (index, params) = body.split_once(' ').unwrap_or((body, ""));
            let layer = h
                .base
                .vegetation
                .as_ref()
                .and_then(|v| v.layers.get(index.parse::<usize>().ok()?))
                .ok_or("Choisissez une couche de végétation.")?;
            let layer_id = layer.id.clone();
            if op == "reset8" {
                (
                    h.prepare_vegetation_edit(
                        VegetationEdit::ClearDensityOverride { layer_id },
                        id,
                    )?,
                    "Densité d’origine rétablie",
                )
            } else {
                let [radius_m, strength, density] = fields(params)?;
                if !(0.0..=100.0).contains(&density) {
                    return Err("Choisissez une densité de 0 à 100 %.".into());
                }
                let stroke = VegetationDensityBrushStroke {
                    layer_id,
                    radius_m,
                    strength,
                    target_density: (density * 2.55).round() as u8,
                    points,
                };
                let mask = stroke.prepare_mask(&h.effective()?.1.ok_or("Végétation absente.")?)?;
                let initial = h
                    .corrections
                    .density
                    .iter()
                    .find(|c| c.layer_id == layer.id)
                    .map(|d| &d.mask)
                    .or(layer.density_mask.as_ref());
                if initial.map_or_else(|| mask.samples_u8.iter().all(|v| *v == 255), |v| v == &mask)
                {
                    self.message = "La densité est déjà atteinte ici".into();
                    self.refresh = true;
                    return Ok(());
                }
                (
                    h.prepare_vegetation_edit(
                        VegetationEdit::SetDensityMask {
                            layer_id: layer.id.clone(),
                            mask,
                        },
                        id,
                    )?,
                    "Végétation retouchée",
                )
            }
        } else {
            let [radius_m, strength, a, b, seed] = fields(body)?;
            let mut terrain = w.resource::<TerrainRuntimeState>().document().clone();
            terrain.schema_version = h.base.terrain.schema_version;
            let base = *hits.first().ok_or("Commencez sur le terrain.")?;
            let operation = match op {
                "noise8" => BrushOperation::Noise {
                    amplitude_m: a,
                    wavelength_m: b,
                    seed: seed as u64,
                },
                "bench8" => BrushOperation::Flatten { height_m: a },
                _ => {
                    let (z, x) = b.to_radians().sin_cos();
                    BrushOperation::Slope {
                        height_m: base.y,
                        gradient_x: x * a / 100.,
                        gradient_z: z * a / 100.,
                    }
                }
            };
            let brush = TerrainBrush {
                x_m: base.x,
                z_m: base.z,
                radius_m,
                strength,
                operation,
            };
            let edit = if let BrushOperation::Slope {
                gradient_x,
                gradient_z,
                ..
            } = operation
            {
                // Keep one plane through the first hit over the entire stroke.
                let mut line = vec![base.xz()];
                line.extend(hits.iter().skip(1).map(|p| p.xz()));
                let mut result = None;
                for (p, _) in sample(&line, radius_m * 0.35, 0., 100., 128)? {
                    let height_m =
                        base.y + (p.x - base.x) * gradient_x + (p.y - base.z) * gradient_z;
                    let stamp = TerrainBrush {
                        x_m: p.x,
                        z_m: p.y,
                        operation: BrushOperation::Slope {
                            height_m,
                            gradient_x,
                            gradient_z,
                        },
                        ..brush
                    };
                    let delta = stamp.prepare(&terrain)?;
                    if let TerrainEdit::SetHeightDeltas { samples } = &delta {
                        terrain.height_deltas.clone_from(samples)
                    }
                    result = Some(delta);
                }
                result.ok_or("Tracé de pente vide.")?
            } else {
                TerrainBrushStroke { brush, points }.prepare(&terrain)?
            };
            let TerrainEdit::SetHeightDeltas { samples } = edit else {
                return Err("Relief non modifié.".into());
            };
            #[cfg(works)]
            let samples =
                self.manual_samples(&samples, w.resource::<TerrainRuntimeState>().document())?;
            #[cfg(not(works))]
            let samples = combine(&samples, &self.carving, -1.);
            (
                h.prepare_terrain_action(
                    TerrainAction::Edit(TerrainEdit::SetHeightDeltas { samples }),
                    id,
                )?,
                "Relief modifié",
            )
        };
        self.apply(w, Change::Edit(request), self.selected, label)
    }
    fn trail(&mut self, w: &mut World, op: &str, body: &str, hits: &[Vec3]) -> Answer<()> {
        if op == "cancel8" {
            self.atelier.batch.landscape.clear_path();
            self.refresh = true;
            return Ok(());
        }
        if op == "plant8" {
            let parts = self.atelier.batch.landscape.pending.clone();
            if parts.is_empty() {
                return Err("Prévisualisez le chemin avant de placer les copies.".into());
            }
            self.publish_parts(w, parts, true, "Copies placées sur le chemin")?;
            self.atelier.batch.landscape.clear_path();
            return Ok(());
        }
        let settings: Settings = serde_json::from_str(body).map_err(err)?;
        let land = &mut self.atelier.batch.landscape;
        land.pending.clear();
        land.guide.clear();
        if op == "trace8" {
            land.path = hits.iter().map(|p| p.xz()).collect()
        }
        if op == "route8" {
            land.path = w.resource::<ValleyRoad>().0.clone();
            #[cfg(works)]
            if let Some(id) = settings.route {
                land.path = self
                    .session
                    .head()
                    .corrections
                    .paths
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .find(|p| p.id == id && p.profile.is_none())
                    .ok_or("Choisissez une route de la scène.")?
                    .points
                    .iter()
                    .map(|p| Vec2::new(p.x_m, p.z_m))
                    .collect();
            }
        }
        let line = land.path.clone();
        let length = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        if length < 0.25 {
            return Err("Glissez sur le terrain pour tracer un chemin.".into());
        }
        let Settings {
            step,
            side,
            start,
            end,
            follow,
            angle,
            ..
        } = settings;
        if step < 0.25 || side.abs() > 128. || !angle.is_finite() {
            return Err("Vérifiez l’espacement et le décalage.".into());
        }
        let source = self.template()?;
        let anchor = source.anchor(&self.sizes)?;
        let plan =
            TerrainGenerationPlan::from_document(w.resource::<TerrainRuntimeState>().document())
                .map_err(err)?;
        let ground = |v: Vec2| -> Answer<Vec3> {
            Ok(Vec3::new(
                v.x,
                plan.surface_height_at(v.x, v.y)
                    .map_err(|_| "Le chemin sort du terrain. Réduisez le décalage.")?,
                v.y,
            ))
        };
        let mut pending = Vec::new();
        for (p, tangent) in sample(
            &line,
            step,
            start,
            end,
            MAX_PLACEMENT_BATCH / source.parts.len(),
        )? {
            let center = ground(p + tangent.perp() * side)?;
            let yaw = angle
                + if follow {
                    tangent.x.atan2(tangent.y).to_degrees()
                } else {
                    0.
                };
            let q = Quat::from_rotation_y(yaw.to_radians());
            let mut group = source.clone();
            for part in &mut group.parts {
                part.turn_about(anchor, q, yaw)
            }
            group.shift(center - anchor);
            pending.extend(group.parts);
        }
        limit(pending.len())?;
        let guide = sample(&line, 1., start, end, 4096)?
            .into_iter()
            .map(|(p, _)| ground(p).map(|p| p + Vec3::Y * 0.14))
            .collect::<Answer<Vec<_>>>()?;
        let land = &mut self.atelier.batch.landscape;
        land.pending = pending;
        land.length = length * (end - start) / 100.;
        land.guide = guide;
        self.message = "Aperçu du chemin".into();
        self.refresh = true;
        Ok(())
    }
}
// Arc length is measured on the horizontal plane, independently of event frequency.
fn sample(line: &[Vec2], step: f32, start: f32, end: f32, max: usize) -> Answer<Vec<(Vec2, Vec2)>> {
    if !(0.0..end).contains(&start)
        || end > 100.
        || !step.is_finite()
        || step <= 0.
        || line.is_empty()
    {
        return Err("Vérifiez le début, la fin et l’espacement.".into());
    }
    let length = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
    if !length.is_finite() {
        return Err("Tracé invalide.".into());
    }
    if length < 0.0001 {
        return Ok(vec![(line[0], Vec2::Y)]);
    }
    let mut next = length * start / 100.;
    let last = length * end / 100.;
    let mut traveled = 0.;
    let mut out = vec![];
    for pair in line.windows(2) {
        let d = pair[1] - pair[0];
        let size = d.length();
        if size < 0.00001 {
            continue;
        }
        let dir = d / size;
        while next <= traveled + size && next <= last {
            if out.len() >= max {
                return Err(format!(
                    "Plus de {max} répétitions. Augmentez le pas ou raccourcissez le tracé."
                ));
            }
            out.push((pair[0] + dir * (next - traveled), dir));
            next += step;
        }
        traveled += size;
    }
    Ok(out)
}
