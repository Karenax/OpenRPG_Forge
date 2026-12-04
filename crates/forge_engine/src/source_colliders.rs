//! Source-declared local collision geometry. Preparing a shape does not admit
//! simulation materials, layer filtering, contact policy or scene activation.
use bevy::prelude::{Mat3, Mat4, Quat, Vec3, Vec4};
use bevy_rapier3d::geometry::RayIntersection;
use bevy_rapier3d::prelude::Collider;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Transient adapter data; the complete original observation remains available.
pub struct PreparedBox {
    pub node: usize,
    pub guid: String,
    pub file_id: String,
    pub center: Vec3,
    pub rotation: Quat,
    pub half_extents: Vec3,
    pub enabled: bool,
    pub is_trigger: bool,
    pub collider: Collider,
    pub original: Value,
}

impl PreparedBox {
    /// Direct shape query in the parent's local target frame, without scene filtering.
    ///
    /// # Errors
    /// Refuses non-finite coordinates.
    pub fn closest_point(&self, point: Vec3) -> Result<Vec3, String> {
        if !point.is_finite() {
            return Err("Source box query is not finite".into());
        }
        Ok(if self.enabled {
            self.collider
                .project_point(self.center, self.rotation, point, true)
                .point
        } else {
            point
        })
    }

    /// Direct source box ray query; direction is normalized and distance is in metres.
    ///
    /// # Errors
    /// Refuses a non-finite, zero-length ray or negative distance.
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Result<Option<RayIntersection>, String> {
        if !origin.is_finite()
            || !direction.is_finite()
            || direction.as_dvec3().length_squared() <= 0.
            || !max_distance.is_finite()
            || max_distance < 0.
        {
            return Err("Invalid source box ray".into());
        }
        Ok(if self.enabled {
            self.collider.cast_ray_and_get_normal(
                self.center,
                self.rotation,
                origin,
                // Float32 finite components can overflow or underflow when
                // squared in Float32. Float64 covers their complete range.
                direction.as_dvec3().normalize().as_vec3(),
                max_distance,
                true,
            )
        } else {
            None
        })
    }
}

pub(crate) fn identity(value: &Value) -> Result<(String, String), String> {
    let guid = value["guid"]
        .as_str()
        .ok_or("Collider source GUID absent")?;
    let file = value["file_id"]
        .as_str()
        .ok_or("Collider source file ID absent")?;
    if guid.len() != 32
        || !guid.bytes().all(|v| v.is_ascii_hexdigit())
        || file.parse::<i64>().is_err()
    {
        return Err("Invalid source collider identity".into());
    }
    Ok((guid.into(), file.into()))
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::float_cmp,
    reason = "Source decimals are stored as Unity float32; non-finite values are refused."
)]
fn vector(value: &Value) -> Result<Vec3, String> {
    if value["property_type"] != "Vector3" {
        return Err("Source collider vector type differs".into());
    }
    let entries = value["vector"]
        .as_array()
        .ok_or("Source collider vector absent")?;
    if entries.len() != 3 {
        return Err("Source collider vector width differs".into());
    }
    let mut result = [0.; 3];
    for (out, entry) in result.iter_mut().zip(entries) {
        let source = entry
            .as_f64()
            .ok_or("Source collider coordinate is not numeric")?;
        *out = source as f32;
        if !out.is_finite() {
            return Err("Collider coordinate is not a finite float32".into());
        }
    }
    Ok(Vec3::from_array(result))
}

pub(crate) fn boolean(value: &Value) -> Result<bool, String> {
    if value["property_type"] != "Boolean" {
        return Err("Source collider bool type differs".into());
    }
    value["boolean"]
        .as_bool()
        .ok_or_else(|| "Source collider bool absent".into())
}

/// Prepare the complete batch before any allocation in a physics World.
/// Only signed unit axis mappings and measured `BoxCollider` observations are
/// admitted here; unsupported shapes or bases are explicit refusals.
///
/// # Errors
/// Refuses incomplete identities, observations, owner binding, geometry or basis.
pub fn prepare(document: &Value, target_from_source: Mat4) -> Result<Vec<PreparedBox>, String> {
    let axes = signed_axes(target_from_source)?;
    prepare_boxes(document, target_from_source, axes)
}

#[allow(
    clippy::float_cmp,
    reason = "Only exact signed unit-axis mappings are admitted; approximate frames are intentionally refused."
)]
fn signed_axes(target_from_source: Mat4) -> Result<[bevy::prelude::Vec4; 3], String> {
    let axes = [
        target_from_source.x_axis,
        target_from_source.y_axis,
        target_from_source.z_axis,
    ];
    if !target_from_source.is_finite()
        || target_from_source.w_axis != bevy::prelude::Vec4::W
        || axes.iter().any(|axis| {
            axis.w != 0.
                || axis.truncate().length_squared() != 1.
                || axis
                    .truncate()
                    .to_array()
                    .iter()
                    .any(|v| ![-1., 0., 1.].contains(v))
        })
        || axes[0].dot(axes[1]) != 0.
        || axes[0].dot(axes[2]) != 0.
        || axes[1].dot(axes[2]) != 0.
    {
        return Err("Source collider basis is not a signed unit axis mapping".into());
    }
    Ok(axes)
}

fn prepare_boxes(
    document: &Value,
    target_from_source: Mat4,
    axes: [Vec4; 3],
) -> Result<Vec<PreparedBox>, String> {
    let nodes = document["nodes"]
        .as_array()
        .ok_or("Source collider scene nodes absent")?;
    // Validate the complete source hierarchy here, but keep the prepared
    // geometry local to its owning node. The projection attaches each shape
    // below that node, so composing the node pose here would apply it twice.
    let _poses = node_poses(nodes)?;
    let basis = basis_rotation(&axes);
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for (node, value) in nodes.iter().enumerate() {
        let source = &value["extras"]["unity_source_node"];
        let Some(observations) = source["native_collider_observations"].as_array() else {
            if source["colliders"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
            {
                return Err("Authored collider lacks native observation".into());
            }
            continue;
        };
        for original in observations {
            if original["identity"]["type"] != "UnityEngine.BoxCollider" {
                return Err("Source collider shape requires its own adapter".into());
            }
            let (guid, file_id) = identity(&original["identity"])?;
            if source["gameobject"]["guid"].as_str() != Some(guid.as_str()) {
                return Err("Source collider GUID differs from its prefab owner".into());
            }
            if !seen.insert((guid.clone(), file_id.clone())) {
                return Err("Repeated source collider identity".into());
            }
            let mut properties = BTreeMap::new();
            for property in original["serialized"]
                .as_array()
                .ok_or("Collider properties absent")?
            {
                let key = property["property_path"]
                    .as_str()
                    .ok_or("Collider property path absent")?;
                if properties.insert(key, property).is_some() {
                    return Err("Repeated collider property".into());
                }
            }
            let property = |key| {
                properties
                    .get(key)
                    .copied()
                    .ok_or_else(|| format!("Source collider property absent: {key}"))
            };
            if identity(&property("m_GameObject")?["reference"])?
                != identity(&source["gameobject"])?
            {
                return Err("Source collider owner differs from its node".into());
            }
            let center = target_from_source.transform_point3(vector(property("m_Center")?)?);
            let size = vector(property("m_Size")?)?;
            if size.min_element() <= 0. {
                return Err("Source box dimensions must be positive".into());
            }
            let half = size * 0.5;
            let half_extents = axes[0].truncate().abs() * half.x
                + axes[1].truncate().abs() * half.y
                + axes[2].truncate().abs() * half.z;
            let rotation = basis;
            if !center.is_finite()
                || !half_extents.is_finite()
                || half_extents.min_element() <= 0.
                || !rotation.is_finite()
                || rotation.length_squared() <= f32::EPSILON
            {
                return Err("Source box transform or extents invalid".into());
            }
            let active = source["active_source_parent_chain"]
                .as_bool()
                .ok_or("Collider owner activation absent")?;
            result.push(PreparedBox {
                node,
                guid,
                file_id,
                center,
                rotation,
                half_extents,
                enabled: boolean(property("m_Enabled")?)? && active,
                is_trigger: boolean(property("m_IsTrigger")?)?,
                collider: Collider::cuboid(half_extents.x, half_extents.y, half_extents.z),
                original: original.clone(),
            });
        }
    }
    Ok(result)
}

/// A source box is symmetric under an axis-sign flip, so an improper signed
/// basis is reduced to the nearest proper rotation without changing the shape.
fn basis_rotation(axes: &[Vec4; 3]) -> Quat {
    let mut x = axes[0].truncate();
    let y = axes[1].truncate();
    let z = axes[2].truncate();
    if x.dot(y.cross(z)) < 0.0 {
        x = -x;
    }
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

#[derive(Clone, Copy)]
struct NodePose {
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "JSON values enter f32 geometry here, and the conversion is checked for finiteness."
)]
fn number_array<const N: usize>(value: &Value, field: &str) -> Result<[f32; N], String> {
    let entries = value[field]
        .as_array()
        .ok_or_else(|| format!("GLB node {field} absent"))?;
    if entries.len() != N {
        return Err(format!("GLB node {field} width differs"));
    }
    let mut result = [0.0; N];
    for (out, entry) in result.iter_mut().zip(entries) {
        let source = entry
            .as_f64()
            .ok_or_else(|| format!("GLB node {field} value is not numeric"))?;
        *out = source as f32;
        if !out.is_finite() {
            return Err(format!("GLB node {field} is not finite"));
        }
    }
    Ok(result)
}

fn node_local_pose(node: &Value) -> Result<NodePose, String> {
    if node.get("matrix").is_some() {
        let values = number_array::<16>(node, "matrix")?;
        let matrix = Mat4::from_cols_array(&values);
        if !matrix.is_finite() {
            return Err("GLB node matrix is not finite".into());
        }
        let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
        let rotation = rotation.normalize();
        if !translation.is_finite()
            || !scale.is_finite()
            || scale.min_element() == 0.0
            || rotation.length_squared() <= f32::EPSILON
        {
            return Err("GLB node matrix is not a finite rigid transform".into());
        }
        return Ok(NodePose {
            translation,
            rotation,
            scale,
        });
    }
    let translation = if node.get("translation").is_some() {
        Vec3::from_array(number_array::<3>(node, "translation")?)
    } else {
        Vec3::ZERO
    };
    let rotation = if node.get("rotation").is_some() {
        let [x, y, z, w] = number_array::<4>(node, "rotation")?;
        Quat::from_xyzw(x, y, z, w).normalize()
    } else {
        Quat::IDENTITY
    };
    let scale = if node.get("scale").is_some() {
        Vec3::from_array(number_array::<3>(node, "scale")?)
    } else {
        Vec3::ONE
    };
    if !translation.is_finite()
        || !scale.is_finite()
        || scale.min_element() == 0.0
        || rotation.length_squared() <= f32::EPSILON
        || !rotation.is_finite()
    {
        return Err("GLB node transform is invalid".into());
    }
    Ok(NodePose {
        translation,
        rotation,
        scale,
    })
}

fn compose_pose(parent: NodePose, local: NodePose) -> NodePose {
    NodePose {
        translation: parent.translation + parent.rotation * (parent.scale * local.translation),
        rotation: (parent.rotation * local.rotation).normalize(),
        scale: parent.scale * local.scale,
    }
}

fn resolve_pose(
    index: usize,
    nodes: &[Value],
    parents: &[Option<usize>],
    memo: &mut [Option<NodePose>],
    visiting: &mut [bool],
) -> Result<NodePose, String> {
    if let Some(pose) = memo[index] {
        return Ok(pose);
    }
    if visiting[index] {
        return Err("GLB node hierarchy contains a cycle".into());
    }
    visiting[index] = true;
    let local = node_local_pose(&nodes[index])?;
    let pose = match parents[index] {
        Some(parent) => compose_pose(resolve_pose(parent, nodes, parents, memo, visiting)?, local),
        None => local,
    };
    visiting[index] = false;
    memo[index] = Some(pose);
    Ok(pose)
}

fn node_poses(nodes: &[Value]) -> Result<Vec<NodePose>, String> {
    let mut parents = vec![None; nodes.len()];
    for (parent, node) in nodes.iter().enumerate() {
        let Some(children) = node.get("children") else {
            continue;
        };
        for child in children
            .as_array()
            .ok_or("GLB node children must be an array")?
        {
            let child = child
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .ok_or("GLB node child index invalid")?;
            if child >= nodes.len() || child == parent {
                return Err("GLB node child index outside the scene".into());
            }
            if parents[child].replace(parent).is_some() {
                return Err("GLB node has more than one parent".into());
            }
        }
    }
    let mut memo = vec![None; nodes.len()];
    let mut visiting = vec![false; nodes.len()];
    let mut poses = Vec::with_capacity(nodes.len());
    for index in 0..nodes.len() {
        poses.push(resolve_pose(
            index,
            nodes,
            &parents,
            &mut memo,
            &mut visiting,
        )?);
    }
    Ok(poses)
}

#[cfg(test)]
mod transform_tests {
    use super::*;
    use serde_json::json;

    const GUID: &str = "abc00000000008070227094333872325";

    fn document(translation: [f64; 3], rotation: [f64; 4]) -> Value {
        json!({
            "nodes": [
                {"children": [1]},
                {"translation": translation, "rotation": rotation,
                 "extras": {"unity_source_node": {
                    "gameobject": {"guid": GUID, "file_id": "100"},
                    "active_source_parent_chain": true,
                    "native_collider_observations": [{
                        "identity": {"guid": GUID, "file_id": "200", "type": "UnityEngine.BoxCollider"},
                        "serialized": [
                            {"property_path": "m_GameObject", "property_type": "ObjectReference",
                             "reference": {"guid": GUID, "file_id": "100"}},
                            {"property_path": "m_Center", "property_type": "Vector3",
                             "vector": [f64::from(-0.235_505_1_f32), f64::from(1.980_937_2_f32), f64::from(0.986_523_5_f32)]},
                            {"property_path": "m_Size", "property_type": "Vector3",
                             "vector": [f64::from(0.673_519_13_f32), f64::from(4.023_245_3_f32), f64::from(2.067_033_f32)]},
                            {"property_path": "m_Enabled", "property_type": "Boolean", "boolean": true},
                            {"property_path": "m_IsTrigger", "property_type": "Boolean", "boolean": false}
                        ]
                    }]
                 }}
                }
            ]
        })
    }

    #[test]
    #[expect(
        clippy::approx_constant,
        reason = "The quaternion uses the exact decimal stored by the authored collider fixture."
    )]
    fn prepares_geometry_in_the_owner_nodes_local_target_frame() {
        let doc = document([3.94, 0.0, -3.98], [0.0, -0.707_106_8, 0.0, 0.707_106_8]);
        let boxes = prepare(&doc, Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))).unwrap();
        assert_eq!(boxes.len(), 1);
        let center = boxes[0].center;
        assert!((center - Vec3::new(0.235_505_1, 1.980_937_2, 0.986_523_5)).length() < 1.0e-4);
        let rotation = boxes[0].rotation;
        assert!((rotation.dot(Quat::IDENTITY)).abs() > 0.9999);
        assert!(
            (boxes[0].half_extents - Vec3::new(0.336_759_57, 2.011_622_7, 1.033_516_5)).length()
                < 1.0e-4
        );
    }

    #[test]
    fn identity_node_keeps_the_previous_source_frame_behavior() {
        let doc = document([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
        let boxes = prepare(&doc, Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))).unwrap();
        assert_eq!(boxes.len(), 1);
        assert!(
            (boxes[0].center - Vec3::new(0.235_505_1, 1.980_937_2, 0.986_523_5)).length() < 1.0e-6
        );
        assert!((boxes[0].rotation.dot(Quat::IDENTITY)).abs() > 0.9999);
    }
}
