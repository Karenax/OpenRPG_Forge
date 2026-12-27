//! Validate metadata for retained pipeline LODs; this never exposes an LOD model API.
use super::{Library, MAX_ID, StoredAsset};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
};

const MAX_DEPENDENCY: u64 = 512 * 1024 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    schema: String,
    pipeline: String,
    source: Source,
    lods: Vec<Lod>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    prefab_guid: String,
    prefab_sha256: String,
    fbx_guid: String,
    fbx_sha256: String,
    material_guid: String,
    material_sha256: String,
    shader_guid: String,
    archive_sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lod {
    level: u32,
    owner_id: String,
    retired_alias_id: String,
    mesh_fileid: i64,
    path: String,
    sha256: String,
    screen_relative_height: f64,
    placeable: bool,
}
fn lower_hex(v: &str, len: usize) -> bool {
    v.len() == len
        && v.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn id(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 200
        && v.len() <= MAX_ID
        && !v.contains("..")
        && v.bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && v.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}
fn pipeline_segment(path: &str, hdrp: bool) -> bool {
    path.replace('\\', "/").split('/').any(|part| {
        let part = part.to_ascii_lowercase();
        if hdrp {
            part == "hdrp"
                || part
                    .strip_prefix("hdrp")
                    .is_some_and(|tail| tail.trim_start().eq("(default)"))
        } else {
            part == "urp"
        }
    })
}
fn value_eq(v: &Value, key: &str, expected: &str) -> bool {
    v.get(key).and_then(Value::as_str) == Some(expected)
}

#[expect(
    clippy::too_many_lines,
    reason = "Validate linked owner, source and LOD pins together before exposing the snapshot"
)]
pub(super) fn validate(
    library: &Library,
    assets: &[StoredAsset],
    by_id: &HashMap<String, usize>,
) -> Result<(), String> {
    for asset in assets {
        let Some(raw) = asset.details.get("pipeline_lod_binding") else {
            continue;
        };
        if asset.catalog_asset.get("pipeline_lod_binding") != Some(raw) {
            return Err("pipeline LOD: catalogue et fiche incohérents".into());
        }
        let b: Binding =
            serde_json::from_value(raw.clone()).map_err(|_| "pipeline LOD: schéma invalide")?;
        let s = &b.source;
        if b.schema != "openrpg.pipeline-lod-binding.v1"
            || b.pipeline != "HDRP"
            || !(2..=8).contains(&b.lods.len())
            || ![
                &s.prefab_guid,
                &s.fbx_guid,
                &s.material_guid,
                &s.shader_guid,
            ]
            .iter()
            .all(|x| lower_hex(x, 32))
            || ![
                &s.prefab_sha256,
                &s.fbx_sha256,
                &s.material_sha256,
                &s.archive_sha256,
            ]
            .iter()
            .all(|x| lower_hex(x, 64))
        {
            return Err("pipeline LOD: source ou schéma invalide".into());
        }
        if asset.details["readiness"]["runtime_qualified"].as_bool() != Some(false) {
            return Err("pipeline LOD: qualification runtime invalide".into());
        }
        if asset.card.availability != "converted_model" {
            return Err("pipeline LOD: modèle principal absent".into());
        }
        let mut owners = BTreeSet::new();
        let mut aliases = BTreeSet::new();
        let mut paths = BTreeSet::<PathBuf>::new();
        let mut previous = None;
        for (i, l) in b.lods.iter().enumerate() {
            if l.level as usize != i
                || !id(&l.owner_id)
                || !id(&l.retired_alias_id)
                || l.owner_id == l.retired_alias_id
                || l.owner_id == asset.card.id
                || l.retired_alias_id == asset.card.id
                || !owners.insert(l.owner_id.clone())
                || !aliases.insert(l.retired_alias_id.clone())
                || l.mesh_fileid <= 0
                || l.placeable != (i == 0)
                || !l.screen_relative_height.is_finite()
                || !(0.0..=1.0).contains(&l.screen_relative_height)
                || previous.is_some_and(|p| l.screen_relative_height >= p)
                || !lower_hex(&l.sha256, 64)
            {
                return Err("pipeline LOD: niveau, identité ou seuil invalide".into());
            }
            previous = Some(l.screen_relative_height);
            let owner = by_id
                .get(&l.owner_id)
                .and_then(|n| assets.get(*n))
                .ok_or("pipeline LOD: propriétaire absent")?;
            if owner.license != asset.license
                || !owner
                    .details
                    .get("source_prefab")
                    .and_then(Value::as_str)
                    .is_some_and(|v| pipeline_segment(v, false))
            {
                return Err("pipeline LOD: propriétaire incohérent".into());
            }
            let matching: Vec<_> = owner
                .details
                .get("consolidated_sources")
                .and_then(Value::as_array)
                .ok_or("pipeline LOD: alias absent")?
                .iter()
                .filter(|v| value_eq(v, "retired_id", &l.retired_alias_id))
                .collect();
            if matching.len() != 1
                || matching[0].get("source_variation")
                    != Some(&serde_json::json!({"kind":"converted_counterpart"}))
            {
                return Err("pipeline LOD: alias incohérent".into());
            }
            let original = &matching[0]["original_detail"];
            let comps = original
                .get("source_components")
                .and_then(Value::as_array)
                .ok_or("pipeline LOD: composants absents")?;
            let mats = original
                .get("source_materials")
                .and_then(Value::as_array)
                .ok_or("pipeline LOD: matériaux absents")?;
            if !value_eq(original, "source_guid", &s.prefab_guid)
                || !value_eq(original, "source_sha256", &s.prefab_sha256)
                || !value_eq(original, "source_archive_sha256", &s.archive_sha256)
                || !original
                    .get("source_asset_path")
                    .and_then(Value::as_str)
                    .is_some_and(|v| pipeline_segment(v, true))
                || comps.len() != 1
                || mats.len() != 1
            {
                return Err("pipeline LOD: provenance incohérente".into());
            }
            let c = &comps[0];
            let m = &mats[0];
            let lod = &c["lod"];
            if !value_eq(c, "mesh_guid", &s.fbx_guid)
                || !value_eq(c, "mesh_sha256", &s.fbx_sha256)
                || c.get("mesh_fileid").and_then(Value::as_i64) != Some(l.mesh_fileid)
                || lod.get("level").and_then(Value::as_u64) != Some(i as u64)
                || lod.get("screenRelativeHeight").and_then(Value::as_f64)
                    != Some(l.screen_relative_height)
                || !value_eq(m, "guid", &s.material_guid)
                || !value_eq(m, "sha256", &s.material_sha256)
                || !value_eq(m, "shader_guid", &s.shader_guid)
            {
                return Err("pipeline LOD: dépendances source incohérentes".into());
            }
            if l.path.is_empty()
                || l.path.len() > 1024
                || l.path.contains(['\\', ':'])
                || l.path
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
            {
                return Err("pipeline LOD: chemin invalide".into());
            }
            let path = library.safe_relative(&l.path)?;
            if !paths.insert(path.clone()) {
                return Err("pipeline LOD: fichier dupliqué".into());
            }
            let digest =
                forge_delivery::vault_storage::file_hash(&library.root, &path, MAX_DEPENDENCY)
                    .map_err(|error| {
                        format!("pipeline LOD: fichier ou empreinte invalide: {error}")
                    })?;
            if digest != l.sha256 {
                return Err("pipeline LOD: fichier ou empreinte invalide".into());
            }
            if i == 0
                && (path
                    != library.safe_absolute(
                        asset
                            .model_path
                            .as_deref()
                            .ok_or("pipeline LOD: chemin principal absent")?,
                    )?
                    || asset.details.get("model_sha256").and_then(Value::as_str)
                        != Some(l.sha256.as_str()))
            {
                return Err("pipeline LOD: LOD0 différent du modèle principal".into());
            }
        }
        if !owners.is_disjoint(&aliases) {
            return Err("pipeline LOD: identités croisées".into());
        }
    }
    Ok(())
}
