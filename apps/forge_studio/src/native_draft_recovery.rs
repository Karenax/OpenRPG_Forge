//! Draft storage uses only a native-resolved workspace and active project/area.
use forge_project::workspace::draft_recovery::{DraftIdentity, DraftJournal, DraftVersion};
use forge_studio_frontend::draft_recovery_protocol::{Reply, Request};
use std::path::{Path, PathBuf};

fn checked_directory(path: &Path, create: bool) -> Result<bool, String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => Ok(true),
        Ok(_) => Err("Le dossier de brouillons n'est pas un dossier local".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match std::fs::create_dir(path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                checked_directory(path, false)
            }
            Err(e) => Err(e.to_string()),
        },
        Err(e) => Err(e.to_string()),
    }
}

fn directory(
    root: &Path,
    identity: &DraftIdentity,
    create: bool,
) -> Result<Option<PathBuf>, String> {
    let parent = root.join(".forge-drafts-v1");
    forge_delivery::manifest::safe_chain(&parent)?;
    if !checked_directory(&parent, create)? {
        return Ok(None);
    }
    let bytes = serde_json::to_vec(identity).map_err(|e| e.to_string())?;
    let path = parent.join(forge_core::bytes_sha256(&bytes).to_string());
    forge_delivery::manifest::safe_chain(&path)?;
    if !checked_directory(&path, create)? {
        return Ok(None);
    }
    Ok(Some(path))
}

pub fn execute(request: Request) -> Result<Reply, String> {
    let identity = match &request {
        Request::Inspect { identity }
        | Request::ReviewPending { identity }
        | Request::ResolvePending { identity, .. } => identity,
        Request::Save { draft, .. } => &draft.identity,
    }
    .clone();
    super::with_authoring_host(|host| {
        let state = host.execute(forge_project::authoring::AuthoringRequest::Inspect)?;
        let document = state
            .document
            .as_ref()
            .ok_or("Ouvrez la carte de ce brouillon")?;
        if document.project_id != identity.project || document.area_id != identity.area {
            return Err("Ce brouillon appartient à un autre projet ou une autre carte".into());
        }
        if let Request::Save { draft, .. } = &request {
            let current = if let Some(head) = &state.zone_head {
                head.content_hash()?
            } else {
                document.content_hash().map_err(|e| e.to_string())?
            };
            if draft.base != current {
                return Err(
                    "La carte a changé ; examinez le brouillon avant de le remplacer".into(),
                );
            }
        }
        let root = forge_studio_frontend::launch_configuration::authoring_root()?
            .ok_or("Espace auteur indisponible")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let create = matches!(&request, Request::Save { .. });
        let Some(path) = directory(&root, &identity, create)? else {
            return match request {
                Request::Inspect { .. } => Ok(Reply::Inspected { version: None }),
                _ => Err("Aucun brouillon à examiner".into()),
            };
        };
        let journal = DraftJournal::open(&path)?;
        match request {
            Request::Inspect { identity } => Ok(Reply::Inspected {
                version: journal.inspect(&identity)?.map(|(hash, draft)| {
                    Box::new(DraftVersion {
                        hash,
                        draft: Some(draft),
                        error: None,
                    })
                }),
            }),
            Request::Save { expected, draft } => Ok(Reply::Saved {
                hash: journal.save(expected, &draft)?,
            }),
            Request::ReviewPending { identity } => Ok(Reply::Pending {
                review: Box::new(journal.review_pending(&identity)?),
            }),
            Request::ResolvePending {
                identity,
                saved,
                pending,
                promote,
            } => {
                journal.resolve_pending(&identity, saved, pending, promote)?;
                Ok(Reply::Resolved)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{AreaId, ProjectId};

    #[test]
    fn identity_paths_are_distinct_and_inspection_does_not_create_directories() {
        let root = std::env::temp_dir().join(format!("forge-draft-paths-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let mut identity = DraftIdentity {
            project: ProjectId::deterministic("a"),
            area: AreaId::deterministic("area"),
            form: "dialogue.reply".into(),
            object: "reply".into(),
        };
        assert!(directory(&root, &identity, false).unwrap().is_none());
        assert!(!root.join(".forge-drafts-v1").exists());
        let first = directory(&root, &identity, true).unwrap().unwrap();
        identity.project = ProjectId::deterministic("b");
        let second = directory(&root, &identity, true).unwrap().unwrap();
        assert_ne!(first, second);
        assert_eq!(directory(&root, &identity, false).unwrap(), Some(second));
        std::fs::remove_dir_all(root).unwrap();
    }
}
