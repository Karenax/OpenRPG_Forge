//! Engine-neutral workspace head (ADR-0016). No filesystem or implicit adoption.
use crate::module_package::{ModulePassage, passages};
use forge_core::{AreaId, ContentHash, ModuleId, ProjectId, Revision, canonical_json_sha256};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
mod atomic_publish;
#[cfg(not(target_arch = "wasm32"))]
pub use atomic_publish::publish as publish_no_replace;
pub mod creator;
#[cfg(not(target_arch = "wasm32"))]
mod creator_objects;
pub mod draft_recovery;
#[cfg(not(target_arch = "wasm32"))]
pub mod export;
#[cfg(not(target_arch = "wasm32"))]
pub mod file_session;
pub mod history;
pub mod launcher;
pub use creator::ModuleCreatorReview;
#[cfg(not(target_arch = "wasm32"))]
pub mod objects;
#[cfg(not(target_arch = "wasm32"))]
pub mod ownership;
#[cfg(not(target_arch = "wasm32"))]
pub mod recent_projects;
pub mod session;
#[cfg(not(target_arch = "wasm32"))]
pub mod source_blobs;

pub const MAX_WORKSPACE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROJECTS: usize = 64;
pub const MAX_MODULES: usize = 256;
pub const MAX_ZONES: usize = 4096;
pub const MAX_NAME_BYTES: usize = 256;
pub const MAX_MODULE_ORIGIN_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
const SCHEMA: &str = "forge.workspace";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceHead {
    pub schema: String,
    pub schema_version: u32,
    pub revision: Revision,
    pub projects: Vec<ProjectEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectEntry {
    pub id: ProjectId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<launcher::GameConfiguration>,
    pub modules: Vec<ModuleEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleEntry {
    pub id: ModuleId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ModuleOriginPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<ModuleCreatorReference>,
    pub zones: Vec<ZoneReference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passages: Vec<ModulePassage>,
}

/// Immutable shared definition, published with all materialized zone references.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleCreatorReference {
    pub sha256: ContentHash,
    pub bytes: u64,
}

impl ModuleCreatorReference {
    pub fn validate(&self) -> Result<(), WorkspaceError> {
        if self.bytes == 0 || self.bytes > forge_gameplay::MAX_MODULE_CREATOR_BYTES as u64 {
            return Err(WorkspaceError::Creator("definition byte budget"));
        }
        Ok(())
    }
}

/// Corresponding admitted package and receipt, resolved at fixed native paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModuleOriginPin {
    pub package_sha256: ContentHash,
    pub package_bytes: u64,
    pub receipt_sha256: ContentHash,
}

impl ModuleOriginPin {
    pub fn validate(&self) -> Result<(), WorkspaceError> {
        if self.package_bytes == 0 || self.package_bytes > MAX_MODULE_ORIGIN_PACKAGE_BYTES {
            return Err(WorkspaceError::Origin("package byte budget"));
        }
        Ok(())
    }
}

/// Hashes, never a user-controlled filesystem path. Storage verifies the archive
/// actually contains this area and belongs to its enclosing project before save.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneReference {
    pub area_id: AreaId,
    pub archive_hash: ContentHash,
    pub head_hash: ContentHash,
}

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("unsupported workspace schema or revision")]
    Schema,
    #[error("workspace limit exceeded: {0}")]
    Limit(&'static str),
    #[error("workspace names must be trimmed, nonempty and without control characters")]
    Name,
    #[error("duplicate workspace identity or sibling name")]
    Duplicate,
    #[error("project is absent from this workspace")]
    MissingProject,
    #[error("invalid module origin: {0}")]
    Origin(&'static str),
    #[error("invalid module creator: {0}")]
    Creator(&'static str),
    #[error("invalid game configuration: {0}")]
    Game(&'static str),
    #[error("invalid zone passage: {0}")]
    Passage(&'static str),
    #[error("invalid workspace JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("cannot hash workspace: {0}")]
    Hash(#[from] forge_core::CanonicalJsonError),
}

impl Default for WorkspaceHead {
    fn default() -> Self {
        Self {
            schema: SCHEMA.into(),
            schema_version: 1,
            revision: Revision::INITIAL,
            projects: Vec::new(),
        }
    }
}

impl WorkspaceHead {
    fn expected_schema_version(&self) -> u32 {
        if self
            .projects
            .iter()
            .flat_map(|project| &project.modules)
            .any(|module| !module.passages.is_empty())
        {
            return 4;
        }
        if self.projects.iter().any(|project| project.game.is_some()) {
            return 3;
        }
        let creator_configured = self
            .projects
            .iter()
            .flat_map(|project| &project.modules)
            .any(|module| module.creator.is_some());
        if creator_configured { 2 } else { 1 }
    }

    pub fn validate(&self) -> Result<(), WorkspaceError> {
        if self.schema != SCHEMA
            || self.schema_version != self.expected_schema_version()
            || self.revision.get() == 0
        {
            return Err(WorkspaceError::Schema);
        }
        if self.projects.len() > MAX_PROJECTS {
            return Err(WorkspaceError::Limit("projects"));
        }
        let mut projects = BTreeSet::new();
        let mut project_names = BTreeSet::new();
        let mut modules = BTreeSet::new();
        let mut areas = BTreeSet::new();
        for project in &self.projects {
            validate_name(&project.name)?;
            if !projects.insert(project.id) || !project_names.insert(&project.name) {
                return Err(WorkspaceError::Duplicate);
            }
            if let Some(game) = &project.game {
                game.validate(project)?;
            }
            let mut module_names = BTreeSet::new();
            for module in &project.modules {
                validate_name(&module.name)?;
                if let Some(creator) = module.creator {
                    creator.validate()?;
                }
                if let Some(origin) = module.origin {
                    origin.validate()?;
                }
                if !modules.insert(module.id) || !module_names.insert(&module.name) {
                    return Err(WorkspaceError::Duplicate);
                }
                if modules.len() > MAX_MODULES {
                    return Err(WorkspaceError::Limit("modules"));
                }
                for zone in &module.zones {
                    if !areas.insert(zone.area_id) {
                        return Err(WorkspaceError::Duplicate);
                    }
                    if areas.len() > MAX_ZONES {
                        return Err(WorkspaceError::Limit("zones"));
                    }
                }
                passages::validate(
                    &module.passages,
                    module.zones.iter().map(|zone| zone.area_id),
                )
                .map_err(WorkspaceError::Passage)?;
            }
        }
        Ok(())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorkspaceError> {
        if bytes.len() > MAX_WORKSPACE_BYTES {
            return Err(WorkspaceError::Limit("bytes"));
        }
        let head: Self = serde_json::from_slice(bytes)?;
        head.validate()?;
        Ok(head)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, WorkspaceError> {
        self.validate()?;
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > MAX_WORKSPACE_BYTES {
            return Err(WorkspaceError::Limit("bytes"));
        }
        Ok(bytes)
    }

    pub fn content_hash(&self) -> Result<ContentHash, WorkspaceError> {
        self.validate()?;
        Ok(canonical_json_sha256(self)?)
    }

    /// Pure proposal: callers must route acceptance through the command session.
    pub fn with_project(&self, id: ProjectId, name: String) -> Result<Self, WorkspaceError> {
        let mut proposed = self.clone();
        proposed.projects.push(ProjectEntry {
            id,
            name,
            game: None,
            modules: Vec::new(),
        });
        proposed.validate()?;
        Ok(proposed)
    }

    /// Pure reviewed replacement. The command session owns acceptance/history.
    pub fn with_game_configuration(
        &self,
        project_id: ProjectId,
        before: Option<&launcher::GameConfiguration>,
        after: Option<launcher::GameConfiguration>,
    ) -> Result<Self, WorkspaceError> {
        let mut proposed = self.clone();
        let project = proposed
            .projects
            .iter_mut()
            .find(|project| project.id == project_id)
            .ok_or(WorkspaceError::MissingProject)?;
        if project.game.as_ref() != before {
            return Err(WorkspaceError::Game("configuration changed since review"));
        }
        if project.game == after {
            return Err(WorkspaceError::Game("configuration has no change"));
        }
        project.game = after;
        proposed.schema_version = proposed.expected_schema_version();
        proposed.validate()?;
        Ok(proposed)
    }

    /// A delivery projection, never a mutable replacement for the project.
    pub fn derive_game_manifest(
        &self,
        project_id: ProjectId,
    ) -> Result<launcher::DerivedGameManifest, WorkspaceError> {
        self.validate()?;
        let project = self
            .projects
            .iter()
            .find(|project| project.id == project_id)
            .ok_or(WorkspaceError::MissingProject)?;
        let configuration = project
            .game
            .clone()
            .ok_or(WorkspaceError::Game("project has no game configuration"))?;
        for content in &configuration.contents {
            let module = project
                .modules
                .iter()
                .find(|module| module.id == content.module_id)
                .ok_or(WorkspaceError::Game("module is not part of the project"))?;
            // The current module exporter always serializes every zone. Never
            // derive a distributable that would include an unselected zone.
            if content.areas.len() != module.zones.len() {
                return Err(WorkspaceError::Game(
                    "partial module export is not supported yet",
                ));
            }
        }
        Ok(launcher::DerivedGameManifest {
            schema: "forge.game-launch-manifest".into(),
            version: 1,
            game_id: project.id,
            source_workspace_hash: self.content_hash()?,
            configuration,
            save_namespace: format!("games/{}/saves", project.id),
        })
    }

    pub fn with_module(
        &self,
        project_id: ProjectId,
        id: ModuleId,
        name: String,
    ) -> Result<Self, WorkspaceError> {
        self.with_module_entry(
            project_id,
            ModuleEntry {
                id,
                name,
                origin: None,
                creator: None,
                zones: Vec::new(),
                passages: Vec::new(),
            },
        )
    }

    fn with_module_entry(
        &self,
        project_id: ProjectId,
        module: ModuleEntry,
    ) -> Result<Self, WorkspaceError> {
        let mut proposed = self.clone();
        let project = proposed
            .projects
            .iter_mut()
            .find(|p| p.id == project_id)
            .ok_or(WorkspaceError::MissingProject)?;
        project.modules.push(module);
        proposed.schema_version = proposed.expected_schema_version();
        proposed.validate()?;
        Ok(proposed)
    }

    /// Pure all-area replacement. File adapters verify every immutable object first.
    pub fn with_module_creator(
        &self,
        project_id: ProjectId,
        module_id: ModuleId,
        before: Option<ModuleCreatorReference>,
        after: ModuleCreatorReference,
        before_zones: &[ZoneReference],
        after_zones: &[ZoneReference],
    ) -> Result<Self, WorkspaceError> {
        after.validate()?;
        let mut proposed = self.clone();
        let module = proposed
            .projects
            .iter_mut()
            .find(|project| project.id == project_id)
            .and_then(|project| {
                project
                    .modules
                    .iter_mut()
                    .find(|module| module.id == module_id)
            })
            .ok_or(WorkspaceError::MissingProject)?;
        if module.creator != before || module.zones != before_zones {
            return Err(WorkspaceError::Creator("module changed since review"));
        }
        if before_zones
            .iter()
            .map(|zone| zone.area_id)
            .ne(after_zones.iter().map(|zone| zone.area_id))
        {
            return Err(WorkspaceError::Creator(
                "configuration cannot add, remove or reorder zones",
            ));
        }
        if before == Some(after) && before_zones == after_zones {
            return Err(WorkspaceError::Creator("configuration has no change"));
        }
        module.creator = Some(after);
        module.zones = after_zones.to_vec();
        proposed.schema_version = proposed.expected_schema_version();
        proposed.validate()?;
        Ok(proposed)
    }

    pub fn with_imported_module(
        &self,
        project_id: ProjectId,
        id: ModuleId,
        name: String,
        origin: ModuleOriginPin,
    ) -> Result<Self, WorkspaceError> {
        self.with_module_entry(
            project_id,
            ModuleEntry {
                id,
                name,
                origin: Some(origin),
                creator: None,
                zones: Vec::new(),
                passages: Vec::new(),
            },
        )
    }

    /// Replace the reviewed links without changing any of the area revisions.
    fn with_passages(
        &self,
        project_id: ProjectId,
        module_id: ModuleId,
        passages: &[ModulePassage],
    ) -> Result<Self, WorkspaceError> {
        let mut proposed = self.clone();
        let module = proposed
            .projects
            .iter_mut()
            .find(|project| project.id == project_id)
            .and_then(|project| {
                project
                    .modules
                    .iter_mut()
                    .find(|module| module.id == module_id)
            })
            .ok_or(WorkspaceError::Passage("module is absent from the project"))?;
        if module.passages == passages {
            return Err(WorkspaceError::Passage("no change"));
        }
        module.passages = passages.to_vec();
        proposed.schema_version = proposed.expected_schema_version();
        proposed.validate()?;
        Ok(proposed)
    }

    fn with_module_package(
        &self,
        project_id: ProjectId,
        new_project_name: Option<&str>,
        module: &ModuleEntry,
    ) -> Result<Self, WorkspaceError> {
        if module.origin.is_none() || module.zones.is_empty() {
            return Err(WorkspaceError::Origin(
                "an imported package needs an origin and zones",
            ));
        }
        if let Some(name) = new_project_name {
            self.with_project(project_id, name.to_owned())?
                .with_module_entry(project_id, module.clone())
        } else {
            self.with_module_entry(project_id, module.clone())
        }
    }
}

fn validate_name(name: &str) -> Result<(), WorkspaceError> {
    if name.len() > MAX_NAME_BYTES {
        return Err(WorkspaceError::Limit("name bytes"));
    }
    if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        return Err(WorkspaceError::Name);
    }
    Ok(())
}
