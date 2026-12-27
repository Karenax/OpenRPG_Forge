//! Attested Vault anchors stay bound to their exact placement through the
//! retained project archive; a divergent pin is refused instead of dropped.
use forge_core::{AssetId, CommandId, ContentHash, EntityId, Transform};
use forge_project::{
    authoring::new_terrain,
    zone_authoring::{
        placements::{
            DerivedMaskAnchor, DerivedNormalPairAnchor, DerivedTextureAnchor,
            DerivedTextureAnchorReference, DerivedTextureFamily, DerivedTexturePlacementPin,
            DerivedTextureReference, ManualPlacement, PlacementEdit,
        },
        session::ZoneEditSession,
    },
};

fn hash(byte: u8) -> ContentHash {
    ContentHash::from_bytes([byte; 32])
}

fn reference() -> DerivedTextureReference {
    DerivedTextureReference {
        schema_version: 1,
        card_id: "demo.mountain-c-abc00000000003615645591284168090".into(),
        pack_id: "demo".into(),
        pack_revision: "rev-one".into(),
        catalog_revision: hash(20),
        registry_sha256: hash(21),
        contract_revision: "openrpg.derived-texture-contract.v1".into(),
        model_sha256: hash(3),
        details_sha256: hash(22),
        sidecar_sha256: hash(23),
        entries: vec![
            DerivedTextureAnchorReference {
                slot: 5,
                record_index: 0,
                family: DerivedTextureFamily::NormalPair,
                identity: hash(1),
                anchor: DerivedTextureAnchor::NormalPair(DerivedNormalPairAnchor {
                    identity: hash(1),
                    schema_version: 2,
                    source_a_png_sha256: hash(4),
                    source_a_meta_sha256: hash(5),
                    source_a_capture_sha256: hash(6),
                    source_b_png_sha256: hash(7),
                    source_b_meta_sha256: hash(8),
                    source_b_capture_sha256: hash(9),
                    storage_sha256: hash(10),
                    width: 1024,
                    height: 1024,
                    mip_count: 11,
                }),
            },
            DerivedTextureAnchorReference {
                slot: 1,
                record_index: 0,
                family: DerivedTextureFamily::Mask,
                identity: hash(2),
                anchor: DerivedTextureAnchor::Mask(DerivedMaskAnchor {
                    identity: hash(2),
                    exr_sha256: hash(11),
                    source_meta_sha256: hash(12),
                    decode_receipt_sha256: hash(13),
                    storage_sha256: hash(14),
                    width: 2048,
                    height: 2048,
                    mip_count: 12,
                }),
            },
        ],
    }
}

fn placement() -> ManualPlacement {
    ManualPlacement {
        id: EntityId::deterministic("mountain-c-placement"),
        name: "Montagne C".into(),
        asset_id: AssetId::deterministic("demo.mountain-c"),
        asset_hash: hash(3),
        physics: None,
        particles: None,
        local_lights: None,
        transform: Transform::IDENTITY,
        locked: false,
    }
}

fn pin(placement: &ManualPlacement) -> DerivedTexturePlacementPin {
    DerivedTexturePlacementPin {
        placement: placement.id,
        asset_id: placement.asset_id,
        reference: Box::new(reference()),
    }
}

fn session() -> ZoneEditSession {
    ZoneEditSession::from_initial_terrain(new_terrain("anchors", "zone", "Zone").unwrap()).unwrap()
}

fn apply(session: &mut ZoneEditSession, edit: PlacementEdit, key: &str) {
    let request = session
        .head()
        .prepare_placement(CommandId::deterministic(key), edit)
        .unwrap();
    session.execute(&request).unwrap();
}

#[test]
fn attested_pins_round_trip_all_archive_encodings_and_undo() {
    let mut session = session();
    let placement = placement();
    apply(
        &mut session,
        PlacementEdit::InsertAttested {
            derived: Box::new(pin(&placement)),
            placement: placement.clone(),
        },
        "insert-attested",
    );
    assert_eq!(session.head().version, 20);
    let stored = session
        .head()
        .corrections
        .derived_texture_pins
        .as_deref()
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].reference.entries.len(), 2);
    for bytes in [
        session.archive_bytes().unwrap(),
        session.compact_archive_bytes().unwrap(),
        session.delta_archive_bytes().unwrap(),
    ] {
        let reopened = ZoneEditSession::from_archive_bytes(&bytes).unwrap();
        assert_eq!(reopened.head(), session.head());
        assert_eq!(
            reopened.head().corrections.derived_texture_pins.as_deref(),
            Some(stored)
        );
    }
    let undo = session
        .head()
        .prepare_placement(
            CommandId::deterministic("remove-attested"),
            PlacementEdit::Remove { id: placement.id },
        )
        .unwrap();
    session.execute(&undo).unwrap();
    assert!(session.head().corrections.derived_texture_pins.is_none());
    assert_eq!(session.head().version, 2);
}

#[test]
fn divergent_anchor_and_stale_pin_are_refused() {
    let mut session = session();
    let placement = placement();
    apply(
        &mut session,
        PlacementEdit::InsertAttested {
            derived: Box::new(pin(&placement)),
            placement: placement.clone(),
        },
        "insert-attested",
    );
    let bytes = session.head().to_bytes().unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    value["corrections"]["derived_texture_pins"][0]["reference"]["entries"][0]["anchor"]["identity"] =
        serde_json::json!(hash(30).to_string());
    let changed = serde_json::to_vec(&value).unwrap();
    assert!(
        forge_project::zone_authoring::ZoneAuthoringHead::from_bytes(&changed)
            .unwrap_err()
            .contains("identity")
    );

    let mut missing = session.head().clone();
    missing.corrections.derived_texture_pins = Some(vec![pin(&ManualPlacement {
        id: EntityId::deterministic("unknown"),
        ..placement.clone()
    })]);
    assert!(missing.validate().is_err());

    let replacement = session
        .head()
        .prepare_placement(
            CommandId::deterministic("replace-attested"),
            PlacementEdit::ReplaceAsset {
                ids: vec![placement.id],
                expected_asset_id: placement.asset_id,
                expected_asset_hash: placement.asset_hash,
                asset_id: AssetId::deterministic("another"),
                asset_hash: hash(31),
            },
        )
        .unwrap_err();
    assert!(replacement.contains("derived texture anchors"));
}

#[test]
fn duplicate_keeps_the_anchor_pin_bound_to_the_new_identity() {
    let mut session = session();
    let placement = placement();
    apply(
        &mut session,
        PlacementEdit::InsertAttested {
            derived: Box::new(pin(&placement)),
            placement: placement.clone(),
        },
        "insert-attested",
    );
    let copy = EntityId::deterministic("mountain-c-copy");
    apply(
        &mut session,
        PlacementEdit::Duplicate {
            source_id: placement.id,
            id: copy,
            transform: placement.transform,
        },
        "duplicate-attested",
    );
    let pins = session
        .head()
        .corrections
        .derived_texture_pins
        .as_deref()
        .unwrap();
    assert_eq!(pins.len(), 2);
    assert!(pins.iter().any(|pin| pin.placement == copy));
}
