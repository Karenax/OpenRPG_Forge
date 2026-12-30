//! Admission de la scène glTF ordinaire rendue par Bevy 0.19.
//! Ce contrôle ne préjuge pas des matériaux source graph, ni de la qualité artistique.
use serde_json::Value;
use std::collections::BTreeSet;

/// Analyse le GLB auto-contenu avant sa projection dans le lecteur ordinaire.
pub fn validate_bevy_ordinary_glb(bytes: &[u8]) -> Result<(), String> {
    let header: &[u8; 20] = bytes
        .get(..20)
        .ok_or("GLB tronqué")?
        .try_into()
        .map_err(|_| "GLB tronqué")?;
    let length = crate::governed_glb_json_length(
        header,
        u64::try_from(bytes.len()).map_err(|_| "GLB trop long")?,
    )
    .map_err(|e| e.to_string())?;
    let json = bytes.get(20..20 + length).ok_or("JSON GLB tronqué")?;
    let doc = crate::glb_preflight::parse_governed_glb_json(json).map_err(|e| e.to_string())?;
    validate_bevy_scene0_texture_roles(&doc)
}

fn index(
    info: &Value,
    textures: &[Value],
    images: &[Value],
    views: &[Value],
) -> Result<usize, String> {
    let i = usize::try_from(
        info.get("index")
            .and_then(Value::as_u64)
            .ok_or("indice de texture absent")?,
    )
    .map_err(|_| "indice de texture invalide")?;
    let texture = textures.get(i).ok_or("texture référencée absente")?;
    let Some(source) = texture.get("source") else {
        // An extension may supply the source; leave its own validation to the loader.
        if texture
            .get("extensions")
            .and_then(Value::as_object)
            .is_some_and(|x| !x.is_empty())
        {
            return Ok(i);
        }
        return Err("image de texture absente".into());
    };
    let source =
        usize::try_from(source.as_u64().ok_or("image invalide")?).map_err(|_| "image invalide")?;
    let image = images.get(source).ok_or("image de texture absente")?;
    let view = image
        .get("bufferView")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok());
    if view.is_none_or(|v| v >= views.len())
        || image.get("mimeType").and_then(Value::as_str).is_none()
        || image.get("uri").is_some()
    {
        return Err("image de texture non intégrée ou invalide".into());
    }
    Ok(i)
}
/// Vérifie les références employées et refuse la même texture comme couleur et donnée.
/// Les couleurs des matériaux utilisés par Scene0 sont comparées aux données de tous
/// les matériaux : le chargeur Bevy calcule ses formats sur l'ensemble du document.
pub fn validate_bevy_scene0_texture_roles(document: &Value) -> Result<(), String> {
    let used = scene_materials(document)?;
    let materials = document
        .get("materials")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let textures = document
        .get("textures")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let images = document
        .get("images")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let views = document
        .get("bufferViews")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut linear = BTreeSet::new();
    for m in materials {
        for info in [
            m.get("normalTexture"),
            m.get("occlusionTexture"),
            m.pointer("/pbrMetallicRoughness/metallicRoughnessTexture"),
            m.pointer("/extensions/KHR_materials_anisotropy/anisotropyTexture"),
        ]
        .into_iter()
        .flatten()
        .filter(|v| !v.is_null())
        {
            linear.insert(index(info, textures, images, views)?);
        }
    }
    for material in used {
        let m = materials.get(material).ok_or("matériau absent")?;
        for info in [
            m.pointer("/pbrMetallicRoughness/baseColorTexture"),
            m.get("emissiveTexture"),
        ]
        .into_iter()
        .flatten()
        .filter(|v| !v.is_null())
        {
            let i = index(info, textures, images, views)?;
            if linear.contains(&i) {
                return Err(format!(
                    "La texture {i} sert à la fois de couleur et de donnée linéaire. Séparez ces deux usages avant l’import."
                ));
            }
        }
    }
    Ok(())
}

fn scene_materials(document: &Value) -> Result<BTreeSet<usize>, String> {
    let Some(scene) = document
        .get("scenes")
        .and_then(Value::as_array)
        .and_then(|v| v.first())
    else {
        return Ok(BTreeSet::new());
    };
    let nodes = document
        .get("nodes")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let meshes = document
        .get("meshes")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut todo = scene
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut visited = BTreeSet::new();
    let mut used = BTreeSet::new();
    while let Some(node) = todo.pop() {
        let i =
            usize::try_from(node.as_u64().ok_or("nœud invalide")?).map_err(|_| "nœud invalide")?;
        if !visited.insert(i) {
            continue;
        }
        let n = nodes.get(i).ok_or("nœud absent")?;
        if let Some(children) = n.get("children") {
            todo.extend(
                children
                    .as_array()
                    .ok_or("enfants invalides")?
                    .iter()
                    .cloned(),
            );
        }
        if let Some(mesh) = n.get("mesh") {
            let j = usize::try_from(mesh.as_u64().ok_or("maillage invalide")?)
                .map_err(|_| "maillage invalide")?;
            let p = meshes
                .get(j)
                .and_then(|m| m.get("primitives"))
                .and_then(Value::as_array)
                .ok_or("primitives absentes")?;
            for primitive in p {
                if let Some(mat) = primitive.get("material") {
                    used.insert(
                        usize::try_from(mat.as_u64().ok_or("matériau invalide")?)
                            .map_err(|_| "matériau invalide")?,
                    );
                }
            }
        }
    }
    Ok(used)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture() -> Value {
        json!({"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"material":0}]}],"materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}},"normalTexture":{"index":1}}],"textures":[{"source":0},{"source":1}],"images":[{"bufferView":0,"mimeType":"image/png"},{"bufferView":1,"mimeType":"image/png"}],"bufferViews":[{},{}]})
    }
    #[test]
    fn separate_roles_and_untextured_are_preserved() {
        let mut d = fixture();
        assert!(validate_bevy_scene0_texture_roles(&d).is_ok());
        d["textures"][1]["source"] = json!(0);
        assert!(validate_bevy_scene0_texture_roles(&d).is_ok());
        d["materials"][0]["emissiveTexture"] = Value::Null;
        assert!(validate_bevy_scene0_texture_roles(&d).is_ok());
        d["materials"][0] = json!({});
        assert!(validate_bevy_scene0_texture_roles(&d).is_ok());
    }
    #[test]
    fn mixed_role_is_refused_even_when_linear_material_is_unused() {
        let mut d = fixture();
        d["materials"][0]
            .as_object_mut()
            .unwrap()
            .remove("normalTexture");
        d["materials"]
            .as_array_mut()
            .unwrap()
            .push(json!({"normalTexture":{"index":0}}));
        assert!(validate_bevy_scene0_texture_roles(&d).is_err());
    }
    #[test]
    fn unreachable_color_does_not_cause_a_false_positive() {
        let mut d = fixture();
        d["nodes"][0] = json!({});
        d["materials"][0]["normalTexture"]["index"] = json!(0);
        assert!(validate_bevy_scene0_texture_roles(&d).is_ok());
    }
    #[test]
    fn referenced_missing_image_or_external_is_refused() {
        let mut d = fixture();
        d["textures"][0]["source"] = json!(4);
        assert!(validate_bevy_scene0_texture_roles(&d).is_err());
        d = fixture();
        d["images"][0] = json!({"uri":"absente.png"});
        assert!(validate_bevy_scene0_texture_roles(&d).is_err());
    }
    #[test]
    fn scene_without_meshes_is_unchanged() {
        assert!(validate_bevy_scene0_texture_roles(&json!({"scenes":[{}]})).is_ok());
    }
}
