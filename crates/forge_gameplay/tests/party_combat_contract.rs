//! RPG-23 shared-domain party combat: casts, interruption, threat, death and resume.
use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId, Vec3};
use forge_gameplay::*;
use std::collections::BTreeMap;

fn id(key: &str) -> EntityId {
    EntityId::deterministic(format!("party-contract/{key}"))
}

fn hash() -> ContentHash {
    ContentHash::from_bytes([61; 32])
}

fn actor(key: &str, role: ActorRole, position: Vec3, vitality: u32) -> ActorDefinition {
    ActorDefinition {
        id: id(key),
        name: key.into(),
        role,
        position,
        max_vitality: vitality,
        protection: 0,
        inventory_capacity: 8,
        dialogue: None,
        patrol: vec![],
        flees_danger: false,
    }
}

fn simulation() -> SimulationDefinition {
    SimulationDefinition {
        abilities: vec![
            AbilityDefinition {
                id: id("ward"),
                name: "Ward".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 7,
                item_costs: vec![QuestConsumption {
                    item: id("herb"),
                    quantity: 1,
                }],
                effects: vec![AbilityEffect::Timed {
                    effect: id("ward-effect"),
                }],
            },
            AbilityDefinition {
                id: id("heal"),
                name: "Heal".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 0,
                item_costs: vec![],
                effects: vec![AbilityEffect::Heal { points: 25 }],
            },
        ],
        effects: vec![TimedEffectDefinition {
            id: id("ward-effect"),
            name: "Ward".into(),
            duration_ms: 60_000,
            attack_protection_bonus: 10,
            stacking: EffectStacking::Refresh,
            exclusive_with: vec![],
        }],
        actor_abilities: BTreeMap::from([(id("player"), vec![id("ward"), id("heal")])]),
        ..SimulationDefinition::default()
    }
}

fn rules() -> PartyCombatDefinition {
    PartyCombatDefinition {
        threat: Some(ThreatDefinition::default()),
        counterattack: Some(CounterattackDefinition { every_hits: 1 }),
        death_return: Some(DeathReturnDefinition {
            anchor: ReturnAnchor::Place { place: id("camp") },
            vitality: 5,
        }),
        cast_times: BTreeMap::from([(id("ward"), 1_000), (id("heal"), 1_000)]),
        ..PartyCombatDefinition::default()
    }
}

fn configured() -> GameplayDocument {
    let document = GameplayDocument {
        schema: GAMEPLAY_SCHEMA.into(),
        version: GAMEPLAY_VERSION,
        module_id: ModuleId::deterministic("party-contract/module"),
        area_id: AreaId::deterministic("party-contract/area"),
        profile: RulesProfile {
            id: "party-contract/profile".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 3.0,
            attack_damage: 10,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 128,
            max_events_per_tick: 128,
            environment: None,
        },
        creator: None,
        narrative: None,
        factions: None,
        simulation: None,
        scripting: None,
        cinematics: None,
        audio: None,
        player: id("player"),
        actors: vec![
            actor("player", ActorRole::Player, Vec3::ZERO, 10),
            actor("enemy", ActorRole::Enemy, Vec3::new(1.0, 0.0, 0.0), 30),
        ],
        items: vec![ItemDefinition {
            rules: None,
            id: id("herb"),
            name: "Herb".into(),
            max_stack: 10,
        }],
        objects: vec![ObjectDefinition {
            id: id("herb-pickup"),
            name: "Herbs".into(),
            position: Vec3::new(0.5, 0.0, 0.0),
            kind: ObjectKind::Pickup {
                item: id("herb"),
                quantity: 2,
            },
            physics: ObjectPhysics::default(),
        }],
        places: vec![PlaceDefinition {
            id: id("camp"),
            name: "Camp".into(),
            position: Vec3::new(5.0, 0.0, 0.0),
            links: vec![],
        }],
        dialogues: vec![],
        quests: vec![],
    };
    document
        .with_simulation_definition(Some(simulation()))
        .unwrap()
        .with_party_combat_definition(Some(rules()))
        .unwrap()
}

fn session() -> GameSession {
    GameSession::new(configured(), hash()).unwrap()
}

fn visible() -> ActionObservation {
    ActionObservation {
        line_of_sight: true,
        ..ActionObservation::default()
    }
}

fn request(game: &GameSession, key: &str, action: GameAction) -> GameRequest {
    GameRequest {
        command_id: CommandId::deterministic(format!("party-contract/{key}")),
        expected_sequence: game.state().sequence,
        actor: id("player"),
        action,
    }
}

fn execute(game: &mut GameSession, key: &str, action: GameAction) -> GameReceipt {
    let request = request(game, key, action);
    let observation = ActionObservation {
        confirmed_contact: matches!(request.action, GameAction::Attack { .. }),
        ..visible()
    };
    game.execute(&request, observation).unwrap()
}

fn stock(game: &mut GameSession) {
    execute(
        game,
        "pickup",
        GameAction::Pickup {
            object: id("herb-pickup"),
        },
    );
}

fn frame(game: &GameSession, step_ns: u64) -> PhysicsFrame {
    PhysicsFrame {
        source_hash: game.source_hash(),
        tick: game.state().tick + 1,
        simulation_step_ns: Some(step_ns),
        actors: vec![],
        objects: vec![],
        contacts: vec![],
        heat: vec![],
        danger: vec![],
    }
}

fn party_event(receipt: &GameReceipt) -> Vec<&PartyCombatEvent> {
    receipt
        .events
        .iter()
        .filter_map(|event| match event {
            GameplayEvent::PartyCombat { event } => Some(event),
            _ => None,
        })
        .collect()
}

fn pending(game: &GameSession) -> PendingCast {
    game.pending_casts().first().copied().expect("one cast")
}

fn inventory(game: &GameSession, item: EntityId) -> u32 {
    game.state().actors[&id("player")]
        .inventory
        .get(&item)
        .copied()
        .unwrap_or(0)
}

#[test]
fn cast_starts_without_cost_and_only_the_owner_can_interrupt_it() {
    let mut game = session();
    stock(&mut game);
    let receipt = execute(
        &mut game,
        "start",
        GameAction::UseAbility {
            ability: id("ward"),
            target: id("player"),
        },
    );
    let cast = pending(&game);
    assert_eq!(
        party_event(&receipt),
        vec![&PartyCombatEvent::CastStarted { cast }]
    );
    assert_eq!(game.state().actors[&id("player")].stamina, 100);
    assert_eq!(inventory(&game, id("herb")), 2);
    assert!(game.state().simulation.as_ref().unwrap().effects.is_empty());

    let intruder = GameRequest {
        command_id: CommandId::deterministic("party-contract/intruder"),
        expected_sequence: game.state().sequence,
        actor: id("enemy"),
        action: GameAction::CancelEffect { instance: cast.id },
    };
    assert!(game.execute(&intruder, visible()).is_err());
    assert_eq!(game.pending_casts(), vec![cast]);

    let cancelled = execute(
        &mut game,
        "cancel",
        GameAction::CancelEffect { instance: cast.id },
    );
    assert_eq!(
        party_event(&cancelled),
        vec![&PartyCombatEvent::CastInterrupted {
            cast,
            reason: CastInterruptReason::ActorInterrupted,
        }]
    );
    assert!(game.pending_casts().is_empty());
    assert_eq!(game.state().actors[&id("player")].stamina, 100);
    assert_eq!(inventory(&game, id("herb")), 2);
    assert!(game.state().simulation.as_ref().unwrap().effects.is_empty());

    // A scheduled completion for an interrupted cast cannot start a new one.
    let mut stale = request(
        &game,
        "stale-completion",
        GameAction::UseAbility {
            ability: id("ward"),
            target: id("player"),
        },
    );
    stale.command_id = GameSession::completion_command_id(&cast);
    assert!(game.execute(&stale, visible()).is_err());
    assert!(game.pending_casts().is_empty());

    let document = game.document().clone();
    let bytes = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, hash(), &bytes, false).unwrap();
    assert!(resumed.pending_casts().is_empty());
    assert_eq!(inventory(&resumed, id("herb")), 2);
}

#[test]
fn due_completion_is_one_receipt_and_survives_a_resume() {
    let mut game = session();
    stock(&mut game);
    execute(
        &mut game,
        "start",
        GameAction::UseAbility {
            ability: id("ward"),
            target: id("player"),
        },
    );
    let cast = pending(&game);
    game.advance_frame(&frame(&game, 1_000_000_000)).unwrap();
    assert_eq!(
        game.state().simulation.as_ref().unwrap().elapsed_ns,
        1_000_000_000
    );

    let completion = game.pending_cast_completion_request(&cast);
    let receipt = game.execute(&completion, visible()).unwrap();
    let events = party_event(&receipt);
    assert!(matches!(
        events.as_slice(),
        [PartyCombatEvent::CastCompleted { cast: done }] if *done == cast
    ));
    assert!(receipt.events.iter().any(|event| matches!(
        event,
        GameplayEvent::AbilityUsed { ability, .. } if *ability == id("ward")
    )));
    assert_eq!(game.state().actors[&id("player")].stamina, 93);
    assert_eq!(inventory(&game, id("herb")), 1);
    assert_eq!(game.state().simulation.as_ref().unwrap().effects.len(), 1);
    assert!(game.pending_casts().is_empty());

    let after = game.state().clone();
    let retry = game.execute(&completion, visible()).unwrap();
    assert_eq!(retry, receipt);
    assert_eq!(game.state(), &after);

    let document = game.document().clone();
    let bytes = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, hash(), &bytes, false).unwrap();
    assert_eq!(resumed.state().actors[&id("player")].stamina, 93);
    assert_eq!(inventory(&resumed, id("herb")), 1);
    assert_eq!(
        resumed.state().simulation.as_ref().unwrap().effects.len(),
        1
    );
    assert!(resumed.pending_casts().is_empty());
}

#[test]
fn occluded_completion_does_not_consume_the_authored_cost() {
    let mut game = session();
    stock(&mut game);
    execute(
        &mut game,
        "start-occluded",
        GameAction::UseAbility {
            ability: id("ward"),
            target: id("player"),
        },
    );
    let cast = pending(&game);
    game.advance_frame(&frame(&game, 1_000_000_000)).unwrap();
    let completion = game.pending_cast_completion_request(&cast);
    let receipt = game
        .execute(&completion, ActionObservation::default())
        .unwrap();
    assert_eq!(
        party_event(&receipt),
        vec![&PartyCombatEvent::CastInterrupted {
            cast,
            reason: CastInterruptReason::CompletionRefused,
        }]
    );
    assert_eq!(inventory(&game, id("herb")), 2);
    assert_eq!(game.state().actors[&id("player")].stamina, 100);
    assert!(game.state().simulation.as_ref().unwrap().effects.is_empty());
    assert!(game.pending_casts().is_empty());
    let document = game.document().clone();
    GameSession::resume(document, hash(), &game.save_bytes().unwrap(), false).unwrap();
}

#[test]
fn refused_completion_records_an_interruption_without_any_debit() {
    let mut game = session();
    execute(
        &mut game,
        "start",
        GameAction::UseAbility {
            ability: id("heal"),
            target: id("player"),
        },
    );
    let cast = pending(&game);
    game.advance_frame(&frame(&game, 1_000_000_000)).unwrap();
    assert_eq!(game.due_pending_casts(), vec![cast]);
    let completion = game.pending_cast_completion_request(&cast);
    let receipt = game.execute(&completion, visible()).unwrap();
    assert_eq!(
        party_event(&receipt),
        vec![&PartyCombatEvent::CastInterrupted {
            cast,
            reason: CastInterruptReason::CompletionRefused,
        }]
    );
    assert!(
        receipt
            .events
            .iter()
            .all(|event| !matches!(event, GameplayEvent::AbilityUsed { .. }))
    );
    assert_eq!(game.state().actors[&id("player")].stamina, 100);
    assert!(game.pending_casts().is_empty());
    // Replaying the recorded receipt is idempotent; it cannot start another cast.
    let retry = game.execute(&completion, visible()).unwrap();
    assert_eq!(retry, receipt);
    assert!(game.pending_casts().is_empty());
    let document = game.document().clone();
    let bytes = game.save_bytes().unwrap();
    GameSession::resume(document, hash(), &bytes, false).unwrap();
}

#[test]
fn lethal_counter_returns_the_player_and_interrupts_their_cast_once() {
    let mut game = session();
    stock(&mut game);
    execute(
        &mut game,
        "start",
        GameAction::UseAbility {
            ability: id("ward"),
            target: id("player"),
        },
    );
    let cast = pending(&game);
    let receipt = execute(
        &mut game,
        "attack",
        GameAction::Attack {
            target: id("enemy"),
        },
    );
    let events = party_event(&receipt);
    assert!(events.iter().any(|event| matches!(
        event,
        PartyCombatEvent::ThreatRaised {
            amount: 10,
            total: 10,
            ..
        }
    )));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, PartyCombatEvent::Counterattacked { amount: 10, .. }))
    );
    assert!(events.iter().any(|event| matches!(
        event,
        PartyCombatEvent::CastInterrupted {
            cast: interrupted,
            reason: CastInterruptReason::ActorDefeated,
        } if *interrupted == cast
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        PartyCombatEvent::ActorDefeated { actor } if *actor == id("player")
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        PartyCombatEvent::ActorReturned {
            actor,
            anchor: ReturnAnchor::Place { place },
            vitality: 5,
        } if *actor == id("player") && *place == id("camp")
    )));

    let player = &game.state().actors[&id("player")];
    assert_eq!(player.vitality, 5);
    assert_eq!(player.position, Vec3::new(5.0, 0.0, 0.0));
    assert_eq!(player.stamina, 95);
    assert_eq!(game.state().actors[&id("enemy")].vitality, 20);
    assert_eq!(game.state().actors[&id("enemy")].stamina, 95);
    assert!(game.pending_casts().is_empty());
    assert_eq!(game.state().actors[&id("player")].inventory[&id("herb")], 2);

    let document = game.document().clone();
    let bytes = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, hash(), &bytes, false).unwrap();
    assert_eq!(resumed.state().actors[&id("player")].vitality, 5);
    assert_eq!(
        resumed.state().actors[&id("player")].position,
        Vec3::new(5.0, 0.0, 0.0)
    );
    let combat = resumed
        .state()
        .simulation
        .as_ref()
        .and_then(|simulation| simulation.party_combat.as_ref())
        .unwrap();
    assert_eq!(combat.threat_of(id("enemy"), id("player")), 10);
    assert_eq!(combat.pending_casts.len(), 0);
}

#[test]
fn authored_rules_round_trip_and_keep_the_previous_document_when_absent() {
    let document = configured();
    assert!(document.party_combat_rules().is_some());
    let disabled = document.with_party_combat_definition(None).unwrap();
    assert!(disabled.party_combat_rules().is_none());
    let text = serde_json::to_string(&disabled).unwrap();
    assert!(!text.contains("\"party_combat\""));
    assert!(
        document
            .with_party_combat_definition(None)
            .unwrap()
            .with_party_combat_definition(Some(rules()))
            .unwrap()
            .validate()
            .is_ok()
    );
}

#[test]
fn ability_range_boundary_and_refusal_preserve_authored_costs() {
    let mut definition = simulation();
    definition.abilities[0].target = AbilityTarget::AnyLivingActor;
    definition.abilities[0].range_m = 3.0;
    for (distance, accepted) in [(3.0, true), (3.01, false)] {
        let mut document = configured()
            .with_party_combat_definition(None)
            .unwrap()
            .with_simulation_definition(Some(definition.clone()))
            .unwrap();
        document.actors[1].position = Vec3::new(distance, 0.0, 0.0);
        let mut game = GameSession::new(document, hash()).unwrap();
        stock(&mut game);
        let before = game.save_bytes().unwrap();
        let request = request(
            &game,
            "range-boundary",
            GameAction::UseAbility {
                ability: id("ward"),
                target: id("enemy"),
            },
        );
        let result = game.execute(&request, visible());
        assert_eq!(result.is_ok(), accepted);
        let player = &game.state().actors[&id("player")];
        if accepted {
            assert_eq!(player.stamina, 93);
            assert_eq!(player.inventory[&id("herb")], 1);
        } else {
            assert_eq!(player.stamina, 100);
            assert_eq!(player.inventory[&id("herb")], 2);
            assert_eq!(before, game.save_bytes().unwrap());
        }
    }
}
