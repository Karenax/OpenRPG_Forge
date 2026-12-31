use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Coat {
    pub tint: [u8; 3],
    pub metal: u8,
    pub rough: u8,
    pub varnish: u8,
    pub glow: u8,
}
impl Coat {
    pub(super) fn validate(self) -> Answer<()> {
        if [self.metal, self.rough, self.varnish, self.glow]
            .iter()
            .any(|v| *v > 100)
        {
            return Err("Choisissez une valeur entre 0 et 100.".into());
        }
        Ok(())
    }
    fn apply(self, source: &StandardMaterial) -> StandardMaterial {
        let mut m = source.clone();
        let [r, g, b] = self.tint;
        let color = Color::srgb_u8(r, g, b);
        m.base_color = color.with_alpha(m.base_color.alpha());
        m.metallic_roughness_texture = None;
        m.metallic = f32::from(self.metal) / 100.;
        // A single specular lobe follows the source normal map. The secondary
        // clearcoat pass washed out the texture on the Valley lighting rig.
        let polish = f32::from(self.varnish) / 100.;
        m.clearcoat = 0.;
        m.reflectance = 0.42 + polish * 0.26;
        m.perceptual_roughness = (f32::from(self.rough) / 100. * (1. - 0.30 * polish)).max(0.089);
        // Keep emission in the same exposure space as the lit surface.
        m.emissive_exposure_weight = 1.;
        m.emissive = color.to_linear() * (f32::from(self.glow) / 100.).powi(2) * 1500.;
        m
    }
}
#[derive(Serialize, Deserialize)]
pub(super) enum Step {
    Zone,
    #[cfg(batch)]
    Placed {
        finishes: Vec<(EntityId, ContentHash, Coat)>,
    },
    #[cfg(batch)]
    Prefab {
        command: CommandId,
        base: ContentHash,
        name: String,
        kit: Option<Box<super::batch::Kit>>,
    },
    #[cfg(scene)]
    Folders {
        command: CommandId,
        base: ContentHash,
        groups: super::tree::Folders,
    },
    Finish {
        command: CommandId,
        base: ContentHash,
        targets: Vec<(EntityId, ContentHash)>,
        coat: Option<Coat>,
    },
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct History {
    pub(super) events: Vec<Step>,
    pub(super) cursor: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u32,
    zone: String,
    history: History,
    stamp: ContentHash,
}
impl Step {
    fn is_zone(&self) -> bool {
        match self {
            Step::Zone => true,
            #[cfg(batch)]
            Step::Placed { .. } => true,
            _ => false,
        }
    }
}
impl History {
    pub(super) fn stamp(&self) -> Answer<Option<ContentHash>> {
        if self.cursor == 0 {
            return Ok(None);
        }
        forge_core::canonical_json_sha256(&self.events[..self.cursor].iter().collect::<Vec<_>>())
            .map(Some)
            .map_err(err)
    }
    pub(super) fn add(&mut self, step: Step) {
        self.events.truncate(self.cursor);
        self.events.push(step);
        self.cursor += 1;
    }
    pub(super) fn coat(&self, id: EntityId, hash: ContentHash) -> Option<Coat> {
        self.events[..self.cursor]
            .iter()
            .rev()
            .find_map(|s| match s {
                #[cfg(batch)]
                Step::Placed { finishes } => finishes
                    .iter()
                    .find(|(i, k, _)| *i == id && *k == hash)
                    .map(|p| Some(p.2)),
                Step::Finish { targets, coat, .. } if targets.contains(&(id, hash)) => Some(*coat),
                _ => None,
            })
            .flatten()
    }
}
#[derive(Default)]
pub(super) struct Surface {
    original: BTreeMap<Entity, (Handle<StandardMaterial>, Option<Coat>)>,
    pub(super) preview: Option<Option<Coat>>,
    dirty: bool,
}
impl Editor {
    #[cfg(studio24)]
    pub(in super::super) fn studio_history(&mut self, zone: &ZoneEditSession) -> Answer<()> {
        // A Studio archive has the canonical command stream but no local
        // materials or folder events. Preserve the redo tail as well.
        let mut history = History::default();
        for entry in zone.audit() {
            match &entry.request.action {
                ZoneAction::Undo => {
                    history.cursor = history
                        .cursor
                        .checked_sub(1)
                        .ok_or("Annulation sans commande.")?
                }
                ZoneAction::Redo if history.cursor < history.events.len() => history.cursor += 1,
                ZoneAction::Redo => return Err("Rétablissement sans commande.".into()),
                _ => history.add(Step::Zone),
            }
        }
        if (history.cursor > 0) != zone.can_undo()
            || (history.cursor < history.events.len()) != zone.can_redo()
        {
            return Err("Historique de la carte incomplet.".into());
        }
        self.atelier.incoming = Some(history);
        Ok(())
    }
    pub(in super::super) fn envelope(&self) -> Answer<Vec<u8>> {
        let zone = String::from_utf8(self.session.archive_bytes()?).map_err(err)?;
        let history = &self.atelier.history;
        let stamp = forge_core::canonical_json_sha256(&(&zone, history)).map_err(err)?;
        serde_json::to_vec(&json!({"version":1,"zone":zone,"history":history,"stamp":stamp}))
            .map_err(err)
    }
    pub(in super::super) fn stored(&mut self) -> Answer<()> {
        self.atelier.clean = self.atelier.history.stamp()?;
        Ok(())
    }
    pub(in super::super) fn restore_envelope(&mut self, bytes: &[u8]) -> Answer<ZoneEditSession> {
        let Envelope {
            version,
            zone,
            history,
            stamp,
        } = serde_json::from_slice(bytes).map_err(err)?;
        if version != 1
            || history.cursor > history.events.len()
            || forge_core::canonical_json_sha256(&(&zone, &history)).map_err(err)? != stamp
        {
            return Err("Cette sauvegarde N5 est incomplète ou incompatible.".into());
        }
        for event in &history.events {
            #[cfg(batch)]
            super::batch::validate_event(event)?;
            #[cfg(scene)]
            if let Step::Folders { groups, .. } = event {
                super::tree::validate(groups)?;
            }
            if let Step::Finish { coat, targets, .. } = event {
                if let Some(c) = coat {
                    c.validate()?;
                }
                if targets.is_empty() {
                    return Err("Finition sans objet.".into());
                }
            }
        }
        let session = ZoneEditSession::from_archive_bytes(zone.as_bytes())?;
        let cursor = session
            .audit()
            .iter()
            .fold(0usize, |index, r| match r.request.action {
                ZoneAction::Undo => index.saturating_sub(1),
                _ => index + 1,
            });
        if history.events[..history.cursor]
            .iter()
            .filter(|s| s.is_zone())
            .count()
            != cursor
            || (history.events[history.cursor..].iter().any(Step::is_zone) && !session.can_redo())
        {
            return Err("Historique de zone incohérent.".into());
        }
        self.atelier.incoming = Some(history);
        Ok(session)
    }
    pub(in super::super) fn record(&mut self, action: Option<&ZoneAction>) -> Answer<()> {
        let hist = &mut self.atelier.history;
        match action {
            None => {
                *hist = self.atelier.incoming.take().ok_or("Historique absent.")?;
                self.stored()?;
            }
            Some(ZoneAction::Undo) => hist.cursor -= 1,
            Some(ZoneAction::Redo) => hist.cursor += 1,
            Some(_) => {
                #[cfg(batch)]
                if let Some(finishes) = self.atelier.batch.finishes.take() {
                    hist.add(Step::Placed { finishes });
                    return Ok(());
                }
                hist.add(Step::Zone)
            }
        }
        Ok(())
    }
    pub(in super::super) fn material_history(&mut self, redo: bool) -> Answer<bool> {
        self.cancel_surface();
        let hist = &mut self.atelier.history;
        let i = if redo {
            Some(hist.cursor)
        } else {
            hist.cursor.checked_sub(1)
        };
        let step = i
            .and_then(|n| hist.events.get(n))
            .ok_or("Historique épuisé.")?;
        if step.is_zone() {
            return Ok(false);
        }
        if redo {
            hist.cursor += 1;
        } else {
            hist.cursor -= 1;
        }
        self.message = if redo {
            "Modification rétablie"
        } else {
            "Modification annulée"
        }
        .into();
        self.refresh = true;
        Ok(true)
    }
    pub(super) fn current_coat(&self) -> Option<Coat> {
        let p = objects(self.session.head())
            .iter()
            .find(|p| Some(p.id) == self.selected)?;
        self.atelier.history.coat(p.id, p.asset_hash)
    }
    pub(super) fn can_coat(&self) -> bool {
        let ids = self.selected_ids();
        !ids.is_empty()
            && ids.iter().all(|id| {
                objects(self.session.head())
                    .iter()
                    .any(|p| p.id == *id && !p.locked && !self.catalog.is_special(pin(p)))
            })
    }
    pub(in super::super) fn cancel_surface(&mut self) {
        self.atelier.surface.preview = None;
        self.atelier.surface.dirty = true;
    }
    pub(super) fn surface_command(&mut self, w: &mut World, cmd: &str, c: CommandId) -> Answer<()> {
        let (op, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
        if op == "discard" {
            self.cancel_surface();
            return Ok(());
        }
        if !self.can_coat() {
            return Err("Sélectionnez des modèles modifiables.".into());
        }
        let coat: Option<Coat> = serde_json::from_str(body).map_err(err)?;
        if let Some(value) = coat {
            value.validate()?
        }
        let targets = objects(self.session.head())
            .iter()
            .filter(|p| self.chosen(p.id))
            .map(|p| (p.id, p.asset_hash))
            .collect::<Vec<_>>();
        for (id, _) in &targets {
            let root = self
                .instances
                .iter()
                .find(|i| i.0 == *id)
                .ok_or("Objet absent.")?
                .1;
            if material_nodes(w, root)?.is_empty() {
                return Err("Cette matière utilise son propre rendu.".into());
            }
        }
        if op == "preview" {
            self.atelier.surface.preview = Some(coat);
            self.atelier.surface.dirty = true;
        } else {
            self.cancel_surface();
            if targets
                .iter()
                .all(|&(i, h)| self.atelier.history.coat(i, h) == coat)
            {
                self.refresh = true;
                return Ok(());
            }
            let base = forge_core::canonical_json_sha256(&(
                self.session.head().content_hash()?,
                self.atelier.history.stamp()?,
            ))
            .map_err(err)?;
            let command =
                CommandId::deterministic(format!("{c}:{base}:{}", self.atelier.history.cursor));
            self.atelier.history.add(Step::Finish {
                command,
                base,
                targets,
                coat,
            });
            self.message = if coat.is_some() {
                "Finition appliquée"
            } else {
                "Matériaux d’origine restaurés"
            }
            .into();
            self.refresh = true;
        }
        Ok(())
    }
    pub(super) fn render_surface(&mut self, w: &mut World) -> Answer<()> {
        if !self.atelier.surface.dirty {
            return Ok(());
        }
        self.atelier
            .surface
            .original
            .retain(|e, _| w.get_entity(*e).is_ok());
        let mut retry = false;
        for &(id, root, (_, hash)) in &self.instances {
            let saved = self.atelier.history.coat(id, hash);
            let desired = if self.chosen(id) {
                self.atelier.surface.preview.unwrap_or(saved)
            } else {
                saved
            };
            let nodes = material_nodes(w, root)?;
            if nodes.is_empty() && w.get::<Children>(root).is_none() {
                retry = true;
                continue;
            }
            for node in nodes {
                let source = w
                    .get::<MeshMaterial3d<StandardMaterial>>(node)
                    .ok_or("Matière absente.")?
                    .0
                    .clone();
                let (original, applied) = self
                    .atelier
                    .surface
                    .original
                    .entry(node)
                    .or_insert((source, None));
                if *applied == desired {
                    continue;
                }
                let handle = if let Some(value) = desired {
                    let mut mats = w.resource_mut::<Assets<StandardMaterial>>();
                    let base = mats
                        .get(&*original)
                        .ok_or("Matière d’origine indisponible.")?;
                    let instance = value.apply(base);
                    mats.add(instance)
                } else {
                    original.clone()
                };
                w.entity_mut(node).insert(MeshMaterial3d(handle));
                *applied = desired;
            }
        }
        self.atelier.surface.dirty = retry;
        Ok(())
    }
}
pub(super) fn material_nodes(w: &World, root: Entity) -> Answer<Vec<Entity>> {
    let mut pending = vec![root];
    let mut nodes = vec![];
    while let Some(node) = pending.pop() {
        if let Some(rejected) = w.get::<forge_engine::source_fragment::SourceFragmentRejected>(node)
        {
            return Err(rejected.0.clone());
        }
        if w.get::<MeshMaterial3d<StandardMaterial>>(node).is_some() {
            nodes.push(node)
        }
        if let Some(children) = w.get::<Children>(node) {
            pending.extend(children.iter())
        }
    }
    Ok(nodes)
}
