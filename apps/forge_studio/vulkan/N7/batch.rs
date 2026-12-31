//! Placement operations in the Vulkan probe. The world is only used for hit tests and previews.
use super::surface::{Coat, Step};
use super::*;
use bevy::{
    ecs::system::SystemState,
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility},
};
use forge_project::zone_authoring::placements::{MAX_MANUAL_PLACEMENTS, MAX_PLACEMENT_BATCH};
use forge_world::TerrainGenerationPlan;
#[path = "check.rs"]
mod check;
#[cfg(land)]
#[path = "../N8/land.rs"]
mod land;

#[derive(Default)]
pub(super) struct Batch {
    pub(super) duplicate: Option<Snap>,
    pub(super) finishes: Option<Vec<(EntityId, ContentHash, Coat)>>,
    preview: Vec<Transform>,
    #[cfg(land)]
    landscape: land::Landscape,
}
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Snap {
    Free,
    Ground,
    Top,
}
#[derive(Clone, Serialize, Deserialize)]
enum Part {
    Model(Box<ManualPlacement>, Option<Coat>),
    House(AuthoredBuilding),
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Kit {
    version: u8,
    parts: Vec<Part>,
}

impl Part {
    fn id(&self) -> EntityId {
        match self {
            Self::Model(p, _) => p.id,
            Self::House(b) => b.id,
        }
    }
    fn shift(&mut self, delta: Vec3) {
        let origin = match self {
            Self::Model(p, _) => &mut p.transform.translation_m,
            Self::House(b) => &mut b.origin_m,
        };
        *origin = point(pos(*origin) + delta)
    }
    fn frame(&self, sizes: &Sizes) -> Answer<Transform> {
        match self {
            Self::Model(p, _) => {
                let &(dims, base) = sizes
                    .get(&pin(p))
                    .ok_or("Rechargez la référence du modèle dans le catalogue.")?;
                let mut t = render_pose(p);
                t.translation = t.transform_point(base + Vec3::Y * dims.y * 0.5);
                t.scale *= dims;
                Ok(t)
            }
            Self::House(b) => {
                let dim = b.dimensions;
                let size = Vec3::new(dim.width_m, dim.clear_height_m + 0.4, dim.depth_m);
                Ok(
                    Transform::from_translation(pos(b.origin_m) + Vec3::Y * size.y * 0.5)
                        .with_rotation(Quat::from_rotation_y(b.yaw_degrees.to_radians()))
                        .with_scale(size),
                )
            }
        }
    }
}
fn bounds(t: Transform) -> (Vec3, Vec3) {
    let r = Mat3::from_quat(t.rotation);
    let extent =
        (r.x_axis.abs() * t.scale.x + r.y_axis.abs() * t.scale.y + r.z_axis.abs() * t.scale.z)
            * 0.5;
    (t.translation - extent, t.translation + extent)
}
impl Kit {
    fn bounds(&self, sizes: &Sizes) -> Answer<(Vec3, Vec3)> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for part in &self.parts {
            let (a, b) = bounds(part.frame(sizes)?);
            lo = lo.min(a);
            hi = hi.max(b)
        }
        Ok((lo, hi))
    }
    fn shift(&mut self, v: Vec3) {
        for part in &mut self.parts {
            part.shift(v)
        }
    }
    fn anchor(&self, sizes: &Sizes) -> Answer<Vec3> {
        let (a, b) = self.bounds(sizes)?;
        Ok(Vec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5))
    }
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 48
        && !name.contains('|')
        && !name.chars().any(char::is_control)
}
fn limit(count: usize) -> Answer<()> {
    if count == 0 || count > MAX_PLACEMENT_BATCH {
        return Err(format!(
            "Choisissez de 1 à {MAX_PLACEMENT_BATCH} éléments par opération."
        ));
    }
    Ok(())
}
pub(super) fn validate_event(event: &Step) -> Answer<()> {
    match event {
        Step::Prefab { name, kit, .. } => {
            if !valid_name(name) {
                return Err("Nom de préfabriqué incorrect.".into());
            }
            if let Some(kit) = kit {
                if kit.version != 1 {
                    return Err("Version de préfabriqué inconnue.".into());
                }
                limit(kit.parts.len())?;
                for part in &kit.parts {
                    match part {
                        Part::Model(p, c) => {
                            p.transform.validate().map_err(err)?;
                            if let Some(c) = c {
                                c.validate()?
                            }
                        }
                        Part::House(b) => {
                            b.effective_dimensions()?;
                        }
                    }
                }
            }
        }
        Step::Placed { finishes } => {
            for (_, _, c) in finishes {
                c.validate()?
            }
        }
        _ => (),
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pattern {
    shape: Shape,
    count: usize,
    step: f32,
    angle: f32,
    snap: Snap,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Shape {
    Line,
    Ring,
}
fn kits(h: &History) -> BTreeMap<&str, &Kit> {
    let mut map = BTreeMap::new();
    for step in &h.events[..h.cursor] {
        if let Step::Prefab { name, kit, .. } = step {
            if let Some(value) = kit {
                map.insert(name.as_str(), value.as_ref());
            } else {
                map.remove(name.as_str());
            }
        }
    }
    map
}
impl Editor {
    pub(in super::super) fn prefab_pins(&self) -> Vec<Key> {
        let Some(h) = &self.atelier.incoming else {
            return vec![];
        };
        let mut keys = BTreeSet::new();
        let future = h.events[h.cursor..].iter().filter_map(|s| {
            if let Step::Prefab { kit: Some(k), .. } = s {
                Some(k.as_ref())
            } else {
                None
            }
        });
        for kit in kits(h).into_values().chain(future) {
            for part in &kit.parts {
                if let Part::Model(p, _) = part {
                    keys.insert(pin(p));
                }
            }
        }
        keys.into_iter().collect()
    }
    pub(super) fn decorate_batch(&self, s: &mut Value) {
        s["prefabs"] = json!(
            kits(&self.atelier.history)
                .iter()
                .map(|(name, k)| json!({"name":name,"count":k.parts.len()}))
                .collect::<Vec<_>>()
        );
        #[cfg(land)]
        self.land_state(s);
        s["batchLimit"] = json!(MAX_PLACEMENT_BATCH);
    }
    #[cfg(detour)]
    pub(in super::super) fn navigation_boxes(&self) -> Answer<Vec<Transform>> {
        let h = self.session.head();
        objects(h)
            .iter()
            .map(|p| Part::Model(Box::new(p.clone()), None))
            .chain(buildings(h).iter().cloned().map(Part::House))
            .map(|part| part.frame(&self.sizes))
            .collect()
    }
    fn template(&self) -> Answer<Kit> {
        let h = self.session.head();
        let mut parts = vec![];
        for p in objects(h).iter().filter(|p| self.chosen(p.id)) {
            parts.push(Part::Model(
                Box::new(p.clone()),
                self.atelier.history.coat(p.id, p.asset_hash),
            ))
        }
        for b in buildings(h).iter().filter(|b| self.chosen(b.id)) {
            parts.push(Part::House(b.clone()))
        }
        limit(parts.len())?;
        Ok(Kit { version: 1, parts })
    }
    fn manage_kit(&mut self, op: &str, body: &str) -> Answer<()> {
        let name: String = serde_json::from_str(body).map_err(err)?;
        if !valid_name(&name) {
            return Err("Saisissez un nom de 1 à 48 caractères sans barre verticale.".into());
        }
        let known = kits(&self.atelier.history);
        let kit = if op == "forget7" {
            if !known.contains_key(name.as_str()) {
                return Err("Préfabriqué absent.".into());
            }
            None
        } else {
            if known
                .keys()
                .any(|k| k.to_lowercase() == name.to_lowercase())
            {
                return Err("Ce nom est déjà utilisé.".into());
            }
            let mut value = self.template()?;
            value.shift(-value.anchor(&self.sizes)?);
            Some(Box::new(value))
        };
        let h = &mut self.atelier.history;
        let base =
            forge_core::canonical_json_sha256(&(self.session.head().content_hash()?, h.stamp()?))
                .map_err(err)?;
        let command = CommandId::deterministic(format!(
            "n7:{base}:{op}:{name}:{}",
            forge_core::canonical_json_sha256(&kit).map_err(err)?
        ));
        let step = Step::Prefab {
            command,
            base,
            name,
            kit,
        };
        validate_event(&step)?;
        h.add(step);
        self.message = if op == "forget7" {
            "Préfabriqué retiré, exemplaires conservés"
        } else {
            "Préfabriqué créé dans la scène"
        }
        .into();
        self.refresh = true;
        Ok(())
    }
    // Only meshes belonging to authored objects and buildings can act as supports.
    // Keep the brush terrain as the lower surface even when it is off camera.
    fn supports(&self, w: &mut World, exclude: bool) -> (BTreeSet<Entity>, f32) {
        let mut targets = BTreeSet::new();
        let mut high = f32::NEG_INFINITY;
        {
            for &(id, root, _) in &self.instances {
                if exclude && self.chosen(id) {
                    continue;
                }
                targets.insert(root);
                let mut pending = vec![root];
                while let Some(node) = pending.pop() {
                    if let Some(children) = w.get::<Children>(node) {
                        for child in children.iter() {
                            targets.insert(child);
                            pending.push(child);
                        }
                    }
                }
            }
            for (entity, b) in w.query::<(Entity, &BuildingPartIdentity)>().iter(w) {
                if !exclude || !self.chosen(b.building) {
                    targets.insert(entity);
                }
            }
            for (id, _, at, _, size) in items(self.session.head(), &self.sizes) {
                if !exclude || !self.chosen(id) {
                    high = high.max(at.y + size.length() + 1.)
                }
            }
        }

        (targets, high)
    }
    fn seat(
        &self,
        w: &mut World,
        parts: &mut [Part],
        snap: Snap,
        exclude: bool,
        offset: f32,
    ) -> Answer<()> {
        if snap == Snap::Free {
            return Ok(());
        }
        let terrain =
            TerrainGenerationPlan::from_document(w.resource::<TerrainRuntimeState>().document())
                .map_err(err)?;
        let (targets, high) = if snap == Snap::Top {
            self.supports(w, exclude)
        } else {
            (BTreeSet::new(), 0.)
        };
        let mut state = SystemState::<MeshRayCast>::new(w);
        let mut caster = state.get_mut(w).map_err(err)?;
        let filter = |e| targets.contains(&e);
        let settings = MeshRayCastSettings::default()
            .with_visibility(RayCastVisibility::Visible)
            .with_filter(&filter);
        for part in parts {
            let t = part.frame(&self.sizes)?;
            let center = t.translation;
            let mut height = terrain.surface_height_at(center.x, center.z).map_err(err)?;
            if !targets.is_empty() && high > height {
                let ray = Ray3d::new(Vec3::new(center.x, high, center.z), Dir3::NEG_Y);
                if let Some((_, hit)) = caster.cast_ray(ray, &settings).first() {
                    height = height.max(hit.point.y)
                }
            }
            part.shift(Vec3::Y * (height + offset - bounds(t).0.y));
        }
        Ok(())
    }
    fn publish_parts(
        &mut self,
        w: &mut World,
        parts: Vec<Part>,
        copy: bool,
        label: &str,
    ) -> Answer<()> {
        limit(parts.len())?;
        let h = self.session.head();
        let mut changes = h.corrections.clone();
        let hash = h.content_hash()?;
        let key = format!(
            "n7:{hash}:{}:{}",
            self.session.audit().len(),
            self.atelier.history.cursor
        );
        let mut ids = BTreeSet::new();
        let mut finishes = vec![];
        for (i, part) in parts.into_iter().enumerate() {
            let id = if copy {
                EntityId::deterministic(format!("{key}:{i}"))
            } else {
                part.id()
            };
            ids.insert(id);
            match part {
                Part::Model(mut p, coat) => {
                    let list = changes.placements.get_or_insert_with(Vec::new);
                    if copy {
                        p.id = id;
                        p.locked = false;
                        if let Some(c) = coat {
                            finishes.push((id, p.asset_hash, c))
                        }
                        list.push(*p);
                    } else {
                        let old = list
                            .iter_mut()
                            .find(|x| x.id == id)
                            .ok_or("Objet absent.")?;
                        old.transform = p.transform;
                    }
                }
                Part::House(mut b) => {
                    let list = changes.buildings.get_or_insert_with(Vec::new);
                    if copy {
                        b.id = id;
                        b.locked = false;
                        list.push(b)
                    } else {
                        list.iter_mut()
                            .find(|x| x.id == id)
                            .ok_or("Bâtiment absent.")?
                            .origin_m = b.origin_m
                    }
                }
            }
        }
        if let Some(placements) = changes.placements.as_mut() {
            placements.sort_by_key(|p| p.id)
        }
        if let Some(buildings) = changes.buildings.as_mut() {
            buildings.sort_by_key(|b| b.id)
        }
        if changes
            .placements
            .as_ref()
            .is_some_and(|p| p.len() > MAX_MANUAL_PLACEMENTS)
        {
            return Err("La zone ne peut pas contenir autant d’objets.".into());
        }
        if changes == h.corrections {
            self.message = "La sélection est déjà en place".into();
            self.refresh = true;
            return Ok(());
        }
        let command_id = CommandId::deterministic(format!(
            "{key}:{}",
            forge_core::canonical_json_sha256(&changes).map_err(err)?
        ));
        let request = ZoneRequest {
            command_id,
            expected_revision: h.revision,
            expected_hash: hash,
            action: ZoneAction::edit(changes),
        };
        // A placement does not change the terrain projection. The zone and all
        // per-instance finishes enter the same history step on successful execution.
        if copy {
            self.atelier.batch.finishes = Some(finishes);
        }
        let result = self.apply(w, Change::Edit(request), ids.last().copied(), label);
        self.atelier.batch.finishes = None;
        result?;
        self.atelier.group = ids;
        Ok(())
    }
    fn align_parts(&mut self, w: &mut World, body: &str) -> Answer<()> {
        if self.locked() {
            return Err("Déverrouillez les éléments à aligner.".into());
        }
        let mut kit = self.template()?;
        let (axis_key, how) = body.split_once(' ').ok_or("Choisissez un axe.")?;
        let dir = basis(axis(axis_key)?);
        let count = kit.parts.len();
        if count < 2 || how == "spread" && count < 3 {
            return Err(
                "L’alignement demande deux éléments, la répartition en demande trois.".into(),
            );
        }
        let (lo, hi) = kit.bounds(&self.sizes)?;
        let mut order = vec![];
        for (i, p) in kit.parts.iter().enumerate() {
            let frame = p.frame(&self.sizes)?;
            let (a, b) = bounds(frame);
            order.push((i, dir.dot(frame.translation), dir.dot(a), dir.dot(b)));
        }
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        let start = order[0].1;
        let end = order[count - 1].1;
        for (rank, (i, center, min, max)) in order.into_iter().enumerate() {
            let delta = match how {
                "low" => dir.dot(lo) - min,
                "high" => dir.dot(hi) - max,
                "middle" => dir.dot((lo + hi) * 0.5) - center,
                "spread" => start + (end - start) * rank as f32 / (count - 1) as f32 - center,
                _ => return Err("Alignement inconnu.".into()),
            };
            kit.parts[i].shift(dir * delta)
        }
        self.publish_parts(w, kit.parts, false, "Alignement appliqué")
    }
    fn series(&mut self, w: &mut World, body: &str, preview: bool) -> Answer<()> {
        let Pattern {
            shape,
            count,
            step,
            angle,
            snap,
        } = serde_json::from_str(body).map_err(err)?;
        let source = self.template()?;
        limit(count.saturating_mul(source.parts.len()))?;
        if !step.is_finite() || step <= 0. || !angle.is_finite() {
            return Err("Indiquez une distance positive et un angle valide.".into());
        }
        let mut copies = vec![];
        for i in 0..count {
            let (degrees, distance) = match shape {
                Shape::Line => (angle, step * (i + 1) as f32),
                Shape::Ring => (angle + 360. * i as f32 / count as f32, step),
            };
            let (s, c) = degrees.to_radians().sin_cos();
            let mut group = source.clone();
            group.shift(Vec3::new(c, 0., s) * distance);
            copies.extend(group.parts)
        }
        self.seat(w, &mut copies, snap, false, 0.)?;
        if preview {
            self.atelier.batch.preview = copies
                .iter()
                .map(|p| p.frame(&self.sizes))
                .collect::<Answer<_>>()?;
            return Ok(());
        }
        self.publish_parts(w, copies, true, "Série placée")
    }
    pub(super) fn draw_batch(&self, gizmos: &mut Gizmos) {
        let ink = Color::srgb(0.35, 1., 0.88);
        for t in &self.atelier.batch.preview {
            gizmos.cube(*t, ink)
        }
        if self.atelier.batch.duplicate.is_some()
            && let Some(d) = &self.atelier.drag
            && let Ok(kit) = self.template()
        {
            for p in kit.parts {
                if let Ok(t) = p.frame(&self.sizes) {
                    gizmos.cube(d.delta.preview(t), ink)
                }
            }
        }
    }
    pub(super) fn copy_slide(&mut self, w: &mut World, d: Delta, snap: Snap) -> Answer<()> {
        let mut kit = self.template()?;
        kit.shift(basis(d.axis) * d.value);
        if !matches!(d.axis, Axis::Y) {
            self.seat(w, &mut kit.parts, snap, false, 0.)?
        }
        self.publish_parts(w, kit.parts, true, "Copie placée")
    }
    fn stamp(&mut self, w: &mut World, body: &str, hits: &[Vec3]) -> Answer<()> {
        let (name, snap, xy): (String, Snap, [f32; 2]) = serde_json::from_str(body).map_err(err)?;
        let mut kit = (*kits(&self.atelier.history)
            .get(name.as_str())
            .ok_or("Préfabriqué introuvable.")?)
        .clone();
        let mut target = *hits.last().ok_or("Visez le terrain.")?;
        if snap == Snap::Top {
            let (cam, t) = view(w)?;
            let ray = cam
                .viewport_to_world(
                    &t,
                    Vec2::from_array(xy)
                        * cam.logical_viewport_size().ok_or("Vue indisponible.")?,
                )
                .map_err(err)?;
            let (targets, _) = self.supports(w, false);
            let mut state = SystemState::<MeshRayCast>::new(w);
            let mut caster = state.get_mut(w).map_err(err)?;
            let filter = |e| targets.contains(&e);
            let settings = MeshRayCastSettings::default()
                .with_visibility(RayCastVisibility::Visible)
                .with_filter(&filter);
            if let Some((_, hit)) = caster.cast_ray(ray, &settings).first()
                && hit.distance < ray.origin.distance(target)
            {
                if hit.normal.y < 0.05 {
                    return Err("Visez le dessus du support.".into());
                }
                target = hit.point
            }
        }
        kit.shift(target);
        self.publish_parts(w, kit.parts, true, "Préfabriqué placé")
    }
    fn command7(&mut self, w: &mut World, op: &str, body: &str, hits: &[Vec3]) -> Answer<()> {
        self.cancel_drag(w);
        match op {
            "grab7" => {
                if self.atelier.mode != Mode::Move {
                    return Err("Choisissez Déplacer pour dupliquer.".into());
                }
                let (kind, rest) = body.split_once(' ').ok_or("Axe absent.")?;
                let snap = read_snap(kind)?;
                limit(self.selected_ids().len())?;
                self.begin_drag(w, rest)?;
                if let Some(d) = self.atelier.drag.as_mut() {
                    d.initial.clear();
                }
                self.atelier.batch.duplicate = Some(snap);
                Ok(())
            }
            "align7" => self.align_parts(w, body),
            "seat7" => {
                if self.locked() {
                    return Err("Déverrouillez les éléments à poser.".into());
                }
                let (mode, height) = body.split_once(' ').ok_or("Décalage absent.")?;
                let offset = height
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("Hauteur invalide.")?;
                let mut kit = self.template()?;
                self.seat(w, &mut kit.parts, read_snap(mode)?, true, offset)?;
                self.publish_parts(w, kit.parts, false, "Sélection posée")
            }
            "keep7" | "forget7" => self.manage_kit(op, body),
            "stamp7" => self.stamp(w, body, hits),
            "preview7" | "place7" => self.series(w, body, op == "preview7"),
            "stop7" => Ok(()),
            _ => Err("Commande de placement inconnue.".into()),
        }
    }
    pub(in super::super) fn batch_action(
        &mut self,
        w: &mut World,
        cmd: &str,
        hits: &[Vec3],
    ) -> Option<Answer<()>> {
        let (op, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
        #[cfg(land)]
        if !matches!(
            op,
            "trace8" | "route8" | "adjust8" | "plant8" | "focus" | "save"
        ) {
            self.atelier.batch.landscape.clear_path();
        }
        if !matches!(op, "slide" | "release") {
            self.atelier.batch.duplicate = None;
        }
        if !matches!(op, "focus" | "mode3") {
            self.atelier.batch.preview.clear();
        }
        if !matches!(
            op,
            "grab7"
                | "align7"
                | "seat7"
                | "keep7"
                | "forget7"
                | "stamp7"
                | "preview7"
                | "place7"
                | "stop7"
        ) {
            return None;
        }
        Some(self.command7(w, op, body, hits))
    }
}
fn read_snap(key: &str) -> Answer<Snap> {
    match key {
        "ground" => Ok(Snap::Ground),
        "top" => Ok(Snap::Top),
        "free" => Ok(Snap::Free),
        _ => Err("Aimantation inconnue.".into()),
    }
}
