//! Qualification with actual Windows clients and a separate authority process.
use super::*;
use forge_delivery::{
    game_builder::{
        GameBuildOptions, GameCandidate, GameKitManifest, VerifiedGameKit, build_candidate_in_scope,
    },
    install,
    installed_modules::{ModuleLaunchPlan, ModuleSelection, plan},
    manifest::Rights,
    standalone::VerifiedGameModule,
};
use forge_project::{
    VisualQualityTier,
    workspace::{
        WorkspaceHead, ZoneReference,
        launcher::{
            DisplayMode, GAME_CONFIGURATION_VERSION, GameConfiguration, GameContent, GameLocation,
            PlayerDefaults,
        },
    },
};
use serde_json::Value;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
};

struct Runtime(Child);

impl Runtime {
    fn finish(&mut self) {
        let started = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "Native replay ended with {status}");
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(65),
                "Native replay timed out"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn stop(&mut self) {
        if self.0.try_wait().unwrap().is_none() {
            self.0.kill().unwrap();
            self.0.wait().unwrap();
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
    }
}

struct NativeReplay {
    launch: ModuleLaunchPlan,
    evidence: PathBuf,
    work: PathBuf,
    module: ExportedModule,
    keys: Vec<String>,
}

impl NativeReplay {
    fn launch(&self, role: &str, name: &str, config: Value) -> Runtime {
        let config_path = self.work.join(format!("{name}.json"));
        fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        let mut arguments = self.launch.arguments.clone();
        for pair in arguments.as_chunks_mut::<2>().0 {
            let name = match pair[0].as_str() {
                "--cache" => Some(format!("{name}-cache")),
                "--save-root" => Some(format!("{name}-saves")),
                _ => None,
            };
            if let Some(name) = name {
                pair[1] = self.work.join(name).to_str().unwrap().into();
            }
        }
        Runtime(
            Command::new(&self.launch.executable)
                .arg(role)
                .arg(config_path)
                .args(arguments)
                .stdout(Stdio::from(
                    File::create(self.evidence.join(format!("{name}.log"))).unwrap(),
                ))
                .stderr(Stdio::from(
                    File::create(self.evidence.join(format!("{name}.err.log"))).unwrap(),
                ))
                .spawn()
                .unwrap(),
        )
    }

    fn server(&self, name: &str) -> (Runtime, String, String) {
        let mut server = self.launch(
            "--coop-server",
            name,
            json!({
                "address": "127.0.0.1:0", "keys": self.keys, "seconds": 120,
                "campaign": self.work.join("campaign"), "quic": true,
            }),
        );
        let started = Instant::now();
        loop {
            let log = fs::read_to_string(self.evidence.join(format!("{name}.log"))).unwrap();
            let field = |prefix| log.lines().find_map(|line| line.strip_prefix(prefix));
            if let (Some(address), Some(cert)) = (
                field("FORGE_COOP_SERVER_READY "),
                field("FORGE_COOP_SERVER_CERT "),
            ) {
                return (server, address.to_owned(), cert.to_owned());
            }
            assert!(
                server.0.try_wait().unwrap().is_none(),
                "The native server failed"
            );
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "Native server startup timed out"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn scene(&self, name: &str, steps: Value) -> Value {
        json!({
            "report": self.evidence.join(format!("{name}.json")),
            "capture": self.evidence.join(format!("{name}.png")),
            "steps": steps,
        })
    }

    fn client(
        &self,
        name: &str,
        seat: usize,
        address: &str,
        certificate: &str,
        scenes: Value,
    ) -> Runtime {
        self.launch(
            "--coop-client",
            name,
            json!({
                "address": address, "seat": seat, "key": self.keys[seat],
                "quic_certificate": certificate, "replay_by_area": scenes,
            }),
        )
    }

    fn report(&self, name: &str) -> Value {
        let image = self.evidence.join(format!("{name}.png"));
        assert!(
            fs::metadata(image).unwrap().len() > 1000,
            "Scene capture missing"
        );
        read_json(&self.evidence.join(format!("{name}.json")))
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Export and install fixtures share a single project, kit and verified source identity."
)]
fn export_and_install(
    fixture: &Fixture,
    module: &ExportedModule,
    entry: &LoadedModuleZone,
    runtime: &Path,
    quality: VisualQualityTier,
) -> (GameCandidate, ModuleLaunchPlan) {
    let kit_source = PathBuf::from(std::env::var_os("FORGE_PASSAGE_TEST_KIT").expect("kit root"));
    let kit_manifest =
        PathBuf::from(std::env::var_os("FORGE_PASSAGE_TEST_KIT_MANIFEST").expect("kit manifest"));
    let original = fs::read(kit_manifest).unwrap();
    let old_kit = VerifiedGameKit::read(&kit_source, &original).unwrap();
    let mut kit: GameKitManifest = serde_json::from_slice(&original).unwrap();
    let kit_root = fixture.root.join("passage-kit");
    let launcher = std::env::var_os("FORGE_PASSAGE_TEST_LAUNCHER").map(PathBuf::from);
    for file in &mut kit.files {
        let target = kit_root.join(&file.path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        let replacement = if file.path == kit.module_runtime {
            Some(runtime)
        } else if file.path == kit.launcher {
            launcher.as_deref()
        } else {
            None
        };
        if let Some(replacement) = replacement {
            file.bytes = fs::copy(replacement, &target).unwrap();
            file.sha256 = forge_delivery::file_hash(replacement).unwrap();
        } else {
            fs::copy(kit_source.join(&file.path), &target).unwrap();
        }
    }
    let verified = VerifiedGameKit::read(&kit_root, &serde_json::to_vec(&kit).unwrap()).unwrap();
    let project = entry.manifest.project_id;
    let mut head = WorkspaceHead::default()
        .with_project(project, entry.manifest.name.clone())
        .unwrap()
        .with_module(project, module.module_id, entry.manifest.name.clone())
        .unwrap();
    head.projects[0].modules[0].zones = entry
        .manifest
        .zones
        .iter()
        .map(|zone| ZoneReference {
            area_id: zone.area_id,
            archive_hash: zone.archive_sha256,
            head_hash: zone.head_hash,
        })
        .collect();
    let configuration = GameConfiguration {
        version: GAME_CONFIGURATION_VERSION,
        title: entry.manifest.name.clone(),
        summary: String::new(),
        max_cooperative_places: None,
        player_movement: None,
        icon: None,
        logo: None,
        background: None,
        contents: vec![GameContent {
            module_id: module.module_id,
            areas: entry
                .manifest
                .zones
                .iter()
                .map(|zone| zone.area_id)
                .collect(),
        }],
        entry: GameLocation {
            module_id: module.module_id,
            area_id: module.area_id,
        },
        defaults: PlayerDefaults {
            quality,
            display_mode: DisplayMode::Windowed,
            master_volume: 80,
            music_volume: 60,
            reduce_motion: false,
            subtitles: true,
        },
    };
    let head = head
        .with_game_configuration(project, None, Some(configuration))
        .unwrap();
    let game = head.derive_game_manifest(project).unwrap();
    let workspace = head.content_hash().unwrap();
    let output = fixture.root.join("passage-candidate");
    let options = || GameBuildOptions {
        rights: Rights::PrivateLocalOnly,
        local_cooperative: true,
    };
    if !entry.manifest.passages.is_empty() {
        assert!(matches!(
            build_candidate_in_scope(&output, &old_kit, &game, workspace, std::slice::from_ref(module), None, options()),
            Err(error) if error.contains("passages entre zones")
        ));
    }
    let candidate = build_candidate_in_scope(
        &output,
        &verified,
        &game,
        workspace,
        std::slice::from_ref(module),
        None,
        options(),
    )
    .unwrap();
    let mut archives = vec![candidate.directory.join(candidate.application_file)];
    archives.extend(
        candidate
            .modules
            .iter()
            .map(|module| candidate.directory.join(&module.file)),
    );
    let installation = fixture.root.join("passage-installed");
    let mut install = install::prepare(&installation, &archives).unwrap();
    install.user_root = fixture.user.to_str().unwrap().into();
    install.command_id.clear();
    install.command_id = forge_delivery::hash(&forge_delivery::json(&install).unwrap());
    install::apply(&install).unwrap();
    let launch = plan(
        &installation,
        ModuleSelection {
            module_id: module.module_id,
            area_id: module.area_id,
        },
    )
    .unwrap();
    assert_eq!(
        launch.executable_sha256.to_string(),
        forge_delivery::file_hash(runtime).unwrap()
    );
    (candidate, launch)
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn event<'a>(report: &'a Value, kind: &str) -> &'a Value {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["kind"] == kind)
        .unwrap_or_else(|| panic!("Event {kind} absent from {report}"))
}

fn interrupted_renderer(
    replay: &NativeReplay,
    address: &str,
    certificate: &str,
    camp: &str,
    destination: &str,
) -> u32 {
    let mut client = replay.client("guest-interrupted", 1, address, certificate, json!({
        (camp): replay.scene("interrupt-camp", json!([{"type":"Exit","at_ms":11000}])),
        (destination): replay.scene("interrupt-courtyard", json!([{"type":"Exit","at_ms":11000}]))
    }));
    let log_path = replay.evidence.join("guest-interrupted.log");
    let marker = format!("FORGE_COOP_AREA_LOADING {destination} ");
    let ready = format!("FORGE_COOP_AREA_READY {destination}");
    let started = Instant::now();
    let renderer = loop {
        let text = fs::read_to_string(&log_path).unwrap();
        if let Some(pid) = text.lines().find_map(|line| line.strip_prefix(&marker)) {
            assert!(
                !text.contains(&ready),
                "The destination already finished loading"
            );
            break pid.parse::<u32>().unwrap();
        }
        assert!(
            client.0.try_wait().unwrap().is_none(),
            "The loading client exited"
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "The destination did not load"
        );
        thread::sleep(Duration::from_millis(10));
    };
    client.stop();
    assert!(!fs::read_to_string(&log_path).unwrap().contains(&ready));
    let tasklist = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("System32/tasklist.exe");
    let selector = format!("PID eq {renderer}");
    let pid_column = format!(",\"{renderer}\",");
    let start = Instant::now();
    loop {
        let tasks = Command::new(&tasklist)
            .args(["/FI", &selector, "/FO", "CSV", "/NH"])
            .output()
            .unwrap();
        assert!(tasks.status.success());
        if !String::from_utf8_lossy(&tasks.stdout).contains(&pid_column) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "The interrupted renderer stayed alive"
        );
        thread::sleep(Duration::from_millis(20));
    }
    renderer
}

#[test]
#[ignore = "Requires two graphical Windows clients and an explicitly built forge-module"]
#[expect(
    clippy::too_many_lines,
    reason = "Follows one graphical crossing and the reuse of its invitation."
)]
fn graphical_passage_and_reconnect_from_original_invitation() {
    let (fixture, route, [entry, _], module) = linked_fixture();
    let runtime = PathBuf::from(std::env::var_os("FORGE_PASSAGE_TEST_RUNTIME").expect("runtime"));
    let evidence =
        PathBuf::from(std::env::var_os("FORGE_PASSAGE_TEST_EVIDENCE").expect("evidence"));
    assert!(runtime.is_absolute() && evidence.is_absolute());
    fs::create_dir(&evidence).unwrap();
    let (candidate, launch) = export_and_install(
        &fixture,
        &module,
        &entry,
        &runtime,
        VisualQualityTier::Medium,
    );
    let replay = NativeReplay {
        launch,
        evidence,
        work: fixture.root.clone(),
        module,
        keys: vec!["a".repeat(32), "b".repeat(32)],
    };
    let camp = route.source.to_string();
    let courtyard = route.destination.to_string();
    let (mut server, address, certificate) = replay.server("authority");
    let mut host = replay.client(
        "host",
        0,
        &address,
        &certificate,
        json!({
            (camp.clone()): replay.scene("host-camp", json!([
                {"type":"Capture","at_ms":10500}, {"type":"Exit","at_ms":14500}
            ]))
        }),
    );
    let mut guest = replay.client(
        "guest",
        1,
        &address,
        &certificate,
        json!({
            (camp.clone()): replay.scene("guest-camp", json!([
                {"type":"Pickup","at_ms":350}, {"type":"Talk","at_ms":1000},
                {"type":"ChooseDialogue","at_ms":1800,"choice":0},
                {"type":"MoveTo","at_ms":2450,"position_xz":[1.5,-2.0]},
                {"type":"Capture","at_ms":4100}, {"type":"Cross","at_ms":5000},
                {"type":"Exit","at_ms":11000}
            ])),
            (courtyard.clone()): replay.scene("guest-courtyard", json!([
                {"type":"Journal","at_ms":900,"index":1},
                {"type":"Capture","at_ms":1650},
                {"type":"Talk","at_ms":2300},
                {"type":"ChooseDialogue","at_ms":3100,"choice":0},
                {"type":"Exit","at_ms":4900}
            ]))
        }),
    );
    guest.finish();
    host.finish();
    let host = replay.report("host-camp");
    let departure = replay.report("guest-camp");
    let arrival = replay.report("guest-courtyard");
    assert_eq!(event(&departure, "pickup")["accepted"], true);
    assert_eq!(event(&departure, "passage")["inventory"], json!([0, 1]));
    // The guest can already be online in the host's first snapshot.
    assert_eq!(
        event(&host, "remote_offline")["remote"],
        json!([0.0, 0.0, 0.0])
    );
    assert_ne!(departure["pid"], arrival["pid"]);
    assert_eq!(arrival["identity"]["area"], courtyard);
    assert_eq!(event(&arrival, "join")["inventory"], json!([0, 1]));
    let entry = &event(&arrival, "campaign_quest")["campaign_quest"];
    assert_eq!(entry["area"], camp);
    assert_eq!(entry["name"], "Le jeton du camp");
    assert_eq!(entry["area_name"], "Camp des éclaireurs");
    assert_eq!(entry["status"], "active");
    assert!(event(&arrival, "join")["local"][1].as_f64().unwrap() > 5.0);
    let hand_over = event(&arrival, "dialogue_choice");
    assert_eq!(hand_over["accepted"], true);
    assert_eq!(hand_over["inventory"], json!([0, 0]));
    assert_eq!(hand_over["taken"], 0);

    let campaign = replay.work.join("campaign").join("authoring.json");
    let saved = read_json(&campaign);
    assert_eq!(
        saved["checkpoint"]["world"]["residence"],
        json!([camp, courtyard])
    );
    let [_, quest, _, _] = passage_quest();
    let sessions = &saved["checkpoint"]["world"]["sessions"];
    let origin = &sessions[&camp]["state"];
    let target = &sessions[&courtyard]["state"];
    assert_eq!(origin["quests"][quest.to_string()], "active");
    let [_, delivery, _, _] = delivery_quest();
    assert_eq!(target["quests"][delivery.to_string()], "completed");
    let transfer = &origin["inventory_transfers"][0]["transfer"];
    assert_eq!(target["inventory_transfers"][0]["transfer"], *transfer);
    assert_eq!(
        transfer["items"][EntityId::deterministic("coop-worlds/item").to_string()],
        1
    );
    assert_eq!(
        origin["actors"][transfer["departing_actor"].as_str().unwrap()]["inventory"],
        json!({})
    );
    assert_eq!(
        target["actors"][transfer["arriving_actor"].as_str().unwrap()]["inventory"],
        json!({})
    );
    server.stop();
    let (mut server, address, certificate) = replay.server("authority-restarted");
    let interrupted = interrupted_renderer(&replay, &address, &certificate, &camp, &courtyard);
    let mut guest = replay.client(
        "guest-restarted",
        1,
        &address,
        &certificate,
        json!({
            (camp.clone()): replay.scene("reconnect-camp", json!([{"type":"Exit","at_ms":9000}])),
            (courtyard.clone()): replay.scene("reconnect-courtyard", json!([
                {"type":"Journal","at_ms":800,"index":1},
                {"type":"Capture","at_ms":1600},
                {"type":"Talk","at_ms":2200},
                {"type":"ChooseDialogue","at_ms":3000,"choice":0},
                {"type":"Exit","at_ms":4100}
            ]))
        }),
    );
    guest.finish();
    let resumed = replay.report("reconnect-courtyard");
    assert_eq!(resumed["identity"]["area"], courtyard);
    assert_eq!(event(&resumed, "join")["inventory"], json!([0, 0]));
    assert_eq!(event(&resumed, "campaign_quest")["campaign_quest"], *entry);
    assert_eq!(event(&resumed, "exit")["inventory"], json!([0, 0]));
    assert!(
        !resumed["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["kind"] == "dialogue_choice" && event["accepted"] == true)
    );
    assert!(!replay.evidence.join("reconnect-camp.json").exists());
    server.stop();

    fs::write(
        replay.evidence.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "schema": "forge.gate8.graphical-zone-passage.v1",
        "runtime_sha256": replay.launch.executable_sha256,
        "application_sha256": candidate.application_sha256,
        "installer_sha256": candidate.installer_sha256,
        "installation_head_sha256": replay.launch.installation_head_sha256,
            "module_sha256": replay.module.package_sha256,
            "transport_manifest_sha256": replay.module.transport_manifest_sha256,
            "entry": camp, "destination": courtyard,
            "host_scene_pid": host["pid"], "guest_entry_pid": departure["pid"],
            "guest_destination_pid": arrival["pid"], "guest_resumed_pid": resumed["pid"],
            "interrupted_during_destination_load_pid": interrupted,
            "transferred_and_consumed_units": 1,
            "destination_quest_completed": true,
            "passed": true,
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
#[ignore = "Requires an exported module, a Release runtime and an interactive Windows desktop"]
fn installed_release_desktop_playtest() {
    let required = |name| std::env::var_os(name).unwrap_or_else(|| panic!("{name} is required"));
    let archive = PathBuf::from(required("FORGE_RELEASE_DESKTOP_MODULE"));
    let runtime = PathBuf::from(required("FORGE_PASSAGE_TEST_RUNTIME"));
    let evidence = PathBuf::from(required("FORGE_RELEASE_DESKTOP_EVIDENCE"));
    let driver = PathBuf::from(required("FORGE_RELEASE_DESKTOP_DRIVER"));
    let area = required("FORGE_RELEASE_DESKTOP_AREA")
        .to_str()
        .unwrap()
        .parse::<AreaId>()
        .unwrap();
    let expected = required("FORGE_RELEASE_DESKTOP_MODULE_SHA256");
    let sha = forge_delivery::file_hash(&archive).unwrap();
    assert_eq!(expected.to_str(), Some(sha.as_str()));

    let fixture = Fixture::new();
    let entry = load(&archive, area, Some(&fixture.root.join("source-cache"))).unwrap();
    let admitted = VerifiedGameModule::read_archive(&archive).unwrap();
    let module = ExportedModule {
        module_hash: None,
        module_id: admitted.module_id(),
        area_id: area,
        head_hash: entry.zone.head().content_hash().unwrap(),
        package_path: archive,
        source_root: entry.package_root.clone(),
        package_sha256: sha.parse().unwrap(),
        transport_manifest_sha256: admitted.transport_revision().to_string(),
    };
    let (candidate, launch) =
        export_and_install(&fixture, &module, &entry, &runtime, VisualQualityTier::Low);
    fs::create_dir(&evidence).unwrap();
    fs::write(
        evidence.join("installation.json"),
        forge_delivery::json(&json!({
            "candidate": candidate,
            "runtime_sha256": launch.executable_sha256,
            "installation_head_sha256": launch.installation_head_sha256,
            "module_manifest_sha256": launch.package_manifest_sha256,
        }))
        .unwrap(),
    )
    .unwrap();
    let work = fixture.root.join("production");
    fs::create_dir(&work).unwrap();
    let launch_path = work.join("launch.json");
    fs::write(&launch_path, forge_delivery::json(&launch).unwrap()).unwrap();
    let status = Command::new("python.exe")
        .args(["-B"])
        .arg(driver)
        .arg(launch_path)
        .arg(work)
        .arg(&evidence)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "Installed desktop playtest ended with {status}"
    );
}
