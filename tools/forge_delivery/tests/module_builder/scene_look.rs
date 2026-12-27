use super::*;
use forge_project::{
    building::RoomDimensions,
    module_package::{MODULE_SCENE_LOOK_API_VERSION, ModulePackageError},
    zone_authoring::{
        buildings::{AuthoredBuilding, BuildingEdit},
        look::{BuildingPalette, Finish, MaterialKind, SceneAtmosphere, SceneLook, Weather},
    },
};

fn hut() -> AuthoredBuilding {
    AuthoredBuilding {
        id: EntityId::deterministic("room"),
        name: "Room".into(),
        generator_version: 1,
        origin_m: Vec3::new(10.0, 2.0, 20.0),
        yaw_degrees: 90.0,
        locked: false,
        door_offset_override_m: Some(1.5),
        dimensions: RoomDimensions {
            width_m: 8.0,
            depth_m: 6.0,
            clear_height_m: 3.0,
            wall_m: 0.25,
            slab_m: 0.2,
            door_width_m: 1.4,
            door_height_m: 2.2,
            door_offset_x_m: 0.0,
        },
    }
}

fn project_look(project: &str, wall: MaterialKind, minute: u16, weather: Weather) -> SceneLook {
    let temp = Temp::new();
    let mut fixture = Fixture::new_project(project, false);
    let insert = fixture
        .zone
        .head()
        .prepare_building(
            CommandId::deterministic("insert-house"),
            BuildingEdit::Insert { building: hut() },
        )
        .unwrap();
    fixture.zone.execute(&insert).unwrap();
    let look = SceneLook {
        version: 1,
        project_id: fixture.zone.head().base.terrain.project_id,
        palette: Some(BuildingPalette {
            name: format!("Palette {project}"),
            walls: Finish {
                material: wall,
                color_srgb: [177, 132, 90],
            },
            lintel: Finish {
                material: MaterialKind::Metal,
                color_srgb: [46, 95, 115],
            },
        }),
        atmosphere: Some(SceneAtmosphere {
            minute,
            weather,
            exposure_tenths: -5,
            indoor_brightness: 370,
        }),
    };
    let request = fixture
        .zone
        .head()
        .prepare_scene_look(
            Some(look.clone()),
            CommandId::deterministic("modify-ambience"),
        )
        .unwrap();
    let prior = fixture.zone.archive_bytes().unwrap();
    let receipt = fixture.zone.preview(&request).unwrap();
    assert_eq!(receipt.applied.scene_look.as_ref(), Some(&look));
    assert_eq!(fixture.zone.archive_bytes().unwrap(), prior);
    fixture.zone.execute(&request).unwrap();
    let package = fixture.build(&temp.0.join("export")).unwrap();
    fs::rename(&package.source_root, temp.0.join("inaccessible")).unwrap();
    let loaded = module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("cache")),
    )
    .unwrap();
    assert_eq!(
        loaded.manifest.compatibility.module_api_version,
        MODULE_SCENE_LOOK_API_VERSION
    );
    let mut older = loaded.manifest.clone();
    older.compatibility.module_api_version = MODULE_SCENE_LOOK_API_VERSION - 1;
    assert!(matches!(
        older.open_zone_archive(package.area_id, &loaded.archive),
        Err(ModulePackageError::Compatibility)
    ));
    let head = loaded.zone.head();
    assert_eq!(head.corrections.buildings.as_deref().unwrap(), &[hut()]);
    let after = head.corrections.scene_look.clone().unwrap();
    assert_eq!(after, look);
    after
}

#[test]
fn same_building_keeps_its_own_project_style_after_exports_and_reopening() {
    let a = project_look("port", MaterialKind::Stone, 720, Weather::Clear);
    let b = project_look("ridge", MaterialKind::Timber, 0, Weather::Mist);
    assert_ne!(a.project_id, b.project_id);
    assert!(a.validate(b.project_id).is_err());
    assert!(b.validate(a.project_id).is_err());
    assert_ne!(a.palette, b.palette);
    assert_eq!(
        a,
        project_look("port", MaterialKind::Stone, 720, Weather::Clear)
    );
    let plain = Fixture::new(false);
    assert_eq!(plain.zone.head().corrections.scene_look, None);
}

fn link_interaction(f: &mut Fixture, doc: &forge_gameplay::GameplayDocument) {
    use forge_project::module_gameplay_visuals::{GameplayAnimationProfile, validate_for_document};
    let head = f.zone.head();
    let mut bindings = head.corrections.gameplay_visuals.clone().unwrap();
    let mut player = bindings[0].clone();
    let assets = [player.asset];
    assert!(validate_for_document(&bindings, doc, &assets).is_err());
    player.entity_id = doc.player;
    player.animation = Some(GameplayAnimationProfile {
        version: 1,
        skin_index: 0,
        idle: None,
        walk: None,
        run: None,
        turn: None,
        interact: Some("ouvrir".into()),
    });
    bindings.push(player);
    validate_for_document(&bindings, doc, &assets).unwrap();
    let request = head
        .prepare_gameplay_visuals(
            Some(bindings),
            &assets,
            CommandId::deterministic("pin-door-animation"),
        )
        .unwrap();
    f.zone.execute(&request).unwrap();
}

#[test]
fn retained_gesture_demands_a_reader_that_can_replay_it_even_after_undo() {
    use forge_gameplay::{
        DoorGestureDefinition, ObjectDefinition, ObjectKind, ObjectPhysics, SimulationDefinition,
    };
    use forge_project::module_package::{MODULE_PLAYER_VISUAL_API_VERSION, minimum_zone_api};
    use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};
    let temp = Temp::new();
    let mut f = Fixture::new(false);
    let mut doc = f
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let door = EntityId::deterministic("gate/gesture");
    doc.objects.push(ObjectDefinition {
        id: door,
        name: "Porte".into(),
        position: Vec3::new(1.0, 1.0, 0.0),
        kind: ObjectKind::Door {
            initially_open: false,
        },
        physics: ObjectPhysics::default(),
    });
    let gestures = BTreeMap::from([(
        door,
        DoorGestureDefinition {
            version: 1,
            duration_ms: 800,
            contact_ms: 350,
        },
    )]);
    let simulation = SimulationDefinition {
        door_gestures: gestures,
        ..SimulationDefinition::default()
    };
    let configured = doc.with_simulation_definition(Some(simulation)).unwrap();
    link_interaction(&mut f, &configured);
    let request = f
        .zone
        .head()
        .prepare_gameplay(Some(configured), CommandId::deterministic("set-gesture"))
        .unwrap();
    f.zone.execute(&request).unwrap();
    assert_eq!(minimum_zone_api(&f.zone), MODULE_PLAYER_VISUAL_API_VERSION);
    f.zone
        .execute(&ZoneRequest {
            command_id: CommandId::deterministic("undo-gesture"),
            expected_hash: f.zone.head().content_hash().unwrap(),
            expected_revision: f.zone.head().revision,
            action: ZoneAction::Undo,
        })
        .unwrap();
    assert!(
        f.zone
            .head()
            .corrections
            .gameplay
            .as_ref()
            .unwrap()
            .simulation
            .is_none()
    );
    assert_eq!(minimum_zone_api(&f.zone), MODULE_PLAYER_VISUAL_API_VERSION);
    f.zone
        .execute(&ZoneRequest {
            command_id: CommandId::deterministic("undo-player-animation"),
            expected_hash: f.zone.head().content_hash().unwrap(),
            expected_revision: f.zone.head().revision,
            action: ZoneAction::Undo,
        })
        .unwrap();
    // Only the original NPC remains, so the active triangle never impersonates a rig.
    let bindings = f.zone.head().corrections.gameplay_visuals.as_ref().unwrap();
    assert_eq!(bindings.len(), 1);
    assert!(bindings[0].animation.is_none());
    assert_eq!(minimum_zone_api(&f.zone), MODULE_PLAYER_VISUAL_API_VERSION);
    let package = f.build(&temp.0.join("export")).unwrap();
    fs::rename(&package.source_root, temp.0.join("detached")).unwrap();
    let loaded = module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("player")),
    )
    .unwrap();
    assert_eq!(
        loaded.manifest.compatibility.module_api_version,
        MODULE_PLAYER_VISUAL_API_VERSION
    );
    let mut older = loaded.manifest.clone();
    older.compatibility.module_api_version = MODULE_PLAYER_VISUAL_API_VERSION - 1;
    assert!(matches!(
        older.open_zone_archive(package.area_id, &loaded.archive),
        Err(ModulePackageError::Compatibility)
    ));
}

fn add_quest(doc: &mut forge_gameplay::GameplayDocument, exclusive: bool) -> EntityId {
    use forge_gameplay::{
        Condition, DialogueChoice, DialogueDefinition, DialogueEffect, DialogueNode,
        ItemDefinition, QuestDefinition,
    };
    let giver = doc.actors[1].id;
    let item = EntityId::deterministic("condition/seal");
    let quest = EntityId::deterministic("condition/quest");
    let dialogue = EntityId::deterministic("condition/talk");
    let node = EntityId::deterministic("condition/initial");
    doc.items.push(ItemDefinition {
        id: item,
        name: "Sceau".into(),
        max_stack: 1,
        rules: None,
    });
    doc.quests.push(QuestDefinition {
        id: quest,
        name: "Chercher le sceau".into(),
        giver,
        required_item: item,
        required_quantity: 1,
        reward_item: None,
        reward_quantity: 0,
    });
    doc.actors[1].dialogue = Some(dialogue);
    let status = Condition::Quest {
        quest,
        status: forge_gameplay::QuestStatus::Available,
    };
    let condition = if exclusive {
        Condition::All {
            conditions: vec![status, Condition::LacksItem { item }],
        }
    } else {
        status
    };
    doc.dialogues.push(DialogueDefinition {
        id: dialogue,
        start: node,
        nodes: vec![DialogueNode {
            id: node,
            text: "Il manque le sceau.".into(),
            choices: vec![DialogueChoice {
                id: EntityId::deterministic("condition/accept"),
                text: "Je pars le chercher.".into(),
                condition,
                effects: vec![DialogueEffect::AcceptQuest { quest }],
                next: None,
            }],
        }],
    });
    quest
}

#[test]
fn nested_absence_check_in_the_journal_sets_the_minimum_reader_after_undo() {
    let temp = Temp::new();
    let mut f = Fixture::new(false);
    use forge_project::module_package::{MODULE_LACKS_ITEM_API_VERSION, minimum_zone_api};
    use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};
    let mut doc = f
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    add_quest(&mut doc, true);
    let request = f
        .zone
        .head()
        .prepare_gameplay(Some(doc), CommandId::deterministic("set-missing-item"))
        .unwrap();
    f.zone.execute(&request).unwrap();
    assert_eq!(minimum_zone_api(&f.zone), MODULE_LACKS_ITEM_API_VERSION);
    f.zone
        .execute(&ZoneRequest {
            command_id: CommandId::deterministic("undo-missing-item"),
            expected_hash: f.zone.head().content_hash().unwrap(),
            expected_revision: f.zone.head().revision,
            action: ZoneAction::Undo,
        })
        .unwrap();
    assert!(
        !f.zone
            .head()
            .corrections
            .gameplay
            .as_ref()
            .unwrap()
            .uses_lacks_item_condition()
    );
    assert_eq!(minimum_zone_api(&f.zone), MODULE_LACKS_ITEM_API_VERSION);
    let package = f.build(&temp.0.join("nested")).unwrap();
    fs::rename(&package.source_root, temp.0.join("nested-detached")).unwrap();
    let loaded = module_runtime::load(
        &package.package_path,
        package.area_id,
        Some(&temp.0.join("nested-player")),
    )
    .unwrap();
    assert_eq!(
        loaded.manifest.compatibility.module_api_version,
        MODULE_LACKS_ITEM_API_VERSION
    );
    let mut insufficient = loaded.manifest;
    insufficient.compatibility.module_api_version -= 1;
    assert!(matches!(
        insufficient.open_zone_archive(package.area_id, &loaded.archive),
        Err(ModulePackageError::Compatibility)
    ));
}

#[test]
fn passage_quest_sets_one_module_minimum_and_cannot_be_hidden_by_an_old_manifest() {
    use forge_gameplay::{ObjectDefinition, ObjectKind, ObjectPhysics};
    use forge_project::module_package::{
        MODULE_PASSAGE_ARRIVAL_API_VERSION, MODULE_PASSAGE_QUEST_API_VERSION,
        ModulePackageManifest, ModulePassage, PassageArrival, minimum_passages_api,
    };
    let temp = Temp::new();
    let mut f = Fixture::new(false);
    let mut doc = f
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let door = EntityId::deterministic("quest-door");
    let quest = add_quest(&mut doc, false);
    doc.objects.push(ObjectDefinition {
        id: door,
        name: "Poste de garde".into(),
        position: Vec3::new(1.0, 1.0, 0.0),
        kind: ObjectKind::Door {
            initially_open: false,
        },
        physics: ObjectPhysics::default(),
    });
    let request = f
        .zone
        .head()
        .prepare_gameplay(Some(doc), CommandId::deterministic("add-quest-door"))
        .unwrap();
    f.zone.execute(&request).unwrap();
    let mut snapshot = aggregate_snapshot(&mut f);
    let link = ModulePassage {
        source: snapshot.primary_area,
        destination: snapshot.zones[1].area_id,
        door,
        required_quest: Some(quest),
        arrival: Some(PassageArrival {
            version: 1,
            position_mm: [2000, 1000, 2000],
            facing_millidegrees: 90000,
        }),
    };
    let plain = ModulePassage {
        required_quest: None,
        ..link
    };
    assert_eq!(
        minimum_passages_api(&[plain]),
        MODULE_PASSAGE_ARRIVAL_API_VERSION
    );
    for links in [[plain, link], [link, plain]] {
        assert_eq!(
            minimum_passages_api(&links),
            MODULE_PASSAGE_QUEST_API_VERSION
        );
    }
    snapshot.passages.push(link);
    let package = build_module_with_origin(
        &temp.0.join("exports"),
        &snapshot,
        Fixture::metadata(),
        f.catalog,
        f.payloads,
        None,
    )
    .unwrap();
    let mut manifest = orpmod::inspect(&package.package_path, false).unwrap();
    assert_eq!(
        manifest.compatibility.module_api_version,
        MODULE_PASSAGE_QUEST_API_VERSION
    );
    let loaded = module_runtime::load(
        &package.package_path,
        link.source,
        Some(&temp.0.join("party")),
    )
    .unwrap();
    assert_eq!(loaded.manifest.passages, vec![link]);
    manifest.compatibility.module_api_version -= 1;
    assert!(matches!(
        manifest.validate(),
        Err(ModulePackageError::Compatibility)
    ));
    let mut raw = serde_json::to_value(&manifest).unwrap();
    raw["passages"][0]["required_quest"] = serde_json::Value::Null;
    assert!(matches!(
        ModulePackageManifest::from_bytes(&serde_json::to_vec(&raw).unwrap()),
        Err(ModulePackageError::Compatibility)
    ));
    manifest.compatibility.module_api_version += 1;
    manifest.passages[0].required_quest = Some(EntityId::deterministic("unknown/quest"));
    assert!(
        manifest
            .open_zone_archive(link.source, &loaded.archive)
            .is_err()
    );
}
