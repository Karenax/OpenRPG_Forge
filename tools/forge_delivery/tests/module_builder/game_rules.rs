//! Cross the authoring, history, packaging, gameplay and save boundaries with
//! a game that owns all of its actors, events, equipment, prices and resources.
use super::*;
use forge_gameplay::*;
use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};

fn entity(key: &str) -> EntityId {
    EntityId::deterministic(format!("winter-market/{key}"))
}

fn configure(fixture: &mut Fixture, fee: u32) {
    let mut doc = fixture
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let equipment = EquipmentDefinition {
        slot: EquipmentSlot::Body,
        attack_protection_bonus: 6,
        required_ability: None,
    };
    doc.items = vec![
        ItemDefinition {
            id: entity("coat"),
            name: "Manteau".into(),
            max_stack: 1,
            rules: Some(ItemRules {
                version: 1,
                equipment: Some(equipment),
                unit_price: Some(TradeStack {
                    item: entity("coin"),
                    quantity: fee,
                }),
            }),
        },
        ItemDefinition {
            id: entity("coin"),
            name: "Écu".into(),
            max_stack: 100,
            rules: None,
        },
    ];
    doc.objects.push(ObjectDefinition {
        id: entity("chest"),
        name: "Réserve".into(),
        kind: ObjectKind::Prop,
        position: Vec3::new(0.5, 1.0, 0.0),
        physics: ObjectPhysics::default(),
    });
    let keeper = doc.actors[1].id;
    let doc = doc
        .with_container_definition(
            entity("chest"),
            ContainerDefinition {
                capacity_units: 4,
                initial_items: BTreeMap::from([(entity("coat"), 1)]),
                accepts: vec![],
                key: None,
            },
        )
        .unwrap();
    let person = Villager {
        goal: VillageGoal::Guard,
        protected_line: Some("Le manteau manque.".into()),
        work: Some(VillageWork {
            occupation: "Tisserand".into(),
            hour: 10,
            initial: 3,
            quest_reserve: 1,
            produce: 2,
            need: 1,
            deliver: 0,
            customer: None,
        }),
        ..Villager::default()
    };
    let doc = doc
        .with_village(Some(VillageDefinition {
            version: 1,
            seed: 42,
            container: entity("chest"),
            resource: entity("coat"),
            residents: BTreeMap::from([(keeper, person)]),
        }))
        .unwrap();
    let doc = doc
        .with_script_definition(ScriptDefinition {
            id: entity("finish"),
            name: "Annonce".into(),
            permissions: ScriptPermissions::default(),
            steps: vec![ScriptInstruction {
                id: entity("message"),
                operation: ScriptOperation::Message {
                    text: "Le marché est ouvert.".into(),
                },
            }],
        })
        .unwrap();
    let doc = doc
        .with_cinematic_definition(CinematicDefinition {
            id: entity("market"),
            name: "Le marché".into(),
            finish_script: Some(entity("finish")),
            cues: vec![CinematicCue {
                id: entity("hello"),
                duration_ms: 1500,
                speaker: Some(keeper),
                text: Some("Entrez.".into()),
                camera: None,
            }],
        })
        .unwrap();
    let req = fixture
        .zone
        .head()
        .prepare_gameplay(Some(doc), CommandId::deterministic("market/change"))
        .unwrap();
    fixture.zone.execute(&req).unwrap();
    let expected = fixture.zone.head().corrections.clone();
    fixture.zone =
        ZoneEditSession::from_archive_bytes(&fixture.zone.archive_bytes().unwrap()).unwrap();
    for (name, action) in [("undo", ZoneAction::Undo), ("redo", ZoneAction::Redo)] {
        let request = ZoneRequest {
            command_id: CommandId::deterministic(format!("market/{name}")),
            expected_revision: fixture.zone.head().revision,
            expected_hash: fixture.zone.head().content_hash().unwrap(),
            action,
        };
        fixture.zone.execute(&request).unwrap();
        if name == "undo" {
            assert!(
                fixture
                    .zone
                    .head()
                    .corrections
                    .gameplay
                    .as_ref()
                    .unwrap()
                    .items
                    .is_empty()
            )
        }
    }
    assert_eq!(fixture.zone.head().corrections, expected);
}

fn issue(game: &mut GameSession, action: GameAction) -> GameReceipt {
    let request = GameRequest {
        command_id: CommandId::deterministic(format!("market/action/{}", game.state().sequence)),
        actor: game.document().player,
        expected_sequence: game.state().sequence,
        action,
    };
    let witness = FactionWitnessObservation {
        observer: game.document().actors[1].id,
        line_of_sight: true,
    };
    let eyes: &[_] = if matches!(request.action, GameAction::TransferItem { .. }) {
        std::slice::from_ref(&witness)
    } else {
        &[]
    };
    game.execute_with_witnesses(
        &request,
        ActionObservation {
            line_of_sight: true,
            ..Default::default()
        },
        eyes,
    )
    .unwrap()
}

fn run(fee: u32) -> forge_core::ContentHash {
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    configure(&mut fixture, fee);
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
        forge_project::module_package::MODULE_GAMEPLAY_EXTENSIONS_API_VERSION
    );
    let mut downgraded = loaded.manifest.clone();
    downgraded.compatibility.module_api_version =
        forge_project::module_package::MODULE_PASSAGES_API_VERSION;
    assert!(matches!(
        downgraded.open_zone_archive(package.area_id, &loaded.archive),
        Err(forge_project::module_package::ModulePackageError::Compatibility)
    ));
    let doc = loaded
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    assert_eq!(
        doc.item(entity("coat"))
            .unwrap()
            .unit_price()
            .unwrap()
            .quantity,
        fee
    );
    let player = doc.player;
    let keeper = doc.actors[1].id;
    let mut game = GameSession::new(doc.clone(), package.head_hash).unwrap();
    let transaction = |direction| GameAction::TransferItem {
        object: entity("chest"),
        item: entity("coat"),
        quantity: 1,
        direction,
    };
    issue(&mut game, transaction(TransferDirection::Take));
    assert_eq!(
        game.village_reply(keeper, None).unwrap().text,
        "Le manteau manque."
    );
    issue(
        &mut game,
        GameAction::SetEquipment {
            slot: EquipmentSlot::Body,
            item: Some(entity("coat")),
        },
    );
    assert_eq!(game.effective_attack_protection(player), Some(6));
    issue(
        &mut game,
        GameAction::StartCinematic {
            sequence: entity("market"),
        },
    );
    let save = game.save_bytes().unwrap();
    let mut resumed = GameSession::resume(doc.clone(), package.head_hash, &save, false).unwrap();
    let skip = issue(&mut resumed, GameAction::SkipCinematic);
    let state = resumed.state().clone();
    assert_eq!(
        resumed
            .execute(&skip.request, ActionObservation::default())
            .unwrap(),
        skip
    );
    assert_eq!(resumed.state(), &state);
    assert_eq!(state.receipts.iter().flat_map(|r|&r.events)
        .filter(|e|matches!(e,GameplayEvent::ScriptExecuted{script,..} if *script==entity("finish"))).count(),1);
    issue(&mut resumed, transaction(TransferDirection::Put));
    assert_eq!(resumed.effective_attack_protection(player), Some(0));
    assert!(resumed.state().actors[&player].equipped.is_empty());
    assert_eq!(resumed.villager_memory(keeper).len(), 2);
    let saved = resumed.save_bytes().unwrap();
    let reopened = GameSession::resume(doc, package.head_hash, &saved, false).unwrap();
    assert_eq!(reopened.state(), resumed.state());
    assert_eq!(
        reopened.villager_memory(keeper),
        resumed.villager_memory(keeper)
    );
    reopened.document().functional_hash().unwrap()
}

#[test]
fn game_rules_and_finish_commands_survive_a_separate_module_and_two_reopens() {
    let first = run(4);
    let second = run(9);
    assert_ne!(first, second);
    assert_eq!(first, run(4));
}
