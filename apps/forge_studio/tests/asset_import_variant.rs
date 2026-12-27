#![cfg(not(target_arch = "wasm32"))]
use forge_assets::governed_import::{
    AssetProvenance, AssetRights, GovernedAssetKind, RedistributionRights,
};
use forge_core::{AssetId, CommandId, bytes_sha256};
use forge_studio_frontend::{asset_import_native::AssetImportStore, asset_import_protocol::*};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    store: AssetImportStore,
    parent: PreparedImport,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "forge-variant-{}-{}-Élan",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let store = AssetImportStore::new(&root).unwrap();
        let parent = store.prepare(&candidate("parent")).unwrap();
        store.apply(parent.command_id, parent.plan_sha256).unwrap();
        Self {
            root,
            store,
            parent,
        }
    }
    fn variant(&self) -> ImportCandidate {
        let mut child = candidate("variant");
        child.expected_revision = 1;
        child.derived_from = Some(self.parent.asset.id);
        child.authored_changes = true;
        child.source = Some(ImportSource {
            kind: ImportSourceKind::Recipe,
            upload: upload("recipe.json", br#"{"translate":[0,1,0]}"#.to_vec()),
        });
        child
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn upload(name: &str, bytes: Vec<u8>) -> ImportUpload {
    ImportUpload {
        name: name.into(),
        byte_length: u64::try_from(bytes.len()).unwrap(),
        bytes,
    }
}
fn candidate(name: &str) -> ImportCandidate {
    let mut json =
        serde_json::to_vec(&serde_json::json!({"asset":{"version":"2.0","generator":name}}))
            .unwrap();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2_u32.to_le_bytes());
    bytes.extend(u32::try_from(20 + json.len()).unwrap().to_le_bytes());
    bytes.extend(u32::try_from(json.len()).unwrap().to_le_bytes());
    bytes.extend(b"JSON");
    bytes.extend(json);
    ImportCandidate {
        command_id: CommandId::deterministic(name),
        expected_revision: 0,
        asset_id: AssetId::deterministic(name),
        expected_asset_sha256: None,
        derived_from: None,
        name: format!("Asset {name}"),
        kind: GovernedAssetKind::Mesh,
        provenance: AssetProvenance {
            source: "Original local fixture".into(),
            author: "Forge test contributors".into(),
            license: "CC0-1.0".into(),
            evidence: "Authored original".into(),
            acquired_on: "2026-10-15".into(),
            rights: AssetRights {
                local_use: true,
                redistribution: RedistributionRights::Unknown,
                redistribution_evidence: None,
            },
        },
        license_text: "Original authored test fixture, CC0-1.0 public domain dedication.".into(),
        payload: upload("model.glb", bytes),
        authored_changes: false,
        source: None,
        thumbnail: None,
    }
}

#[test]
fn explicit_variant_gets_a_new_id_preserved_parent_and_durable_retouch_source() {
    let f = Fixture::new();
    let before = f.store.state().unwrap();
    let request = ImportRequest::Prepare {
        candidate: Box::new(f.variant()),
    };
    assert_eq!(
        decode_request(&encode_request(&request).unwrap()).unwrap(),
        request
    );
    let plan = f.store.prepare(&f.variant()).unwrap();
    assert_ne!(plan.asset.id, f.parent.asset.id);
    assert_eq!(plan.asset.derived_from, Some(f.parent.asset.id));
    assert!(plan.asset.authored_changes);
    assert!(plan.asset.durable_source.is_some());
    assert!(!plan.asset.transformations.is_empty());
    assert_eq!(f.store.state().unwrap(), before);
    f.store.apply(plan.command_id, plan.plan_sha256).unwrap();
    let assets = f.store.state().unwrap().catalog.unwrap().assets;
    assert_eq!(assets.len(), 2);
    assert!(assets.contains(&f.parent.asset));
    let snapshot = f
        .store
        .export_snapshot(&[(plan.asset.id, plan.asset.payload.sha256)], false)
        .unwrap();
    assert_eq!(snapshot.catalog.assets.len(), 2);
}

#[test]
fn variant_requires_known_distinct_parent_same_type_and_explicit_durable_retouches() {
    let f = Fixture::new();
    for case in 0..6 {
        let mut child = f.variant();
        let expected = match case {
            0 => {
                child.derived_from = Some(AssetId::deterministic("unknown-parent"));
                "variant parent"
            }
            1 => {
                child.asset_id = f.parent.asset.id;
                child.expected_asset_sha256 = Some(f.parent.asset.payload.sha256);
                "variant identity"
            }
            2 => {
                child.kind = GovernedAssetKind::Audio;
                "variant media type"
            }
            3 => {
                child.authored_changes = false;
                "variant retouches"
            }
            4 => {
                child.source = None;
                "variant retouches"
            }
            _ => {
                child.provenance.rights.local_use = false;
                "variant local rights"
            }
        };
        let error = f.store.prepare(&child).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
    assert_eq!(f.store.state().unwrap().revision, 1);
}

#[test]
fn reimport_of_variant_keeps_parent_and_id_and_cannot_reparent_or_escalate_publication() {
    let f = Fixture::new();
    let first = f.store.prepare(&f.variant()).unwrap();
    f.store.apply(first.command_id, first.plan_sha256).unwrap();
    let mut revised = f.variant();
    revised.command_id = CommandId::deterministic("variant-reimport");
    revised.expected_revision = 2;
    revised.expected_asset_sha256 = Some(first.asset.payload.sha256);
    revised.derived_from = None; // Existing and older clients cannot silently clear lineage.
    revised.provenance.rights.redistribution = RedistributionRights::Allowed;
    revised.payload = candidate("variant-retouched").payload;
    let plan = f.store.prepare(&revised).unwrap();
    assert_eq!(plan.asset.id, first.asset.id);
    assert_eq!(plan.asset.derived_from, first.asset.derived_from);
    f.store.apply(plan.command_id, plan.plan_sha256).unwrap();
    assert!(f.store.export_snapshot(&[], true).is_err()); // Parent's unknown rights remain binding.
    revised.command_id = CommandId::deterministic("reparent");
    revised.expected_revision = 3;
    revised.expected_asset_sha256 = Some(plan.asset.payload.sha256);
    revised.derived_from = Some(AssetId::deterministic("another-parent"));
    assert!(
        f.store
            .prepare(&revised)
            .unwrap_err()
            .contains("variant parent")
    );
    assert_eq!(
        f.store
            .read(
                first.asset.id,
                first.asset.payload.sha256,
                ImportReadRole::Payload
            )
            .unwrap()
            .sha256,
        bytes_sha256(&candidate("variant").payload.bytes)
    );
}

#[test]
fn bib25_revision_keeps_identity_and_variant_undo_preserves_saved_scene() {
    use forge_core::Transform;
    use forge_project::{
        authoring::new_terrain,
        zone_authoring::{
            placements::{ManualPlacement, PlacementEdit},
            session::ZoneEditSession,
        },
    };

    let f = Fixture::new();
    let original = &f.parent.asset;
    let mut scene = ZoneEditSession::from_initial_terrain(
        new_terrain("bib25-synthetic", "zone", "Revision proof").unwrap(),
    )
    .unwrap();
    let placement = ManualPlacement {
        id: forge_core::EntityId::deterministic("bib25-placement"),
        name: "Saved A".into(),
        asset_id: original.id,
        asset_hash: original.payload.sha256,
        transform: Transform::IDENTITY,
        physics: None,
        particles: None,
        local_lights: None,
        locked: false,
    };
    let insert = scene
        .head()
        .prepare_placement(
            CommandId::deterministic("bib25-insert"),
            PlacementEdit::Insert {
                placement: placement.clone(),
            },
        )
        .unwrap();
    scene.execute(&insert).unwrap();
    let saved = scene.delta_archive_bytes().unwrap();

    let mut revision = candidate("parent");
    revision.command_id = CommandId::deterministic("bib25-revise");
    revision.expected_revision = 1;
    revision.expected_asset_sha256 = Some(original.payload.sha256);
    revision.payload = candidate("parent-v2").payload;
    let revised = f.store.prepare(&revision).unwrap();
    assert_eq!(revised.asset.id, original.id);
    assert_eq!(revised.asset.derived_from, None);
    assert_ne!(revised.asset.payload.sha256, original.payload.sha256);
    f.store
        .apply(revised.command_id, revised.plan_sha256)
        .unwrap();

    let mut child = f.variant();
    child.expected_revision = 2;
    let variant = f.store.prepare(&child).unwrap();
    assert_ne!(variant.asset.id, revised.asset.id);
    assert_eq!(variant.asset.derived_from, Some(revised.asset.id));
    f.store
        .apply(variant.command_id, variant.plan_sha256)
        .unwrap();
    for asset in [original, &revised.asset] {
        let file = f
            .store
            .read(asset.id, asset.payload.sha256, ImportReadRole::Payload)
            .unwrap();
        assert_eq!(file.sha256, asset.payload.sha256);
    }
    let reopened = ZoneEditSession::from_archive_bytes(&saved).unwrap();
    reopened
        .visit_current_model_placements(|p| {
            assert_eq!(
                (p.asset_id, p.asset_hash),
                (original.id, original.payload.sha256)
            );
            Ok(())
        })
        .unwrap();

    let undo = f
        .store
        .undo(CommandId::deterministic("bib25-undo-variant"), 3)
        .unwrap();
    assert!(undo.undo);
    let state = f.store.state().unwrap();
    let assets = state.catalog.unwrap().assets;
    assert_eq!(assets, vec![revised.asset]);
    assert_eq!(
        f.store
            .read(
                original.id,
                original.payload.sha256,
                ImportReadRole::Payload
            )
            .unwrap()
            .sha256,
        original.payload.sha256
    );
}

#[test]
fn bib25_ambiguous_variant_name_is_refused_without_changing_parent() {
    let f = Fixture::new();
    let before = f.store.state().unwrap();
    let mut child = f.variant();
    child.name = "  ASSET   PARENT  ".into();
    let error = f.store.prepare(&child).unwrap_err();
    assert!(error.contains("name is ambiguous"), "{error}");
    assert_eq!(f.store.state().unwrap(), before);
    assert_eq!(
        f.store
            .read(
                f.parent.asset.id,
                f.parent.asset.payload.sha256,
                ImportReadRole::Payload
            )
            .unwrap()
            .sha256,
        f.parent.asset.payload.sha256
    );
}
