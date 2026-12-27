use forge_studio_frontend::asset_library_native::Library;
use forge_studio_frontend::asset_library_protocol::{
    LibraryQuery, LibraryRequest, LibraryResponse, vault_asset_id,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn sha(data: &[u8]) -> String {
    forge_core::bytes_sha256(data).to_string()
}
fn write(path: &Path, data: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &dest);
        } else if kind.is_file() {
            fs::copy(entry.path(), dest).unwrap();
        } else {
            panic!("unexpected fixture link");
        }
    }
}

fn model(tag: u8) -> Vec<u8> {
    let mut b = b"glTF\x02\0\0\0\x14\0\0\0\x00\x00\x00\x00JSON".to_vec();
    b[12] = tag;
    b
}
#[expect(
    clippy::many_single_char_names,
    reason = "Distinct compact byte fixtures simplify this test setup"
)]
fn setup(root: &Path) -> (String, String, String, Vec<u8>, Vec<u8>, Vec<u8>) {
    let owner = "demo.prefab-rock-guid";
    let hdrp = "demo.prefab-rock-guid-hdrp";
    let old = "demo.variant-deadbeef.prefab-rock-guid";
    let a = model(0);
    let b = model(1);
    let png = b"\x89PNG\r\n\x1a\nfixture";
    let source = b"source prefab";
    let meta = b"fileFormatVersion: 2";
    let archive = b"archive";
    let dir = root.join("normalized/demo");
    write(&dir.join("models/a.glb"), &a);
    write(&dir.join("models/b.glb"), &b);
    write(&dir.join("previews/a.png"), png);
    write(&root.join("originals/source.prefab"), source);
    write(&root.join("originals/source.prefab.meta"), meta);
    write(&root.join("originals/demo.unitypackage"), archive);
    let original = json!({"id":old,"pack_id":"demo.variant-deadbeef","availability":"source_support","names":{"fr":"Ancienne source HDRP"},"descriptions":{"fr":"Source conservée"},"taxonomy":{"family":"nature","type":"rock","subtype":"stone"},"tags":["source"],"license":"CC0","source_file":"originals/source.prefab","source_sha256":sha(source),"source_meta_file":"originals/source.prefab.meta","source_meta_sha256":sha(meta),"source_archive":"originals/demo.unitypackage","source_archive_sha256":sha(archive),"source_asset_path":"Assets/HDRP/source.prefab","source_guid":"a".repeat(32),"source_components":[{"mesh_guid":"b".repeat(32),"mesh_sha256":"b".repeat(64),"mesh_fileid":4_300_000,"lod":{"level":0,"screenRelativeHeight":0.3}}],"source_materials":[{"guid":"c".repeat(32),"sha256":"c".repeat(64),"shader_guid":"d".repeat(32)}],"support_kind":"source_support_no_visible_geometry","reason":"source only","measurement":{"dimensions":null,"triangles":0},"readiness":{"source_preserved":true,"metadata_ready":true,"runtime_qualified":false}});
    let card = |id: &str, name: &str, path: PathBuf, bytes: &[u8]| json!({"id":id,"names":{"fr":name},"descriptions":{"fr":"Rocher"},"tags":["rocher"],"taxonomy":{"family":"nature","type":"rock","subtype":"stone"},"license":"CC0","model_path":path.display().to_string(),"model_sha256":sha(bytes),"source_catalog":dir.join("catalog.v1.json").display().to_string(),"measurement":{"dimensions":[1.0,2.0,3.0],"triangles":12},"readiness":{"metadata_ready":true,"runtime_qualified":false}});
    let mut urp = card(owner, "Rocher URP", dir.join("models/a.glb"), &a);
    urp["consolidated_sources"] = json!([{"retired_id":old,"original_detail":original,"source_variation":{"kind":"converted_counterpart"},"preserve_distinct_preview":true}]);
    urp["source_prefab"] = json!("Assets/URP/source.prefab");
    let mut urp_lod1 = card(
        "demo.prefab-rock-guid-lod1",
        "Rocher URP LOD1",
        dir.join("models/c.glb"),
        &model(3),
    );
    write(&dir.join("models/c.glb"), &model(3));
    urp_lod1["source_prefab"] = json!("Assets/URP/source.prefab");
    let mut original_lod1 = urp["consolidated_sources"][0]["original_detail"].clone();
    original_lod1["id"] = json!("demo.variant-deadbeef.prefab-rock-guid-lod1");
    original_lod1["source_components"][0]["mesh_fileid"] = json!(4_300_002);
    original_lod1["source_components"][0]["lod"]["level"] = json!(1);
    original_lod1["source_components"][0]["lod"]["screenRelativeHeight"] = json!(0.1);
    urp_lod1["consolidated_sources"] = json!([{"retired_id":"demo.variant-deadbeef.prefab-rock-guid-lod1","original_detail":original_lod1,"source_variation":{"kind":"converted_counterpart"},"preserve_distinct_preview":true}]);
    let owner_before = serde_json::to_vec(&urp).unwrap();
    let mut h = card(hdrp, "Rocher HDRP", dir.join("models/b.glb"), &b);
    let lod1 = model(2);
    write(&dir.join("models/lod1.glb"), &lod1);
    h["pipeline_lod_binding"] = json!({
        "schema":"openrpg.pipeline-lod-binding.v1", "pipeline":"HDRP",
        "source":{"prefab_guid":"a".repeat(32),"prefab_sha256":sha(source),
            "fbx_guid":"b".repeat(32),"fbx_sha256":"b".repeat(64),
            "material_guid":"c".repeat(32),"material_sha256":"c".repeat(64),
            "shader_guid":"d".repeat(32),"archive_sha256":sha(archive)},
        "lods":[
            {"level":0,"owner_id":owner,"retired_alias_id":old,"mesh_fileid":4_300_000,
             "path":"normalized/demo/models/b.glb","sha256":sha(&b),"screen_relative_height":0.3,"placeable":true},
            {"level":1,"owner_id":"demo.prefab-rock-guid-lod1","retired_alias_id":"demo.variant-deadbeef.prefab-rock-guid-lod1","mesh_fileid":4_300_002,
             "path":"normalized/demo/models/lod1.glb","sha256":sha(&lod1),"screen_relative_height":0.1,"placeable":false}
        ]
    });
    let lod_binding = h["pipeline_lod_binding"].clone();
    let details = json!({"schema_version":1,"pack_id":"demo","assets":[urp,urp_lod1,h]});
    let profiles = json!({"schema_version":1,"profiles":[{"external_id":owner,"model_content_sha256":sha(&a)},{"external_id":hdrp,"model_content_sha256":sha(&b)},{"external_id":"demo.prefab-rock-guid-lod1","model_content_sha256":sha(&model(3))}]});
    let cat = json!({"id":"demo","assets":[{"id":owner,"model":"models/a.glb","sha256":sha(&a),"preview":"previews/a.png","preview_sha256":sha(png)},{"id":hdrp,"model":"models/b.glb","sha256":sha(&b),"preview":"previews/a.png","preview_sha256":sha(png),"pipeline_lod_binding":lod_binding},{"id":"demo.prefab-rock-guid-lod1","model":"models/c.glb","sha256":sha(&model(3)),"preview":"previews/a.png","preview_sha256":sha(png)}]});
    write(
        &dir.join("catalog.v1.json"),
        &serde_json::to_vec(&cat).unwrap(),
    );
    let d = serde_json::to_vec(&details).unwrap();
    let p = serde_json::to_vec(&profiles).unwrap();
    write(&root.join("metadata/rev/demo/one/details.v1.json"), &d);
    write(&root.join("metadata/rev/demo/one/profiles.v1.json"), &p);
    let reg = json!({"schema_version":1,"packs":{"demo":{"path":"metadata/rev/demo/one","files":{"details.v1.json":sha(&d),"profiles.v1.json":sha(&p)}}}});
    write(
        &root.join("metadata/asset-import-registry.v1.json"),
        &serde_json::to_vec(&reg).unwrap(),
    );
    (owner.into(), hdrp.into(), old.into(), a, b, owner_before)
}
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Exercise one snapshot through all public reader operations"
)]
fn distinct_pipeline_cards_keep_owner_and_source_alias() {
    let root = std::env::temp_dir().join(format!(
        "forge-pipeline-coexistence-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (owner, hdrp, old, a, b, before) = setup(&root);
    let registry = fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap();
    let mut lib = Library::new(&root).unwrap();
    let LibraryResponse::Page { page } = lib
        .execute(LibraryRequest::Search {
            query: LibraryQuery::default(),
        })
        .unwrap()
    else {
        panic!("page")
    };
    assert_eq!(page.total_assets, 3);
    assert!(page.assets.iter().any(|x| x.id == owner));
    assert!(page.assets.iter().any(|x| x.id == hdrp));
    for id in [&owner, &hdrp] {
        let LibraryResponse::Details { detail } = lib
            .execute(LibraryRequest::Details {
                id: id.clone(),
                revision: page.revision.clone(),
            })
            .unwrap()
        else {
            panic!("active detail")
        };
        assert_eq!(&detail.card.id, id);
        assert_eq!(detail.card.availability, "converted_model");
    }
    let LibraryResponse::Details {
        detail: hdrp_detail,
    } = lib
        .execute(LibraryRequest::Details {
            id: hdrp.clone(),
            revision: page.revision.clone(),
        })
        .unwrap()
    else {
        panic!("HDRP detail")
    };
    let binding = &hdrp_detail.details["pipeline_lod_binding"];
    assert_eq!(binding["schema"], "openrpg.pipeline-lod-binding.v1");
    assert_eq!(binding["pipeline"], "HDRP");
    assert_eq!(binding["lods"][0]["placeable"], true);
    assert_eq!(binding["lods"][1]["placeable"], false);
    assert_eq!(binding["lods"][1]["mesh_fileid"], 4_300_002);
    assert!(
        lib.execute(LibraryRequest::Model {
            id: format!("{hdrp}-lod1"),
            revision: page.revision.clone()
        })
        .is_err()
    );
    assert!(
        lib.execute(LibraryRequest::ModelReference {
            asset_id: vault_asset_id(&owner),
            sha256: forge_core::bytes_sha256(&b),
        })
        .is_err()
    );
    assert!(
        lib.execute(LibraryRequest::ModelReference {
            asset_id: vault_asset_id(&old),
            sha256: forge_core::bytes_sha256(&a),
        })
        .is_err()
    );
    for (id, expected) in [(&owner, &a), (&hdrp, &b)] {
        let LibraryResponse::Model { model } = lib
            .execute(LibraryRequest::Model {
                id: id.clone(),
                revision: page.revision.clone(),
            })
            .unwrap()
        else {
            panic!("model")
        };
        assert_eq!(&model.bytes, expected);
        let LibraryResponse::Model { model } = lib
            .execute(LibraryRequest::ModelReference {
                asset_id: vault_asset_id(id),
                sha256: forge_core::bytes_sha256(expected),
            })
            .unwrap()
        else {
            panic!("pin")
        };
        assert_eq!(&model.bytes, expected);
    }
    let LibraryResponse::Details { detail } = lib
        .execute(LibraryRequest::Details {
            id: old.clone(),
            revision: page.revision.clone(),
        })
        .unwrap()
    else {
        panic!("alias")
    };
    assert_eq!(detail.card.id, old);
    assert_eq!(detail.card.availability, "source_support");
    assert!(
        lib.execute(LibraryRequest::Model {
            id: old.clone(),
            revision: page.revision.clone()
        })
        .is_err()
    );
    let LibraryResponse::Page { page: found } = lib
        .execute(LibraryRequest::Search {
            query: LibraryQuery {
                text: old.clone(),
                ..LibraryQuery::default()
            },
        })
        .unwrap()
    else {
        panic!("search")
    };
    assert!(found.assets.iter().any(|x| x.id == owner));
    let details: Value = serde_json::from_slice(
        &fs::read(root.join("metadata/rev/demo/one/details.v1.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(serde_json::to_vec(&details["assets"][0]).unwrap(), before);
    assert_eq!(
        fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap(),
        registry
    );
    let resolved_root = fs::canonicalize(&root).unwrap();
    let resolved_temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert!(resolved_root.starts_with(&resolved_temp));
    assert!(
        resolved_root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("forge-pipeline-coexistence-")
    );
    fs::remove_dir_all(resolved_root).unwrap();
}

#[test]
fn python_pretty_json_and_serde_float_format_are_not_interchangeable() {
    let rust = serde_json::to_string_pretty(&json!({"v": 1e-7})).unwrap();
    let python = "{\n  \"v\": 1e-07\n}";
    assert_ne!(rust, python);
    assert_eq!(rust, "{\n  \"v\": 1e-7\n}");
}

#[test]
#[ignore = "requires externally supplied producer fixture"]
fn producer_fixture_cross_read_when_provided() {
    let Some(root) = std::env::var_os("OPENRPG_TEST_PIPELINE_VAULT") else {
        return;
    };
    let mut lib = Library::new(Path::new(&root)).unwrap();
    let LibraryResponse::Page { page } = lib
        .execute(LibraryRequest::Search {
            query: LibraryQuery::default(),
        })
        .unwrap()
    else {
        panic!("page")
    };
    let id = "hivemind.modular-haunted-village.variant-47d3871747c9fcfb.prefab-hdrp-new";
    assert!(page.assets.iter().any(|x| x.id == id));
    let LibraryResponse::Details { detail } = lib
        .execute(LibraryRequest::Details {
            id: id.into(),
            revision: page.revision.clone(),
        })
        .unwrap()
    else {
        panic!("detail")
    };
    assert_eq!(
        detail.details["pipeline_lod_binding"]["lods"][1]["placeable"],
        false
    );
    let source_root = PathBuf::from(&root);
    let cloned = std::env::temp_dir().join(format!(
        "forge-pipeline-coexistence-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    copy_tree(&source_root, &cloned);
    let lod = cloned.join("normalized/test/lod1.glb");
    let mut changed = fs::read(&lod).unwrap();
    assert!(!changed.is_empty());
    changed[0] ^= 1;
    write(&lod, &changed);
    let mut altered = Library::with_previous_root(&cloned, Some(source_root)).unwrap();
    let error = altered
        .execute(LibraryRequest::Search {
            query: LibraryQuery::default(),
        })
        .unwrap_err();
    assert!(
        error.contains("pipeline LOD: fichier ou empreinte invalide"),
        "unexpected refusal: {error}"
    );
    let resolved_root = fs::canonicalize(&cloned).unwrap();
    let resolved_temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert!(resolved_root.starts_with(&resolved_temp));
    assert!(
        resolved_root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("forge-pipeline-coexistence-")
    );
    fs::remove_dir_all(resolved_root).unwrap();
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Keep each mutation and its pinned snapshot together"
)]
fn pipeline_binding_rejects_tampered_lod_and_metadata() {
    let root = std::env::temp_dir().join(format!(
        "forge-pipeline-coexistence-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    setup(&root);
    let path = root.join("metadata/rev/demo/one/details.v1.json");
    let registry_path = root.join("metadata/asset-import-registry.v1.json");
    let original_details = fs::read(&path).unwrap();
    let original_registry = fs::read(&registry_path).unwrap();
    let catalog_path = root.join("normalized/demo/catalog.v1.json");
    let original_catalog = fs::read(&catalog_path).unwrap();
    let lod_path = root.join("normalized/demo/models/lod1.glb");
    let original_lod = fs::read(&lod_path).unwrap();
    write(&lod_path, b"tampered");
    assert!(
        Library::new(&root)
            .unwrap()
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default()
            })
            .is_err()
    );
    write(&lod_path, b"ORPVLT1\nblocked");
    let error = Library::new(&root)
        .unwrap()
        .execute(LibraryRequest::Search {
            query: LibraryQuery::default(),
        })
        .unwrap_err();
    assert!(error.contains("pipeline LOD: fichier ou empreinte invalide"));
    write(&lod_path, &original_lod);
    for (field, bad) in [
        ("path", json!("../outside.glb")),
        ("placeable", json!(true)),
        ("owner_id", json!("demo.unknown")),
        ("screen_relative_height", json!(0.9)),
        ("level", json!(2)),
        ("mesh_fileid", json!("4300002")),
        ("unexpected", json!(true)),
        ("sha256", json!("0".repeat(64))),
    ] {
        let mut details: Value = serde_json::from_slice(&original_details).unwrap();
        details["assets"][2]["pipeline_lod_binding"]["lods"][1][field] = bad;
        let mut catalog: Value = serde_json::from_slice(&original_catalog).unwrap();
        catalog["assets"][1]["pipeline_lod_binding"] =
            details["assets"][2]["pipeline_lod_binding"].clone();
        write(&catalog_path, &serde_json::to_vec(&catalog).unwrap());
        let raw = serde_json::to_vec(&details).unwrap();
        write(&path, &raw);
        let mut registry: Value = serde_json::from_slice(&original_registry).unwrap();
        registry["packs"]["demo"]["files"]["details.v1.json"] = json!(sha(&raw));
        write(&registry_path, &serde_json::to_vec(&registry).unwrap());
        assert!(
            Library::new(&root)
                .unwrap()
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err(),
            "accepted invalid {field}"
        );
    }
    for (field, bad) in [
        ("owner", "Assets/surplus/source.prefab"),
        ("source", "Assets/not-hdrp/source.prefab"),
    ] {
        let mut details: Value = serde_json::from_slice(&original_details).unwrap();
        if field == "owner" {
            details["assets"][0]["source_prefab"] = json!(bad);
        } else {
            details["assets"][0]["consolidated_sources"][0]["original_detail"]["source_asset_path"] =
                json!(bad);
        }
        let raw = serde_json::to_vec(&details).unwrap();
        write(&path, &raw);
        let mut registry: Value = serde_json::from_slice(&original_registry).unwrap();
        registry["packs"]["demo"]["files"]["details.v1.json"] = json!(sha(&raw));
        write(&registry_path, &serde_json::to_vec(&registry).unwrap());
        write(&catalog_path, &original_catalog);
        let error = Library::new(&root)
            .unwrap()
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap_err();
        assert!(
            error.contains("pipeline LOD:"),
            "unexpected refusal: {error}"
        );
    }
    let resolved_root = fs::canonicalize(&root).unwrap();
    let resolved_temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert!(resolved_root.starts_with(&resolved_temp));
    assert!(
        resolved_root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("forge-pipeline-coexistence-")
    );
    fs::remove_dir_all(resolved_root).unwrap();
}

#[test]
fn compacted_lod_uses_logical_hash_and_refuses_corruption_or_oversize() {
    let root = std::env::temp_dir().join(format!(
        "forge-pipeline-coexistence-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    setup(&root);
    let lod_path = root.join("normalized/demo/models/lod1.glb");
    let original = fs::read(&lod_path).unwrap();
    let pack_path = root.join(".forge-storage/packs/22222222222222222222222222222222.pack");
    write(
        &root.join(".forge-storage/root.v1.json"),
        br#"{"schema":1,"vault_id":"11111111111111111111111111111111"}"#,
    );
    write(&pack_path, &original);
    let mut descriptor = json!({"schema":1,"vault_id":"1".repeat(32),"bytes":original.len(),"sha256":sha(&original),"segments":[{"pack":"2".repeat(32),"offset":0,"stored_bytes":original.len(),"bytes":original.len(),"sha256":sha(&original),"codec":"raw"}]});
    let envelope = |d: &Value| {
        let mut bytes = forge_delivery::vault_storage::MAGIC.to_vec();
        bytes.extend(serde_json::to_vec(d).unwrap());
        bytes
    };
    write(&lod_path, &envelope(&descriptor));
    let primary_path = root.join("normalized/demo/models/b.glb");
    let primary = fs::read(&primary_path).unwrap();
    let primary_pack = root.join(".forge-storage/packs/33333333333333333333333333333333.pack");
    write(&primary_pack, &primary);
    let primary_descriptor = json!({"schema":1,"vault_id":"1".repeat(32),"bytes":primary.len(),"sha256":sha(&primary),"segments":[{"pack":"3".repeat(32),"offset":0,"stored_bytes":primary.len(),"bytes":primary.len(),"sha256":sha(&primary),"codec":"raw"}]});
    write(&primary_path, &envelope(&primary_descriptor));
    let mut library = Library::new(&root).unwrap();
    let LibraryResponse::Page { page } = library
        .execute(LibraryRequest::Search {
            query: LibraryQuery::default(),
        })
        .unwrap()
    else {
        panic!("page")
    };
    let LibraryResponse::Model { model } = library
        .execute(LibraryRequest::Model {
            id: "demo.prefab-rock-guid-hdrp".into(),
            revision: page.revision,
        })
        .unwrap()
    else {
        panic!("model")
    };
    assert_eq!(model.bytes, primary);
    let mut corrupted = original.clone();
    corrupted[0] ^= 1;
    write(&pack_path, &corrupted);
    assert!(
        Library::new(&root)
            .unwrap()
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default()
            })
            .unwrap_err()
            .contains("pipeline LOD: fichier ou empreinte invalide")
    );
    write(&pack_path, &original);
    descriptor["vault_id"] = json!("3".repeat(32));
    write(&lod_path, &envelope(&descriptor));
    assert!(
        Library::new(&root)
            .unwrap()
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default()
            })
            .is_err()
    );
    descriptor["vault_id"] = json!("1".repeat(32));
    descriptor["bytes"] = json!(512_u64 * 1024 * 1024 + 1);
    write(&lod_path, &envelope(&descriptor));
    assert!(
        Library::new(&root)
            .unwrap()
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default()
            })
            .is_err()
    );
    let resolved_root = fs::canonicalize(&root).unwrap();
    let resolved_temp = fs::canonicalize(std::env::temp_dir()).unwrap();
    assert!(resolved_root.starts_with(&resolved_temp));
    assert!(
        resolved_root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("forge-pipeline-coexistence-")
    );
    fs::remove_dir_all(resolved_root).unwrap();
}
