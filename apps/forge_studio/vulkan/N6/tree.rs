//! Personal folders of placement IDs. No Bevy entities are serialized.
use super::surface::Step;
use super::*;
use crate::Orbit;
#[path = "check.rs"]
mod check;
pub(in super::super) type Folders = BTreeMap<String, BTreeSet<EntityId>>;
pub(super) fn validate(groups: &Folders) -> Answer<()> {
    let mut names = BTreeSet::new();
    let mut assigned = BTreeSet::new();
    for (name, ids) in groups {
        if name.trim() != name
            || name.is_empty()
            || name.chars().count() > 48
            || name.chars().any(char::is_control)
            || !names.insert(name.to_lowercase())
        {
            return Err("Choisissez un nom de dossier unique de 1 à 48 caractères.".into());
        }
        if ids.iter().any(|id| !assigned.insert(id)) {
            return Err("Un élément ne peut appartenir qu’à un dossier.".into());
        }
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum EditFolder {
    Create { name: String },
    Rename { from: String, name: String },
    Remove { name: String },
    Move { name: Option<String> },
}
impl Editor {
    fn folders(&self) -> Folders {
        let h = &self.atelier.history;
        h.events[..h.cursor]
            .iter()
            .rev()
            .find_map(|s| {
                if let Step::Folders { groups, .. } = s {
                    Some(groups.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default()
    }
    pub(super) fn decorate_tree(&self, s: &mut Value) {
        s["folders"] = json!(self.folders());
    }
    fn folder_edit(&mut self, body: &str) -> Answer<()> {
        let action: EditFolder =
            serde_json::from_str(body).map_err(|_| "Action de dossier invalide.")?;
        let mut groups = self.folders();
        let old = groups.clone();
        let selection = self.selected_ids();
        let message = match action {
            EditFolder::Create { name } => {
                if groups.contains_key(&name) {
                    return Err("Ce nom est déjà utilisé.".into());
                }
                for ids in groups.values_mut() {
                    ids.retain(|i| !selection.contains(i))
                }
                groups.insert(name, selection);
                "Dossier créé"
            }
            EditFolder::Rename { from, name } => {
                let ids = groups.remove(&from).ok_or("Dossier absent.")?;
                if groups.insert(name, ids).is_some() {
                    return Err("Ce nom est déjà utilisé.".into());
                }
                "Dossier renommé"
            }
            EditFolder::Remove { name } => {
                groups.remove(&name).ok_or("Dossier absent.")?;
                "Dossier dissous, éléments conservés"
            }
            EditFolder::Move { name } => {
                if selection.is_empty() {
                    return Err("Sélectionnez des éléments à ranger.".into());
                }
                for ids in groups.values_mut() {
                    ids.retain(|i| !selection.contains(i))
                }
                if let Some(name) = name {
                    groups
                        .get_mut(&name)
                        .ok_or("Dossier absent.")?
                        .extend(selection);
                }
                "Sélection rangée"
            }
        };
        validate(&groups)?;
        if groups == old {
            return Ok(());
        }
        let h = &mut self.atelier.history;
        let base =
            forge_core::canonical_json_sha256(&(self.session.head().content_hash()?, h.stamp()?))
                .map_err(err)?;
        let command = CommandId::deterministic(format!(
            "n6:{base}:{body}:{selection_key}",
            selection_key = forge_core::canonical_json_sha256(&groups).map_err(err)?
        ));
        h.add(Step::Folders {
            command,
            base,
            groups,
        });
        self.message = message.into();
        self.refresh = true;
        Ok(())
    }
    pub(in super::super) fn tree_action(&mut self, w: &mut World, cmd: &str) -> Answer<()> {
        let (kind, body) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match kind {
            "branch" => {
                let requested: BTreeSet<EntityId> =
                    serde_json::from_str(body).map_err(|_| "Sélection invalide.")?;
                let ids = items(self.session.head(), &self.sizes)
                    .map(|row| row.0)
                    .filter(|id| requested.contains(id))
                    .collect();
                self.choose_many(ids);
                return Ok(());
            }
            "folder" => return self.folder_edit(body),
            "frameItem" => {
                let id: EntityId = serde_json::from_str(body).map_err(err)?;
                if !items(self.session.head(), &self.sizes).any(|p| p.0 == id) {
                    return Err("Élément absent.".into());
                }
                self.choose_many(BTreeSet::from([id]));
            }
            _ => (),
        }
        let center = self.pivot().ok_or("Sélectionnez un élément à cadrer.")?;
        let radius = items(self.session.head(), &self.sizes)
            .filter(|p| self.chosen(p.0))
            .map(|(id, _, base, _, size)| {
                self.center_of(id, base, size).distance(center) + size.length() * 0.5
            })
            .fold(0., f32::max);
        w.resource_mut::<Orbit>().frame(center, radius);
        Ok(())
    }
}
