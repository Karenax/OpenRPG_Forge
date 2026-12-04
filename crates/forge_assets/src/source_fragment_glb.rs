//! Shared, byte-only admission for the source-fragment GLB extension.
//! The adapted bytes are temporary; the caller retains the original pinned GLB.
//! Full glTF, geometry, image and GPU validation remain separate requirements.
use crate::source_fragment::{
    SOURCE_FRAGMENT_EXTENSION, SourceFragmentContract, SourcePngBufferView,
};
use crate::source_graph_glb::{SourceGraphGlbReadBudget, read_glb_document};
use serde_json::Value;
use std::{borrow::Cow, collections::BTreeSet};

pub struct PreparedSourceFragmentGlb<'a> {
    pub bytes: Cow<'a, [u8]>,
    /// Pinned extension images, deduplicated by buffer-view index. The caller
    /// must decode them under its own media budget before claiming validation.
    pub source_pngs: Vec<&'a [u8]>,
}

/// Detect a closed source-fragment declaration before selecting a renderer.
/// A partial declaration is an error rather than permission to fall back to
/// ordinary glTF loading.
pub fn source_fragment_declared_in_glb(
    raw: &[u8],
    budget: SourceGraphGlbReadBudget,
) -> Result<bool, String> {
    let (document, _) = read_glb_document(raw, budget)?;
    source_fragment_declared(&document)
}

/// A source-fragment material does not carry a renderer-level LOD selection.
/// Admit only documents whose named geometry is LOD0 (or has no LOD marker),
/// otherwise the Studio preview could draw several authoring variants at once.
pub fn source_fragment_has_only_lod0_in_glb(
    raw: &[u8],
    budget: SourceGraphGlbReadBudget,
) -> Result<bool, String> {
    let (document, _) = read_glb_document(raw, budget)?;
    source_fragment_has_only_lod0(&document)
}

fn source_fragment_has_only_lod0(document: &Value) -> Result<bool, String> {
    if uses_unsupported_lod_extension(document) {
        return Err("source fragment LOD metadata is not supported by this loader".into());
    }

    // The Studio and placement loaders request Scene(0). Only resources
    // reachable from that scene can be drawn; an unused mesh is not a second
    // visible LOD and must not make an otherwise valid carrier fail.
    let Some(scenes) = document.get("scenes") else {
        // A document without scene metadata is already outside the normal
        // glTF path. Inspect all named resources conservatively so it cannot
        // become an accidental fallback.
        return inspect_all_named_geometry(document);
    };
    let scenes = scenes
        .as_array()
        .ok_or_else(|| "invalid glTF scenes".to_owned())?;
    let scene = scenes
        .first()
        .ok_or_else(|| "source fragment has no Scene(0)".to_owned())?;
    let roots = scene
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| "source fragment Scene(0) has no node list".to_owned())?;
    if roots.is_empty() {
        return Ok(true);
    }
    let nodes = document
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| "source fragment Scene(0) references missing nodes".to_owned())?;
    let mut pending = Vec::with_capacity(roots.len());
    for root in roots {
        pending.push((array_index(root, "Scene(0) root node")?, 0_usize));
    }
    let mut visited = BTreeSet::new();
    let mut meshes = BTreeSet::new();
    while let Some((index, depth)) = pending.pop() {
        if depth > 128 {
            return Err("source fragment Scene(0) node depth exceeds the bound".into());
        }
        if !visited.insert(index) {
            continue;
        }
        let node = nodes
            .get(index)
            .ok_or_else(|| "source fragment Scene(0) node index outside nodes".to_owned())?;
        if item_has_nonzero_lod(node, "node")? {
            return Ok(false);
        }
        if let Some(mesh) = node.get("mesh") {
            meshes.insert(array_index(mesh, "node mesh")?);
        }
        if let Some(children) = node.get("children") {
            let children = children
                .as_array()
                .ok_or_else(|| "invalid source fragment node children".to_owned())?;
            for child in children {
                pending.push((array_index(child, "node child")?, depth + 1));
            }
        }
    }
    let mesh_values = document
        .get("meshes")
        .and_then(Value::as_array)
        .ok_or_else(|| "source fragment Scene(0) references missing meshes".to_owned())?;
    for index in meshes {
        let mesh = mesh_values
            .get(index)
            .ok_or_else(|| "source fragment mesh index outside meshes".to_owned())?;
        if item_has_nonzero_lod(mesh, "mesh")? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn inspect_all_named_geometry(document: &Value) -> Result<bool, String> {
    for collection in ["nodes", "meshes"] {
        let Some(items) = document.get(collection) else {
            continue;
        };
        let items = items
            .as_array()
            .ok_or_else(|| format!("invalid {collection}"))?;
        for item in items {
            if item_has_nonzero_lod(item, collection)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn item_has_nonzero_lod(item: &Value, kind: &str) -> Result<bool, String> {
    let Some(name) = item.get("name") else {
        return Ok(false);
    };
    let name = name
        .as_str()
        .ok_or_else(|| format!("invalid source fragment {kind} name"))?;
    Ok(contains_nonzero_lod_marker(name))
}

fn array_index(value: &Value, kind: &str) -> Result<usize, String> {
    value
        .as_u64()
        .and_then(|index| usize::try_from(index).ok())
        .ok_or_else(|| format!("invalid source fragment {kind} index"))
}

fn uses_unsupported_lod_extension(document: &Value) -> bool {
    fn scan(value: &Value) -> bool {
        match value {
            Value::Object(object) => object
                .iter()
                .any(|(key, value)| matches!(key.as_str(), "MSFT_lod" | "KHR_lod") || scan(value)),
            Value::Array(values) => values.iter().any(scan),
            _ => false,
        }
    }
    scan(document)
}

fn contains_nonzero_lod_marker(name: &str) -> bool {
    for (marker, _) in name.match_indices("_LOD") {
        let suffix = &name[marker + "_LOD".len()..];
        let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        if suffix[digits..]
            .chars()
            .next()
            .is_some_and(|character| character != '_' && character != '.')
        {
            continue;
        }
        match suffix[..digits].parse::<u32>() {
            Ok(0) => {}
            Ok(_) | Err(_) => return true,
        }
    }
    false
}

fn declared(document: &Value, field: &str) -> Result<bool, String> {
    let Some(value) = document.get(field) else {
        return Ok(false);
    };
    let list = value.as_array().ok_or_else(|| format!("invalid {field}"))?;
    let mut names = BTreeSet::new();
    for value in list {
        let name = value
            .as_str()
            .ok_or_else(|| format!("invalid {field} entry"))?;
        if !names.insert(name) {
            return Err(format!("duplicate {field} entry"));
        }
    }
    Ok(names.contains(SOURCE_FRAGMENT_EXTENSION))
}

/// Return whether the document contains the complete source-fragment carrier
/// declaration. The full contract and pinned images are validated separately
/// by [`prepare`].
pub fn source_fragment_declared(document: &Value) -> Result<bool, String> {
    let used = declared(document, "extensionsUsed")?;
    let required = declared(document, "extensionsRequired")?;
    let payload = document
        .get("materials")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|material| {
                material
                    .get("extensions")
                    .and_then(|extensions| extensions.get(SOURCE_FRAGMENT_EXTENSION))
                    .is_some()
            })
        });
    if !used && !required && !payload {
        return Ok(false);
    }
    if !used || !required || !payload {
        return Err("source fragment must be used, required, and attached to a material".into());
    }
    Ok(true)
}

/// Admit the closed source-fragment declaration and expose temporary glTF bytes.
/// Ordinary GLBs borrow the original buffer; partial source graphs are refused.
#[expect(
    clippy::too_many_lines,
    reason = "Source contract admission and temporary adaptation form one transaction"
)]
pub fn prepare(raw: &[u8]) -> Result<PreparedSourceFragmentGlb<'_>, String> {
    let header: [u8; 20] = raw
        .get(..20)
        .ok_or("truncated GLB")?
        .try_into()
        .map_err(|_| "GLB header")?;
    let json_length = crate::governed_glb_json_length(
        &header,
        u64::try_from(raw.len()).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let end = 20 + json_length;
    let json = raw.get(20..end).ok_or("GLB JSON bounds")?;
    let mut document: serde_json::Value =
        serde_json::from_slice(json).map_err(|e| e.to_string())?;
    if crate::source_graph_glb::source_graph_declared(&document)? {
        return Err(
            "source graph requires its own scene renderer; ordinary glTF loading is refused".into(),
        );
    }
    if crate::source_decal_glb::source_decal_declared(&document)? {
        return Err(
            "source decal requires its own scene renderer; ordinary glTF loading is refused".into(),
        );
    }
    let required = document
        .get("extensionsRequired")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|values| {
            values
                .iter()
                .any(|value| value.as_str() == Some(SOURCE_FRAGMENT_EXTENSION))
        });
    if required
        && !document
            .get("extensionsUsed")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|used| {
                used.iter()
                    .any(|name| name.as_str() == Some(SOURCE_FRAGMENT_EXTENSION))
            })
    {
        return Err("required source fragment extension missing from extensionsUsed".into());
    }
    if required {
        crate::validate_governed_glb_json(json).map_err(|e| e.to_string())?;
    }
    let materials = document
        .get("materials")
        .and_then(serde_json::Value::as_array);
    if required && materials.is_none_or(Vec::is_empty) {
        return Err("empty required source materials".into());
    }
    let mut seen = BTreeSet::new();
    let mut source_pngs = Vec::new();
    for material in materials.into_iter().flatten() {
        let value = material
            .get("extensions")
            .and_then(|extensions| extensions.get(SOURCE_FRAGMENT_EXTENSION));
        let Some(value) = value else {
            if required {
                return Err("required source fragment missing on material".into());
            }
            continue;
        };
        let contract: SourceFragmentContract =
            serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        contract.validate().map_err(str::to_owned)?;
        let mut images = Vec::new();
        images.extend(contract.normal_png.as_ref());
        images.extend(contract.base_png.as_ref().map(|base| &base.image));
        if let Some(program) = &contract.world_blend {
            images.extend([
                &program.blend_mask,
                &program.noise_texture,
                &program.noise_mask,
            ]);
        }
        if !images.is_empty() {
            let chunk_header = raw
                .get(end..end + 8)
                .ok_or("source image BIN header missing")?;
            if &chunk_header[4..8] != b"BIN\0" {
                return Err("source image requires GLB BIN chunk".into());
            }
            let length = usize::try_from(u32::from_le_bytes(
                chunk_header[..4].try_into().map_err(|_| "BIN length")?,
            ))
            .map_err(|e| e.to_string())?;
            let bin_end = (end + 8)
                .checked_add(length)
                .ok_or("source image BIN overflow")?;
            let bin = raw.get(end + 8..bin_end).ok_or("source image BIN bounds")?;
            let views = document
                .get("bufferViews")
                .and_then(serde_json::Value::as_array)
                .ok_or("source image bufferViews missing")?;
            for image in images {
                let bytes = source_png_view_bytes(bin, views, image)?;
                if seen.insert(image.buffer_view) {
                    source_pngs.push(bytes);
                }
            }
        }
    }
    if !required {
        return Ok(PreparedSourceFragmentGlb {
            bytes: Cow::Borrowed(raw),
            source_pngs,
        });
    }
    let required = document
        .get_mut("extensionsRequired")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or("required list")?;
    required.retain(|value| value.as_str() != Some(SOURCE_FRAGMENT_EXTENSION));
    document["extensions"][SOURCE_FRAGMENT_EXTENSION] =
        serde_json::json!({"schema_version":1,"required":true});
    let mut new_json = serde_json::to_vec(&document).map_err(|e| e.to_string())?;
    new_json.resize(new_json.len().next_multiple_of(4), b' ');
    let mut output = Vec::with_capacity(raw.len() + new_json.len());
    output.extend_from_slice(&raw[..12]);
    output.extend_from_slice(
        &u32::try_from(new_json.len())
            .map_err(|e| e.to_string())?
            .to_le_bytes(),
    );
    output.extend_from_slice(b"JSON");
    output.extend_from_slice(&new_json);
    output.extend_from_slice(raw.get(end..).ok_or("GLB tail")?);
    let length = u32::try_from(output.len()).map_err(|e| e.to_string())?;
    output[8..12].copy_from_slice(&length.to_le_bytes());
    Ok(PreparedSourceFragmentGlb {
        bytes: Cow::Owned(output),
        source_pngs,
    })
}

/// Verify the exact source image before any decoder or renderer sees it.
fn source_png_view_bytes<'a>(
    bin: &'a [u8],
    views: &[serde_json::Value],
    image: &SourcePngBufferView,
) -> Result<&'a [u8], String> {
    let view = views
        .get(usize::try_from(image.buffer_view).map_err(|e| e.to_string())?)
        .ok_or("source PNG bufferView missing")?;
    if view.get("buffer").and_then(serde_json::Value::as_u64) != Some(0) {
        return Err("source PNG requires buffer zero".into());
    }
    let offset = match view.get("byteOffset") {
        None => 0,
        Some(value) => value.as_u64().ok_or("source PNG offset must be unsigned")?,
    };
    let length = view
        .get("byteLength")
        .and_then(serde_json::Value::as_u64)
        .ok_or("source PNG length missing")?;
    if length == 0 || length > 64 * 1024 * 1024 {
        return Err("source PNG length outside image allocation limit".into());
    }
    let offset = usize::try_from(offset).map_err(|e| e.to_string())?;
    let length = usize::try_from(length).map_err(|e| e.to_string())?;
    let end = offset
        .checked_add(length)
        .ok_or("source PNG view overflow")?;
    let bytes = bin.get(offset..end).ok_or("source PNG view outside BIN")?;
    if forge_core::bytes_sha256(bytes).to_string() != image.sha256 {
        return Err("source PNG SHA mismatch".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glb(document: &serde_json::Value) -> Vec<u8> {
        let mut json = serde_json::to_vec(&document).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let total = 12 + 8 + json.len();
        let mut raw = Vec::with_capacity(total);
        raw.extend_from_slice(b"glTF");
        raw.extend_from_slice(&2_u32.to_le_bytes());
        raw.extend_from_slice(&u32::try_from(total).unwrap().to_le_bytes());
        raw.extend_from_slice(&u32::try_from(json.len()).unwrap().to_le_bytes());
        raw.extend_from_slice(b"JSON");
        raw.extend_from_slice(&json);
        raw
    }

    #[test]
    fn source_fragment_glb_detector_reads_the_bounded_document() {
        let valid = serde_json::json!({
            "extensionsUsed": [SOURCE_FRAGMENT_EXTENSION],
            "extensionsRequired": [SOURCE_FRAGMENT_EXTENSION],
            "materials": [{"extensions": {SOURCE_FRAGMENT_EXTENSION: {}}}]
        });
        assert!(
            source_fragment_declared_in_glb(&glb(&valid), SourceGraphGlbReadBudget::Standard)
                .unwrap()
        );

        let ordinary_document = serde_json::json!({"materials": [{}]});
        let ordinary = glb(&ordinary_document);
        assert!(
            !source_fragment_declared_in_glb(&ordinary, SourceGraphGlbReadBudget::Standard)
                .unwrap()
        );
    }

    #[test]
    fn source_fragment_declaration_is_closed_before_renderer_selection() {
        let ordinary = serde_json::json!({});
        assert!(!source_fragment_declared(&ordinary).unwrap());

        let valid = serde_json::json!({
            "extensionsUsed": [SOURCE_FRAGMENT_EXTENSION],
            "extensionsRequired": [SOURCE_FRAGMENT_EXTENSION],
            "materials": [{"extensions": {SOURCE_FRAGMENT_EXTENSION: {}}}]
        });
        assert!(source_fragment_declared(&valid).unwrap());

        for partial in [
            serde_json::json!({"extensionsUsed": [SOURCE_FRAGMENT_EXTENSION]}),
            serde_json::json!({"extensionsRequired": [SOURCE_FRAGMENT_EXTENSION]}),
            serde_json::json!({
                "extensionsUsed": [SOURCE_FRAGMENT_EXTENSION],
                "extensionsRequired": [SOURCE_FRAGMENT_EXTENSION]
            }),
            serde_json::json!({
                "extensionsUsed": [SOURCE_FRAGMENT_EXTENSION],
                "extensionsRequired": [SOURCE_FRAGMENT_EXTENSION],
                "materials": [{}]
            }),
        ] {
            assert!(source_fragment_declared(&partial).is_err());
        }
    }

    #[test]
    fn source_fragment_rejects_nonzero_lod_names_before_renderer_selection() {
        let lod0 = serde_json::json!({
            "nodes": [{"name": "sm_Anvil_01a_LOD0"}],
            "meshes": [{"name": "sm_Anvil_01a_LOD0"}]
        });
        assert!(source_fragment_has_only_lod0(&lod0).unwrap());

        for multi_lod in [
            serde_json::json!({"nodes": [{"name": "sm_Anvil_01a_LOD1"}]}),
            serde_json::json!({
                "meshes": [
                    {"name": "sm_Anvil_01a_LOD0"},
                    {"name": "sm_Anvil_01a_LOD2"}
                ]
            }),
        ] {
            assert!(!source_fragment_has_only_lod0(&multi_lod).unwrap());
        }
    }

    #[test]
    fn source_fragment_lod_marker_requires_a_name_boundary() {
        let ordinary_suffix = serde_json::json!({
            "nodes": [{"name": "sm_Anvil_01a_LOD0Variant"}]
        });
        assert!(source_fragment_has_only_lod0(&ordinary_suffix).unwrap());

        let padded_nonzero = serde_json::json!({
            "nodes": [{"name": "sm_Anvil_01a_LOD01"}]
        });
        assert!(!source_fragment_has_only_lod0(&padded_nonzero).unwrap());
    }

    #[test]
    fn source_fragment_ignores_unreferenced_lod_resources() {
        let mut document = serde_json::json!({
            "scenes": [{"nodes": [0]}],
            "nodes": [
                {"name": "sm_Anvil_01a_LOD0", "mesh": 0},
                {"name": "sm_Anvil_01a_LOD1", "mesh": 1}
            ],
            "meshes": [
                {"name": "sm_Anvil_01a_LOD0"},
                {"name": "sm_Anvil_01a_LOD1"}
            ]
        });
        assert!(source_fragment_has_only_lod0(&document).unwrap());

        document["nodes"][0]["children"] = serde_json::json!([1]);
        assert!(!source_fragment_has_only_lod0(&document).unwrap());
    }

    #[test]
    fn source_fragment_rejects_unhandled_lod_metadata() {
        let document = serde_json::json!({
            "scenes": [{"nodes": [0]}],
            "nodes": [{
                "name": "sm_Anvil_01a_LOD0",
                "mesh": 0,
                "extensions": {"MSFT_lod": {"ids": [1]}}
            }],
            "meshes": [{"name": "sm_Anvil_01a_LOD0"}]
        });
        assert!(source_fragment_has_only_lod0(&document).is_err());
    }

    #[test]
    fn source_png_views_require_exact_pinned_bounded_bin_bytes() {
        let bin = [0x81, 0x20, 0xff, 0x42];
        let image = SourcePngBufferView {
            buffer_view: 0,
            sha256: forge_core::bytes_sha256(&bin).to_string(),
        };
        let valid = serde_json::json!({"buffer":0,"byteLength":4});
        assert_eq!(
            source_png_view_bytes(&bin, std::slice::from_ref(&valid), &image).unwrap(),
            bin
        );
        for invalid in [
            serde_json::json!({"buffer":1,"byteLength":4}),
            serde_json::json!({"buffer":0,"byteOffset":-1,"byteLength":4}),
            serde_json::json!({"buffer":0,"byteOffset":1,"byteLength":4}),
            serde_json::json!({"buffer":0,"byteLength":0}),
            serde_json::json!({"buffer":0,"byteLength":67_108_865}),
            serde_json::json!({"buffer":0,"byteOffset":18_446_744_073_709_551_615_u64,"byteLength":4}),
            serde_json::json!({"buffer":0}),
        ] {
            assert!(source_png_view_bytes(&bin, &[invalid], &image).is_err());
        }
        let mut wrong = image.clone();
        wrong.sha256 = "a".repeat(64);
        assert!(source_png_view_bytes(&bin, std::slice::from_ref(&valid), &wrong).is_err());
        wrong.buffer_view = 1;
        assert!(source_png_view_bytes(&bin, &[valid], &wrong).is_err());
    }
}
