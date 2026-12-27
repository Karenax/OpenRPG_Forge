//! Native storage for one explicitly identified form draft.
//! This does not apply the draft to an authoring document.
#[cfg(not(target_arch = "wasm32"))]
use forge_core::document_store::{DocumentStore, StoredDocument};
use forge_core::{AreaId, ContentHash, ProjectId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
const MAX_DRAFT_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftIdentity {
    pub project: ProjectId,
    pub area: AreaId,
    pub form: String,
    pub object: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormDraft {
    pub schema_version: u32,
    pub identity: DraftIdentity,
    pub base: ContentHash,
    pub source: Value,
    pub baseline: Value,
    pub fields: Value,
}

#[cfg(not(target_arch = "wasm32"))]
impl FormDraft {
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1
            || self.identity.form.is_empty()
            || self.identity.form.len() > 128
            || self.identity.object.is_empty()
            || self.identity.object.len() > 512
        {
            return Err("Identité ou version du brouillon invalide".into());
        }
        Ok(())
    }
}

/// A separate, already authorized directory is required for each draft.
/// Its previous bytes are never replaced unless their hash was reviewed.
#[cfg(not(target_arch = "wasm32"))]
pub struct DraftJournal {
    store: DocumentStore,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftVersion {
    pub hash: ContentHash,
    pub draft: Option<FormDraft>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingDraftReview {
    pub saved: Option<DraftVersion>,
    pub pending: DraftVersion,
}

#[cfg(not(target_arch = "wasm32"))]
fn version(stored: &StoredDocument, identity: &DraftIdentity) -> DraftVersion {
    let parsed = (|| {
        if stored.bytes.len() > MAX_DRAFT_BYTES {
            return Err("Brouillon trop volumineux ; fichier conservé".to_owned());
        }
        let draft: FormDraft = serde_json::from_slice(&stored.bytes)
            .map_err(|_| "Brouillon illisible ; fichier conservé".to_owned())?;
        draft.validate()?;
        if &draft.identity != identity {
            return Err("Ce brouillon appartient à un autre projet ou formulaire".into());
        }
        Ok(draft)
    })();
    match parsed {
        Ok(draft) => DraftVersion {
            hash: stored.hash,
            draft: Some(draft),
            error: None,
        },
        Err(error) => DraftVersion {
            hash: stored.hash,
            draft: None,
            error: Some(error),
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl DraftJournal {
    pub fn open(directory: &Path) -> Result<Self, String> {
        let metadata = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("Le dossier de brouillon doit être un dossier local".into());
        }
        Ok(Self {
            store: DocumentStore::open(directory).map_err(|e| e.to_string())?,
        })
    }

    pub fn inspect(
        &self,
        identity: &DraftIdentity,
    ) -> Result<Option<(ContentHash, FormDraft)>, String> {
        if self.store.pending().map_err(|e| e.to_string())?.is_some() {
            return Err("Une écriture de brouillon a été interrompue ; conserver les deux fichiers pour examen".into());
        }
        let Some(stored) = self.store.load().map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let reviewed = version(&stored, identity);
        match reviewed.draft {
            Some(draft) => Ok(Some((reviewed.hash, draft))),
            None => Err(reviewed
                .error
                .unwrap_or_else(|| "Brouillon invalide".into())),
        }
    }

    pub fn review_pending(&self, identity: &DraftIdentity) -> Result<PendingDraftReview, String> {
        let saved = self
            .store
            .load()
            .map_err(|e| e.to_string())?
            .map(|v| version(&v, identity));
        let pending = self
            .store
            .pending()
            .map_err(|e| e.to_string())?
            .ok_or("Aucun brouillon interrompu à examiner")?;
        Ok(PendingDraftReview {
            saved,
            pending: version(&pending, identity),
        })
    }

    pub fn resolve_pending(
        &self,
        identity: &DraftIdentity,
        expected_saved: Option<ContentHash>,
        expected_pending: ContentHash,
        promote: bool,
    ) -> Result<(), String> {
        let review = self.review_pending(identity)?;
        if review.saved.as_ref().map(|v| v.hash) != expected_saved
            || review.pending.hash != expected_pending
        {
            return Err("Les versions du brouillon ont changé ; examinez-les à nouveau".into());
        }
        if promote && review.pending.draft.is_none() {
            return Err("Le brouillon interrompu ne peut pas être restauré".into());
        }
        if promote && review.saved.as_ref().is_some_and(|v| v.draft.is_none()) {
            return Err("La version conservée ne peut pas être reliée à cette identité".into());
        }
        self.store
            .recover(expected_saved, expected_pending, promote)
            .map_err(|e| e.to_string())
    }

    pub fn save(
        &self,
        expected: Option<ContentHash>,
        draft: &FormDraft,
    ) -> Result<ContentHash, String> {
        draft.validate()?;
        // A caller must first inspect the exact existing identity and hash.
        let current = self.inspect(&draft.identity)?;
        if current.as_ref().map(|(hash, _)| *hash) != expected {
            return Err("Le brouillon a changé ; examinez-le à nouveau".into());
        }
        let bytes = serde_json::to_vec(draft).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_DRAFT_BYTES {
            return Err("Brouillon trop volumineux ; aucune version remplacée".into());
        }
        self.store.save(expected, &bytes).map_err(|e| e.to_string())
    }
}
