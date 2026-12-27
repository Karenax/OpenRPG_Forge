#![cfg(not(target_arch = "wasm32"))]
#[path = "support/standalone_fixture.rs"]
mod fixture;
#[path = "game_builder/presentation.rs"]
mod presentation;

use forge_core::{ContentHash, bytes_sha256};
use forge_delivery::{
    archive,
    game_builder::{
        GameBuildOptions, GameKitManifest, VerifiedGameKit, apply_candidate_install,
        build_candidate, build_candidate_in_scope, inspect_candidate, prepare_candidate_install,
    },
    install,
    manifest::{self, Entry, Rights},
    module_builder::ExportedModule,
    standalone,
};
use forge_project::{
    VisualQualityTier,
    module_package::ModuleRights,
    workspace::{
        WorkspaceHead, ZoneReference,
        launcher::{
            DisplayMode, GAME_CONFIGURATION_VERSION, GameConfiguration, GameContent, GameLocation,
            PlayerDefaults,
        },
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn put(root: &Path, path: &str, bytes: &[u8]) -> Entry {
    let destination = root.join(path);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(&destination, bytes).unwrap();
    Entry {
        path: path.into(),
        bytes: bytes.len() as u64,
        sha256: bytes_sha256(bytes).to_string(),
    }
}

fn kit(root: &Path) -> (GameKitManifest, Vec<u8>) {
    fs::create_dir(root).unwrap();
    let mut files = vec![
        put(root, "bin/launcher", b"inert launcher fixture"),
        put(root, "bin/runtime", b"inert runtime fixture"),
        put(
            root,
            "licenses/THIRD_PARTY_NOTICES.md",
            b"Fixture notice [licence](third_party/example/LICENSE)",
        ),
        put(
            root,
            "licenses/third_party/example/LICENSE",
            b"fixture terms",
        ),
    ];
    let text = b"fixture dependency licence";
    let text_hash = bytes_sha256(text).to_string();
    files.push(put(
        root,
        &format!("licenses/rust-runtime-candidate/texts/{text_hash}.txt"),
        text,
    ));
    let index = serde_json::to_vec(&serde_json::json!({
        "schema":"forge.rust-dependency-notices.v2", "notices":[format!("texts/{text_hash}.txt")]
    }))
    .unwrap();
    let base = bytes_sha256(&index).to_string();
    files.push(put(
        root,
        "licenses/rust-runtime-candidate/INDEX.json",
        &index,
    ));
    let supplement = serde_json::to_vec(
        &serde_json::json!({"schema":"forge.rust-notice-supplements.v1", "base_index_sha256":base}),
    )
    .unwrap();
    let supplement_hash = bytes_sha256(&supplement).to_string();
    files.push(put(
        root,
        "licenses/rust-runtime-candidate/SUPPLEMENT-NOTICES.json",
        &supplement,
    ));
    let forge = serde_json::to_vec(&serde_json::json!({"schema":"forge.original-code-notices.v1", "base_index_sha256":base, "supplement_index_sha256":supplement_hash})).unwrap();
    files.push(put(
        root,
        "licenses/rust-runtime-candidate/FORGE-ORIGINAL-NOTICES.json",
        &forge,
    ));
    let assets = serde_json::to_vec(&serde_json::json!({"schema":"forge.asset-notice-supplements.v1", "base_index_sha256":base})).unwrap();
    files.push(put(
        root,
        "licenses/rust-runtime-candidate/ASSET-NOTICES.json",
        &assets,
    ));
    let license_paths = files
        .iter()
        .filter(|entry| entry.path.starts_with("licenses/"))
        .map(|entry| entry.path.clone())
        .collect();
    let manifest = GameKitManifest {
        schema: "forge.delivery.game-kit.v1".into(),
        platform: if cfg!(target_os = "windows") {
            "windows-x64"
        } else {
            "linux-x64"
        }
        .into(),
        version: "fixture".into(),
        source_revision: bytes_sha256(b"fixture build input").to_string(),
        launcher_contract: "forge.game-launcher.v2".into(),
        launcher: "bin/launcher".into(),
        module_runtime: "bin/runtime".into(),
        local_cooperative: false,
        rights: Rights::PrivateLocalOnly,
        license_paths,
        files,
    };
    let bytes = serde_json::to_vec(&manifest).unwrap();
    (manifest, bytes)
}

fn inputs(
    game: &fixture::Game,
) -> (
    forge_project::workspace::launcher::DerivedGameManifest,
    ContentHash,
    ExportedModule,
) {
    inputs_with_image(game, None)
}

#[test]
fn cooperative_marker_is_opt_in_and_requires_both_kit_binaries() {
    let fixture = fixture::Fixture::new();
    let root = fixture.root().join("cooperative-kit");
    let (mut kit, legacy) = kit(&root);
    let legacy = VerifiedGameKit::read(&root, &legacy).unwrap();
    let (game, workspace, module) = inputs(&fixture.first);
    let output = fixture.root().join("cooperative-candidates");
    let options = || GameBuildOptions {
        rights: Rights::PrivateLocalOnly,
        local_cooperative: true,
    };
    let modules = std::slice::from_ref(&module);
    assert!(
        build_candidate_in_scope(&output, &legacy, &game, workspace, modules, None, options())
            .is_err()
    );
    assert!(!output.exists());
    kit.local_cooperative = true;
    let launcher = put(
        &root,
        &kit.launcher,
        manifest::COOPERATIVE_LAUNCHER_CONTRACT.as_bytes(),
    );
    kit.files.retain(|entry| entry.path != launcher.path);
    kit.files.push(launcher);
    assert!(VerifiedGameKit::read(&root, &serde_json::to_vec(&kit).unwrap()).is_err());
    let runtime = put(
        &root,
        &kit.module_runtime,
        manifest::COOPERATIVE_RUNTIME_CONTRACT.as_bytes(),
    );
    kit.files.retain(|entry| entry.path != runtime.path);
    kit.files.push(runtime);
    let verified = VerifiedGameKit::read(&root, &serde_json::to_vec(&kit).unwrap()).unwrap();
    let solo = build_candidate(&output, &verified, &game, workspace, modules).unwrap();
    let cooperative = build_candidate_in_scope(
        &output,
        &verified,
        &game,
        workspace,
        modules,
        None,
        options(),
    )
    .unwrap();
    for (candidate, enabled) in [(solo, false), (cooperative, true)] {
        let (descriptor, _) =
            archive::inspect(&candidate.directory.join(candidate.application_file)).unwrap();
        let marker = descriptor
            .files
            .iter()
            .find(|entry| entry.path == manifest::LOCAL_COOPERATIVE_MARKER);
        assert_eq!(
            marker.map(|entry| entry.sha256.as_str()),
            enabled
                .then(|| bytes_sha256(manifest::LOCAL_COOPERATIVE_MARKER_BYTES).to_string())
                .as_deref()
        );
    }
}

#[test]
fn solo_passage_requires_both_binaries_and_distinguishes_the_transport_revision() {
    let fixture = fixture::Fixture::new();
    let linked = fixture.with_solo_passage(&fixture.first);
    let (game, workspace, module) = inputs(&linked);
    let root = fixture.root().join("solo-kit");
    let (mut kit, _) = kit(&root);
    let output = fixture.root().join("solo-candidates");
    let build = |kit: &GameKitManifest| {
        let kit = VerifiedGameKit::read(&root, &serde_json::to_vec(kit).unwrap()).unwrap();
        build_candidate(
            &output,
            &kit,
            &game,
            workspace,
            std::slice::from_ref(&module),
        )
    };
    assert!(matches!(build(&kit), Err(e) if e.contains("moteur")));
    assert!(!output.exists());
    let runtime = put(
        &root,
        &kit.module_runtime,
        manifest::SOLO_PASSAGE_RUNTIME_CONTRACT.as_bytes(),
    );
    kit.files.retain(|entry| entry.path != runtime.path);
    kit.files.push(runtime);
    assert!(matches!(build(&kit), Err(e) if e.contains("lanceur")));
    assert!(!output.exists());
    let launcher = put(
        &root,
        &kit.launcher,
        manifest::SOLO_PASSAGE_LAUNCHER_CONTRACT.as_bytes(),
    );
    kit.files.retain(|entry| entry.path != launcher.path);
    kit.files.push(launcher);
    let candidate = build(&kit).unwrap();
    let receipt = &candidate.modules[0];
    assert_eq!(receipt.package_sha256, module.package_sha256);
    assert_eq!(
        receipt.transport_manifest_sha256.to_string(),
        linked.revision
    );
    assert_ne!(receipt.package_sha256, receipt.transport_manifest_sha256);
    let setup = candidate.directory.join(candidate.installer_file);
    let install_root = fixture.installation("solo-candidate");
    prepare_candidate_install(&candidate.directory, &setup, &install_root).unwrap();
    assert!(!install_root.exists());
    let mut plan = install::prepare(
        &install_root,
        &[
            candidate.directory.join(candidate.application_file),
            candidate.directory.join(&receipt.file),
        ],
    )
    .unwrap();
    plan.user_root = fixture.user.to_str().unwrap().into();
    plan.command_id.clear();
    plan.command_id = forge_delivery::hash(&forge_delivery::json(&plan).unwrap());
    let state = install::apply(&plan).unwrap();
    let application = standalone::verify_snapshot(&install_root, &state.active).unwrap();
    let launch =
        forge_delivery::installed_modules::plan(&install_root, application.entry()).unwrap();
    assert_eq!(
        launch.package_manifest_sha256,
        receipt.transport_manifest_sha256
    );
    let view = standalone::game_view(&install_root).unwrap();
    assert!(!view.local_cooperative);
    assert_eq!(view.modules[0].zones.len(), 2);
    assert!(!fixture.user.exists());
    println!(
        "solo package_sha256={} transport_manifest_sha256={} source={} destination={}",
        receipt.package_sha256,
        receipt.transport_manifest_sha256,
        linked.area,
        linked.extra_area.unwrap().area
    );
}

#[test]
fn historic_coop_link_gate_keeps_the_existing_diagnostic() {
    let fixture = fixture::Fixture::new();
    let linked = fixture.with_legacy_coop_passages(&fixture.first);
    let (game, workspace, module) = inputs(&linked);
    let root = fixture.root().join("old-coop-kit");
    let (mut kit, _) = kit(&root);
    kit.local_cooperative = true;
    for (binary, contract) in [
        (&kit.launcher, manifest::COOPERATIVE_LAUNCHER_CONTRACT),
        (&kit.module_runtime, manifest::COOPERATIVE_RUNTIME_CONTRACT),
    ] {
        let entry = put(&root, binary, contract.as_bytes());
        kit.files.retain(|file| file.path != entry.path);
        kit.files.push(entry);
    }
    let kit = VerifiedGameKit::read(&root, &serde_json::to_vec(&kit).unwrap()).unwrap();
    let output = fixture.root().join("old-coop-candidates");
    let error = build_candidate_in_scope(
        &output,
        &kit,
        &game,
        workspace,
        std::slice::from_ref(&module),
        None,
        GameBuildOptions {
            rights: Rights::PrivateLocalOnly,
            local_cooperative: true,
        },
    )
    .unwrap_err();
    assert!(error.contains("passages entre zones"));
    assert!(!output.exists());
}

fn inputs_with_image(
    game: &fixture::Game,
    image: Option<forge_project::workspace::launcher::PresentationAsset>,
) -> (
    forge_project::workspace::launcher::DerivedGameManifest,
    ContentHash,
    ExportedModule,
) {
    inputs_configured(game, image, "Jeu indépendant", VisualQualityTier::High, 80)
}

fn inputs_configured(
    game: &fixture::Game,
    image: Option<forge_project::workspace::launcher::PresentationAsset>,
    title: &str,
    quality: VisualQualityTier,
    master_volume: u8,
) -> (
    forge_project::workspace::launcher::DerivedGameManifest,
    ContentHash,
    ExportedModule,
) {
    let mut head = WorkspaceHead::default()
        .with_project(game.project, "Projet de test".into())
        .unwrap()
        .with_module(game.project, game.module, "Module de test".into())
        .unwrap();
    head.projects[0].modules[0].zones.push(ZoneReference {
        area_id: game.area,
        archive_hash: game.archive_hash,
        head_hash: game.head_hash,
    });
    let mut areas = vec![game.area];
    if let Some(extra) = &game.extra_area {
        head.projects[0].modules[0].zones.push(ZoneReference {
            area_id: extra.area,
            archive_hash: extra.archive_hash,
            head_hash: extra.head_hash,
        });
        areas.push(extra.area);
    }
    let configuration = GameConfiguration {
        version: GAME_CONFIGURATION_VERSION,
        title: title.into(),
        summary: String::new(),
        max_cooperative_places: None,
        player_movement: None,
        icon: image,
        logo: image,
        background: image,
        contents: vec![GameContent {
            module_id: game.module,
            areas,
        }],
        entry: GameLocation {
            module_id: game.module,
            area_id: game.area,
        },
        defaults: PlayerDefaults {
            quality,
            display_mode: DisplayMode::Borderless,
            master_volume,
            music_volume: 60,
            reduce_motion: false,
            subtitles: true,
        },
    };
    let head = head
        .with_game_configuration(game.project, None, Some(configuration))
        .unwrap();
    let hash = head.content_hash().unwrap();
    let derived = head.derive_game_manifest(game.project).unwrap();
    let (_, revision) = archive::inspect(&game.archive).unwrap();
    let module = ExportedModule {
        module_hash: None,
        module_id: game.module,
        area_id: game.area,
        head_hash: game.head_hash,
        package_path: game.archive.clone(),
        source_root: Path::new("").into(),
        package_sha256: ContentHash::parse(&forge_delivery::file_hash(&game.archive).unwrap())
            .unwrap(),
        transport_manifest_sha256: revision,
    };
    (derived, hash, module)
}

fn redistributable_application(root: &Path, original: &Path) -> PathBuf {
    let (mut descriptor, revision) = archive::inspect(original).unwrap();
    let source = root.join("repack-application");
    archive::extract(original, &source, &revision).unwrap();
    let files: Vec<_> = descriptor
        .files
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    descriptor.rights = Rights::Redistributable;
    let output = root.join("redistributable-game.forgepack");
    archive::pack_selected(&source, descriptor, &output, &files).unwrap();
    output
}

#[test]
fn redistributable_update_rejects_a_private_module_and_preserves_the_active_game() {
    let fixture = fixture::Fixture::new();
    let game = &fixture.first;
    let private = fixture.application(game, "private", "Jeu privé", false);
    let publishing = redistributable_application(fixture.root(), &private);
    let root = fixture.installation("private-rights");
    let mut plan = install::prepare(&root, &[private, game.archive.clone()]).unwrap();
    plan.user_root = fixture.user.to_str().unwrap().into();
    plan.command_id.clear();
    plan.command_id = forge_delivery::hash(&forge_delivery::json(&plan).unwrap());
    install::apply(&plan).unwrap();
    let active = fs::read(root.join("installation.json")).unwrap();

    let update = install::prepare(&root, &[publishing]).unwrap();
    assert!(matches!(
        install::apply(&update),
        Err(error) if error.contains("Redistributable game includes private module")
    ));
    assert_eq!(fs::read(root.join("installation.json")).unwrap(), active);
    assert_eq!(standalone::game_view(&root).unwrap().game_id, game.project);
}

#[test]
fn reviewed_kit_builds_a_redistributable_candidate_with_public_modules() {
    use std::fmt::Write as _;

    let fixture = fixture::Fixture::new();
    let kit_root = fixture.root().join("reviewed-kit");
    let (mut manifest, _) = kit(&kit_root);
    manifest.schema = "forge.delivery.game-kit.v2".into();
    manifest.rights = Rights::Redistributable;
    assert!(VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&manifest).unwrap()).is_err());
    manifest.files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    let mut inventory = String::new();
    for entry in &manifest.files {
        writeln!(
            inventory,
            "{}\t{}\t{}",
            entry.path, entry.bytes, entry.sha256
        )
        .unwrap();
    }
    let review = serde_json::json!({
        "schema":"forge.delivery.game-kit-rights-review.v1",
        "platform":manifest.platform,
        "source_revision":manifest.source_revision,
        "files_sha256":bytes_sha256(inventory.as_bytes()),
        "evidence_sha256":bytes_sha256(b"Review of original test fixture files"),
    });
    let review_path = "licenses/redistribution-review.json";
    manifest.files.push(put(
        &kit_root,
        review_path,
        &serde_json::to_vec(&review).unwrap(),
    ));
    manifest.license_paths.push(review_path.into());
    let kit = VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&manifest).unwrap()).unwrap();

    let (game, workspace, mut module) = inputs(&fixture.first);
    let output = fixture.root().join("redistributable-candidates");
    assert!(matches!(
        build_candidate(&output, &kit, &game, workspace, std::slice::from_ref(&module)),
        Err(error) if error.contains("Module is private")
    ));
    assert!(!output.exists());
    let (mut descriptor, revision) = archive::inspect(&module.package_path).unwrap();
    let module_source = fixture.root().join("public-module-source");
    archive::extract(&module.package_path, &module_source, &revision).unwrap();
    fs::remove_file(module_source.join("package-manifest.json")).unwrap();
    let mut module_manifest =
        forge_delivery::orpmod::validate_directory(&module_source, false).unwrap();
    module_manifest.provenance.rights = ModuleRights::Redistributable;
    fs::write(
        module_source.join("module.json"),
        module_manifest.to_bytes().unwrap(),
    )
    .unwrap();
    descriptor.rights = Rights::Redistributable;
    let public_module = fixture.root().join("public-module.orpmod");
    let (_, revision) =
        forge_delivery::orpmod::pack(&module_source, descriptor, &public_module, true).unwrap();
    module.package_path = public_module;
    module.transport_manifest_sha256 = revision;
    module.package_sha256 =
        ContentHash::parse(&forge_delivery::file_hash(&module.package_path).unwrap()).unwrap();

    use forge_assets::governed_import::RedistributionRights;
    let (pin, mut excluded) = presentation::image_for_distribution(RedistributionRights::Unknown);
    let asset_id = pin.asset_id.to_string();
    excluded.catalog.assets[0].provenance.rights.local_use = false;
    let (game, workspace, _) = inputs_with_image(&fixture.first, Some(pin));
    assert!(matches!(
        forge_delivery::game_builder::build_candidate_with_presentation(
            &output, &kit, &game, workspace, std::slice::from_ref(&module), Some(&excluded),
        ),
        Err(error) if error.contains("local_use") && error.contains(&asset_id)
    ));
    assert!(!output.exists());
    let (_, unknown) = presentation::image_for_distribution(RedistributionRights::Unknown);
    let (game, workspace, _) = inputs_with_image(&fixture.first, Some(pin));
    assert!(matches!(
        forge_delivery::game_builder::build_candidate_with_presentation(
            &output, &kit, &game, workspace, std::slice::from_ref(&module), Some(&unknown),
        ),
        Err(error) if error.contains("redistribution") && error.contains(&asset_id)
    ));
    assert!(!output.exists() || fs::read_dir(&output).unwrap().next().is_none());
    let (_, allowed) = presentation::image_for_distribution(RedistributionRights::Allowed);
    let candidate = forge_delivery::game_builder::build_candidate_with_presentation(
        &output,
        &kit,
        &game,
        workspace,
        &[module],
        Some(&allowed),
    )
    .unwrap();
    assert_eq!(candidate.rights, Rights::Redistributable);
    assert_eq!(
        archive::inspect(&candidate.directory.join(candidate.application_file))
            .unwrap()
            .0
            .rights,
        Rights::Redistributable
    );
    let installer = candidate.directory.join(candidate.installer_file);
    let destination = fixture.installation("reviewed-candidate");
    let install =
        prepare_candidate_install(&candidate.directory, &installer, &destination).unwrap();
    apply_candidate_install(&install).unwrap();
    assert_eq!(
        standalone::game_view(&destination).unwrap().game_id,
        fixture.first.project
    );

    let replacement = put(&kit_root, "bin/runtime", b"different reviewed runtime");
    let entry = manifest
        .files
        .iter_mut()
        .find(|entry| entry.path == replacement.path)
        .unwrap();
    *entry = replacement;
    assert!(matches!(
        VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&manifest).unwrap()),
        Err(error) if error == "Redistribution review does not cover this game kit"
    ));
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one fixture verifies complete private packaging and safe refusals"
)]
fn private_candidate_checks_kit_notices_module_closure_and_installation() {
    let fixture = fixture::Fixture::new();
    let kit_root = fixture.root().join("game-kit");
    let (manifest, manifest_bytes) = kit(&kit_root);
    let mut incomplete = manifest.clone();
    incomplete
        .license_paths
        .retain(|path| path != "licenses/third_party/example/LICENSE");
    assert!(matches!(
        VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&incomplete).unwrap()),
        Err(error) if error == "Game kit licence inventory is incomplete or duplicated"
    ));
    let verified = VerifiedGameKit::read(&kit_root, &manifest_bytes).unwrap();
    let (game, workspace, module) = inputs(&fixture.first);
    let output = fixture.root().join("game-candidates");
    assert!(
        build_candidate(
            &output,
            &verified,
            &game,
            bytes_sha256(b"other workspace"),
            std::slice::from_ref(&module)
        )
        .is_err()
    );
    assert!(!output.exists());
    let candidate = build_candidate(
        &output,
        &verified,
        &game,
        workspace,
        std::slice::from_ref(&module),
    )
    .unwrap();
    assert_eq!(candidate.rights, Rights::PrivateLocalOnly);
    assert!(
        !candidate.runtime_verified
            && !candidate.installation_verified
            && !candidate.distribution_qualified
    );
    let names: Vec<_> = fs::read_dir(&candidate.directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 4);
    assert_eq!(
        fs::read(candidate.directory.join(candidate.installer_file)).unwrap(),
        b"inert launcher fixture"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(
            fs::metadata(candidate.directory.join(candidate.installer_file))
                .unwrap()
                .permissions()
                .mode()
                & 0o111,
            0
        );
    }
    assert!(!candidate.directory.join(".application-source").exists());
    let mut archives = vec![candidate.directory.join(candidate.application_file)];
    assert_eq!(
        archive::inspect(&archives[0]).unwrap().0.license_paths,
        manifest.license_paths
    );
    archives.extend(
        candidate
            .modules
            .iter()
            .map(|module| candidate.directory.join(&module.file)),
    );
    let install_root = fixture.installation("built-candidate");
    let mut plan = install::prepare(&install_root, &archives).unwrap();
    plan.user_root = fixture.user.to_str().unwrap().into();
    plan.command_id.clear();
    plan.command_id = forge_delivery::hash(&forge_delivery::json(&plan).unwrap());
    let state = install::apply(&plan).unwrap();
    let admitted = standalone::verify_snapshot(&install_root, &state.active).unwrap();
    assert_eq!(admitted.game().game_id(), fixture.first.project);
    assert_eq!(admitted.game().configuration().title, "Jeu indépendant");

    let launcher = kit_root.join("bin/launcher");
    fs::write(&launcher, b"changed launcher").unwrap();
    assert!(VerifiedGameKit::read(&kit_root, &manifest_bytes).is_err());
    fs::write(&launcher, b"inert launcher fixture").unwrap();
    let aube = b"FORGE_LAUNCHER_AUBE_FRONTEND_READY";
    fs::write(&launcher, aube).unwrap();
    let mut aube_manifest = manifest.clone();
    let aube_entry = aube_manifest
        .files
        .iter_mut()
        .find(|entry| entry.path == "bin/launcher")
        .unwrap();
    aube_entry.bytes = aube.len() as u64;
    aube_entry.sha256 = bytes_sha256(aube).to_string();
    assert!(
        VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&aube_manifest).unwrap()).is_err()
    );
    fs::write(&launcher, b"inert launcher fixture").unwrap();
    let mut missing_notice = manifest.clone();
    missing_notice
        .files
        .retain(|entry| !entry.path.contains("/texts/"));
    assert!(
        VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&missing_notice).unwrap()).is_err()
    );
    let mut public = manifest;
    public.rights = Rights::Redistributable;
    assert!(VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&public).unwrap()).is_err());
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one transaction fixture exercises candidate integrity and rollback"
)]
fn candidate_bootstrap_requires_v2_rechecks_inputs_and_preserves_rollback() {
    let fixture = fixture::Fixture::new();
    let kit_root = fixture.root().join("bootstrap-kit");
    let (mut manifest, manifest_bytes) = kit(&kit_root);
    let verified = VerifiedGameKit::read(&kit_root, &manifest_bytes).unwrap();
    let (game, workspace, module) = inputs(&fixture.first);
    let output = fixture.root().join("bootstrap-exports");
    let candidate = build_candidate(
        &output,
        &verified,
        &game,
        workspace,
        std::slice::from_ref(&module),
    )
    .unwrap();
    let source = &candidate.directory;
    let bootstrap = source.join(candidate.installer_file);
    let index = source.join("candidate.json");
    let original = fs::read(&index).unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&original).unwrap();
    let admitted = inspect_candidate(source, &bootstrap).unwrap();
    assert_eq!(admitted.game_id, fixture.first.project);
    assert_eq!(admitted.title, "Jeu indépendant");
    assert!(inspect_candidate(source, &kit_root.join("bin/launcher")).is_err());
    #[cfg(windows)]
    {
        let mut shared_root_spelling = fs::canonicalize(source).unwrap().into_os_string();
        shared_root_spelling.push(std::path::MAIN_SEPARATOR_STR);
        assert_eq!(
            inspect_candidate(Path::new(&shared_root_spelling), &bootstrap).unwrap(),
            admitted
        );
    }

    let mut old = parsed.clone();
    old["schema"] = "forge.delivery.private-game-candidate.v1".into();
    old.as_object_mut().unwrap().remove("installer_file");
    old.as_object_mut().unwrap().remove("installer_sha256");
    fs::write(&index, serde_json::to_vec(&old).unwrap()).unwrap();
    assert!(inspect_candidate(source, &bootstrap).is_err());
    let mut escaped = parsed.clone();
    escaped["modules"][0]["file"] = "../module.orpmod".into();
    fs::write(&index, serde_json::to_vec(&escaped).unwrap()).unwrap();
    assert!(inspect_candidate(source, &bootstrap).is_err());
    let mut duplicated = parsed.clone();
    let duplicate = duplicated["modules"][0].clone();
    duplicated["modules"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    fs::write(&index, serde_json::to_vec(&duplicated).unwrap()).unwrap();
    assert!(inspect_candidate(source, &bootstrap).is_err());
    let mut unknown = parsed.clone();
    unknown["unreviewed"] = true.into();
    fs::write(&index, serde_json::to_vec(&unknown).unwrap()).unwrap();
    assert!(inspect_candidate(source, &bootstrap).is_err());
    fs::write(&index, &original).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        fs::remove_file(&bootstrap).unwrap();
        symlink(kit_root.join("bin/launcher"), &bootstrap).unwrap();
        assert!(inspect_candidate(source, &bootstrap).is_err());
        fs::remove_file(&bootstrap).unwrap();
        fs::write(&bootstrap, b"inert launcher fixture").unwrap();
    }

    let install_root = fixture.installation("bootstrap");
    let unrelated = fixture.installation("unrelated");
    fs::create_dir(&unrelated).unwrap();
    fs::write(unrelated.join("user.txt"), b"keep").unwrap();
    assert!(prepare_candidate_install(source, &bootstrap, &unrelated).is_err());
    assert_eq!(fs::read(unrelated.join("user.txt")).unwrap(), b"keep");
    assert!(prepare_candidate_install(source, &bootstrap, source).is_err());
    let reviewed = inspect_candidate(source, &bootstrap).unwrap();
    let mut rewritten = original.clone();
    rewritten.push(b' ');
    fs::write(&index, &rewritten).unwrap();
    let changed = prepare_candidate_install(source, &bootstrap, &install_root).unwrap();
    assert_ne!(&reviewed, changed.inspection());
    fs::write(&index, &original).unwrap();
    let mut trailing = install_root.clone().into_os_string();
    trailing.push(std::path::MAIN_SEPARATOR_STR);
    let mut plan = prepare_candidate_install(source, &bootstrap, Path::new(&trailing)).unwrap();
    assert_eq!(plan.root(), install_root.as_path());
    assert!(!plan.is_update());
    let module_path = source.join(&candidate.modules[0].file);
    let saved_module = fs::read(&module_path).unwrap();
    fs::write(&module_path, b"changed").unwrap();
    assert!(apply_candidate_install(&plan).is_err());
    assert!(!install_root.join("installation.json").exists());
    fs::write(&module_path, &saved_module).unwrap();
    let app_path = source.join(candidate.application_file);
    let saved_app = fs::read(&app_path).unwrap();
    fs::write(&app_path, b"changed").unwrap();
    assert!(apply_candidate_install(&plan).is_err());
    assert!(!install_root.join("installation.json").exists());
    fs::write(&app_path, &saved_app).unwrap();
    apply_candidate_install(&plan).unwrap();
    let first = install::verify(&install_root).unwrap();
    assert_eq!(
        standalone::verify_snapshot(&install_root, &first.active)
            .unwrap()
            .game()
            .game_id(),
        fixture.first.project
    );
    let reopened = prepare_candidate_install(source, &bootstrap, &install_root).unwrap();
    assert!(reopened.is_current().unwrap());
    assert_eq!(
        install::verify(&install_root).unwrap().revision,
        first.revision
    );
    let core = install::package_root(&install_root, &first.active.core).unwrap();
    let healthy = core.join("bin/launcher");
    let healthy_stamp = fs::metadata(&healthy).unwrap().modified().unwrap();
    fs::write(core.join("bin/runtime"), b"damaged").unwrap();
    fs::remove_file(core.join("licenses/THIRD_PARTY_NOTICES.md")).unwrap();
    assert!(!reopened.is_current().unwrap());
    apply_candidate_install(&reopened).unwrap();
    install::verify(&install_root).unwrap();
    assert_eq!(
        fs::metadata(&healthy).unwrap().modified().unwrap(),
        healthy_stamp
    );
    assert_eq!(install::state(&install_root).unwrap().active, first.active);

    manifest.version = "fixture-update".into();
    let update_kit =
        VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&manifest).unwrap()).unwrap();
    let update = build_candidate(&output, &update_kit, &game, workspace, &[module]).unwrap();
    let update_bootstrap = update.directory.join(update.installer_file);
    let update_plan =
        prepare_candidate_install(&update.directory, &update_bootstrap, &install_root).unwrap();
    assert!(update_plan.is_update());
    assert!(!update_plan.is_current().unwrap());
    let update_index = update.directory.join("candidate.json");
    let saved_update_index = fs::read(&update_index).unwrap();
    fs::write(&update_index, b"changed").unwrap();
    assert!(apply_candidate_install(&update_plan).is_err());
    assert_eq!(
        install::verify(&install_root).unwrap().active.core.revision,
        first.active.core.revision
    );
    fs::write(&update_index, saved_update_index).unwrap();
    apply_candidate_install(&update_plan).unwrap();
    let updated = install::verify(&install_root).unwrap();
    assert_ne!(updated.active.core.revision, first.active.core.revision);
    assert_eq!(
        updated.previous.unwrap().core.revision,
        first.active.core.revision
    );
    assert!(
        plan.launch_installed()
            .unwrap_err()
            .contains("Game installation changed")
    );
    plan.invalidate_installed();
    plan.revalidate_installed().unwrap();
    let rollback = install::prepare_rollback(&install_root).unwrap();
    let rolled_back = install::apply(&rollback).unwrap();
    assert_eq!(rolled_back.active.core.revision, first.active.core.revision);

    let moved = source.with_file_name("export-moved-after-install");
    fs::rename(source, &moved).unwrap();
    plan.invalidate_installed();
    plan.revalidate_installed().unwrap();
    let entry = plan.ensure_player_entry().unwrap();
    assert!(entry.is_file());
    assert_eq!(
        plan.player_entry_status().unwrap(),
        install::PlayerEntryStatus::Ready
    );
    assert_eq!(plan.ensure_player_entry().unwrap(), entry);
    assert_eq!(
        install::verify(&install_root).unwrap().active.core.revision,
        first.active.core.revision
    );
}

#[test]
fn different_games_have_distinct_default_install_roots() {
    let first = forge_core::ProjectId::deterministic("installer-first");
    let second = forge_core::ProjectId::deterministic("installer-second");
    assert_ne!(
        forge_delivery::launch::default_game_root(first).unwrap(),
        forge_delivery::launch::default_game_root(second).unwrap()
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one fixture checks both isolated game deliveries"
)]
fn project_games_keep_distinct_identity_profiles_and_required_notices() {
    let fixture = fixture::Fixture::new();
    let kit_root = fixture.root().join("project-games-kit");
    let (manifest, manifest_bytes) = kit(&kit_root);
    let verified = VerifiedGameKit::read(&kit_root, &manifest_bytes).unwrap();
    let (harbor, harbor_head, harbor_module) = inputs_configured(
        &fixture.first,
        None,
        "Port des brumes",
        VisualQualityTier::High,
        80,
    );
    let (mountain, mountain_head, mountain_module) = inputs_configured(
        &fixture.second,
        None,
        "Sommet rouge",
        VisualQualityTier::Low,
        25,
    );
    assert_ne!(harbor.game_id(), mountain.game_id());
    assert_ne!(harbor.save_namespace(), mountain.save_namespace());
    let output = fixture.root().join("project-game-candidates");
    assert!(matches!(
        build_candidate(&output, &verified, &harbor, harbor_head, std::slice::from_ref(&mountain_module)),
        Err(error) if error.contains("selection or package pin differs")
    ));
    assert!(!output.exists());

    let mut profiles = Vec::new();
    for (game, head, module, title, quality, volume, name) in [
        (
            &harbor,
            harbor_head,
            &harbor_module,
            "Port des brumes",
            VisualQualityTier::High,
            80,
            "harbor",
        ),
        (
            &mountain,
            mountain_head,
            &mountain_module,
            "Sommet rouge",
            VisualQualityTier::Low,
            25,
            "mountain",
        ),
    ] {
        let candidate =
            build_candidate(&output, &verified, game, head, std::slice::from_ref(module)).unwrap();
        let application = candidate.directory.join(candidate.application_file);
        let (descriptor, _) = archive::inspect(&application).unwrap();
        assert_eq!(descriptor.license_paths, manifest.license_paths);
        let root = fixture.installation(name);
        let mut plan = install::prepare(
            &root,
            &[
                application,
                candidate.directory.join(&candidate.modules[0].file),
            ],
        )
        .unwrap();
        plan.user_root = fixture.user.to_str().unwrap().into();
        plan.command_id.clear();
        plan.command_id = forge_delivery::hash(&forge_delivery::json(&plan).unwrap());
        let state = install::apply(&plan).unwrap();
        let admitted = standalone::verify_snapshot(&root, &state.active).unwrap();
        assert_eq!(admitted.game().game_id(), game.game_id());
        assert_eq!(admitted.game().configuration().title, title);
        assert_eq!(admitted.game().configuration().defaults.quality, quality);
        assert_eq!(
            admitted.game().configuration().defaults.master_volume,
            volume
        );
        let (_, profile, _) = standalone::game_webview_profile_for(&root, Some(game.game_id()))
            .unwrap()
            .unwrap();
        profiles.push(profile);
        assert!(
            standalone::game_view_for(
                &root,
                Some(if name == "harbor" {
                    mountain.game_id()
                } else {
                    harbor.game_id()
                })
            )
            .is_err()
        );
    }
    assert_ne!(profiles[0], profiles[1]);

    fs::remove_file(kit_root.join("licenses/third_party/example/LICENSE")).unwrap();
    assert!(VerifiedGameKit::read(&kit_root, &manifest_bytes).is_err());
}

#[test]
fn v2_candidate_requires_both_probe_markers_and_admits_installed_route() {
    use forge_delivery::installed_modules::{self, AdmittedSoloRoute};
    let fixture = fixture::Fixture::new();
    let linked = reciprocal_fixture_with_arrivals(&fixture);
    let (game, workspace, module) = inputs(&linked);
    let root = fixture.root().join("v2-kit");
    let (mut kit, _) = kit(&root);
    let output = fixture.root().join("v2-candidates");
    for (binary, pass, contract) in [
        (
            kit.launcher.clone(),
            manifest::SOLO_PASSAGE_LAUNCHER_CONTRACT,
            manifest::SOLO_ROUNDTRIP_LAUNCHER_CONTRACT,
        ),
        (
            kit.module_runtime.clone(),
            manifest::SOLO_PASSAGE_RUNTIME_CONTRACT,
            manifest::SOLO_ROUNDTRIP_RUNTIME_CONTRACT,
        ),
    ] {
        let entry = put(&root, &binary, format!("{pass}\n{contract}").as_bytes());
        kit.files.retain(|file| file.path != entry.path);
        kit.files.push(entry);
    }
    let build = |kit: &GameKitManifest| {
        let verified = VerifiedGameKit::read(&root, &serde_json::to_vec(kit).unwrap()).unwrap();
        build_candidate(
            &output,
            &verified,
            &game,
            workspace,
            std::slice::from_ref(&module),
        )
    };
    assert!(matches!(build(&kit), Err(e) if e.contains("aller-retour")));
    for (binary, pass, probe) in [
        (
            kit.launcher.clone(),
            manifest::SOLO_PASSAGE_LAUNCHER_CONTRACT,
            manifest::SOLO_ROUNDTRIP_LAUNCHER_PROBE,
        ),
        (
            kit.module_runtime.clone(),
            manifest::SOLO_PASSAGE_RUNTIME_CONTRACT,
            manifest::SOLO_ROUNDTRIP_RUNTIME_PROBE,
        ),
    ] {
        let entry = put(&root, &binary, format!("{pass}\n{probe}").as_bytes());
        kit.files.retain(|file| file.path != entry.path);
        kit.files.push(entry);
    }
    let candidate = build(&kit).unwrap();
    let receipt = &candidate.modules[0];
    let installation = fixture.installation("v2-candidate");
    let mut plan = install::prepare(
        &installation,
        &[
            candidate.directory.join(candidate.application_file),
            candidate.directory.join(&receipt.file),
        ],
    )
    .unwrap();
    plan.user_root = fixture.user.to_str().unwrap().into();
    plan.command_id.clear();
    plan.command_id = forge_delivery::hash(&forge_delivery::json(&plan).unwrap());
    let state = install::apply(&plan).unwrap();
    let app = standalone::verify_snapshot(&installation, &state.active).unwrap();
    let package = install::package_root(
        &installation,
        &state.active.packs[&linked.module.to_string()],
    )
    .unwrap();
    let loaded = forge_delivery::module_runtime::load(&package, linked.area, None).unwrap();
    let save = app.save_root(&fixture.user).unwrap();
    let route = installed_modules::admit_linked_solo_route(
        &loaded,
        &save,
        linked.area,
        receipt.transport_manifest_sha256,
    )
    .unwrap();
    let AdmittedSoloRoute::RoundTrip(route) = route else {
        panic!("expected V2")
    };
    assert_eq!(route.arrivals[0].unwrap().position_mm, [0, 1000, 0]);
    assert_eq!(route.arrivals[1].unwrap().position_mm, [1500, 1000, 0]);
    assert!(
        installed_modules::admit_linked_solo_start(
            &loaded,
            &save,
            linked.area,
            receipt.transport_manifest_sha256
        )
        .is_err()
    );
    let launch = installed_modules::plan(&installation, app.entry()).unwrap();
    assert!(launch.arguments.windows(2).any(|args| args
        == [
            manifest::SOLO_PASSAGE_OPTION,
            manifest::SOLO_ROUNDTRIP_RUNTIME_CONTRACT
        ]));
}

fn reciprocal_fixture_with_arrivals(fixture: &fixture::Fixture) -> fixture::Game {
    use forge_project::module_package::{
        MODULE_PASSAGE_ARRIVAL_API_VERSION, ModulePackageManifest, PassageArrival,
    };
    let mut game = fixture.with_legacy_coop_passages(&fixture.first);
    let source = fixture
        .root()
        .join(fixture.first.archive.file_stem().unwrap());
    let manifest_path = source.join("module.json");
    let mut module = ModulePackageManifest::from_bytes(&fs::read(&manifest_path).unwrap()).unwrap();
    module.compatibility.module_api_version = MODULE_PASSAGE_ARRIVAL_API_VERSION;
    module.passages[0].arrival = Some(PassageArrival {
        version: 1,
        position_mm: [0, 1000, 0],
        facing_millidegrees: 90_000,
    });
    module.passages[1].arrival = Some(PassageArrival {
        version: 1,
        position_mm: [1500, 1000, 0],
        facing_millidegrees: 0,
    });
    fs::write(manifest_path, module.to_bytes().unwrap()).unwrap();
    let (descriptor, _) = archive::inspect(&game.archive).unwrap();
    let archive_path = fixture.root().join("v2-explicit-arrivals.orpmod");
    let (_, revision) =
        forge_delivery::orpmod::pack(&source, descriptor, &archive_path, false).unwrap();
    game.archive = archive_path;
    game.revision = revision;
    game.cooperative = false;
    game
}
