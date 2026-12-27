use forge_core::{AreaId, CommandId, ContentHash, EntityId, ModuleId, Vec3, canonical_json_sha256};
use forge_gameplay::{
    ActionObservation, ActorDefinition, ActorRole, ContactObservation, ContactReceipt,
    GAMEPLAY_SCHEMA, GAMEPLAY_VERSION, GameAction, GameRequest, GameSession, GameState,
    GameplayDocument, GameplayEvent, ItemDefinition, ObjectDefinition, ObjectKind, ObjectPhysics,
    RulesProfile,
};
use serde_json::Value;

#[cfg(windows)]
#[test]
fn locked_checkpoint_preserves_original_and_allows_retry() {
    use forge_core::document_store::StoreError;
    use forge_gameplay::native_storage::GameStorage;
    use std::{
        fs::{self, OpenOptions},
        os::windows::fs::OpenOptionsExt,
    };

    let (document, ids) = fixture();
    let root = std::env::temp_dir().join(format!("forge-save-lock-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let module = root.join(document.module_id.to_string());
    let area = module.join(document.area_id.to_string());
    let checkpoint = area.join("authoring.json");
    let mut storage = GameStorage::open(&root, &document).unwrap();
    let mut session = GameSession::new(document, source_hash()).unwrap();
    let original = session.save_bytes().unwrap();
    storage.save(&original).unwrap();
    session
        .observe_position(ids.player, Vec3::new(0.25, 0.0, 0.0))
        .unwrap();
    let replacement = session.save_bytes().unwrap();
    assert_ne!(replacement, original);

    // Allow reading the committed revision while preventing Windows from replacing it.
    let held = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&checkpoint)
        .unwrap();
    let mut logged_io_error = false;
    let failure = storage
        .save_with_diagnostic(&replacement, |error| {
            logged_io_error = matches!(error.downcast_ref::<StoreError>(), Some(StoreError::Io(_)));
        })
        .unwrap_err();
    assert_eq!(
        failure,
        "La partie n’a pas été sauvegardée. Gardez-la ouverte et réessayez."
    );
    assert!(logged_io_error);
    assert_eq!(fs::read(&checkpoint).unwrap(), original);
    assert!(!area.join("authoring.pending").exists());

    drop(held);
    storage.save(&replacement).unwrap();
    assert_eq!(fs::read(&checkpoint).unwrap(), replacement);
    drop(storage);
    fs::remove_file(checkpoint).unwrap();
    fs::remove_file(area.join("authoring.lock")).unwrap();
    fs::remove_dir(area).unwrap();
    fs::remove_dir(module).unwrap();
    fs::remove_dir(root).unwrap();
}

#[derive(Clone, Copy)]
struct FixtureIds {
    player: EntityId,
    item: EntityId,
    door: EntityId,
    prop: EntityId,
    pickup: EntityId,
}

fn fixture() -> (GameplayDocument, FixtureIds) {
    let ids = FixtureIds {
        player: EntityId::deterministic("save-integrity/player"),
        item: EntityId::deterministic("save-integrity/item"),
        door: EntityId::deterministic("save-integrity/door"),
        prop: EntityId::deterministic("save-integrity/prop"),
        pickup: EntityId::deterministic("save-integrity/pickup"),
    };

    let document = GameplayDocument {
        narrative: None,
        factions: None,
        simulation: None,
        scripting: None,
        cinematics: None,
        audio: None,
        creator: None,
        schema: GAMEPLAY_SCHEMA.into(),
        version: GAMEPLAY_VERSION,
        module_id: ModuleId::deterministic("save-integrity/module"),
        area_id: AreaId::deterministic("save-integrity/area"),
        profile: RulesProfile {
            id: "forge.gate3-minimal".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 20,
            attack_stamina_cost: 5,
            max_stamina: 100,
            max_action_receipts: 32,
            max_events_per_tick: 32,
            environment: None,
        },
        player: ids.player,
        actors: vec![ActorDefinition {
            id: ids.player,
            name: "Player".into(),
            role: ActorRole::Player,
            position: Vec3::ZERO,
            max_vitality: 100,
            protection: 0,
            inventory_capacity: 4,
            dialogue: None,
            patrol: vec![],
            flees_danger: false,
        }],
        items: vec![ItemDefinition {
            rules: None,
            id: ids.item,
            name: "Token".into(),
            max_stack: 4,
        }],
        objects: vec![
            ObjectDefinition {
                id: ids.door,
                name: "Door".into(),
                position: Vec3::new(1.0, 0.0, 0.0),
                kind: ObjectKind::Door {
                    initially_open: false,
                },
                physics: ObjectPhysics::default(),
            },
            ObjectDefinition {
                id: ids.prop,
                name: "Solid prop".into(),
                position: Vec3::new(1.0, 0.0, 1.0),
                kind: ObjectKind::Prop,
                physics: ObjectPhysics {
                    mass_kg: 1.0,
                    pushable: true,
                    ..ObjectPhysics::default()
                },
            },
            ObjectDefinition {
                id: ids.pickup,
                name: "Token pickup".into(),
                position: Vec3::new(1.0, 0.0, 0.0),
                kind: ObjectKind::Pickup {
                    item: ids.item,
                    quantity: 1,
                },
                physics: ObjectPhysics::default(),
            },
        ],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    };

    (document, ids)
}

fn source_hash() -> ContentHash {
    ContentHash::from_bytes([7; 32])
}

#[test]
fn campaign_handover_respects_capacity_and_replays_each_local_ledger() {
    let (mut origin_doc, ids) = fixture();
    let object = origin_doc
        .objects
        .iter_mut()
        .find(|object| object.id == ids.pickup)
        .unwrap();
    object.kind = ObjectKind::Pickup {
        item: ids.item,
        quantity: 3,
    };
    let (mut target_doc, _) = fixture();
    target_doc.area_id = AreaId::deterministic("save-integrity/campaign-destination");
    target_doc.actors[0].inventory_capacity = 2;
    let guest = EntityId::deterministic("save-integrity/campaign-guest");
    let open = |document| {
        GameSession::new_cooperative(document, source_hash(), guest, Vec3::ZERO).unwrap()
    };
    let mut origin = open(origin_doc.clone());
    let mut target = open(target_doc.clone());
    for (session, label) in [(&mut origin, "origin"), (&mut target, "destination")] {
        session
            .execute(
                &GameRequest {
                    command_id: CommandId::deterministic(format!("campaign-carry/pickup/{label}")),
                    expected_sequence: 0,
                    actor: ids.player,
                    action: GameAction::Pickup { object: ids.pickup },
                },
                ActionObservation {
                    line_of_sight: true,
                    ..Default::default()
                },
            )
            .unwrap();
    }

    let transfer = origin
        .carry_campaign_inventory_to(&mut target, ids.player, ids.player, 1)
        .unwrap()
        .expect("one unit fits");
    assert_eq!(transfer.items[&ids.item], 1);
    assert_eq!(origin.state().actors[&ids.player].inventory[&ids.item], 2);
    assert_eq!(target.state().actors[&ids.player].inventory[&ids.item], 2);
    let before = origin.save_cooperative_bytes().unwrap();
    let after = target.save_cooperative_bytes().unwrap();
    assert!(
        origin
            .apply_campaign_inventory_transfer(&mut target, &transfer)
            .is_err()
    );
    assert!(
        origin
            .carry_campaign_inventory_to(&mut target, ids.player, ids.player, 2)
            .unwrap()
            .is_none()
    );
    assert_eq!(origin.save_cooperative_bytes().unwrap(), before);
    assert_eq!(target.save_cooperative_bytes().unwrap(), after);
    assert!(origin.save_bytes().is_err());
    for (document, bytes) in [(origin_doc, before), (target_doc, after)] {
        let saved = open(document).resume_cooperative(&bytes).unwrap();
        assert_eq!(saved.campaign_inventory_transfers().next(), Some(&transfer));
        assert_eq!(saved.save_cooperative_bytes().unwrap(), bytes);
    }
}

#[test]
fn cooperative_save_requires_the_original_ordered_party() {
    let (document, ids) = fixture();
    let guests = [
        (
            EntityId::deterministic("party/guest-1"),
            Vec3::new(1.0, 0.0, 0.0),
        ),
        (
            EntityId::deterministic("party/guest-2"),
            Vec3::new(2.0, 0.0, 0.0),
        ),
        (
            EntityId::deterministic("party/guest-3"),
            Vec3::new(3.0, 0.0, 0.0),
        ),
    ];
    let start =
        GameSession::new_cooperative_party(document.clone(), source_hash(), &guests).unwrap();
    let saved = start.save_cooperative_bytes().unwrap();
    let resumed = start.resume_cooperative(&saved).unwrap();
    assert_eq!(resumed.state().actors[&ids.player].position, Vec3::ZERO);
    for (id, position) in guests {
        assert_eq!(resumed.state().actors[&id].position, position);
    }
    assert_eq!(resumed.save_cooperative_bytes().unwrap(), saved);

    let (guest, position) = guests[0];
    let legacy =
        GameSession::new_cooperative(document.clone(), source_hash(), guest, position).unwrap();
    let party =
        GameSession::new_cooperative_party(document.clone(), source_hash(), &guests[..1]).unwrap();
    assert_eq!(
        legacy.save_cooperative_bytes().unwrap(),
        party.save_cooperative_bytes().unwrap()
    );
    assert!(party.resume_cooperative(&saved).is_err());
    let reordered = GameSession::new_cooperative_party(
        document.clone(),
        source_hash(),
        &[guests[1], guests[0], guests[2]],
    )
    .unwrap();
    assert!(reordered.resume_cooperative(&saved).is_err());
    assert!(
        GameSession::new_cooperative_party(document, source_hash(), &[(ids.player, Vec3::ZERO)])
            .is_err()
    );
}

fn fresh_save() -> (GameplayDocument, FixtureIds, ContentHash, Vec<u8>) {
    let (document, ids) = fixture();
    let source_hash = source_hash();
    let session = GameSession::new(document.clone(), source_hash).unwrap();
    let bytes = session.save_bytes().unwrap();
    (document, ids, source_hash, bytes)
}

fn save_with_one_receipt() -> (GameplayDocument, FixtureIds, ContentHash, Vec<u8>) {
    let (document, ids) = fixture();
    let source_hash = source_hash();
    let mut session = GameSession::new(document.clone(), source_hash).unwrap();
    let request = GameRequest {
        command_id: CommandId::deterministic("save-integrity/open-door"),
        expected_sequence: 0,
        actor: ids.player,
        action: GameAction::SetDoor {
            object: ids.door,
            open: true,
        },
    };
    session
        .execute(
            &request,
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: false,
                water_contact: false,
            },
        )
        .unwrap();
    let bytes = session.save_bytes().unwrap();
    (document, ids, source_hash, bytes)
}

fn save_with_one_pickup() -> (GameplayDocument, FixtureIds, ContentHash, Vec<u8>) {
    let (document, ids) = fixture();
    let source_hash = source_hash();
    let mut session = GameSession::new(document.clone(), source_hash).unwrap();
    session
        .execute(
            &GameRequest {
                command_id: CommandId::deterministic("save-integrity/pickup"),
                expected_sequence: 0,
                actor: ids.player,
                action: GameAction::Pickup { object: ids.pickup },
            },
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: false,
                water_contact: false,
            },
        )
        .unwrap();
    let bytes = session.save_bytes().unwrap();
    (document, ids, source_hash, bytes)
}

fn rewrite_state<F>(bytes: &[u8], mutate: F) -> Vec<u8>
where
    F: FnOnce(&mut GameState),
{
    let mut envelope: Value = serde_json::from_slice(bytes).unwrap();
    let state_value = envelope
        .get("state")
        .cloned()
        .expect("save envelope must contain state");
    let mut state: GameState = serde_json::from_value(state_value).unwrap();
    mutate(&mut state);

    let state_hash = canonical_json_sha256(&state).unwrap();
    envelope["state"] = serde_json::to_value(&state).unwrap();
    envelope["state_hash"] = serde_json::to_value(state_hash).unwrap();
    serde_json::to_vec(&envelope).unwrap()
}

fn assert_resume_rejects(document: &GameplayDocument, source_hash: ContentHash, bytes: &[u8]) {
    assert!(
        GameSession::resume(document.clone(), source_hash, bytes, false).is_err(),
        "tampered state must be rejected even with a recomputed state_hash"
    );
}

#[test]
fn nonzero_sequence_without_receipts_is_rejected_after_rehashed_tamper() {
    let (document, _ids, source_hash, bytes) = fresh_save();
    let bytes = rewrite_state(&bytes, |state| state.sequence = 1);
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn zero_tick_event_count_must_match_its_retained_actions() {
    let (document, _ids, source_hash, bytes) = save_with_one_receipt();
    let bytes = rewrite_state(&bytes, |state| state.tick_events_used = 0);
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn receipt_sequence_gap_is_rejected_after_rehashed_tamper() {
    let (document, _ids, source_hash, bytes) = save_with_one_receipt();
    let bytes = rewrite_state(&bytes, |state| {
        let receipt = state.receipts.first_mut().unwrap();
        receipt.sequence = 2;
        receipt.request.expected_sequence = 1;
        state.sequence = 2;
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn receipt_expected_sequence_gap_is_rejected_after_rehashed_tamper() {
    let (document, _ids, source_hash, bytes) = save_with_one_receipt();
    let bytes = rewrite_state(&bytes, |state| {
        state
            .receipts
            .first_mut()
            .unwrap()
            .request
            .expected_sequence = 7;
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn inventory_beyond_the_retained_pickup_is_rejected_after_rehashed_tamper() {
    let (document, ids, source_hash, bytes) = save_with_one_pickup();
    GameSession::resume(document.clone(), source_hash, &bytes, false)
        .expect("the untampered v1 save must still resume");
    let bytes = rewrite_state(&bytes, |state| {
        state
            .actors
            .get_mut(&ids.player)
            .unwrap()
            .inventory
            .insert(ids.item, 2);
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn destroyed_flag_on_a_non_destructible_object_is_rejected() {
    let (document, ids, source_hash, bytes) = fresh_save();
    let bytes = rewrite_state(&bytes, |state| {
        state.objects.get_mut(&ids.prop).unwrap().destroyed = true;
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn released_flag_without_throwable_or_supporting_physics_is_rejected() {
    let (document, ids, source_hash, bytes) = fresh_save();
    let bytes = rewrite_state(&bytes, |state| {
        state.objects.get_mut(&ids.prop).unwrap().released = true;
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn fleeing_flag_on_an_actor_that_does_not_flee_is_rejected() {
    let (document, ids, source_hash, bytes) = fresh_save();
    let bytes = rewrite_state(&bytes, |state| {
        state.actors.get_mut(&ids.player).unwrap().fleeing = true;
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn contact_receipt_with_an_unresolved_target_is_rejected() {
    let (document, ids, source_hash, bytes) = fresh_save();
    let command_id = CommandId::deterministic("save-integrity/invented-contact");
    let missing_target = EntityId::deterministic("save-integrity/missing-target");
    let bytes = rewrite_state(&bytes, |state| {
        state.contacts.insert(
            command_id,
            ContactReceipt {
                observation: ContactObservation {
                    command_id,
                    source: ids.prop,
                    target: missing_target,
                    initiator: Some(ids.player),
                    normal_speed_m_s: 1.0,
                },
                tick: state.tick,
                events: vec![GameplayEvent::Impact {
                    source: ids.prop,
                    target: missing_target,
                    initiator: Some(ids.player),
                    energy_j: 0.5,
                }],
            },
        );
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn non_normalized_object_rotation_is_rejected_after_rehashed_tamper() {
    let (document, ids, source_hash, bytes) = fresh_save();
    let bytes = rewrite_state(&bytes, |state| {
        state.objects.get_mut(&ids.prop).unwrap().rotation_xyzw = [0.0, 0.0, 0.0, 2.0];
    });
    assert_resume_rejects(&document, source_hash, &bytes);
}

#[test]
fn settled_throw_impact_save_preserves_exact_float_energy_on_resume() {
    use forge_gameplay::{ObjectObservation, PhysicsFrame};

    let (mut document, ids) = fixture();
    let source = document
        .objects
        .iter_mut()
        .find(|object| object.id == ids.prop)
        .unwrap();
    source.physics.mass_kg = 10.0;
    source.physics.throwable = true;
    let source_position = source.position;
    let source_hash = source_hash();
    let mut session = GameSession::new(document.clone(), source_hash).unwrap();
    session
        .execute(
            &GameRequest {
                command_id: CommandId::deterministic("save-integrity/float-throw"),
                expected_sequence: 0,
                actor: ids.player,
                action: GameAction::Throw {
                    object: ids.prop,
                    impulse: Vec3::new(1.0, 0.0, 0.0),
                },
            },
            ActionObservation {
                line_of_sight: true,
                confirmed_contact: true,
                water_contact: false,
            },
        )
        .unwrap();

    // Controlled domain observation, not a runtime collision. This f32 speed
    // produces an f64 energy that used to drift by one bit in the native codec.
    let contact_id = CommandId::deterministic("save-integrity/float-contact");
    session
        .advance_frame(&PhysicsFrame {
            simulation_step_ns: None,
            source_hash,
            tick: 1,
            actors: vec![],
            objects: vec![ObjectObservation {
                object: ids.prop,
                position: source_position,
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                in_motion: false,
            }],
            contacts: vec![ContactObservation {
                command_id: contact_id,
                source: ids.prop,
                target: ids.door,
                initiator: Some(ids.player),
                normal_speed_m_s: 0.136_673_15,
            }],
            heat: vec![],
            danger: vec![],
        })
        .unwrap();
    let impact_energy = |state: &GameState| {
        state.contacts[&contact_id]
            .events
            .iter()
            .find_map(|event| {
                if let GameplayEvent::Impact { energy_j, .. } = event {
                    Some(energy_j.to_bits())
                } else {
                    None
                }
            })
            .unwrap()
    };
    assert_eq!(impact_energy(session.state()), 0x3fb7_e8ea_46a6_2d00);
    let before_hash = canonical_json_sha256(session.state()).unwrap();
    let bytes = session.save_bytes().unwrap();
    let resumed = GameSession::resume(document, source_hash, &bytes, false)
        .expect("an untampered settled impact Save must Resume with the same state hash");
    assert_eq!(
        impact_energy(resumed.state()),
        impact_energy(session.state())
    );
    assert_eq!(canonical_json_sha256(resumed.state()).unwrap(), before_hash);
    assert_eq!(resumed.state(), session.state());
}
