//! Same gameplay vocabulary as `first_loop`, with genuinely distinct local
//! quests. Both zones expose the same pickup ID to make double-spends visible.
use super::{
    FixtureIds, accept_quest, fixture, fixture_actors, fixture_dialogues, fixture_quests, id,
    pickup_seal, request, visible,
};
use forge_core::{AreaId, CommandId, ContentHash, Vec3, bytes_sha256, canonical_json_bytes};
use forge_gameplay::{
    Condition, DialogueEffect, GameAction, GameSession, GameplayError, QuestStatus,
    linked_solo::{Decision, Rules, Scope, Storage, is_linked_slot},
    native_storage::{GameStorage, ResumeRequestDisposition, StartIntent},
};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{self, Command},
};

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("forge-linked-{}-{label}", process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn slot(&self, rules: &Rules) -> PathBuf {
        self.0
            .join(rules.scope.module.to_string())
            .join(rules.scope.entry.to_string())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn route() -> (Rules, FixtureIds, FixtureIds) {
    let (from, a) = fixture();
    let b = FixtureIds {
        intendant: id("other/guardian"),
        quest: id("other/handover"),
        ..a
    };
    let mut to = from.clone();
    to.area_id = AreaId::deterministic("first-loop/other");
    to.actors = fixture_actors(&b);
    to.quests = fixture_quests(&b);
    to.dialogues = fixture_dialogues(&b);
    let scope = Scope {
        game: "example".into(),
        profile: "test".into(),
        campaign: "slot-1".into(),
        module: from.module_id,
        package_manifest_sha256: ContentHash::from_bytes([1; 32]),
        entry_archive_sha256: ContentHash::from_bytes([2; 32]),
        target_archive_sha256: ContentHash::from_bytes([3; 32]),
        entry: from.area_id,
        door: a.door,
        target: to.area_id,
        entry_head: ContentHash::from_bytes([4; 32]),
        target_head: ContentHash::from_bytes([5; 32]),
    };
    (
        Rules {
            from,
            to,
            scope,
            required_quest: None,
        },
        a,
        b,
    )
}

fn open_door(live: &mut GameSession, a: &FixtureIds) {
    let action = GameAction::SetDoor {
        object: a.door,
        open: true,
    };
    live.execute(
        &request("open", live.state().sequence, a.player, action),
        visible(),
    )
    .unwrap();
}

fn depart(live: &mut GameSession, a: &FixtureIds) {
    accept_quest(live, a);
    pickup_seal(live, a, "take");
    open_door(live, a);
}

fn deliver(target: &mut GameSession, b: &FixtureIds) {
    accept_quest(target, b);
    let action = GameAction::ChooseDialogue {
        speaker: b.intendant,
        node: b.active_node,
        choice: b.turn_in_choice,
    };
    target
        .execute(&request("hand-over", 1, b.player, action), visible())
        .unwrap();
}

fn snapshot(
    rules: &Rules,
    a: &FixtureIds,
    b: &FixtureIds,
    bytes: &[u8],
    balances: [u32; 2],
    status: QuestStatus,
) {
    let saved = rules.read(bytes).unwrap();
    let (entry, target) = saved.scenes();
    assert!(entry.state().objects[&a.seal_object].consumed);
    assert!(!target.state().objects[&b.seal_object].consumed);
    assert_eq!(entry.state().quests[&a.quest], QuestStatus::Active);
    assert_eq!(target.state().quests[&b.quest], status);
    assert_eq!(
        [entry, target].map(|s| s.state().actors[&a.player]
            .inventory
            .get(&a.seal_item)
            .copied()
            .unwrap_or_default()),
        balances
    );
    assert_eq!(
        entry.campaign_inventory_transfers().next(),
        target.campaign_inventory_transfers().next()
    );
    assert_eq!(
        entry.campaign_inventory_transfers().count(),
        usize::from(saved.recorded_command().is_some())
    );
}

#[test]
fn transferred_seal_unlocks_destination_choice_and_door_after_resume() {
    let (mut rules, a, b) = route();
    let choice = &mut rules.to.dialogues[0].nodes[0].choices[0];
    choice.condition = Condition::All {
        conditions: vec![
            choice.condition.clone(),
            Condition::HasItem {
                item: b.seal_item,
                quantity: 1,
            },
        ],
    };
    choice.effects.push(DialogueEffect::SetDoor {
        object: b.door,
        open: true,
    });

    // The destination alone cannot use the choice or open its door.
    let mut without = GameSession::new(rules.to.clone(), rules.scope.target_head).unwrap();
    let initial = without.state().clone();
    let accept = |game: &GameSession| {
        request(
            "destination-accept",
            game.state().sequence,
            b.player,
            GameAction::ChooseDialogue {
                speaker: b.intendant,
                node: b.intro_node,
                choice: b.accept_choice,
            },
        )
    };
    assert!(without.execute(&accept(&without), visible()).is_err());
    assert_eq!(without.state(), &initial);
    assert!(!without.state().objects[&b.door].open);

    let mut entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
    depart(&mut entry, &a);
    let origin = rules.checkpoint(entry).unwrap();
    let command = rules.prepare(&origin).unwrap();
    let Decision::Commit(arrival) = rules.plan(&origin, &command, |_, _| Ok(())).unwrap() else {
        panic!("expected passage")
    };
    let pair = rules.read(&arrival).unwrap();
    let mut target = pair.resident().clone();
    assert_eq!(target.state().actors[&b.player].inventory[&b.seal_item], 1);
    assert!(
        target
            .dialogue_view(b.player, b.intendant)
            .unwrap()
            .choices
            .iter()
            .any(|choice| choice.id == b.accept_choice)
    );
    target.execute(&accept(&target), visible()).unwrap();
    assert!(target.state().objects[&b.door].open);
    assert_eq!(target.state().quests[&b.quest], QuestStatus::Active);
    let journal = target.quest_journal_for(b.player);
    assert!(journal.iter().any(|entry| {
        entry.quest == b.quest && entry.status == QuestStatus::Active && !entry.text.is_empty()
    }));
    let dialogue = target.dialogue_view(b.player, b.intendant).unwrap();
    assert!(
        !dialogue
            .choices
            .iter()
            .any(|choice| choice.id == b.accept_choice)
    );
    let checkpoint = rules.checkpoint_live(&arrival, target).unwrap();
    let resumed = rules.read(&checkpoint).unwrap();
    let target = resumed.resident();
    assert!(target.state().objects[&b.door].open);
    assert_eq!(target.state().quests[&b.quest], QuestStatus::Active);
    assert_eq!(target.state().actors[&b.player].inventory[&b.seal_item], 1);
    assert_eq!(target.quest_journal_for(b.player), journal);
    assert_eq!(
        target.dialogue_view(b.player, b.intendant).unwrap(),
        dialogue
    );
}

// Optional, create-only evidence from this exact test, not a second save path.
fn capture(name: &str, bytes: &[u8]) {
    if let Some(output) = std::env::var_os("FORGE_TEST_SOLO_EVIDENCE") {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(Path::new(&output).join(name))
            .unwrap();
        file.write_all(bytes).unwrap();
        file.sync_all().unwrap();
    }
}

#[test]
fn live_origin_one_resident_green_path_and_repeated_confirmations() {
    let root = Sandbox::new("journey");
    let (rules, a, b) = route();
    let path = root.slot(&rules).join("authoring.json");
    let (mut slot, mut live) = Storage::open(&root.0, &rules, StartIntent::Fresh).unwrap();
    let first = slot.save(&live).unwrap();
    let stale = live.clone();
    depart(&mut live, &a);
    let cmd = slot.prepare(&live).unwrap();
    let origin = fs::read(&path).unwrap();
    assert_ne!(first, cmd.expected);
    assert_eq!(cmd.expected, bytes_sha256(&origin));
    assert_eq!(cmd.after_action, 3);
    assert_eq!(cmd, rules.prepare(&origin).unwrap());
    assert!(slot.save(&stale).is_err());
    assert!(Storage::open_existing(&root.0, &rules).is_err());
    assert!(
        slot.commit(&cmd, |_, _| Err(GameplayError::ActionRefused(
            "blocked".into()
        )))
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), origin);
    let arriving = slot
        .commit(&cmd, |entry, target| {
            assert_eq!(entry.state(), live.state());
            assert_eq!(target.state().actors[&b.player].position, Vec3::ZERO);
            Ok(())
        })
        .unwrap();
    assert_eq!(arriving.document().area_id, rules.scope.target);
    let arrival = fs::read(&path).unwrap();
    let hash = bytes_sha256(&arrival);
    assert_eq!(slot.hash(), Some(hash));
    assert!(slot.save(&live).is_err());
    assert!(slot.prepare(&arriving).is_err());
    assert!(arriving.save_bytes().is_err());
    assert!(arriving.save_cooperative_bytes().is_err());
    assert_eq!(
        slot.commit(&cmd, |_, _| panic!("retry admission"))
            .unwrap()
            .state(),
        arriving.state()
    );
    assert_eq!(fs::read(&path).unwrap(), arrival);
    drop(slot);

    assert!(Storage::reopen(&root.0, &rules, first).is_err());
    let (mut slot, mut target) = Storage::reopen(&root.0, &rules, hash).unwrap();
    deliver(&mut target, &b);
    slot.save(&target).unwrap();
    let completed = fs::read(&path).unwrap();
    let reloaded = rules.read(&completed).unwrap();
    assert_eq!(reloaded.recorded_command(), Some(&cmd));
    assert_eq!(
        slot.commit(reloaded.recorded_command().unwrap(), |_, _| panic!(
            "already delivered"
        ))
        .unwrap()
        .state(),
        target.state()
    );
    assert_eq!(fs::read(&path).unwrap(), completed);
    assert!(
        !root
            .0
            .join(rules.scope.module.to_string())
            .join(rules.scope.target.to_string())
            .exists()
    );
    drop(slot);

    assert_eq!(
        is_linked_slot(&root.0, rules.scope.module, rules.scope.entry).unwrap(),
        Some(true)
    );
    snapshot(&rules, &a, &b, &origin, [1, 0], QuestStatus::Available);
    snapshot(&rules, &a, &b, &arrival, [0, 1], QuestStatus::Available);
    snapshot(&rules, &a, &b, &completed, [0, 0], QuestStatus::Completed);
    capture(
        "ids.json",
        &canonical_json_bytes(&json!({
            "owner": rules.scope, "actor":a.player, "enemy":b.guard, "guide":a.intendant,
            "guard":b.intendant, "item":a.seal_item, "pickup":a.seal_object,
            "quest_entry":a.quest, "quest_target":b.quest, "spawn_target":[0,0,0]
        }))
        .unwrap(),
    );
    capture("origin.json", &origin);
    capture("arrival.json", &arrival);
    capture("completed.json", &completed);
}

fn recompute_key(order: &Value) -> Value {
    let mut material = order.clone();
    material.as_object_mut().unwrap().remove("id");
    material["domain"] = json!("forge.solo-linked.passage");
    material["version"] = json!(1);
    json!(CommandId::deterministic(
        canonical_json_bytes(&material).unwrap()
    ))
}

#[test]
fn command_key_scope_reconstruction_and_record_are_all_required() {
    let (rules, a, _) = route();
    let mut entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
    depart(&mut entry, &a);
    let bytes = rules.checkpoint(entry.clone()).unwrap();
    let cmd = rules.prepare(&bytes).unwrap();
    let Decision::Commit(arrival) = rules.plan(&bytes, &cmd, |_, _| Ok(())).unwrap() else {
        panic!("no crossing")
    };
    let frame: Value = serde_json::from_slice(&arrival).unwrap();
    assert_eq!(json!(cmd.id), recompute_key(&frame["receipt"]["command"]));
    for (field, wrong) in [
        ("/version", json!(2)),
        ("/schema", json!("forge.probe.solo-linked")),
        ("/resident", json!(rules.scope.entry)),
        ("/owner/profile", json!("other")),
        ("/owner/game", json!("other")),
        ("/owner/campaign", json!("other")),
        (
            "/owner/package_manifest_sha256",
            json!(rules.scope.entry_head),
        ),
        ("/owner/entry_archive_sha256", json!(rules.scope.entry_head)),
        (
            "/owner/target_archive_sha256",
            json!(rules.scope.entry_head),
        ),
        ("/owner/entry_head", json!(rules.scope.target_head)),
        ("/owner/target_head", json!(rules.scope.entry_head)),
        ("/receipt/transfer/sequence", json!(2)),
        ("/receipt/transfer", Value::Null),
        ("/zones/1/schema", json!("forge.game-save")),
        ("/zones/0/state/sequence", json!(0)),
    ] {
        let mut changed = frame.clone();
        *changed.pointer_mut(field).unwrap() = wrong;
        assert!(
            rules
                .read(&canonical_json_bytes(&changed).unwrap())
                .is_err(),
            "{field}"
        );
    }
    for (field, wrong) in [
        ("/id", json!(CommandId::deterministic("another"))),
        ("/actor", json!(a.guard)),
        ("/after_action", json!(2)),
        ("/passage", json!(2)),
        ("/scope/door", json!(a.support)),
        ("/scope/module", json!(a.support)),
        ("/scope/entry", json!(rules.scope.target)),
        ("/scope/target", json!(rules.scope.entry)),
        ("/expected", json!(bytes_sha256(b"alien"))),
    ] {
        let mut changed = frame.clone();
        let order = &mut changed["receipt"]["command"];
        *order.pointer_mut(field).unwrap() = wrong;
        let foreign = serde_json::from_value(order.clone()).unwrap();
        for checkpoint in [&bytes, &arrival] {
            assert!(
                rules
                    .plan(checkpoint, &foreign, |_, _| panic!("untrusted command"))
                    .is_err()
            );
        }
        assert!(
            rules
                .read(&canonical_json_bytes(&changed).unwrap())
                .is_err()
        );
        if field != "/id" {
            // Merely recomputing a valid UUID does not satisfy the external pins
            // or reconstruct the original, byte-exact origin.
            let order = &mut changed["receipt"]["command"];
            order["id"] = recompute_key(order);
            let forged = serde_json::from_value(order.clone()).unwrap();
            assert!(
                rules
                    .plan(&bytes, &forged, |_, _| panic!("forgery accepted"))
                    .is_err()
            );
            assert!(
                rules
                    .read(&canonical_json_bytes(&changed).unwrap())
                    .is_err(),
                "{field}"
            );
        }
    }
    entry
        .observe_position(a.player, Vec3::new(1.0, 0.0, 0.0))
        .unwrap();
    let newer = rules.checkpoint(entry).unwrap();
    assert!(
        rules
            .plan(&newer, &cmd, |_, _| panic!("stale revision"))
            .is_err()
    );
    let mut changed = rules.clone();
    changed.scope.profile.push('x');
    assert!(changed.read(&arrival).is_err());
}

#[test]
fn closed_door_range_and_incompatible_bag_fail_closed() {
    let (mut rules, a, _) = route();
    let mut entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
    assert!(
        rules
            .prepare(&rules.checkpoint(entry.clone()).unwrap())
            .is_err()
    );
    open_door(&mut entry, &a);
    let empty = rules.checkpoint(entry.clone()).unwrap();
    let cmd = rules.prepare(&empty).unwrap();
    let Decision::Commit(arrival) = rules.plan(&empty, &cmd, |_, _| Ok(())).unwrap() else {
        panic!()
    };
    assert!(
        rules
            .read(&arrival)
            .unwrap()
            .resident()
            .campaign_inventory_transfers()
            .next()
            .is_none()
    );
    entry
        .observe_position(a.player, Vec3::new(30.0, 0.0, 0.0))
        .unwrap();
    assert!(rules.prepare(&rules.checkpoint(entry).unwrap()).is_err());
    let mut entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
    depart(&mut entry, &a);
    rules.to.items[0].max_stack += 1;
    let origin = rules.checkpoint(entry).unwrap();
    let cmd = rules.prepare(&origin).unwrap();
    assert!(rules.plan(&origin, &cmd, |_, _| Ok(())).is_err());
    assert_eq!(
        rules.read(&origin).unwrap().resident().state().actors[&a.player].inventory[&a.seal_item],
        1
    );
}

#[test]
fn stale_writer_and_foreign_resume_request_do_not_overwrite_either_revision() {
    let root = Sandbox::new("conflict");
    let (rules, a, _) = route();
    let path = root.slot(&rules).join("authoring.json");
    let (mut slot, mut live) = Storage::open(&root.0, &rules, StartIntent::Fresh).unwrap();
    let earlier = rules.checkpoint(live.clone()).unwrap();
    depart(&mut live, &a);
    let cmd = slot.prepare(&live).unwrap();
    // Simulate an out-of-protocol writer during admission, after validation.
    assert!(
        slot.commit(&cmd, |_, _| {
            fs::write(&path, &earlier).unwrap();
            Ok(())
        })
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), earlier);
    assert!(!root.slot(&rules).join("authoring.pending").exists());
    assert!(slot.save(&live).is_err());
    assert!(slot.request_pinned_resume(cmd.expected).is_err());
    drop(slot);
    assert!(Storage::reopen(&root.0, &rules, bytes_sha256(&earlier)).is_err());

    let mut current = Storage::open_existing(&root.0, &rules).unwrap().unwrap();
    assert!(current.request_pinned_resume(cmd.expected).is_err());
    let hash = current.hash().unwrap();
    assert_eq!(
        current.request_pinned_resume(hash).unwrap(),
        ResumeRequestDisposition::Created
    );
    drop(current);
    let mut other = Storage::open_existing(&root.0, &rules).unwrap().unwrap();
    assert_eq!(
        other.request_pinned_resume(hash).unwrap(),
        ResumeRequestDisposition::Existing
    );
    assert!(other.cancel_resume().is_err());
    assert!(other.save(&live).is_err());
    drop(other);
    let pending = root.slot(&rules).join("resume.json");
    let before = fs::read(&pending).unwrap();
    assert!(Storage::open(&root.0, &rules, StartIntent::Resume(cmd.expected)).is_err());
    assert_eq!(fs::read(&pending).unwrap(), before);
    let (mut owner, _) = Storage::open(&root.0, &rules, StartIntent::Resume(hash)).unwrap();
    fs::write(&pending, b"{}").unwrap();
    assert!(owner.consume_resume_request().is_err());
    assert_eq!(fs::read(&pending).unwrap(), b"{}");
}

#[test]
fn legacy_solo_and_coop_remain_separate_and_byte_exact() {
    let root = Sandbox::new("mono");
    let (rules, a, _) = route();
    let source = rules.scope.entry_head;
    let mut live = GameSession::new(rules.from.clone(), source).unwrap();
    depart(&mut live, &a);
    let bytes = live.save_bytes().unwrap();
    let coop = GameSession::new_cooperative(
        rules.from.clone(),
        source,
        id("guest"),
        Vec3::new(0.0, 0.0, 1.0),
    )
    .unwrap();
    let coop_bytes = coop.save_cooperative_bytes().unwrap();
    assert_eq!(
        coop.clone()
            .resume_cooperative(&coop_bytes)
            .unwrap()
            .save_cooperative_bytes()
            .unwrap(),
        coop_bytes
    );
    let linked = rules.checkpoint(live.clone()).unwrap();
    assert!(rules.read(&bytes).is_err() && rules.read(&coop_bytes).is_err());
    assert!(coop.resume_cooperative(&linked).is_err());
    assert!(GameSession::resume(rules.from.clone(), source, &linked, true).is_err());
    let mut target = GameSession::new(rules.to.clone(), rules.scope.target_head).unwrap();
    assert!(
        live.carry_campaign_inventory_to(&mut target, a.player, a.player, 1)
            .is_err()
    );
    let mut old = GameStorage::open(&root.0, &rules.from).unwrap();
    old.save(&bytes).unwrap();
    drop(old);
    assert_eq!(
        is_linked_slot(&root.0, rules.scope.module, rules.scope.entry).unwrap(),
        Some(false)
    );
    assert!(Storage::open_existing(&root.0, &rules).is_err());
    assert!(Storage::open(&root.0, &rules, StartIntent::Fresh).is_err());
    assert!(Storage::open(&root.0, &rules, StartIntent::Legacy).is_err());
    let mut old = GameStorage::open_existing(&root.0, &rules.from)
        .unwrap()
        .unwrap();
    let pin = old
        .resume_candidate(&rules.from, source, false)
        .unwrap()
        .unwrap();
    assert_eq!(pin, bytes_sha256(&bytes));
    old.request_pinned_resume(&rules.from, source, false, pin)
        .unwrap();
    drop(old);
    assert!(Storage::open(&root.0, &rules, StartIntent::Resume(pin)).is_err());
    let mut old = GameStorage::open_existing(&root.0, &rules.from)
        .unwrap()
        .unwrap();
    let (restored, edits) = old
        .requested_resume_with_intent(&rules.from, StartIntent::Resume(pin))
        .unwrap();
    assert_eq!(restored.as_ref(), Some(&bytes));
    assert!(!edits);
    old.consume_resume_request().unwrap();
    assert_eq!(
        GameSession::resume(rules.from.clone(), source, &bytes, false)
            .unwrap()
            .save_bytes()
            .unwrap(),
        bytes
    );
    drop(old);

    let other = Sandbox::new("linked");
    let (mut campaign, _) = Storage::open(&other.0, &rules, StartIntent::Fresh).unwrap();
    campaign.save(&live).unwrap();
    drop(campaign);
    let mut mono = GameStorage::open(&other.0, &rules.from).unwrap();
    assert!(mono.save(&bytes).is_err());
    assert_eq!(
        fs::read(other.slot(&rules).join("authoring.json")).unwrap(),
        linked
    );
}

// The child uses the actual lock, F5-equivalent and commit APIs. Before the
// replacement, reproduce the flushed-but-unrenamed filesystem boundary with a
// create-only staging file. Exit without running destructors in both cases.
fn interrupted_child(parent: u32, stop: &str) -> ! {
    let root = std::env::temp_dir().join(format!("forge-linked-{parent}-{stop}"));
    let (rules, a, _) = route();
    let (mut slot, mut live) = Storage::open(&root, &rules, StartIntent::Fresh).unwrap();
    depart(&mut live, &a);
    let cmd = slot.prepare(&live).unwrap();
    if stop == "before" {
        let path = root
            .join(rules.scope.module.to_string())
            .join(rules.scope.entry.to_string());
        let origin = fs::read(path.join("authoring.json")).unwrap();
        let Decision::Commit(candidate) = rules.plan(&origin, &cmd, |_, _| Ok(())).unwrap() else {
            panic!()
        };
        let mut stage = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path.join("authoring.pending"))
            .unwrap();
        stage.write_all(&candidate).unwrap();
        stage.sync_all().unwrap();
        process::exit(76);
    }
    slot.commit(&cmd, |_, _| Ok(())).unwrap();
    process::exit(77);
}

fn failed_archive_then_retry(
    root: &Sandbox,
    rules: &Rules,
    pin: ContentHash,
) -> (Storage, GameSession) {
    let path = root.slot(rules);
    let request = path.join("resume.json");
    let staging = path.join("authoring.pending");
    let pending = fs::read(&staging).unwrap();
    let request_bytes = fs::read(&request).unwrap();
    let committed = fs::read(path.join("authoring.json")).unwrap();
    let stem = format!("interrupted-{}", bytes_sha256(&pending));
    assert_ne!(bytes_sha256(&pending), pin);
    assert!(Storage::open(&root.0, rules, StartIntent::Legacy).is_err());
    assert!(Storage::open(&root.0, rules, StartIntent::Resume(bytes_sha256(&pending))).is_err());
    // Refuse to overwrite any existing archive on recovery.
    fs::create_dir(path.join(&stem)).unwrap();
    for index in 1..32 {
        fs::create_dir(path.join(format!("{stem}-{index}"))).unwrap();
    }
    assert!(Storage::open(&root.0, rules, StartIntent::Resume(pin)).is_err());
    assert_eq!(fs::read(&request).unwrap(), request_bytes);
    assert_eq!(fs::read(&staging).unwrap(), pending);
    assert_eq!(fs::read(path.join("authoring.json")).unwrap(), committed);
    fs::rename(path.join(&stem), path.join("preserved")).unwrap();
    let result = Storage::open(&root.0, rules, StartIntent::Resume(pin)).unwrap();
    assert_eq!(
        fs::read(path.join(stem).join("authoring.pending")).unwrap(),
        pending
    );
    assert_eq!(fs::read(&request).unwrap(), request_bytes);
    assert_eq!(fs::read(path.join("authoring.json")).unwrap(), committed);
    assert!(!staging.exists());
    result
}

#[test]
fn interruption_on_both_sides_of_replace_resumes_one_committed_scene() {
    if let Ok(value) = std::env::var("FORGE_TEST_SOLO_INTERRUPT") {
        let (pid, stop) = value.split_once(':').unwrap();
        assert!(matches!(stop, "before" | "after"));
        interrupted_child(pid.parse().unwrap(), stop);
    }
    let (rules, a, b) = route();
    for (stop, code) in [("before", 76), ("after", 77)] {
        let root = Sandbox::new(stop);
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "linked_solo::interruption_on_both_sides_of_replace_resumes_one_committed_scene",
            ])
            .env(
                "FORGE_TEST_SOLO_INTERRUPT",
                format!("{}:{stop}", process::id()),
            )
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(code));
        let path = root.slot(&rules);
        let origin_or_arrival = fs::read(path.join("authoring.json")).unwrap();
        let pin = bytes_sha256(&origin_or_arrival);
        assert!(Storage::open(&root.0, &rules, StartIntent::Resume(pin)).is_err());
        assert!(Storage::open(&root.0, &rules, StartIntent::Fresh).is_err());
        let mut inspected = Storage::open_existing(&root.0, &rules).unwrap().unwrap();
        assert_eq!(inspected.hash(), Some(pin));
        inspected.request_pinned_resume(pin).unwrap();
        drop(inspected);
        let (mut slot, active) = if stop == "before" {
            failed_archive_then_retry(&root, &rules, pin)
        } else {
            Storage::open(&root.0, &rules, StartIntent::Resume(pin)).unwrap()
        };
        slot.consume_resume_request().unwrap();
        assert!(!path.join("resume.json").exists());
        let state = rules.read(&origin_or_arrival).unwrap();
        if stop == "before" {
            assert_eq!(active.document().area_id, rules.scope.entry);
            assert!(state.recorded_command().is_none());
            let order = slot.prepare(&active).unwrap();
            slot.commit(&order, |_, _| Ok(())).unwrap();
        } else {
            assert_eq!(active.document().area_id, rules.scope.target);
            slot.commit(state.recorded_command().unwrap(), |_, _| {
                panic!("duplicate")
            })
            .unwrap();
            assert_eq!(slot.hash(), Some(pin));
        }
        let bytes = fs::read(path.join("authoring.json")).unwrap();
        snapshot(&rules, &a, &b, &bytes, [0, 1], QuestStatus::Available);
    }
}

#[test]
fn source_quest_blocks_open_door_before_transfer_in_both_protocols() {
    use forge_gameplay::linked_solo_v2::{DecisionV2, RulesV2};
    let (mut forward, a, b) = route();
    forward.required_quest = Some(a.quest);
    let mut origin = GameSession::new(forward.from.clone(), forward.scope.entry_head).unwrap();
    depart(&mut origin, &a); // door is physically open; quest is only active
    assert_eq!(
        origin.quest_status_for(a.player, a.quest),
        Some(QuestStatus::Active)
    );
    let before_v1 = forward.checkpoint(origin.clone()).unwrap();
    assert!(forward.prepare(&before_v1).is_err());
    let v2 = RulesV2 {
        forward: forward.clone(),
        return_door: b.door,
        return_required_quest: Some(b.quest),
        arrivals: [None, None],
    };
    let before_v2 = v2.checkpoint(origin.clone()).unwrap();
    assert!(v2.prepare(&before_v2).is_err());
    assert_eq!(
        v2.read(&before_v2).unwrap().resident().state(),
        origin.state()
    );
    let completion = GameAction::ChooseDialogue {
        speaker: a.intendant,
        node: a.active_node,
        choice: a.turn_in_choice,
    };
    origin
        .execute(
            &request(
                "source-complete",
                origin.state().sequence,
                a.player,
                completion,
            ),
            visible(),
        )
        .unwrap();
    assert_eq!(
        origin.quest_status_for(a.player, a.quest),
        Some(QuestStatus::Completed)
    );
    let ready_v1 = forward.checkpoint_live(&before_v1, origin.clone()).unwrap();
    let order_v1 = forward.prepare(&ready_v1).unwrap();
    assert!(matches!(
        forward.plan(&ready_v1, &order_v1, |_, _| Ok(())).unwrap(),
        Decision::Commit(_)
    ));
    let ready_v2 = v2.checkpoint_live(&before_v2, origin).unwrap();
    let order_v2 = v2.prepare(&ready_v2).unwrap();
    let DecisionV2::Commit(arrived) = v2.plan(&ready_v2, &order_v2, |_, _| Ok(())).unwrap() else {
        panic!("expected passage")
    };
    let mut target = v2.read(&arrived).unwrap().resident().clone();
    open_door(&mut target, &b);
    let return_checkpoint = v2.checkpoint_live(&arrived, target.clone()).unwrap();
    assert!(v2.prepare(&return_checkpoint).is_err());
    assert_eq!(
        v2.read(&return_checkpoint).unwrap().resident().state(),
        target.state()
    );
}

#[test]
fn v2_roundtrip_resumes_resident_and_rejects_blocked_arrival() {
    use forge_gameplay::linked_solo_v2::{DecisionV2, RulesV2};
    let (mut forward, a, b) = route();
    for document in [&mut forward.from, &mut forward.to] {
        let item = document
            .items
            .iter_mut()
            .find(|item| item.id == a.seal_item)
            .unwrap();
        item.rules = Some(forge_gameplay::ItemRules {
            version: 1,
            equipment: Some(forge_gameplay::EquipmentDefinition {
                slot: forge_gameplay::EquipmentSlot::Accessory,
                attack_protection_bonus: 2,
                required_ability: None,
            }),
            unit_price: None,
        });
    }
    let rules = RulesV2 {
        forward,
        return_door: b.door,
        return_required_quest: None,
        arrivals: [None, None],
    };
    let mut origin =
        GameSession::new(rules.forward.from.clone(), rules.forward.scope.entry_head).unwrap();
    depart(&mut origin, &a);
    let equip = GameAction::SetEquipment {
        slot: forge_gameplay::EquipmentSlot::Accessory,
        item: Some(a.seal_item),
    };
    origin
        .execute(
            &request("wear", origin.state().sequence, a.player, equip),
            visible(),
        )
        .unwrap();
    let before = rules.checkpoint(origin).unwrap();
    let legacy_v2: serde_json::Value = serde_json::from_slice(&before).unwrap();
    assert!(legacy_v2.get("arrivals").is_none());
    assert!(legacy_v2.get("facing_millidegrees").is_none());
    let command = rules.prepare(&before).unwrap();
    assert!(
        rules
            .plan(&before, &command, |_, _| Err(GameplayError::ActionRefused(
                "blocked".into()
            )))
            .is_err()
    );
    assert_eq!(
        rules.read(&before).unwrap().resident().document().area_id,
        rules.forward.scope.entry
    );
    let DecisionV2::Commit(first) = rules.plan(&before, &command, |_, _| Ok(())).unwrap() else {
        panic!("expected passage");
    };
    assert!(matches!(
        rules
            .plan(&first, &command, |_, _| panic!(
                "duplicate must not readmit"
            ))
            .unwrap(),
        DecisionV2::Duplicate
    ));
    let mut target = rules.read(&first).unwrap().resident().clone();
    open_door(&mut target, &b);
    let resumed = rules.checkpoint_live(&first, target).unwrap();
    let return_command = rules.prepare(&resumed).unwrap();
    let DecisionV2::Commit(returned) = rules
        .plan(&resumed, &return_command, |_, _| Ok(()))
        .unwrap()
    else {
        panic!("expected return");
    };
    let resident = rules.read(&returned).unwrap();
    assert_eq!(
        resident.resident().document().area_id,
        rules.forward.scope.entry
    );
    assert_eq!(
        resident.resident().state().actors[&a.player].inventory[&a.seal_item],
        1
    );
    assert_eq!(
        resident.resident().state().actors[&a.player]
            .equipped
            .get(&forge_gameplay::EquipmentSlot::Accessory),
        Some(&a.seal_item)
    );
    let mut tampered: serde_json::Value = serde_json::from_slice(&returned).unwrap();
    tampered["resident"] = serde_json::to_value(rules.forward.scope.target).unwrap();
    assert!(rules.read(&serde_json::to_vec(&tampered).unwrap()).is_err());
    verify_v2_compacted_history(&rules, returned, &a);
}

fn verify_v2_compacted_history(
    rules: &forge_gameplay::linked_solo_v2::RulesV2,
    returned: Vec<u8>,
    a: &FixtureIds,
) {
    use forge_gameplay::linked_solo_v2::DecisionV2;
    // Reconstruct the dormant scene and go beyond the former eight-passage bound.
    let mut current = returned;
    for _ in 0..10 {
        let next = rules.prepare(&current).unwrap();
        let DecisionV2::Commit(bytes) = rules.plan(&current, &next, |_, _| Ok(())).unwrap() else {
            panic!("expected passage");
        };
        current = bytes;
    }
    let frame: serde_json::Value = serde_json::from_slice(&current).unwrap();
    assert_eq!(frame["history"].as_array().unwrap().len(), 12);
    let resident = rules.read(&current).unwrap();
    assert_eq!(
        resident.resident().state().actors[&a.player]
            .equipped
            .get(&forge_gameplay::EquipmentSlot::Accessory),
        Some(&a.seal_item)
    );
}

#[test]
fn v2_admits_and_replays_the_explicit_arrival_pose() {
    use forge_gameplay::linked_solo_v2::{ArrivalV2, DecisionV2, RulesV2};
    let (forward, a, b) = route();
    let rules = RulesV2 {
        forward,
        return_door: b.door,
        return_required_quest: None,
        arrivals: [
            Some(ArrivalV2 {
                position_mm: [1200, 3400, -500],
                facing_millidegrees: 90000,
            }),
            Some(ArrivalV2 {
                position_mm: [-2000, 1000, 3000],
                facing_millidegrees: -45000,
            }),
        ],
    };
    let mut origin =
        GameSession::new(rules.forward.from.clone(), rules.forward.scope.entry_head).unwrap();
    depart(&mut origin, &a);
    let before = rules.checkpoint(origin).unwrap();
    let command = rules.prepare(&before).unwrap();
    let expected = forge_core::Vec3::new(1.2, 3.4, -0.5);
    let candidate = rules.arrival_candidate(&before).unwrap();
    assert_eq!(candidate.document().area_id, rules.forward.scope.target);
    assert_eq!(candidate.state().actors[&b.player].position, expected);
    assert_eq!(
        rules.read(&before).unwrap().resident().document().area_id,
        rules.forward.scope.entry
    );
    assert!(
        rules
            .plan(&before, &command, |_, arrival| {
                assert_eq!(arrival.state().actors[&b.player].position, expected);
                Err(GameplayError::ActionRefused("blocked".into()))
            })
            .is_err()
    );
    let DecisionV2::Commit(bytes) = rules
        .plan(&before, &command, |_, arrival| {
            assert_eq!(arrival.state().actors[&b.player].position, expected);
            Ok(())
        })
        .unwrap()
    else {
        panic!("expected passage")
    };
    assert_eq!(
        rules.read(&bytes).unwrap().resident().state().actors[&b.player].position,
        expected
    );
    let returning = rules.arrival_candidate(&bytes).unwrap();
    assert_eq!(returning.document().area_id, rules.forward.scope.entry);
    assert_eq!(
        returning.state().actors[&a.player].position,
        forge_core::Vec3::new(-2.0, 1.0, 3.0)
    );
    assert_eq!(rules.arrival_facing_degrees(&bytes).unwrap(), Some(90.0));
    let target = rules.read(&bytes).unwrap().resident().clone();
    let saved = rules
        .checkpoint_live_with_facing(&bytes, target, Some(-32_000))
        .unwrap();
    assert_eq!(rules.arrival_facing_degrees(&saved).unwrap(), Some(-32.0));
    let mut altered = rules.clone();
    altered.arrivals[0].as_mut().unwrap().position_mm[0] += 1;
    assert!(altered.read(&bytes).is_err());
}

#[test]
fn v2_saved_camera_heading_survives_disk_reopen_and_invalid_is_atomic() {
    use forge_gameplay::linked_solo_v2::{RulesV2, StorageV2};
    let (forward, _, b) = route();
    let rules = RulesV2 {
        forward,
        return_door: b.door,
        return_required_quest: None,
        arrivals: [None, None],
    };
    let sandbox = Sandbox::new("v2-facing");
    let (mut slot, live) = StorageV2::open(&sandbox.0, &rules, StartIntent::Fresh).unwrap();
    let saved = slot.save_with_facing(&live, Some(91_250)).unwrap();
    assert_eq!(slot.arrival_facing_degrees().unwrap(), Some(91.25));
    assert!(slot.save_with_facing(&live, Some(360_001)).is_err());
    assert!(slot.unchanged(Some(saved)));
    drop(slot);
    let (slot, restored) = StorageV2::reopen(&sandbox.0, &rules, saved).unwrap();
    assert_eq!(slot.arrival_facing_degrees().unwrap(), Some(91.25));
    assert_eq!(restored.state(), live.state());
}

#[test]
fn v2_disk_checkpoint_resumes_then_returns_and_blocked_commit_is_atomic() {
    use forge_gameplay::linked_solo_v2::{RulesV2, StorageV2};
    let (forward, a, b) = route();
    let rules = RulesV2 {
        forward,
        return_door: b.door,
        return_required_quest: None,
        arrivals: [None, None],
    };
    let sandbox = Sandbox::new("v2-disk");
    let (mut slot, mut live) = StorageV2::open(&sandbox.0, &rules, StartIntent::Fresh).unwrap();
    let before = slot.save(&live).unwrap();
    depart(&mut live, &a);
    let command = slot.preview(&live, |_, _| Ok(())).unwrap();
    assert!(
        slot.commit_live(&live, &command, |_, _| Err(GameplayError::ActionRefused(
            "blocked".into()
        )))
        .is_err()
    );
    assert!(slot.unchanged(Some(before)));
    let target = slot.commit_live(&live, &command, |_, _| Ok(())).unwrap();
    assert_eq!(target.document().area_id, rules.forward.scope.target);
    let saved = slot.hash().unwrap();
    slot.request_resume().unwrap();
    assert!(slot.arrival_candidate(&target).is_err());
    drop(slot);
    let path = sandbox.slot(&rules.forward).join("authoring.json");
    let bytes = fs::read(&path).unwrap();
    assert!(Storage::open(&sandbox.0, &rules.forward, StartIntent::Resume(saved)).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let (mut slot, resumed) =
        StorageV2::open(&sandbox.0, &rules, StartIntent::Resume(saved)).unwrap();
    assert_eq!(resumed.state(), target.state());
    let request = sandbox.slot(&rules.forward).join("resume.json");
    let requested = fs::read(&request).unwrap();
    let candidate = slot.arrival_candidate(&resumed).unwrap();
    assert_eq!(candidate.document().area_id, rules.forward.scope.entry);
    assert!(slot.save(&resumed).is_err());
    assert!(slot.preview(&resumed, |_, _| Ok(())).is_err());
    assert_eq!(fs::read(&request).unwrap(), requested);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    drop(slot);
    let (mut slot, mut resumed) =
        StorageV2::open(&sandbox.0, &rules, StartIntent::Resume(saved)).unwrap();
    let mut altered = requested.clone();
    altered.push(b' ');
    fs::write(&request, &altered).unwrap();
    assert!(slot.arrival_candidate(&resumed).is_err());
    assert!(slot.consume_resume_request().is_err());
    assert_eq!(fs::read(&request).unwrap(), altered);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::write(&request, requested).unwrap();
    slot.arrival_candidate(&resumed).unwrap();
    slot.consume_resume_request().unwrap();
    assert!(!request.exists());
    open_door(&mut resumed, &b);
    let return_command = slot.preview(&resumed, |_, _| Ok(())).unwrap();
    let returned = slot
        .commit_live(&resumed, &return_command, |_, _| Ok(()))
        .unwrap();
    assert_eq!(returned.document().area_id, rules.forward.scope.entry);
    assert_eq!(
        returned.state().actors[&a.player].inventory[&a.seal_item],
        1
    );
    assert_eq!(slot.resident().unwrap().state(), returned.state());
}

fn define_exclusive_proofs(
    rules: &mut Rules,
    a: &FixtureIds,
    b: &FixtureIds,
) -> ([forge_core::EntityId; 2], [forge_core::EntityId; 2]) {
    use forge_gameplay::{
        DialogueChoice, NarrativeDefinition, QuestConsumption, QuestFlow, QuestScope, QuestSolution,
    };
    rules
        .from
        .actors
        .iter_mut()
        .find(|actor| actor.id == a.player)
        .unwrap()
        .inventory_capacity = 4;
    rules
        .to
        .actors
        .iter_mut()
        .find(|actor| actor.id == b.player)
        .unwrap()
        .inventory_capacity = 4;
    rules.from.quests[0].reward_item = None;
    rules.from.quests[0].reward_quantity = 0;
    let proofs = [a.seal_item, a.filler_item];
    let solutions = [id("proof/solution-a"), id("proof/solution-b")];
    let source_choices = [id("proof/source-a"), id("proof/source-b")];
    let target_choices = [id("proof/target-a"), id("proof/target-b")];
    rules.from.narrative = Some(NarrativeDefinition {
        version: 1,
        variables: vec![],
        quests: vec![QuestFlow {
            quest: a.quest,
            scope: QuestScope::Group,
            prerequisites: vec![],
            solutions: (0..2)
                .map(|i| QuestSolution {
                    id: solutions[i],
                    name: format!("Solution {i}"),
                    condition: Condition::HasItem {
                        item: proofs[i],
                        quantity: 1,
                    },
                    consume: vec![QuestConsumption {
                        item: proofs[i],
                        quantity: 1,
                    }],
                })
                .collect(),
            failure_condition: None,
            journal_available: "Disponible".into(),
            journal_active: "En cours".into(),
            journal_completed: "Terminée".into(),
            journal_failed: "Échec".into(),
        }],
    });
    rules.from.dialogues[0].nodes[1].choices = (0..2)
        .map(|i| DialogueChoice {
            id: source_choices[i],
            text: format!("Choix {i}"),
            condition: Condition::HasItem {
                item: proofs[i],
                quantity: 1,
            },
            effects: vec![DialogueEffect::CompleteQuestSolution {
                quest: a.quest,
                solution: solutions[i],
            }],
            next: None,
        })
        .collect();
    rules.to.dialogues[0].nodes[0].choices = (0..2)
        .map(|i| DialogueChoice {
            id: target_choices[i],
            text: format!("Indice {i}"),
            condition: Condition::All {
                conditions: vec![
                    Condition::HasItem {
                        item: proofs[i],
                        quantity: 1,
                    },
                    Condition::LacksItem {
                        item: proofs[1 - i],
                    },
                ],
            },
            effects: vec![DialogueEffect::AcceptQuest { quest: b.quest }],
            next: Some(b.active_node),
        })
        .collect();
    (source_choices, target_choices)
}

#[test]
fn exclusive_proofs_survive_passage_and_both_items_refuse_both_choices() {
    let (mut rules, a, b) = route();
    let (source_choices, target_choices) = define_exclusive_proofs(&mut rules, &a, &b);
    rules.from = rules
        .from
        .with_creator_configuration(rules.from.creator_configuration())
        .unwrap();
    for selected in [Some(0usize), Some(1usize), None] {
        let mut entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
        accept_quest(&mut entry, &a);
        pickup_seal(&mut entry, &a, "proof/take-a");
        entry
            .execute(
                &request(
                    "proof/take-b",
                    entry.state().sequence,
                    a.player,
                    GameAction::Pickup {
                        object: a.filler_object,
                    },
                ),
                visible(),
            )
            .unwrap();
        if let Some(selected) = selected {
            entry
                .execute(
                    &request(
                        "proof/choose",
                        entry.state().sequence,
                        a.player,
                        GameAction::ChooseDialogue {
                            speaker: a.intendant,
                            node: a.active_node,
                            choice: source_choices[selected],
                        },
                    ),
                    visible(),
                )
                .unwrap();
        }
        open_door(&mut entry, &a);
        let checkpoint = rules.checkpoint(entry).unwrap();
        let crossing = rules.prepare(&checkpoint).unwrap();
        let Decision::Commit(arrival) = rules.plan(&checkpoint, &crossing, |_, _| Ok(())).unwrap()
        else {
            panic!("expected passage")
        };
        let pair = rules.read(&arrival).unwrap();
        let target = pair.resident();
        let visible_choices = target.dialogue_view(b.player, b.intendant).unwrap().choices;
        for (i, choice) in target_choices.iter().enumerate() {
            assert_eq!(
                visible_choices.iter().any(|entry| entry.id == *choice),
                selected.is_some_and(|choice| choice != i)
            );
        }
        let saved = rules.checkpoint_live(&arrival, target.clone()).unwrap();
        let resumed = rules.read(&saved).unwrap();
        assert_eq!(
            resumed
                .resident()
                .dialogue_view(b.player, b.intendant)
                .unwrap()
                .choices,
            visible_choices
        );
    }
}

#[test]
fn linked_player_height_disagreement_refuses_before_creating_checkpoint() {
    let (mut rules, _, _) = route();
    let mut target = rules.to.simulation.clone().unwrap_or_default();
    target.player_body = Some(forge_gameplay::PlayerBodyProfile {
        version: 1,
        standing_height_m: 1.9,
    });
    rules.to = rules
        .to
        .with_simulation_definition(Some(target.clone()))
        .unwrap();
    let entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
    assert!(matches!(
        rules.checkpoint(entry),
        Err(forge_gameplay::GameplayError::IncompatibleSave(reason))
            if reason == "player height differs between linked zones"
    ));
    rules.from = rules.from.with_simulation_definition(Some(target)).unwrap();
    let entry = GameSession::new(rules.from.clone(), rules.scope.entry_head).unwrap();
    assert!(rules.checkpoint(entry).is_ok());
}
