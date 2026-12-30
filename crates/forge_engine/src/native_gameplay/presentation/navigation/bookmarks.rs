//! Personal bookmarks are local preferences. They do not unlock abilities or places.
use forge_core::{AreaId, ContentHash, EntityId, ModuleId, document_store::DocumentStore};
use forge_gameplay::GameplayDocument;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bookmarks {
    version: u32,
    module: ModuleId,
    area: AreaId,
    actor: EntityId,
    pinned: Vec<EntityId>,
    tracked: Option<EntityId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    followed: BTreeSet<EntityId>,
}

pub(super) struct LocalBookmarks {
    root: PathBuf,
    values: Bookmarks,
    revision: Option<ContentHash>,
}

impl LocalBookmarks {
    fn store(&self, create: bool) -> Result<Option<DocumentStore>, String> {
        let root = self.root.canonicalize().map_err(|e| e.to_string())?;
        let name = format!(
            "player-menu-{}-{}-{}",
            self.values.module, self.values.area, self.values.actor
        );
        let path = root.join(name);
        if !path.try_exists().map_err(|e| e.to_string())? {
            if !create {
                return Ok(None);
            }
            std::fs::create_dir(&path).map_err(|e| e.to_string())?;
        }
        let target = path.canonicalize().map_err(|e| e.to_string())?;
        if target != path || !target.is_dir() {
            return Err("Dossier de raccourcis inaccessible.".into());
        }
        DocumentStore::open(&target)
            .map(Some)
            .map_err(|e| e.to_string())
    }

    pub(super) fn open(root: &Path, doc: &GameplayDocument) -> Result<Self, String> {
        let mut local = Self {
            root: root.to_owned(),
            values: Bookmarks {
                version: 1,
                module: doc.module_id,
                area: doc.area_id,
                actor: doc.player,
                pinned: Vec::new(),
                tracked: None,
                followed: BTreeSet::new(),
            },
            revision: None,
        };
        let Some(store) = local.store(false)? else {
            return Ok(local);
        };
        let Some(saved) = store.load().map_err(|e| e.to_string())? else {
            return Ok(local);
        };
        if saved.bytes.len() > 8192 {
            return Err("Raccourcis trop volumineux.".into());
        }
        let mut record: Bookmarks =
            serde_json::from_slice(&saved.bytes).map_err(|e| e.to_string())?;
        if record.version != 1
            || record.module != doc.module_id
            || record.area != doc.area_id
            || record.actor != doc.player
            || record.pinned.len() > 9
            || record
                .pinned
                .iter()
                .enumerate()
                .any(|(i, id)| record.pinned[..i].contains(id))
        {
            return Err("Raccourcis incompatibles avec ce personnage.".into());
        }
        record.pinned.retain(|id| {
            doc.simulation
                .as_ref()
                .and_then(|s| s.actor_abilities.get(&doc.player))
                .is_some_and(|known| known.contains(id))
        });
        record
            .followed
            .retain(|id| doc.factions.as_ref().and_then(|f| f.faction(*id)).is_some());
        local.values = record;
        local.revision = Some(saved.hash);
        Ok(local)
    }

    pub(super) fn write(
        &mut self,
        pinned: &[EntityId],
        tracked: Option<EntityId>,
        followed: &BTreeSet<EntityId>,
    ) -> Result<(), String> {
        let store = self.store(true)?.ok_or("Dossier de raccourcis absent.")?;
        let values = Bookmarks {
            version: 1,
            module: self.values.module,
            area: self.values.area,
            actor: self.values.actor,
            pinned: pinned.to_vec(),
            tracked,
            followed: followed.clone(),
        };
        let bytes = serde_json::to_vec(&values).map_err(|e| e.to_string())?;
        self.revision = Some(
            store
                .save(self.revision, &bytes)
                .map_err(|e| e.to_string())?,
        );
        self.values = values;
        Ok(())
    }

    pub(super) fn read(&self) -> (Vec<EntityId>, Option<EntityId>, BTreeSet<EntityId>) {
        (
            self.values.pinned.clone(),
            self.values.tracked,
            self.values.followed.clone(),
        )
    }
}
