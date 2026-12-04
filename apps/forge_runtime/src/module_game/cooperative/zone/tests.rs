use super::*;
use crate::module_game::installed_fixture::Fixture;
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
    ActorDefinition, ActorRole, Condition, DialogueChoice, DialogueDefinition, DialogueEffect,
    DialogueNode, GameplayDocument, ObjectDefinition, ObjectKind, ObjectPhysics, QuestDefinition,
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

pub(in crate::module_game::cooperative) fn delivery_quest() -> [EntityId; 4] {
    ["caretaker", "delivery", "delivery-node", "hand-over"]
        .map(|part| EntityId::deterministic(format!("coop-worlds/{part}")))
}

#[derive(Clone, Copy)]
pub(in crate::module_game::cooperative) enum LinkedScenario {
    Standard,
    CampEnemy(EntityId),
    DeliveryReward(EntityId),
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
    if let Some(door) = door {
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
    if camp && let LinkedScenario::CampEnemy(id) = scenario {
        document.actors.push(ActorDefinition {
            id,
            name: "Sentinelle".into(),
            role: ActorRole::Enemy,
            position: forge_core::Vec3::new(1.5, floor + 1.0, -1.5),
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
        source: origin.area_id,
        door,
        destination: destination.area_id,
    };
    let snapshot = ModuleExportSnapshot {
        module_id: ModuleId::deterministic(PROJECT),
        project_id: ProjectId::deterministic(PROJECT),
        primary_area: origin.area_id,
        primary_head: origin.head_hash,
        workspace_hash: None,
        creator: None,
        passages: vec![passage],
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
        assert_eq!(loaded.manifest.passages, vec![passage]);
        loaded
    };
    let loaded = [open(passage.source), open(passage.destination)];
    (fixture, passage, loaded, exported)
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

#[cfg(all(windows, feature = "qualification"))]
mod native_passage;
