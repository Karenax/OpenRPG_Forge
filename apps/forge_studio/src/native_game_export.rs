//! Native kit and module resolution for a game-package candidate.
use forge_core::{ContentHash, bytes_sha256};
use forge_delivery::game_builder::VerifiedGameKit;
use forge_studio_frontend::game_export_protocol::{GameExportRequest, GameExportResult};

fn load_kit() -> Result<(VerifiedGameKit, ContentHash), String> {
    load_kit_with_runtime().map(|(kit, hash, _)| (kit, hash))
}

fn load_kit_with_runtime() -> Result<(VerifiedGameKit, ContentHash, std::path::PathBuf), String> {
    let bytes =
        super::native_module_export::read_bundled("forge-game-export-v1.json", 8 * 1024 * 1024)?
            .ok_or("Les composants du jeu ne sont pas inclus dans cette version du Studio.")?;
    let executable = std::env::current_exe()
        .map_err(|error| format!("Chemin du Studio indisponible : {error}"))?;
    let root = executable
        .parent()
        .ok_or("Dossier du Studio indisponible")?
        .join("game-export-kit");
    let kit = VerifiedGameKit::read(&root, &bytes)
        .map_err(|error| format!("Composants du jeu indisponibles ou altérés : {error}"))?;
    let manifest: forge_delivery::game_builder::GameKitManifest =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let runtime = forge_delivery::manifest::confined(&root, &manifest.module_runtime)
        .map_err(|error| format!("Moteur livré introuvable : {error}"))?;
    Ok((kit, bytes_sha256(&bytes), runtime))
}

pub(super) fn preview_interface(request: &str) -> Result<Vec<u8>, String> {
    use forge_project::authoring::AuthoringRequest;
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = BUSY
        .try_lock()
        .map_err(|_| "Un aperçu est déjà en cours.")?;
    let (area_id, interface, screen, band): (
        forge_core::AreaId,
        forge_gameplay::GameInterface,
        u8,
        usize,
    ) = serde_json::from_str(request).map_err(|error| format!("Disposition invalide : {error}"))?;
    let motion =
        band == usize::from(u16::MAX) && matches!(screen, 2 | 3 | 5 | 6 | 16 | 17 | 19..=21);
    if !matches!(screen, 1..=14 | 16..=34) || (band >= 64 && !motion) {
        return Err("Cet écran ou cette série ne peut pas être rendu par le moteur.".into());
    }
    // Take a read-only snapshot and release the authoring lock before starting the renderer.
    let (gameplay, portrait_origin) = super::with_authoring_host(|host| {
        let head = host
            .execute(AuthoringRequest::Inspect)?
            .zone_head
            .ok_or("Ouvrez une carte avant de demander un aperçu.")?;
        if head.base.terrain.area_id != area_id {
            return Err("La carte ouverte a changé. Relancez l’aperçu.".into());
        }
        let doc = head
            .corrections
            .gameplay
            .ok_or("Cette carte n’a pas de contenu de jeu.")?;
        if doc.area_id != area_id {
            return Err("Les données du jeu ne correspondent pas à la carte ouverte.".into());
        }
        let bound = head
            .corrections
            .gameplay_visuals
            .as_deref()
            .unwrap_or_default()
            .iter()
            .any(|binding| binding.area_id == area_id && binding.entity_id == doc.player);
        let origin = if matches!(screen, 2 | 3 | 16 | 17 | 19..=21) && !bound {
            host.current_module_origin()
                .ok()
                .flatten()
                .filter(|(module, _)| *module == doc.module_id)
        } else {
            None
        };
        let gameplay = doc
            .with_game_interface(Some(interface))
            .map_err(|error| error.to_string())?;
        Ok((gameplay, origin))
    })?;
    let input = serde_json::to_vec(&(gameplay, screen, band)).map_err(|error| error.to_string())?;
    if input.len() > 64 * 1024 * 1024 {
        return Err("Cette carte dépasse la capacité de l’aperçu.".into());
    }
    let (_, _, runtime) = load_kit_with_runtime()?;
    let portrait = portrait_origin.and_then(|(module, pin)| preview_portrait(module, pin).ok());
    if motion && matches!(screen, 2 | 3 | 16 | 17 | 19..=21) && portrait.is_none() {
        return Err("Aucun modèle de personnage vérifié pour la rotation.".into());
    }
    render_preview(
        &runtime,
        motion,
        input,
        portrait.as_ref().map(|(root, _)| root.as_path()),
    )
}

// Only the module's admitted fallback is available to the isolated portrait renderer.
// Keep a read handle until the child exits, denying replacement on Windows.
fn preview_portrait(
    module: forge_core::ModuleId,
    pin: forge_project::workspace::ModuleOriginPin,
) -> Result<(std::path::PathBuf, std::fs::File), String> {
    use forge_delivery::manifest;
    use std::io::Read;
    const AVATAR: &str = "avatars/party-01.glb";
    let root = forge_studio_frontend::launch_configuration::authoring_root()?
        .ok_or("Espace auteur absent")?;
    let payloads = manifest::confined(&root, &format!("module-imports/{module}/payloads"))?;
    let path = manifest::confined(&payloads, AVATAR)?;
    manifest::no_links(&path)?;
    let package =
        forge_studio_frontend::module_workspace_bootstrap::read_export_origin(&root, module, pin)?;
    let origin = forge_delivery::orpmod::read_origin_documents(package.package_bytes)?;
    let mut assets = origin
        .module
        .assets
        .iter()
        .filter(|a| a.file_path == AVATAR);
    let asset = assets.next().ok_or("Portrait absent")?;
    let mut files = origin.module.files.iter().filter(|f| f.path == AVATAR);
    let entry = files.next().ok_or("Portrait absent de l’inventaire")?;
    if assets.next().is_some()
        || files.next().is_some()
        || entry.role != forge_project::module_package::ModuleFileRole::Asset
        || entry.sha256 != asset.sha256
    {
        return Err("Portrait non conforme à l’inventaire".into());
    }
    let length = usize::try_from(entry.bytes).map_err(|error| error.to_string())?;
    forge_assets::source_graph_glb::SourceGraphGlbReadBudget::LargeDesktop
        .validate_byte_length(length)?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        options.share_mode(FILE_SHARE_READ);
    }
    let file = options.open(&path).map_err(|error| error.to_string())?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.len() != entry.bytes {
        return Err("Taille du portrait inattendue".into());
    }
    let mut bytes = Vec::with_capacity(length);
    (&file)
        .take(entry.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() != length || bytes_sha256(&bytes) != entry.sha256 {
        return Err("Le portrait a changé depuis son import.".into());
    }
    forge_assets::ordinary_texture_roles::validate_bevy_ordinary_glb(&bytes)?;
    manifest::safe_chain(&path)?;
    Ok((payloads, file))
}

const PREVIEW_HEADER: &[u8] = b"FORGE-PREVIEW-1\n";
const PREVIEW_PIXELS: usize = 1920 * 1080 * 4;
const PREVIEW_METADATA: usize = 2 * 1024 * 1024;

fn render_preview(
    runtime: &std::path::Path,
    motion: bool,
    input: Vec<u8>,
    assets: Option<&std::path::Path>,
) -> Result<Vec<u8>, String> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let expected = if motion {
        3200 * 1350 * 4
    } else {
        PREVIEW_PIXELS
    };
    let mut command = Command::new(runtime);
    command.env_remove("FORGE_PREVIEW_ASSETS");
    if let Some(root) = assets {
        command.env("FORGE_PREVIEW_ASSETS", root);
    }
    command
        .current_dir(runtime.parent().ok_or("Dossier du moteur absent.")?)
        .arg("--preview-interface")
        .env("RUST_LOG", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Démarrage du moteur impossible : {error}"))?;
    let result = (|| {
        let mut stdin = child
            .stdin
            .take()
            .ok_or("Entrée de l’aperçu inaccessible.")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("Sortie de l’aperçu inaccessible.")?;
        // Bound both pipe directions by the same deadline, even when the child stops reading.
        let worker = std::thread::Builder::new()
            .name("forge-preview".into())
            .spawn(move || {
                stdin.write_all(&input)?;
                drop(stdin);
                let mut output = Vec::with_capacity(expected + 4096);
                let limit = PREVIEW_HEADER.len() + PREVIEW_METADATA + 1 + expected;
                stdout.take((limit + 1) as u64).read_to_end(&mut output)?;
                Ok::<_, std::io::Error>(output)
            })
            .map_err(|error| error.to_string())?;
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                if !status.success() {
                    return Err(format!("Le moteur n’a pas pu générer l’aperçu ({status})."));
                }
                if worker.is_finished() {
                    break;
                }
            }
            if started.elapsed() > Duration::from_secs(60) {
                return Err(
                    "Le moteur n’a pas répondu dans la minute. Relancez l’aperçu.".to_owned(),
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = worker
            .join()
            .map_err(|_| "Lecture de l’aperçu interrompue.")?
            .map_err(|error| format!("Aperçu incomplet : {error}"))?;
        decode_preview(output, expected)
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn decode_preview(mut bytes: Vec<u8>, expected: usize) -> Result<Vec<u8>, String> {
    let payload = bytes
        .strip_prefix(PREVIEW_HEADER)
        .ok_or("Le moteur ne prend pas en charge cet aperçu.")?;
    let split = payload
        .iter()
        .take(PREVIEW_METADATA + 1)
        .position(|byte| *byte == b'\n')
        .ok_or("Description de l’aperçu absente.")?;
    if payload.len() != split + 1 + expected {
        return Err("Dimensions de l’aperçu incorrectes.".into());
    }
    type Bounds = (String, f32, f32, f32, f32);
    let _: (String, Vec<Bounds>) = serde_json::from_slice(&payload[..split])
        .map_err(|error| format!("Éléments d’interface illisibles : {error}"))?;
    bytes.drain(..PREVIEW_HEADER.len());
    Ok(bytes)
}

#[cfg(test)]
#[test]
fn preview_requires_one_bounded_rgba_frame() {
    let header = br#"["GPU",[["title",100.0,90.0,45.0,30.0]]]"#;
    let mut packet = PREVIEW_HEADER.to_vec();
    packet.extend_from_slice(header);
    packet.push(b'\n');
    let start = packet.len();
    packet.resize(start + PREVIEW_PIXELS, 0);
    packet[start] = b'\n';
    assert!(
        decode_preview(packet.clone(), PREVIEW_PIXELS).as_deref()
            == Ok(&packet[PREVIEW_HEADER.len()..])
    );
    packet.push(0);
    assert!(decode_preview(packet.clone(), PREVIEW_PIXELS).is_err());
    packet.truncate(start + PREVIEW_PIXELS - 1);
    assert!(decode_preview(packet.clone(), PREVIEW_PIXELS).is_err());
    packet.push(0);
    packet[PREVIEW_HEADER.len()] = b'?';
    assert!(decode_preview(packet, PREVIEW_PIXELS).is_err());
}

pub(super) fn execute(
    request: &GameExportRequest,
    attempt: forge_studio_frontend::game_export_native::ExportAttempt,
) -> Result<GameExportResult, String> {
    request.validate()?;
    let root = forge_studio_frontend::launch_configuration::authoring_root()?
        .ok_or("Ouvrir un espace auteur avant l’export")?;
    super::with_authoring_host(|host| {
        attempt.publish(&root.join("exports"), |scratch, destination| {
            let candidate =
                forge_studio_frontend::game_export_native::export_game_with_presentation(
                    host,
                    scratch,
                    request,
                    load_kit,
                    |scratch, selection, snapshot, metadata| {
                        super::native_module_export::build_snapshot(
                            &root,
                            scratch,
                            snapshot,
                            selection.origin,
                            metadata,
                        )
                    },
                    |game| {
                        let pins: Vec<_> = forge_delivery::game_presentation::selections(game)
                            .into_iter()
                            .map(|pin| (pin.asset_id, pin.content_hash))
                            .collect();
                        if pins.is_empty() {
                            return Ok(None);
                        }
                        super::with_asset_imports(|store| {
                            let snapshot = store.export_module_snapshot(
                                &pins,
                                &[],
                                request.redistributable,
                            )?;
                            Ok(Some(
                                forge_delivery::game_presentation::PresentationBundle {
                                    catalog: snapshot.catalog,
                                    files: snapshot.files,
                                },
                            ))
                        })
                        .map_err(|error| format!("Visuels du jeu indisponibles : {error}"))
                    },
                )?;
            let published = destination.join(
                candidate
                    .directory
                    .file_name()
                    .ok_or("Nom d’export absent")?,
            );
            Ok((
                candidate.directory,
                GameExportResult {
                    directory: published
                        .to_str()
                        .ok_or("Chemin d’export non Unicode")?
                        .to_owned(),
                    application_sha256: candidate.application_sha256,
                    module_count: candidate.modules.len(),
                    workspace_sha256: candidate.workspace_sha256,
                    installation_verified: candidate.installation_verified,
                    distribution_qualified: candidate.distribution_qualified,
                },
            ))
        })
    })
}

#[cfg(test)]
mod gate7_headless_export {
    use forge_core::{CommandId, ContentHash, EntityId, ModuleId, ProjectId, bytes_sha256};
    use forge_delivery::{
        game_builder::{GameCandidate, VerifiedGameKit, inspect_candidate},
        manifest,
    };
    use forge_project::{
        VisualQualityTier,
        authoring::{
            creation::{NewTerrainSettings, prepare_module_terrain},
            host::AuthoringHost,
            workspace::WorkspaceHostRequest as HostRequest,
        },
        workspace::{
            file_session::FileWorkspaceSession,
            launcher::{
                DisplayMode, GAME_CONFIGURATION_VERSION, GameConfiguration, GameContent,
                GameLocation, PlayerDefaults,
            },
            session::{WorkspaceAction, WorkspaceRequest},
        },
    };
    use forge_studio_frontend::{
        game_export_native::export_game, game_export_protocol::GameExportRequest,
    };
    use std::{
        fs,
        io::Read,
        path::{Path, PathBuf},
    };

    struct Kit {
        root: PathBuf,
        receipt_pin: ContentHash,
        source_pin: ContentHash,
    }

    fn bounded_file(path: &Path) -> Result<Vec<u8>, String> {
        const LIMIT: u64 = 8 * 1024 * 1024;
        manifest::safe_chain(path)?;
        manifest::no_links(path)?;
        let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > LIMIT {
            return Err(format!("Invalid qualification input: {}", path.display()));
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|error| error.to_string())?
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() as u64 > LIMIT {
            return Err("Input exceeds its bound".into());
        }
        Ok(bytes)
    }

    impl Kit {
        // The external game_kit.read_assembled preflight is mandatory.
        fn load(&self) -> Result<(VerifiedGameKit, ContentHash), String> {
            let bytes = bounded_file(&self.root.join("game-kit-assembly-receipt.json"))?;
            if bytes_sha256(&bytes) != self.receipt_pin {
                return Err("Kit receipt changed".into());
            }
            let receipt: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let source = self.source_pin.to_string();
            if receipt["schema"].as_str() != Some("forge.delivery.private-game-kit-assembly.v1")
                || receipt["status"].as_str() != Some("PRIVATE_STAGED_ONLY")
                || receipt["platform"].as_str() != Some("windows-x64")
                || receipt["source_manifest_sha256"].as_str() != Some(source.as_str())
                || receipt["source_revision"].as_str() != Some(source.as_str())
                || receipt["runtime_verified"].as_bool() != Some(false)
                || receipt["installation_verified"].as_bool() != Some(false)
                || receipt["distribution_qualified"].as_bool() != Some(false)
            {
                return Err("Unexpected private Windows kit receipt".into());
            }
            let manifest_bytes = bounded_file(&self.root.join("forge-kit/game-export-v1.json"))?;
            let hash = bytes_sha256(&manifest_bytes);
            if receipt["kit_manifest_sha256"].as_str() != Some(hash.to_string().as_str()) {
                return Err("Kit manifest differs from its receipt".into());
            }
            Ok((
                VerifiedGameKit::read(&self.root.join("game-export-kit"), &manifest_bytes)?,
                hash,
            ))
        }
    }

    fn isolated_workspace() -> Result<PathBuf, String> {
        let supplied = PathBuf::from(
            std::env::var_os("FORGE_AUTHORING_ROOT")
                .ok_or("FORGE_AUTHORING_ROOT must name a fresh qualification directory")?,
        );
        if !supplied.is_absolute() {
            return Err("Qualification root must be absolute".into());
        }
        manifest::safe_chain(&supplied)?;
        let root = fs::canonicalize(&supplied).map_err(|e| e.to_string())?;
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .ok_or("Workspace unavailable")?;
        let parent = fs::canonicalize(workspace.join(".build/tmp")).map_err(|e| e.to_string())?;
        let name = root.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if root.parent() != Some(parent.as_path())
            || !name.starts_with("gate7-headless-game-export-")
            || fs::read_dir(&root)
                .map_err(|e| e.to_string())?
                .next()
                .is_some()
        {
            return Err("Use an empty named directory directly under .build/tmp".into());
        }
        Ok(root)
    }

    fn apply(workspace: &mut FileWorkspaceSession, key: &str, action: WorkspaceAction) {
        let head = workspace.session().head();
        let request = WorkspaceRequest {
            command_id: CommandId::deterministic(key),
            base_revision: head.revision,
            base_hash: head.content_hash().unwrap(),
            action,
        };
        workspace.execute(&request).unwrap();
    }

    fn make_workspace(root: &Path) -> (ProjectId, ModuleId, GameConfiguration, ContentHash) {
        let mut workspace = FileWorkspaceSession::create(root).unwrap();
        let project = ProjectId::deterministic("gate7-headless-real-kit-project");
        let module = ModuleId::deterministic("gate7-headless-real-kit-module");
        apply(
            &mut workspace,
            "gate7-headless-project",
            WorkspaceAction::CreateProject {
                id: project,
                name: "Jeu de qualification".into(),
            },
        );
        apply(
            &mut workspace,
            "gate7-headless-module",
            WorkspaceAction::CreateModule {
                project_id: project,
                id: module,
                name: "Module de qualification".into(),
            },
        );
        let terrain = prepare_module_terrain(
            project,
            module,
            "gate7-headless-area",
            "Carte de qualification",
            NewTerrainSettings::default(),
        )
        .unwrap();
        let area = terrain.area_id;
        let reviewed = workspace.review_new_zone(module, terrain.clone()).unwrap();
        workspace
            .create_new_zone(&reviewed.request, terrain)
            .unwrap();
        let player = EntityId::deterministic("gate7-headless-player");
        let gameplay = serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1, "module_id":module, "area_id":area, "player":player,
            "profile":{"id":"forge.gate3-minimal", "version":1, "interaction_range_m":3.0,
                "attack_range_m":2.0, "attack_damage":20, "attack_stamina_cost":5, "max_stamina":100,
                "max_action_receipts":512, "max_events_per_tick":128},
            "actors":[{"id":player,"name":"Player","role":"player","position":{"x":0.0,"y":0.0,"z":0.0},
                "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}],
            "objects":[],"items":[],"places":[],"dialogues":[],"quests":[]
        })).unwrap();
        let zone = workspace.read_zone(area).unwrap();
        let edit = zone
            .head()
            .prepare_gameplay(
                Some(gameplay),
                CommandId::deterministic("gate7-headless-gameplay"),
            )
            .unwrap();
        let (review, _) = workspace
            .preview_zone_edit(
                area,
                &edit,
                CommandId::deterministic("gate7-headless-attach"),
            )
            .unwrap();
        workspace.apply_zone_edit(&review.request, &edit).unwrap();
        let configuration = GameConfiguration {
            version: GAME_CONFIGURATION_VERSION,
            title: "Jeu de qualification".into(),
            summary: "Première révision de qualification".into(),
            max_cooperative_places: None,
            player_movement: None,
            icon: None,
            logo: None,
            background: None,
            contents: vec![GameContent {
                module_id: module,
                areas: vec![area],
            }],
            entry: GameLocation {
                module_id: module,
                area_id: area,
            },
            defaults: PlayerDefaults {
                quality: VisualQualityTier::High,
                display_mode: DisplayMode::Borderless,
                master_volume: 80,
                music_volume: 60,
                reduce_motion: false,
                subtitles: true,
            },
        };
        apply(
            &mut workspace,
            "gate7-headless-game",
            WorkspaceAction::ConfigureGame {
                project_id: project,
                before: None,
                after: Some(Box::new(configuration.clone())),
            },
        );
        workspace.save().unwrap();
        let hash = workspace.session().head().content_hash().unwrap();
        (project, module, configuration, hash)
    }

    fn export_revision(
        root: &Path,
        kit: &Kit,
        project: ProjectId,
        module: ModuleId,
        hash: ContentHash,
        version: &str,
    ) -> GameCandidate {
        let mut host = AuthoringHost::new(root)
            .unwrap()
            .with_zone_validator(crate::validate_studio_zone);
        host.execute_workspace(HostRequest::Open).unwrap();
        let request = GameExportRequest {
            schema_version: 1,
            project_id: project,
            expected_workspace_hash: hash,
            version: version.into(),
            publisher: "Qualification locale".into(),
            license_text: "Usage privé de qualification.".into(),
            redistributable: false,
            local_cooperative: false,
        };
        let candidate = export_game(&host, &root.join("exports"), &request, || kit.load(),
            |scratch, selection, snapshot, metadata| {
                if selection.module_id != module || selection.origin.is_some() {
                    return Err("Qualification expects only its new procedural module".into());
                }
                for source in &snapshot.zones {
                    let zone = forge_project::zone_authoring::session::ZoneEditSession::from_archive_bytes(&source.bytes)?;
                    let mut has_placements = false;
                    zone.visit_referenced_placements(|_| { has_placements = true; Ok(()) })?;
                    if has_placements
                        || zone.head().corrections.gameplay_visuals.as_deref().is_some_and(|v| !v.is_empty())
                        || !zone.required_source_blobs()?.is_empty()
                    { return Err("Qualification module must not reference external assets".into()); }
                }
                crate::native_module_export::build_snapshot(root, scratch, snapshot, selection.origin, metadata)
            }).unwrap();
        let inspected = inspect_candidate(
            &candidate.directory,
            &candidate.directory.join(candidate.installer_file),
        )
        .unwrap();
        assert_eq!(inspected.game_id, project);
        assert_eq!(candidate.workspace_sha256, hash);
        assert_eq!(candidate.modules.len(), 1);
        assert_eq!(candidate.modules[0].module_id, module);
        assert!(
            !candidate.runtime_verified
                && !candidate.installation_verified
                && !candidate.distribution_qualified
        );
        candidate
    }

    #[test]
    #[ignore = "requires a separately verified real game kit and an isolated empty workspace"]
    fn exports_two_saved_revisions_with_real_kit_without_a_window() {
        let root = isolated_workspace().unwrap();
        let assembly = PathBuf::from(
            std::env::var_os("FORGE_GATE7_GAME_KIT_ASSEMBLY")
                .expect("Set the kit assembly after the external preflight"),
        );
        assert!(assembly.is_absolute());
        manifest::safe_chain(&assembly).unwrap();
        let assembly = fs::canonicalize(assembly).unwrap();
        assert!(!assembly.starts_with(&root) && !root.starts_with(&assembly));
        let kit = Kit {
            root: assembly,
            receipt_pin: ContentHash::parse(
                &std::env::var("FORGE_GATE7_GAME_KIT_RECEIPT_SHA256").unwrap(),
            )
            .unwrap(),
            source_pin: ContentHash::parse(
                &std::env::var("FORGE_GATE7_GAME_KIT_SOURCE_SHA256").unwrap(),
            )
            .unwrap(),
        };
        // Reject a missing or modified kit before creating any workspace.
        kit.load().unwrap();
        let (project, module, original, first_hash) = make_workspace(&root);
        let first = export_revision(&root, &kit, project, module, first_hash, "1.0.0");
        let mut workspace = FileWorkspaceSession::open(&root).unwrap();
        let mut updated = original.clone();
        updated.summary = "Seconde révision auteur de qualification".into();
        apply(
            &mut workspace,
            "gate7-headless-update",
            WorkspaceAction::ConfigureGame {
                project_id: project,
                before: Some(Box::new(original)),
                after: Some(Box::new(updated)),
            },
        );
        workspace.save().unwrap();
        let second_hash = workspace.session().head().content_hash().unwrap();
        drop(workspace);
        assert_ne!(first_hash, second_hash);
        let second = export_revision(&root, &kit, project, module, second_hash, "1.0.1");
        assert_ne!(first.directory, second.directory);
        assert_ne!(first.application_sha256, second.application_sha256);
        assert_ne!(
            first.application_manifest_sha256,
            second.application_manifest_sha256
        );
        assert_ne!(
            first.modules[0].package_sha256,
            second.modules[0].package_sha256
        );
        assert_ne!(
            first.modules[0].transport_manifest_sha256,
            second.modules[0].transport_manifest_sha256
        );
        assert_eq!(first.installer_sha256, second.installer_sha256);
        for candidate in [&first, &second] {
            let reopened = inspect_candidate(
                &candidate.directory,
                &candidate.directory.join(candidate.installer_file),
            )
            .unwrap();
            assert_eq!(reopened.game_id, project);
        }
        println!(
            "{}",
            serde_json::json!({
                "scope":"studio-native-backend-real-kit-isolated-workspace",
                "game_id":project, "module_id":module,
                "first":{"directory":first.directory,"workspace_sha256":first.workspace_sha256,
                    "application_sha256":first.application_sha256,"module_sha256":first.modules[0].package_sha256},
                "second":{"directory":second.directory,"workspace_sha256":second.workspace_sha256,
                    "application_sha256":second.application_sha256,"module_sha256":second.modules[0].package_sha256},
                "launcher_sha256":first.installer_sha256,
                "gui_verified":false,"installation_verified":false,"distribution_qualified":false
            })
        );
    }
}
