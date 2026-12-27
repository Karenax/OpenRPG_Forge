//! Local desktop configuration, independent from the launching shell and working directory.
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    fs::File,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub const FILE_NAME: &str = "forge-studio.local.json";
pub const ASSET_EMBEDDING_TOKEN_ENV: &str = "FORGE_ASSET_EMBEDDINGS_TOKEN";
const MAX_BYTES: u64 = 65_536;
const GAME_ENV_NAMES: [&str; 3] = [
    "FORGE_NATIVE_GAME_EXECUTABLE",
    "FORGE_NATIVE_GAME_CONTENT_ROOT",
    "FORGE_NATIVE_GAME_SESSION_ROOT",
];
static CONFIGURATION: OnceLock<Result<Option<Configuration>, String>> = OnceLock::new();
static RECENT_AUTHORING_ROOT: OnceLock<Result<Option<PathBuf>, String>> = OnceLock::new();

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Configuration {
    schema_version: u32,
    authoring_root: Option<PathBuf>,
    asset_vault: Option<PathBuf>,
    asset_vault_previous_root: Option<PathBuf>,
    module_assets: Option<ModuleConfiguration>,
    game: Option<GameConfiguration>,
    assistant: Option<AssistantConfiguration>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantConfiguration {
    pub base_url: String,
    pub model: String,
    pub api_kind: forge_project::assistant::provider::ApiKind,
    pub enable_reasoning: bool,
    pub limits: forge_project::assistant::jobs::JobLimits,
    pub api_key_environment: Option<String>,
}

pub fn assistant() -> Result<AssistantConfiguration, String> {
    if let Ok(json) = std::env::var("FORGE_ASSISTANT_CONFIGURATION") {
        if json.len() > 16 * 1024 {
            return Err("Configuration native d'assistant trop volumineuse.".into());
        }
        return serde_json::from_str(&json)
            .map_err(|_| "Configuration native d'assistant invalide.".into());
    }
    let legacy = legacy_assistant()?;
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(directory) = assistant_profiles_directory()?
        && let (Some(profiles), _) =
            crate::assistant_profiles_native::read(&directory, legacy.clone())?
        && let Some(profile) = profiles
            .profiles
            .into_iter()
            .find(|profile| profile.name == profiles.active)
    {
        return Ok(profile.configuration);
    }
    legacy.ok_or_else(|| {
        "Configurer assistant dans forge-studio.local.json pour utiliser un fournisseur.".into()
    })
}

pub fn legacy_assistant() -> Result<Option<AssistantConfiguration>, String> {
    Ok(configuration()?.and_then(|configuration| configuration.assistant.clone()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn assistant_profiles_directory() -> Result<Option<PathBuf>, String> {
    let Some(root) = authoring_root()? else {
        return Ok(None);
    };
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    Ok(Some(root.join(".forge").join("assistant-profiles")))
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameConfiguration {
    pub executable: PathBuf,
    pub content_root: PathBuf,
    pub session_root: PathBuf,
}

pub fn game() -> Result<GameConfiguration, String> {
    let game = if let Some(game) = parse_game_override(
        std::env::var_os(GAME_ENV_NAMES[0]),
        std::env::var_os(GAME_ENV_NAMES[1]),
        std::env::var_os(GAME_ENV_NAMES[2]),
    )? {
        game
    } else {
        configuration()?
            .and_then(|c| c.game.clone())
            .ok_or("Le jeu séparé n’est pas configuré près du Studio.")?
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let author = authoring_root()?.ok_or("Configurer l’espace auteur avant de jouer.")?;
        validate_game_session_root(&author, &game.session_root)?;
    }
    Ok(game)
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_game_session_root(author: &Path, sessions: &Path) -> Result<(), String> {
    let author = author.canonicalize().map_err(|e| e.to_string())?;
    if !author.is_dir() {
        return Err("L’espace auteur doit être un dossier existant.".into());
    }
    let sessions = prospective_directory(sessions)?;
    // Session snapshots and logs live under sessions, and saves under sessions/saves.
    if path_contains(&author, &sessions) || path_contains(&sessions, &author) {
        return Err("Les dossiers de l’espace auteur et des sessions de jeu doivent être distincts et ne peuvent pas se contenir.".into());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn prospective_directory(path: &Path) -> Result<PathBuf, String> {
    forge_delivery::manifest::safe_chain(path)?;
    let mut existing = path;
    let mut suffix = Vec::new();
    loop {
        match std::fs::metadata(existing) {
            Ok(metadata) if metadata.is_dir() => break,
            Ok(_) => return Err("Le chemin des sessions doit désigner un dossier.".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                suffix.push(
                    existing
                        .file_name()
                        .ok_or("Racine de sessions invalide.")?
                        .to_owned(),
                );
                existing = existing.parent().ok_or("Racine de sessions invalide.")?;
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    let mut resolved = existing.canonicalize().map_err(|e| e.to_string())?;
    for part in suffix.into_iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

#[cfg(not(target_arch = "wasm32"))]
fn path_contains(parent: &Path, child: &Path) -> bool {
    let mut child = child.components();
    parent.components().all(|part| {
        child.next().is_some_and(|other| {
            #[cfg(windows)]
            {
                part.as_os_str().to_string_lossy().to_lowercase()
                    == other.as_os_str().to_string_lossy().to_lowercase()
            }
            #[cfg(not(windows))]
            {
                part == other
            }
        })
    })
}

fn parse_game_override(
    executable: Option<OsString>,
    content_root: Option<OsString>,
    session_root: Option<OsString>,
) -> Result<Option<GameConfiguration>, String> {
    if executable.is_none() && content_root.is_none() && session_root.is_none() {
        return Ok(None);
    }
    let (Some(executable), Some(content_root), Some(session_root)) =
        (executable, content_root, session_root)
    else {
        return Err(format!(
            "Configuration du jeu incomplète : fournir ensemble {}.",
            GAME_ENV_NAMES.join(", ")
        ));
    };
    let paths = [
        PathBuf::from(executable),
        PathBuf::from(content_root),
        PathBuf::from(session_root),
    ];
    for (name, path) in GAME_ENV_NAMES.iter().zip(&paths) {
        if path.as_os_str().is_empty() {
            return Err(format!("Configuration du jeu : {name} est vide."));
        }
        if !path.is_absolute() {
            return Err(format!(
                "Configuration du jeu : {name} doit être un chemin absolu."
            ));
        }
    }
    let [executable, content_root, session_root] = paths;
    Ok(Some(GameConfiguration {
        executable,
        content_root,
        session_root,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModuleConfiguration {
    root: PathBuf,
    catalog: String,
    catalog_sha256: String,
}

fn configuration() -> Result<Option<&'static Configuration>, String> {
    CONFIGURATION
        .get_or_init(|| {
            std::env::current_exe()
                .map_err(|e| format!("Chemin du Studio indisponible : {e}"))
                .and_then(|exe| read_configuration(&exe))
        })
        .as_ref()
        .map(Option::as_ref)
        .map_err(Clone::clone)
}

fn read_configuration(exe: &Path) -> Result<Option<Configuration>, String> {
    let directory = exe.parent().ok_or("Dossier du Studio indisponible")?;
    let path = directory.join(FILE_NAME);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Configuration {} illisible : {error}",
                path.display()
            ));
        }
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Lecture de {} impossible : {e}", path.display()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("Configuration {} trop volumineuse", path.display()));
    }
    parse_configuration(&bytes, directory)
        .map(Some)
        .map_err(|e| format!("Configuration {} invalide : {e}", path.display()))
}

fn resolve_path(path: PathBuf, directory: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("Un chemin de configuration est vide".into());
    }
    Ok(if path.is_absolute() {
        path
    } else {
        directory.join(path)
    })
}

fn parse_configuration(bytes: &[u8], directory: &Path) -> Result<Configuration, String> {
    let mut config: Configuration = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if config.schema_version != 1 {
        return Err("Version de configuration non prise en charge".into());
    }
    config.authoring_root = config
        .authoring_root
        .map(|p| resolve_path(p, directory))
        .transpose()?;
    config.asset_vault = config
        .asset_vault
        .map(|p| resolve_path(p, directory))
        .transpose()?;
    if let Some(game) = config.game.as_mut() {
        game.executable = resolve_path(std::mem::take(&mut game.executable), directory)?;
        game.content_root = resolve_path(std::mem::take(&mut game.content_root), directory)?;
        game.session_root = resolve_path(std::mem::take(&mut game.session_root), directory)?;
    }
    if let Some(module) = config.module_assets.as_mut() {
        module.root = resolve_path(std::mem::take(&mut module.root), directory)?;
        if module.catalog.is_empty() {
            return Err("Nom de catalogue vide".into());
        }
        forge_core::ContentHash::parse(&module.catalog_sha256).map_err(|e| e.to_string())?;
    }
    Ok(config)
}

/// Explicit environment values remain authoritative for installers and automation.
pub fn authoring_root() -> Result<Option<PathBuf>, String> {
    if let Some(root) = std::env::var_os("FORGE_AUTHORING_ROOT") {
        return Ok(Some(root.into()));
    }
    if let Some(root) = RECENT_AUTHORING_ROOT
        .get_or_init(crate::recent_projects_native::active_root)
        .as_ref()
        .map_err(Clone::clone)?
    {
        return Ok(Some(root.clone()));
    }
    Ok(configuration()?.and_then(|c| c.authoring_root.clone()))
}

pub struct AssetVaultConfiguration {
    pub root: PathBuf,
    pub previous_root: Option<PathBuf>,
}

fn select_asset_vault(
    override_root: Option<OsString>,
    configuration: Result<Option<&Configuration>, String>,
) -> Result<Option<AssetVaultConfiguration>, String> {
    if let Some(root) = override_root {
        // Keep an explicit installer/automation root authoritative. A bad
        // adjacent profile must not make that root unusable. Its migration
        // alias applies only when the override resolves to the configured Vault.
        let root: PathBuf = root.into();
        let previous_root = configuration.ok().flatten().and_then(|config| {
            config
                .asset_vault
                .as_deref()
                .filter(|configured_root| same_vault_root(&root, configured_root))
                .and_then(|_| config.asset_vault_previous_root.clone())
        });
        return Ok(Some(AssetVaultConfiguration {
            root,
            previous_root,
        }));
    }
    Ok(configuration?.and_then(|config| {
        config
            .asset_vault
            .clone()
            .map(|root| AssetVaultConfiguration {
                root,
                previous_root: config.asset_vault_previous_root.clone(),
            })
    }))
}

fn same_vault_root(left: &Path, right: &Path) -> bool {
    let (Ok(left), Ok(right)) = (left.canonicalize(), right.canonicalize()) else {
        return false;
    };
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

pub fn asset_vault() -> Result<Option<AssetVaultConfiguration>, String> {
    select_asset_vault(std::env::var_os("OPENRPG_ASSET_VAULT"), configuration())
}

pub type ModuleInputs = (Option<OsString>, Option<OsString>, Option<OsString>);

fn configured_module_inputs(configuration: Option<&Configuration>) -> Result<ModuleInputs, String> {
    let Some(module) = configuration.and_then(|config| config.module_assets.as_ref()) else {
        return Ok((None, None, None));
    };
    crate::module_asset_native::validate_catalog_filename(&module.catalog).map_err(|reason| {
        format!(
            "module_assets.catalog doit être un nom de fichier JSON simple, directement sous module_assets.root; les catalogues d’import gouvernés sont fournis via authoring_root ({reason})"
        )
    })?;
    Ok((
        Some(module.root.clone().into_os_string()),
        Some(module.catalog.clone().into()),
        Some(module.catalog_sha256.clone().into()),
    ))
}

fn has_module_override(inputs: &ModuleInputs) -> bool {
    inputs.0.is_some() || inputs.1.is_some() || inputs.2.is_some()
}

/// Never complete a partial environment override with values from another profile.
pub fn module_inputs() -> Result<ModuleInputs, String> {
    let inputs = (
        std::env::var_os("FORGE_MODULE_ASSET_ROOT"),
        std::env::var_os("FORGE_MODULE_ASSET_CATALOG"),
        std::env::var_os("FORGE_MODULE_ASSET_CATALOG_SHA256"),
    );
    if has_module_override(&inputs) {
        return Ok(inputs);
    }
    configured_module_inputs(configuration()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn game_sessions_must_remain_separate_from_authoring() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "forge-session-roots-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let author = root.join("author");
        std::fs::create_dir(&author).unwrap();
        let sessions = root.join("future-sessions");
        assert!(validate_game_session_root(&author, &sessions).is_ok());
        assert!(validate_game_session_root(&author, &author).is_err());
        assert!(validate_game_session_root(&author, &author.join("future")).is_err());
        assert!(validate_game_session_root(&author, &root).is_err());
        // A trial save would target the same module/area file as the author.
        let module = forge_core::ModuleId::deterministic("save-boundaries/module");
        let conflicting_author = sessions.join("saves").join(module.to_string());
        std::fs::create_dir_all(&conflicting_author).unwrap();
        assert!(validate_game_session_root(&conflicting_author, &sessions).is_err());
        assert!(
            !sessions
                .join("saves")
                .join(module.to_string())
                .join("authoring.json")
                .exists()
        );
        std::fs::remove_dir(&conflicting_author).unwrap();
        std::fs::remove_dir(sessions.join("saves")).unwrap();
        std::fs::remove_dir(&sessions).unwrap();
        assert!(!sessions.exists());
        assert!(!author.join("future").exists());
        #[cfg(unix)]
        {
            let alias = root.join("alias");
            std::os::unix::fs::symlink(&author, &alias).unwrap();
            assert!(validate_game_session_root(&alias, &sessions).is_ok());
            assert!(validate_game_session_root(&alias, &author).is_err());
            assert!(validate_game_session_root(&alias, &author.join("future")).is_err());
            assert!(validate_game_session_root(&author, &alias.join("future")).is_err());
            std::fs::remove_file(alias).unwrap();
        }
        std::fs::remove_dir(author).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    fn absolute_game_paths() -> [PathBuf; 3] {
        let root = std::env::temp_dir().join("Forge installé · 世界");
        [
            root.join("bin/jeu séparé.exe"),
            root.join("contenu référencé"),
            root.join("sessions utilisateur"),
        ]
    }

    #[test]
    fn absent_game_override_leaves_the_profile_available() {
        assert!(parse_game_override(None, None, None).unwrap().is_none());
    }

    #[test]
    fn complete_game_override_preserves_all_absolute_unicode_paths() {
        let [executable, content_root, session_root] = absolute_game_paths();
        let game = parse_game_override(
            Some(executable.clone().into_os_string()),
            Some(content_root.clone().into_os_string()),
            Some(session_root.clone().into_os_string()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(game.executable, executable);
        assert_eq!(game.content_root, content_root);
        assert_eq!(game.session_root, session_root);
    }

    #[test]
    fn partial_game_overrides_cannot_be_completed_from_a_profile() {
        let paths = absolute_game_paths();
        for mask in 1_u8..7 {
            let [executable, content_root, session_root] = std::array::from_fn(|index| {
                (mask & (1 << index) != 0).then(|| paths[index].clone().into_os_string())
            });
            assert!(parse_game_override(executable, content_root, session_root).is_err());
        }
    }

    #[test]
    fn empty_or_relative_game_override_paths_are_rejected_by_name() {
        for (index, name) in GAME_ENV_NAMES.into_iter().enumerate() {
            for invalid in [OsString::new(), OsString::from("relative/game")] {
                let mut inputs = absolute_game_paths().map(|path| Some(path.into_os_string()));
                inputs[index] = Some(invalid);
                let [executable, content_root, session_root] = inputs;
                assert!(matches!(
                    parse_game_override(executable, content_root, session_root),
                    Err(error) if error.contains(name)
                ));
            }
        }
    }

    #[test]
    fn paths_are_relative_to_the_executable_not_the_shell() {
        let directory = std::env::temp_dir().join("forge-desktop-root");
        let config = parse_configuration(
            br#"{"schema_version":1,"authoring_root":"workspace","asset_vault":"vault"}"#,
            &directory,
        )
        .unwrap();
        assert_eq!(config.authoring_root, Some(directory.join("workspace")));
        assert_eq!(config.asset_vault, Some(directory.join("vault")));
    }

    #[test]
    fn explicit_asset_vault_override_keeps_priority_and_matching_migration_root() {
        let configured_root = std::env::current_dir().unwrap();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "asset_vault": configured_root.to_string_lossy(),
            "asset_vault_previous_root": r"F:\OpenRPG_AssetVault",
        }))
        .unwrap();
        let config = parse_configuration(&bytes, &configured_root).unwrap();
        let override_root = configured_root.join(".");
        let selected = select_asset_vault(
            Some(override_root.clone().into_os_string()),
            Ok(Some(&config)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(selected.root, override_root);
        assert_eq!(
            selected.previous_root,
            Some(PathBuf::from(r"F:\OpenRPG_AssetVault"))
        );
    }

    #[test]
    fn explicit_asset_vault_override_does_not_rebase_a_different_vault() {
        let configured_root = std::env::current_dir().unwrap();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "asset_vault": configured_root.to_string_lossy(),
            "asset_vault_previous_root": r"F:\OpenRPG_AssetVault",
        }))
        .unwrap();
        let config = parse_configuration(&bytes, &configured_root).unwrap();
        let override_root = std::env::temp_dir();
        assert!(!same_vault_root(&override_root, &configured_root));

        let selected = select_asset_vault(
            Some(override_root.clone().into_os_string()),
            Ok(Some(&config)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(selected.root, override_root);
        assert_eq!(selected.previous_root, None);
    }

    #[test]
    fn explicit_asset_vault_override_survives_an_unreadable_profile() {
        let override_root = PathBuf::from(r"G:\Override Vault");
        let selected = select_asset_vault(
            Some(override_root.clone().into_os_string()),
            Err("profile invalide".into()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(selected.root, override_root);
        assert_eq!(selected.previous_root, None);
    }

    #[test]
    fn profile_asset_vault_keeps_migration_root_without_override() {
        let directory = std::env::temp_dir().join("forge-vault-profile");
        let config = parse_configuration(
            br#"{"schema_version":1,"asset_vault":"vault","asset_vault_previous_root":"F:\\OpenRPG_AssetVault"}"#,
            &directory,
        )
        .unwrap();
        let selected = select_asset_vault(None, Ok(Some(&config)))
            .unwrap()
            .unwrap();
        assert_eq!(selected.root, directory.join("vault"));
        assert_eq!(
            selected.previous_root,
            Some(PathBuf::from(r"F:\OpenRPG_AssetVault"))
        );
    }

    #[test]
    fn nested_module_catalog_paths_fail_lazily_without_disabling_workspace_or_vault() {
        let directory = std::env::temp_dir().join("forge-module-catalog-profile");
        for catalog in [
            "catalogs/71d7932e1295700900299edad0ff9491a6e9a7e616c26969a930e3225693108b.json",
            "catalogs\\71d7932e1295700900299edad0ff9491a6e9a7e616c26969a930e3225693108b.json",
        ] {
            let bytes = serde_json::to_vec(&serde_json::json!({
                "schema_version": 1,
                "authoring_root": "workspace",
                "asset_vault": "vault",
                "module_assets": {
                    "root": "workspace/asset-imports",
                    "catalog": catalog,
                    "catalog_sha256": "0".repeat(64),
                },
            }))
            .unwrap();
            let config = parse_configuration(&bytes, &directory)
                .expect("an invalid optional module catalog must not reject the workspace profile");
            assert_eq!(config.authoring_root, Some(directory.join("workspace")));
            assert_eq!(config.asset_vault, Some(directory.join("vault")));

            let error = configured_module_inputs(Some(&config)).unwrap_err();
            assert!(error.contains("module_assets.catalog"));
            assert!(error.contains("directement sous module_assets.root"));
            assert!(error.contains("catalogues d’import gouvernés"));
        }
    }

    #[test]
    fn valid_flat_module_catalog_profile_keeps_its_configured_inputs() {
        let directory = std::env::temp_dir().join("forge-valid-module-catalog-profile");
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "authoring_root": "workspace",
            "asset_vault": "vault",
            "module_assets": {
                "root": "workspace/module-assets",
                "catalog": "static-assets.json",
                "catalog_sha256": "0".repeat(64),
            },
        }))
        .unwrap();
        let config = parse_configuration(&bytes, &directory).unwrap();
        let (root, catalog, pin) = configured_module_inputs(Some(&config)).unwrap();
        assert_eq!(
            root,
            Some(directory.join("workspace/module-assets").into_os_string())
        );
        assert_eq!(catalog, Some("static-assets.json".into()));
        assert_eq!(pin, Some("0".repeat(64).into()));
    }

    #[test]
    fn invalid_profiles_never_silently_become_an_empty_workspace() {
        let directory = std::env::temp_dir();
        for bytes in [
            br#"{"schema_version":2}"#.as_slice(),
            br#"{"schema_version":1,"authoring_root":""}"#.as_slice(),
            br#"{"schema_version":1,"unknown_root":"x"}"#.as_slice(),
            br#"{"schema_version":1,"module_assets":{"root":"x","catalog":"x"}}"#.as_slice(),
            br#"{"schema_version":1,"module_assets":{"root":"x","catalog":"x","catalog_sha256":"invalid"}}"#.as_slice(),
        ] {
            assert!(parse_configuration(bytes, &directory).is_err());
        }
    }

    #[test]
    fn a_partial_module_override_stays_partial_and_cannot_mix_profiles() {
        assert!(has_module_override(&(
            Some("other-root".into()),
            None,
            None
        )));
        assert!(has_module_override(&(
            None,
            Some("other-catalog".into()),
            None
        )));
        assert!(!has_module_override(&(None, None, None)));
    }

    #[test]
    fn native_game_paths_are_local_and_require_a_complete_profile() {
        let directory = std::env::temp_dir().join("forge-game-config");
        let profile = parse_configuration(br#"{"schema_version":1,"game":{"executable":"game.exe","content_root":"content","session_root":"sessions"}}"#, &directory).unwrap();
        let game = profile.game.unwrap();
        assert_eq!(game.executable, directory.join("game.exe"));
        assert_eq!(game.content_root, directory.join("content"));
        assert_eq!(game.session_root, directory.join("sessions"));
        assert!(
            parse_configuration(
                br#"{"schema_version":1,"game":{"executable":"game.exe"}}"#,
                &directory
            )
            .is_err()
        );
    }

    #[test]
    fn absent_profile_preserves_environment_only_installations() {
        let directory =
            std::env::temp_dir().join(format!("forge-no-profile-{}", std::process::id()));
        assert!(
            read_configuration(&directory.join("forge-studio.exe"))
                .unwrap()
                .is_none()
        );
    }
}
