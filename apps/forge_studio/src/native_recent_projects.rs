//! Recent-project operations; the selected root takes effect at next startup.
use forge_project::authoring::workspace::WorkspaceHostRequest;
use forge_studio_frontend::recent_projects_protocol::{Entry, Preview, Reply, Request};
use std::path::Path;

pub fn execute(request: Request) -> Result<Reply, String> {
    if let Request::InspectPath { path } = &request {
        return inspect_path(path);
    }
    let process_root = match &request {
        Request::RememberCurrent { .. } => {
            Some(forge_studio_frontend::launch_configuration::authoring_root()?)
        }
        // An unavailable previous selection must not prevent an explicit choice of another valid project.
        Request::OpenNext { .. } => {
            Some(forge_studio_frontend::launch_configuration::authoring_root().unwrap_or(None))
        }
        _ => None,
    };
    let create = !matches!(request, Request::List);
    let Some(registry) = forge_studio_frontend::recent_projects_native::open(create)? else {
        return Ok(Reply {
            revision: None,
            entries: Vec::new(),
            active: None,
            restart_required: false,
            preview: None,
        });
    };
    let mut restart_required = false;
    match request {
        Request::List => {}
        Request::InspectPath { .. } => return Err("Aperçu de dossier indisponible".into()),
        Request::AddPath {
            expected,
            id,
            path,
            archive_hash,
        } => {
            let path = Path::new(&path);
            forge_delivery::manifest::safe_chain(path)?;
            registry.attach_reviewed(expected, path, id, archive_hash)?;
        }
        Request::RememberCurrent { expected, id } => {
            remember_current(&registry, process_root.flatten(), expected, id)?;
        }
        Request::Relocate { expected, id, path } => {
            let (_, current) = registry.inspect()?;
            if !current.projects.iter().any(|entry| entry.id == id) {
                return Err("Projet récent introuvable".into());
            }
            let path = Path::new(&path);
            forge_delivery::manifest::safe_chain(path)?;
            registry.attach(expected, path, id)?;
            restart_required = current.active == Some(id);
        }
        Request::OpenNext { expected, id } => {
            if std::env::var_os("FORGE_AUTHORING_ROOT").is_some() {
                return Err("Le dossier est imposé par le lancement de Studio. Retirez cette configuration pour ouvrir un autre projet.".into());
            }
            // Initialize the process-wide root before changing the next-start selection.
            let root = process_root.flatten();
            let open_head = if root.is_some() {
                super::with_authoring_host(|host| {
                    host.execute_workspace(WorkspaceHostRequest::Inspect)
                })
                .ok()
                .and_then(|state| if state.dirty { None } else { state.head })
            } else {
                None
            };
            let canonical = root.as_deref().and_then(|path| path.canonicalize().ok());
            let (_, recent) = registry.inspect()?;
            let target = recent
                .projects
                .iter()
                .find(|entry| entry.id == id)
                .ok_or("Projet récent introuvable")?;
            forge_delivery::manifest::safe_chain(&target.root)?;
            registry.select(expected, id, canonical.as_deref().zip(open_head.as_ref()))?;
            restart_required = true;
        }
    }
    let (revision, data) = registry.inspect()?;
    let entries = data
        .projects
        .into_iter()
        .map(|entry| Entry {
            id: entry.id,
            name: entry.name,
            path: entry.root.to_string_lossy().into_owned(),
        })
        .collect();
    Ok(Reply {
        revision,
        entries,
        active: data.active,
        restart_required,
        preview: None,
    })
}

fn inspect_path(path: &str) -> Result<Reply, String> {
    let path = Path::new(path);
    forge_delivery::manifest::safe_chain(path)?;
    let reviewed = forge_project::workspace::recent_projects::review_path(path)?;
    let (revision, entries, active) =
        if let Some(registry) = forge_studio_frontend::recent_projects_native::open(false)? {
            let (revision, data) = registry.inspect()?;
            (
                revision,
                data.projects
                    .into_iter()
                    .map(|entry| Entry {
                        id: entry.id,
                        name: entry.name,
                        path: entry.root.to_string_lossy().into_owned(),
                    })
                    .collect(),
                data.active,
            )
        } else {
            (None, Vec::new(), None)
        };
    let preview = Preview {
        path: reviewed.root.to_string_lossy().into_owned(),
        archive_hash: reviewed.archive_hash,
        projects: reviewed
            .projects
            .into_iter()
            .map(|entry| Entry {
                id: entry.id,
                name: entry.name,
                path: entry.root.to_string_lossy().into_owned(),
            })
            .collect(),
    };
    Ok(Reply {
        revision,
        entries,
        active,
        restart_required: false,
        preview: Some(preview),
    })
}

fn remember_current(
    registry: &forge_project::workspace::recent_projects::RecentRegistry,
    root: Option<std::path::PathBuf>,
    expected: Option<forge_core::ContentHash>,
    id: forge_core::ProjectId,
) -> Result<(), String> {
    let root = root.ok_or("Aucun espace auteur ouvert")?;
    super::with_authoring_host(|host| {
        let state = host.execute_workspace(WorkspaceHostRequest::Inspect)?;
        if state.dirty {
            return Err("Enregistrez le projet avant de l’ajouter aux récents".into());
        }
        let head = state.head.ok_or("Aucun projet ouvert")?;
        registry.remember_open(expected, &root, &head, id)?;
        Ok(())
    })
}
