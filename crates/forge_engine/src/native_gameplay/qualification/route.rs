//! A bounded multi-scene replay selects the same visible offer as a player.
//! The parent chooses only the leg index. The installed package and the locked
//! save remain the sole authorities for the scene, pose and persistence.
use super::super::{
    NativeGameplayUi,
    observations::ObservationSink,
    presentation,
    solo_passage::{DoorRequest, PassageIssue, PassageWindow},
    storage::GameStorage,
};
use super::{Plan, Scenario, Step, fail, validate};
use crate::{PendingPlayerControlCommand, gameplay::GameplayRuntime};
use bevy::{ecs::system::SystemState, prelude::*};
use forge_core::EntityId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Expect {
    Cross,
    QuestRequired,
    Refused,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    schema: String,
    version: u32,
    legs: Vec<Plan>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Replay {
    Single(Plan),
    Route(Route),
}

pub(super) fn leg_index() -> Result<usize, String> {
    let worker = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--solo-zone-worker");
    match std::env::var("FORGE_NATIVE_GAMEPLAY_SCENARIO_LEG") {
        Err(std::env::VarError::NotPresent) => Ok(0),
        Ok(value) if worker => value
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0 && n.to_string() == value)
            .ok_or_else(|| "Invalid solo replay scene index".to_owned()),
        _ => Err("A solo scene index requires a native scene worker".into()),
    }
}

pub(super) fn select(bytes: &[u8], leg: usize) -> Result<Plan, String> {
    match serde_json::from_slice::<Replay>(bytes).map_err(|e| e.to_string())? {
        Replay::Single(plan) => {
            validate(&plan)?;
            if leg != 0 || plan.steps.iter().any(|s| matches!(s, Step::Passage { .. })) {
                return Err("A passage requires a pinned solo route".into());
            }
            Ok(plan)
        }
        Replay::Route(route) => route.select(leg),
    }
}

impl Route {
    fn select(self, leg: usize) -> Result<Plan, String> {
        let count = self.legs.len();
        if self.schema != "forge.native-gameplay.solo-route"
            || self.version != 1
            || !(1..=16).contains(&count)
            || leg >= count
        {
            return Err("Invalid pinned solo route or scene index".into());
        }
        let mut seconds = 0;
        let mut total = 0;
        let mut names = BTreeSet::new();
        for (index, plan) in self.legs.iter().enumerate() {
            validate(plan)?;
            seconds += plan.max_duration_s;
            total += plan.steps.len();
            if seconds > 1800 || total > 256 {
                return Err("Solo route exceeds replay budget".into());
            }
            let crosses = matches!(
                plan.steps.last(),
                Some(Step::Passage {
                    expect: Expect::Cross,
                    ..
                })
            );
            if crosses != (index + 1 < count) {
                return Err("A hand-off must end each intermediate scene only".into());
            }
            let mut menu = false;
            for step in &plan.steps {
                match step {
                    Step::Menu { open, .. } => menu = *open,
                    Step::Capture { name, .. } if !names.insert(name.to_lowercase()) => {
                        return Err("Duplicate solo route capture name".into());
                    }
                    Step::Passage { .. } if !menu => {
                        return Err(
                            "Open the visible action menu before selecting a passage".into()
                        );
                    }
                    _ => {}
                }
            }
        }
        self.legs
            .into_iter()
            .nth(leg)
            .ok_or_else(|| "Missing solo scene".into())
    }
}

fn selected_offer(
    world: &World,
    door: EntityId,
    expect: Expect,
) -> Result<Option<DoorRequest>, String> {
    let linked = world
        .resource::<GameStorage>()
        .linked()
        .ok_or("Solo replay requires a linked session")?;
    if linked.passage.blocked() {
        return Err("Solo route needs an available linked slot".into());
    }
    let ui = world.resource::<NativeGameplayUi>();
    if !ui.open || ui.recovery.is_some() {
        return Err("Solo replay needs the active action panel".into());
    }
    let view = ui
        .last_view
        .as_ref()
        .ok_or("Solo replay has no player view")?;
    if let Some((id, issue)) = view.passage_issue {
        if id != door
            || linked.issue(world.resource::<GameplayRuntime>()) != Some((door, issue))
            || view.crossing.is_some()
            || !matches!(
                (expect, issue),
                (Expect::QuestRequired, PassageIssue::Quest(_))
                    | (Expect::Refused, PassageIssue::Arrival)
            )
        {
            return Err("The observed reason does not match the expected door or refusal".into());
        }
        return Ok(None);
    }
    match view.crossing.as_ref() {
        Some((request, _)) if request.door == door && expect == Expect::Cross => Ok(Some(*request)),
        _ => Err("The expected passage or refusal is not visible".into()),
    }
}

pub(super) fn drive(
    world: &mut World,
    scenario: &mut Scenario,
    door: EntityId,
    expect: Expect,
) -> Result<bool, String> {
    world
        .resource_mut::<PendingPlayerControlCommand>()
        .cancel_input();
    if scenario.submitted {
        let linked = world
            .resource::<GameStorage>()
            .linked()
            .ok_or("Lost solo replay slot")?;
        if linked.passage.available() {
            return Err("The requested passage was refused before hand-off".into());
        }
        return Ok(false);
    }
    let ui = world.resource::<NativeGameplayUi>();
    if !ui.open || ui.recovery.is_some() {
        return Err("The passage cannot be selected with a closed or recovering menu".into());
    }
    if ui
        .last_view
        .as_ref()
        .is_none_or(|v| v.crossing.is_none() && v.passage_issue.is_none())
        || world
            .get_resource::<super::super::NativeGraphicsStatus>()
            .is_some_and(|s| s.menu_open)
        || world
            .get_resource::<crate::player_controller::PlayerSettingsOverlay>()
            .is_some_and(|s| s.0)
    {
        return Ok(false);
    }
    let Some(request) = selected_offer(world, door, expect)? else {
        // A pre-admission refusal has no command to submit.
        return Ok(true);
    };
    let mut windows = SystemState::<PassageWindow>::new(world);
    let queued = world.resource_scope(|world, mut ui: Mut<NativeGameplayUi>| {
        world.resource_scope(|world, mut storage: Mut<GameStorage>| {
            let window = windows
                .get(world)
                .map_err(|_| "Passage window unavailable")?;
            Ok::<_, String>(presentation::queue_passage(
                &mut storage,
                &mut ui,
                request,
                &window,
            ))
        })
    })?;
    if !queued {
        return Ok(false);
    }
    scenario.submitted = true;
    Ok(false)
}

/// Only the host's confirmed, durable new resident can finish this step. The
/// replay never writes a successful exit for a transition on its own.
pub(super) fn observe_handoff(world: &mut World) {
    let Some(scenario) = world.get_resource::<Scenario>() else {
        return;
    };
    if scenario.finished || !scenario.submitted {
        return;
    }
    let Some(Step::Passage {
        door,
        expect: Expect::Cross,
        ..
    }) = scenario.plan.steps.get(scenario.step)
    else {
        return;
    };
    let Some(revision) = world
        .get_resource::<GameStorage>()
        .and_then(GameStorage::linked)
        .and_then(super::super::solo_passage::LinkedSolo::committed_destination)
    else {
        return;
    };
    let detail = serde_json::json!({"kind":"passage","expect":"cross","door":door,"committed_revision":revision});
    world.resource_scope(|world, mut scenario: Mut<Scenario>| {
        if let Err(reason) = world.resource_mut::<ObservationSink>().scenario(
            scenario.hash,
            scenario.step,
            "completed",
            &detail,
        ) {
            fail(world, &mut scenario, &reason);
            return;
        }
        scenario.finished = true;
        scenario.step += 1;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn app_with_door(
        dir: &crate::native_gameplay::tests::Directory,
        admitted: bool,
        wall: bool,
    ) -> (App, EntityId, crate::native_gameplay::SoloDestination) {
        use crate::native_gameplay::{
            PreparedNativeGameplay, SoloAreaNames,
            solo_passage::tests::{app_for, rules},
        };
        use forge_gameplay::{
            linked_solo_v2::{RulesV2, StorageV2},
            native_storage::StartIntent,
        };
        let forward = rules();
        let door = forward.scope.door;
        let rules = RulesV2 {
            return_door: door,
            return_required_quest: None,
            arrivals: [None, None],
            forward,
        };
        let (slot, session) = StorageV2::open(&dir.root, &rules, StartIntent::Fresh).unwrap();
        let game = PreparedNativeGameplay::from_linked_solo_v2(
            session,
            slot,
            admitted.then_some(door),
            SoloAreaNames {
                current: "Camp".into(),
                destination: "Cour".into(),
            },
            rules.forward.scope.entry_archive_sha256,
            move |slot, live, selected, facing| {
                assert_eq!(door, selected);
                assert!(admitted);
                let preview = slot
                    .preview_with_facing(live, facing, |_, _| Ok(()))
                    .unwrap();
                slot.commit_live_with_facing(live, &preview, facing, |_, _| Ok(()))
                    .unwrap();
                Ok(())
            },
        )
        .unwrap();
        let signal = game.linked_destination().unwrap();
        let mut app = app_for(game, wall);
        app.init_resource::<PendingPlayerControlCommand>()
            .insert_resource(crate::PlayerRuntimeSnapshot {
                camera_yaw_radians: 1.0,
                ..default()
            });
        let runtime = app.world().resource::<GameplayRuntime>();
        let mut view = presentation::game_view(runtime.session());
        let linked = app.world().resource::<GameStorage>().linked().unwrap();
        view.update_passage(linked, runtime);
        app.world_mut().resource_mut::<NativeGameplayUi>().last_view = Some(view);
        (app, door, signal)
    }

    #[test]
    fn one_way_replay_requires_the_real_offer_and_respects_physical_visibility() {
        use crate::native_gameplay::{
            PreparedNativeGameplay,
            solo_passage::tests::{app_for, rules},
        };
        use forge_gameplay::{linked_solo::Storage, native_storage::StartIntent};

        for wall in [false, true] {
            let dir = crate::native_gameplay::tests::Directory::new();
            let rules = rules();
            let door = rules.scope.door;
            let (slot, session) = Storage::open(&dir.root, &rules, StartIntent::Fresh).unwrap();
            let game = PreparedNativeGameplay::from_linked_solo(
                session,
                slot,
                Some(door),
                "Cour".into(),
                rules.scope.entry_archive_sha256,
                move |slot, live, selected| {
                    assert_eq!(selected, door);
                    let order = slot.prepare(live).unwrap();
                    slot.commit(&order, |_, _| Ok(())).unwrap();
                    Ok(())
                },
            )
            .unwrap();
            let signal = game.linked_destination().unwrap();
            let mut app = app_for(game, wall);
            app.init_resource::<PendingPlayerControlCommand>();
            let runtime = app.world().resource::<GameplayRuntime>();
            let mut view = presentation::game_view(runtime.session());
            let linked = app.world().resource::<GameStorage>().linked().unwrap();
            view.update_passage(linked, runtime);
            app.world_mut().resource_mut::<NativeGameplayUi>().last_view = Some(view);
            let mut scenario = crossing(door, Expect::Cross);
            assert!(drive(app.world_mut(), &mut scenario, door, Expect::QuestRequired).is_err());
            assert!(
                drive(
                    app.world_mut(),
                    &mut scenario,
                    EntityId::deterministic("wrong-door"),
                    Expect::Cross
                )
                .is_err()
            );
            assert!(!drive(app.world_mut(), &mut scenario, door, Expect::Cross).unwrap());
            assert!(scenario.submitted);
            assert!(signal.get().is_none());
            app.update();
            if wall {
                assert!(signal.get().is_none());
                assert!(drive(app.world_mut(), &mut scenario, door, Expect::Cross).is_err());
            } else {
                assert!(signal.get().is_some());
            }
        }
    }

    fn crossing(door: EntityId, expect: Expect) -> Scenario {
        let mut scenario =
            super::super::tests::action_scenario(&forge_gameplay::GameAction::SetDoor {
                object: door,
                open: true,
            });
        scenario.plan.steps = vec![Step::Passage {
            door,
            expect,
            timeout_s: 15,
        }];
        scenario
    }

    #[test]
    fn pre_admission_refusal_is_distinct_from_a_missing_offer_or_a_quest() {
        let dir = crate::native_gameplay::tests::Directory::new();
        let (mut app, door, signal) = app_with_door(&dir, false, false);
        let mut scenario = crossing(door, Expect::Refused);
        assert!(drive(app.world_mut(), &mut scenario, door, Expect::Refused).unwrap());
        assert!(drive(app.world_mut(), &mut scenario, door, Expect::QuestRequired).is_err());
        assert!(drive(app.world_mut(), &mut scenario, door, Expect::Cross).is_err());
        assert!(
            drive(
                app.world_mut(),
                &mut scenario,
                EntityId::deterministic("other"),
                Expect::Refused
            )
            .is_err()
        );
        app.world_mut().resource_mut::<NativeGameplayUi>().last_view = None;
        assert!(!drive(app.world_mut(), &mut scenario, door, Expect::Refused).unwrap());
        assert!(!scenario.submitted);
        assert!(signal.get().is_none());
        assert!(!app.world().resource::<GameStorage>().has_saved_checkpoint());
    }

    #[test]
    fn replay_crosses_only_after_the_real_fixed_step_accepts_the_offer() {
        for wall in [false, true] {
            let dir = crate::native_gameplay::tests::Directory::new();
            let (mut app, door, signal) = app_with_door(&dir, true, wall);
            let mut scenario = crossing(door, Expect::Cross);
            assert!(drive(app.world_mut(), &mut scenario, door, Expect::Refused).is_err());
            assert!(!drive(app.world_mut(), &mut scenario, door, Expect::Cross).unwrap());
            assert!(scenario.submitted);
            assert!(signal.get().is_none());
            app.update();
            if wall {
                assert!(signal.get().is_none());
                assert!(drive(app.world_mut(), &mut scenario, door, Expect::Cross).is_err());
                continue;
            }
            let revision = *signal.get().unwrap();
            let log = dir.root.join("handoff.jsonl");
            let pin = forge_core::ContentHash::from_bytes([4; 32]);
            let sink = ObservationSink::new(&log, pin, pin, pin).unwrap();
            app.insert_resource(sink).insert_resource(scenario);
            observe_handoff(app.world_mut());
            observe_handoff(app.world_mut());
            let json = std::fs::read_to_string(&log).unwrap();
            assert_eq!(json.lines().count(), 1);
            let row: Value = serde_json::from_str(&json).unwrap();
            assert_eq!(row["detail"]["committed_revision"], revision.to_string());
            assert!(app.world().resource::<Scenario>().finished);
        }
    }

    fn plan(seed: u8) -> Value {
        json!({
            "schema":"forge.native-gameplay.scenario","version":1,"max_duration_s":120,
            "source_hash":forge_core::ContentHash::from_bytes([seed;32]),
            "archive_hash":forge_core::ContentHash::from_bytes([seed+1;32]),
            "steps":[
                {"kind":"wait_ready","timeout_s":60},
                {"kind":"menu","open":true,"timeout_s":10},
                {"kind":"capture","name":format!("vue-{seed}.png"),"timeout_s":10},
                {"kind":"exit"},
            ],
        })
    }

    fn passage(expect: &str) -> Value {
        json!({"kind":"passage","expect":expect,"door":EntityId::deterministic("checked/sill"),"timeout_s":15})
    }

    fn bundle() -> Value {
        let mut first = plan(1);
        first["steps"][3] = passage("cross");
        let mut destination = plan(3);
        destination["steps"][3] = passage("cross");
        json!({"schema":"forge.native-gameplay.solo-route","version":1,"legs":[first,destination,plan(5)]})
    }

    fn read(value: &Value, index: usize) -> Result<Plan, String> {
        select(&serde_json::to_vec(value).unwrap(), index)
    }

    #[test]
    fn replay_binds_each_leg_to_its_own_archive_and_retains_single_scenes() {
        let single = plan(1);
        assert!(read(&single, 0).is_ok());
        assert!(read(&single, 1).is_err());
        let route = bundle();
        for (index, seed) in [1, 3, 5].into_iter().enumerate() {
            let scene = read(&route, index).unwrap();
            assert_eq!(
                scene.source_hash,
                forge_core::ContentHash::from_bytes([seed; 32])
            );
            assert_eq!(
                scene.archive_hash,
                forge_core::ContentHash::from_bytes([seed + 1; 32])
            );
        }
        assert!(read(&route, 3).is_err());
        assert!(read(&route["legs"][0], 0).is_err());
        for reason in ["refused", "quest_required"] {
            let mut denied = plan(7);
            denied["steps"][2] = passage(reason);
            assert!(read(&denied, 0).is_err());
            let trial =
                json!({"schema":"forge.native-gameplay.solo-route","version":1,"legs":[denied]});
            assert!(read(&trial, 0).is_ok());
        }
    }

    #[test]
    fn no_partial_route_no_hidden_choice_and_no_overwrite() {
        for (key, bad) in [
            ("/version", json!(2)),
            ("/legs/0/steps/1/open", json!(false)),
            ("/legs/0/steps/3", json!({"kind":"exit"})),
            ("/legs/1/steps/3", passage("refused")),
            ("/legs/2/steps/3", passage("cross")),
            ("/legs/2/steps/2/name", json!("VUE-1.PNG")),
            ("/legs/2/steps/2/name", json!("../capture.png")),
            ("/legs/1/steps/2", passage("cross")),
            ("/legs/2/max_duration_s", json!(0)),
            ("/legs/0/steps/3/timeout_s", json!(301)),
        ] {
            let mut route = bundle();
            *route.pointer_mut(key).unwrap() = bad;
            assert!(read(&route, 0).is_err(), "accepted {key}");
        }
        let mut route = bundle();
        route["legs"][1]["steps"][3]["destination"] = json!("override");
        assert!(read(&route, 0).is_err());
        let mut route = bundle();
        let legs = route["legs"].as_array_mut().unwrap();
        for (index, leg) in legs.iter_mut().enumerate() {
            leg["max_duration_s"] = json!(600);
            let steps = leg["steps"].as_array_mut().unwrap();
            for _ in 0..85 {
                steps.insert(0, json!({"kind":"wait_ready","timeout_s":1}));
            }
            assert_eq!(read(leg, 0).is_err(), index != 2);
        }
        assert!(read(&route, 0).is_err());
    }

    #[test]
    #[ignore = "Requires an explicitly selected and hashed local replay file"]
    fn pinned_solo_route_is_readable_for_every_scene() {
        let path = std::env::var_os("FORGE_LOCAL_SOLO_REPLAY_FILE").unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() <= 128 * 1024);
        let bytes = std::fs::read(path).unwrap();
        let pin = std::env::var("FORGE_LOCAL_SOLO_REPLAY_SHA256")
            .unwrap()
            .parse::<forge_core::ContentHash>()
            .unwrap();
        assert_eq!(forge_core::bytes_sha256(&bytes), pin);
        let route = serde_json::from_slice::<Route>(&bytes).unwrap();
        assert!(!route.legs.is_empty());
        for index in 0..route.legs.len() {
            let parsed = select(&bytes, index).unwrap();
            assert_eq!(parsed.archive_hash, route.legs[index].archive_hash);
        }
    }
}
