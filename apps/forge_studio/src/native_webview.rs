//! Resolve an explicit native data directory before Tauri creates any webview.
use std::{ffi::OsString, path::PathBuf};
use tauri::utils::config::WindowConfig;

pub(super) const DATA_ROOT_ENV: &str = "FORGE_WEBVIEW_DATA_ROOT";

/// The delivery service deliberately removes WEBVIEW2_* overrides. Only a
/// numeric adapter selector is allowed for an isolated local test profile.
#[cfg(windows)]
pub(super) fn test_adapter() -> Result<Option<String>, String> {
    let Some(value) = std::env::var_os("FORGE_STUDIO_TEST_LUID") else {
        return Ok(None);
    };
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("Racine de test absente.")?
        .join(".build/tmp");
    let profile = data_directory()?.ok_or("Profil de test isolé requis.")?;
    let root = tmp.canonicalize().map_err(|e| e.to_string())?;
    let dir = profile.canonicalize().map_err(|e| e.to_string())?;
    if dir == root || !dir.starts_with(root) {
        return Err("Profil de test hors du dossier temporaire.".into());
    }
    adapter_argument(&value.to_string_lossy()).map(Some)
}

#[cfg(any(windows, test))]
fn adapter_argument(value: &str) -> Result<String, String> {
    let invalid = "Identifiant de carte graphique invalide.";
    let (hi, lo) = value.split_once(',').ok_or(invalid)?;
    let hi = hi.parse::<i32>().map_err(|_| invalid)?;
    let lo = lo.parse::<u32>().map_err(|_| invalid)?;
    if (hi, lo) == (0, 0) || value != format!("{hi},{lo}") {
        return Err(invalid.into());
    }
    Ok(format!("--use-adapter-luid={hi},{lo}"))
}

pub(super) fn data_directory() -> Result<Option<PathBuf>, String> {
    parse_directory(std::env::var_os(DATA_ROOT_ENV))
}

fn parse_directory(value: Option<OsString>) -> Result<Option<PathBuf>, String> {
    value
        .map(|value| {
            let path = PathBuf::from(value);
            if path.as_os_str().is_empty() || !path.is_absolute() {
                return Err(format!(
                    "{DATA_ROOT_ENV} doit être un chemin absolu non vide."
                ));
            }
            Ok(path)
        })
        .transpose()
}

/// Manual construction sets the typed absolute path before the manager's fallback.
pub(super) fn defer_windows(
    windows: &mut [WindowConfig],
    explicit_directory: bool,
) -> Vec<WindowConfig> {
    if !explicit_directory {
        return Vec::new();
    }
    windows
        .iter_mut()
        .filter_map(|window| {
            if !window.create {
                return None;
            }
            let configured = window.clone();
            window.create = false;
            Some(configured)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_is_numeric_and_cannot_inject_browser_options() {
        assert_eq!(
            adapter_argument("-1,23").unwrap(),
            "--use-adapter-luid=-1,23"
        );
        for value in ["0,0", "00,2", "0,4294967296", "0,1 --extra"] {
            assert!(adapter_argument(value).is_err());
        }
    }

    #[test]
    fn data_root_requires_an_explicit_absolute_path_and_creates_nothing() {
        assert_eq!(parse_directory(None).unwrap(), None);
        assert!(parse_directory(Some("".into())).is_err());
        assert!(parse_directory(Some("relative/webview".into())).is_err());
        let expected = std::env::temp_dir().join("webview-data-root-validation-only");
        let before = expected.exists();
        assert_eq!(
            parse_directory(Some(expected.clone().into_os_string())).unwrap(),
            Some(expected.clone())
        );
        assert_eq!(expected.exists(), before);
    }

    #[test]
    fn explicit_directory_defers_only_windows_that_would_be_created_automatically() {
        let mut windows = vec![
            WindowConfig {
                label: "main".into(),
                create: true,
                ..Default::default()
            },
            WindowConfig {
                label: "later".into(),
                create: false,
                ..Default::default()
            },
        ];
        let original = windows.clone();
        assert!(defer_windows(&mut windows, false).is_empty());
        assert_eq!(windows, original);
        let deferred = defer_windows(&mut windows, true);
        assert_eq!(deferred, vec![original[0].clone()]);
        assert!(windows.iter().all(|window| !window.create));
        assert!(defer_windows(&mut windows, true).is_empty());
    }
}
