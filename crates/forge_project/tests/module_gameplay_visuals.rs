use forge_core::{AreaId, AssetId, EntityId, ModuleId, Transform, Vec3, bytes_sha256};
use forge_gameplay::*;
use forge_project::module_gameplay_visuals::*;

fn fixture() -> (
    GameplayDocument,
    Vec<GameplayVisualBinding>,
    Vec<VisualAssetPin>,
) {
    let player = EntityId::deterministic("visual-player");
    let friend = EntityId::deterministic("visual-friend");
    let object = EntityId::deterministic("visual-object");
    let area = AreaId::deterministic("visual-area");
    let actor = |id, role| ActorDefinition {
        id,
        role,
        name: "Actor".into(),
        position: Vec3::ZERO,
        max_vitality: 10,
        protection: 0,
        inventory_capacity: 10,
        dialogue: None,
        patrol: vec![],
        flees_danger: false,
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
        module_id: ModuleId::deterministic("visual-module"),
        area_id: area,
        player,
        profile: RulesProfile {
            id: "forge.gate3-minimal".into(),
            version: 1,
            interaction_range_m: 3.0,
            attack_range_m: 2.0,
            attack_damage: 1,
            attack_stamina_cost: 1,
            max_stamina: 10,
            max_action_receipts: 128,
            max_events_per_tick: 128,
            environment: None,
        },
        actors: vec![
            actor(player, ActorRole::Player),
            actor(friend, ActorRole::Friendly),
        ],
        objects: vec![ObjectDefinition {
            id: object,
            name: "Crate".into(),
            position: Vec3::new(2.0, 0.5, 0.0),
            kind: ObjectKind::Prop,
            physics: ObjectPhysics::default(),
        }],
        items: vec![],
        places: vec![],
        dialogues: vec![],
        quests: vec![],
    };
    document.validate().unwrap();
    let first = VisualAssetPin {
        asset_id: AssetId::deterministic("visual-asset"),
        sha256: bytes_sha256(b"first model"),
    };
    let variant = VisualAssetPin {
        asset_id: first.asset_id,
        sha256: bytes_sha256(b"authored variant model"),
    };
    let bindings = vec![friend, object]
        .into_iter()
        .map(|entity_id| GameplayVisualBinding {
            contact_anchor: None,
            animation: None,
            area_id: area,
            entity_id,
            asset: first,
            local_transform: Transform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        })
        .collect();
    (document, bindings, vec![first, variant])
}

#[test]
fn actor_and_object_bind_to_exact_catalog_pins_without_changing_gameplay() {
    let (document, bindings, assets) = fixture();
    validate_catalog(&bindings, &[document.area_id], &assets).unwrap();
    validate_for_document(&bindings, &document, &assets).unwrap();
    let wire = serde_json::to_vec(&bindings).unwrap();
    let reopened: Vec<GameplayVisualBinding> = serde_json::from_slice(&wire).unwrap();
    assert_eq!(bindings, reopened);
}

#[test]
fn configured_door_gesture_requires_explicit_player_interaction_clip() {
    let (mut document, mut bindings, assets) = fixture();
    let door = document.objects[0].id;
    document.objects[0].kind = ObjectKind::Door {
        initially_open: false,
    };
    let mut simulation = SimulationDefinition::default();
    simulation.door_gestures.insert(
        door,
        DoorGestureDefinition {
            version: 1,
            duration_ms: 1000,
            contact_ms: 500,
        },
    );
    let document = document
        .with_simulation_definition(Some(simulation))
        .unwrap();
    assert!(validate_for_document(&[], &document, &assets).is_err());
    assert!(validate_for_document(&bindings, &document, &assets).is_err());
    bindings[0].entity_id = document.player;
    bindings[0].animation = Some(GameplayAnimationProfile {
        version: 1,
        skin_index: 0,
        idle: None,
        walk: None,
        run: None,
        turn: None,
        interact: Some("ReachDoor".into()),
    });
    assert!(validate_for_document(&bindings, &document, &assets).is_ok());
}

#[test]
fn animation_profiles_are_optional_actor_only_and_cannot_follow_a_replaced_pin_silently() {
    let (document, mut bindings, assets) = fixture();
    let legacy = serde_json::to_value(&bindings[0]).unwrap();
    assert!(legacy.get("animation").is_none());
    assert_eq!(
        serde_json::from_value::<GameplayVisualBinding>(legacy).unwrap(),
        bindings[0]
    );
    let profile = GameplayAnimationProfile {
        version: 1,
        skin_index: 0,
        idle: Some("Idle".into()),
        walk: Some("Walk".into()),
        run: None,
        turn: None,
        interact: None,
    };
    bindings[0].animation = Some(profile.clone());
    validate_for_document(&bindings, &document, &assets).unwrap();
    let wire = serde_json::to_vec(&bindings).unwrap();
    assert_eq!(
        serde_json::from_slice::<Vec<GameplayVisualBinding>>(&wire).unwrap(),
        bindings
    );
    let before = bindings.clone();
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &[bindings[0].entity_id],
            assets[0],
            assets[1],
            &assets
        )
        .is_err()
    );
    assert_eq!(bindings, before);
    bindings[1].animation = Some(profile.clone());
    assert!(validate_for_document(&bindings, &document, &assets).is_err());
    for invalid in [
        GameplayAnimationProfile {
            version: 2,
            ..profile.clone()
        },
        GameplayAnimationProfile {
            idle: None,
            walk: None,
            ..profile.clone()
        },
        GameplayAnimationProfile {
            walk: Some("\n".into()),
            ..profile.clone()
        },
    ] {
        assert!(invalid.validate().is_err());
    }
}

#[test]
fn missing_gameplay_identity_is_refused_and_player_binding_is_explicit() {
    let (document, mut bindings, assets) = fixture();
    bindings[0].entity_id = EntityId::deterministic("absent-target");
    assert!(validate_for_document(&bindings, &document, &assets).is_err());
    bindings[0].entity_id = document.player;
    assert!(validate_for_document(&bindings, &document, &assets).is_ok());
}

#[test]
fn wrong_area_hash_and_duplicate_bindings_are_refused() {
    let (document, bindings, assets) = fixture();
    let mut bad = bindings.clone();
    bad[0].area_id = AreaId::deterministic("absent-area");
    assert!(validate_catalog(&bad, &[document.area_id], &assets).is_err());
    let mut bad = bindings.clone();
    bad[0].asset.sha256 = bytes_sha256(b"unknown payload");
    assert!(validate_catalog(&bad, &[document.area_id], &assets).is_err());
    let mut bad = bindings.clone();
    bad.push(bindings[0].clone());
    assert!(validate_for_document(&bad, &document, &assets).is_err());
}

#[test]
fn replacement_keeps_identity_transform_other_bindings_and_original_snapshot() {
    let (document, bindings, assets) = fixture();
    let before = bindings.clone();
    let target = bindings[1].entity_id;
    let changed = replace_asset(
        &bindings,
        document.area_id,
        &[target],
        assets[0],
        assets[1],
        &assets,
    )
    .unwrap();
    assert_eq!(bindings, before);
    assert_eq!(changed[0], bindings[0]);
    assert_eq!(changed[1].entity_id, target);
    assert_eq!(changed[1].local_transform, bindings[1].local_transform);
    assert_eq!(changed[1].asset, assets[1]);
    validate_for_document(&changed, &document, &assets).unwrap();
    let restored = replace_asset(
        &changed,
        document.area_id,
        &[target],
        assets[1],
        assets[0],
        &assets,
    )
    .unwrap();
    assert_eq!(restored, before);
}

#[test]
fn stale_multi_target_review_and_missing_variant_are_refused_atomically() {
    let (document, bindings, assets) = fixture();
    let targets = bindings.iter().map(|b| b.entity_id).collect::<Vec<_>>();
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &targets,
            assets[1],
            assets[0],
            &assets
        )
        .is_err()
    );
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &targets,
            assets[0],
            assets[1],
            &assets[..1]
        )
        .is_err()
    );
    let mut missing = targets.clone();
    missing.push(EntityId::deterministic("missing"));
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &missing,
            assets[0],
            assets[1],
            &assets
        )
        .is_err()
    );
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &[],
            assets[0],
            assets[1],
            &assets
        )
        .is_err()
    );
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &[targets[0], targets[0]],
            assets[0],
            assets[1],
            &assets
        )
        .is_err()
    );
}

#[test]
fn invalid_transform_and_resource_limits_are_checked() {
    let (document, mut bindings, assets) = fixture();
    bindings[0].local_transform.scale.x = 0.0;
    assert!(validate_catalog(&bindings, &[document.area_id], &assets).is_err());
    bindings[0].local_transform = Transform::IDENTITY;
    let many = vec![bindings[0].clone(); MAX_GAMEPLAY_VISUAL_BINDINGS + 1];
    assert!(validate_catalog(&many, &[document.area_id], &assets).is_err());
}

#[test]
fn contact_anchors_are_optional_bounded_and_match_gameplay_roles() {
    let (mut document, mut bindings, assets) = fixture();
    let old = serde_json::to_value(&bindings).unwrap();
    assert!(
        old.as_array()
            .unwrap()
            .iter()
            .all(|value| value.get("contact_anchor").is_none())
    );
    document.objects[0].kind = ObjectKind::Door {
        initially_open: false,
    };
    bindings[0].animation = Some(GameplayAnimationProfile {
        version: 1,
        skin_index: 0,
        idle: None,
        walk: None,
        run: None,
        turn: None,
        interact: Some("Reach".into()),
    });
    bindings[0].contact_anchor = Some(VisualContactAnchor {
        version: 1,
        anchor: VisualContactAnchorKind::Hand {
            joint_path: vec!["Root".into(), "Hand".into()],
            local_offset_m: Vec3::ZERO,
        },
    });
    bindings[1].contact_anchor = Some(VisualContactAnchor {
        version: 1,
        anchor: VisualContactAnchorKind::Handle {
            local_offset_m: Vec3::new(0.2, 0.3, 0.0),
        },
    });
    validate_for_document(&bindings, &document, &assets).unwrap();
    let bytes = serde_json::to_vec(&bindings).unwrap();
    assert_eq!(
        serde_json::from_slice::<Vec<GameplayVisualBinding>>(&bytes).unwrap(),
        bindings
    );
    let mut invalid = bindings.clone();
    invalid[0].animation = None;
    assert!(validate_for_document(&invalid, &document, &assets).is_err());
    invalid = bindings.clone();
    invalid[1].contact_anchor = invalid[0].contact_anchor.clone();
    assert!(validate_for_document(&invalid, &document, &assets).is_err());
    invalid = bindings.clone();
    invalid[0].contact_anchor = Some(VisualContactAnchor {
        version: 1,
        anchor: VisualContactAnchorKind::Hand {
            joint_path: vec!["Root/Hand".into()],
            local_offset_m: Vec3::ZERO,
        },
    });
    assert!(validate_for_document(&invalid, &document, &assets).is_err());
    invalid = bindings.clone();
    invalid[1].contact_anchor = Some(VisualContactAnchor {
        version: 1,
        anchor: VisualContactAnchorKind::Handle {
            local_offset_m: Vec3::new(f32::NAN, 0.0, 0.0),
        },
    });
    assert!(validate_for_document(&invalid, &document, &assets).is_err());
    invalid[1].contact_anchor = Some(VisualContactAnchor {
        version: 1,
        anchor: VisualContactAnchorKind::Handle {
            local_offset_m: Vec3::new(11.0, 0.0, 0.0),
        },
    });
    assert!(validate_for_document(&invalid, &document, &assets).is_err());
    assert!(
        replace_asset(
            &bindings,
            document.area_id,
            &[bindings[1].entity_id],
            assets[0],
            assets[1],
            &assets
        )
        .is_err()
    );
}
