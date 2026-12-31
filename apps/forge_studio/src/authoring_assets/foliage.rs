//! Local Studio preview for the private DX12 foliage profile. Decode only the
//! recorded material bindings and original PNGs, never the bundled programs.
//! The document still references the unmodified, verified Vault GLB.
#[cfg(target_arch = "wasm32")]
use bevy::ecs as bevy_ecs;
use bevy::prelude::*;
use serde_json::{Value, json};
type Answer<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
use std::io::Read;
const EXT: &str = "OPENRPG_source_fragment_program";
const INVALID: &str = "Les textures de ce feuillage ne peuvent pas être vérifiées.";

fn index(v: &Value) -> Answer<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| INVALID.into())
}
fn array(v: &Value) -> Answer<&[Value]> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| INVALID.into())
}
fn verify(bytes: &[u8], hash: &Value) -> Answer<()> {
    if hash.as_str() != Some(&forge_core::bytes_sha256(bytes).to_string()) {
        return Err(INVALID.into());
    }
    Ok(())
}
fn payload(bundle: &Value, views: &[Value], bin: &[u8], ptr: &Value) -> Answer<Vec<u8>> {
    let p = &bundle["payloads"][index(&ptr["blob"])?];
    let v = views.get(index(&p["bufferView"])?).ok_or(INVALID)?;
    let start = index(&v["byteOffset"])?;
    let size = index(&v["byteLength"])?;
    let len = index(&p["decoded_bytes"])?;
    if v["buffer"] != 0
        || p["encoding"] != "zlib"
        || size != index(&p["stored_bytes"])?
        || len > 64 * 1024 * 1024
    {
        return Err(INVALID.into());
    }
    let bytes = bin
        .get(start..start.checked_add(size).ok_or(INVALID)?)
        .ok_or(INVALID)?;
    verify(bytes, &p["stored_sha256"])?;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(bytes)
        .take(len as u64 + 1)
        .read_to_end(&mut out)
        .map_err(err)?;
    if out.len() != len {
        return Err(INVALID.into());
    }
    verify(&out, &p["decoded_sha256"])?;
    Ok(out)
}

pub(super) fn adapt(bytes: Vec<u8>, n: usize) -> Answer<(Vec<u8>, bool)> {
    let end = 20usize.checked_add(n).ok_or(INVALID)?;
    let header = bytes.get(20..end).ok_or(INVALID)?;
    if !header.windows(EXT.len()).any(|s| s == EXT.as_bytes()) {
        return Ok((bytes, false));
    }
    let mut doc: Value = serde_json::from_slice(header).map_err(err)?;
    let mats = array(&doc["materials"])?;
    let bundle = &doc["materials"][0]["extensions"][EXT];
    if doc["extensionsRequired"] != json!([EXT])
        || doc["extensionsUsed"] != json!([EXT])
        || bundle["schema"]
            != "openrpg.private.source_fragment_program.native-opaque-source-context-compute-profile.v13"
        || bundle["private_only"] != true
        || mats.len() != array(&bundle["source_materials"])?.len()
        || mats.len() > 32
        || bytes.get(end + 4..end + 8) != Some(b"BIN\0")
    {
        return Err(INVALID.into());
    }
    let bin = &bytes[end + 8..];
    let views = array(&doc["bufferViews"])?;
    let first = array(&bundle["payloads"])?
        .iter()
        .map(|p| index(&p["bufferView"]))
        .collect::<Answer<Vec<_>>>()?
        .into_iter()
        .min()
        .ok_or(INVALID)?;
    let limit = index(&views.get(first).ok_or(INVALID)?["byteOffset"])?;
    let mut data = bin.get(..limit).ok_or(INVALID)?.to_vec();
    let mut retained = views[..first].to_vec();
    for a in array(&doc["accessors"])? {
        if index(&a["bufferView"])? >= first || a.get("sparse").is_some() {
            return Err(INVALID.into());
        }
    }
    let snapshot: Value = serde_json::from_slice(&payload(
        bundle,
        views,
        bin,
        &bundle["source_material_API_snapshot"],
    )?)
    .map_err(err)?;
    let mut images = vec![];
    let mut textures = vec![];
    let mut materials = vec![];
    for (i, mat) in mats.iter().enumerate() {
        let src = &bundle["source_materials"][i];
        let guid = src["GUID"].as_str().ok_or(INVALID)?;
        let slot = &mat["extensions"][EXT];
        if src["source_slot"] != i
            || mat["name"] != src["name"]
            || (i > 0
                && (slot["bundle_material"] != 0
                    || slot["source_slot"] != i
                    || slot["source_GUID"] != guid))
        {
            return Err(INVALID.into());
        }
        let api = array(&snapshot)?
            .iter()
            .find(|m| m["GUID"] == guid && m["name"] == mat["name"])
            .ok_or(INVALID)?;
        if api["shader_name"] != "Shader Graphs/S_Foliage" {
            return Err("Ce programme de matériau ne décrit pas un feuillage compatible.".into());
        }
        let base = array(&api["properties"])?
            .iter()
            .find(|p| p["name"] == "_BaseMap")
            .ok_or(INVALID)?;
        let path = base["texture_path"]
            .as_str()
            .filter(|s| s.ends_with(".png"))
            .ok_or(INVALID)?;
        let source = array(&bundle["source_documents"])?
            .iter()
            .find(|s| s["relative_source"] == path)
            .ok_or(INVALID)?;
        let image = payload(bundle, views, bin, &source["payload"])?;
        verify(&image, &source["sha256"])?;
        if !image.starts_with(b"\x89PNG\r\n\x1a\n") || data.len() + image.len() > 256 * 1024 * 1024
        {
            return Err(INVALID.into());
        }
        data.resize(data.len().next_multiple_of(4), 0);
        images.push(json!({"bufferView":retained.len(),"mimeType":"image/png"}));
        retained.push(json!({"buffer":0,"byteOffset":data.len(),"byteLength":image.len()}));
        data.extend(image);
        textures.push(json!({"source":i}));
        let flags = array(&api["keywords"])?;
        materials.push(json!({"name":format!("ForgeFoliage/{}",mat["name"].as_str().ok_or(INVALID)?),"doubleSided":flags.iter().any(|k|k=="_DOUBLESIDED_ON"),
            "alphaMode":if flags.iter().any(|k|k=="_ALPHATEST_ON"){"MASK"}else{"OPAQUE"},
            "pbrMetallicRoughness":{"metallicFactor":0.0,"roughnessFactor":0.85,"baseColorTexture":{"index":i}}}));
    }
    let root = doc.as_object_mut().ok_or(INVALID)?;
    for key in ["extensionsRequired", "extensionsUsed", "extras"] {
        root.remove(key);
    }
    doc["materials"] = Value::Array(materials);
    doc["textures"] = Value::Array(textures);
    doc["images"] = Value::Array(images);
    doc["bufferViews"] = Value::Array(retained);
    doc["buffers"] = json!([{"byteLength":data.len()}]);
    let mut meta = serde_json::to_vec(&doc).map_err(err)?;
    meta.resize(meta.len().next_multiple_of(4), b' ');
    data.resize(data.len().next_multiple_of(4), 0);
    let mut out = bytes[..8].to_vec();
    out.extend(
        u32::try_from(28 + meta.len() + data.len())
            .map_err(err)?
            .to_le_bytes(),
    );
    for (tag, chunk) in [(b"JSON", meta), (b"BIN\0", data)] {
        out.extend((chunk.len() as u32).to_le_bytes());
        out.extend(tag);
        out.extend(chunk);
    }
    Ok((out, true))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn web(bytes: Vec<u8>) -> Answer<Vec<u8>> {
    let header = bytes
        .get(..20)
        .and_then(|b| b.try_into().ok())
        .ok_or(INVALID)?;
    let n = forge_assets::governed_glb_json_length(header, bytes.len() as u64).map_err(err)?;
    let (render, adapted) = adapt(bytes, n)?;
    if adapted {
        forge_assets::ordinary_texture_roles::validate_bevy_ordinary_glb(&render)?;
    }
    Ok(render)
}

// The imported surface host accepts opaque geometry only. Cut coverage in
// texture space once per mesh/material pair, then animate just the parent.
// RenderLayers excludes the depth proxy from all ordinary camera views.
use bevy::{camera::visibility::RenderLayers, mesh::VertexAttributeValues};
use forge_engine::source_wind::SceneWind;

#[derive(Component)]
struct Breeze {
    rest: Quat,
}

#[derive(Resource, Default)]
struct Gust(Vec4);

pub(super) fn install(app: &mut App) {
    app.init_resource::<Gust>().add_systems(
        PostUpdate,
        (prepare, wind, sway)
            .chain()
            .before(bevy::transform::TransformSystems::Propagate),
    );
}

fn wind(world: &mut World) {
    let sample =
        forge_engine::source_lighting::surfaces::live::snapshot(world).map(|s| s.material_wind);
    let elapsed = world.resource::<Time>().elapsed_secs();
    let mut v = sample.unwrap_or(Vec4::new(0.82, 0.57, 2., elapsed));
    if let Some(settings) = world.get_resource::<SceneWind>() {
        let value = settings.wind();
        v = Vec4::new(
            value.direction[0] as f32,
            value.direction[1] as f32,
            settings.speed_mps(),
            v.w,
        );
    }
    world.resource_mut::<Gust>().0 = v;
}

fn sway(
    gust: Res<Gust>,
    parents: Query<&GlobalTransform>,
    mut branches: Query<(&Breeze, &ChildOf, &mut Transform)>,
) {
    let [x, z, speed, t] = gust.0.to_array();
    for (branch, parent, mut local) in &mut branches {
        let Ok(frame) = parents.get(parent.parent()) else {
            continue;
        };
        let position = frame.translation();
        let phase = position.x * 0.17 + position.z * 0.11;
        let gust = (t * 1.72 + phase).sin() * 0.43 + (t * 2.83 + phase * 1.3).sin() * 0.19;
        let angle = (speed * 0.007).clamp(0., 0.055) * (0.55 + gust);
        let axis = frame.rotation().inverse() * Vec3::new(z, 0., -x).normalize_or_zero();
        let next = if angle == 0. || axis.length_squared() < 0.5 {
            branch.rest
        } else {
            Quat::from_axis_angle(axis.normalize(), angle) * branch.rest
        };
        if local.rotation != next {
            local.rotation = next;
        }
    }
}

fn clipped(mesh: &Mesh, texture: &Image, cutoff: f32) -> Option<Mesh> {
    let VertexAttributeValues::Float32x3(pos) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)? else {
        return None;
    };
    let VertexAttributeValues::Float32x2(uv) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)? else {
        return None;
    };
    let indices: Vec<_> = mesh
        .indices()
        .map_or_else(|| (0..pos.len()).collect(), |ii| ii.iter().collect());
    let mut vertices = Vec::new();
    let size = Vec2::new(texture.width() as f32, texture.height() as f32);
    for tri in indices.chunks_exact(3) {
        let vertex = |i: usize| Some((Vec3::from(*pos.get(i)?), Vec2::from(*uv.get(i)?)));
        let (a, u) = vertex(tri[0])?;
        let (b, v) = vertex(tri[1])?;
        let (c, w) = vertex(tri[2])?;
        // Four subdivisions per edge retain holes in leaf cards without
        // allocating an entity per leaf. Tiny bark faces need just one sample.
        let steps = if (a - b)
            .length_squared()
            .max((c - a).length_squared())
            .max((c - b).length_squared())
            > 0.04
        {
            4
        } else {
            1
        };
        let mut sample = |i: i32, j: i32, sign: i32| -> Option<()> {
            let offset = sign as f32 / 3.;
            let s = (i as f32 + offset) / steps as f32;
            let t = (j as f32 + offset) / steps as f32;
            let xy = ((u + (v - u) * s + (w - u) * t).rem_euclid(Vec2::ONE) * size).as_uvec2();
            let alpha = texture
                .get_color_at(
                    xy.x.min(texture.width() - 1),
                    xy.y.min(texture.height() - 1),
                )
                .ok()?
                .alpha();
            if alpha >= cutoff {
                let p = |i: i32, j: i32| {
                    (a + ((b - a) * i as f32 + (c - a) * j as f32) / steps as f32).to_array()
                };
                vertices.extend([p(i, j), p(i + sign, j), p(i, j + sign)]);
            }
            Some(())
        };
        for i in 0..steps {
            for j in 0..steps - i {
                sample(i, j, 1)?;
                if i + j + 1 < steps {
                    sample(i + 1, j + 1, -1)?;
                }
            }
        }
    }
    if vertices.is_empty() {
        return None;
    }
    Some(
        Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices),
    )
}

type Shadows = std::collections::HashMap<(AssetId<Mesh>, AssetId<StandardMaterial>), Handle<Mesh>>;
fn prepare(
    mut commands: Commands,
    mut opaque: Local<Option<Handle<StandardMaterial>>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cache: Local<Shadows>,
    added: Query<
        (
            Entity,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            Option<&bevy::gltf::GltfMaterialName>,
            &Transform,
        ),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
) {
    cache.retain(|(mesh, mat), _| meshes.contains(*mesh) && materials.contains(*mat));
    for (entity, mesh, handle, name, pose) in &added {
        if !handle
            .0
            .path()
            .is_some_and(|p| matches!(p.source().as_str(), Some("vault" | "authoring-preview")))
        {
            continue;
        }
        let Some(material) = materials.get(&handle.0) else {
            continue;
        };
        let foliage = name.is_some_and(|s| s.0.starts_with("ForgeFoliage/"));
        if foliage {
            commands.entity(entity).insert(Breeze {
                rest: pose.rotation,
            });
        }
        let AlphaMode::Mask(cutoff) = material.alpha_mode else {
            continue;
        };
        commands.entity(entity).insert(bevy::light::NotShadowCaster);
        if !foliage {
            continue;
        }
        let key = (mesh.0.id(), handle.0.id());
        let proxy = if let Some(h) = cache.get(&key) {
            h.clone()
        } else {
            let Some(depth) = material
                .base_color_texture
                .as_ref()
                .and_then(|h| images.get(h))
                .and_then(|texture| clipped(meshes.get(&mesh.0)?, texture, cutoff))
            else {
                warn!("Feuillage sans couverture opaque exploitable pour les ombres");
                continue;
            };
            let h = meshes.add(depth);
            cache.insert(key, h.clone());
            h
        };
        commands.spawn((
            ChildOf(entity),
            Mesh3d(proxy),
            MeshMaterial3d(
                opaque
                    .get_or_insert_with(|| materials.add(StandardMaterial::default()))
                    .clone(),
            ),
            RenderLayers::none(),
            bevy::light::NotShadowCaster,
            forge_engine::source_shadows::casters::scene::OpaqueCaster,
        ));
    }
}
