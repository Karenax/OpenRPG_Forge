use forge_assets::{
    source_graph_glb::SourceGraphGlbReadBudget, source_physics_package::SourcePhysicsPackage,
};
use forge_core::bytes_sha256;
use std::collections::BTreeMap;

#[path = "support/source_graph_fixture.rs"]
mod source_graph_fixture;

fn package(carrier: &[u8]) -> SourcePhysicsPackage {
    let carrier_sha256 = bytes_sha256(carrier);
    let manifest = serde_json::to_vec(&serde_json::json!({
        "schema":"openrpg.source-physics-transport.v1",
        "rows":[{"carrier_sha256":carrier_sha256,"components":[]}]
    }))
    .unwrap();
    SourcePhysicsPackage {
        carrier_sha256,
        manifest_sha256: bytes_sha256(&manifest),
        manifest,
        candidates: BTreeMap::new(),
    }
}

#[test]
fn carrier_resolution_checks_pins_and_complete_candidate_ownership() {
    let carrier = source_graph_fixture::fixture().unwrap();
    let mut package = package(&carrier);
    let wire = package.encode().unwrap();
    let decoded = SourcePhysicsPackage::decode_pinned(
        &wire,
        package.carrier_sha256,
        package.manifest_sha256,
        bytes_sha256(&wire),
    )
    .unwrap();
    let (graph, components) = decoded
        .resolve_for_carrier(&carrier, SourceGraphGlbReadBudget::Standard)
        .unwrap();
    assert_eq!(graph.document()["nodes"].as_array().unwrap().len(), 1);
    assert!(components.is_empty());

    package
        .candidates
        .insert("unowned.bin".into(), b"unowned".to_vec());
    assert!(
        package
            .resolve_for_carrier(&carrier, SourceGraphGlbReadBudget::Standard)
            .err()
            .unwrap()
            .contains("without declared owner")
    );
    package.candidates.clear();
    let mut changed_carrier = carrier.clone();
    changed_carrier[0] ^= 1;
    assert!(
        package
            .resolve_for_carrier(&changed_carrier, SourceGraphGlbReadBudget::Standard)
            .is_err()
    );
    package.manifest.push(b' ');
    assert!(
        package
            .resolve_for_carrier(&carrier, SourceGraphGlbReadBudget::Standard)
            .is_err()
    );
}

fn plain_carrier() -> Vec<u8> {
    const GUID: &str = "abc00000000008070227094333872325";
    let document = serde_json::json!({
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": 0}],
        "nodes": [{
            "extras": {"unity_source_node": {
                "path": "root/Collider",
                "gameobject": {"guid": GUID, "file_id": "100"},
                "active_source_parent_chain": true,
                "native_collider_observations": [{
                    "identity": {"guid": GUID, "file_id": "200", "type": "UnityEngine.BoxCollider"},
                    "serialized": [
                        {"property_path": "m_GameObject", "property_type": "ObjectReference",
                         "reference": {"guid": GUID, "file_id": "100"}},
                        {"property_path": "m_Center", "property_type": "Vector3",
                         "vector": [0.0, 0.0, 0.0]},
                        {"property_path": "m_Size", "property_type": "Vector3",
                         "vector": [1.0, 2.0, 3.0]},
                        {"property_path": "m_Enabled", "property_type": "Boolean", "boolean": true},
                        {"property_path": "m_IsTrigger", "property_type": "Boolean", "boolean": false}
                    ]
                }]
            }}
        }]
    });
    let mut json = serde_json::to_vec(&document).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
    let total = 12 + 8 + json.len() + 8;
    let mut carrier = b"glTF".to_vec();
    carrier.extend(2_u32.to_le_bytes());
    carrier.extend(u32::try_from(total).unwrap().to_le_bytes());
    carrier.extend(u32::try_from(json.len()).unwrap().to_le_bytes());
    carrier.extend(b"JSON");
    carrier.extend(json);
    carrier.extend(0_u32.to_le_bytes());
    carrier.extend(b"BIN\0");
    carrier
}

#[test]
fn plain_glb_box_package_resolves_without_a_source_graph() {
    const GUID: &str = "abc00000000008070227094333872325";
    let carrier = plain_carrier();
    let carrier_sha256 = bytes_sha256(&carrier);
    let serialized = serde_json::json!([
        {"property_path": "m_GameObject", "property_type": "ObjectReference",
         "reference": {"guid": GUID, "file_id": "100"}},
        {"property_path": "m_Center", "property_type": "Vector3", "vector": [0.0, 0.0, 0.0]},
        {"property_path": "m_Size", "property_type": "Vector3", "vector": [1.0, 2.0, 3.0]},
        {"property_path": "m_Enabled", "property_type": "Boolean", "boolean": true},
        {"property_path": "m_IsTrigger", "property_type": "Boolean", "boolean": false}
    ]);
    let manifest = serde_json::to_vec(&serde_json::json!({
        "schema": "openrpg.source-physics-transport.v1",
        "rows": [{"carrier_sha256": carrier_sha256, "components": [{
            "source_binding": {
                "glb_sha256": carrier_sha256,
                "node_index": 0,
                "node_path": "root/Collider",
                "source_component": {"guid": GUID, "file_id": "200", "type": "UnityEngine.BoxCollider"},
                "source_serialized_properties": serialized,
                "kind": "box"
            },
            "shape_transport": {"kind": "native_box_observation",
                                "coordinate_space": "target_node_local",
                                "native_shape_equivalence": false},
            "backend_policy_qualified": false,
            "native_metrics": {"source_guid": GUID, "source_file_id": "200"}
        }]}]
    })).unwrap();
    let package = SourcePhysicsPackage {
        carrier_sha256,
        manifest_sha256: bytes_sha256(&manifest),
        manifest,
        candidates: BTreeMap::new(),
    };
    let (resolved, components) = package
        .resolve_for_carrier(&carrier, SourceGraphGlbReadBudget::Standard)
        .unwrap();
    assert_eq!(components.len(), 1);
    assert_eq!(resolved.document()["nodes"].as_array().unwrap().len(), 1);
    assert!(resolved.document().get("extensionsRequired").is_none());
}
