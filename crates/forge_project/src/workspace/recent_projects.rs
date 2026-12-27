//! Local index of project identities and their last verified workspace roots.
//! It does not open a project, move files, or change the active Studio session.
use super::file_session::{FileWorkspaceSession, recovery};
use forge_core::{ContentHash, ProjectId, document_store::DocumentStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MAX_RECENTS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecentProject {
    pub id: ProjectId,
    pub name: String,
    pub root: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecentProjects {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<ProjectId>,
    pub projects: Vec<RecentProject>,
}

#[derive(Clone, Debug)]
pub struct PathReview {
    pub root: PathBuf,
    pub archive_hash: ContentHash,
    pub projects: Vec<RecentProject>,
}

pub struct RecentRegistry {
    store: DocumentStore,
}

impl RecentRegistry {
    /// `directory` must already be authorized and created by the native caller.
    pub fn open(directory: &Path) -> Result<Self, String> {
        let meta = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err("Le registre des projets doit être un dossier local".into());
        }
        Ok(Self {
            store: DocumentStore::open(directory).map_err(|e| e.to_string())?,
        })
    }

    pub fn inspect(&self) -> Result<(Option<ContentHash>, RecentProjects), String> {
        if self.store.pending().map_err(|e| e.to_string())?.is_some() {
            return Err("L'enregistrement des projets récents a été interrompu ; les fichiers sont conservés".into());
        }
        let Some(stored) = self.store.load().map_err(|e| e.to_string())? else {
            return Ok((
                None,
                RecentProjects {
                    schema_version: 1,
                    active: None,
                    projects: Vec::new(),
                },
            ));
        };
        let data: RecentProjects = serde_json::from_slice(&stored.bytes)
            .map_err(|_| "Registre des projets récents illisible ; fichier conservé")?;
        if data.schema_version != 1 || data.projects.len() > MAX_RECENTS {
            return Err("Version ou taille du registre des projets invalide".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        if data.projects.iter().any(|entry| {
            !entry.root.is_absolute() || entry.name.is_empty() || !ids.insert(entry.id)
        }) {
            return Err("Identités du registre des projets invalides".into());
        }
        if data.active.is_some_and(|id| !ids.contains(&id)) {
            return Err("Le projet sélectionné est absent des récents".into());
        }
        Ok((Some(stored.hash), data))
    }

    /// Verify the actual workspace before updating the index. The checked path may
    /// point to a relocated copy; neither the workspace nor any draft is written.
    pub fn attach(
        &self,
        expected: Option<ContentHash>,
        root: &Path,
        id: ProjectId,
    ) -> Result<ContentHash, String> {
        let (current, mut data) = self.inspect()?;
        if current != expected {
            return Err("La liste des projets a changé ; relisez-la".into());
        }
        let (review, _workspace_lock) = review_and_hold(root)?;
        let entry = review
            .projects
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or("Ce dossier ne contient pas le projet demandé")?;
        Self::insert(&mut data, entry)?;
        self.write(expected, &data)
    }

    /// Confirm only the exact workspace archive that was reviewed, then recheck identity.
    pub fn attach_reviewed(
        &self,
        expected: Option<ContentHash>,
        root: &Path,
        id: ProjectId,
        expected_archive: ContentHash,
    ) -> Result<ContentHash, String> {
        let (current, mut data) = self.inspect()?;
        if current != expected {
            return Err("La liste des projets a changé ; relisez-la".into());
        }
        let (review, _workspace_lock) = review_and_hold(root)?;
        if review.archive_hash != expected_archive {
            return Err("Le dossier a changé ; examinez-le à nouveau".into());
        }
        let entry = review
            .projects
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or("Ce dossier ne contient pas le projet demandé")?;
        Self::insert(&mut data, entry)?;
        self.write(expected, &data)
    }

    /// Register the actual open, saved host head without acquiring its lock twice.
    pub fn remember_open(
        &self,
        expected: Option<ContentHash>,
        root: &Path,
        head: &super::WorkspaceHead,
        id: ProjectId,
    ) -> Result<ContentHash, String> {
        let (current, mut data) = self.inspect()?;
        if current != expected {
            return Err("La liste des projets a changé ; relisez-la".into());
        }
        let name = head
            .projects
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .ok_or("Le projet n'est pas ouvert")?;
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        verify_open_head(&root, head)?;
        Self::insert(&mut data, RecentProject { id, name, root })?;
        self.write(expected, &data)
    }

    /// Select only a freshly verified entry for the next process start.
    pub fn select(
        &self,
        expected: Option<ContentHash>,
        id: ProjectId,
        current: Option<(&Path, &super::WorkspaceHead)>,
    ) -> Result<ContentHash, String> {
        let (hash, mut data) = self.inspect()?;
        if hash != expected {
            return Err("La liste des projets a changé ; relisez-la".into());
        }
        let entry = data
            .projects
            .iter()
            .find(|entry| entry.id == id)
            .ok_or("Projet récent introuvable")?;
        let root = entry.root.canonicalize().map_err(|e| e.to_string())?;
        let _workspace_lock = if let Some((path, head)) =
            current.filter(|(path, head)| *path == root && head.projects.iter().any(|p| p.id == id))
        {
            verify_open_head(path, head)?;
            None
        } else {
            let (review, guard) = review_and_hold(&root)?;
            if !review.projects.iter().any(|entry| entry.id == id) {
                return Err("Ce dossier ne contient pas le projet demandé".into());
            }
            Some(guard)
        };
        data.active = Some(id);
        self.write(expected, &data)
    }

    fn insert(data: &mut RecentProjects, entry: RecentProject) -> Result<(), String> {
        if let Some(position) = data.projects.iter().position(|p| p.id == entry.id) {
            data.projects.remove(position);
        } else if data.projects.len() >= MAX_RECENTS {
            return Err(
                "La liste des projets récents est pleine ; aucun projet n'a été retiré".into(),
            );
        }
        data.projects.insert(0, entry);
        Ok(())
    }

    fn write(
        &self,
        expected: Option<ContentHash>,
        data: &RecentProjects,
    ) -> Result<ContentHash, String> {
        let bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
        self.store.save(expected, &bytes).map_err(|e| e.to_string())
    }
}

fn verify_open_head(root: &Path, head: &super::WorkspaceHead) -> Result<(), String> {
    use std::io::Read;
    let authority = root.join("workspace-v1");
    let meta = std::fs::symlink_metadata(&authority).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("Dossier du projet invalide".into());
    }
    match std::fs::symlink_metadata(authority.join("authoring.pending")) {
        Ok(_) => return Err("Une sauvegarde interrompue doit être examinée".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let path = authority.join("authoring.json");
    let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err("Fichier projet invalide".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take((super::MAX_WORKSPACE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let saved =
        super::session::WorkspaceSession::from_archive_bytes(&bytes).map_err(|e| e.to_string())?;
    if saved.head() != head {
        return Err("Le projet enregistré a changé ; rouvrez-le".into());
    }
    Ok(())
}

/// Read project identities and the exact durable archive without modifying them.
pub fn review_path(root: &Path) -> Result<PathReview, String> {
    review_and_hold(root).map(|(review, _lock)| review)
}

enum SourceLock {
    Live { _session: Box<FileWorkspaceSession> },
    Pending { _store: DocumentStore },
}

fn review_and_hold(root: &Path) -> Result<(PathReview, SourceLock), String> {
    use std::io::Read;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let (head, archive_hash, pending, guard) = match FileWorkspaceSession::open(&root) {
        Ok(session) => {
            let path = root.join("workspace-v1").join("authoring.json");
            let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !meta.is_file() || meta.file_type().is_symlink() {
                return Err("Fichier projet invalide".into());
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|e| e.to_string())?
                .take((super::MAX_WORKSPACE_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            let read = super::session::WorkspaceSession::from_archive_bytes(&bytes)
                .map_err(|e| e.to_string())?;
            if read.head() != session.session().head() {
                return Err("Le projet a changé ; examinez-le à nouveau".into());
            }
            (
                read.head().clone(),
                forge_core::bytes_sha256(&bytes),
                None,
                SourceLock::Live {
                    _session: Box::new(session),
                },
            )
        }
        Err(open_error) => {
            let (store, review) = recovery::inspect_locked(&root).map_err(|_| open_error)?;
            let saved = review
                .saved
                .ok_or("Aucune version enregistrée à examiner")?;
            (
                saved.head.ok_or("La version enregistrée est illisible")?,
                saved.archive_hash,
                review.pending.head,
                SourceLock::Pending { _store: store },
            )
        }
    };
    let projects = head
        .projects
        .into_iter()
        .filter(|project| {
            pending
                .as_ref()
                .is_none_or(|pending| pending.projects.iter().any(|other| other.id == project.id))
        })
        .map(|project| RecentProject {
            id: project.id,
            name: project.name,
            root: root.clone(),
        })
        .collect();
    let review = PathReview {
        root,
        archive_hash,
        projects,
    };
    Ok((review, guard))
}

/// Resolve by persistent identity, including an explicit interrupted-save review.
pub fn verify_project(root: &Path, id: ProjectId) -> Result<String, String> {
    let (review, _guard) = review_and_hold(root)?;
    review
        .projects
        .into_iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.name)
        .ok_or_else(|| "Ce dossier ne contient pas le projet demandé".into())
}
