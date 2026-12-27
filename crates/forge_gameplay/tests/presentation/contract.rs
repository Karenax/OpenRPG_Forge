//! Register the target after lot E's real action/save adapter is integrated.
use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId};
use forge_gameplay::*;
use serde_json::json;
use std::collections::BTreeSet;

#[path = "audio.rs"]
mod audio;

fn id(name: &str) -> EntityId {
    EntityId::deterministic(format!("presentation/{name}"))
}
fn step(name: &str, operation: ScriptOperation) -> ScriptInstruction {
    ScriptInstruction {
        id: id(name),
        operation,
    }
}

fn fixture() -> GameplayDocument {
    let source: GameplayDocument = serde_json::from_value(json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("presentation"),
        "area_id":AreaId::deterministic("presentation"),"player":id("player"),
        "profile":{"id":"presentation.minimal","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
            "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":512},
        "actors":[{"id":id("player"),"name":"Player","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":8,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[],"objects":[{"id":id("door"),"name":"Door","position":{"x":1,"y":0,"z":0},"kind":{"kind":"door","initially_open":false},"physics":ObjectPhysics::default()}],
        "places":[],"dialogues":[],"quests":[]
    })).unwrap();
    let source = source
        .with_narrative_definition(Some(NarrativeDefinition {
            version: 1,
            variables: vec![NarrativeVariable {
                id: id("flag"),
                name: "Flag".into(),
                initial: NarrativeValue::Boolean(false),
            }],
            quests: vec![],
        }))
        .unwrap();
    source
        .with_script_definition(ScriptDefinition {
            id: id("script"),
            name: "Open the door".into(),
            permissions: ScriptPermissions {
                read_variables: BTreeSet::from([id("flag")]),
                write_variables: BTreeSet::from([id("flag")]),
                doors: BTreeSet::from([id("door")]),
            },
            steps: vec![
                step(
                    "write",
                    ScriptOperation::SetVariable {
                        variable: id("flag"),
                        value: NarrativeValue::Boolean(true),
                    },
                ),
                step(
                    "open",
                    ScriptOperation::SetDoor {
                        object: id("door"),
                        open: true,
                    },
                ),
                step(
                    "message",
                    ScriptOperation::Message {
                        text: "The passage is open.".into(),
                    },
                ),
            ],
        })
        .unwrap()
}

fn session(source: GameplayDocument) -> GameSession {
    GameSession::new(source, ContentHash::from_bytes([91; 32])).unwrap()
}
fn act(game: &mut GameSession, action: GameAction) -> Result<GameReceipt, GameplayError> {
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic(format!("presentation/{}", game.state().sequence)),
            expected_sequence: game.state().sequence,
            actor: game.document().player,
            action,
        },
        ActionObservation {
            line_of_sight: true,
            confirmed_contact: true,
            water_contact: false,
        },
    )
}
fn run(game: &mut GameSession) -> Result<GameReceipt, GameplayError> {
    act(
        game,
        GameAction::RunScript {
            script: id("script"),
        },
    )
}

#[test]
fn actual_script_api_changes_variables_and_door_once_across_save_resume_retry() {
    let source = fixture();
    let before = serde_json::to_vec(&source).unwrap();
    let mut game = session(source.clone());
    let receipt = run(&mut game).unwrap();
    assert_eq!(
        game.state().narrative.as_ref().unwrap().variables[&id("flag")],
        NarrativeValue::Boolean(true)
    );
    assert!(game.state().objects[&id("door")].open);
    assert_eq!(
        receipt
            .events
            .iter()
            .filter(|event| matches!(event, GameplayEvent::ScriptMessage { .. }))
            .count(),
        1
    );
    let save = game.save_bytes().unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&save).unwrap()["version"],
        6
    );
    let mut resumed =
        GameSession::resume(source.clone(), game.source_hash(), &save, false).unwrap();
    assert_eq!(
        resumed
            .execute(&receipt.request, ActionObservation::default())
            .unwrap(),
        receipt
    );
    assert_eq!(resumed.save_bytes().unwrap(), save);
    assert_eq!(serde_json::to_vec(&source).unwrap(), before);
}

#[test]
fn denied_script_access_after_real_variable_write_keeps_whole_party_unchanged() {
    let mut source = fixture();
    source.scripting.as_mut().unwrap().scripts[0]
        .permissions
        .doors
        .clear();
    let mut game = session(source);
    let before = game.save_bytes().unwrap();
    let GameplayError::ScriptRefused(error) = run(&mut game).unwrap_err() else {
        panic!("expected actionable script diagnostic")
    };
    assert_eq!(error.kind, ScriptDiagnosticKind::Permission);
    assert_eq!(error.instruction, Some(id("open")));
    assert_eq!(game.save_bytes().unwrap(), before);
}

#[test]
fn extension_admission_rejects_unknown_capabilities_operations_and_excessive_repeats() {
    let source = fixture();
    let source = source
        .with_creator_configuration(source.creator_configuration())
        .unwrap();
    let original = serde_json::to_value(&source).unwrap();

    let mut unknown_capability = original.clone();
    unknown_capability["creator"]["required_capabilities"]
        .as_array_mut()
        .unwrap()
        .push(json!("unavailable_host_api"));
    assert!(serde_json::from_value::<GameplayDocument>(unknown_capability).is_err());

    let mut missing_permission = source.creator_configuration();
    missing_permission
        .required_capabilities
        .retain(|capability| *capability != GameplayCapability::SandboxedScripts);
    let error = source
        .with_creator_configuration(missing_permission)
        .unwrap_err()
        .to_string();
    assert!(error.contains("SandboxedScripts"), "{error}");

    let mut unknown_operation = original.clone();
    unknown_operation["scripting"]["scripts"][0]["steps"][0]["operation"] =
        json!({"kind": "shell", "command": "anything"});
    assert!(serde_json::from_value::<GameplayDocument>(unknown_operation).is_err());

    let mut excessive = source.clone();
    excessive.scripting.as_mut().unwrap().scripts[0].steps[0] = step(
        "repeat",
        ScriptOperation::Repeat {
            iterations: MAX_SCRIPT_ITERATIONS + 1,
            steps: vec![step(
                "message-in-repeat",
                ScriptOperation::Message {
                    text: "hello".into(),
                },
            )],
        },
    );
    assert!(excessive.validate().is_err());
    assert_eq!(serde_json::to_value(&source).unwrap(), original);
}

#[test]
fn script_cpu_budget_and_output_event_budget_both_refuse_atomically() {
    let mut source = fixture();
    source.scripting.as_mut().unwrap().scripts[0].steps = vec![
        step(
            "write",
            ScriptOperation::SetVariable {
                variable: id("flag"),
                value: NarrativeValue::Boolean(true),
            },
        ),
        step(
            "outer",
            ScriptOperation::Repeat {
                iterations: 16,
                steps: vec![step(
                    "inner",
                    ScriptOperation::Repeat {
                        iterations: 16,
                        steps: vec![step(
                            "message",
                            ScriptOperation::Message {
                                text: "hello".into(),
                            },
                        )],
                    },
                )],
            },
        ),
    ];
    let mut game = session(source);
    let before = game.save_bytes().unwrap();
    let GameplayError::ScriptRefused(error) = run(&mut game).unwrap_err() else {
        panic!("expected budget diagnostic")
    };
    assert_eq!(error.kind, ScriptDiagnosticKind::Budget);
    assert_eq!(game.save_bytes().unwrap(), before);
    let mut source = fixture();
    source.profile.max_events_per_tick = 2;
    let mut game = session(source);
    let before = game.save_bytes().unwrap();
    let GameplayError::ScriptRefused(error) = run(&mut game).unwrap_err() else {
        panic!("expected event budget diagnostic")
    };
    assert_eq!(error.kind, ScriptDiagnosticKind::Budget);
    assert_eq!(error.instruction, Some(id("open")));
    assert!(error.cause.contains("event budget"));
    assert!(error.remedy.contains("Reduce repetitions"));
    assert_eq!(game.save_bytes().unwrap(), before);
}

#[test]
fn permitted_script_door_still_uses_ordinary_interaction_range() {
    let mut source = fixture();
    source.objects[0].position.x = 50.0;
    let mut game = session(source);
    let before = game.save_bytes().unwrap();
    let GameplayError::ScriptRefused(error) = run(&mut game).unwrap_err() else {
        panic!("expected game API diagnostic")
    };
    assert_eq!(error.kind, ScriptDiagnosticKind::GameApi);
    assert_eq!(error.instruction, Some(id("open")));
    assert_eq!(game.save_bytes().unwrap(), before);
}

#[test]
fn rehashed_script_variable_door_or_execution_count_tampering_is_refused() {
    let source = fixture();
    let mut game = session(source.clone());
    run(&mut game).unwrap();
    let save: serde_json::Value = serde_json::from_slice(&game.save_bytes().unwrap()).unwrap();
    for mutation in 0..3 {
        let mut forged = save.clone();
        match mutation {
            0 => {
                forged["state"]["narrative"]["variables"][id("flag").to_string()]["value"] =
                    json!(false);
            }
            1 => forged["state"]["objects"][id("door").to_string()]["open"] = json!(false),
            _ => {
                let events = forged["state"]["receipts"][0]["events"]
                    .as_array_mut()
                    .unwrap();
                let executed = events
                    .iter_mut()
                    .find(|event| event["kind"] == "script_executed")
                    .unwrap();
                executed["steps"] = json!(1);
            }
        }
        forged["state_hash"] =
            serde_json::to_value(forge_core::canonical_json_sha256(&forged["state"]).unwrap())
                .unwrap();
        assert!(
            GameSession::resume(
                source.clone(),
                game.source_hash(),
                &serde_json::to_vec(&forged).unwrap(),
                false
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}

fn parcel_dialogue() -> DialogueDefinition {
    DialogueDefinition {
        id: id("quest-dialogue"),
        start: id("quest-node"),
        nodes: vec![DialogueNode {
            id: id("quest-node"),
            text: "Can you return the parcel?".into(),
            choices: vec![
                DialogueChoice {
                    id: id("accept"),
                    text: "I will find it.".into(),
                    condition: Condition::Quest {
                        quest: id("quest"),
                        status: QuestStatus::Available,
                    },
                    effects: vec![DialogueEffect::AcceptQuest { quest: id("quest") }],
                    next: None,
                },
                DialogueChoice {
                    id: id("turn-in"),
                    text: "Here it is.".into(),
                    condition: Condition::Quest {
                        quest: id("quest"),
                        status: QuestStatus::Active,
                    },
                    effects: vec![DialogueEffect::CompleteQuest { quest: id("quest") }],
                    next: None,
                },
            ],
        }],
    }
}

fn cinematic_source() -> GameplayDocument {
    let mut source = fixture();
    source.actors.push(ActorDefinition {
        id: id("giver"),
        name: "Courier".into(),
        role: ActorRole::Friendly,
        position: forge_core::Vec3::new(1.5, 0.0, 0.0),
        max_vitality: 100,
        protection: 0,
        inventory_capacity: 8,
        dialogue: Some(id("quest-dialogue")),
        patrol: vec![],
        flees_danger: false,
    });
    source.items.extend([
        ItemDefinition {
            rules: None,
            id: id("parcel"),
            name: "Parcel".into(),
            max_stack: 1,
        },
        ItemDefinition {
            rules: None,
            id: id("reward"),
            name: "Reward".into(),
            max_stack: 1,
        },
    ]);
    source.objects.push(ObjectDefinition {
        id: id("parcel-pickup"),
        name: "Parcel".into(),
        position: forge_core::Vec3::new(0.5, 0.0, 0.0),
        kind: ObjectKind::Pickup {
            item: id("parcel"),
            quantity: 1,
        },
        physics: ObjectPhysics::default(),
    });
    source.quests.push(QuestDefinition {
        id: id("quest"),
        name: "Return the parcel".into(),
        giver: id("giver"),
        required_item: id("parcel"),
        required_quantity: 1,
        reward_item: Some(id("reward")),
        reward_quantity: 1,
    });
    source.dialogues.push(parcel_dialogue());
    source
        .with_cinematic_definition(CinematicDefinition {
            finish_script: None,
            id: id("sequence"),
            name: "Arrival".into(),
            cues: vec![
                CinematicCue {
                    id: id("first-cue"),
                    duration_ms: 100,
                    speaker: Some(id("player")),
                    text: Some("First line".into()),
                    camera: Some(CinematicCamera {
                        eye: forge_core::Vec3::new(0.0, 2.0, -4.0),
                        target: forge_core::Vec3::ZERO,
                        vertical_fov_degrees: 60.0,
                    }),
                },
                CinematicCue {
                    id: id("second-cue"),
                    duration_ms: 100,
                    speaker: None,
                    text: Some("Second line".into()),
                    camera: None,
                },
            ],
        })
        .unwrap()
}
fn cinematic_frame(game: &GameSession, step_ns: u64) -> PhysicsFrame {
    PhysicsFrame {
        source_hash: game.source_hash(),
        tick: game.state().tick + 1,
        simulation_step_ns: Some(step_ns),
        actors: game
            .state()
            .actors
            .iter()
            .map(|(actor, state)| ActorObservation {
                actor: *actor,
                position: state.position,
            })
            .collect(),
        objects: vec![],
        contacts: vec![],
        heat: vec![],
        danger: vec![],
    }
}

fn advance(game: &mut GameSession, step_ns: u64) -> PhysicsFrameReceipt {
    let frame = cinematic_frame(game, step_ns);
    game.advance_frame(&frame).unwrap()
}

#[test]
fn door_gesture_requires_timed_contact_and_survives_resume_and_interruption() {
    let mut definition = SimulationDefinition::default();
    definition.door_gestures.insert(
        id("door"),
        DoorGestureDefinition {
            version: 1,
            duration_ms: 500,
            contact_ms: 100,
        },
    );
    let source = fixture()
        .with_simulation_definition(Some(definition))
        .unwrap();
    let mut game = session(source.clone());
    let door = GameAction::SetDoor {
        object: id("door"),
        open: true,
    };
    let start = act(&mut game, door.clone()).unwrap();
    assert!(start.events.is_empty());
    assert!(!game.state().objects[&id("door")].open);
    assert!(act(&mut game, door.clone()).is_err());
    let save = game.save_bytes().unwrap();
    let mut game = GameSession::resume(source.clone(), game.source_hash(), &save, false).unwrap();
    act(&mut game, GameAction::InterruptDoorGesture).unwrap();
    assert!(!game.state().objects[&id("door")].open);
    assert!(
        game.state()
            .simulation
            .as_ref()
            .unwrap()
            .door_gesture
            .is_none()
    );
    act(&mut game, door.clone()).unwrap();
    advance(&mut game, 100_000_000);
    let no_contact = GameRequest {
        command_id: CommandId::deterministic("presentation/no-contact"),
        expected_sequence: game.state().sequence,
        actor: source.player,
        action: door.clone(),
    };
    assert!(
        game.execute(
            &no_contact,
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: false,
                water_contact: false
            }
        )
        .is_err()
    );
    let receipt = act(&mut game, door).unwrap();
    assert_eq!(
        receipt
            .events
            .iter()
            .filter(|event| matches!(event, GameplayEvent::DoorChanged { .. }))
            .count(),
        1
    );
    assert!(game.state().objects[&id("door")].open);
    assert_eq!(
        game.execute(&receipt.request, ActionObservation::default())
            .unwrap(),
        receipt
    );
    let save = game.save_bytes().unwrap();
    let resumed = GameSession::resume(source, game.source_hash(), &save, false).unwrap();
    assert!(resumed.state().objects[&id("door")].open);
    assert!(
        resumed
            .state()
            .simulation
            .as_ref()
            .unwrap()
            .door_gesture
            .is_none()
    );
}

#[test]
fn door_gesture_rejects_bad_timings_and_legacy_door_is_instant() {
    let source = fixture();
    let mut legacy = session(source.clone());
    let receipt = act(
        &mut legacy,
        GameAction::SetDoor {
            object: id("door"),
            open: true,
        },
    )
    .unwrap();
    assert!(receipt.events.iter().any(|event| matches!(event, GameplayEvent::DoorChanged { object, open: true } if *object == id("door"))));
    for (door, duration_ms, contact_ms, version) in [
        (id("door"), 500, 0, 1),
        (id("door"), 500, 501, 1),
        (id("door"), 60_001, 50, 1),
        (id("door"), 500, 50, 2),
        (id("missing"), 500, 50, 1),
    ] {
        let mut simulation = SimulationDefinition::default();
        simulation.door_gestures.insert(
            door,
            DoorGestureDefinition {
                version,
                duration_ms,
                contact_ms,
            },
        );
        assert!(source.with_simulation_definition(Some(simulation)).is_err());
    }
}
fn start(game: &mut GameSession) -> GameReceipt {
    act(
        game,
        GameAction::StartCinematic {
            sequence: id("sequence"),
        },
    )
    .unwrap()
}

#[test]
fn cinematic_resume_inside_cue_then_finish_restores_control_once_and_keeps_quests() {
    let source = cinematic_source();
    let mut game = session(source.clone());
    let quests = game.state().quests.clone();
    start(&mut game);
    advance(&mut game, 50_000_000);
    assert!(game.cinematic_controls_player());
    let presentation = game.cinematic_presentation().unwrap().unwrap();
    assert_eq!(presentation.cue_elapsed_ns, 50_000_000);
    let save = game.save_bytes().unwrap();
    let mut resumed = GameSession::resume(source, game.source_hash(), &save, false).unwrap();
    assert_eq!(
        resumed.cinematic_presentation().unwrap(),
        Some(presentation)
    );
    let boundary = advance(&mut resumed, 50_000_000);
    assert!(
        !boundary
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::CinematicEnded { .. }))
    );
    assert_eq!(
        resumed.cinematic_presentation().unwrap().unwrap().cue,
        id("second-cue")
    );
    let ended = advance(&mut resumed, 100_000_000);
    assert_eq!(
        ended
            .events
            .iter()
            .filter(|event| matches!(
                event,
                GameplayEvent::CinematicEnded {
                    reason: CinematicEndReason::Finished,
                    ..
                }
            ))
            .count(),
        1
    );
    assert!(!resumed.cinematic_controls_player());
    assert!(resumed.cinematic_presentation().unwrap().is_none());
    assert_eq!(resumed.state().quests, quests);
    assert_eq!(resumed.advance_frame(&ended.frame).unwrap(), ended);
    assert!(
        !advance(&mut resumed, 1)
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::CinematicEnded { .. }))
    );
}

#[test]
fn cinematic_skip_and_interrupt_restore_control_without_mutating_script_state() {
    for stop in [GameAction::SkipCinematic, GameAction::InterruptCinematic] {
        let mut game = session(cinematic_source());
        let variables = game.state().narrative.clone();
        start(&mut game);
        advance(&mut game, 50_000_000);
        let receipt = act(&mut game, stop).unwrap();
        assert!(!game.cinematic_controls_player());
        assert!(game.cinematic_presentation().unwrap().is_none());
        assert_eq!(game.state().narrative, variables);
        assert_eq!(
            game.execute(&receipt.request, ActionObservation::default())
                .unwrap(),
            receipt
        );
        assert_eq!(
            receipt
                .events
                .iter()
                .filter(|event| matches!(event, GameplayEvent::CinematicEnded { .. }))
                .count(),
            1
        );
    }
}

#[test]
fn gameplay_actions_during_presentation_are_refused_but_skip_remains_available() {
    let mut game = session(cinematic_source());
    start(&mut game);
    let before = game.save_bytes().unwrap();
    assert!(run(&mut game).is_err());
    assert_eq!(game.save_bytes().unwrap(), before);
    act(&mut game, GameAction::SkipCinematic).unwrap();
    assert!(run(&mut game).is_ok());
}

#[test]
fn skipping_a_cinematic_keeps_an_active_quest_playable_and_its_reward_unique_after_resume() {
    let source = cinematic_source();
    let mut game = session(source.clone());
    act(
        &mut game,
        GameAction::ChooseDialogue {
            speaker: id("giver"),
            node: id("quest-node"),
            choice: id("accept"),
        },
    )
    .unwrap();
    act(
        &mut game,
        GameAction::Pickup {
            object: id("parcel-pickup"),
        },
    )
    .unwrap();
    assert_eq!(game.state().quests[&id("quest")], QuestStatus::Active);
    start(&mut game);
    advance(&mut game, 50_000_000);
    act(&mut game, GameAction::SkipCinematic).unwrap();
    assert_eq!(game.state().quests[&id("quest")], QuestStatus::Active);
    let receipt = act(
        &mut game,
        GameAction::ChooseDialogue {
            speaker: id("giver"),
            node: id("quest-node"),
            choice: id("turn-in"),
        },
    )
    .unwrap();
    assert_eq!(game.state().quests[&id("quest")], QuestStatus::Completed);
    assert_eq!(
        game.state().actors[&id("player")]
            .inventory
            .get(&id("reward")),
        Some(&1)
    );
    let save = game.save_bytes().unwrap();
    let mut resumed = GameSession::resume(source, game.source_hash(), &save, false).unwrap();
    assert_eq!(
        resumed
            .execute(&receipt.request, ActionObservation::default())
            .unwrap(),
        receipt
    );
    assert_eq!(
        resumed.state().actors[&id("player")]
            .inventory
            .get(&id("reward")),
        Some(&1)
    );
    assert_eq!(resumed.save_bytes().unwrap(), save);
}

#[test]
fn rehashed_cinematic_progress_must_match_its_retained_start_receipt() {
    let source = cinematic_source();
    let mut game = session(source.clone());
    start(&mut game);
    advance(&mut game, 50_000_000);
    let mut forged: serde_json::Value =
        serde_json::from_slice(&game.save_bytes().unwrap()).unwrap();
    forged["state"]["cinematic"]["started_at_ns"] = json!(1);
    forged["state_hash"] =
        serde_json::to_value(forge_core::canonical_json_sha256(&forged["state"]).unwrap()).unwrap();
    assert!(
        GameSession::resume(
            source,
            game.source_hash(),
            &serde_json::to_vec(&forged).unwrap(),
            false
        )
        .is_err()
    );
}

#[test]
fn rehashed_missing_cinematic_termination_at_last_frame_is_refused() {
    let source = cinematic_source();
    let mut game = session(source.clone());
    start(&mut game);
    advance(&mut game, 200_000_000);
    let mut forged: serde_json::Value =
        serde_json::from_slice(&game.save_bytes().unwrap()).unwrap();
    forged["state"]["last_frame"]["events"]
        .as_array_mut()
        .unwrap()
        .retain(|event| event["kind"] != "cinematic_ended");
    forged["state_hash"] =
        serde_json::to_value(forge_core::canonical_json_sha256(&forged["state"]).unwrap()).unwrap();
    assert!(
        GameSession::resume(
            source,
            game.source_hash(),
            &serde_json::to_vec(&forged).unwrap(),
            false
        )
        .is_err()
    );
}

fn cinematic_with_finale() -> GameplayDocument {
    let source = cinematic_source();
    let mut scene = source.cinematic_definition(id("sequence")).unwrap().clone();
    scene.finish_script = Some(id("script"));
    source.with_cinematic_definition(scene).unwrap()
}

#[test]
fn finishing_or_skipping_applies_a_single_authorized_script_even_after_resume() {
    for skip in [true, false] {
        let source = cinematic_with_finale();
        let mut game = session(source.clone());
        assert!(run(&mut game).is_err());
        let start = start(&mut game);
        advance(&mut game, 50_000_000);
        let before = game.save_bytes().unwrap();
        let mut resumed =
            GameSession::resume(source.clone(), game.source_hash(), &before, false).unwrap();
        assert!(resumed.cinematic_controls_player());
        assert!(!resumed.state().objects[&id("door")].open);
        let events = if skip {
            let stop = act(&mut resumed, GameAction::SkipCinematic).unwrap();
            let state = resumed.state().clone();
            assert_eq!(
                resumed
                    .execute(&stop.request, ActionObservation::default())
                    .unwrap(),
                stop
            );
            assert_eq!(resumed.state(), &state);
            stop.events
        } else {
            let finish = advance(&mut resumed, 150_000_000);
            let state = resumed.state().clone();
            assert_eq!(resumed.advance_frame(&finish.frame).unwrap(), finish);
            assert_eq!(resumed.state(), &state);
            finish.events
        };
        assert!(!resumed.cinematic_controls_player());
        assert_eq!(resumed.cinematic_presentation().unwrap(), None);
        assert!(resumed.state().pending_finale.is_none());
        assert!(resumed.state().objects[&id("door")].open);
        assert_eq!(
            resumed.state().narrative.as_ref().unwrap().variables[&id("flag")],
            NarrativeValue::Boolean(true)
        );
        assert_eq!(
            resumed
                .finale_events(&events)
                .iter()
                .filter(|e| matches!(e, GameplayEvent::ScriptExecuted { .. }))
                .count(),
            1
        );
        let cmd = CinematicFinale {
            sequence: id("sequence"),
            cause: start.request.command_id,
            script: id("script"),
        }
        .command_id();
        assert_eq!(
            resumed.state().receipts.last().unwrap().request.command_id,
            cmd
        );
        let completed = resumed.save_bytes().unwrap();
        let mut completed =
            GameSession::resume(source, resumed.source_hash(), &completed, false).unwrap();
        assert!(act(&mut completed, GameAction::SkipCinematic).is_err());
        assert!(run(&mut completed).is_err());
        advance(&mut completed, 250_000_000);
        assert_eq!(
            completed
                .state()
                .receipts
                .iter()
                .filter(|r| matches!(r.request.action, GameAction::RunScript { .. }))
                .count(),
            1
        );
        assert!(completed.save_bytes().is_ok());
    }
}

#[test]
fn interrupted_cinematic_does_not_run_its_finale_and_a_refusal_is_recoverable() {
    let source = cinematic_with_finale();
    let mut game = session(source.clone());
    start(&mut game);
    act(&mut game, GameAction::InterruptCinematic).unwrap();
    assert!(game.state().pending_finale.is_none());
    assert!(!game.state().objects[&id("door")].open);
    assert!(game.save_bytes().is_ok());
    start(&mut game);
    game.observe_position(id("player"), forge_core::Vec3::new(12.0, 0.0, 0.0))
        .unwrap();
    act(&mut game, GameAction::SkipCinematic).unwrap();
    assert!(!game.cinematic_controls_player());
    assert!(game.pending_finale_error().is_some());
    assert!(game.state().pending_finale.is_some());
    assert_eq!(
        game.state().narrative.as_ref().unwrap().variables[&id("flag")],
        NarrativeValue::Boolean(false)
    );
    assert!(!game.state().objects[&id("door")].open);
    let bytes = game.save_bytes().unwrap();
    let mut resumed =
        GameSession::resume(source.clone(), game.source_hash(), &bytes, false).unwrap();
    assert!(
        act(
            &mut resumed,
            GameAction::StartCinematic {
                sequence: id("sequence")
            }
        )
        .is_err()
    );
    resumed
        .observe_position(id("player"), forge_core::Vec3::ZERO)
        .unwrap();
    run(&mut resumed).unwrap();
    assert!(resumed.state().pending_finale.is_none());
    assert!(resumed.state().objects[&id("door")].open);
    assert!(run(&mut resumed).is_err());
    resumed.save_bytes().unwrap();
    let mut tampered: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    tampered["state"]
        .as_object_mut()
        .unwrap()
        .remove("pending_finale");
    tampered["state_hash"] = json!(forge_core::canonical_json_sha256(&tampered["state"]).unwrap());
    assert!(
        GameSession::resume(
            source.clone(),
            game.source_hash(),
            &serde_json::to_vec(&tampered).unwrap(),
            false
        )
        .is_err()
    );
    let mut scene = source.cinematic_definition(id("sequence")).unwrap().clone();
    scene.finish_script = Some(id("absent"));
    assert!(source.with_cinematic_definition(scene).is_err());
}

#[test]
fn defeat_cancels_the_script_even_after_the_last_frame_and_the_duration_have_passed() {
    for step in [50_000_000, 200_000_000] {
        let mut source = cinematic_with_finale();
        source.objects[0].physics.mass_kg = 50.0;
        source.actors[0].max_vitality = 1;
        let mut game = session(source.clone());
        let started = start(&mut game);
        let mut hit = cinematic_frame(&game, step);
        hit.contacts.push(ContactObservation {
            command_id: CommandId::deterministic("presentation/defeat"),
            source: id("door"),
            target: id("player"),
            initiator: None,
            normal_speed_m_s: 30.0,
        });
        let receipt = game.advance_frame(&hit).unwrap();
        assert_eq!(game.state().actors[&id("player")].vitality, 0);
        assert!(receipt.events.iter().any(|event| matches!(
            event,
            GameplayEvent::CinematicEnded {
                reason: CinematicEndReason::Interrupted,
                ..
            }
        )));
        assert_eq!(
            game.state()
                .interrupted_finales
                .get(&started.request.command_id),
            Some(&hit.tick)
        );
        for _ in 0..3 {
            let bytes = game.save_bytes().unwrap();
            game = GameSession::resume(source.clone(), game.source_hash(), &bytes, false).unwrap();
            assert!(game.state().pending_finale.is_none());
            assert!(!game.cinematic_controls_player());
            assert!(!game.state().objects[&id("door")].open);
            advance(&mut game, 100_000_000);
        }
        let mut altered =
            serde_json::from_slice::<serde_json::Value>(&game.save_bytes().unwrap()).unwrap();
        altered["state"]
            .as_object_mut()
            .unwrap()
            .remove("interrupted_finales");
        altered["state_hash"] =
            json!(forge_core::canonical_json_sha256(&altered["state"]).unwrap());
        assert!(
            GameSession::resume(
                source,
                game.source_hash(),
                &serde_json::to_vec(&altered).unwrap(),
                false
            )
            .is_err()
        );
    }
}

#[test]
fn a_return_after_defeat_can_start_another_scene_without_reviving_the_old_script() {
    let mut source = cinematic_with_finale();
    source.objects[0].physics.mass_kg = 50.0;
    source.places.push(PlaceDefinition {
        id: id("camp"),
        name: "Camp".into(),
        position: forge_core::Vec3::ZERO,
        links: vec![],
    });
    let rules = PartyCombatDefinition {
        death_return: Some(DeathReturnDefinition {
            anchor: ReturnAnchor::Place { place: id("camp") },
            vitality: 50,
        }),
        ..PartyCombatDefinition::default()
    };
    let source = source.with_party_combat_definition(Some(rules)).unwrap();
    let mut game = session(source.clone());
    start(&mut game);
    let mut hit = cinematic_frame(&game, 50_000_000);
    hit.contacts.push(ContactObservation {
        command_id: CommandId::deterministic("presentation/return"),
        source: id("door"),
        target: id("player"),
        initiator: None,
        normal_speed_m_s: 30.0,
    });
    game.advance_frame(&hit).unwrap();
    let recover = game.defeat_recovery_request(id("player"));
    game.execute(
        &recover,
        ActionObservation {
            line_of_sight: true,
            ..ActionObservation::default()
        },
    )
    .unwrap();
    assert_eq!(game.state().actors[&id("player")].vitality, 50);
    let bytes = game.save_bytes().unwrap();
    let mut resumed =
        GameSession::resume(source.clone(), game.source_hash(), &bytes, false).unwrap();
    advance(&mut resumed, 200_000_000);
    assert!(!resumed.state().objects[&id("door")].open);
    assert!(resumed.state().pending_finale.is_none());
    start(&mut resumed);
    advance(&mut resumed, 200_000_000);
    assert!(resumed.state().objects[&id("door")].open);
    assert_eq!(
        resumed
            .state()
            .receipts
            .iter()
            .filter(|r| matches!(r.request.action, GameAction::RunScript { .. }))
            .count(),
        1
    );
    GameSession::resume(
        source,
        game.source_hash(),
        &resumed.save_bytes().unwrap(),
        false,
    )
    .unwrap();
}
