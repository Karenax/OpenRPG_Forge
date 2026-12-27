//! Resolve measured material values with an explicit target scene policy.
//! Source contact offset is retained as evidence, never treated as contact skin.
//! An optional versioned presence block distinguishes a serialized property
//! absence from an explicit zero; an unqualified absence remains a refusal.
//! This adapter does not qualify native simulation or original-project settings.
use crate::{source_collider_projection::ContactPolicy, source_colliders};
use bevy_rapier3d::prelude::{
    CoefficientCombineRule, CollisionGroups, ContactSkin, Friction, Group, Restitution,
    SolverGroups,
};
use forge_assets::source_physics_transport::PhysicsTransportComponent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Caller-owned settings for the target scene; no default matrix or skin.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactSceneSettings {
    pub layer_matrix: [u32; 32],
    pub contact_skin_m: f32,
    pub evidence: String,
}

fn scalar(value: &Value, key: &str) -> Result<f32, String> {
    let number = value[key]
        .as_f64()
        .ok_or_else(|| format!("Contact {key} absent"))?;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Exact Float32 round trip checked below"
    )]
    let result = number as f32;
    if !result.is_finite() || result < 0. || f64::from(result).to_bits() != number.to_bits() {
        return Err(format!("Contact {key} invalid or not exact Float32"));
    }
    Ok(result)
}

fn properties(original: &Value) -> Result<BTreeMap<&str, &Value>, String> {
    let mut result = BTreeMap::new();
    for property in original["serialized"]
        .as_array()
        .ok_or("Contact properties absent")?
    {
        let path = property["property_path"]
            .as_str()
            .ok_or("Contact property path absent")?;
        if result.insert(path, property).is_some() {
            return Err("Duplicate contact property".into());
        }
    }
    Ok(result)
}

/// Paths governed by the optional `source_property_presence` block.
const PRESENCE_PATHS: [&str; 3] = [
    "m_IncludeLayers.m_Bits",
    "m_ExcludeLayers.m_Bits",
    "m_LayerOverridePriority",
];

/// No Unity version is qualified to interpret a serialized property absence.
/// The list remains empty until an explicit qualification admits a version.
const QUALIFIED_ABSENCE_VERSIONS: &[&str] = &[];

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeclaredPresence {
    Present,
    Absent,
}

fn component_type_matches(identity_type: &str, component_type: &str) -> bool {
    component_type == identity_type
        || identity_type
            .strip_prefix("UnityEngine.")
            .is_some_and(|name| name == component_type)
}

/// Validate the optional `evidence.source_property_presence` block. The block
/// declares `presence_schema` 1, `unity_version`, `component_type`, `identity`,
/// and exactly three `properties` entries with `property_path` and `state`.
/// It returns serialized absences admitted by a qualified Unity version.
/// Without a block, the caller keeps the existing value-only predicate unchanged.
fn declared_presence(
    component: &PhysicsTransportComponent,
    properties: &BTreeMap<&str, &Value>,
) -> Result<BTreeSet<&'static str>, String> {
    let Some(block) = component.evidence.get("source_property_presence") else {
        return Ok(BTreeSet::new());
    };
    if block["presence_schema"].as_u64() != Some(1) {
        return Err("Source property presence schema unsupported".into());
    }
    if block["identity"] != component.original["identity"] {
        return Err("Source property presence identity differs".into());
    }
    let identity_type = component.original["identity"]["type"]
        .as_str()
        .ok_or("Source property presence component type absent")?;
    let component_type = block["component_type"]
        .as_str()
        .ok_or("Source property presence component type absent")?;
    if component_type.is_empty() || !component_type_matches(identity_type, component_type) {
        return Err("Source property presence component type differs".into());
    }
    let version = block["unity_version"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .ok_or("Source property presence Unity version absent")?;
    let entries = block["properties"]
        .as_array()
        .ok_or("Source property presence entries absent")?;
    if entries.len() != PRESENCE_PATHS.len() {
        return Err("Source property presence requires exactly three paths".into());
    }
    let mut declared_by_path = BTreeMap::new();
    for entry in entries {
        let path = entry["property_path"]
            .as_str()
            .ok_or("Source property presence path absent")?;
        if !PRESENCE_PATHS.contains(&path) {
            return Err("Source property presence path unsupported".into());
        }
        let entry_state = match entry["state"].as_str() {
            Some("present") => DeclaredPresence::Present,
            Some("absent") => DeclaredPresence::Absent,
            _ => return Err("Source property presence state unsupported".into()),
        };
        if declared_by_path.insert(path, entry_state).is_some() {
            return Err("Duplicate source property presence path".into());
        }
        match entry_state {
            DeclaredPresence::Present => {
                let property = properties
                    .get(path)
                    .ok_or("Source property presence contradicts serialized absence")?;
                if property["number"].as_f64().is_none() {
                    return Err(
                        "Source property presence requires a numeric serialized value".into(),
                    );
                }
            }
            DeclaredPresence::Absent => {
                if properties.contains_key(path) {
                    return Err("Source property presence contradicts serialized property".into());
                }
            }
        }
    }
    let absent = PRESENCE_PATHS
        .into_iter()
        .filter(|path| declared_by_path.get(*path) == Some(&DeclaredPresence::Absent))
        .collect::<BTreeSet<_>>();
    if absent.is_empty() {
        return Ok(absent);
    }
    if !QUALIFIED_ABSENCE_VERSIONS.contains(&version) {
        return Err("Serialized source property absence is not qualified".into());
    }
    Ok(absent)
}

/// Resolve the whole batch before any collider is allocated. Unsupported
/// material rules and per-collider layer overrides are retained as refusals.
pub fn contacts_from_transport(
    components: &[PhysicsTransportComponent],
    settings: &ContactSceneSettings,
) -> Result<BTreeMap<(String, String), ContactPolicy>, String> {
    if settings.evidence.trim().is_empty()
        || !settings.contact_skin_m.is_finite()
        || settings.contact_skin_m < 0.
    {
        return Err("Explicit target contact settings invalid".into());
    }
    for (layer, mask) in settings.layer_matrix.iter().enumerate() {
        for (other, other_mask) in settings.layer_matrix.iter().enumerate() {
            if ((mask >> other) & 1) != ((other_mask >> layer) & 1) {
                return Err("Target layer matrix is asymmetric".into());
            }
        }
    }
    let mut result = BTreeMap::new();
    for component in components {
        let identity = source_colliders::identity(&component.original["identity"])?;
        let Some(metrics) = &component.native_metrics else {
            if component.evidence["source_binding"]["kind"] != "unassigned_mesh" {
                return Err("Contact metrics absent for assigned shape".into());
            }
            continue;
        };
        let properties = properties(&component.original)?;
        let absent = declared_presence(component, &properties)?;
        for key in PRESENCE_PATHS {
            if absent.contains(key) {
                continue;
            }
            if properties.get(key).and_then(|p| p["number"].as_f64()) != Some(0.) {
                return Err(
                    "Source layer overrides require a dedicated pair-policy adapter".into(),
                );
            }
        }
        let material = properties
            .get("m_Material")
            .ok_or("Source material reference absent")?;
        if ["guid", "file_id", "path", "type"]
            .iter()
            .any(|key| material["reference"][key].as_str() != Some(""))
        {
            return Err("Explicit source physics material requires its measured transport".into());
        }
        let measured = &metrics["implicit_material"];
        if measured["original_reference_null"] != true
            || measured["friction_combine"] != "Average"
            || measured["bounce_combine"] != "Average"
        {
            return Err("Source material combine rule unsupported".into());
        }
        let friction = scalar(measured, "dynamic_friction")?;
        if friction.to_bits() != scalar(measured, "static_friction")?.to_bits() {
            return Err("Distinct static/dynamic friction requires a dedicated adapter".into());
        }
        let restitution = scalar(measured, "bounciness")?;
        let source_offset = scalar(metrics, "contact_offset")?;
        let layer = metrics["game_object_layer"]
            .as_u64()
            .ok_or("Source layer absent")?;
        let layer = usize::try_from(layer).map_err(|_| "Source layer invalid")?;
        let mask = *settings
            .layer_matrix
            .get(layer)
            .ok_or("Source layer outside 0..31")?;
        let membership = Group::from_bits_retain(1u32 << layer);
        let filter = Group::from_bits_retain(mask);
        let absence_evidence = if absent.is_empty() {
            ""
        } else {
            "serialized source property absence; "
        };
        let policy = ContactPolicy {
            friction: Friction {
                coefficient: friction,
                combine_rule: CoefficientCombineRule::Average,
            },
            restitution: Restitution {
                coefficient: restitution,
                combine_rule: CoefficientCombineRule::Average,
            },
            contact_skin: ContactSkin(settings.contact_skin_m),
            collision_groups: CollisionGroups::new(membership, filter),
            solver_groups: SolverGroups::new(membership, filter),
            evidence: format!(
                "{}; {absence_evidence}measured material, source contact offset {source_offset}; target skin {}; native simulation unqualified",
                settings.evidence, settings.contact_skin_m
            ),
        };
        policy.validate()?;
        if result.insert(identity, policy).is_some() {
            return Err("Duplicate source contact identity".into());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod presence_tests {
    use super::*;
    use serde_json::json;

    const GUID: &str = "abc00000000008070227094333872325";
    const COLLIDER_FILE: &str = "200";
    const TYPE: &str = "UnityEngine.MeshCollider";

    fn settings() -> ContactSceneSettings {
        ContactSceneSettings {
            layer_matrix: std::array::from_fn(|layer| 1_u32 << layer),
            contact_skin_m: 0.,
            evidence: "unit test".into(),
        }
    }

    fn material() -> Value {
        json!({
            "property_path": "m_Material",
            "property_type": "ObjectReference",
            "reference": {"guid": "", "file_id": "", "path": "", "type": ""},
        })
    }

    fn serialized(layer_values: [f64; 3]) -> Vec<Value> {
        let mut result = vec![material()];
        for (path, value) in PRESENCE_PATHS.into_iter().zip(layer_values) {
            result.push(json!({
                "property_path": path,
                "property_type": "UInt32",
                "number": value,
            }));
        }
        result
    }

    fn metrics(file_id: &str) -> Value {
        json!({
            "source_guid": GUID,
            "source_file_id": file_id,
            "implicit_material": {
                "original_reference_null": true,
                "friction_combine": "Average",
                "bounce_combine": "Average",
                "dynamic_friction": 0.5,
                "static_friction": 0.5,
                "bounciness": 0.,
            },
            "contact_offset": 0.,
            "game_object_layer": 0,
        })
    }

    fn presence(file_id: &str, states: [&str; 3]) -> Value {
        let properties = PRESENCE_PATHS
            .into_iter()
            .zip(states)
            .map(|(path, state)| json!({"property_path": path, "state": state}))
            .collect::<Vec<_>>();
        json!({
            "presence_schema": 1,
            "unity_version": "2021.3.30f1",
            "component_type": "MeshCollider",
            "identity": {"guid": GUID, "file_id": file_id, "type": TYPE},
            "properties": properties,
        })
    }

    fn component(
        file_id: &str,
        source_properties: &[Value],
        block: Option<Value>,
    ) -> PhysicsTransportComponent {
        let mut evidence = json!({"source_binding": {"kind": "assigned_mesh"}});
        if let Some(block) = block {
            evidence["source_property_presence"] = block;
        }
        PhysicsTransportComponent {
            source_node: 0,
            original: json!({
                "identity": {"guid": GUID, "file_id": file_id, "type": TYPE},
                "serialized": source_properties,
            }),
            native_metrics: Some(metrics(file_id)),
            candidate_positions: None,
            candidate_sha256: None,
            evidence,
        }
    }

    fn refusal(components: &[PhysicsTransportComponent]) -> String {
        contacts_from_transport(components, &settings())
            .err()
            .expect("presence refusal expected")
    }

    #[test]
    fn no_presence_block_preserves_the_existing_layer_refusal() {
        let components = [component(COLLIDER_FILE, &[material()], None)];
        let error = refusal(&components);
        assert_eq!(
            error,
            "Source layer overrides require a dedicated pair-policy adapter"
        );
    }

    #[test]
    fn no_presence_block_accepts_explicit_zero_overrides() {
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), None)];
        let policies = contacts_from_transport(&components, &settings()).unwrap();
        assert_eq!(policies.len(), 1);
    }

    #[test]
    fn absence_block_is_refused_while_the_allowlist_is_empty() {
        let block = presence(COLLIDER_FILE, ["absent"; 3]);
        let components = [component(COLLIDER_FILE, &[material()], Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Serialized source property absence is not qualified");
    }

    #[test]
    fn presence_block_accepts_present_zero_values() {
        let block = presence(COLLIDER_FILE, ["present"; 3]);
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let policies = contacts_from_transport(&components, &settings()).unwrap();
        assert_eq!(policies.len(), 1);
    }

    #[test]
    fn presence_block_accepts_the_full_component_type() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        block["component_type"] = json!(TYPE);
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let policies = contacts_from_transport(&components, &settings()).unwrap();
        assert_eq!(policies.len(), 1);
    }

    #[test]
    fn present_nonzero_value_keeps_the_layer_override_refusal() {
        let block = presence(COLLIDER_FILE, ["present"; 3]);
        let components = [component(
            COLLIDER_FILE,
            &serialized([0., 0., 1.]),
            Some(block),
        )];
        let error = refusal(&components);
        assert_eq!(
            error,
            "Source layer overrides require a dedicated pair-policy adapter"
        );
    }

    #[test]
    fn presence_block_requires_schema_one() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        block["presence_schema"] = json!(2);
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Source property presence schema unsupported");
    }

    #[test]
    fn presence_block_requires_the_component_identity() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        block["identity"]["file_id"] = json!("999");
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Source property presence identity differs");
    }

    #[test]
    fn presence_block_requires_the_component_type() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        block["component_type"] = json!("BoxCollider");
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Source property presence component type differs");
    }

    #[test]
    fn presence_block_requires_exactly_three_paths() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        let removed = block["properties"].as_array_mut().unwrap().pop();
        assert!(removed.is_some());
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(
            error,
            "Source property presence requires exactly three paths"
        );
    }

    #[test]
    fn presence_block_rejects_a_duplicate_path() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        let path = block["properties"][0]["property_path"].clone();
        block["properties"][1]["property_path"] = path;
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Duplicate source property presence path");
    }

    #[test]
    fn presence_block_rejects_an_unsupported_path() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        block["properties"][2]["property_path"] = json!("m_Other");
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Source property presence path unsupported");
    }

    #[test]
    fn presence_block_rejects_an_unknown_state() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        block["properties"][2]["state"] = json!("unreadable");
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Source property presence state unsupported");
    }

    #[test]
    fn absent_state_contradicts_a_serialized_property() {
        let block = presence(COLLIDER_FILE, ["absent"; 3]);
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        let error = refusal(&components);
        assert_eq!(
            error,
            "Source property presence contradicts serialized property"
        );
    }

    #[test]
    fn present_state_contradicts_a_missing_serialized_property() {
        let block = presence(COLLIDER_FILE, ["present"; 3]);
        let components = [component(COLLIDER_FILE, &[material()], Some(block))];
        let error = refusal(&components);
        assert_eq!(
            error,
            "Source property presence contradicts serialized absence"
        );
    }

    #[test]
    fn present_state_requires_a_numeric_serialized_value() {
        let block = presence(COLLIDER_FILE, ["present"; 3]);
        let mut values = serialized([0.; 3]);
        values[1]["number"] = Value::Null;
        let components = [component(COLLIDER_FILE, &values, Some(block))];
        let error = refusal(&components);
        assert_eq!(
            error,
            "Source property presence requires a numeric serialized value"
        );
    }

    #[test]
    fn present_state_requires_a_unity_version() {
        let mut block = presence(COLLIDER_FILE, ["present"; 3]);
        let removed = block.as_object_mut().unwrap().remove("unity_version");
        assert!(removed.is_some());
        let components = [component(COLLIDER_FILE, &serialized([0.; 3]), Some(block))];
        assert_eq!(
            refusal(&components),
            "Source property presence Unity version absent"
        );
    }

    #[test]
    fn absent_state_requires_a_unity_version() {
        let mut block = presence(COLLIDER_FILE, ["absent"; 3]);
        let removed = block.as_object_mut().unwrap().remove("unity_version");
        assert!(removed.is_some());
        let components = [component(COLLIDER_FILE, &[material()], Some(block))];
        let error = refusal(&components);
        assert_eq!(error, "Source property presence Unity version absent");
    }

    #[test]
    fn a_contradictory_component_refuses_the_whole_batch() {
        let valid = component(COLLIDER_FILE, &serialized([0.; 3]), None);
        let refused = component("201", &[material()], Some(presence("201", ["absent"; 3])));
        let error = refusal(&[valid, refused]);
        assert_eq!(error, "Serialized source property absence is not qualified");
    }
}
