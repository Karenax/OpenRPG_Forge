//! Native location and startup validation for the local recent-project registry.
use forge_project::workspace::recent_projects::{RecentRegistry, verify_project};
use std::path::PathBuf;

pub fn directory() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").ok_or("Dossier local utilisateur indisponible")?;
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local/share").into_os_string())
        })
        .ok_or("Dossier local utilisateur indisponible")?;
    let path = PathBuf::from(base).join("OpenRPG Forge").join("recent-v1");
    forge_delivery::manifest::safe_chain(&path)?;
    Ok(path)
}

pub fn open(create: bool) -> Result<Option<RecentRegistry>, String> {
    let path = directory()?;
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => return Err("Le registre des projets doit être un dossier local".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !create => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            forge_delivery::manifest::safe_chain(&path)?;
        }
        Err(error) => return Err(error.to_string()),
    }
    Ok(Some(RecentRegistry::open(&path)?))
}

/// Resolve the remembered project before any service opens the workspace.
pub fn active_root() -> Result<Option<PathBuf>, String> {
    let Some(registry) = open(false)? else {
        return Ok(None);
    };
    let (_, data) = registry.inspect()?;
    let Some(id) = data.active else {
        return Ok(None);
    };
    let entry = data
        .projects
        .iter()
        .find(|entry| entry.id == id)
        .ok_or("Projet récent introuvable")?;
    forge_delivery::manifest::safe_chain(&entry.root)?;
    let root = entry.root.canonicalize().map_err(|e| e.to_string())?;
    verify_project(&root, id)?;
    Ok(Some(root))
}
