//! Headless entry regression. The action observations are injected; the
//! export, Rapier spawn queries, save and scene preparation are real.
//! Installation admission is tested separately by the delivery backend.
use super::*;
use crate::module_game::{
    cooperative::{solo_test_package, solo_test_package_with_return},
    input::ModuleGameOptions,
    preflight,
};
use forge_core::{CommandId, bytes_sha256};
use forge_delivery::{
    manifest::{SOLO_PASSAGE_OPTION, SOLO_PASSAGE_RUNTIME_CONTRACT},
    module_builder::ExportedModule,
};
use forge_gameplay::{
    ActionObservation, ActorObservation, ActorRole, GameAction, GameRequest, ObjectKind,
    PhysicsFrame, QuestStatus,
};
use std::{ffi::OsString, fs};

fn args(exported: &ExportedModule, root: &Path) -> Vec<OsString> {
    let area = exported.area_id;
    assert_eq!(
        bytes_sha256(&fs::read(&exported.package_path).unwrap()),
        exported.package_sha256
    );
    let loaded =
        module_runtime::load(&exported.package_path, area, Some(&root.join("cache"))).unwrap();
    let saves = root
        .join("games")
        .join(loaded.manifest.project_id.to_string())
        .join("saves");
    vec![
        "--module".into(),
        loaded.package_root.into_os_string(),
        "--zone".into(),
        area.to_string().into(),
        "--cache".into(),
        root.join("cache").into_os_string(),
        "--save-root".into(),
        saves.into_os_string(),
        "--expected-head".into(),
        exported.head_hash.to_string().into(),
        "--expected-archive-sha256".into(),
        bytes_sha256(&loaded.archive).to_string().into(),
        "--expected-package-manifest-sha256".into(),
        exported.transport_manifest_sha256.clone().into(),
        SOLO_PASSAGE_OPTION.into(),
        SOLO_PASSAGE_RUNTIME_CONTRACT.into(),
        "--start-intent".into(),
        "fresh".into(),
    ]
}

// The private exports are data, not installed applications. Exercise the
// document resolver directly for scene tests; test the strict refusal separately.
fn fixture_rules(start: &PreparedModuleStart) -> Rules {
    let manifest = contract(start).unwrap().unwrap();
    installed_modules::linked_solo_rules(
        &start.loaded.package_root,
        &start.options.save_root,
        start.options.area_id,
        manifest,
    )
    .unwrap()
    .unwrap()
}

fn without_contract(arguments: &[OsString]) -> Vec<OsString> {
    let mut args = arguments.to_vec();
    let flag = args.iter().position(|v| v == SOLO_PASSAGE_OPTION).unwrap();
    args.drain(flag..flag + 2);
    args
}

#[test]
fn legacy_coop_selection_remains_monozone_and_cli_cannot_grant_a_route() {
    let (fixture, exported) = solo_test_package_with_return();
    let launch = args(&exported, &fixture.root.join("coop"));
    let legacy = preflight(without_contract(&launch), false, false).unwrap();
    assert_eq!(legacy.loaded.manifest.passages.len(), 2);
    assert!(rules(&legacy).unwrap().is_none());
    let requested = preflight(launch, false, false).unwrap();
    assert!(rules(&requested).is_err());
    let (fixture, exported) = solo_test_package(true);
    let mut launch = args(&exported, &fixture.root.join("solo"));
    let requested = preflight(launch.clone(), false, false).unwrap();
    assert!(contract(&requested).unwrap().is_some());
    assert!(rules(&requested).is_err()); // Not a verified installed application.
    let index = launch
        .iter()
        .position(|v| v == SOLO_PASSAGE_OPTION)
        .unwrap();
    launch[index + 1] = "unknown-contract".into();
    assert!(ModuleGameOptions::parse(launch).is_err());
}

#[test]
fn v2_export_admits_real_spawn_and_rejects_occupied_pose() {
    use forge_delivery::installed_modules::AdmittedSoloRoute;
    use forge_gameplay::linked_solo_v2::StorageV2;

    let (fixture, exported) = solo_test_package_with_return();
    let mut launch = args(&exported, &fixture.root.join("roundtrip"));
    let flag = launch
        .iter()
        .position(|v| v == SOLO_PASSAGE_OPTION)
        .unwrap();
    launch[flag + 1] = forge_delivery::manifest::SOLO_ROUNDTRIP_RUNTIME_CONTRACT.into();
    let mut start = preflight(launch, false, false).unwrap();
    let manifest = contract(&start).unwrap().unwrap();
    let Some(AdmittedSoloRoute::RoundTrip(route)) = installed_modules::linked_solo_route(
        &start.loaded.package_root,
        &start.options.save_root,
        start.options.area_id,
        manifest,
    )
    .unwrap() else {
        panic!("expected a reciprocal route")
    };
    let target = load_pinned_v2(
        &start.loaded.package_root,
        &route,
        route.forward.scope.target,
    )
    .unwrap();
    let fresh =
        GameSession::new(route.forward.to.clone(), route.forward.scope.target_head).unwrap();
    spawn::admit_saved_v2(&target, &fresh).unwrap();
    let mut occupied = fresh.clone();
    let actor = occupied.document().player;
    let guide = occupied
        .document()
        .actors
        .iter()
        .find(|a| a.role == ActorRole::Friendly)
        .unwrap()
        .position;
    occupied
        .advance_frame(&PhysicsFrame {
            source_hash: occupied.source_hash(),
            tick: occupied.state().tick + 1,
            simulation_step_ns: None,
            actors: vec![ActorObservation {
                actor,
                position: guide,
            }],
            objects: vec![],
            contacts: vec![],
            heat: vec![],
            danger: vec![],
        })
        .unwrap();
    assert_eq!(
        spawn::admit_saved_v2(&target, &occupied).unwrap_err(),
        "Le point d’arrivée est occupé."
    );
    assert_pre_admission_refuses_without_save(&target, &route, &fixture.root, guide);
    let prepared = prepare_v2(&mut start, route.clone(), None).unwrap();
    drop(prepared);
    let (mut slot, mut live) =
        StorageV2::open(&start.options.save_root, &route, StartIntent::Fresh).unwrap();
    let previous = slot.save(&live).unwrap();
    settle(&mut live, -0.65, 0.9);
    act(
        &mut live,
        GameAction::SetDoor {
            object: route.forward.scope.door,
            open: true,
        },
    );
    let order = slot
        .preview(&live, |_, arrival| {
            spawn::admit_saved_v2(&target, arrival).map_err(GameplayError::ActionRefused)
        })
        .unwrap();
    let arrival = slot
        .commit_live(&live, &order, |_, arrival| {
            spawn::admit_saved_v2(&target, arrival).map_err(GameplayError::ActionRefused)
        })
        .unwrap();
    assert_eq!(arrival.document().area_id, route.forward.scope.target);
    let committed = slot.hash().unwrap();
    assert_ne!(committed, previous);
    drop(slot);
    let resumed = prepare_v2(&mut start, route.clone(), Some(committed)).unwrap();
    assert_eq!(start.options.area_id, route.forward.scope.target);
    drop(resumed);
}

fn assert_pre_admission_refuses_without_save(
    target: &LoadedModuleZone,
    route: &forge_gameplay::linked_solo_v2::RulesV2,
    root: &std::path::Path,
    guide: forge_core::Vec3,
) {
    use forge_gameplay::linked_solo_v2::{ArrivalV2, StorageV2};
    let mut obstructed_route = route.clone();
    #[allow(clippy::cast_possible_truncation)]
    let blocked_mm = [guide.x, guide.y, guide.z].map(|value| (value * 1000.0).round() as i32);
    obstructed_route.arrivals[0] = Some(ArrivalV2 {
        position_mm: blocked_mm,
        facing_millidegrees: 0,
    });
    let (slot, source) = StorageV2::open(
        &root.join("blocked-before-offer"),
        &obstructed_route,
        StartIntent::Fresh,
    )
    .unwrap();
    assert!(
        pre_admit_door(target, &slot, &source, route.forward.scope.door)
            .unwrap()
            .is_none()
    );
    assert!(slot.hash().is_none());
}

#[test]
fn no_downgrade_of_a_linked_slot_or_conversion_of_a_legacy_save() {
    let (fixture, exported) = solo_test_package(true);
    let launch = args(&exported, &fixture.root.join("solo"));
    let active = preflight(launch.clone(), false, false).unwrap();
    let inactive = preflight(without_contract(&launch), false, false).unwrap();
    assert!(rules(&inactive).unwrap().is_none());
    let route = fixture_rules(&active);
    let root = &active.options.save_root;
    output::prepare(root, None, &active.loaded.package_root).unwrap();
    let (mut slot, fresh) = Storage::open(root, &route, StartIntent::Fresh).unwrap();
    let hash = slot.save(&fresh).unwrap();
    drop(slot);
    let path = root
        .join(route.scope.module.to_string())
        .join(route.scope.entry.to_string())
        .join("authoring.json");
    assert!(rules(&inactive).is_err());
    assert_eq!(bytes_sha256(&fs::read(&path).unwrap()), hash);
    for damaged in [
        br#"{"schema":"forge.solo-linked","version":1}"#.as_slice(),
        b"{",
    ] {
        fs::write(&path, damaged).unwrap();
        assert!(rules(&inactive).is_err());
        assert_eq!(fs::read(&path).unwrap(), damaged);
    }

    let args = args(&exported, &fixture.root.join("legacy"));
    let legacy = preflight(without_contract(&args), false, false).unwrap();
    let root = &legacy.options.save_root;
    output::prepare(root, None, &legacy.loaded.package_root).unwrap();
    let mut mono = forge_gameplay::native_storage::GameStorage::open(root, &route.from).unwrap();
    mono.save(&fresh.save_bytes().unwrap()).unwrap();
    drop(mono);
    assert!(rules(&legacy).unwrap().is_none());
    assert!(contract(&preflight(args, false, false).unwrap()).is_err());
}

#[test]
fn legacy_first_save_staging_is_neither_loaded_nor_replaced() {
    use forge_gameplay::native_storage::GameStorage;
    let (fixture, exported) = solo_test_package(true);
    let launch = args(&exported, &fixture.root.join("staging"));
    let active = preflight(launch.clone(), false, false).unwrap();
    let route = fixture_rules(&active);
    let mut args = without_contract(&launch);
    let fresh = preflight(args.clone(), false, false).unwrap();
    args.truncate(args.len() - 2); // remove --start-intent fresh
    let legacy = preflight(args, false, false).unwrap();
    assert_eq!(legacy.options.start_intent, StartIntent::Legacy);
    let root = &legacy.options.save_root;
    output::prepare(root, None, &legacy.loaded.package_root).unwrap();
    let directory = root
        .join(route.scope.module.to_string())
        .join(route.scope.entry.to_string());
    fs::create_dir_all(&directory).unwrap();
    let pending = directory.join("authoring.pending");
    let mut state = GameSession::new(route.from.clone(), route.scope.entry_head).unwrap();
    settle(&mut state, -0.65, 0.9);
    let bytes = state.save_bytes().unwrap();
    fs::write(&pending, &bytes).unwrap();
    assert!(rules(&legacy).unwrap().is_none());
    assert!(rules(&fresh).is_err());
    assert!(rules(&active).is_err());
    let prepared = PreparedNativeGameplay::from_archive(&legacy.loaded.archive, root, None)
        .unwrap()
        .unwrap();
    drop(prepared);
    let mut slot = GameStorage::open(root, &route.from).unwrap();
    assert!(rules(&legacy).is_err()); // owned by another reader
    assert_eq!(slot.requested_resume(&route.from).unwrap(), (None, false));
    assert!(slot.save(&bytes).is_err());
    drop(slot);
    assert_eq!(fs::read(&pending).unwrap(), bytes);
    let outdated = GameSession::new(route.from.clone(), bytes_sha256(b"old head")).unwrap();
    let mut broken: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    broken["state_hash"] = serde_json::json!(bytes_sha256(b"damaged state"));
    for bad in [
        route.checkpoint(state).unwrap(),
        outdated.save_bytes().unwrap(),
        serde_json::to_vec(&broken).unwrap(),
        b"{".to_vec(),
    ] {
        fs::write(&pending, &bad).unwrap();
        assert!(rules(&legacy).is_err());
        assert_eq!(fs::read(&pending).unwrap(), bad);
    }
    fs::write(&pending, &bytes).unwrap();
    fs::write(directory.join("resume.json"), b"{}").unwrap();
    assert!(rules(&legacy).is_err());
    assert_eq!(fs::read(&pending).unwrap(), bytes);
    assert!(!directory.join("authoring.json").exists());
}

fn act(session: &mut GameSession, action: GameAction) {
    let actor = session.document().player;
    let expected_sequence = session.state().sequence;
    let command_id = CommandId::deterministic(format!(
        "solo-test/{}/{expected_sequence}",
        session.source_hash()
    ));
    session
        .execute(
            &GameRequest {
                command_id,
                expected_sequence,
                actor,
                action,
            },
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: true,
                water_contact: false,
            },
        )
        .unwrap();
}

fn settle(session: &mut GameSession, z: f32, y: f32) {
    let actor = session.document().player;
    session
        .advance_frame(&PhysicsFrame {
            source_hash: session.source_hash(),
            tick: session.state().tick + 1,
            simulation_step_ns: None,
            actors: vec![ActorObservation {
                actor,
                position: forge_core::Vec3::new(0.0, y, z),
            }],
            objects: vec![],
            contacts: vec![],
            heat: vec![],
            danger: vec![],
        })
        .unwrap();
}

fn choose(session: &mut GameSession) {
    let doc = session.document();
    let speaker = doc
        .actors
        .iter()
        .find(|actor| actor.role == ActorRole::Friendly)
        .unwrap()
        .id;
    let view = session.dialogue_view(doc.player, speaker).unwrap();
    act(
        session,
        GameAction::ChooseDialogue {
            speaker,
            node: view.node,
            choice: view.choices[0].id,
        },
    );
}

fn snapshot(storage: &Storage, root: &Path, label: &str) {
    let directory = root.join(label);
    fs::create_dir(&directory).unwrap();
    storage.copy_committed_save(&directory).unwrap();
}

fn exercise(exported: &ExportedModule, root: &Path, clear: bool) {
    let launch = args(exported, root);
    let mut start = preflight(launch.clone(), false, false).unwrap();
    let route = fixture_rules(&start);
    let scope = &route.scope;
    let save_root = start.options.save_root.clone();
    let package = start.loaded.package_root.clone();
    let target = load_target(&package, scope).unwrap();
    let initial = GameSession::new(route.to.clone(), scope.target_head).unwrap();
    let clearance = spawn::admit(&target, &initial);
    println!(
        "transport={} entry={} arrival={} clearance={clearance:?}",
        scope.package_manifest_sha256, scope.entry, scope.target
    );
    if clear {
        clearance.unwrap();
    } else {
        assert_eq!(clearance.unwrap_err(), "Le point d’arrivée est occupé.");
    }
    let prepared = prepare(&mut start, route.clone(), None).unwrap();
    assert!(prepared.destination().get().is_none());
    drop(prepared);
    let (mut slot, mut live) = Storage::open(&save_root, &route, StartIntent::Fresh).unwrap();
    let old = slot.save(&live).unwrap();
    snapshot(&slot, root, "A-initial");
    settle(&mut live, -0.65, 0.9);
    choose(&mut live);
    let pickup = live
        .document()
        .objects
        .iter()
        .find(|p| matches!(p.kind, ObjectKind::Pickup { .. }))
        .unwrap()
        .id;
    act(&mut live, GameAction::Pickup { object: pickup });
    let enemy = live
        .document()
        .actors
        .iter()
        .find(|a| a.role == ActorRole::Enemy)
        .unwrap()
        .id;
    for _ in 0..2 {
        act(&mut live, GameAction::Attack { target: enemy });
    }
    assert_eq!(live.state().actors[&enemy].vitality, 0);
    assert!(prepare_cross(&package, &route, &mut slot, &live, scope.door).is_err());
    act(
        &mut live,
        GameAction::SetDoor {
            object: scope.door,
            open: true,
        },
    );
    assert_eq!(slot.hash(), Some(old));
    assert!(prepare_cross(&package, &route, &mut slot, &live, pickup).is_err());
    let mut far = live.clone();
    settle(&mut far, 10.0, 0.9);
    assert!(prepare_cross(&package, &route, &mut slot, &far, scope.door).is_err());
    assert_eq!(slot.hash(), Some(old));
    let attempt = prepare_cross(&package, &route, &mut slot, &live, scope.door);
    if !clear {
        assert!(attempt.is_err());
        assert_eq!(slot.hash(), Some(old));
        return;
    }
    let (order, arrival) = attempt.unwrap();
    assert_ne!(order.expected, old);
    assert_eq!(slot.hash(), Some(order.expected));
    assert_eq!(slot.resident().unwrap().state(), live.state());
    snapshot(&slot, root, "A-live");
    let committed = commit_cross(&arrival, &order, &mut slot, &live).unwrap();
    assert_eq!(slot.hash(), Some(committed));
    assert_eq!(
        commit_cross(&arrival, &order, &mut slot, &live).unwrap(),
        committed
    );
    snapshot(&slot, root, "B-arrival");
    drop(slot);
    assert!(Storage::reopen(&save_root, &route, order.expected).is_err());
    // Simulate the first renderer failing to hand over. A new launcher process
    // must find B immediately, without running a worker or resending the order.
    let mut fresh = preflight(launch.clone(), false, false).unwrap();
    assert!(prepare(&mut fresh, route.clone(), None).is_err());
    let mut saved = Storage::open_existing(&save_root, &route).unwrap().unwrap();
    saved.request_pinned_resume(committed).unwrap();
    drop(saved);
    let mut retry = launch.clone();
    *retry.last_mut().unwrap() = format!("resume:{committed}").into();
    let mut recovery = preflight(retry, false, false).unwrap();
    let admitted = fixture_rules(&recovery);
    let prepared = prepare(&mut recovery, admitted, None).unwrap();
    assert_eq!(recovery.options.area_id, scope.target);
    drop(prepared);
    assert!(Storage::reopen(&save_root, &route, committed).is_err());
    let (mut slot, _) = Storage::open(&save_root, &route, StartIntent::Resume(committed)).unwrap();
    slot.consume_resume_request().unwrap();
    assert_eq!(slot.hash(), Some(committed));
    drop(slot);
    check_arrival(launch, root, &route, committed, pickup);
}

fn check_arrival(
    mut launch: Vec<OsString>,
    root: &Path,
    route: &Rules,
    committed: ContentHash,
    pickup: EntityId,
) {
    let scope = &route.scope;
    let mut worker = preflight(launch.clone(), false, false).unwrap();
    let admitted = fixture_rules(&worker);
    let prepared = prepare(&mut worker, admitted, Some(committed)).unwrap();
    assert_eq!(worker.options.area_id, scope.target);
    assert_eq!(worker.options.expected_zone, Some(target_pins(scope)));
    assert_eq!(
        worker.loaded.zone.head().content_hash().unwrap(),
        scope.target_head
    );
    assert!(prepared.destination().get().is_none());
    drop(prepared);
    let save_root = &worker.options.save_root;
    let package = &worker.loaded.package_root;
    let (mut slot, mut resident) = Storage::reopen(save_root, route, committed).unwrap();
    let actor = resident.document().player;
    assert_eq!(
        resident.state().actors[&actor].position,
        route.to.actor(actor).unwrap().position
    );
    assert_eq!(
        resident.state().actors[&actor]
            .inventory
            .values()
            .sum::<u32>(),
        1
    );
    assert!(!resident.state().objects[&pickup].consumed);
    assert!(prepare_cross(package, route, &mut slot, &resident, scope.door).is_err());
    settle(&mut resident, 0.0, 5.9);
    choose(&mut resident);
    assert!(resident.state().actors[&actor].inventory.is_empty());
    assert!(!resident.state().objects[&pickup].consumed);
    assert!(
        resident
            .state()
            .quests
            .values()
            .any(|q| *q == QuestStatus::Completed)
    );
    let saved = slot.save(&resident).unwrap();
    snapshot(&slot, root, "B-delivered");
    slot.request_resume().unwrap();
    drop(slot);
    *launch.last_mut().unwrap() = format!("resume:{saved}").into();
    let mut resumed = preflight(launch, false, false).unwrap();
    let admitted = fixture_rules(&resumed);
    let prepared = prepare(&mut resumed, admitted, None).unwrap();
    assert_eq!(resumed.options.area_id, scope.target);
    drop(prepared); // Projection not yet ready: the request must remain unconsumed.
    let (mut slot, restored) = Storage::open(save_root, route, StartIntent::Resume(saved)).unwrap();
    assert_eq!(restored.state(), resident.state());
    slot.consume_resume_request().unwrap();
    snapshot(&slot, root, "B-restored");
}

#[test]
fn installed_door_requires_clearance_and_reloads_one_resident() {
    for clear in [false, true] {
        let (fixture, exported) = solo_test_package(clear);
        exercise(&exported, &fixture.root.join("solo"), clear);
    }
}

/// Load both exported candidates and run the actual Rapier spawn barrier.
#[test]
#[ignore = "requires FORGE_FORD_REPLAY_ROOT with clear.json and blocked.json"]
fn exported_ford_admission_distinguishes_clear_and_blocked_arrivals() {
    struct TestCache(std::path::PathBuf);
    impl Drop for TestCache {
        fn drop(&mut self) {
            let parent = std::env::temp_dir().canonicalize().unwrap();
            if self
                .0
                .canonicalize()
                .ok()
                .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
                .as_ref()
                == Some(&parent)
            {
                std::fs::remove_dir_all(&self.0).unwrap();
            }
        }
    }
    let root =
        std::path::PathBuf::from(std::env::var_os("FORGE_FORD_REPLAY_ROOT").expect("replay root"));
    let cache = std::env::temp_dir().join(format!("forge-ford-arrival-{}", std::process::id()));
    fs::create_dir(&cache).unwrap();
    let cache = TestCache(cache);
    for (name, blocked) in [("clear", false), ("blocked", true)] {
        let descriptor: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join(format!("{name}.json"))).unwrap()).unwrap();
        let filename = std::path::Path::new(descriptor["package"].as_str().unwrap());
        let mut components = filename.components();
        assert!(
            matches!(components.next(), Some(std::path::Component::Normal(_)))
                && components.next().is_none()
        );
        let package = root.join(filename);
        assert_eq!(
            bytes_sha256(&fs::read(&package).unwrap()).to_string(),
            descriptor["sha256"].as_str().unwrap()
        );
        let entry: forge_core::AreaId =
            serde_json::from_value(descriptor["entry_area"].clone()).unwrap();
        let first = module_runtime::load(&package, entry, Some(&cache.0)).unwrap();
        let link = first
            .manifest
            .passages
            .iter()
            .find(|link| link.source == entry)
            .unwrap();
        let arrival = link.arrival.expect("explicit arrival");
        assert_eq!(arrival.position_mm, [0, 1000, 0]);
        let target = module_runtime::load(&package, link.destination, Some(&cache.0)).unwrap();
        let document = target
            .zone
            .head()
            .corrections
            .gameplay
            .as_deref()
            .unwrap()
            .clone();
        let session =
            GameSession::new(document, target.zone.head().content_hash().unwrap()).unwrap();
        let player = session.state().actors[&session.document().player].position;
        assert_eq!(player, forge_core::Vec3::new(0.0, 1.0, 0.0));
        assert_ford_return(&first, entry, link.destination);
        let result = spawn::admit_saved_v2(&target, &session);
        if blocked {
            assert_eq!(result.unwrap_err(), "Le point d’arrivée est occupé.");
        } else {
            result.unwrap();
        }
    }
}

fn assert_ford_return(
    first: &LoadedModuleZone,
    entry: forge_core::AreaId,
    destination: forge_core::AreaId,
) {
    let reverse = first
        .manifest
        .passages
        .iter()
        .find(|passage| passage.source == destination && passage.destination == entry)
        .unwrap();
    let return_pose = reverse.arrival.expect("explicit return");
    assert_eq!(return_pose.position_mm, [20_000, 1000, -8000]);
    assert_eq!(return_pose.facing_millidegrees, 0);
    let source_document = first
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let mut returning =
        GameSession::new(source_document, first.zone.head().content_hash().unwrap()).unwrap();
    let player = returning.document().player;
    let return_position = forge_core::Vec3::new(20.0, 1.0, -8.0);
    returning.observe_position(player, return_position).unwrap();
    assert_eq!(returning.state().actors[&player].position, return_position);
    spawn::admit_saved_v2(first, &returning)
        .expect("return must have free support at authored level");
    let mut unsupported = returning.clone();
    unsupported
        .observe_position(player, forge_core::Vec3::new(20.0, 40.0, -8.0))
        .unwrap();
    assert_eq!(
        spawn::admit_saved_v2(first, &unsupported).unwrap_err(),
        "Le point d’arrivée est hors du terrain jouable."
    );
    let mut occupied_source = returning.clone();
    occupied_source
        .observe_position(player, forge_core::Vec3::new(1.0, 1.0, 0.0))
        .unwrap();
    assert_eq!(
        spawn::admit_saved_v2(first, &occupied_source).unwrap_err(),
        "Le point d’arrivée est occupé."
    );
}

/// Optional replay of explicitly provided private Studio exports. No project
/// assets or user paths are required by the ordinary regression above.
#[test]
#[ignore = "requires FORGE_SOLO_REPLAY with negative and positive export descriptors"]
fn private_studio_pair() {
    let root = std::path::PathBuf::from(std::env::var_os("FORGE_SOLO_REPLAY").unwrap());
    for (name, clear) in [("blocked", false), ("clear", true)] {
        let descriptor = fs::read(root.join(format!("{name}.json"))).unwrap();
        let exported: ExportedModule = serde_json::from_slice(&descriptor).unwrap();
        let profile = root.join(name);
        fs::create_dir(&profile).unwrap();
        exercise(&exported, &profile, clear);
    }
}
