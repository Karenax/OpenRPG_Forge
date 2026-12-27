use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId, Vec3};
use forge_gameplay::{
    ActionObservation, ActorDefinition, ActorRole, ContactObservation, DangerObservation,
    GameAction, GameRequest, GameSession, GameplayDocument, GameplayEvent, HeatExposure,
    ObjectDefinition, ObjectKind, ObjectObservation, ObjectPhysics, PhysicsFrame, RulesProfile,
};

fn id(key: &str) -> EntityId {
    EntityId::deterministic(format!("environment/{key}"))
}
fn document() -> GameplayDocument {
    GameplayDocument {
        narrative: None,
        factions: None,
        simulation: None,
        scripting: None,
        cinematics: None,
        audio: None,
        creator: None,
        schema: "forge.gameplay".into(),
        version: 1,
        module_id: ModuleId::deterministic("environment/module"),
        area_id: AreaId::deterministic("environment/area"),
        player: id("player"),
        profile: RulesProfile {
            id: "forge.gate3-minimal".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 20,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 512,
            max_events_per_tick: 128,
            environment: None,
        },
        actors: [
            ("player", ActorRole::Player, false, 100),
            ("enemy", ActorRole::Enemy, true, 80),
        ]
        .into_iter()
        .map(|(key, role, flees_danger, max_vitality)| ActorDefinition {
            id: id(key),
            name: key.into(),
            role,
            position: Vec3::ZERO,
            max_vitality,
            protection: 0,
            inventory_capacity: 4,
            dialogue: None,
            patrol: vec![],
            flees_danger,
        })
        .collect(),
        objects: vec![
            ObjectDefinition {
                id: id("crate"),
                name: "Crate".into(),
                position: Vec3::ZERO,
                kind: ObjectKind::Prop,
                physics: ObjectPhysics {
                    mass_kg: 10.0,
                    pushable: true,
                    throwable: true,
                    ..Default::default()
                },
            },
            ObjectDefinition {
                id: id("support"),
                name: "Support".into(),
                position: Vec3::ZERO,
                kind: ObjectKind::Prop,
                physics: ObjectPhysics {
                    mass_kg: 10.0,
                    break_energy_j: Some(30.0),
                    supports: vec![id("charge")],
                    flammable: true,
                    heat_damage_per_tick: 4,
                    ..Default::default()
                },
            },
            ObjectDefinition {
                id: id("charge"),
                name: "Charge".into(),
                position: Vec3::new(0.0, 2.0, 0.0),
                kind: ObjectKind::Prop,
                physics: ObjectPhysics {
                    mass_kg: 30.0,
                    ..Default::default()
                },
            },
        ],
        items: vec![],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    }
}
fn session() -> GameSession {
    GameSession::new(document(), ContentHash::from_bytes([11; 32])).unwrap()
}
fn frame(game: &GameSession) -> PhysicsFrame {
    PhysicsFrame {
        simulation_step_ns: None,
        source_hash: game.source_hash(),
        tick: game.state().tick + 1,
        actors: vec![],
        objects: vec![],
        contacts: vec![],
        heat: vec![],
        danger: vec![],
    }
}

#[test]
fn compatible_resume_requires_current_geometry_before_actions_or_save() {
    let mut game = session();
    let observed = frame(&game);
    game.advance_frame(&observed).unwrap();
    let saved = game.save_bytes().unwrap();
    let mut edited = document();
    edited.actors[0].name = "Retouched name".into();
    let new_hash = ContentHash::from_bytes([12; 32]);
    let mut resumed = GameSession::resume(edited, new_hash, &saved, true).unwrap();
    assert!(resumed.state().requires_physics_revalidation);
    assert!(resumed.save_bytes().is_err());
    assert!(resumed.advance_frame(&observed).is_err());
    assert!(
        resumed
            .execute(
                &GameRequest {
                    command_id: CommandId::deterministic("pending-geometry-action"),
                    expected_sequence: 0,
                    actor: id("player"),
                    action: GameAction::Ignite {
                        object: id("support")
                    },
                },
                ActionObservation {
                    line_of_sight: true,
                    confirmed_contact: true,
                    water_contact: false
                }
            )
            .is_err()
    );
    resumed.advance_frame(&frame(&resumed)).unwrap();
    assert!(!resumed.state().requires_physics_revalidation);
    assert!(resumed.save_bytes().is_ok());
}

#[test]
fn saved_last_frame_must_match_its_source_even_after_rehash() {
    let mut game = session();
    game.advance_frame(&frame(&game)).unwrap();
    let mut envelope: serde_json::Value =
        serde_json::from_slice(&game.save_bytes().unwrap()).unwrap();
    let mut state: forge_gameplay::GameState =
        serde_json::from_value(envelope["state"].clone()).unwrap();
    state.last_frame.as_mut().unwrap().frame.source_hash = ContentHash::from_bytes([99; 32]);
    envelope["state_hash"] =
        serde_json::to_value(forge_core::canonical_json_sha256(&state).unwrap()).unwrap();
    envelope["state"] = serde_json::to_value(state).unwrap();
    assert!(
        GameSession::resume(
            document(),
            game.source_hash(),
            &serde_json::to_vec(&envelope).unwrap(),
            false
        )
        .is_err()
    );
}
fn act(game: &mut GameSession, key: &str, action: GameAction, water_contact: bool) {
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic(key),
            expected_sequence: game.state().sequence,
            actor: id("player"),
            action,
        },
        ActionObservation {
            line_of_sight: true,
            confirmed_contact: true,
            water_contact,
        },
    )
    .unwrap();
}

#[test]
fn support_break_releases_charge_and_preserves_initiator_through_impact_and_resume() {
    let mut game = session();
    act(
        &mut game,
        "throw",
        GameAction::Throw {
            object: id("crate"),
            impulse: Vec3::new(20.0, 0.0, 0.0),
        },
        false,
    );
    let mut hit = frame(&game);
    hit.contacts.push(ContactObservation {
        command_id: CommandId::deterministic("crate-support"),
        source: id("crate"),
        target: id("support"),
        initiator: Some(id("player")),
        normal_speed_m_s: 3.0,
    });
    let receipt = game.advance_frame(&hit).unwrap();
    assert!(receipt.events.contains(&GameplayEvent::Destroyed {
        object: id("support")
    }));
    assert!(receipt.events.contains(&GameplayEvent::Released {
        object: id("charge")
    }));
    assert!(game.state().objects[&id("charge")].in_motion);
    assert_eq!(game.advance_frame(&hit).unwrap(), receipt);
    assert!(game.save_bytes().is_err());
    let mut fall = frame(&game);
    fall.contacts.push(ContactObservation {
        command_id: CommandId::deterministic("charge-enemy"),
        source: id("charge"),
        target: id("enemy"),
        initiator: Some(id("player")),
        normal_speed_m_s: 4.0,
    });
    fall.objects = vec![
        ObjectObservation {
            object: id("crate"),
            position: Vec3::ZERO,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            in_motion: false,
        },
        ObjectObservation {
            object: id("charge"),
            position: Vec3::ZERO,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            in_motion: false,
        },
    ];
    game.advance_frame(&fall).unwrap();
    assert_eq!(game.state().actors[&id("enemy")].vitality, 0);
    let bytes = game.save_bytes().unwrap();
    let mut loaded = GameSession::resume(document(), game.source_hash(), &bytes, false).unwrap();
    assert_eq!(loaded.state(), game.state());
    let mut retry = frame(&loaded);
    retry.contacts = fall.contacts;
    assert!(loaded.advance_frame(&retry).unwrap().events.is_empty());
    assert_eq!(loaded.state().contacts.len(), 2);
}

#[test]
fn resting_contact_is_observable_without_damage_and_stale_frames_are_atomic() {
    let mut game = session();
    let mut resting = frame(&game);
    resting.contacts.push(ContactObservation {
        command_id: CommandId::deterministic("rest"),
        source: id("crate"),
        target: id("enemy"),
        initiator: None,
        normal_speed_m_s: 0.0,
    });
    let receipt = game.advance_frame(&resting).unwrap();
    assert!(
        matches!(receipt.events.as_slice(),[GameplayEvent::Impact {energy_j,..}] if energy_j.to_bits()==0.0_f64.to_bits())
    );
    assert_eq!(game.state().actors[&id("enemy")].vitality, 80);
    let previous = game.state().clone();
    resting.source_hash = ContentHash::from_bytes([12; 32]);
    assert!(game.advance_frame(&resting).is_err());
    assert_eq!(game.state(), &previous);
}

#[test]
fn fire_damage_and_visible_danger_stop_after_observed_water_extinguishes_source() {
    let mut game = session();
    act(
        &mut game,
        "light",
        GameAction::Ignite {
            object: id("support"),
        },
        false,
    );
    let mut hot = frame(&game);
    hot.heat.push(HeatExposure {
        object: id("support"),
        actor: id("enemy"),
        line_of_sight: true,
    });
    hot.danger.push(DangerObservation {
        object: id("support"),
        actor: id("enemy"),
        line_of_sight: true,
    });
    game.advance_frame(&hot).unwrap();
    assert_eq!(game.state().actors[&id("enemy")].vitality, 76);
    assert!(game.state().actors[&id("enemy")].fleeing);
    let dry = GameRequest {
        command_id: CommandId::deterministic("dry"),
        expected_sequence: game.state().sequence,
        actor: id("player"),
        action: GameAction::Extinguish {
            object: id("support"),
        },
    };
    let previous = game.state().clone();
    assert!(
        game.execute(
            &dry,
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: true,
                water_contact: false
            }
        )
        .is_err()
    );
    assert_eq!(game.state(), &previous);
    act(
        &mut game,
        "wet",
        GameAction::Extinguish {
            object: id("support"),
        },
        true,
    );
    hot.tick += 1;
    game.advance_frame(&hot).unwrap();
    assert_eq!(game.state().actors[&id("enemy")].vitality, 76);
    assert!(!game.state().actors[&id("enemy")].fleeing);
    assert!(!game.state().objects[&id("support")].burning);
}

#[test]
fn duplicate_contacts_and_cascades_over_quota_reject_entire_frame() {
    let mut doc = document();
    doc.profile.max_events_per_tick = 2;
    let mut game = GameSession::new(doc, ContentHash::from_bytes([11; 32])).unwrap();
    let mut hit = frame(&game);
    hit.contacts.push(ContactObservation {
        command_id: CommandId::deterministic("cascade"),
        source: id("crate"),
        target: id("support"),
        initiator: None,
        normal_speed_m_s: 3.0,
    });
    let initial = game.state().clone();
    assert!(game.advance_frame(&hit).is_err());
    assert_eq!(game.state(), &initial);
    hit.contacts[0].normal_speed_m_s = 0.0;
    hit.contacts.push(hit.contacts[0].clone());
    assert!(game.advance_frame(&hit).is_err());
    assert_eq!(game.state(), &initial);
}

fn passage_narrative() -> forge_gameplay::NarrativeDefinition {
    use forge_gameplay::{Condition, NarrativeDefinition, QuestFlow, QuestScope, QuestSolution};
    NarrativeDefinition {
        version: 1,
        variables: vec![],
        quests: vec![QuestFlow {
            quest: id("quest"),
            scope: QuestScope::default(),
            prerequisites: vec![],
            solutions: vec![
                QuestSolution {
                    id: id("physical-solution"),
                    name: "Physical".into(),
                    condition: Condition::ObjectDestroyed { object: id("door") },
                    consume: vec![],
                },
                QuestSolution {
                    id: id("dialogue-solution"),
                    name: "Dialogue".into(),
                    condition: Condition::Always,
                    consume: vec![],
                },
            ],
            failure_condition: None,
            journal_available: "Find passage".into(),
            journal_active: "Open passage".into(),
            journal_completed: "Passage open".into(),
            journal_failed: "Failed".into(),
        }],
    }
}

fn passage_dialogue() -> forge_gameplay::DialogueDefinition {
    use forge_gameplay::{
        Condition, DialogueChoice, DialogueDefinition, DialogueEffect, DialogueNode, QuestStatus,
    };
    let make_choice = |key: &str, condition, effects| DialogueChoice {
        id: id(key),
        text: key.into(),
        condition,
        effects,
        next: None,
    };
    DialogueDefinition {
        id: id("dialogue"),
        start: id("node"),
        nodes: vec![DialogueNode {
            id: id("node"),
            text: "Passage".into(),
            choices: vec![
                make_choice(
                    "accept",
                    Condition::Quest {
                        quest: id("quest"),
                        status: QuestStatus::Available,
                    },
                    vec![DialogueEffect::AcceptQuest { quest: id("quest") }],
                ),
                make_choice(
                    "physical",
                    Condition::ObjectDestroyed { object: id("door") },
                    vec![DialogueEffect::CompleteQuestSolution {
                        quest: id("quest"),
                        solution: id("physical-solution"),
                    }],
                ),
                make_choice(
                    "negotiate",
                    Condition::Quest {
                        quest: id("quest"),
                        status: QuestStatus::Active,
                    },
                    vec![
                        DialogueEffect::SetDoor {
                            object: id("door"),
                            open: true,
                        },
                        DialogueEffect::CompleteQuestSolution {
                            quest: id("quest"),
                            solution: id("dialogue-solution"),
                        },
                    ],
                ),
            ],
        }],
    }
}

fn passage_document() -> GameplayDocument {
    use forge_gameplay::{CreatorSurface, GameplayCapability, ItemDefinition, QuestDefinition};

    let mut doc = document();
    doc.actors[1].role = ActorRole::Friendly;
    doc.actors[1].dialogue = Some(id("dialogue"));
    doc.actors[1].flees_danger = false;
    doc.objects.push(ObjectDefinition {
        id: id("door"),
        name: "Passage".into(),
        position: Vec3::ZERO,
        kind: ObjectKind::Door {
            initially_open: false,
        },
        physics: ObjectPhysics {
            break_energy_j: Some(30.0),
            ..Default::default()
        },
    });
    doc.items = vec![ItemDefinition {
        rules: None,
        id: id("reward"),
        name: "Reward".into(),
        max_stack: 10,
    }];
    doc.quests = vec![QuestDefinition {
        id: id("quest"),
        name: "Passage".into(),
        giver: id("enemy"),
        required_item: id("reward"),
        required_quantity: 1,
        reward_item: Some(id("reward")),
        reward_quantity: 1,
    }];
    doc.dialogues = vec![passage_dialogue()];
    doc.narrative = Some(passage_narrative());
    let mut creator = doc.creator_configuration();
    creator.required_capabilities = vec![
        GameplayCapability::Actors,
        GameplayCapability::Inventory,
        GameplayCapability::Dialogue,
        GameplayCapability::Quests,
        GameplayCapability::PhysicalInteractions,
    ];
    creator.surfaces = vec![
        CreatorSurface::Actors,
        CreatorSurface::Objects,
        CreatorSurface::Dialogues,
        CreatorSurface::Quests,
    ];
    doc.with_creator_configuration(creator).unwrap()
}

#[test]
fn obstacle_and_dialogue_record_distinct_solutions_without_duplicate_reward() {
    let doc = passage_document();
    let choose = |game: &mut GameSession, key: &str, command: &str| {
        game.execute(
            &GameRequest {
                command_id: CommandId::deterministic(command),
                expected_sequence: game.state().sequence,
                actor: id("player"),
                action: GameAction::ChooseDialogue {
                    speaker: id("enemy"),
                    node: id("node"),
                    choice: id(key),
                },
            },
            ActionObservation {
                line_of_sight: true,
                ..Default::default()
            },
        )
    };
    for physical in [true, false] {
        let mut game = GameSession::new(doc.clone(), ContentHash::from_bytes([11; 32])).unwrap();
        choose(&mut game, "accept", "accept").unwrap();
        assert!(choose(&mut game, "physical", "premature").is_err());
        if physical {
            act(
                &mut game,
                "throw",
                GameAction::Throw {
                    object: id("crate"),
                    impulse: Vec3::new(20.0, 0.0, 0.0),
                },
                false,
            );
            let mut hit = frame(&game);
            hit.contacts.push(ContactObservation {
                command_id: CommandId::deterministic("door-impact"),
                source: id("crate"),
                target: id("door"),
                initiator: Some(id("player")),
                normal_speed_m_s: 3.0,
            });
            assert!(
                game.advance_frame(&hit)
                    .unwrap()
                    .events
                    .contains(&GameplayEvent::Destroyed { object: id("door") })
            );
            let mut settled = frame(&game);
            settled.objects.push(ObjectObservation {
                object: id("crate"),
                position: Vec3::ZERO,
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                in_motion: false,
            });
            game.advance_frame(&settled).unwrap();
        }
        let receipt = choose(
            &mut game,
            if physical { "physical" } else { "negotiate" },
            "resolve",
        )
        .unwrap();
        if !physical {
            assert!(receipt.events.contains(&GameplayEvent::DoorChanged {
                object: id("door"),
                open: true
            }));
        }
        let saved = game.save_bytes().unwrap();
        let mut resumed =
            GameSession::resume(doc.clone(), game.source_hash(), &saved, false).unwrap();
        assert_eq!(
            resumed.quest_journal()[0].solution,
            Some(id(if physical {
                "physical-solution"
            } else {
                "dialogue-solution"
            }))
        );
        assert_eq!(
            resumed.state().actors[&id("player")].inventory[&id("reward")],
            1
        );
        assert_eq!(resumed.state().objects[&id("door")].destroyed, physical);
        assert!(
            choose(
                &mut resumed,
                if physical { "negotiate" } else { "physical" },
                "duplicate"
            )
            .is_err()
        );
        assert_eq!(saved, resumed.save_bytes().unwrap());
    }
}

#[test]
fn game_profiles_change_only_the_declared_impact_and_escape_rules_across_resume() {
    use forge_gameplay::RuleKey;
    let legacy = document();
    let mut tuned = legacy.clone();
    tuned.module_id = ModuleId::deterministic("environment/independent-module");
    tuned.profile = tuned
        .profile
        .with_rule_text(RuleKey::ImpactDamagePercent, "50")
        .unwrap()
        .with_rule_text(RuleKey::FleeDistance, "7.25")
        .unwrap();
    let old_bytes = serde_json::to_vec(&legacy).unwrap();
    assert!(
        serde_json::to_value(&legacy.profile)
            .unwrap()
            .get("environment")
            .is_none()
    );
    let original: GameplayDocument = serde_json::from_slice(&old_bytes).unwrap();
    assert_eq!(legacy, original);
    assert!((original.profile.flee_distance_m() - 4.5).abs() < 0.0001);
    assert!((tuned.profile.flee_distance_m() - 7.25).abs() < 0.0001);
    assert!(
        (original
            .profile
            .with_rule_text(RuleKey::InteractionRange, "4")
            .unwrap()
            .flee_distance_m()
            - 6.0)
            .abs()
            < 0.0001
    );
    assert!(
        (tuned
            .profile
            .with_rule_text(RuleKey::InteractionRange, "4")
            .unwrap()
            .flee_distance_m()
            - 7.25)
            .abs()
            < 0.0001
    );
    let restored = tuned
        .profile
        .with_rule_text(RuleKey::FleeDistance, "0")
        .unwrap()
        .with_rule_text(RuleKey::ImpactDamagePercent, "100")
        .unwrap();
    assert_eq!(restored, legacy.profile);
    for (doc, expected_damage, version) in [(original.clone(), 20, 1), (tuned, 10, 11)] {
        let hash = ContentHash::from_bytes([11; 32]);
        let mut game = GameSession::new(doc.clone(), hash).unwrap();
        let mut hit = frame(&game);
        hit.contacts.push(ContactObservation {
            command_id: CommandId::deterministic("same-impact"),
            source: id("crate"),
            target: id("enemy"),
            initiator: None,
            normal_speed_m_s: 2.0,
        });
        let result = game.advance_frame(&hit).unwrap();
        assert!(result.events.iter().any(
            |e| matches!(e,GameplayEvent::Impact{energy_j,..} if (energy_j-20.0).abs()<0.0001)
        ));
        assert_eq!(
            game.state().actors[&id("enemy")].vitality,
            80 - expected_damage
        );
        assert_eq!(game.state().actors[&id("player")].vitality, 100);
        assert_eq!(game.advance_frame(&hit).unwrap(), result);
        let saved = game.save_bytes().unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["version"],
            version
        );
        let resumed = GameSession::resume(doc.clone(), hash, &saved, false).unwrap();
        assert_eq!(resumed.state(), game.state());
        let mut altered = doc;
        altered.profile = altered
            .profile
            .with_rule_text(RuleKey::ImpactDamagePercent, "75")
            .unwrap();
        assert!(GameSession::resume(altered, hash, &saved, true).is_err());
    }
    assert_eq!(serde_json::to_vec(&legacy).unwrap(), old_bytes);
}

#[test]
fn environment_rules_preserve_the_physical_break_threshold_and_bound_invalid_inputs() {
    use forge_gameplay::{EnvironmentRules, RuleKey};
    let mut source = document();
    for (key, value) in [
        (RuleKey::ImpactDamagePercent, "1001"),
        (RuleKey::ImpactDamagePercent, "-1"),
        (RuleKey::FleeDistance, "NaN"),
        (RuleKey::FleeDistance, "101"),
        (RuleKey::FleeDistance, "-0.1"),
    ] {
        assert!(source.profile.with_rule_text(key, value).is_err());
    }
    source.profile.environment = Some(EnvironmentRules {
        version: 2,
        ..Default::default()
    });
    assert!(source.validate().is_err());
    source.profile.environment = None;
    source.profile = source
        .profile
        .with_rule_text(RuleKey::ImpactDamagePercent, "0")
        .unwrap();
    let mut game = GameSession::new(source, ContentHash::from_bytes([11; 32])).unwrap();
    for key in ["enemy", "support"] {
        let mut hit = frame(&game);
        hit.contacts.push(ContactObservation {
            command_id: CommandId::deterministic(format!("impact/{key}")),
            source: id("crate"),
            target: id(key),
            initiator: None,
            normal_speed_m_s: 3.0,
        });
        game.advance_frame(&hit).unwrap();
    }
    assert_eq!(game.state().actors[&id("enemy")].vitality, 80);
    assert!(game.state().objects[&id("support")].destroyed);
}
