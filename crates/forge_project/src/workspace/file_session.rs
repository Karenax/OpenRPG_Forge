//! Reserved workspace authority; source locks span adoption through head save.
use super::{
    WorkspaceHead,
    session::{WorkspaceReceipt, WorkspaceRequest, WorkspaceSession},
};
use super::{
    objects::{ReviewedZone, ZoneObjectStore},
    session::WorkspaceAction,
};
use crate::audit::AuditStamp;
use forge_core::{ContentHash, document_store::DocumentStore};
use std::{fs, path::Path};
mod adoption_review;
mod compaction;
mod creation;
mod creator;
mod creator_settings;
mod module_history;
pub use super::ModuleCreatorReview;
mod managed;
mod module_import;
pub use module_import::PreparedModuleImport;
pub mod recovery;

pub struct FileWorkspaceSession {
    store: DocumentStore,
    session: WorkspaceSession,
    saved_hash: Option<ContentHash>,
    saved_commands: Option<usize>,
    saved_head: Option<WorkspaceHead>,
    root: std::path::PathBuf,
    objects: ZoneObjectStore,
    adoption_locks: Vec<DocumentStore>,
    // Advisory labels only, keyed by accepted immutable archive hashes.
    zone_label_cache:
        std::collections::BTreeMap<ContentHash, crate::authoring::workspace::WorkspaceMapSummary>,
}

impl FileWorkspaceSession {
    pub(super) fn read_export_sources(
        &self,
        snapshot: &mut super::export::ModuleExportSnapshot,
    ) -> Result<(), String> {
        snapshot.capture_sources(&self.root.join("workspace-v1"))
    }

    /// Only an explicitly authorized workspace root is accepted by this adapter.
    /// Existing zone directories are never touched or implicitly adopted.
    pub fn create(root: &Path) -> Result<Self, String> {
        let directory = root.join("workspace-v1");
        fs::create_dir(&directory).map_err(|e| e.to_string())?;
        let store = DocumentStore::open(&directory).map_err(|e| e.to_string())?;
        Ok(Self {
            root: root.canonicalize().map_err(|e| e.to_string())?,
            objects: ZoneObjectStore::open(&directory)?,
            adoption_locks: Vec::new(),
            zone_label_cache: std::collections::BTreeMap::new(),
            store,
            session: WorkspaceSession::new(WorkspaceHead::default()).map_err(|e| e.to_string())?,
            saved_hash: None,
            saved_commands: None,
            saved_head: None,
        })
    }

    pub fn open(root: &Path) -> Result<Self, String> {
        let directory = root.join("workspace-v1");
        let metadata = fs::symlink_metadata(&directory).map_err(|e| e.to_string())?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("Workspace authority must be a directory, not a link".into());
        }
        let store = DocumentStore::open(&directory).map_err(|e| e.to_string())?;
        if store.pending().map_err(|e| e.to_string())?.is_some() {
            return Err("Workspace has an interrupted save; explicit recovery is required".into());
        }
        let saved = store
            .load()
            .map_err(|e| e.to_string())?
            .ok_or("Workspace has no saved head")?;
        let session =
            WorkspaceSession::from_archive_bytes(&saved.bytes).map_err(|e| e.to_string())?;
        let objects = ZoneObjectStore::open(&directory)?;
        verify_references(&session, &objects)?;
        let saved_commands = Some(session.audit().len());
        Ok(Self {
            root: root.canonicalize().map_err(|e| e.to_string())?,
            objects,
            adoption_locks: Vec::new(),
            zone_label_cache: std::collections::BTreeMap::new(),
            store,
            saved_head: Some(session.head().clone()),
            session,
            saved_hash: Some(saved.hash),
            saved_commands,
        })
    }

    pub(crate) fn open_if_present(root: &Path) -> Result<Option<Self>, String> {
        match fs::symlink_metadata(root.join("workspace-v1")) {
            Ok(_) => Self::open(root).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::metadata(root).map_err(|error| error.to_string())?;
                Ok(None)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    #[must_use]
    pub fn session(&self) -> &WorkspaceSession {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut WorkspaceSession {
        &mut self.session
    }

    pub(super) fn read_export_area(
        &self,
        project: forge_core::ProjectId,
        reference: &super::ZoneReference,
        budget: usize,
    ) -> Result<Vec<u8>, String> {
        self.objects.read_with_budget(project, reference, budget)
    }

    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.saved_commands != Some(self.session.audit().len())
    }

    /// Read the persisted authority again before deriving a delivery plan.
    /// A successful earlier save does not rule out external file changes.
    pub(super) fn require_saved_unchanged(&self) -> Result<(), String> {
        if self.is_dirty() {
            return Err("Save the workspace before exporting the game".into());
        }
        if self
            .store
            .pending()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            return Err("Resolve the interrupted workspace save before exporting the game".into());
        }
        let saved = self
            .store
            .load()
            .map_err(|error| error.to_string())?
            .ok_or("The saved workspace is missing")?;
        if Some(saved.hash) != self.saved_hash {
            return Err("The saved workspace changed outside the current session".into());
        }
        Ok(())
    }

    pub fn execute(&mut self, request: &WorkspaceRequest) -> Result<WorkspaceReceipt, String> {
        if matches!(request.action, WorkspaceAction::ImportModulePackage { .. }) {
            return Err("Module packages require the reviewed native import operation".into());
        }
        if matches!(
            request.action,
            WorkspaceAction::AttachZone { .. }
                | WorkspaceAction::UpdateZone { .. }
                | WorkspaceAction::ConfigureCreator { .. }
        ) {
            return Err(
                "Zone attachment requires explicit adoption of reviewed saved bytes".into(),
            );
        }
        self.validate_passage_request(request)?;
        self.session.execute(request).map_err(|e| e.to_string())
    }

    pub(crate) fn validate_passage_request(
        &self,
        request: &WorkspaceRequest,
    ) -> Result<(), String> {
        if let WorkspaceAction::ConfigurePassages {
            project_id,
            module_id,
            passages,
        } = &request.action
        {
            let preview = self.session.preview(request).map_err(|e| e.to_string())?;
            if !self
                .session
                .audit()
                .iter()
                .any(|entry| entry.request.command_id == request.command_id)
            {
                let module = preview
                    .after
                    .projects
                    .iter()
                    .find(|project| project.id == *project_id)
                    .and_then(|project| {
                        project
                            .modules
                            .iter()
                            .find(|module| module.id == *module_id)
                    })
                    .ok_or("Reviewed passage module is absent")?;
                for reference in module.zones.iter().filter(|zone| {
                    passages.iter().any(|passage| {
                        passage.source == zone.area_id || passage.destination == zone.area_id
                    })
                }) {
                    let bytes = self.read_export_area(
                        *project_id,
                        reference,
                        crate::zone_authoring::MAX_ZONE_HEAD_BYTES,
                    )?;
                    let area = crate::zone_authoring::session::ZoneEditSession::from_archive_bytes(
                        &bytes,
                    )?;
                    crate::module_package::passages::validate_area(
                        passages,
                        reference.area_id,
                        area.head().corrections.gameplay.as_deref(),
                    )?;
                }
            }
        }
        Ok(())
    }

    /// The request names exact reviewed hashes, not a free-form filesystem path.
    /// Source must be saved and closed. Its lock remains held until save or drop.
    pub fn adopt(&mut self, request: &WorkspaceRequest) -> Result<WorkspaceReceipt, String> {
        self.adopt_with_audit(request, AuditStamp::legacy())
    }

    pub fn adopt_with_audit(
        &mut self,
        request: &WorkspaceRequest,
        audit: AuditStamp,
    ) -> Result<WorkspaceReceipt, String> {
        let preview = self
            .session
            .preview_with_audit(request, audit.clone())
            .map_err(|e| e.to_string())?;
        let WorkspaceAction::AttachZone {
            project_id,
            reference,
            ..
        } = &request.action
        else {
            return Err("Adoption requires an AttachZone request".into());
        };
        if self
            .session
            .audit()
            .iter()
            .any(|r| r.request.command_id == request.command_id)
        {
            return Ok(preview);
        }
        let directory = self
            .root
            .join(reference.area_id.to_string())
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if directory.parent() != Some(self.root.as_path()) {
            return Err("Zone source leaves workspace root".into());
        }
        let source = DocumentStore::open(&directory).map_err(|e| e.to_string())?;
        super::ownership::require_unmanaged(&self.root, reference.area_id)?;
        if source.pending().map_err(|e| e.to_string())?.is_some() {
            return Err("Resolve interrupted zone save before adoption".into());
        }
        let saved = source
            .load()
            .map_err(|e| e.to_string())?
            .ok_or("Save zone before adoption")?;
        let reviewed = ReviewedZone::from_bytes(&saved.bytes, reference.archive_hash)?;
        if reviewed.project_id() != *project_id || reviewed.reference() != reference {
            return Err("Reviewed zone project/area/head differs from adoption request".into());
        }
        if !reviewed.required_source_blobs().is_empty() {
            let source_blobs = super::source_blobs::SourceBlobStore::open_existing(&directory)?;
            let destination =
                super::source_blobs::SourceBlobStore::open(&self.root.join("workspace-v1"))?;
            for (&hash, &length) in reviewed.required_source_blobs() {
                destination.publish(hash, &source_blobs.read(hash, length)?)?;
            }
        }
        self.objects.publish(&reviewed)?;
        let receipt = self
            .session
            .execute_with_audit(request, audit)
            .map_err(|e| e.to_string())?;
        self.adoption_locks.push(source);
        Ok(receipt)
    }

    pub fn save(&mut self) -> Result<(), String> {
        verify_references(&self.session, &self.objects)?;
        let bytes = self.session.archive_bytes().map_err(|e| e.to_string())?;
        self.saved_hash = Some(
            self.store
                .save(self.saved_hash, &bytes)
                .map_err(|e| e.to_string())?,
        );
        self.saved_commands = Some(self.session.audit().len());
        self.saved_head = Some(self.session.head().clone());
        self.adoption_locks.clear();
        Ok(())
    }
}

fn verify_references(session: &WorkspaceSession, objects: &ZoneObjectStore) -> Result<(), String> {
    creator::verify_creator_references(session, objects)?;
    let mut seen = std::collections::BTreeSet::new();
    let heads = std::iter::once(session.head())
        .chain(session.audit().iter().flat_map(|r| [&r.before, &r.after]));
    let mut total_bytes = 0;
    let mut pending = Vec::new();
    for head in heads {
        for project in &head.projects {
            for zone in project.modules.iter().flat_map(|m| &m.zones) {
                if seen.insert((project.id, zone.area_id, zone.archive_hash, zone.head_hash)) {
                    // Reserve physical sizes before concurrent replay. Each read is
                    // bounded by its reservation and rechecks bytes, identity and sources.
                    let size = objects.verification_size(zone)?;
                    if size > 256 * 1024 * 1024 - total_bytes {
                        return Err(
                            "Zone object exceeds remaining archive verification budget".into()
                        );
                    }
                    total_bytes += size;
                    pending.push((project.id, zone, size));
                }
            }
        }
    }
    if pending.is_empty() {
        return Ok(());
    }
    // Keep at most four domain replays resident, without a second persistence path.
    // Join every worker before releasing the workspace authority or returning an error.
    let workers = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(4)
        .min(pending.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = pending
            .chunks(pending.len().div_ceil(workers))
            .map(|chunk| {
                scope.spawn(move || {
                    for (project, zone, size) in chunk {
                        objects.read_with_budget(*project, zone, *size)?;
                    }
                    Ok::<(), String>(())
                })
            })
            .collect();
        let mut result = Ok(());
        for handle in handles {
            let worker = handle
                .join()
                .unwrap_or_else(|_| Err("Archive verification worker panicked".into()));
            if result.is_ok() {
                result = worker;
            }
        }
        result
    })
}
