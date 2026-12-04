//! Launch only a package produced by the native exporter, with its exact reviewed pins.
use super::{
    Command, ContentHash, File, GAME, OpenOptions, ReportPins, RunningGame, Stdio, SystemTime,
    UNIX_EPOCH, bytes_sha256, fs, poll_game, write_new,
};
use std::{ffi::OsString, path::Path};

fn open_export(path: &Path, expected: ContentHash) -> Result<File, String> {
    forge_delivery::manifest::safe_chain(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Retain read-only sharing until the child exits: no replacement or write.
        options.share_mode(1);
    }
    let file = options.open(path).map_err(|e| e.to_string())?;
    if forge_delivery::file_hash(path)? != expected.to_string() {
        return Err("Le fichier exporté a changé ; refaire l’export.".into());
    }
    Ok(file)
}

pub(super) fn launch(expected: ContentHash, package: ContentHash) -> Result<u32, String> {
    let mut current = GAME.lock().map_err(|_| "État du jeu indisponible")?;
    let previous = poll_game(&mut current);
    if current.running.is_some() {
        previous?;
        return Err("Le jeu est déjà ouvert dans une autre fenêtre.".into());
    }
    current.last_diagnostics = None;
    let receipt = crate::native_module_export::receipt(expected, package)?;
    // Refuse a changed authoring head even when the package itself is still intact.
    crate::with_authoring_host(|host| {
        if host.module_content_revision(expected)? != receipt.module_hash {
            return Err("Le module a changé ; refaire l’export.".into());
        }
        Ok(())
    })?;
    let config = forge_studio_frontend::launch_configuration::game()?;
    if !config.executable.is_file() {
        return Err(format!("Jeu introuvable : {}", config.executable.display()));
    }
    let input = open_export(&receipt.package_path, package)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    forge_delivery::manifest::safe_chain(&config.session_root)?;
    fs::create_dir_all(&config.session_root).map_err(|e| e.to_string())?;
    let session = config
        .session_root
        .join(format!("module-game-{stamp}-{}", std::process::id()));
    fs::create_dir(&session).map_err(|e| e.to_string())?;
    let session = session.canonicalize().map_err(|e| e.to_string())?;
    let loaded = forge_delivery::module_runtime::load(
        &receipt.package_path,
        receipt.area_id,
        Some(&session.join("cache")),
    )?;
    if loaded.zone.head().content_hash()? != expected
        || loaded.manifest.module_id != receipt.module_id
    {
        return Err("Le module exporté ne correspond plus à la carte examinée.".into());
    }
    let transport: ContentHash = receipt
        .transport_manifest_sha256
        .parse()
        .map_err(|_| "Empreinte du manifeste de transport invalide.")?;
    forge_delivery::module_runtime::verify_transport_revision(&loaded, transport)?;
    if forge_delivery::file_hash(&receipt.package_path)? != package.to_string() {
        return Err("Le package a changé pendant sa vérification ; refaire l’export.".into());
    }
    let archive_hash = bytes_sha256(&loaded.archive);
    let functional_hash = loaded
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .map(|document| document.functional_hash().map_err(|e| e.to_string()))
        .transpose()?;
    write_new(&session.join("zone.json"), &loaded.archive)?;
    let mut command = module_command(&config, &receipt, &session, expected, archive_hash)?;
    // Recheck immediately before spawn; no frontend-supplied path or arguments are accepted.
    let child = crate::with_authoring_host(|host| {
        if host.module_content_revision(expected)? != receipt.module_hash {
            return Err(
                "Le module a changé pendant la préparation du jeu ; refaire l’export.".into(),
            );
        }
        crate::native_module_export::receipt(expected, package)?;
        command
            .spawn()
            .map_err(|e| format!("Démarrage du module impossible : {e}"))
    })?;
    let id = child.id();
    current.running = Some(RunningGame {
        child,
        _input: Some(input),
        log: session.join("game.log"),
        pins: ReportPins {
            pid: id,
            source_hash: expected,
            archive_hash,
            functional_hash,
            session: session.clone(),
        },
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    if !poll_game(&mut current)? {
        return Err(format!(
            "Le jeu s’est fermé avant son ouverture. Journal : {}",
            session.join("game.log").display()
        ));
    }
    Ok(id)
}

fn module_command(
    config: &forge_studio_frontend::launch_configuration::GameConfiguration,
    receipt: &forge_delivery::module_builder::ExportedModule,
    session: &Path,
    expected: ContentHash,
    archive_hash: ContentHash,
) -> Result<Command, String> {
    let log = File::create(session.join("game.log")).map_err(|e| e.to_string())?;
    let mut command = Command::new(&config.executable);
    command.env_remove(forge_studio_frontend::launch_configuration::ASSET_EMBEDDING_TOKEN_ENV);
    clear_inherited_overrides(&mut command, std::env::vars_os().map(|(name, _)| name));
    command
        .current_dir(session)
        .arg("--module")
        .arg(&receipt.package_path)
        .arg("--zone")
        .arg(receipt.area_id.to_string())
        .arg("--cache")
        .arg(session.join("cache"))
        .arg("--save-root")
        .arg(config.session_root.join("saves"))
        .arg("--expected-head")
        .arg(expected.to_string())
        .arg("--expected-archive-sha256")
        .arg(archive_hash.to_string())
        .arg("--expected-package-manifest-sha256")
        .arg(&receipt.transport_manifest_sha256)
        .env("FORGE_GAME_REPORT_PATH", session.join("game-report.json"))
        .stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?))
        .stderr(Stdio::from(log));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    Ok(command)
}

fn clear_inherited_overrides(command: &mut Command, names: impl IntoIterator<Item = OsString>) {
    for name in names {
        let normalized = name.to_string_lossy().to_ascii_uppercase();
        if normalized.starts_with("FORGE_TIDEWATER_")
            || normalized.starts_with("FORGE_NATIVE_GAMEPLAY_")
            || normalized == "FORGE_GAME_OBSERVATIONS"
            || normalized == forge_delivery::installed_modules::GAME_DEFAULT_DISPLAY_MODE_ENV
        {
            command.env_remove(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_playtest_passes_exact_transport_pin() {
        let dir = std::env::temp_dir().join(format!("forge-playtest-pin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hash: ContentHash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            .parse()
            .unwrap();
        let config = forge_studio_frontend::launch_configuration::GameConfiguration {
            executable: dir.join("game.exe"),
            content_root: dir.clone(),
            session_root: dir.clone(),
        };
        let receipt = forge_delivery::module_builder::ExportedModule {
            module_hash: None,
            module_id: "7309ab30-12bf-58e4-a13a-03fba7274db0".parse().unwrap(),
            area_id: "1e8cf6cb-0f7c-593b-9714-f72be007e147".parse().unwrap(),
            head_hash: hash,
            package_path: dir.join("module.orpmod"),
            source_root: dir.clone(),
            package_sha256: hash,
            transport_manifest_sha256: hash.to_string(),
        };
        let command = module_command(&config, &receipt, &dir, hash, hash).unwrap();
        let args: Vec<_> = command
            .get_args()
            .map(|v| v.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--expected-package-manifest-sha256" && w[1] == hash.to_string())
        );
        drop(command);
        std::fs::remove_file(dir.join("game.log")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn inherited_display_override_is_removed_from_studio_playtest() {
        let mut command = Command::new("inert-test-executable");
        let name = forge_delivery::installed_modules::GAME_DEFAULT_DISPLAY_MODE_ENV;
        command.env(name, "fullscreen").env("PRESERVED_TEST", "yes");
        clear_inherited_overrides(&mut command, [OsString::from(name)]);
        let variables: Vec<_> = command.get_envs().collect();
        assert!(
            variables
                .iter()
                .any(|(key, value)| *key == name && value.is_none())
        );
        assert!(
            variables
                .iter()
                .any(|(key, value)| *key == "PRESERVED_TEST" && value.is_some())
        );
    }
}
