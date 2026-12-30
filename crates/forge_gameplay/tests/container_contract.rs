use forge_core::{AreaId, CommandId, EntityId, ModuleId, Vec3, canonical_json_sha256};
use forge_gameplay::*;
use std::collections::BTreeMap;

#[test]
fn studio_layers_validate_embedded_images_groups_and_portrait_controls() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let (doc, _) = fixture();
    let mut data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut data, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut w = encoder.write_header().unwrap();
        w.write_image_data(&[210, 180, 112, 255, 1, 2, 3, 255])
            .unwrap();
    }
    let image = ScreenPart {
        version: 3,
        custom: 2,
        picture: Some(format!("data:image/png;base64,{}", STANDARD.encode(&data))),
        source_name: Some("Navire.png".into()),
        group: 1,
        ..Default::default()
    };
    assert!(image.valid_picture());
    let mut profile = GameInterface::default();
    for screen in 1..=34 {
        let d = profile.screens.entry(screen).or_default();
        d.parts.insert("custom-1".into(), image.clone());
        d.parts.insert(
            "custom-2".into(),
            ScreenPart {
                version: 3,
                custom: 1,
                caption: Some("Port".into()),
                font: 2,
                motion: 1,
                amplitude: 2,
                group: 1,
                ..Default::default()
            },
        );
    }
    profile.screens.entry(2).or_default().parts.insert(
        "avatar".into(),
        ScreenPart {
            version: 3,
            yaw: -36,
            pitch: 9,
            zoom: 115,
            light: 90,
            spin: 14,
            ..Default::default()
        },
    );
    let saved = doc.with_game_interface(Some(profile.clone())).unwrap();
    let read: GameplayDocument =
        serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
    read.validate().unwrap();
    assert_eq!(read.game_interface(), Some(&profile));
    for (key, bad) in [
        (
            "custom-1",
            ScreenPart {
                picture: Some("https://example.invalid/x.png".into()),
                ..image.clone()
            },
        ),
        (
            "custom-1",
            ScreenPart {
                picture: Some(format!(
                    "data:image/png;base64,{}",
                    STANDARD.encode(&data[..30])
                )),
                ..image.clone()
            },
        ),
        (
            "custom-1",
            ScreenPart {
                source_name: Some("../illustration".into()),
                ..image.clone()
            },
        ),
        ("custom-65", image),
        (
            "new",
            ScreenPart {
                hidden: true,
                version: 3,
                ..Default::default()
            },
        ),
        (
            "panel",
            ScreenPart {
                corners: [0, 101, 0, 0],
                version: 3,
                ..Default::default()
            },
        ),
        (
            "avatar",
            ScreenPart {
                zoom: 201,
                version: 3,
                ..Default::default()
            },
        ),
        (
            "custom-3",
            ScreenPart {
                custom: 1,
                version: 3,
                ..Default::default()
            },
        ),
    ] {
        let mut next = profile.clone();
        next.screens
            .entry(15)
            .or_default()
            .parts
            .insert(key.into(), bad);
        assert!(doc.with_game_interface(Some(next)).is_err(), "{key}");
    }
}

#[test]
fn individual_style_is_versioned_and_keeps_dynamic_data() {
    let (doc, _) = fixture();
    let legacy =
        serde_json::json!({"version":1,"offset":[0,0],"size":[100,100],"layer":0,"tint":null});
    let part: ScreenPart = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(&part).unwrap(), legacy);
    let mut profile = GameInterface::default();
    for screen in 1..=34 {
        profile.screens.entry(screen).or_default().parts.insert(
            "panel".into(),
            ScreenPart {
                version: 2,
                rotation: 7,
                opacity: 88,
                ..Default::default()
            },
        );
    }
    let valid = ScreenPart {
        version: 2,
        caption: Some("Partir en mer".into()),
        shadow: true,
        font_percent: 110,
        ..Default::default()
    };
    profile
        .screens
        .entry(15)
        .or_default()
        .parts
        .insert("new-caption".into(), valid.clone());
    let saved = doc.with_game_interface(Some(profile.clone())).unwrap();
    let back: GameplayDocument =
        serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
    back.validate().unwrap();
    assert_eq!(back.game_interface(), Some(&profile));
    for (key, bad) in [
        (
            "new-caption",
            ScreenPart {
                version: 1,
                ..valid.clone()
            },
        ),
        (
            "new-caption",
            ScreenPart {
                rotation: 181,
                ..valid.clone()
            },
        ),
        (
            "new-caption",
            ScreenPart {
                opacity: 0,
                ..valid.clone()
            },
        ),
        (
            "new-caption",
            ScreenPart {
                font_percent: 201,
                ..valid.clone()
            },
        ),
        (
            "new-caption",
            ScreenPart {
                caption: Some("a".repeat(81)),
                ..valid.clone()
            },
        ),
        (
            "new-icon",
            ScreenPart {
                version: 2,
                icon: Some(16),
                ..Default::default()
            },
        ),
        ("status", valid),
    ] {
        let mut next = profile.clone();
        next.screens
            .entry(15)
            .or_default()
            .parts
            .insert(key.into(), bad);
        assert!(doc.with_game_interface(Some(next)).is_err());
    }
}

#[test]
fn authored_screens_survive_roundtrip_and_reject_invalid_layouts() {
    let (doc, _) = fixture();
    let mut profile = GameInterface::default();
    for id in 1..=34 {
        profile.screens.insert(
            id,
            ScreenDesign {
                parts: BTreeMap::from([(
                    "title".into(),
                    ScreenPart {
                        offset: [-120, i16::from(id)],
                        size: [125, 90],
                        layer: 3,
                        tint: Some([220, 200, 160]),
                        ..Default::default()
                    },
                )]),
                title: format!("Écran {id}"),
                width_percent: 75 + id,
                show_art: id % 2 == 0,
                ..Default::default()
            },
        );
    }
    #[derive(serde::Deserialize)]
    #[serde(tag = "action")]
    enum Envelope {
        Apply { profile: Box<GameInterface> },
    }
    let Envelope::Apply {
        profile: from_command,
    } = serde_json::from_slice(
        &serde_json::to_vec(&serde_json::json!({"action":"Apply","profile":&profile})).unwrap(),
    )
    .unwrap();
    assert_eq!(*from_command, profile);
    let edited = doc.with_game_interface(Some(profile.clone())).unwrap();
    let restored: GameplayDocument =
        serde_json::from_slice(&serde_json::to_vec(&edited).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.game_interface(), Some(&profile));
    for id in [0, 35] {
        let mut bad = profile.clone();
        bad.screens.insert(id, ScreenDesign::default());
        assert!(doc.with_game_interface(Some(bad)).is_err());
    }
    let baseline = serde_json::to_value(ScreenDesign::default()).unwrap();
    assert!(baseline.get("parts").is_none());
    for invalid in [
        ScreenPart {
            version: 0,
            ..Default::default()
        },
        ScreenPart {
            offset: [1001, 0],
            ..Default::default()
        },
        ScreenPart {
            size: [0, 100],
            ..Default::default()
        },
        ScreenPart {
            layer: 21,
            ..Default::default()
        },
    ] {
        let mut bad = profile.clone();
        bad.screens
            .entry(6)
            .or_default()
            .parts
            .insert("book".into(), invalid);
        assert!(doc.with_game_interface(Some(bad)).is_err());
    }
    profile.screens.entry(2).or_default().width_percent = 126;
    assert!(doc.with_game_interface(Some(profile)).is_err());
}

#[test]
fn game_interface_reopens_and_rejects_conflicting_inputs() {
    let (doc, ids) = fixture();
    let mut profile = GameInterface::default();
    profile.shortcuts[0] = 'B';
    let edited = doc.with_game_interface(Some(profile.clone())).unwrap();
    let restored: GameplayDocument =
        serde_json::from_slice(&serde_json::to_vec(&edited).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.game_interface(), Some(&profile));
    assert!(doc.game_interface().is_none());
    for key in ['C', 'W', 'T'] {
        profile.shortcuts[0] = key;
        assert!(doc.with_game_interface(Some(profile.clone())).is_err());
    }
    profile.shortcuts[0] = 'B';
    profile.floors.insert(ids.chest, 1);
    assert!(doc.with_game_interface(Some(profile)).is_err());
}

#[test]
fn map_discovery_excludes_other_floors_and_distant_places() {
    let (mut doc, _) = fixture();
    let mut profile = GameInterface::default();
    for (name, x, y, floor) in [
        ("Quai", 0., 0., 0),
        ("Étage", 1., 1., 1),
        ("Large", 13., 0., 0),
        ("Toit", 1., 3., 0),
    ] {
        let id = EntityId::deterministic(name);
        profile.floors.insert(id, floor);
        doc.places.push(PlaceDefinition {
            id,
            name: name.into(),
            position: Vec3 { x, y, z: 0. },
            links: vec![],
        });
    }
    for place in &doc.places[..2] {
        let visible: Vec<_> = profile.nearby_places(&doc, place.position).collect();
        assert_eq!(visible, [place.id]);
    }
}

#[derive(Clone, Copy)]
struct Ids {
    chest: EntityId,
    token: EntityId,
    key: EntityId,
    other: EntityId,
    key_pickup: EntityId,
    other_pickup: EntityId,
}

fn fixture() -> (GameplayDocument, Ids) {
    let ids = Ids {
        chest: EntityId::deterministic("containers/chest"),
        token: EntityId::deterministic("containers/token"),
        key: EntityId::deterministic("containers/key"),
        other: EntityId::deterministic("containers/other"),
        key_pickup: EntityId::deterministic("containers/key-pickup"),
        other_pickup: EntityId::deterministic("containers/other-pickup"),
    };
    let document: GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay", "version":1,
        "module_id":ModuleId::deterministic("containers/module"), "area_id":AreaId::deterministic("containers/area"),
        "profile":{"id":"containers.minimal","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
            "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "player":EntityId::deterministic("containers/player"),
        "actors":[{"id":EntityId::deterministic("containers/player"),"name":"Player","role":"player",
            "position":{"x":0.0,"y":0.0,"z":0.0},"max_vitality":100,"protection":0,"inventory_capacity":6,
            "dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[{"id":ids.token,"name":"Jeton","max_stack":10},{"id":ids.key,"name":"Clé","max_stack":1},{"id":ids.other,"name":"Autre","max_stack":10}],
        "objects":[
            {"id":ids.chest,"name":"Coffre","position":{"x":1.0,"y":0.0,"z":0.0},"kind":{"kind":"prop"},"physics":ObjectPhysics::default()},
            {"id":ids.key_pickup,"name":"Clé au sol","position":{"x":0.5,"y":0.0,"z":0.0},"kind":{"kind":"pickup","item":ids.key,"quantity":1},"physics":ObjectPhysics::default()},
            {"id":ids.other_pickup,"name":"Autre au sol","position":{"x":0.5,"y":0.0,"z":0.0},"kind":{"kind":"pickup","item":ids.other,"quantity":2},"physics":ObjectPhysics::default()}
        ], "places":[],"dialogues":[],"quests":[]
    })).unwrap();
    let definition = ContainerDefinition {
        capacity_units: 6,
        initial_items: BTreeMap::from([(ids.token, 4)]),
        accepts: Vec::new(),
        key: None,
    };
    (
        document
            .with_container_definition(ids.chest, definition)
            .unwrap(),
        ids,
    )
}

fn session(document: GameplayDocument) -> GameSession {
    let hash = canonical_json_sha256(&document).unwrap();
    GameSession::new(document, hash).unwrap()
}
fn visible() -> ActionObservation {
    ActionObservation {
        line_of_sight: true,
        ..ActionObservation::default()
    }
}
fn request(game: &GameSession, action: GameAction) -> GameRequest {
    GameRequest {
        command_id: CommandId::deterministic(format!("container-action/{}", game.state().sequence)),
        expected_sequence: game.state().sequence,
        actor: game.document().player,
        action,
    }
}
fn execute(game: &mut GameSession, action: GameAction) -> GameReceipt {
    game.execute(&request(game, action), visible()).unwrap()
}
fn refused(game: &mut GameSession, action: GameAction, observation: ActionObservation) {
    let before = game.state().clone();
    assert!(game.execute(&request(game, action), observation).is_err());
    assert_eq!(game.state(), &before);
}
fn transfer(ids: Ids, quantity: u32, direction: TransferDirection) -> GameAction {
    GameAction::TransferItem {
        object: ids.chest,
        item: ids.token,
        quantity,
        direction,
    }
}
fn contents(game: &GameSession, chest: EntityId) -> &ContainerState {
    game.state().objects[&chest].container.as_ref().unwrap()
}
fn rewrite(bytes: &[u8], change: impl FnOnce(&mut GameState)) -> Vec<u8> {
    let mut envelope: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    let mut state: GameState = serde_json::from_value(envelope["state"].clone()).unwrap();
    change(&mut state);
    envelope["state_hash"] = serde_json::to_value(canonical_json_sha256(&state).unwrap()).unwrap();
    envelope["state"] = serde_json::to_value(state).unwrap();
    serde_json::to_vec(&envelope).unwrap()
}

#[test]
fn transfers_are_atomic_idempotent_and_survive_real_save_resume() {
    let (document, ids) = fixture();
    let mut game = session(document.clone());
    let take = request(&game, transfer(ids, 3, TransferDirection::Take));
    let receipt = game.execute(&take, visible()).unwrap();
    let after = game.state().clone();
    assert_eq!(game.execute(&take, visible()).unwrap(), receipt);
    assert_eq!(game.state(), &after);
    assert_eq!(contents(&game, ids.chest).items[&ids.token], 1);
    assert_eq!(
        game.state().actors[&document.player].inventory[&ids.token],
        3
    );
    execute(&mut game, transfer(ids, 2, TransferDirection::Put));
    assert_eq!(contents(&game, ids.chest).items[&ids.token], 3);
    assert_eq!(
        game.state().actors[&document.player].inventory[&ids.token],
        1
    );
    let bytes = game.save_bytes().unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["version"],
        2
    );
    let resumed = GameSession::resume(document, game.source_hash(), &bytes, false).unwrap();
    assert_eq!(resumed.state(), game.state());
}

#[test]
fn missing_items_zero_quantity_full_inventory_distance_and_occlusion_preserve_everything() {
    let (mut document, ids) = fixture();
    document.actors[0].inventory_capacity = 2;
    let mut game = session(document);
    for quantity in [0, 3, 5] {
        refused(
            &mut game,
            transfer(ids, quantity, TransferDirection::Take),
            visible(),
        );
    }
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Put),
        visible(),
    );
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Take),
        ActionObservation::default(),
    );
    refused(
        &mut game,
        GameAction::TransferItem {
            object: ids.key_pickup,
            item: ids.token,
            quantity: 1,
            direction: TransferDirection::Take,
        },
        visible(),
    );
    let player = game.document().player;
    game.observe_position(player, Vec3::new(100.0, 0.0, 0.0))
        .unwrap();
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Take),
        visible(),
    );
    game.observe_position(player, Vec3::ZERO).unwrap();
    execute(&mut game, transfer(ids, 1, TransferDirection::Take));
    refused(
        &mut game,
        transfer(ids, 2, TransferDirection::Put),
        visible(),
    );
}

#[test]
fn filters_capacity_and_stack_limits_refuse_without_removing_source_items() {
    let (mut document, ids) = fixture();
    let mut definition = document.container_definition(ids.chest).unwrap().clone();
    definition.accepts = vec![ids.token];
    document = document
        .with_container_definition(ids.chest, definition)
        .unwrap();
    let mut game = session(document);
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.other_pickup,
        },
    );
    refused(
        &mut game,
        GameAction::TransferItem {
            object: ids.chest,
            item: ids.other,
            quantity: 1,
            direction: TransferDirection::Put,
        },
        visible(),
    );

    let (document, ids) = fixture();
    let mut definition = document.container_definition(ids.chest).unwrap().clone();
    definition.capacity_units = 4;
    let mut game = session(
        document
            .with_container_definition(ids.chest, definition)
            .unwrap(),
    );
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.other_pickup,
        },
    );
    refused(
        &mut game,
        GameAction::TransferItem {
            object: ids.chest,
            item: ids.other,
            quantity: 1,
            direction: TransferDirection::Put,
        },
        visible(),
    );

    let (mut document, ids) = fixture();
    document
        .items
        .iter_mut()
        .find(|item| item.id == ids.token)
        .unwrap()
        .max_stack = 4;
    document.objects.push(ObjectDefinition {
        id: EntityId::deterministic("containers/extra-token"),
        name: "Extra".into(),
        position: Vec3::ZERO,
        kind: ObjectKind::Pickup {
            item: ids.token,
            quantity: 2,
        },
        physics: ObjectPhysics::default(),
    });
    let extra = document.objects.last().unwrap().id;
    let mut game = session(document);
    execute(&mut game, GameAction::Pickup { object: extra });
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Put),
        visible(),
    );
}

#[test]
fn locked_containers_require_a_possessed_nonconsumed_key_and_restore_their_lock() {
    let (document, ids) = fixture();
    let mut definition = document.container_definition(ids.chest).unwrap().clone();
    definition.key = Some(ids.key);
    let document = document
        .with_container_definition(ids.chest, definition)
        .unwrap();
    let mut game = session(document.clone());
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Take),
        visible(),
    );
    refused(
        &mut game,
        GameAction::SetContainerLocked {
            object: ids.chest,
            locked: false,
        },
        visible(),
    );
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.key_pickup,
        },
    );
    execute(
        &mut game,
        GameAction::SetContainerLocked {
            object: ids.chest,
            locked: false,
        },
    );
    execute(&mut game, transfer(ids, 4, TransferDirection::Take));
    assert_eq!(game.state().actors[&document.player].inventory[&ids.key], 1);
    assert!(contents(&game, ids.chest).items.is_empty());
    let save = game.save_bytes().unwrap();
    let mut resumed = GameSession::resume(document, game.source_hash(), &save, false).unwrap();
    assert!(!contents(&resumed, ids.chest).locked);
    execute(
        &mut resumed,
        GameAction::SetContainerLocked {
            object: ids.chest,
            locked: true,
        },
    );
    assert!(contents(&resumed, ids.chest).locked);
    resumed.save_bytes().unwrap();
}

#[test]
fn invalid_definitions_and_undeclared_capabilities_are_refused_on_a_clone() {
    let (source, ids) = fixture();
    let original = source.clone();
    let definition = source.container_definition(ids.chest).unwrap().clone();
    let mut invalid = definition.clone();
    invalid.capacity_units = 10_001;
    assert!(
        source
            .with_container_definition(ids.chest, invalid)
            .is_err()
    );
    let mut invalid = definition.clone();
    invalid.accepts = vec![ids.token, ids.token];
    assert!(
        source
            .with_container_definition(ids.chest, invalid)
            .is_err()
    );
    let mut invalid = definition.clone();
    invalid.initial_items.insert(ids.token, 0);
    assert!(
        source
            .with_container_definition(ids.chest, invalid)
            .is_err()
    );
    let mut invalid = definition.clone();
    invalid.accepts = vec![ids.other];
    assert!(
        source
            .with_container_definition(ids.chest, invalid)
            .is_err()
    );
    assert!(
        source
            .with_container_definition(ids.key_pickup, definition)
            .is_err()
    );
    let mut invalid = source.clone();
    invalid.creator = None;
    invalid.version = 1;
    assert!(invalid.validate().is_err());
    let mut invalid = source.clone();
    invalid
        .creator
        .as_mut()
        .unwrap()
        .required_capabilities
        .retain(|cap| *cap != GameplayCapability::Containers);
    assert!(invalid.validate().is_err());
    assert_eq!(source, original);
}

#[test]
fn event_quota_refuses_the_entire_transfer_but_allows_the_original_receipt_retry() {
    let (mut document, ids) = fixture();
    document.profile.max_events_per_tick = 1;
    let mut game = session(document);
    let first = request(&game, transfer(ids, 1, TransferDirection::Take));
    let receipt = game.execute(&first, visible()).unwrap();
    refused(
        &mut game,
        transfer(ids, 1, TransferDirection::Put),
        visible(),
    );
    assert_eq!(game.execute(&first, visible()).unwrap(), receipt);
    game.save_bytes().unwrap();
}

#[test]
fn forged_inventories_and_transfer_events_fail_even_after_recalculating_state_hash() {
    let (document, ids) = fixture();
    let mut game = session(document.clone());
    let original = game.save_bytes().unwrap();
    let forged = rewrite(&original, |state| {
        state
            .actors
            .get_mut(&document.player)
            .unwrap()
            .inventory
            .insert(ids.token, 1);
        state
            .objects
            .get_mut(&ids.chest)
            .unwrap()
            .container
            .as_mut()
            .unwrap()
            .items
            .insert(ids.token, 3);
    });
    assert!(GameSession::resume(document.clone(), game.source_hash(), &forged, false).is_err());
    execute(&mut game, transfer(ids, 1, TransferDirection::Take));
    let saved = game.save_bytes().unwrap();
    let forged = rewrite(&saved, |state| {
        state
            .actors
            .get_mut(&document.player)
            .unwrap()
            .inventory
            .insert(ids.token, 2);
        state
            .objects
            .get_mut(&ids.chest)
            .unwrap()
            .container
            .as_mut()
            .unwrap()
            .items
            .insert(ids.token, 2);
        let GameplayEvent::ItemTransferred { quantity, .. } = &mut state.receipts[0].events[0]
        else {
            panic!("transfer receipt")
        };
        *quantity = 2;
    });
    assert!(GameSession::resume(document.clone(), game.source_hash(), &forged, false).is_err());
    let forged = rewrite(&saved, |state| {
        state.objects.get_mut(&ids.key_pickup).unwrap().container = Some(ContainerState {
            items: BTreeMap::new(),
            locked: false,
        });
    });
    assert!(GameSession::resume(document, game.source_hash(), &forged, false).is_err());
}

#[test]
fn action_options_offer_one_or_the_fitting_stack_and_legacy_saves_keep_their_shape() {
    let (mut document, ids) = fixture();
    let game = session(document.clone());
    let options = game.container_actions(document.player, ids.chest);
    assert!(options.contains(&transfer(ids, 1, TransferDirection::Take)));
    assert!(options.contains(&transfer(ids, 4, TransferDirection::Take)));
    document
        .objects
        .iter_mut()
        .find(|object| object.id == ids.chest)
        .unwrap()
        .kind = ObjectKind::Prop;
    document.creator = None;
    document.version = 1;
    let legacy = session(document.clone());
    let bytes = legacy.save_bytes().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["version"], 1);
    assert!(
        json["state"]["objects"]
            .as_object()
            .unwrap()
            .values()
            .all(|object| object.get("container").is_none())
    );
    GameSession::resume(document, legacy.source_hash(), &bytes, false).unwrap();
}

#[test]
fn presentation_transfer_requests_explain_filter_and_capacity_refusals_atomically() {
    let (document, ids) = fixture();
    let mut definition = document.container_definition(ids.chest).unwrap().clone();
    definition.accepts = vec![ids.token];
    let mut game = session(
        document
            .with_container_definition(ids.chest, definition)
            .unwrap(),
    );
    execute(
        &mut game,
        GameAction::Pickup {
            object: ids.other_pickup,
        },
    );
    let rejected = GameAction::TransferItem {
        object: ids.chest,
        item: ids.other,
        quantity: 2,
        direction: TransferDirection::Put,
    };
    let before = game.state().clone();
    assert!(
        !game
            .container_actions(game.document().player, ids.chest)
            .contains(&rejected)
    );
    assert!(
        game.container_transfer_requests(game.document().player, ids.chest)
            .contains(&rejected)
    );
    assert_eq!(game.state(), &before);
    let error = game
        .execute(&request(&game, rejected), visible())
        .unwrap_err();
    assert!(error.to_string().contains("filter"), "{error}");
    assert_eq!(game.state(), &before);

    let (mut document, ids) = fixture();
    document.actors[0].inventory_capacity = 2;
    let mut game = session(document.clone());
    let oversized = transfer(ids, 4, TransferDirection::Take);
    assert!(
        !game
            .container_actions(document.player, ids.chest)
            .contains(&oversized)
    );
    let options = game.container_transfer_requests(document.player, ids.chest);
    assert!(options.contains(&transfer(ids, 2, TransferDirection::Take)));
    assert!(options.contains(&oversized));
    assert_eq!(
        options
            .iter()
            .filter(|action| **action == oversized)
            .count(),
        1
    );
    let before = game.state().clone();
    let error = game
        .execute(&request(&game, oversized), visible())
        .unwrap_err();
    assert_eq!(error.to_string(), "action refused: inventory full");
    assert_eq!(game.state(), &before);
    let bytes = game.save_bytes().unwrap();
    let resumed = GameSession::resume(document, game.source_hash(), &bytes, false).unwrap();
    assert_eq!(resumed.state(), &before);
}

#[test]
fn quest_consumption_and_unique_reward_join_the_same_saved_item_ledger() {
    let (mut document, ids) = fixture();
    let speaker = EntityId::deterministic("containers/giver");
    let dialogue = EntityId::deterministic("containers/dialogue");
    let node = EntityId::deterministic("containers/node");
    let quest = EntityId::deterministic("containers/quest");
    let accept = EntityId::deterministic("containers/accept");
    let complete = EntityId::deterministic("containers/complete");
    let mut giver = document.actors[0].clone();
    giver.id = speaker;
    giver.name = "Donneur".into();
    giver.role = ActorRole::Friendly;
    giver.dialogue = Some(dialogue);
    document.actors.push(giver);
    document.quests.push(QuestDefinition {
        id: quest,
        name: "Restituer deux jetons".into(),
        giver: speaker,
        required_item: ids.token,
        required_quantity: 2,
        reward_item: Some(ids.other),
        reward_quantity: 1,
    });
    document.dialogues.push(DialogueDefinition {
        id: dialogue,
        start: node,
        nodes: vec![DialogueNode {
            id: node,
            text: "Restitution".into(),
            choices: vec![
                DialogueChoice {
                    id: accept,
                    text: "Accepter".into(),
                    condition: Condition::Quest {
                        quest,
                        status: QuestStatus::Available,
                    },
                    effects: vec![DialogueEffect::AcceptQuest { quest }],
                    next: Some(node),
                },
                DialogueChoice {
                    id: complete,
                    text: "Restituer".into(),
                    condition: Condition::Quest {
                        quest,
                        status: QuestStatus::Active,
                    },
                    effects: vec![DialogueEffect::CompleteQuest { quest }],
                    next: None,
                },
            ],
        }],
    });
    let mut game = session(document.clone());
    execute(&mut game, transfer(ids, 2, TransferDirection::Take));
    execute(
        &mut game,
        GameAction::ChooseDialogue {
            speaker,
            node,
            choice: accept,
        },
    );
    let receipt = execute(
        &mut game,
        GameAction::ChooseDialogue {
            speaker,
            node,
            choice: complete,
        },
    );
    assert_eq!(game.state().quests[&quest], QuestStatus::Completed);
    assert_eq!(
        game.state().actors[&document.player].inventory,
        BTreeMap::from([(ids.other, 1)])
    );
    let bytes = game.save_bytes().unwrap();
    let mut resumed = GameSession::resume(document, game.source_hash(), &bytes, false).unwrap();
    assert_eq!(
        resumed.execute(&receipt.request, visible()).unwrap(),
        receipt
    );
    refused(
        &mut resumed,
        GameAction::ChooseDialogue {
            speaker,
            node,
            choice: complete,
        },
        visible(),
    );
    assert_eq!(resumed.state(), game.state());
}

#[test]
fn physics_events_cannot_forge_an_item_command_or_unlock_a_container() {
    let (document, ids) = fixture();
    let mut game = session(document.clone());
    game.advance_frame(&PhysicsFrame {
        simulation_step_ns: None,
        source_hash: game.source_hash(),
        tick: 1,
        actors: Vec::new(),
        objects: Vec::new(),
        contacts: Vec::new(),
        heat: Vec::new(),
        danger: Vec::new(),
    })
    .unwrap();
    let bytes = game.save_bytes().unwrap();
    let forged = rewrite(&bytes, |state| {
        state
            .last_frame
            .as_mut()
            .unwrap()
            .events
            .push(GameplayEvent::ItemTransferred {
                object: ids.chest,
                actor: document.player,
                item: ids.token,
                quantity: 1,
                direction: TransferDirection::Take,
            });
        state.tick_events_used += 1;
    });
    assert!(GameSession::resume(document, game.source_hash(), &forged, false).is_err());
}

#[test]
fn structural_sources_include_containers_and_do_not_invent_an_unavailable_key() {
    let (document, ids) = fixture();
    let blocked = EntityId::deterministic("containers/source-test-quest");
    let available = document.potential_item_quantities(None, blocked, ids.token, 2);
    assert_eq!(available.get(&ids.token), Some(&4));
    assert!(
        !document
            .potential_item_quantities(Some(ids.chest), blocked, ids.token, 2)
            .contains_key(&ids.token)
    );
    let mut definition = document.container_definition(ids.chest).unwrap().clone();
    definition.key = Some(ids.key);
    let locked = document
        .with_container_definition(ids.chest, definition)
        .unwrap();
    assert_eq!(
        locked
            .potential_item_quantities(None, blocked, ids.token, 2)
            .get(&ids.token),
        Some(&4)
    );
    assert!(
        !locked
            .potential_item_quantities(Some(ids.key_pickup), blocked, ids.token, 2)
            .contains_key(&ids.token)
    );
}

#[test]
fn catalog_edits_share_stack_rules_and_refuse_to_delete_referenced_items() {
    let (source, ids) = fixture();
    let added = ItemDefinition {
        rules: None,
        id: EntityId::deterministic("containers/catalog-new"),
        name: "Nouveau".into(),
        max_stack: 4,
    };
    let candidate = source.with_item_definition(added.clone()).unwrap();
    assert!(source.item(added.id).is_none());
    assert_eq!(candidate.objects, source.objects);
    let removed = candidate.without_item_definition(added.id).unwrap();
    assert_eq!(removed, source);
    let mut renamed = source.item(ids.token).unwrap().clone();
    renamed.name = "Jeton renommé".into();
    let renamed_source = source.with_item_definition(renamed.clone()).unwrap();
    assert_eq!(
        renamed_source.functional_hash().unwrap(),
        source.functional_hash().unwrap()
    );
    renamed.max_stack = 3;
    assert!(source.with_item_definition(renamed).is_err());
    assert!(source.without_item_definition(ids.key).is_err());
    assert!(source.without_item_definition(ids.token).is_err());
    let before = source.clone();
    assert!(
        source
            .with_item_definition(ItemDefinition {
                rules: None,
                id: source.player,
                name: "Collision".into(),
                max_stack: 1
            })
            .is_err()
    );
    assert_eq!(source, before);
}

#[path = "container_contract/village.rs"]
mod village;
#[path = "container_contract/workshop.rs"]
mod workshop;
