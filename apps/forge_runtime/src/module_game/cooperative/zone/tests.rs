use super::*;
use crate::module_game::cooperative::party_wire::PartyIntent;
use crate::module_game::installed_fixture::Fixture;
use bevy::{prelude::Camera3d, time::TimeUpdateStrategy};
use forge_assets::governed_import::{
    GOVERNED_IMPORT_SCHEMA, GOVERNED_IMPORT_VERSION, GovernedImportCatalog,
};
use forge_core::{AreaId, ContentHash, ModuleId, ProjectId, bytes_sha256};
use forge_delivery::{
    module_builder::{ExportMetadata, ExportedModule, build_module_with_origin},
    module_runtime::LoadedModuleZone,
    module_runtime::{load, prepare_cooperative_party, verify_transport_revision},
};
use forge_gameplay::{
    AbilityDefinition, AbilityEffect, AbilityTarget, ActionObservation, ActorDefinition, ActorRole,
    Condition, CounterattackDefinition, DeathReturnDefinition, DialogueChoice, DialogueDefinition,
    DialogueEffect, DialogueNode, EffectStacking, GameAction, GameRequest, GameplayDocument,
    GameplayEvent, ObjectDefinition, ObjectKind, ObjectPhysics, PartyCombatDefinition,
    PartyCombatEvent, PlaceDefinition, QuestDefinition, ReturnAnchor, ThreatDefinition,
    TimedEffectDefinition, TradeStack,
};
use forge_project::{
    HeightSamplingAlgorithm,
    authoring::new_terrain,
    module_package::{ModulePassage, ModuleRights},
    sampled_terrain::{HeightEncoding, SAMPLED_TERRAIN_SCHEMA, SampledTerrainSource},
    terrain_edit::{TerrainAction, TerrainEdit},
    workspace::export::{ModuleAreaArchive, ModuleExportSnapshot},
    zone_authoring::session::ZoneEditSession,
};
use serde_json::json;
use std::collections::BTreeMap;

const PROJECT: &str = "coop-two-worlds";

pub(in crate::module_game::cooperative) fn passage_quest() -> [EntityId; 4] {
    ["guide", "quest", "node", "accept"]
        .map(|part| EntityId::deterministic(format!("coop-worlds/{part}")))
}

pub(in crate::module_game::cooperative) fn place_seat_near_passage(zone: &mut Zone, index: usize) {
    let body = zone.state().seats[index].body.unwrap();
    let mut transform = zone.app.world_mut().get_mut::<Transform>(body).unwrap();
    transform.translation.x = if index == 0 { -0.75 } else { 0.75 };
    transform.translation.z = -2.0;
}

pub(in crate::module_game::cooperative) fn delivery_quest() -> [EntityId; 4] {
    ["caretaker", "delivery", "delivery-node", "hand-over"]
        .map(|part| EntityId::deterministic(format!("coop-worlds/{part}")))
}

#[derive(Clone, Copy)]
pub(in crate::module_game::cooperative) enum LinkedScenario {
    Standard,
    CampEnemy(EntityId),
    CampEncounter(EntityId),
    CampEncounterTimed(EntityId),
    Progression(EntityId),
    PersonalScopes,
    SoloClearArrival(EntityId),
    ReturnDoor(EntityId),
    DeliveryReward(EntityId),
    PartyCombat,
}

#[expect(
    clippy::too_many_lines,
    reason = "The fixture defines a complete cooperative area with shared entity and passage identities."
)]
fn area(
    key: &str,
    floor: f32,
    player: EntityId,
    pickup: EntityId,
    door: Option<EntityId>,
    scenario: LinkedScenario,
    sources: &mut BTreeMap<ContentHash, Vec<u8>>,
) -> ModuleAreaArchive {
    let mut terrain = new_terrain(PROJECT, key, key).unwrap();
    let raster = floor.to_le_bytes().repeat(256 * 256);
    let sha256 = bytes_sha256(&raster);
    sources.insert(sha256, raster);
    terrain.schema_version = 4;
    terrain.height_sampling.algorithm = HeightSamplingAlgorithm::SampledRasterV1;
    terrain.height_sampling.base_frequency_cycles_per_m = 1.0;
    terrain.sampled_source = Some(SampledTerrainSource {
        schema: SAMPLED_TERRAIN_SCHEMA.into(),
        schema_version: 1,
        width: 256,
        height: 256,
        origin_xz_m: [-256.0, -256.0],
        sample_spacing_m: 2.0,
        outside_height_m: 0.0,
        encoding: HeightEncoding::Float32Le,
        samples_sha256: sha256,
    });
    let area_id = terrain.area_id;
    let item = EntityId::deterministic("coop-worlds/item");
    let mut document: GameplayDocument = serde_json::from_value(json!({
        "schema": "forge.gameplay", "version": 1, "module_id": ModuleId::deterministic(PROJECT),
        "area_id": area_id, "player": player,
        "profile": {"id": "forge.gate3-minimal", "version": 1, "interaction_range_m": 3.0,
            "attack_range_m": 2.0, "attack_damage": 20, "attack_stamina_cost": 5,
            "max_stamina": 100, "max_action_receipts": 512, "max_events_per_tick": 128},
        "actors": [{"id": player, "name": "Joueur", "role": "player",
            "position": {"x": 0.0, "y": floor + 2.0, "z": 0.0},
            "max_vitality": 100, "protection": 0, "inventory_capacity": 12,
            "dialogue": null, "patrol": [], "flees_danger": false}],
        "items": [{"id": item, "name": "Jeton", "max_stack": 4}],
        "objects": [], "places": [], "dialogues": [], "quests": []
    }))
    .unwrap();
    document.objects.push(ObjectDefinition {
        id: pickup,
        name: "Jeton".into(),
        position: forge_core::Vec3::new(0.75, floor + 1.0, 0.0),
        kind: ObjectKind::Pickup { item, quantity: 1 },
        physics: ObjectPhysics::default(),
    });
    let return_door = match scenario {
        LinkedScenario::ReturnDoor(id) => Some(id),
        _ => None,
    };
    if let Some(door) = door.or(return_door) {
        document.objects.push(ObjectDefinition {
            id: door,
            name: "Porte".into(),
            position: forge_core::Vec3::new(0.0, floor + 1.0, -3.0),
            kind: ObjectKind::Door {
                initially_open: false,
            },
            physics: ObjectPhysics::default(),
        });
    }
    let camp = door.is_some();
    let [guide, quest, node, choice] = if camp {
        passage_quest()
    } else {
        delivery_quest()
    };
    let dialogue = EntityId::deterministic(format!("coop-worlds/{key}/dialogue"));
    let mut effects = vec![DialogueEffect::AcceptQuest { quest }];
    if !camp {
        effects.push(DialogueEffect::CompleteQuest { quest });
    }
    document.actors.push(ActorDefinition {
        id: guide,
        name: if camp { "Guide" } else { "Gardienne" }.into(),
        role: ActorRole::Friendly,
        position: forge_core::Vec3::new(2.0, floor + 1.0, 0.0),
        max_vitality: 100,
        protection: 0,
        inventory_capacity: 2,
        dialogue: Some(dialogue),
        patrol: Vec::new(),
        flees_danger: false,
    });
    if !camp
        && matches!(
            scenario,
            LinkedScenario::SoloClearArrival(_) | LinkedScenario::ReturnDoor(_)
        )
    {
        document.objects[0].position.z = 1.25;
    }
    if camp
        && let LinkedScenario::CampEnemy(id)
        | LinkedScenario::CampEncounter(id)
        | LinkedScenario::CampEncounterTimed(id)
        | LinkedScenario::Progression(id)
        | LinkedScenario::SoloClearArrival(id) = scenario
    {
        let position = if matches!(
            scenario,
            LinkedScenario::Progression(_) | LinkedScenario::CampEncounterTimed(_)
        ) {
            forge_core::Vec3::new(0.9, floor + 1.0, 0.0)
        } else {
            forge_core::Vec3::new(1.5, floor + 1.0, -1.5)
        };
        document.actors.push(ActorDefinition {
            id,
            name: "Sentinelle".into(),
            role: ActorRole::Enemy,
            position,
            max_vitality: 40,
            protection: 0,
            inventory_capacity: 1,
            dialogue: None,
            patrol: Vec::new(),
            flees_danger: false,
        });
    }
    let reward_item = if !camp && let LinkedScenario::DeliveryReward(id) = scenario {
        document.items.push(forge_gameplay::ItemDefinition {
            rules: None,
            id,
            name: "Médaille".into(),
            max_stack: 1,
        });
        Some(id)
    } else {
        None
    };
    document.quests.push(QuestDefinition {
        id: quest,
        name: if camp {
            "Le jeton du camp"
        } else {
            "Livraison à la cour"
        }
        .into(),
        giver: guide,
        required_item: item,
        required_quantity: 1,
        reward_item,
        reward_quantity: u32::from(reward_item.is_some()),
    });
    document.dialogues.push(DialogueDefinition {
        id: dialogue,
        start: node,
        nodes: vec![DialogueNode {
            id: node,
            text: if camp {
                "Rapportez le jeton du camp."
            } else {
                "Avez-vous le jeton du camp ?"
            }
            .into(),
            choices: vec![DialogueChoice {
                id: choice,
                text: if camp {
                    "Je m’en occupe."
                } else {
                    "Remettre le jeton"
                }
                .into(),
                condition: if camp {
                    Condition::Always
                } else {
                    Condition::All {
                        conditions: vec![
                            Condition::Quest {
                                quest,
                                status: forge_gameplay::QuestStatus::Available,
                            },
                            Condition::HasItem { item, quantity: 1 },
                        ],
                    }
                },
                effects,
                next: None,
            }],
        }],
    });
    if camp
        && let LinkedScenario::CampEncounter(id) | LinkedScenario::CampEncounterTimed(id) = scenario
    {
        let timed = matches!(scenario, LinkedScenario::CampEncounterTimed(_));
        if timed {
            // The token is at the host's feet, clear of the sentry and the
            // second player's capsule on opposite sides of the entry.
            document.objects[0].position.x = 0.0;
            document.actors[0].protection = 3;
        }
        let ability = EntityId::deterministic("rpg25/ward");
        let effect = EntityId::deterministic("rpg25/ward-effect");
        let event = EntityId::deterministic("coop-worlds/calendar-arrival");
        document = document
            .with_simulation_definition(Some(forge_gameplay::SimulationDefinition {
                events: vec![forge_gameplay::CalendarEventDefinition {
                    id: event,
                    name: "Arrivée".into(),
                    first_minute: 0,
                    repeat_every_minutes: None,
                }],
                encounters: vec![forge_gameplay::EncounterDefinition {
                    id: EntityId::deterministic("coop-worlds/encounter"),
                    name: "Rencontre".into(),
                    event,
                    participants: vec![id],
                    condition: Condition::Always,
                    rearm: forge_gameplay::EncounterRearm::Once,
                }],
                abilities: if timed {
                    vec![AbilityDefinition {
                        id: ability,
                        name: "Protection".into(),
                        target: AbilityTarget::SelfOnly,
                        range_m: 0.0,
                        condition: Condition::Always,
                        stamina_cost: 5,
                        item_costs: vec![forge_gameplay::QuestConsumption { item, quantity: 1 }],
                        effects: vec![AbilityEffect::Timed { effect }],
                    }]
                } else {
                    Vec::new()
                },
                effects: if timed {
                    vec![TimedEffectDefinition {
                        id: effect,
                        name: "Protection".into(),
                        duration_ms: 2_000,
                        attack_protection_bonus: 10,
                        stacking: EffectStacking::Reject,
                        exclusive_with: Vec::new(),
                    }]
                } else {
                    Vec::new()
                },
                actor_abilities: if timed {
                    BTreeMap::from([(player, vec![ability])])
                } else {
                    BTreeMap::new()
                },
                ..Default::default()
            }))
            .unwrap();
    }
    if let LinkedScenario::Progression(id) = scenario {
        let event = EntityId::deterministic("coop-worlds/calendar-arrival");
        let encounter = EntityId::deterministic("coop-worlds/encounter");
        let mut simulation = forge_gameplay::SimulationDefinition {
            progression: Some(forge_gameplay::ProgressionDefinition {
                thresholds: vec![2],
            }),
            ..Default::default()
        };
        if camp {
            simulation.events = vec![forge_gameplay::CalendarEventDefinition {
                id: event,
                name: "Arrivée".into(),
                first_minute: 0,
                repeat_every_minutes: None,
            }];
            simulation.encounters = vec![forge_gameplay::EncounterDefinition {
                id: encounter,
                name: "Rencontre".into(),
                event,
                participants: vec![id],
                condition: Condition::Always,
                rearm: forge_gameplay::EncounterRearm::Once,
            }];
            simulation.encounter_experience = BTreeMap::from([(encounter, 4)]);
        }
        document = document
            .with_simulation_definition(Some(simulation))
            .unwrap();
    }
    if matches!(scenario, LinkedScenario::PersonalScopes) {
        let personal = EntityId::deterministic("coop-worlds/personal");
        let solution = EntityId::deterministic("coop-worlds/personal-solution");
        let choice = EntityId::deterministic("coop-worlds/personal-choice");
        let finish = EntityId::deterministic("coop-worlds/personal-finish");
        let reward = EntityId::deterministic("coop-worlds/personal-reward");
        document.items.push(forge_gameplay::ItemDefinition {
            rules: None,
            id: reward,
            name: "Insigne".into(),
            max_stack: 1,
        });
        document.quests.push(QuestDefinition {
            id: personal,
            name: "Enquête personnelle".into(),
            giver: guide,
            required_item: item,
            required_quantity: 1,
            reward_item: Some(reward),
            reward_quantity: 1,
        });
        document.dialogues[0].nodes[0].choices.push(DialogueChoice {
            id: choice,
            text: "Accepter l’enquête".into(),
            condition: Condition::Always,
            effects: vec![DialogueEffect::AcceptQuest { quest: personal }],
            next: None,
        });
        // The narrative must exist before the choice that references its
        // solution: `with_narrative_definition` validates the current
        // document before installing the new definition.
        document = document
            .with_narrative_definition(Some(forge_gameplay::NarrativeDefinition {
                version: 1,
                variables: Vec::new(),
                quests: vec![forge_gameplay::QuestFlow {
                    quest: personal,
                    scope: forge_gameplay::QuestScope::Personal,
                    prerequisites: Vec::new(),
                    solutions: vec![forge_gameplay::QuestSolution {
                        id: solution,
                        name: "Résoudre".into(),
                        condition: Condition::Always,
                        consume: Vec::new(),
                    }],
                    failure_condition: None,
                    journal_available: "Enquête disponible.".into(),
                    journal_active: "Enquête en cours.".into(),
                    journal_completed: "Enquête résolue.".into(),
                    journal_failed: "Enquête abandonnée.".into(),
                }],
            }))
            .unwrap();
        document.dialogues[0].nodes[0].choices.push(DialogueChoice {
            id: finish,
            text: "Résoudre l’enquête".into(),
            condition: Condition::Always,
            effects: vec![DialogueEffect::CompleteQuestSolution {
                quest: personal,
                solution,
            }],
            next: None,
        });
    }
    if matches!(scenario, LinkedScenario::PartyCombat) {
        let enemy = EntityId::deterministic("coop-worlds/party-enemy");
        let camp = EntityId::deterministic("coop-worlds/party-camp");
        let ability = EntityId::deterministic("coop-worlds/party-ward");
        let effect = EntityId::deterministic("coop-worlds/party-ward-effect");
        document.actors[0].max_vitality = 10;
        document.actors.push(ActorDefinition {
            id: enemy,
            name: "Sentinelle".into(),
            role: ActorRole::Enemy,
            position: forge_core::Vec3::new(0.6, floor + 2.0, 0.0),
            max_vitality: 40,
            protection: 0,
            inventory_capacity: 1,
            dialogue: None,
            patrol: Vec::new(),
            flees_danger: false,
        });
        document.places.push(PlaceDefinition {
            id: camp,
            name: "Camp".into(),
            position: forge_core::Vec3::new(5.0, floor + 1.0, 0.0),
            links: Vec::new(),
        });
        let simulation = forge_gameplay::SimulationDefinition {
            abilities: vec![AbilityDefinition {
                id: ability,
                name: "Protection".into(),
                target: AbilityTarget::SelfOnly,
                range_m: 0.0,
                condition: Condition::Always,
                stamina_cost: 7,
                item_costs: Vec::new(),
                effects: vec![AbilityEffect::Timed { effect }],
            }],
            effects: vec![TimedEffectDefinition {
                id: effect,
                name: "Protection".into(),
                duration_ms: 60_000,
                attack_protection_bonus: 10,
                stacking: EffectStacking::Refresh,
                exclusive_with: Vec::new(),
            }],
            actor_abilities: BTreeMap::from([(player, vec![ability])]),
            ..Default::default()
        };
        let rules = PartyCombatDefinition {
            threat: Some(ThreatDefinition::default()),
            counterattack: Some(CounterattackDefinition { every_hits: 1 }),
            death_return: Some(DeathReturnDefinition {
                anchor: ReturnAnchor::Place { place: camp },
                vitality: 5,
            }),
            cast_times: BTreeMap::from([(ability, 1_000)]),
            ..Default::default()
        };
        document = document
            .with_simulation_definition(Some(simulation))
            .unwrap()
            .with_party_combat_definition(Some(rules))
            .unwrap();
    }
    let mut zone = ZoneEditSession::from_initial_terrain(terrain).unwrap();
    if door.is_some() {
        let rename = zone
            .head()
            .prepare_terrain_action(
                TerrainAction::Edit(TerrainEdit::Rename {
                    name: "Camp des éclaireurs".into(),
                }),
                CommandId::deterministic("coop-worlds/rename-camp"),
            )
            .unwrap();
        zone.execute(&rename).unwrap();
    }
    let edit = zone
        .head()
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic(format!("coop-worlds/{key}")),
        )
        .unwrap();
    zone.execute(&edit).unwrap();
    ModuleAreaArchive {
        area_id,
        head_hash: zone.head().content_hash().unwrap(),
        bytes: zone.archive_bytes().unwrap(),
    }
}

pub(in crate::module_game::cooperative) fn linked_fixture() -> (
    Fixture,
    ModulePassage,
    [LoadedModuleZone; 2],
    ExportedModule,
) {
    linked_fixture_for(LinkedScenario::Standard)
}

/// Reuse the two exported author documents without opening a transport or adding a guest.
pub(in crate::module_game) fn solo_test_package(clear: bool) -> (Fixture, ExportedModule) {
    let enemy = EntityId::deterministic("solo-arrival/enemy");
    let scenario = if clear {
        LinkedScenario::SoloClearArrival(enemy)
    } else {
        LinkedScenario::CampEnemy(enemy)
    };
    let (fixture, _, _, exported) = linked_fixture_for(scenario);
    (fixture, exported)
}

pub(in crate::module_game) fn solo_test_package_with_return() -> (Fixture, ExportedModule) {
    let door = EntityId::deterministic("solo-arrival/return");
    let (fixture, _, _, exported) = linked_fixture_for(LinkedScenario::ReturnDoor(door));
    (fixture, exported)
}

pub(in crate::module_game::cooperative) fn linked_fixture_for(
    scenario: LinkedScenario,
) -> (
    Fixture,
    ModulePassage,
    [LoadedModuleZone; 2],
    ExportedModule,
) {
    let fixture = Fixture::new();
    let player = EntityId::deterministic("coop-worlds/player");
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let door = EntityId::deterministic("coop-worlds/door");
    let mut source_blobs = BTreeMap::new();
    let origin = area(
        "camp",
        0.0,
        player,
        pickup,
        Some(door),
        scenario,
        &mut source_blobs,
    );
    let destination = area(
        "cour",
        5.0,
        player,
        pickup,
        None,
        scenario,
        &mut source_blobs,
    );
    let passage = ModulePassage {
        required_quest: None,
        source: origin.area_id,
        door,
        destination: destination.area_id,
        arrival: None,
    };
    let mut passages = vec![passage];
    if let LinkedScenario::ReturnDoor(return_door) = scenario {
        passages.push(ModulePassage {
            required_quest: None,
            source: destination.area_id,
            door: return_door,
            destination: origin.area_id,
            arrival: None,
        });
    }
    let snapshot = ModuleExportSnapshot {
        module_id: ModuleId::deterministic(PROJECT),
        project_id: ProjectId::deterministic(PROJECT),
        primary_area: origin.area_id,
        primary_head: origin.head_hash,
        workspace_hash: None,
        creator: None,
        passages,
        zones: vec![origin, destination],
        source_blobs,
    };
    let exported = build_module_with_origin(
        &fixture.root.join("export"),
        &snapshot,
        ExportMetadata {
            name: "Le camp et la cour".into(),
            version: "1.0.0".into(),
            publisher: "OpenRPG Forge".into(),
            license_text: "Original local test fixture.".into(),
            rights: ModuleRights::PrivateLocalOnly,
        },
        GovernedImportCatalog {
            schema: GOVERNED_IMPORT_SCHEMA.into(),
            schema_version: GOVERNED_IMPORT_VERSION,
            assets: Vec::new(),
        },
        BTreeMap::new(),
        None,
    )
    .unwrap();
    let cache = fixture.root.join("cache");
    let open = |area_id: AreaId| {
        let loaded = load(&exported.package_path, area_id, Some(&cache)).unwrap();
        verify_transport_revision(&loaded, exported.transport_manifest_sha256.parse().unwrap())
            .unwrap();
        assert_eq!(loaded.manifest.passages, snapshot.passages);
        loaded
    };
    let loaded = [open(passage.source), open(passage.destination)];
    (fixture, passage, loaded, exported)
}

/// One identical input suite for the zone guard and the authority trace test.
pub(in crate::module_game::cooperative) fn step_script(pickup: EntityId) -> Vec<Input> {
    (1..=90)
        .map(|sequence| {
            let axis = match sequence {
                1..=20 => [0.0, 1.0],
                21..=40 => [1.0, 0.0],
                _ => [0.0, 0.0],
            };
            Input {
                sequence,
                axis,
                heading: if sequence % 15 == 0 { 0.35 } else { 0.0 },
                sprint: (31..=40).contains(&sequence),
                jump: sequence == 10,
                pickup: (sequence == 41).then_some(pickup),
                ..Input::default()
            }
        })
        .collect()
}

fn apply_script_input(zone: &mut Zone, input: Input) {
    let mut state = zone.state_mut();
    let seat = &mut state.seats[0];
    seat.online = true;
    seat.seen = Instant::now();
    seat.input = input;
    seat.pending_action = input.intent().map(|intent| (input.sequence, intent));
}

fn positions_in_bits(zone: &Zone) -> Vec<[u32; 3]> {
    zone.state()
        .positions()
        .map(|position| {
            [
                position.x.to_bits(),
                position.y.to_bits(),
                position.z.to_bits(),
            ]
        })
        .collect()
}

/// RPG-23: the projection guard only clears on a complete observation, so an
/// inactive or bodiless actor keeps its canonical pose while an active bodied
/// actor reports the simulated one.
#[test]
fn projection_observes_physics_only_for_active_bodied_actors() {
    let canonical = forge_core::Vec3::new(1.0, 2.0, 3.0);
    let simulated = Vec3::new(4.0, 5.0, 6.0);
    assert_eq!(
        observed_position(canonical, true, Some(simulated)),
        forge_core::Vec3::new(4.0, 5.0, 6.0)
    );
    assert_eq!(observed_position(canonical, true, None), canonical);
    assert_eq!(
        observed_position(canonical, false, Some(simulated)),
        canonical
    );
}

#[test]
fn encounter_revalidation_preserves_the_authored_spawn_and_can_be_saved() {
    let enemy = EntityId::deterministic("coop-worlds/encounter-enemy");
    let (_fixture, passage, loaded, _) = linked_fixture_for(LinkedScenario::CampEncounter(enemy));
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    let authored = zone
        .state()
        .session
        .document()
        .actor(enemy)
        .unwrap()
        .position;
    assert!(!zone.state().session.state().actors[&enemy].active);
    let body = zone.state().enemies[0].body;
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation
        .x += 8.0;
    for _ in 0..5 {
        zone.step(true).unwrap();
        if zone.state().awaits_physics_revalidation() {
            break;
        }
    }
    assert!(zone.state().awaits_physics_revalidation());
    assert!(zone.state().session.state().actors[&enemy].active);
    zone.step(true).unwrap();
    assert!(!zone.state().awaits_physics_revalidation());
    assert_eq!(
        zone.state().session.state().actors[&enemy].position,
        authored
    );
    assert!(zone.state().session.save_cooperative_bytes().is_ok());
}

#[derive(Resource, Default)]
struct PresentationFrames(u32);

fn assert_durable_equal(reference: &Zone, presented: &Zone, tick: u64) {
    let reference = reference.state().durable_view();
    let presented = presented.state().durable_view();
    assert_eq!(
        reference.inventory, presented.inventory,
        "inventaire divergent au tick {tick}"
    );
    assert_eq!(
        reference.taken, presented.taken,
        "objets pris divergents au tick {tick}"
    );
    assert_eq!(
        reference.combat, presented.combat,
        "combat divergent au tick {tick}"
    );
    assert_eq!(
        reference.doors, presented.doors,
        "portes divergentes au tick {tick}"
    );
    assert_eq!(
        reference.door_action, presented.door_action,
        "résultats de porte divergents au tick {tick}"
    );
    assert_eq!(
        reference.quests, presented.quests,
        "quêtes divergentes au tick {tick}"
    );
    assert_eq!(
        reference.progression, presented.progression,
        "progression divergente au tick {tick}"
    );
    let key = |action: Option<ActionResult>| {
        action.map(|action| {
            (
                action.sequence,
                action.accepted,
                action.attack_target,
                action.dialogue_speaker,
            )
        })
    };
    assert_eq!(
        reference.action.into_iter().map(key).collect::<Vec<_>>(),
        presented.action.into_iter().map(key).collect::<Vec<_>>(),
        "résultats d’action divergents au tick {tick}"
    );
}

#[test]
fn friendly_npc_virtual_capsule_blocks_only_occupied_door() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let head = loaded[0].zone.head();
    let (mut session, _) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let door = session.document().object(passage.door).unwrap();
    let half = door.physics.body_half_extents_m;
    let position = door.position;
    let mut shape =
        bevy_rapier3d::rapier::prelude::ColliderBuilder::cuboid(half.x, half.y, half.z).build();
    shape.set_translation(Vec3::new(position.x, position.y, position.z));
    let friendly = passage_quest()[0];
    assert!(friendly_door_clearance(&session, &shape));
    session.observe_position(friendly, position).unwrap();
    assert!(!friendly_door_clearance(&session, &shape));
    session
        .observe_position(
            friendly,
            forge_core::Vec3::new(position.x + 5.0, position.y, position.z),
        )
        .unwrap();
    assert!(friendly_door_clearance(&session, &shape));
}

#[test]
fn coop_equipment_and_module_prices_use_authoritative_rules_and_resume() {
    use super::super::party_wire::{PartyCatalog, PartyIntent, PartyView};
    use forge_gameplay::{EquipmentDefinition, EquipmentSlot, ItemDefinition, ItemRules};
    let (_fixture, _passage, loaded, _) = linked_fixture();
    let head = loaded[0].zone.head();
    let (_, roster) = prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut source = head.corrections.gameplay.as_deref().unwrap().clone();
    let player = source.player;
    let item = source.items[0].id;
    let currency = EntityId::deterministic("coop/equipment/coin");
    source.items.push(ItemDefinition {
        id: currency,
        name: "Pièce".into(),
        max_stack: 100,
        rules: None,
    });
    source.items[0].rules = Some(ItemRules {
        version: 1,
        equipment: Some(EquipmentDefinition {
            slot: EquipmentSlot::Hand,
            attack_protection_bonus: 4,
            required_ability: None,
        }),
        unit_price: Some(TradeStack::new(currency, 2)),
    });
    verify_module_prices(&source, item, currency);
    let pickup = source
        .objects
        .iter()
        .find(|object| matches!(object.kind, ObjectKind::Pickup { .. }))
        .unwrap()
        .id;
    let position = source.actor(player).unwrap().position;
    let mut game = GameSession::new_cooperative_party(
        source,
        head.content_hash().unwrap(),
        &[(roster[1], position)],
    )
    .unwrap();
    let observed = ActionObservation {
        line_of_sight: true,
        ..default()
    };
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic("coop/equipment/pickup"),
            expected_sequence: 0,
            actor: player,
            action: GameAction::Pickup { object: pickup },
        },
        observed,
    )
    .unwrap();
    let intent = PartyIntent::SetEquipment {
        slot: EquipmentSlot::Hand,
        item: Some(item),
    };
    let request = intent.request(player, 1, game.state().sequence);
    let receipt = game.execute(&request, observed).unwrap();
    assert_eq!(
        game.execute(&request, ActionObservation::default())
            .unwrap(),
        receipt
    );
    assert_eq!(game.effective_attack_protection(player), Some(4));
    let catalog = PartyCatalog::new(game.document());
    let view = PartyView::confirmed(
        &catalog,
        &game,
        &[(1, player), (2, roster[1])],
        player,
        1,
        0,
    )
    .unwrap();
    assert_eq!(view.equipped.get(&EquipmentSlot::Hand), Some(&item));
    let foreign = intent.request(roster[1], 2, game.state().sequence);
    let before = game.state().clone();
    assert!(game.execute(&foreign, observed).is_err());
    assert_eq!(game.state(), &before);
    let saved = game.save_cooperative_bytes().unwrap();
    let mut game = game.resume_cooperative(&saved).unwrap();
    let remove = PartyIntent::SetEquipment {
        slot: EquipmentSlot::Hand,
        item: None,
    }
    .request(player, 3, game.state().sequence);
    game.execute(&remove, observed).unwrap();
    assert_eq!(game.effective_attack_protection(player), Some(0));
    let after = game.state().clone();
    let repeated = PartyIntent::SetEquipment {
        slot: EquipmentSlot::Hand,
        item: None,
    }
    .request(player, 4, game.state().sequence);
    assert!(game.execute(&repeated, observed).is_err());
    assert_eq!(game.state(), &after);
}

fn verify_module_prices(source: &GameplayDocument, item: EntityId, currency: EntityId) {
    let mut other = source.clone();
    other.items[0].rules.as_mut().unwrap().unit_price = Some(TradeStack::new(currency, 4));
    assert!(
        source
            .check_trade_price(TradeStack::new(item, 3), Some(TradeStack::new(currency, 6)))
            .is_ok()
    );
    assert!(
        other
            .check_trade_price(TradeStack::new(item, 3), Some(TradeStack::new(currency, 6)))
            .is_err()
    );
    assert!(
        other
            .check_trade_price(
                TradeStack::new(item, 3),
                Some(TradeStack::new(currency, 12))
            )
            .is_ok()
    );
    assert!(
        source
            .check_trade_price(
                TradeStack::new(item, u32::MAX),
                Some(TradeStack::new(currency, 1))
            )
            .is_err()
    );
}

#[test]
fn occupied_door_refuses_dialogue_transaction_without_consuming_quest_effects() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let door = passage.door;
    let head = loaded[0].zone.head();
    let (_, roster) = prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let [speaker, quest, node, choice] = passage_quest();
    let mut source = head.corrections.gameplay.as_deref().unwrap().clone();
    let position = source.object(door).unwrap().position;
    source
        .objects
        .iter_mut()
        .find(|object| object.id == door)
        .unwrap()
        .kind = ObjectKind::Door {
        initially_open: true,
    };
    source
        .actors
        .iter_mut()
        .find(|actor| actor.id == speaker)
        .unwrap()
        .position = forge_core::Vec3::new(position.x + 1.1, position.y, position.z);
    source
        .dialogues
        .iter_mut()
        .flat_map(|dialogue| &mut dialogue.nodes)
        .flat_map(|node| &mut node.choices)
        .find(|entry| entry.id == choice)
        .unwrap()
        .effects
        .push(DialogueEffect::SetDoor {
            object: door,
            open: false,
        });
    let player_position = source.actor(source.player).unwrap().position;
    let session = GameSession::new_cooperative_party(
        source,
        head.content_hash().unwrap(),
        &[(roster[1], player_position)],
    )
    .unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    zone.prime_qualification_clock();
    let body = zone.state().seats[0].body.unwrap();
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation = Vec3::new(position.x, position.y, position.z);
    zone.state_mut().seats[0].online = true;
    zone.state_mut().seats[0].seen = Instant::now();
    zone.step(true).unwrap();
    let before = zone.state().session.state().clone();
    zone.state_mut().seats[0].pending_action = Some((
        1,
        Intent::ChooseDialogue(super::super::DialogueChoice {
            speaker,
            node,
            choice,
        }),
    ));
    zone.step(true).unwrap();
    {
        let state = zone.state();
        assert!(!state.seats[0].action.unwrap().accepted);
        assert!(state.session.state().objects[&door].open);
        assert_eq!(state.session.state().quests[&quest], before.quests[&quest]);
        assert_eq!(state.session.state().receipts.len(), before.receipts.len());
    }
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation = Vec3::new(position.x, position.y, position.z + 1.1);
    zone.step(true).unwrap();
    zone.state_mut().seats[0].pending_action = Some((
        2,
        Intent::ChooseDialogue(super::super::DialogueChoice {
            speaker,
            node,
            choice,
        }),
    ));
    zone.step(true).unwrap();
    assert!(
        zone.state().seats[0].action.unwrap().accepted,
        "dialogue refused after evacuation: player={:?}, speaker={:?}, action={:?}",
        zone.state().session.state().actors[&zone.state().seats[0].actor].position,
        zone.state().session.state().actors[&speaker].position,
        zone.state().seats[0].action
    );
    assert!(!zone.state().session.state().objects[&door].open);
}

fn source_with_timed_door(
    source: &GameplayDocument,
    door: EntityId,
    contact_ms: u32,
) -> GameplayDocument {
    let mut definition = forge_gameplay::SimulationDefinition::default();
    definition.door_gestures.insert(
        door,
        forge_gameplay::DoorGestureDefinition {
            version: 1,
            duration_ms: 1000,
            contact_ms,
        },
    );
    source.with_simulation_definition(Some(definition)).unwrap()
}

#[test]
fn door_gesture_coop_confirms_contact_once_and_restores_open_state() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let door = passage.door;
    let head = loaded[0].zone.head();
    let (_, roster) = prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let source = head.corrections.gameplay.as_deref().unwrap();
    let source = source_with_timed_door(source, door, 100);
    let player_position = source.actor(source.player).unwrap().position;
    let session = GameSession::new_cooperative_party(
        source,
        head.content_hash().unwrap(),
        &[(roster[1], player_position)],
    )
    .unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster.clone(),
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    zone.prime_qualification_clock();
    let (body, position) = {
        let state = zone.state();
        (
            state.seats[0].body.unwrap(),
            state.session.state().objects[&door].position,
        )
    };
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        // The cooperative runtime uses the amphibious 0.30 m radius, not the
        // authoring profile's 0.35 m radius. Stay inside the contact band.
        .translation = Vec3::new(position.x, position.y, position.z + 0.81);
    {
        let mut state = zone.state_mut();
        state.seats[0].online = true;
        state.seats[0].seen = Instant::now();
        state.seats[0].input.sequence = 1;
        state.seats[0].pending_action = Some((1, Intent::SetDoor { door, open: true }));
    }
    zone.step(true).unwrap();
    assert!(zone.state().seats[0].pending_door.is_some());
    for _ in 0..15 {
        zone.step(true).unwrap();
    }
    let door_body = zone.state().doors[&door].body;
    let observation = {
        use bevy::ecs::system::RunSystemOnce;
        zone.app
            .world_mut()
            .run_system_once(
                move |rapier: ReadRapierContext,
                      poses: Query<&Transform>,
                      controllers: Query<(
                    &KinematicCharacterController,
                    Option<&KinematicCharacterControllerOutput>,
                )>| {
                    let context = rapier.single().unwrap();
                    let (controller, output) = controllers.get(body).unwrap();
                    let observed = observe_character_target(
                        &context,
                        body,
                        door_body,
                        Vec3::new(position.x, position.y, position.z),
                        controller,
                        output,
                    );
                    let visible = line_of_sight(
                        &context,
                        poses.get(body).unwrap().translation,
                        position,
                        body,
                        Some(door_body),
                    );
                    (observed, visible)
                },
            )
            .unwrap()
    };
    let state = zone.state();
    assert!(
        state.session.state().objects[&door].open,
        "door not confirmed: actor={:?}, pending={:?}, simulation={:?}, action={:?}, observation={observation:?}",
        state.session.state().actors[&roster[0]].position,
        state.seats[0].pending_door,
        state.session.state().simulation,
        state.seats[0].action
    );
    assert!(state.seats[0].action.unwrap().accepted);
    assert!(state.seats[0].pending_door.is_none());
    assert_eq!(state.session.state().receipts.iter().flat_map(|receipt| &receipt.events).filter(|event| matches!(event, GameplayEvent::DoorChanged { object, open: true } if *object == door)).count(), 1);
    let saved = state.session.save_cooperative_bytes().unwrap();
    let restored = state.session.clone().resume_cooperative(&saved).unwrap();
    assert!(restored.state().objects[&door].open);
}

#[test]
fn door_gesture_coop_cancels_and_restores_without_repeating_an_effect() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let door = passage.door;
    let head = loaded[0].zone.head();
    let (_, roster) = prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let source = head.corrections.gameplay.as_deref().unwrap();
    let source = source_with_timed_door(source, door, 500);
    let player_position = source.actor(source.player).unwrap().position;
    let session = GameSession::new_cooperative_party(
        source,
        head.content_hash().unwrap(),
        &[(roster[1], player_position)],
    )
    .unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster.clone(),
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    zone.prime_qualification_clock();
    place_seat_near_passage(&mut zone, 0);
    {
        let mut state = zone.state_mut();
        state.seats[0].online = true;
        state.seats[0].seen = Instant::now();
        state.seats[0].input.sequence = 1;
        state.seats[0].pending_action = Some((1, Intent::SetDoor { door, open: true }));
    }
    zone.step(true).unwrap();
    assert!(zone.state().seats[0].pending_door.is_some());
    assert!(zone.state().seats[0].action.is_none());
    assert!(!zone.state().session.state().objects[&door].open);
    zone.state_mut().seats[0].pending_action = Some((2, Intent::CancelDoor { door, open: true }));
    zone.state_mut().seats[0].input.sequence = 2;
    zone.step(true).unwrap();
    assert!(zone.state().seats[0].action.unwrap().accepted);
    assert!(zone.state().seats[0].pending_door.is_none());
    assert!(!zone.state().session.state().objects[&door].open);
    zone.state_mut().seats[0].pending_action = Some((3, Intent::SetDoor { door, open: true }));
    zone.state_mut().seats[0].input.sequence = 3;
    zone.step(true).unwrap();
    let (saved, progress, original) = {
        let state = zone.state();
        (
            state.session.save_cooperative_bytes().unwrap(),
            state.seats.iter().map(Seat::progress).collect::<Vec<_>>(),
            state.session.clone(),
        )
    };
    let restored = original.resume_cooperative(&saved).unwrap();
    let mut resumed = Zone::new(
        &loaded[0],
        restored,
        roster,
        &progress,
        &[passage.source; 2],
    )
    .unwrap();
    resumed.prime_qualification_clock();
    assert!(resumed.state_mut().interrupt_reconnecting_door(0).unwrap());
    assert!(!resumed.state_mut().interrupt_reconnecting_door(0).unwrap());
    resumed.step(true).unwrap();
    assert!(!resumed.state().session.state().objects[&door].open);
    assert!(resumed.state().seats[0].pending_door.is_none());
    assert!(!resumed.state().seats[0].action.unwrap().accepted);
    let count = resumed.state().session.state().receipts.len();
    resumed.step(true).unwrap();
    assert_eq!(resumed.state().session.state().receipts.len(), count);
}

#[test]
fn occupied_open_door_rejects_close_without_changing_shared_state() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let door = passage.door;
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    zone.prime_qualification_clock();
    place_seat_near_passage(&mut zone, 0);
    place_seat_near_passage(&mut zone, 1);
    {
        let mut state = zone.state_mut();
        for seat in &mut state.seats {
            seat.online = true;
            seat.seen = Instant::now();
        }
        state.seats[0].pending_action = Some((1, Intent::SetDoor { door, open: true }));
    }
    zone.step(true).unwrap();
    assert!(zone.state().session.state().objects[&door].open);
    zone.confirm_doors();
    let (body, position) = {
        let state = zone.state();
        (
            state.seats[1].body.unwrap(),
            state.session.state().objects[&door].position,
        )
    };
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation = Vec3::new(position.x, position.y, position.z);
    zone.step(true).unwrap();
    let before = zone.state().session.state().receipts.len();
    zone.state_mut().seats[0].pending_action = Some((2, Intent::SetDoor { door, open: false }));
    zone.step(true).unwrap();
    {
        let state = zone.state();
        assert!(!state.seats[0].action.unwrap().accepted);
        assert!(state.session.state().objects[&door].open);
        assert_eq!(state.session.state().receipts.len(), before);
        assert_eq!(
            state.durable_view().doors,
            super::super::DoorStates::from_states([true].into_iter())
        );
    }
    assert_eq!(zone.door_collider_disabled(door), Some(true));
}

#[test]
fn opposite_door_orders_follow_seat_order_and_survive_resume() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let door = passage.door;
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    zone.prime_qualification_clock();
    place_seat_near_passage(&mut zone, 0);
    place_seat_near_passage(&mut zone, 1);
    {
        let mut state = zone.state_mut();
        for index in 0..2 {
            state.seats[index].online = true;
            state.seats[index].seen = Instant::now();
            state.seats[index].input.sequence = 1;
        }
        state.seats[0].pending_action = Some((1, Intent::SetDoor { door, open: true }));
        state.seats[1].pending_action = Some((1, Intent::SetDoor { door, open: false }));
    }
    zone.step(true).unwrap();
    let state = zone.state();
    assert!(!state.session.state().objects[&door].open);
    assert_eq!(state.session.state().receipts.len(), 2);
    assert_eq!(
        state.durable_view().doors,
        super::super::DoorStates::from_states([false].into_iter())
    );
    assert_eq!(zone.door_collider_disabled(door), Some(false));

    {
        let mut state = zone.state_mut();
        state.seats[0].input.sequence = 2;
        state.seats[0].pending_action = Some((2, Intent::SetDoor { door, open: true }));
    }
    zone.step(true).unwrap();
    assert!(zone.state().session.state().objects[&door].open);
    assert_eq!(zone.door_collider_disabled(door), Some(false));
    zone.confirm_doors();
    assert_eq!(zone.door_collider_disabled(door), Some(true));

    let saved = zone.state().session.save_cooperative_bytes().unwrap();
    let progress = zone
        .state()
        .seats
        .iter()
        .map(Seat::progress)
        .collect::<Vec<_>>();
    let roster = zone
        .state()
        .seats
        .iter()
        .map(|seat| seat.actor)
        .collect::<Vec<_>>();
    let resumed = zone
        .state()
        .session
        .clone()
        .resume_cooperative(&saved)
        .unwrap();
    let resumed = Zone::new(&loaded[0], resumed, roster, &progress, &[passage.source; 2]).unwrap();
    assert!(resumed.state().session.state().objects[&door].open);
    assert_eq!(resumed.door_collider_disabled(door), Some(true));
}

#[test]
fn step_script_is_camera_and_presentation_cadence_independent() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let open = || {
        let head = loaded[0].zone.head();
        let (session, roster) =
            prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
        Zone::new(
            &loaded[0],
            session,
            roster,
            &[SeatProgress::default(); 2],
            &[passage.source; 2],
        )
        .unwrap()
    };
    let mut reference = open();
    let mut presented = open();
    reference.prime_qualification_clock();
    presented.prime_qualification_clock();
    let start = reference.state().positions().next().unwrap();

    presented.app.insert_resource(PresentationFrames::default());
    presented
        .app
        .world_mut()
        .spawn((Camera3d::default(), Transform::from_xyz(0.0, 2.0, 4.0)));
    presented.app.add_systems(
        Update,
        (
            |mut frames: ResMut<PresentationFrames>| frames.0 += 1,
            |mut cameras: Query<&mut Transform, With<Camera3d>>| {
                for mut camera in &mut cameras {
                    camera.rotate_y(0.37);
                }
            },
        ),
    );

    let script = step_script(pickup);
    let script_len = u64::try_from(script.len()).unwrap();
    let mut terrain_contact = false;
    let mut grounded = false;
    for input in script {
        let tick = input.sequence;
        for _ in 0..(tick % 4) {
            presented
                .app
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
            presented.app.update();
        }
        presented
            .app
            .insert_resource(TimeUpdateStrategy::ManualDuration(PERIOD));
        apply_script_input(&mut reference, input);
        apply_script_input(&mut presented, input);

        reference.step(true).unwrap();
        presented.step(true).unwrap();

        assert_eq!(reference.state().tick(), tick);
        assert_eq!(presented.state().tick(), tick);
        assert_eq!(
            positions_in_bits(&reference),
            positions_in_bits(&presented),
            "positions divergentes au tick {tick}"
        );
        let contacts = reference.qualification_contacts();
        assert_eq!(
            contacts,
            presented.qualification_contacts(),
            "contacts divergents au tick {tick}"
        );
        grounded |= contacts[0].grounded == Some(true);
        terrain_contact |= contacts[0]
            .collisions
            .iter()
            .any(|contact| matches!(contact, ContactTarget::Terrain { .. }));
        assert_durable_equal(&reference, &presented, tick);
    }

    assert!(presented.app.world().resource::<PresentationFrames>().0 > 0);
    assert!(grounded, "le script doit retrouver un appui au sol");
    assert!(
        terrain_contact,
        "le script doit observer un contact terrain"
    );
    assert_eq!(reference.state().tick(), script_len);
    let durable = reference.state().durable_view();
    assert_eq!(durable.inventory, [1, 0]);
    assert!(durable.taken.contains(&pickup));
    let end = reference.state().positions().next().unwrap();
    assert!(
        (end.x - start.x).abs() > 0.25,
        "le script n’a pas déplacé la place autoritaire: {start:?} → {end:?}"
    );
}

#[test]
fn authoritative_player_walks_across_the_old_spawn_enclosure_and_retires_its_cells() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source, passage.destination],
    )
    .unwrap();
    let old_cell = CellKey { x: 3, z: 4 };
    assert!(zone.terrain.resident.contains_key(&old_cell));
    let body = zone.state().seats[0].body.unwrap();
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation
        .x = 124.0;
    for _ in 0..40 {
        zone.step(false).unwrap();
    }
    let before = zone.state().positions().next().unwrap();
    assert!(!zone.terrain.resident.contains_key(&old_cell));
    for _ in 0..180 {
        {
            let mut state = zone.state_mut();
            let seat = &mut state.seats[0];
            seat.online = true;
            seat.seen = Instant::now();
            seat.input.axis = [1.0, 0.0];
        }
        zone.step(false).unwrap();
    }
    let after = zone.state().positions().next().unwrap();
    assert!(
        after.x > 130.0,
        "former wall still blocks the player: {after:?}"
    );
    assert!(
        (after.y - before.y).abs() < 0.03,
        "terrain contact lost: {after:?}"
    );
    assert!(zone.terrain.resident.contains_key(&CellKey { x: 6, z: 4 }));
}

#[test]
fn authoritative_boundaries_contain_the_player_at_the_finite_map_edge() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source, passage.destination],
    )
    .unwrap();
    let world = zone.app.world_mut();
    let transforms = world
        .query_filtered::<&Transform, With<BoundaryCollider>>()
        .iter(world)
        .map(|transform| transform.translation.x)
        .collect::<Vec<_>>();
    assert_eq!(transforms.len(), 4);
    let limit = transforms.into_iter().reduce(f32::max).unwrap();
    assert!(limit.is_finite());

    let body = zone.state().seats[0].body.unwrap();
    let start = limit - 2.0;
    zone.app
        .world_mut()
        .get_mut::<Transform>(body)
        .unwrap()
        .translation = Vec3::new(start, 2.0, 0.0);
    for _ in 0..240 {
        {
            let mut state = zone.state_mut();
            let seat = &mut state.seats[0];
            seat.online = true;
            seat.seen = Instant::now();
            seat.input.axis = [1.0, 0.0];
        }
        zone.step(false).unwrap();
    }

    let end = zone.state().positions().next().unwrap();
    let radius = zone.state().profile.controller.capsule_radius_m;
    assert!(
        end.x <= limit - radius + 0.05,
        "le joueur autoritaire a franchi la limite: {end:?}"
    );
    assert!(
        end.x > start,
        "le joueur n’a pas atteint la limite: {end:?}"
    );
    assert!(end.y > 0.5, "le terrain a disparu sous le joueur: {end:?}");
    assert!(!zone.terrain.resident.is_empty());
}

#[test]
fn two_exported_areas_step_independent_physics_and_interactions() {
    let (_fixture, passage, loaded, _) = linked_fixture();
    let pickup = EntityId::deterministic("coop-worlds/pickup");
    let open = |loaded: &LoadedModuleZone| {
        let head = loaded.zone.head();
        let (session, roster) =
            prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
        Zone::new(
            loaded,
            session,
            roster,
            &[SeatProgress::default(); 2],
            &[passage.source, passage.destination],
        )
        .unwrap()
    };
    let mut origin = open(&loaded[0]);
    let mut destination = open(&loaded[1]);
    for _ in 0..30 {
        origin.step(true).unwrap();
        destination.step(true).unwrap();
    }
    let origin_start = origin.state().positions().next().unwrap();
    let destination_start = destination.state().positions().nth(1).unwrap();
    assert!((destination_start.y - origin_start.y - 5.0).abs() < 0.02);

    {
        let mut state = origin.state_mut();
        let seat = &mut state.seats[0];
        seat.online = true;
        seat.input.sequence = 1;
        seat.pending_action = Some((1, Intent::Pickup(pickup)));
    }
    assert_eq!(origin.step(true).unwrap(), Some(true));
    destination.step(true).unwrap();
    assert!(origin.state().session.state().objects[&pickup].consumed);
    assert!(!destination.state().session.state().objects[&pickup].consumed);
    assert_eq!(origin.state().durable_view().inventory, [1, 0]);
    assert_eq!(destination.state().durable_view().inventory, [0, 0]);

    for _ in 0..20 {
        {
            let mut state = origin.state_mut();
            let seat = &mut state.seats[0];
            seat.seen = Instant::now();
            seat.input.axis = [1.0, 0.0];
        }
        origin.step(true).unwrap();
        destination.step(true).unwrap();
    }
    let moved = origin.state().positions().next().unwrap();
    let stationary = destination.state().positions().nth(1).unwrap();
    assert!((moved.x - origin_start.x).abs() > 0.25);
    assert!((stationary.x - destination_start.x).abs() < 0.02);
    assert_eq!(origin.state().tick(), destination.state().tick());
    println!(
        "Module {} / zones {} et {} / niveaux {:.3} m et {:.3} m / déplacement {:.3} m",
        forge_core::canonical_json_sha256(&loaded[0].manifest).unwrap(),
        passage.source,
        passage.destination,
        origin_start.y,
        destination_start.y,
        (moved.x - origin_start.x).abs(),
    );
}

fn progression_zone() -> (
    Fixture,
    ModulePassage,
    [LoadedModuleZone; 2],
    Zone,
    EntityId,
) {
    let enemy = EntityId::deterministic("coop-worlds/progression-enemy");
    let (fixture, passage, loaded, _) = linked_fixture_for(LinkedScenario::Progression(enemy));
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 3).unwrap();
    let zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 3],
        &[passage.source; 3],
    )
    .unwrap();
    (fixture, passage, loaded, zone, enemy)
}

fn defeat_progression_encounter(zone: &mut Zone, enemy: EntityId) {
    for _ in 0..40 {
        zone.step(false).unwrap();
        let ready = {
            let state = zone.state();
            state.session.state().actors[&enemy].active && !state.awaits_physics_revalidation()
        };
        if ready {
            break;
        }
    }
    assert!(zone.state().session.state().actors[&enemy].active);
    for attack in 0..2 {
        let mut state = zone.state_mut();
        let actor = state.seats[0].actor;
        let sequence = state.session.state().sequence;
        state
            .session
            .execute(
                &GameRequest {
                    actor,
                    command_id: CommandId::deterministic(format!("progression/{attack}")),
                    expected_sequence: sequence,
                    action: GameAction::Attack { target: enemy },
                },
                ActionObservation {
                    line_of_sight: true,
                    confirmed_contact: true,
                    ..Default::default()
                },
            )
            .unwrap();
    }
}

fn progression_awards(zone: &Zone) -> usize {
    zone.state()
        .session
        .state()
        .simulation
        .as_ref()
        .map_or(0, |simulation| simulation.awards.len())
}

/// RPG-24: only online seats with a resident body share the encounter reward.
/// A seat that was offline at settlement gains nothing when it reconnects, and
/// the retained award cannot be replayed after a resume.
#[test]
fn experience_reaches_only_online_resident_seats_and_survives_resume() {
    let (_fixture, passage, loaded, mut zone, enemy) = progression_zone();
    let actors = zone
        .state()
        .seats
        .iter()
        .map(|seat| seat.actor)
        .collect::<Vec<_>>();
    {
        let mut state = zone.state_mut();
        state.seats[0].online = true;
        state.seats[1].online = false;
        state.seats[2].online = true;
        for seat in &mut state.seats {
            seat.seen = Instant::now();
        }
    }
    defeat_progression_encounter(&mut zone, enemy);
    let session = &zone.state().session;
    assert_eq!(session.actor_experience(actors[0]), Some(2));
    assert_eq!(session.actor_experience(actors[1]), Some(0));
    assert_eq!(session.actor_experience(actors[2]), Some(2));
    assert_eq!(session.actor_rank(actors[0]), Some(2));
    assert_eq!(session.actor_rank(actors[2]), Some(2));
    assert_eq!(progression_awards(&zone), 1);

    zone.state_mut().seats[1].online = true;
    zone.state_mut().seats[1].seen = Instant::now();
    zone.step(false).unwrap();
    assert_eq!(
        zone.state().session.actor_experience(actors[1]),
        Some(0),
        "une place reconnectée après le partage ne reçoit aucun rattrapage"
    );

    let saved = zone.state().session.save_cooperative_bytes().unwrap();
    let progress = zone
        .state()
        .seats
        .iter()
        .map(Seat::progress)
        .collect::<Vec<_>>();
    let resumed = zone
        .state()
        .session
        .clone()
        .resume_cooperative(&saved)
        .unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        resumed,
        actors.clone(),
        &progress,
        &[passage.source; 3],
    )
    .unwrap();
    {
        let mut state = zone.state_mut();
        for seat in &mut state.seats {
            seat.online = true;
            seat.seen = Instant::now();
        }
    }
    zone.step(false).unwrap();
    let session = &zone.state().session;
    assert_eq!(session.actor_experience(actors[0]), Some(2));
    assert_eq!(session.actor_experience(actors[1]), Some(0));
    assert_eq!(session.actor_experience(actors[2]), Some(2));
    assert_eq!(session.actor_rank(actors[0]), Some(2));
    assert_eq!(progression_awards(&zone), 1);
}

/// A share already settled cannot be credited twice when its seat leaves and
/// returns, including across a save/reopen.
#[test]
fn leaving_and_returning_after_a_shared_award_cannot_duplicate_it() {
    let (_fixture, passage, loaded, mut zone, enemy) = progression_zone();
    let actors = zone
        .state()
        .seats
        .iter()
        .map(|seat| seat.actor)
        .collect::<Vec<_>>();
    {
        let mut state = zone.state_mut();
        state.seats[0].online = true;
        state.seats[2].online = true;
        state.seats[1].online = false;
        for seat in &mut state.seats {
            seat.seen = Instant::now();
        }
    }
    defeat_progression_encounter(&mut zone, enemy);
    assert_eq!(zone.state().session.actor_experience(actors[2]), Some(2));
    let progress = zone.state().seats[2].progress();
    zone.depart(2);
    zone.state_mut().seats[2].online = true;
    zone.step(false).unwrap();
    zone.arrive(2, progress);
    zone.state_mut().seats[2].online = true;
    zone.state_mut().seats[2].seen = Instant::now();
    for _ in 0..3 {
        zone.step(false).unwrap();
    }
    assert_eq!(zone.state().session.actor_experience(actors[2]), Some(2));
    assert_eq!(progression_awards(&zone), 1);

    let saved = zone.state().session.save_cooperative_bytes().unwrap();
    let progress = zone
        .state()
        .seats
        .iter()
        .map(Seat::progress)
        .collect::<Vec<_>>();
    let resumed = zone
        .state()
        .session
        .clone()
        .resume_cooperative(&saved)
        .unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        resumed,
        actors.clone(),
        &progress,
        &[passage.source; 3],
    )
    .unwrap();
    {
        let mut state = zone.state_mut();
        for seat in &mut state.seats {
            seat.online = true;
            seat.seen = Instant::now();
        }
    }
    zone.step(false).unwrap();
    assert_eq!(zone.state().session.actor_experience(actors[2]), Some(2));
    assert_eq!(progression_awards(&zone), 1);
}

fn party_combat_zone() -> (Zone, EntityId, EntityId) {
    let (_fixture, passage, loaded, _) = linked_fixture_for(LinkedScenario::PartyCombat);
    let head = loaded[0].zone.head();
    let (session, roster) =
        prepare_cooperative_party(head, head.content_hash().unwrap(), 2).unwrap();
    let mut zone = Zone::new(
        &loaded[0],
        session,
        roster,
        &[SeatProgress::default(); 2],
        &[passage.source; 2],
    )
    .unwrap();
    zone.prime_qualification_clock();
    (
        zone,
        EntityId::deterministic("coop-worlds/party-ward"),
        EntityId::deterministic("coop-worlds/party-enemy"),
    )
}

/// RPG-23: an interrupted cast never reaches its effect or costs, including
/// when the caster leaves the authoritative presence before the due frame.
#[test]
fn cast_interrupted_without_presence_leaves_no_debit_or_effect() {
    let (mut zone, ability, _) = party_combat_zone();
    let player = zone.state().seats[0].actor;
    {
        let mut state = zone.state_mut();
        state.seats[0].online = true;
        state.seats[0].seen = Instant::now();
        state.seats[0].input.sequence = 1;
        state.seats[0].pending_action = Some((
            1,
            Intent::Party(PartyIntent::UseAbility {
                ability,
                target: player,
            }),
        ));
    }
    zone.step(true).unwrap();
    assert_eq!(zone.state().session.pending_casts().len(), 1);
    let stamina = zone.state().session.state().actors[&player].stamina;
    zone.state_mut().seats[0].online = false;
    for _ in 0..70 {
        zone.step(true).unwrap();
    }
    let session = &zone.state().session;
    assert!(session.pending_casts().is_empty());
    assert_eq!(session.state().actors[&player].stamina, stamina);
    assert_eq!(session.state().actors[&player].vitality, 10);
    assert!(
        session
            .state()
            .receipts
            .iter()
            .flat_map(|receipt| &receipt.events)
            .any(|event| matches!(
                event,
                GameplayEvent::PartyCombat {
                    event: PartyCombatEvent::CastInterrupted { .. }
                }
            ))
    );
    assert!(session.save_cooperative_bytes().is_ok());
}

/// RPG-23: a canonical return holds the body pose until its campaign commit.
/// The next frame cannot overwrite the anchor with the old physics pose.
#[test]
fn canonical_return_is_not_overwritten_and_commits_after_confirmation() {
    let (mut zone, _, enemy) = party_combat_zone();
    let player = zone.state().seats[0].actor;
    let body = zone.state().seats[0].body.unwrap();
    let enemy_body = zone
        .state()
        .enemies
        .iter()
        .find(|enemy_body| enemy_body.actor == enemy)
        .unwrap()
        .body;
    let player_pose = *zone.app.world().get::<Transform>(body).unwrap();
    zone.app
        .world_mut()
        .get_mut::<Transform>(enemy_body)
        .unwrap()
        .translation = player_pose.translation;
    {
        let mut state = zone.state_mut();
        state.seats[0].online = true;
        state.seats[0].seen = Instant::now();
        state.seats[0].input.sequence = 1;
        state.seats[0].pending_action = Some((1, Intent::Attack(enemy)));
    }
    zone.step(true).unwrap();
    let anchor = zone.state().session.state().actors[&player].position;
    assert_eq!(zone.state().session.state().actors[&player].vitality, 5);
    assert!(zone.state().seats[0].return_pending.is_some());
    assert!(zone.state().seats[0].frozen);
    assert_ne!(
        anchor,
        zone.state()
            .session
            .document()
            .actor(player)
            .unwrap()
            .position
    );
    let held = zone.state().seats[0]
        .return_pending
        .as_ref()
        .unwrap()
        .position;
    zone.step(true).unwrap();
    assert_eq!(
        zone.state().session.state().actors[&player].position,
        anchor
    );
    assert_eq!(
        zone.state().seats[0]
            .return_pending
            .as_ref()
            .unwrap()
            .position,
        held
    );
    zone.commit_returns();
    assert!(!zone.state().seats[0].frozen);
    assert!(zone.state().seats[0].return_pending.is_none());
    assert_eq!(
        zone.app.world().get::<Transform>(body).unwrap().translation,
        Vec3::new(anchor.x, anchor.y, anchor.z)
    );
}

#[cfg(all(windows, feature = "qualification"))]
mod native_passage;
