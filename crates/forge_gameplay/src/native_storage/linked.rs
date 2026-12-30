//! Native linked solo owns **one** `GameStorage`, always anchored at the entry.
//! Neither the active scene nor a caller-provided string chooses an on-disk path.
use super::{GameStorage, ResumeRequestDisposition, StartIntent, existing_directory, read_request};
use crate::{
    GameSession, GameplayError,
    linked_solo::{Cross, Decision, Rules, SCHEMA, VERSION},
};
use forge_core::{
    AreaId, ContentHash, ModuleId, bytes_sha256,
    document_store::{DocumentStore, StoredDocument},
};
use serde::Deserialize;
use std::{fs, path::Path};

const CONFLICT: &str = "La sauvegarde a changé. Vérifiez-la à nouveau.";
const MISSING: &str = "Aucune sauvegarde de ce parcours.";
const PENDING: &str = "Écriture interrompue. Reprenez explicitement la dernière sauvegarde.";

pub(super) fn is_linked(bytes: &[u8]) -> Result<bool, String> {
    #[derive(Deserialize)]
    struct Header {
        schema: String,
        version: u32,
    }
    let h: Header = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    match (h.schema.as_str(), h.version) {
        (SCHEMA, VERSION) | (crate::linked_solo_v2::SCHEMA, crate::linked_solo_v2::VERSION) => {
            Ok(true)
        }
        (crate::save::SOLO_SAVE_SCHEMA, 1..=crate::save::LATEST_SAVE_VERSION) => Ok(false),
        _ => Err("Format ou version de sauvegarde inconnu.".into()),
    }
}

/// Format dispatch only. The reader must still check the complete save against
/// admitted documents and pin its digest again under the runtime lock.
pub fn is_linked_slot(
    root: &Path,
    module: ModuleId,
    entry: AreaId,
) -> Result<Option<bool>, String> {
    let Some(directory) = existing_directory(root, module, entry)? else {
        return Ok(None);
    };
    let store = DocumentStore::open(&directory).map_err(|e| e.to_string())?;
    if let Some(saved) = store.load().map_err(|e| e.to_string())? {
        return is_linked(&saved.bytes).map(Some);
    }
    if store.pending().map_err(|e| e.to_string())?.is_some() {
        return Err(PENDING.into());
    }
    Ok(None)
}

/// Runtime lock over a pinned route. Transitions and F5 use the same lock,
/// save destination, CAS, staging file and stable resume-request protocol.
pub struct Storage {
    slot: GameStorage,
    rules: Rules,
}

impl Storage {
    /// Preserve the launcher's exact intent. Do not consume its request until
    /// scene admission succeeds; never replace an unreadable save with a new one.
    pub fn open(
        root: &Path,
        rules: &Rules,
        intent: StartIntent,
    ) -> Result<(Self, GameSession), String> {
        rules.check().map_err(|e| e.to_string())?;
        let mut slot = if matches!(intent, StartIntent::Resume(_)) {
            GameStorage::open_existing(root, &rules.from)?.ok_or(MISSING)?
        } else {
            if fs::symlink_metadata(root).is_ok() {
                existing_directory(root, rules.scope.module, rules.scope.entry)?;
            }
            GameStorage::open(root, &rules.from)?
        };
        let (bytes, compatible) = slot.requested_resume_with_intent(&rules.from, intent)?;
        if compatible {
            return Err("La reprise exige les deux cartes d’origine.".into());
        }
        let storage = Self {
            slot,
            rules: rules.clone(),
        };
        let session = if let Some(bytes) = bytes {
            let hash = bytes_sha256(&bytes);
            if Some(hash) != storage.hash() {
                return Err(CONFLICT.into());
            }
            let resident = storage
                .rules
                .read(&bytes)
                .map_err(|e| e.to_string())?
                .resident()
                .clone();
            if let Some(pending) = storage.slot.store.pending().map_err(|e| e.to_string())? {
                if intent != StartIntent::Resume(hash) {
                    return Err(PENDING.into());
                }
                storage.archive_interruption(pending.hash)?;
            }
            resident
        } else {
            if storage.has_saved_checkpoint() {
                return Err("Une sauvegarde existe. Choisissez de reprendre cette partie.".into());
            }
            storage.ensure_idle()?;
            GameSession::new(rules.from.clone(), rules.scope.entry_head)
                .map_err(|e| e.to_string())?
        };
        Ok((storage, session))
    }

    /// Inspect only; no request, recovery or save is performed.
    pub fn open_existing(root: &Path, rules: &Rules) -> Result<Option<Self>, String> {
        rules.check().map_err(|e| e.to_string())?;
        let Some(slot) = GameStorage::open_existing(root, &rules.from)? else {
            return Ok(None);
        };
        let storage = Self {
            slot,
            rules: rules.clone(),
        };
        storage.resident()?;
        Ok(Some(storage))
    }

    /// Internal worker hand-off only: unlike a launcher resume, this requires
    /// the exact post-passage checkpoint and no outstanding launch request.
    pub fn reopen(
        root: &Path,
        rules: &Rules,
        expected: ContentHash,
    ) -> Result<(Self, GameSession), String> {
        let storage = Self::open_existing(root, rules)?.ok_or(MISSING)?;
        storage.ensure_idle()?;
        if storage.hash() != Some(expected) {
            return Err(CONFLICT.into());
        }
        let session = storage.resident()?;
        if session.document().area_id != rules.scope.target {
            return Err("Cette sauvegarde précède le passage.".into());
        }
        Ok((storage, session))
    }

    #[must_use]
    pub const fn scope(&self) -> &crate::linked_solo::Scope {
        &self.rules.scope
    }
    #[must_use]
    pub const fn required_quest(&self) -> Option<forge_core::EntityId> {
        self.rules.required_quest
    }

    #[must_use]
    pub const fn hash(&self) -> Option<ContentHash> {
        self.slot.stored_hash
    }

    #[must_use]
    pub const fn has_saved_checkpoint(&self) -> bool {
        self.slot.has_saved_checkpoint()
    }

    /// Always return the resident of the *committed* frame, never staging.
    pub fn resident(&self) -> Result<GameSession, String> {
        let doc = self.committed()?;
        let pair = self.rules.read(&doc.bytes).map_err(|e| e.to_string())?;
        Ok(pair.resident().clone())
    }

    pub fn consume_resume_request(&mut self) -> Result<(), String> {
        if self.slot.consumed_request {
            self.resident()?;
        }
        self.slot.consume_resume_request()
    }

    pub fn request_pinned_resume(
        &mut self,
        expected: ContentHash,
    ) -> Result<ResumeRequestDisposition, String> {
        if self.hash() != Some(expected) {
            return Err(CONFLICT.into());
        }
        self.resident()?;
        self.slot.write_resume_request(expected, false, true)
    }

    pub fn request_resume(&mut self) -> Result<(), String> {
        self.request_pinned_resume(self.hash().ok_or(MISSING)?)
            .map(|_| ())
    }

    pub fn cancel_resume(&mut self) -> Result<(), String> {
        self.slot.cancel_resume(&self.rules.from)
    }

    /// Checkpoint the actual frozen live scene, not the last manual save.
    pub fn save(&mut self, live: &GameSession) -> Result<ContentHash, String> {
        self.ensure_idle()?;
        let next = if self.has_saved_checkpoint() {
            self.rules
                .checkpoint_live(&self.committed()?.bytes, live.clone())
        } else {
            self.rules.checkpoint(live.clone())
        }
        .map_err(|e| e.to_string())?;
        if self.hash() != Some(bytes_sha256(&next)) {
            self.slot.persist_checked(&next, |_| {})?;
        }
        self.hash().ok_or_else(|| MISSING.into())
    }

    /// Establish a recoverable origin before issuing the deterministic order.
    /// The caller must keep the scene frozen until commit succeeds or is refused.
    pub fn prepare(&mut self, live: &GameSession) -> Result<Cross, String> {
        if live.document().area_id != self.rules.scope.entry {
            return Err("Cette carte n’a pas de passage autorisé.".into());
        }
        self.save(live)?;
        self.rules
            .prepare(&self.committed()?.bytes)
            .map_err(|e| e.to_string())
    }

    /// Validate external facts on the two frozen scenes. Commit by CAS *before*
    /// returning the resident for projection. Exact replay performs no write.
    pub fn commit(
        &mut self,
        cmd: &Cross,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<(), GameplayError>,
    ) -> Result<GameSession, String> {
        self.ensure_idle()?;
        let current = self.committed()?;
        let decision = self
            .rules
            .plan(&current.bytes, cmd, admit)
            .map_err(|e| e.to_string())?;
        if let Decision::Commit(bytes) = decision {
            self.slot.persist_checked(&bytes, |_| {})?;
        }
        self.resident()
    }

    pub fn metadata(&self) -> Result<Option<serde_json::Value>, String> {
        if !self.has_saved_checkpoint() {
            return Ok(None);
        }
        let current = self.committed()?;
        let pair = self.rules.read(&current.bytes).map_err(|e| e.to_string())?;
        let frame: serde_json::Value =
            serde_json::from_slice(&current.bytes).map_err(|e| e.to_string())?;
        let active = &frame["zones"][usize::from(pair.recorded_command().is_some())];
        Ok(Some(serde_json::json!({
            "schema": SCHEMA, "version": VERSION,
            "path": self.slot.directory.join("authoring.json"), "sha256": current.hash,
            "resident": frame["resident"], "passage": pair.recorded_command(),
            "state_hash": active["state_hash"], "source_hash": active["source_hash"],
            "functional_hash": active["functional_hash"]
        })))
    }

    pub fn copy_committed_save(&self, output: &Path) -> Result<serde_json::Value, String> {
        self.resident()?;
        self.slot.copy_committed_save(output)
    }

    fn ensure_idle(&self) -> Result<(), String> {
        if read_request(&self.slot.directory.join("resume.json"))?.is_some() {
            return Err("Une reprise est déjà demandée.".into());
        }
        self.ensure_no_pending_write()
    }

    fn ensure_no_pending_write(&self) -> Result<(), String> {
        if self
            .slot
            .store
            .pending()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err(PENDING.into());
        }
        Ok(())
    }

    fn committed(&self) -> Result<StoredDocument, String> {
        let saved = self
            .slot
            .store
            .load()
            .map_err(|e| e.to_string())?
            .ok_or(MISSING)?;
        if self.hash() != Some(saved.hash) {
            return Err(CONFLICT.into());
        }
        Ok(saved)
    }

    // Only an exact explicit launcher Resume may put staging aside. An exclusive
    // directory avoids overwrites even across repeated interrupted writes. Never
    // delete, merge or promote staging, even if it happens to contain valid JSON.
    fn archive_interruption(&self, pending: ContentHash) -> Result<(), String> {
        let directory = &self.slot.directory;
        let mut archive = directory.join(format!("interrupted-{pending}"));
        for i in 1..=32 {
            match fs::create_dir(&archive) {
                Ok(()) => {
                    self.slot.check_owned_request()?;
                    self.committed()?;
                    if self
                        .slot
                        .store
                        .pending()
                        .map_err(|e| e.to_string())?
                        .map(|p| p.hash)
                        != Some(pending)
                    {
                        return Err(CONFLICT.into());
                    }
                    return fs::rename(
                        directory.join("authoring.pending"),
                        archive.join("authoring.pending"),
                    )
                    .map_err(|e| e.to_string());
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    archive = directory.join(format!("interrupted-{pending}-{i}"));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("Impossible d’archiver l’écriture interrompue. La reprise reste en attente.".into())
    }
}

/// Version 2 uses the same slot, lock and atomic document store as V1.
/// It never opens or converts V1 bytes as a V2 session.
pub struct StorageV2 {
    shared: Storage,
    rules: crate::linked_solo_v2::RulesV2,
}

impl StorageV2 {
    pub fn open(
        root: &Path,
        rules: &crate::linked_solo_v2::RulesV2,
        intent: StartIntent,
    ) -> Result<(Self, GameSession), String> {
        rules.check().map_err(|error| error.to_string())?;
        let forward = &rules.forward;
        let mut slot = if matches!(intent, StartIntent::Resume(_)) {
            GameStorage::open_existing(root, &forward.from)?.ok_or(MISSING)?
        } else {
            if fs::symlink_metadata(root).is_ok() {
                existing_directory(root, forward.scope.module, forward.scope.entry)?;
            }
            GameStorage::open(root, &forward.from)?
        };
        let (bytes, compatible) = slot.requested_resume_with_intent(&forward.from, intent)?;
        if compatible {
            return Err("La reprise exige les deux cartes d’origine.".into());
        }
        let storage = Self {
            shared: Storage {
                slot,
                rules: forward.clone(),
            },
            rules: rules.clone(),
        };
        let session = if let Some(bytes) = bytes {
            let hash = bytes_sha256(&bytes);
            if Some(hash) != storage.hash() {
                return Err(CONFLICT.into());
            }
            let resident = storage
                .rules
                .read(&bytes)
                .map_err(|error| error.to_string())?
                .resident()
                .clone();
            if let Some(pending) = storage
                .shared
                .slot
                .store
                .pending()
                .map_err(|error| error.to_string())?
            {
                if intent != StartIntent::Resume(hash) {
                    return Err(PENDING.into());
                }
                storage.shared.archive_interruption(pending.hash)?;
            }
            resident
        } else {
            if storage.shared.has_saved_checkpoint() {
                return Err("Une sauvegarde existe. Choisissez de reprendre cette partie.".into());
            }
            storage.shared.ensure_idle()?;
            GameSession::new(forward.from.clone(), forward.scope.entry_head)
                .map_err(|error| error.to_string())?
        };
        Ok((storage, session))
    }
    #[must_use]
    pub const fn hash(&self) -> Option<ContentHash> {
        self.shared.hash()
    }
    pub fn open_existing(
        root: &Path,
        rules: &crate::linked_solo_v2::RulesV2,
    ) -> Result<Option<Self>, String> {
        rules.check().map_err(|error| error.to_string())?;
        let Some(slot) = GameStorage::open_existing(root, &rules.forward.from)? else {
            return Ok(None);
        };
        let storage = Self {
            shared: Storage {
                slot,
                rules: rules.forward.clone(),
            },
            rules: rules.clone(),
        };
        storage.resident()?;
        Ok(Some(storage))
    }
    pub fn request_pinned_resume(
        &mut self,
        expected: ContentHash,
    ) -> Result<ResumeRequestDisposition, String> {
        if self.hash() != Some(expected) {
            return Err(CONFLICT.into());
        }
        self.resident()?;
        self.shared.slot.write_resume_request(expected, false, true)
    }
    /// Open an existing V2 slot after a committed hand-off.
    pub fn reopen(
        root: &Path,
        rules: &crate::linked_solo_v2::RulesV2,
        expected: ContentHash,
    ) -> Result<(Self, GameSession), String> {
        rules.check().map_err(|error| error.to_string())?;
        let slot = GameStorage::open_existing(root, &rules.forward.from)?.ok_or(MISSING)?;
        let storage = Self {
            shared: Storage {
                slot,
                rules: rules.forward.clone(),
            },
            rules: rules.clone(),
        };
        storage.shared.ensure_idle()?;
        if storage.hash() != Some(expected) {
            return Err(CONFLICT.into());
        }
        let session = storage.resident()?;
        Ok((storage, session))
    }
    #[must_use]
    pub const fn scope(&self) -> &crate::linked_solo::Scope {
        &self.rules.forward.scope
    }
    #[must_use]
    pub const fn return_door(&self) -> forge_core::EntityId {
        self.rules.return_door
    }
    #[must_use]
    pub fn required_quest(&self, area: AreaId) -> Option<forge_core::EntityId> {
        if area == self.rules.forward.scope.entry {
            self.rules.forward.required_quest
        } else {
            self.rules.return_required_quest
        }
    }
    pub fn arrival_facing_degrees(&self) -> Result<Option<f32>, String> {
        if !self.has_saved_checkpoint() {
            return Ok(None);
        }
        self.rules
            .arrival_facing_degrees(&self.shared.committed()?.bytes)
            .map_err(|error| error.to_string())
    }
    #[must_use]
    pub const fn has_saved_checkpoint(&self) -> bool {
        self.shared.has_saved_checkpoint()
    }
    pub fn metadata(&self) -> Result<Option<serde_json::Value>, String> {
        if !self.has_saved_checkpoint() {
            return Ok(None);
        }
        let current = self.shared.committed()?;
        let pair = self
            .rules
            .read(&current.bytes)
            .map_err(|error| error.to_string())?;
        let frame: serde_json::Value =
            serde_json::from_slice(&current.bytes).map_err(|error| error.to_string())?;
        let index = usize::from(pair.resident().document().area_id == self.scope().target);
        let active = &frame["zones"][index];
        Ok(Some(
            serde_json::json!({"schema": crate::linked_solo_v2::SCHEMA, "version": crate::linked_solo_v2::VERSION, "path": self.shared.slot.directory.join("authoring.json"), "sha256": current.hash, "resident": frame["resident"], "state_hash": active["state_hash"], "source_hash": active["source_hash"], "functional_hash": active["functional_hash"]}),
        ))
    }
    pub fn copy_committed_save(&self, output: &Path) -> Result<serde_json::Value, String> {
        self.resident()?;
        self.shared.slot.copy_committed_save(output)
    }
    pub fn resident(&self) -> Result<GameSession, String> {
        let current = self.shared.committed()?;
        Ok(self
            .rules
            .read(&current.bytes)
            .map_err(|error| error.to_string())?
            .resident()
            .clone())
    }
    pub fn request_resume(&mut self) -> Result<(), String> {
        self.request_pinned_resume(self.hash().ok_or(MISSING)?)
            .map(|_| ())
    }
    pub fn consume_resume_request(&mut self) -> Result<(), String> {
        if self.shared.slot.consumed_request {
            self.resident()?;
        }
        self.shared.slot.consume_resume_request()
    }
    fn live_checkpoint(&self, live: &GameSession, facing: Option<i32>) -> Result<Vec<u8>, String> {
        let prior = if self.shared.has_saved_checkpoint() {
            self.shared.committed()?.bytes
        } else {
            self.rules
                .checkpoint(live.clone())
                .map_err(|error| error.to_string())?
        };
        self.rules
            .checkpoint_live_with_facing(&prior, live.clone(), facing)
            .map_err(|error| error.to_string())
    }
    pub fn save(&mut self, live: &GameSession) -> Result<ContentHash, String> {
        self.save_with_facing(live, None)
    }
    pub fn save_with_facing(
        &mut self,
        live: &GameSession,
        facing: Option<i32>,
    ) -> Result<ContentHash, String> {
        self.shared.ensure_idle()?;
        let next = self.live_checkpoint(live, facing)?;
        if self.hash() != Some(bytes_sha256(&next)) {
            self.shared.slot.persist_checked(&next, |_| {})?;
        }
        self.hash().ok_or_else(|| MISSING.into())
    }
    /// Inspect the destination with its authored arrival without mutating the slot.
    pub fn arrival_candidate(&self, live: &GameSession) -> Result<GameSession, String> {
        // Launch inspects the other door before the first presented frame.
        // Only the opener of this exact request may do so while it is pending.
        // Consuming it here would lose a retry on scene construction failure.
        if self.shared.slot.consumed_request {
            self.shared.slot.check_owned_request()?;
            self.shared.ensure_no_pending_write()?;
        } else {
            self.shared.ensure_idle()?;
        }
        let bytes = self.live_checkpoint(live, None)?;
        self.rules
            .arrival_candidate(&bytes)
            .map_err(|error| error.to_string())
    }

    /// Preview against the frozen live state without writing a checkpoint.
    pub fn preview(
        &self,
        live: &GameSession,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<(), GameplayError>,
    ) -> Result<crate::linked_solo_v2::CrossV2, String> {
        self.preview_with_facing(live, None, admit)
    }
    pub fn preview_with_facing(
        &self,
        live: &GameSession,
        facing: Option<i32>,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<(), GameplayError>,
    ) -> Result<crate::linked_solo_v2::CrossV2, String> {
        self.shared.ensure_idle()?;
        let bytes = self.live_checkpoint(live, facing)?;
        let command = self
            .rules
            .prepare(&bytes)
            .map_err(|error| error.to_string())?;
        self.rules
            .plan(&bytes, &command, admit)
            .map_err(|error| error.to_string())?;
        Ok(command)
    }

    /// Commit the live snapshot and passage in a single CAS after re-admission.
    /// A refusal leaves the previously committed checkpoint untouched.
    pub fn commit_live(
        &mut self,
        live: &GameSession,
        command: &crate::linked_solo_v2::CrossV2,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<(), GameplayError>,
    ) -> Result<GameSession, String> {
        self.commit_live_with_facing(live, command, None, admit)
    }
    pub fn commit_live_with_facing(
        &mut self,
        live: &GameSession,
        command: &crate::linked_solo_v2::CrossV2,
        facing: Option<i32>,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<(), GameplayError>,
    ) -> Result<GameSession, String> {
        self.shared.ensure_idle()?;
        let current = self.live_checkpoint(live, facing)?;
        if self
            .rules
            .prepare(&current)
            .map_err(|error| error.to_string())?
            != *command
        {
            return Err("La partie a changé. Vérifiez le passage.".into());
        }
        match self
            .rules
            .plan(&current, command, admit)
            .map_err(|error| error.to_string())?
        {
            crate::linked_solo_v2::DecisionV2::Commit(bytes) => {
                self.shared.slot.persist_checked(&bytes, |_| {})?;
            }
            crate::linked_solo_v2::DecisionV2::Duplicate => {
                return Err("Le passage a déjà été exécuté.".into());
            }
        }
        self.resident()
    }
    /// Prove the stored revision and staging state did not change after a refusal.
    #[must_use]
    pub fn unchanged(&self, expected: Option<ContentHash>) -> bool {
        if self.hash() != expected || self.shared.ensure_idle().is_err() {
            return false;
        }
        match expected {
            Some(_) => self.shared.committed().is_ok(),
            None => self
                .shared
                .slot
                .store
                .load()
                .is_ok_and(|value| value.is_none()),
        }
    }

    pub fn prepare(
        &mut self,
        live: &GameSession,
    ) -> Result<crate::linked_solo_v2::CrossV2, String> {
        self.save(live)?;
        self.rules
            .prepare(&self.shared.committed()?.bytes)
            .map_err(|error| error.to_string())
    }
    pub fn commit(
        &mut self,
        command: &crate::linked_solo_v2::CrossV2,
        admit: impl FnOnce(&GameSession, &GameSession) -> Result<(), GameplayError>,
    ) -> Result<GameSession, String> {
        self.shared.ensure_idle()?;
        let current = self.shared.committed()?;
        if let crate::linked_solo_v2::DecisionV2::Commit(bytes) = self
            .rules
            .plan(&current.bytes, command, admit)
            .map_err(|error| error.to_string())?
        {
            self.shared.slot.persist_checked(&bytes, |_| {})?;
        }
        self.resident()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{LATEST_SAVE_VERSION, SOLO_SAVE_SCHEMA};

    #[test]
    fn slot_dispatch_recognizes_every_solo_writer_and_rejects_unknown_versions() {
        let header = |schema: &str, version: u32| {
            is_linked(
                &serde_json::to_vec(&serde_json::json!({ "schema": schema, "version": version }))
                    .unwrap(),
            )
        };
        for version in 1..=LATEST_SAVE_VERSION {
            assert_eq!(header(SOLO_SAVE_SCHEMA, version), Ok(false));
        }
        for version in [0, LATEST_SAVE_VERSION + 1, u32::MAX] {
            assert!(header(SOLO_SAVE_SCHEMA, version).is_err());
        }
        assert_eq!(header(SCHEMA, VERSION), Ok(true));
        assert_eq!(
            header(
                crate::linked_solo_v2::SCHEMA,
                crate::linked_solo_v2::VERSION
            ),
            Ok(true)
        );
        assert!(header("forge.cooperative-game-save", LATEST_SAVE_VERSION).is_err());
        assert!(is_linked(b"{}").is_err());
    }
}
