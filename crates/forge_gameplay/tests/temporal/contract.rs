//! Lot D acceptance oracles; register the integration target after runtime wiring.
use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId, Vec3};
use forge_gameplay::*;
use serde_json::json;
use std::collections::BTreeMap;

fn id(name: &str) -> EntityId {
    EntityId::deterministic(format!("temporal/{name}"))
}

fn fixture() -> GameplayDocument {
    let mut document: GameplayDocument=serde_json::from_value(json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("temporal"),
        "area_id":AreaId::deterministic("temporal"),"player":id("player"),
        "profile":{"id":"temporal.minimal","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
            "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "actors":[
            {"id":id("player"),"name":"Player","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":3,"inventory_capacity":8,"dialogue":null,"patrol":[],"flees_danger":false},
            {"id":id("enemy"),"name":"Enemy","role":"enemy","position":{"x":1,"y":0,"z":0},"max_vitality":1000,"protection":0,"inventory_capacity":8,"dialogue":null,"patrol":[],"flees_danger":false},
            {"id":id("participant"),"name":"Participant","role":"enemy","position":{"x":1.5,"y":0,"z":0},"max_vitality":40,"protection":0,"inventory_capacity":8,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[{"id":id("herb"),"name":"Herb","max_stack":8}],"objects":[],"places":[],"dialogues":[],"quests":[]
    })).unwrap();
    document.objects.push(ObjectDefinition {
        id: id("pickup"),
        name: "Herbs".into(),
        position: Vec3::new(0.5, 0.0, 0.0),
        kind: ObjectKind::Pickup {
            item: id("herb"),
            quantity: 8,
        },
        physics: ObjectPhysics::default(),
    });
    let simulation = SimulationDefinition {
        effects: vec![TimedEffectDefinition {
            id: id("ward"),
            name: "Ward".into(),
            duration_ms: 100,
            attack_protection_bonus: 10,
            stacking: EffectStacking::Reject,
            exclusive_with: vec![],
        }],
        abilities: vec![
            AbilityDefinition {
                id: id("protect"),
                name: "Protect".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 5,
                item_costs: vec![QuestConsumption {
                    item: id("herb"),
                    quantity: 1,
                }],
                effects: vec![AbilityEffect::Timed { effect: id("ward") }],
            },
            AbilityDefinition {
                id: id("heal"),
                name: "Heal".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 7,
                item_costs: vec![QuestConsumption {
                    item: id("herb"),
                    quantity: 1,
                }],
                effects: vec![AbilityEffect::Heal { points: 25 }],
            },
        ],
        actor_abilities: BTreeMap::from([(id("player"), vec![id("protect"), id("heal")])]),
        ..SimulationDefinition::default()
    };
    document
        .with_simulation_definition(Some(simulation))
        .unwrap()
}

fn session(document: GameplayDocument) -> GameSession {
    GameSession::new(document, ContentHash::from_bytes([71; 32])).unwrap()
}

fn act_as(
    game: &mut GameSession,
    actor: EntityId,
    action: GameAction,
) -> Result<GameReceipt, GameplayError> {
    let sequence = game.state().sequence;
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic(format!("temporal/{sequence}")),
            expected_sequence: sequence,
            actor,
            action,
        },
        ActionObservation {
            line_of_sight: true,
            confirmed_contact: true,
            water_contact: false,
        },
    )
}

fn act(game: &mut GameSession, action: GameAction) -> Result<GameReceipt, GameplayError> {
    act_as(game, id("player"), action)
}

fn prepared(document: GameplayDocument) -> GameSession {
    let mut game = session(document);
    act(
        &mut game,
        GameAction::Pickup {
            object: id("pickup"),
        },
    )
    .unwrap();
    game
}

fn frame(game: &GameSession, step_ns: u64) -> PhysicsFrame {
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

fn step(game: &mut GameSession, step_ns: u64) -> PhysicsFrameReceipt {
    game.advance_frame(&frame(game, step_ns)).unwrap()
}

fn protect(game: &mut GameSession) -> Result<GameReceipt, GameplayError> {
    act(
        game,
        GameAction::UseAbility {
            ability: id("protect"),
            target: id("player"),
        },
    )
}

#[test]
fn ability_costs_and_healing_are_atomic_and_retry_preserves_source() {
    let document = fixture();
    let source = serde_json::to_vec(&document).unwrap();
    let mut game = prepared(document);
    act_as(
        &mut game,
        id("enemy"),
        GameAction::Attack {
            target: id("player"),
        },
    )
    .unwrap();
    assert_eq!(game.state().actors[&id("player")].vitality, 83);
    let receipt = act(
        &mut game,
        GameAction::UseAbility {
            ability: id("heal"),
            target: id("player"),
        },
    )
    .unwrap();
    assert!(
        receipt
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::Healed { amount: 17, .. }))
    );
    assert_eq!(game.state().actors[&id("player")].vitality, 100);
    assert_eq!(game.state().actors[&id("player")].stamina, 93);
    assert_eq!(game.state().actors[&id("player")].inventory[&id("herb")], 7);
    let before = game.save_bytes().unwrap();
    assert_eq!(
        game.execute(&receipt.request, ActionObservation::default())
            .unwrap(),
        receipt
    );
    assert_eq!(game.save_bytes().unwrap(), before);
    assert!(
        act(
            &mut game,
            GameAction::UseAbility {
                ability: id("heal"),
                target: id("player")
            }
        )
        .is_err()
    );
    assert_eq!(game.save_bytes().unwrap(), before);
    assert_eq!(serde_json::to_vec(game.document()).unwrap(), source);
}

#[test]
fn timed_protection_uses_the_same_calculation_and_expires_once_after_resume() {
    let document = fixture();
    let mut game = prepared(document.clone());
    protect(&mut game).unwrap();
    assert_eq!(game.effective_attack_protection(id("player")), Some(13));
    act_as(
        &mut game,
        id("enemy"),
        GameAction::Attack {
            target: id("player"),
        },
    )
    .unwrap();
    assert_eq!(game.state().actors[&id("player")].vitality, 93);
    step(&mut game, 50_000_000);
    let saved = game.save_bytes().unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["version"],
        5
    );
    let mut resumed = GameSession::resume(document, game.source_hash(), &saved, false).unwrap();
    let observed = frame(&resumed, 50_000_000);
    let expired = resumed.advance_frame(&observed).unwrap();
    assert_eq!(
        expired
            .events
            .iter()
            .filter(|event| matches!(
                event,
                GameplayEvent::TimedEffectEnded {
                    reason: EffectEndReason::Expired,
                    ..
                }
            ))
            .count(),
        1
    );
    assert_eq!(resumed.effective_attack_protection(id("player")), Some(3));
    let before = resumed.save_bytes().unwrap();
    assert_eq!(resumed.advance_frame(&observed).unwrap(), expired);
    assert_eq!(resumed.save_bytes().unwrap(), before);
    assert!(
        !step(&mut resumed, 1_000_000)
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::TimedEffectEnded { .. }))
    );
}

#[test]
fn rejection_stacking_refresh_and_cancellation_preserve_their_individual_causes() {
    let mut rejected = prepared(fixture());
    protect(&mut rejected).unwrap();
    let before = rejected.save_bytes().unwrap();
    assert!(protect(&mut rejected).is_err());
    assert_eq!(rejected.save_bytes().unwrap(), before);
    let mut document = fixture();
    document.simulation.as_mut().unwrap().effects[0].stacking =
        EffectStacking::Stack { max_instances: 2 };
    let mut stacked = prepared(document);
    protect(&mut stacked).unwrap();
    protect(&mut stacked).unwrap();
    assert_eq!(stacked.effective_attack_protection(id("player")), Some(23));
    let before = stacked.save_bytes().unwrap();
    assert!(protect(&mut stacked).is_err());
    assert_eq!(stacked.save_bytes().unwrap(), before);
    let mut document = fixture();
    document.simulation.as_mut().unwrap().effects[0].stacking = EffectStacking::Refresh;
    let mut refreshed = prepared(document);
    protect(&mut refreshed).unwrap();
    step(&mut refreshed, 50_000_000);
    let receipt = protect(&mut refreshed).unwrap();
    assert_eq!(
        receipt
            .events
            .iter()
            .filter(|event| matches!(
                event,
                GameplayEvent::TimedEffectEnded {
                    reason: EffectEndReason::Refreshed,
                    ..
                }
            ))
            .count(),
        1
    );
    assert_eq!(
        refreshed.state().simulation.as_ref().unwrap().effects.len(),
        1
    );
    assert!(
        !step(&mut refreshed, 50_000_000)
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::TimedEffectEnded { .. }))
    );
    let instance = *refreshed
        .state()
        .simulation
        .as_ref()
        .unwrap()
        .effects
        .keys()
        .next()
        .unwrap();
    let cancelled = act(&mut refreshed, GameAction::CancelEffect { instance }).unwrap();
    assert_eq!(
        cancelled.events,
        vec![GameplayEvent::TimedEffectEnded {
            instance,
            reason: EffectEndReason::Cancelled
        }]
    );
    let before = refreshed.save_bytes().unwrap();
    assert!(act(&mut refreshed, GameAction::CancelEffect { instance }).is_err());
    assert_eq!(refreshed.save_bytes().unwrap(), before);
    assert!(
        !step(&mut refreshed, 100_000_000)
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::TimedEffectEnded { .. }))
    );
}

#[test]
fn an_incompatible_later_effect_rolls_back_earlier_healing_and_all_costs() {
    let mut document = fixture();
    document.simulation.as_mut().unwrap().abilities[0]
        .effects
        .insert(0, AbilityEffect::Heal { points: 25 });
    let mut game = prepared(document);
    protect(&mut game).unwrap();
    act_as(
        &mut game,
        id("enemy"),
        GameAction::Attack {
            target: id("player"),
        },
    )
    .unwrap();
    assert_eq!(game.state().actors[&id("player")].vitality, 93);
    let before = game.save_bytes().unwrap();
    assert!(protect(&mut game).is_err());
    assert_eq!(game.save_bytes().unwrap(), before);
}

fn with_encounter(mut document: GameplayDocument, rearm: EncounterRearm) -> GameplayDocument {
    let simulation = document.simulation.as_mut().unwrap();
    simulation.events.push(CalendarEventDefinition {
        id: id("arrival"),
        name: "Arrival".into(),
        first_minute: 0,
        repeat_every_minutes: Some(1),
    });
    simulation.encounters.push(EncounterDefinition {
        id: id("encounter"),
        name: "Encounter".into(),
        event: id("arrival"),
        participants: vec![id("participant")],
        condition: Condition::Always,
        rearm,
    });
    document.validate().unwrap();
    document
}

#[test]
fn scheduled_events_resume_without_repeating_the_already_crossed_boundary() {
    let mut document = fixture();
    document.simulation.as_mut().unwrap().events = vec![
        CalendarEventDefinition {
            id: id("once"),
            name: "Once".into(),
            first_minute: 0,
            repeat_every_minutes: None,
        },
        CalendarEventDefinition {
            id: id("repeat"),
            name: "Repeat".into(),
            first_minute: 1,
            repeat_every_minutes: Some(2),
        },
    ];
    let mut game = session(document.clone());
    assert_eq!(
        step(&mut game, 500_000_000)
            .events
            .iter()
            .filter(|event| matches!(event, GameplayEvent::CalendarTriggered { .. }))
            .count(),
        1
    );
    assert_eq!(
        step(&mut game, 500_000_000)
            .events
            .iter()
            .filter(|event| matches!(event, GameplayEvent::CalendarTriggered { .. }))
            .count(),
        1
    );
    let mut resumed = GameSession::resume(
        document.clone(),
        game.source_hash(),
        &game.save_bytes().unwrap(),
        false,
    )
    .unwrap();
    assert!(
        !step(&mut resumed, 1_000_000_000)
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::CalendarTriggered { .. }))
    );
    let events = step(&mut resumed, 1_000_000_000).events;
    assert!(events.iter().any(|event|matches!(event,GameplayEvent::CalendarTriggered {event,cycle:1,..} if *event==id("repeat"))));
    let moment = document
        .simulation
        .as_ref()
        .unwrap()
        .clock
        .moment_at(resumed.state().simulation.as_ref().unwrap().elapsed_ns)
        .unwrap();
    assert_eq!(
        moment,
        CalendarMoment {
            day: 1,
            hour: 8,
            minute: 3
        }
    );
}

#[test]
fn one_shot_participants_are_absent_then_present_and_do_not_duplicate_after_resume() {
    let document = with_encounter(fixture(), EncounterRearm::Once);
    let mut game = session(document.clone());
    assert!(!game.state().actors[&id("participant")].active);
    assert!(
        act(
            &mut game,
            GameAction::Attack {
                target: id("participant")
            }
        )
        .is_err()
    );
    step(&mut game, 1_000_000);
    step(&mut game, 1_000_000);
    assert!(game.state().actors[&id("participant")].active);
    assert_eq!(
        game.state().simulation.as_ref().unwrap().activations.len(),
        1
    );
    step(&mut game, 1_000_000_000);
    let mut resumed = GameSession::resume(
        document,
        game.source_hash(),
        &game.save_bytes().unwrap(),
        false,
    )
    .unwrap();
    step(&mut resumed, 1_000_000_000);
    assert_eq!(
        resumed
            .state()
            .simulation
            .as_ref()
            .unwrap()
            .activations
            .len(),
        1
    );
}

#[test]
fn recurring_encounter_requires_defeat_and_cooldown_before_rearming_the_same_ids() {
    let document = with_encounter(
        fixture(),
        EncounterRearm::AfterDefeat {
            cooldown_minutes: 1,
        },
    );
    let mut game = session(document.clone());
    step(&mut game, 1_000_000);
    step(&mut game, 1_000_000);
    for _ in 0..2 {
        act(
            &mut game,
            GameAction::Attack {
                target: id("participant"),
            },
        )
        .unwrap();
    }
    assert_eq!(game.state().actors[&id("participant")].vitality, 0);
    step(&mut game, 900_000_000);
    assert_eq!(
        game.state().simulation.as_ref().unwrap().activations.len(),
        1
    );
    step(&mut game, 100_000_000);
    step(&mut game, 1_000_000);
    assert_eq!(game.state().actors[&id("participant")].vitality, 40);
    let activations = &game.state().simulation.as_ref().unwrap().activations;
    assert_eq!(activations.len(), 2);
    assert_eq!(activations[1].previous_vitality[&id("participant")], 0);
    assert!(
        GameSession::resume(
            document,
            game.source_hash(),
            &game.save_bytes().unwrap(),
            false
        )
        .is_ok()
    );
}

#[test]
fn excessive_calendar_work_or_invalid_step_leaves_the_entire_frame_unchanged() {
    let mut document = fixture();
    let simulation = document.simulation.as_mut().unwrap();
    simulation.clock.milliseconds_per_minute = 1;
    simulation.events = (0..MAX_CALENDAR_EVENTS)
        .map(|index| CalendarEventDefinition {
            id: id(&format!("event-{index}")),
            name: format!("Event {index}"),
            first_minute: 0,
            repeat_every_minutes: Some(1),
        })
        .collect();
    let mut game = session(document);
    let before = game.save_bytes().unwrap();
    assert!(game.advance_frame(&frame(&game, 1_000_000_000)).is_err());
    assert_eq!(game.save_bytes().unwrap(), before);
    assert!(game.advance_frame(&frame(&game, 0)).is_err());
    assert!(
        game.advance_frame(&frame(&game, MAX_SIMULATION_STEP_NS + 1))
            .is_err()
    );
    assert_eq!(game.save_bytes().unwrap(), before);
}

#[test]
fn timed_effect_exclusivity_is_symmetric_and_refusal_keeps_costs_unchanged() {
    let mut document = fixture();
    let simulation = document.simulation.as_mut().unwrap();
    let mut opposing = simulation.effects[0].clone();
    opposing.id = id("opposing-ward");
    opposing.name = "Opposing ward".into();
    // Only the original effect declares the exclusion: both application orders
    // must enforce the same author constraint.
    simulation.effects[0].exclusive_with.push(opposing.id);
    simulation.effects.push(opposing);
    let mut ability = simulation.abilities[0].clone();
    ability.id = id("opposing-protect");
    ability.effects = vec![AbilityEffect::Timed {
        effect: id("opposing-ward"),
    }];
    simulation.abilities.push(ability);
    simulation
        .actor_abilities
        .get_mut(&id("player"))
        .unwrap()
        .push(id("opposing-protect"));
    document.validate().unwrap();
    for (first, second) in [
        (id("protect"), id("opposing-protect")),
        (id("opposing-protect"), id("protect")),
    ] {
        let mut game = prepared(document.clone());
        act(
            &mut game,
            GameAction::UseAbility {
                ability: first,
                target: id("player"),
            },
        )
        .unwrap();
        let before = game.save_bytes().unwrap();
        assert!(
            act(
                &mut game,
                GameAction::UseAbility {
                    ability: second,
                    target: id("player")
                }
            )
            .is_err()
        );
        assert_eq!(game.save_bytes().unwrap(), before);
    }
}

#[test]
fn calendar_definitions_reject_timestamps_that_overflow_before_runtime() {
    let mut document = fixture();
    let simulation = document.simulation.as_mut().unwrap();
    simulation.clock.milliseconds_per_minute = 3_600_000;
    simulation.events.push(CalendarEventDefinition {
        id: id("overflow"),
        name: "Overflow".into(),
        first_minute: 1_000_000_000,
        repeat_every_minutes: None,
    });
    assert!(document.validate().is_err());
    let simulation = document.simulation.as_mut().unwrap();
    simulation.events[0].first_minute = 0;
    simulation.events[0].repeat_every_minutes = Some(1_000_000_000);
    assert!(document.validate().is_err());
    let simulation = document.simulation.as_mut().unwrap();
    simulation.events[0].repeat_every_minutes = Some(1);
    simulation.encounters.push(EncounterDefinition {
        id: id("overflow-encounter"),
        name: "Overflow encounter".into(),
        event: id("overflow"),
        participants: vec![id("participant")],
        condition: Condition::Always,
        rearm: EncounterRearm::AfterDefeat {
            cooldown_minutes: 1_000_000_000,
        },
    });
    assert!(document.validate().is_err());
}

#[test]
fn a_recurrent_encounter_requires_future_calendar_occurrences() {
    let mut document = with_encounter(
        fixture(),
        EncounterRearm::AfterDefeat {
            cooldown_minutes: 1,
        },
    );
    document.simulation.as_mut().unwrap().events[0].repeat_every_minutes = None;
    assert!(document.validate().is_err());
}

#[test]
fn rpg25_solo_suspension_compared_with_continuous_encounter() {
    // Test harness only: withholding frames models a suspended solo simulation.
    // It does not activate or validate a product pause or a server protocol.
    let mut baseline = None;
    for trial in 1..=3 {
        let mut paused = prepared(fixture());
        let mut continuous = prepared(fixture());
        protect(&mut paused).unwrap();
        protect(&mut continuous).unwrap();
        step(&mut paused, 50_000_000);
        step(&mut continuous, 50_000_000);
        let frozen = paused.save_bytes().unwrap();
        // The continuous driver advances two seconds explicitly; this does not
        // measure real decision time or the product scheduler.
        let mut continuous_expirations = 0;
        for _ in 0..20 {
            continuous_expirations += step(&mut continuous, 100_000_000)
                .events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        GameplayEvent::TimedEffectEnded {
                            reason: EffectEndReason::Expired,
                            ..
                        }
                    )
                })
                .count();
        }
        assert_eq!(paused.save_bytes().unwrap(), frozen);
        assert_eq!(paused.state().tick, 1);
        assert_eq!(
            paused.state().simulation.as_ref().unwrap().elapsed_ns,
            50_000_000
        );
        assert_eq!(continuous.state().tick, 21);
        assert_eq!(
            continuous.state().simulation.as_ref().unwrap().elapsed_ns,
            2_050_000_000
        );
        assert_eq!(paused.effective_attack_protection(id("player")), Some(13));
        assert_eq!(
            continuous.effective_attack_protection(id("player")),
            Some(3)
        );
        assert_eq!(continuous_expirations, 1);
        let attack = GameAction::Attack {
            target: id("player"),
        };
        let paused_attack = act_as(&mut paused, id("enemy"), attack.clone()).unwrap();
        let continuous_attack = act_as(&mut continuous, id("enemy"), attack).unwrap();
        assert_eq!(paused.state().actors[&id("player")].vitality, 93);
        assert_eq!(continuous.state().actors[&id("player")].vitality, 83);
        let before_retry = paused.save_bytes().unwrap();
        assert_eq!(
            paused
                .execute(&paused_attack.request, ActionObservation::default())
                .unwrap(),
            paused_attack
        );
        assert_eq!(paused.save_bytes().unwrap(), before_retry);
        for game in [&paused, &continuous] {
            assert_eq!(game.state().actors[&id("enemy")].vitality, 1000);
            assert_eq!(game.state().actors[&id("player")].stamina, 95);
            assert_eq!(game.state().actors[&id("player")].inventory[&id("herb")], 7);
        }
        let expiry = step(&mut paused, 50_000_000);
        assert_eq!(
            expiry
                .events
                .iter()
                .filter(|event| matches!(
                    event,
                    GameplayEvent::TimedEffectEnded {
                        reason: EffectEndReason::Expired,
                        ..
                    }
                ))
                .count(),
            1
        );
        assert_eq!(paused.effective_attack_protection(id("player")), Some(3));
        let result = (
            paused.save_bytes().unwrap(),
            continuous.save_bytes().unwrap(),
        );
        if let Some(expected) = &baseline {
            assert_eq!(&result, expected);
        } else {
            baseline = Some(result);
        }
        println!(
            "RPG-25 trial={trial} paused_attack={:?} continuous_attack={:?} paused_expiry={:?}",
            paused_attack.events, continuous_attack.events, expiry.events
        );
    }
}

fn gear_document() -> GameplayDocument {
    let source = fixture();
    let mut charm = source.item(id("herb")).unwrap().clone();
    charm.rules = Some(ItemRules {
        version: 1,
        equipment: Some(EquipmentDefinition {
            slot: EquipmentSlot::Accessory,
            attack_protection_bonus: 4,
            required_ability: Some(id("protect")),
        }),
        unit_price: None,
    });
    source.with_item_definition(charm).unwrap()
}

fn wear_charm(equip: bool) -> GameAction {
    GameAction::SetEquipment {
        slot: EquipmentSlot::Accessory,
        item: equip.then(|| id("herb")),
    }
}

#[test]
fn equipment_and_timed_protection_have_independent_causes_across_resume() {
    let source = gear_document();
    let player = id("player");
    let mut game = prepared(source.clone());
    let observe = |g: &GameSession, bonus: u32| {
        assert_eq!(g.document().actor(player).unwrap().protection, 3);
        assert_eq!(g.effective_attack_protection(player), Some(3 + bonus));
        assert_eq!(g.effective_attack_protection(id("enemy")), Some(0));
    };
    observe(&game, 0);
    let equip = act(&mut game, wear_charm(true)).unwrap();
    assert_eq!(game.state().actors[&player].inventory[&id("herb")], 8);
    observe(&game, 4);
    protect(&mut game).unwrap();
    observe(&game, 14);
    let bytes = game.save_bytes().unwrap();
    let mut game = GameSession::resume(source.clone(), game.source_hash(), &bytes, false).unwrap();
    observe(&game, 14);
    let removal = act(&mut game, wear_charm(false)).unwrap();
    let after = game.state().clone();
    assert_eq!(
        game.execute(&removal.request, ActionObservation::default())
            .unwrap(),
        removal
    );
    assert_eq!(
        game.execute(&equip.request, ActionObservation::default())
            .unwrap(),
        equip
    );
    assert!(act(&mut game, wear_charm(false)).is_err());
    assert_eq!(game.state(), &after);
    observe(&game, 10);
    step(&mut game, 100_000_000);
    observe(&game, 0);
    let after = game.save_bytes().unwrap();
    let restored = GameSession::resume(source.clone(), game.source_hash(), &after, false).unwrap();
    observe(&restored, 0);
    assert_eq!(restored.save_bytes().unwrap(), after);

    let mut tampered: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    tampered["state"]["actors"][player.to_string()]
        .as_object_mut()
        .unwrap()
        .remove("equipped");
    tampered["state_hash"] = json!(forge_core::canonical_json_sha256(&tampered["state"]).unwrap());
    assert!(
        GameSession::resume(
            source,
            game.source_hash(),
            &serde_json::to_vec(&tampered).unwrap(),
            false
        )
        .is_err()
    );
}

#[test]
fn equipment_requires_ownership_slot_and_skill_then_releases_the_last_unit() {
    let mut source = gear_document();
    let mut empty = session(source.clone());
    assert!(act(&mut empty, wear_charm(true)).is_err());
    let mut unskilled = source.clone();
    unskilled
        .simulation
        .as_mut()
        .unwrap()
        .actor_abilities
        .remove(&id("player"));
    assert!(act(&mut prepared(unskilled), wear_charm(true)).is_err());
    source.objects[0].kind = ObjectKind::Pickup {
        item: id("herb"),
        quantity: 1,
    };
    let mut game = prepared(source.clone());
    let before = game.state().clone();
    assert!(
        act(
            &mut game,
            GameAction::SetEquipment {
                slot: EquipmentSlot::Head,
                item: Some(id("herb"))
            }
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    act(&mut game, wear_charm(true)).unwrap();
    protect(&mut game).unwrap();
    assert!(game.state().actors[&id("player")].equipped.is_empty());
    assert_eq!(game.effective_attack_protection(id("player")), Some(13));
    let bytes = game.save_bytes().unwrap();
    assert_eq!(
        GameSession::resume(source.clone(), game.source_hash(), &bytes, false)
            .unwrap()
            .state(),
        game.state()
    );
    let mut bad = source.items[0].clone();
    bad.rules.as_mut().unwrap().version += 1;
    assert!(source.with_item_definition(bad).is_err());
    let mut bad = source.items[0].clone();
    bad.rules
        .as_mut()
        .unwrap()
        .equipment
        .as_mut()
        .unwrap()
        .required_ability = Some(id("absent"));
    assert!(source.with_item_definition(bad).is_err());
    let legacy = fixture();
    assert!(legacy.items[0].rules.is_none());
    assert!(
        serde_json::to_value(&legacy.items[0])
            .unwrap()
            .get("rules")
            .is_none()
    );
    let old = prepared(legacy);
    let old_save = old.save_bytes().unwrap();
    let value: serde_json::Value = serde_json::from_slice(&old_save).unwrap();
    assert_eq!(value["version"], 5);
    assert!(
        value["state"]["actors"][id("player").to_string()]
            .get("equipped")
            .is_none()
    );
}

#[test]
fn solo_v2_carries_equipment_both_ways_and_rejects_missing_ability_atomically() {
    let source = gear_document();
    let mut origin = prepared(source.clone());
    act(&mut origin, wear_charm(true)).unwrap();
    let mut target_document = source.clone();
    target_document.area_id = AreaId::deterministic("temporal/other-zone");
    let mut incompatible = target_document.clone();
    incompatible
        .simulation
        .as_mut()
        .unwrap()
        .actor_abilities
        .get_mut(&id("player"))
        .unwrap()
        .retain(|ability| *ability != id("protect"));
    let mut denied = session(incompatible);
    let before_origin = origin.state().clone();
    let before_denied = denied.state().clone();
    assert!(origin.carry_linked_solo_v2(&mut denied, 1).is_err());
    assert_eq!(origin.state(), &before_origin);
    assert_eq!(denied.state(), &before_denied);

    let mut mismatched = target_document.clone();
    mismatched
        .items
        .iter_mut()
        .find(|item| item.id == id("herb"))
        .unwrap()
        .rules
        .as_mut()
        .unwrap()
        .equipment
        .as_mut()
        .unwrap()
        .attack_protection_bonus += 1;
    let mut denied = session(mismatched);
    let before_denied = denied.state().clone();
    assert!(origin.carry_linked_solo_v2(&mut denied, 1).is_err());
    assert_eq!(origin.state(), &before_origin);
    assert_eq!(denied.state(), &before_denied);

    let mut limited = target_document.clone();
    limited
        .actors
        .iter_mut()
        .find(|actor| actor.id == id("player"))
        .unwrap()
        .inventory_capacity = 4;
    let mut denied = session(limited);
    let before_denied = denied.state().clone();
    assert!(origin.carry_linked_solo_v2(&mut denied, 1).is_err());
    assert_eq!(origin.state(), &before_origin);
    assert_eq!(denied.state(), &before_denied);

    let mut target = session(target_document);
    let before_target = target.state().clone();
    assert!(origin.carry_linked_solo_v2(&mut target, 0).is_err());
    assert_eq!(origin.state(), &before_origin);
    assert_eq!(target.state(), &before_target);
    let first = origin
        .carry_linked_solo_v2(&mut target, 1)
        .unwrap()
        .unwrap();
    assert_eq!(
        first
            .equipment
            .as_ref()
            .unwrap()
            .get(&EquipmentSlot::Accessory),
        Some(&id("herb"))
    );
    assert!(origin.state().actors[&id("player")].inventory.is_empty());
    assert!(origin.state().actors[&id("player")].equipped.is_empty());
    assert_eq!(
        target.state().actors[&id("player")]
            .equipped
            .get(&EquipmentSlot::Accessory),
        Some(&id("herb"))
    );
    target
        .carry_linked_solo_v2(&mut origin, 2)
        .unwrap()
        .unwrap();
    assert_eq!(
        origin.state().actors[&id("player")].inventory[&id("herb")],
        8
    );
    assert_eq!(
        origin.state().actors[&id("player")]
            .equipped
            .get(&EquipmentSlot::Accessory),
        Some(&id("herb"))
    );
    assert!(target.state().actors[&id("player")].inventory.is_empty());
}

#[test]
fn player_height_preserves_old_documents_and_rejects_incompatible_resumes() {
    let original = fixture();
    let old = serde_json::to_value(&original).unwrap();
    assert!(old["simulation"].get("player_body").is_none());
    let roundtrip: GameplayDocument = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(&roundtrip).unwrap(), old);
    assert_eq!(
        roundtrip.player_standing_height_m().to_bits(),
        1.75_f32.to_bits()
    );
    let source = ContentHash::from_bytes([71; 32]);
    let saved = session(original.clone()).save_bytes().unwrap();
    assert!(GameSession::resume(roundtrip, source, &saved, false).is_ok());
    let mut altered = original.clone();
    altered.simulation.as_mut().unwrap().player_body = Some(PlayerBodyProfile {
        version: 1,
        standing_height_m: 1.9,
    });
    assert!(altered.validate().is_ok());
    assert!(GameSession::resume(altered, source, &saved, true).is_err());
    for (version, height) in [(0, 1.8), (1, 1.19), (1, 2.21), (1, f32::NAN)] {
        let mut bad = original.clone();
        bad.simulation.as_mut().unwrap().player_body = Some(PlayerBodyProfile {
            version,
            standing_height_m: height,
        });
        assert!(bad.validate().is_err());
    }
}

#[test]
fn player_follow_policy_preserves_old_saves_and_rejects_invalid_targets() {
    let original = fixture();
    let encoded = serde_json::to_value(&original).unwrap();
    assert!(encoded["simulation"].get("player_followers").is_none());
    let restored: GameplayDocument = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(serde_json::to_value(&restored).unwrap(), encoded);
    let saved = session(original.clone()).save_bytes().unwrap();
    assert!(
        GameSession::resume(restored, ContentHash::from_bytes([71; 32]), &saved, false).is_ok()
    );

    let mut friendly = original.clone();
    friendly
        .actors
        .iter_mut()
        .find(|actor| actor.id == id("enemy"))
        .unwrap()
        .role = ActorRole::Friendly;
    let friendly_saved = session(friendly.clone()).save_bytes().unwrap();
    friendly
        .simulation
        .as_mut()
        .unwrap()
        .player_followers
        .insert(
            id("enemy"),
            PlayerFollowPolicy {
                version: 1,
                stop_distance_m: 1.5,
            },
        );
    assert!(friendly.validate().is_ok());
    assert!(
        GameSession::resume(
            friendly.clone(),
            ContentHash::from_bytes([71; 32]),
            &friendly_saved,
            true
        )
        .is_err()
    );
    for (actor, version, distance) in [
        (id("player"), 1, 1.5),
        (id("participant"), 1, 1.5),
        (id("missing"), 1, 1.5),
        (id("enemy"), 0, 1.5),
        (id("enemy"), 1, 0.49),
        (id("enemy"), 1, 10.1),
        (id("enemy"), 1, f32::NAN),
    ] {
        let mut bad = friendly.clone();
        let followers = &mut bad.simulation.as_mut().unwrap().player_followers;
        followers.clear();
        followers.insert(
            actor,
            PlayerFollowPolicy {
                version,
                stop_distance_m: distance,
            },
        );
        assert!(bad.validate().is_err());
    }
}

#[test]
fn spell_preparation_is_required_free_and_persistent() {
    let ability = id("heal");
    let player = id("player");
    let profile = GameInterface {
        preparation_slots: 1,
        spells: [ability].into(),
        ..GameInterface::default()
    };
    let document = fixture().with_game_interface(Some(profile)).unwrap();
    let mut game = prepared(document.clone());
    act_as(
        &mut game,
        id("enemy"),
        GameAction::Attack { target: player },
    )
    .unwrap();
    let cast = GameAction::UseAbility {
        ability,
        target: player,
    };
    let before = game.save_bytes().unwrap();
    assert!(act(&mut game, cast.clone()).is_err());
    assert_eq!(game.save_bytes().unwrap(), before);
    let inventory = game.state().actors[&player].inventory.clone();
    let prepare = GameAction::PrepareSpell {
        ability,
        prepared: true,
    };
    act(&mut game, prepare.clone()).unwrap();
    assert!(act(&mut game, prepare).is_err());
    assert_eq!(game.state().actors[&player].inventory, inventory);
    let saved = game.save_bytes().unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["version"],
        13
    );
    let mut preferences = document.game_interface().unwrap().clone();
    preferences.show_hints = false;
    let revised = document
        .with_game_interface(Some(preferences.clone()))
        .unwrap();
    let changed = ContentHash::from_bytes([82; 32]);
    assert!(GameSession::resume(revised, changed, &saved, true).is_ok());
    preferences.preparation_slots = 2;
    let revised = document.with_game_interface(Some(preferences)).unwrap();
    assert!(matches!(
        GameSession::resume(revised, changed, &saved, true),
        Err(GameplayError::IncompatibleSave(_))
    ));
    let mut resumed = GameSession::resume(document, game.source_hash(), &saved, false).unwrap();
    assert!(resumed.prepared_spells(player).contains(&ability));
    act(&mut resumed, cast).unwrap();
    assert_eq!(resumed.state().actors[&player].vitality, 100);
}
