//! Encounter experience sharing, derived ranks and progression handover.
use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId, Vec3};
use forge_gameplay::*;

fn id(key: &str) -> EntityId {
    EntityId::deterministic(format!("progression/{key}"))
}

fn source_hash() -> ContentHash {
    ContentHash::from_bytes([83; 32])
}

fn actor(actor: EntityId, role: ActorRole, position: Vec3) -> ActorDefinition {
    ActorDefinition {
        id: actor,
        name: "Personnage".into(),
        role,
        position,
        max_vitality: if role == ActorRole::Player { 100 } else { 5 },
        protection: 0,
        inventory_capacity: 8,
        dialogue: None,
        patrol: vec![],
        flees_danger: false,
    }
}

fn document(area: &str) -> GameplayDocument {
    GameplayDocument {
        schema: GAMEPLAY_SCHEMA.into(),
        version: GAMEPLAY_VERSION,
        module_id: ModuleId::deterministic("progression/module"),
        area_id: AreaId::deterministic(area),
        profile: RulesProfile {
            id: "progression.profile".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 3.0,
            attack_damage: 120,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 64,
            max_events_per_tick: 64,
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
            actor(id("player"), ActorRole::Player, Vec3::ZERO),
            actor(id("enemy"), ActorRole::Enemy, Vec3::new(1.0, 0.0, 0.0)),
        ],
        items: vec![],
        objects: vec![],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    }
}

fn configured(area: &str, reward: Option<u32>, thresholds: Option<Vec<u32>>) -> GameplayDocument {
    let mut simulation = SimulationDefinition {
        clock: SimulationClockDefinition {
            start_day: 1,
            start_minute: 8 * 60,
            milliseconds_per_minute: 1_000,
        },
        events: vec![CalendarEventDefinition {
            id: id("event"),
            name: "Arrivée".into(),
            first_minute: 0,
            repeat_every_minutes: None,
        }],
        encounters: vec![EncounterDefinition {
            id: id("encounter"),
            name: "Embuscade".into(),
            event: id("event"),
            participants: vec![id("enemy")],
            condition: Condition::Always,
            rearm: EncounterRearm::Once,
        }],
        ..SimulationDefinition::default()
    };
    if let Some(reward) = reward {
        simulation
            .encounter_experience
            .insert(id("encounter"), reward);
    }
    simulation.progression = thresholds.map(|thresholds| ProgressionDefinition { thresholds });
    document(area)
        .with_simulation_definition(Some(simulation))
        .unwrap()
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

fn activate(game: &mut GameSession) {
    let activated = game.advance_frame(&frame(game, 1_000_000)).unwrap();
    assert!(
        activated
            .events
            .iter()
            .any(|event| matches!(event, GameplayEvent::EncounterActivated { .. }))
    );
    game.advance_frame(&frame(game, 1_000_000)).unwrap();
    assert!(!game.state().requires_physics_revalidation);
}

fn attack(game: &mut GameSession, actor: EntityId, target: EntityId) -> GameReceipt {
    let sequence = game.state().sequence;
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic(format!("progression/attack/{sequence}/{actor}")),
            expected_sequence: sequence,
            actor,
            action: GameAction::Attack { target },
        },
        ActionObservation {
            line_of_sight: true,
            confirmed_contact: true,
            water_contact: false,
        },
    )
    .unwrap()
}

fn award(receipt: &GameReceipt) -> &ExperienceAward {
    receipt
        .events
        .iter()
        .find_map(|event| match event {
            GameplayEvent::ExperienceAwarded { award } => Some(award),
            _ => None,
        })
        .unwrap()
}

fn cooperative(
    reward: Option<u32>,
    thresholds: Option<Vec<u32>>,
    presence: &[EntityId],
) -> GameSession {
    let mut game = GameSession::new_cooperative_party(
        configured("coop", reward, thresholds),
        source_hash(),
        &[(id("guest"), Vec3::new(0.5, 0.0, 0.0))],
    )
    .unwrap();
    game.declare_zone_presence(EncounterPresence::from_seats(presence.to_vec()))
        .unwrap();
    game
}

#[test]
fn experience_is_shared_once_and_survives_a_later_disconnect() {
    let mut game = cooperative(Some(5), Some(vec![10, 30]), &[id("player"), id("guest")]);
    activate(&mut game);
    let receipt = attack(&mut game, id("player"), id("enemy"));
    let awarded = award(&receipt);
    assert_eq!(awarded.reward, 5);
    assert_eq!(awarded.recipients, vec![id("player"), id("guest")]);
    assert_eq!(awarded.shares, vec![3, 2]);
    assert_eq!(game.actor_experience(id("player")), Some(3));
    assert_eq!(game.actor_experience(id("guest")), Some(2));
    assert_eq!(game.actor_rank(id("player")), Some(1));
    assert_eq!(game.state().simulation.as_ref().unwrap().awards.len(), 1);

    game.declare_zone_presence(EncounterPresence::from_seats(vec![id("guest")]))
        .unwrap();
    game.advance_frame(&frame(&game, 1_000_000)).unwrap();
    assert_eq!(game.actor_experience(id("player")), Some(3));
    assert_eq!(game.actor_experience(id("guest")), Some(2));
    assert_eq!(game.state().simulation.as_ref().unwrap().awards.len(), 1);

    let bytes = game.save_cooperative_bytes().unwrap();
    let resumed = game.clone().resume_cooperative(&bytes).unwrap();
    assert_eq!(resumed.actor_experience(id("player")), Some(3));
    assert_eq!(resumed.actor_experience(id("guest")), Some(2));
    assert_eq!(resumed.actor_rank(id("guest")), Some(1));
}

#[test]
fn a_player_absent_before_the_defeat_receives_nothing() {
    let mut game = cooperative(Some(5), None, &[id("player")]);
    activate(&mut game);
    let receipt = attack(&mut game, id("player"), id("enemy"));
    let awarded = award(&receipt);
    assert_eq!(awarded.recipients, vec![id("player")]);
    assert_eq!(awarded.shares, vec![5]);
    assert_eq!(game.actor_experience(id("player")), Some(5));
    assert_eq!(game.actor_experience(id("guest")), Some(0));
}

#[test]
fn different_progression_profiles_keep_distinct_ranks_after_resume() {
    for (thresholds, expected_rank) in [(vec![10, 30], 2), (vec![20, 40], 1)] {
        let mut game = cooperative(Some(15), Some(thresholds), &[id("player")]);
        activate(&mut game);
        assert_eq!(game.actor_rank(id("player")), Some(1));

        let receipt = attack(&mut game, id("player"), id("enemy"));
        assert_eq!(award(&receipt).shares, vec![15]);
        assert_eq!(game.actor_experience(id("player")), Some(15));
        assert_eq!(game.actor_rank(id("player")), Some(expected_rank));

        let saved = game.save_cooperative_bytes().unwrap();
        let resumed = game.resume_cooperative(&saved).unwrap();
        assert_eq!(resumed.actor_experience(id("player")), Some(15));
        assert_eq!(resumed.actor_rank(id("player")), Some(expected_rank));
        assert_eq!(resumed.state().simulation.as_ref().unwrap().awards.len(), 1);
    }
}

#[test]
fn a_defeated_player_is_not_eligible_but_keeps_seat_order_determinism() {
    let mut game = cooperative(Some(5), None, &[id("guest"), id("player")]);
    activate(&mut game);
    attack(&mut game, id("enemy"), id("guest"));
    let receipt = attack(&mut game, id("player"), id("enemy"));
    let awarded = award(&receipt);
    assert_eq!(awarded.recipients, vec![id("player")]);
    assert_eq!(awarded.shares, vec![5]);
    assert_eq!(game.actor_experience(id("guest")), Some(0));
    assert_eq!(game.actor_experience(id("player")), Some(5));
}

#[test]
fn a_disabled_progression_preserves_identity_and_old_saves_still_resume() {
    let legacy = configured("legacy", None, None);
    let authored = serde_json::to_string(&legacy).unwrap();
    assert!(!authored.contains("\"experience\""));
    assert!(!authored.contains("\"encounter_experience\""));
    assert!(!authored.contains("\"progression\""));
    let hash = legacy.functional_hash().unwrap();
    let mut replayed = legacy.clone();
    let simulation = replayed.simulation.as_mut().unwrap();
    simulation.encounter_experience.clear();
    simulation.progression = None;
    assert_eq!(hash, replayed.functional_hash().unwrap());

    let game = GameSession::new(legacy.clone(), source_hash()).unwrap();
    let bytes = game.save_bytes().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(!text.contains("\"experience\""));
    assert!(!text.contains("\"encounter_experience\""));
    assert!(!text.contains("\"progression\""));
    assert!(!text.contains("\"awards\""));
    assert!(!text.contains("\"transfers\""));
    let resumed = GameSession::resume(legacy, source_hash(), &bytes, false).unwrap();
    assert_eq!(resumed.actor_experience(id("player")), Some(0));

    assert_ne!(
        hash,
        configured("legacy", Some(5), None)
            .functional_hash()
            .unwrap()
    );
    assert_ne!(
        hash,
        configured("legacy", None, Some(vec![10]))
            .functional_hash()
            .unwrap()
    );
    assert!(
        GameSession::resume(
            configured("legacy", Some(5), None),
            source_hash(),
            &bytes,
            false
        )
        .is_err()
    );
}

#[test]
fn progression_can_be_authored_from_a_new_document_without_losing_simulation() {
    let initial = document("authoring");
    let original = initial.clone();
    let first = initial
        .with_progression_definition(Some(ProgressionDefinition {
            thresholds: vec![10, 30],
        }))
        .unwrap();
    let second = initial
        .with_progression_definition(Some(ProgressionDefinition {
            thresholds: vec![20, 40],
        }))
        .unwrap();
    assert_eq!(initial, original);
    assert!(initial.with_progression_definition(None).is_err());
    assert_eq!(
        first
            .simulation
            .as_ref()
            .unwrap()
            .progression
            .as_ref()
            .unwrap()
            .rank_for(15),
        2
    );
    assert_eq!(
        second
            .simulation
            .as_ref()
            .unwrap()
            .progression
            .as_ref()
            .unwrap()
            .rank_for(15),
        1
    );
    assert!(
        initial
            .with_progression_definition(Some(ProgressionDefinition {
                thresholds: vec![10, 10],
            }))
            .is_err()
    );
    assert_eq!(initial, original);

    let with_encounter = configured("authoring", Some(5), None);
    let before = with_encounter.clone();
    let edited = with_encounter
        .with_progression_definition(Some(ProgressionDefinition {
            thresholds: vec![10],
        }))
        .unwrap();
    let disabled = edited.with_progression_definition(None).unwrap();
    assert_eq!(disabled, before);
    assert_eq!(with_encounter, before);
}

#[test]
fn authoring_rejects_invalid_thresholds_rewards_and_edits_through_the_document_api() {
    let document = configured("validation", Some(5), Some(vec![10, 30]));
    document.validate().unwrap();

    let mut duplicate = document.clone();
    duplicate.simulation.as_mut().unwrap().progression = Some(ProgressionDefinition {
        thresholds: vec![10, 10],
    });
    assert!(duplicate.validate().is_err());

    let mut zero = document.clone();
    zero.simulation.as_mut().unwrap().progression = Some(ProgressionDefinition {
        thresholds: vec![0],
    });
    assert!(zero.validate().is_err());

    let mut unknown = document.clone();
    unknown
        .simulation
        .as_mut()
        .unwrap()
        .encounter_experience
        .insert(id("missing"), 1);
    assert!(unknown.validate().is_err());

    let mut too_many = document.clone();
    too_many.simulation.as_mut().unwrap().progression = Some(ProgressionDefinition {
        thresholds: (1..=u32::try_from(MAX_RANKS).unwrap()).collect(),
    });
    assert!(too_many.validate().is_err());

    let disabled = configured("validation", None, None);
    let baseline = disabled.functional_hash().unwrap();
    let edited = disabled
        .with_progression_definition(Some(ProgressionDefinition {
            thresholds: vec![10],
        }))
        .unwrap();
    assert_ne!(baseline, edited.functional_hash().unwrap());
    assert_eq!(
        edited
            .with_progression_definition(None)
            .unwrap()
            .functional_hash()
            .unwrap(),
        baseline
    );
}

#[test]
fn a_passage_without_experience_or_simulation_is_a_no_op() {
    let hash = source_hash();
    let mut origin = GameSession::new(document("plain-a"), hash).unwrap();
    let mut destination = GameSession::new(document("plain-b"), hash).unwrap();
    let before = origin.state().clone();
    assert!(
        origin
            .carry_campaign_progression_to(&mut destination, id("player"), id("player"), 1)
            .unwrap()
            .is_none()
    );
    assert_eq!(origin.state(), &before);
    assert_eq!(origin.campaign_progression_transfers().count(), 0);
    let text = String::from_utf8(destination.save_bytes().unwrap()).unwrap();
    assert!(!text.contains("progression_transfers"));
}

#[test]
fn experience_reaches_a_zone_without_simulation_and_resumes() {
    let hash = source_hash();
    let mut origin = GameSession::new(configured("a", Some(5), Some(vec![10])), hash).unwrap();
    activate(&mut origin);
    attack(&mut origin, id("player"), id("enemy"));
    assert_eq!(origin.actor_experience(id("player")), Some(5));

    let mut destination = GameSession::new(document("plain"), hash).unwrap();
    let transfer = origin
        .carry_campaign_progression_to(&mut destination, id("player"), id("player"), 1)
        .unwrap()
        .unwrap();
    assert_eq!(transfer.experience, 5);
    assert_eq!(origin.actor_experience(id("player")), Some(0));
    assert_eq!(origin.actor_experience(id("guest")), None);
    assert_eq!(destination.actor_experience(id("player")), Some(5));
    assert_eq!(destination.campaign_progression_transfers().count(), 1);
    assert!(destination.document().simulation.is_none());

    let document = destination.document().clone();
    let bytes = destination.save_bytes().unwrap();
    let resumed = GameSession::resume(document, hash, &bytes, false).unwrap();
    assert_eq!(resumed.actor_experience(id("player")), Some(5));
    assert_eq!(resumed.campaign_progression_transfers().count(), 1);
}

#[test]
fn progression_follows_residence_and_never_doubles_on_return() {
    let hash = source_hash();
    let mut origin = GameSession::new(configured("a", Some(5), Some(vec![10])), hash).unwrap();
    activate(&mut origin);
    attack(&mut origin, id("player"), id("enemy"));
    assert_eq!(origin.actor_experience(id("player")), Some(5));

    let mut destination = GameSession::new(configured("b", Some(5), Some(vec![10])), hash).unwrap();
    let transfer = origin
        .carry_campaign_progression_to(&mut destination, id("player"), id("player"), 1)
        .unwrap()
        .unwrap();
    assert_eq!(transfer.experience, 5);
    assert_eq!(origin.actor_experience(id("player")), Some(0));
    assert_eq!(destination.actor_experience(id("player")), Some(5));
    assert_eq!(origin.campaign_progression_transfers().count(), 1);
    assert_eq!(destination.campaign_progression_transfers().count(), 1);

    let origin_document = origin.document().clone();
    let origin_bytes = origin.save_bytes().unwrap();
    let mut origin = GameSession::resume(origin_document, hash, &origin_bytes, false).unwrap();
    assert_eq!(origin.actor_experience(id("player")), Some(0));

    let destination_document = destination.document().clone();
    let destination_bytes = destination.save_bytes().unwrap();
    let mut destination =
        GameSession::resume(destination_document, hash, &destination_bytes, false).unwrap();
    assert_eq!(destination.actor_experience(id("player")), Some(5));

    assert!(
        destination
            .carry_campaign_progression_to(&mut origin, id("player"), id("player"), 2)
            .unwrap()
            .is_some()
    );
    assert_eq!(origin.actor_experience(id("player")), Some(5));
    assert_eq!(destination.actor_experience(id("player")), Some(0));
    assert!(
        destination
            .carry_campaign_progression_to(&mut origin, id("player"), id("player"), 2)
            .is_err()
    );
}
