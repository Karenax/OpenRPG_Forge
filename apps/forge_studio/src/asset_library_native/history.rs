//! Exact saved-content lookup through registry-pinned immutable pack revisions.
use super::{
    BTreeSet, BuildCache, Library, LibraryModel, MAX_ASSETS, Snapshot, StoredAsset, Value,
    parse_json, profile_index, required, valid_hash, validate_pack_metadata, validate_relative,
};
use std::io::Read;
use std::path::Path;

impl Library {
    /// Read a historical metadata file, transparently accepting a checked gzip
    /// copy when its original has been retired. Active snapshots remain plain.
    fn checked_historical_pack_file(
        &self,
        root: &Path,
        files: &serde_json::Map<String, Value>,
        name: &str,
        total: &mut u64,
    ) -> Result<Vec<u8>, String> {
        if root.join(name).exists() {
            return self.checked_pack_file(root, files, name, total);
        }
        let expected = files
            .get(name)
            .and_then(Value::as_str)
            .filter(|hash| valid_hash(hash))
            .ok_or_else(|| format!("empreinte {name} absente ou invalide"))?;
        let compressed = self.safe_from(root, &format!("{name}.gz"))?;
        let raw = super::read_limited(&compressed, super::MAX_JSON)?;
        let mut gzip = flate2::read::GzDecoder::new(raw.as_slice()).take(super::MAX_JSON + 1);
        let mut decoded = Vec::new();
        gzip.read_to_end(&mut decoded)
            .map_err(|error| format!("métadonnées historiques compressées invalides: {error}"))?;
        *total = total.saturating_add(decoded.len() as u64);
        if decoded.len() as u64 > super::MAX_JSON
            || *total > super::MAX_TOTAL_JSON
            || !super::same_hash(&decoded, expected)
        {
            return Err(format!("limite ou empreinte invalide pour {name}"));
        }
        Ok(decoded)
    }

    pub(super) fn read_historical_model(
        &self,
        snapshot: &Snapshot,
        current: &StoredAsset,
        expected: forge_core::ContentHash,
    ) -> Result<LibraryModel, String> {
        let asset = self.read_historical_asset(snapshot, current, expected, None)?;
        self.read_model(&asset)
    }

    pub(super) fn read_historical_asset(
        &self,
        snapshot: &Snapshot,
        current: &StoredAsset,
        expected: forge_core::ContentHash,
        physics: Option<(forge_core::ContentHash, forge_core::ContentHash)>,
    ) -> Result<StoredAsset, String> {
        self.read_historical_asset_matching(snapshot, current, expected, |asset| {
            physics.is_none_or(|(manifest, wire)| {
                super::physics_transport::matches_physics(asset, expected, manifest, wire)
            })
        })
    }

    /// A package caller matches all saved pins, including revisions sharing a model.
    pub(super) fn read_historical_asset_matching(
        &self,
        snapshot: &Snapshot,
        current: &StoredAsset,
        expected: forge_core::ContentHash,
        matches_package: impl Fn(&StoredAsset) -> bool,
    ) -> Result<StoredAsset, String> {
        self.search_historical_assets(snapshot, current, expected, matches_package, None, false)
    }

    /// Export must not choose between several metadata revisions for one exact pin.
    pub(super) fn unique_saved_companion_asset(
        &self,
        snapshot: &Snapshot,
        current: &StoredAsset,
        expected: forge_core::ContentHash,
        matches_package: impl Fn(&StoredAsset) -> bool,
    ) -> Result<StoredAsset, String> {
        let selected = matches_package(current).then(|| current.clone());
        self.search_historical_assets(snapshot, current, expected, matches_package, selected, true)
    }

    fn search_historical_assets(
        &self,
        snapshot: &Snapshot,
        current: &StoredAsset,
        expected: forge_core::ContentHash,
        matches_package: impl Fn(&StoredAsset) -> bool,
        mut selected: Option<StoredAsset>,
        require_unique: bool,
    ) -> Result<StoredAsset, String> {
        let registry: Value = parse_json(&snapshot.registry_raw, "registre")?;
        let entry = &registry["packs"][&current.card.pack];
        let Some(history) = entry.get("history") else {
            return selected.ok_or_else(|| "empreinte sauvegardée différente du Vault".to_owned());
        };
        let history = history.as_array().ok_or("historique de pack invalide")?;
        if history.len() > 256 {
            return Err("trop de révisions historiques".to_owned());
        }
        // Validate every pointer before lookup; clients never supply a disk path.
        let mut paths = BTreeSet::new();
        for pointer in history {
            let path = required(pointer, "path")?;
            validate_relative(path)?;
            if !paths.insert(path) || !valid_hash(required(pointer, "revision")?) {
                return Err("pointeur historique invalide ou dupliqué".to_owned());
            }
            let files = pointer["files"]
                .as_object()
                .ok_or("empreintes historiques absentes")?;
            for name in ["details.v1.json", "profiles.v1.json"] {
                if !files
                    .get(name)
                    .and_then(Value::as_str)
                    .is_some_and(valid_hash)
                {
                    return Err("empreinte de snapshot historique invalide".to_owned());
                }
            }
        }
        let mut total = snapshot.registry_raw.len() as u64;
        let mut cache = BuildCache::default();
        for pointer in history {
            let root = self.safe_relative(required(pointer, "path")?)?;
            let files = pointer["files"]
                .as_object()
                .ok_or("empreintes historiques absentes")?;
            let details = parse_json(
                &self.checked_historical_pack_file(&root, files, "details.v1.json", &mut total)?,
                "details historiques",
            )?;
            let profiles = parse_json(
                &self.checked_historical_pack_file(&root, files, "profiles.v1.json", &mut total)?,
                "profiles historiques",
            )?;
            if details["schema_version"].as_u64() != Some(1)
                || profiles["schema_version"].as_u64() != Some(1)
                || details["pack_id"].as_str() != Some(current.card.pack.as_str())
                || profiles
                    .get("pack_id")
                    .is_some_and(|p| p.as_str() != Some(current.card.pack.as_str()))
            {
                return Err("schéma de snapshot historique incohérent".to_owned());
            }
            let assets = details["assets"]
                .as_array()
                .ok_or("assets historiques absents")?;
            let profiles = profiles["profiles"]
                .as_array()
                .ok_or("profiles historiques absents")?;
            if assets.len() > MAX_ASSETS || profiles.len() > MAX_ASSETS {
                return Err("trop d'assets historiques".to_owned());
            }
            validate_pack_metadata(&current.card.pack, assets, profiles)?;
            if let Some(item) = assets.iter().find(|item| {
                item["id"].as_str() == Some(current.card.id.as_str())
                    && item["model_sha256"]
                        .as_str()
                        .and_then(|hash| forge_core::ContentHash::parse(hash).ok())
                        == Some(expected)
            }) {
                let index = profile_index(profiles)?;
                let asset = self.make_asset(
                    &current.card.pack,
                    item,
                    profiles,
                    &index,
                    &mut total,
                    &mut cache,
                )?;
                if !matches_package(&asset) {
                    continue;
                }
                if !require_unique {
                    return Ok(asset);
                }
                if selected.is_some() {
                    return Err("Plusieurs fiches correspondent au même paquet sauvegardé".into());
                }
                selected = Some(asset);
            }
        }
        selected.ok_or_else(|| "version sauvegardée absente de l'historique du Vault".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{LibraryQuery, LibraryRequest, LibraryResponse, sha256, vault_asset_id};
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    fn version(root: &Path, tag: &str) -> (Value, Vec<u8>) {
        let template = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(template.join("details.v1.json")).unwrap()).unwrap();
        let mut profiles: Value =
            serde_json::from_slice(&fs::read(template.join("profiles.v1.json")).unwrap()).unwrap();
        let catalog = root.join(format!("normalized/demo/{tag}"));
        fs::create_dir_all(catalog.join("models")).unwrap();
        // A real, embedded triangle. The two revisions have different geometry.
        let width: f32 = if tag == "old" { 1.0 } else { 2.0 };
        let positions: Vec<u8> = [0.0_f32, 0.0, 0.0, width, 0.0, 0.0, 0.0, 1.0, 0.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let document = serde_json::json!({
            "asset": {"version":"2.0", "generator":tag},
            "scene": 0, "scenes": [{"nodes":[0]}], "nodes": [{"mesh":0}],
            "meshes": [{"primitives":[{"attributes":{"POSITION":0}}]}],
            "buffers": [{"byteLength":positions.len()}],
            "bufferViews": [{"buffer":0,"byteOffset":0,"byteLength":positions.len()}],
            "accessors": [{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                "min":[0,0,0],"max":[width,1,0]}]
        });
        let mut json = serde_json::to_string(&document).unwrap();
        while !json.len().is_multiple_of(4) {
            json.push(' ');
        }
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend(
            u32::try_from(28 + json.len() + positions.len())
                .unwrap()
                .to_le_bytes(),
        );
        bytes.extend(u32::try_from(json.len()).unwrap().to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(json.as_bytes());
        bytes.extend(u32::try_from(positions.len()).unwrap().to_le_bytes());
        bytes.extend(b"BIN\0");
        bytes.extend(positions);
        let hash = sha256(&bytes);
        fs::write(catalog.join("models/a.glb"), &bytes).unwrap();
        details["assets"][0]["model_sha256"] = hash.clone().into();
        details["assets"][0]["model_path"] =
            catalog.join("models/a.glb").display().to_string().into();
        details["assets"][0]["source_catalog"] =
            catalog.join("catalog.v1.json").display().to_string().into();
        profiles["profiles"][0]["model_content_sha256"] = hash.clone().into();
        fs::write(catalog.join("catalog.v1.json"), serde_json::to_vec(&serde_json::json!({"id":"demo","assets":[{"id":"demo.arbre-eclaire","model":"models/a.glb","sha256":hash}]})).unwrap()).unwrap();
        let path = format!("metadata/rev/demo/{tag}");
        fs::create_dir_all(root.join(&path)).unwrap();
        let d = serde_json::to_vec(&details).unwrap();
        let p = serde_json::to_vec(&profiles).unwrap();
        fs::write(root.join(&path).join("details.v1.json"), &d).unwrap();
        fs::write(root.join(&path).join("profiles.v1.json"), &p).unwrap();
        (
            serde_json::json!({"path":path,"revision":sha256(tag.as_bytes()),"files":{"details.v1.json":sha256(&d),"profiles.v1.json":sha256(&p)}}),
            bytes,
        )
    }

    fn fixture() -> (PathBuf, Vec<u8>, Vec<u8>) {
        let (root, _) = super::super::tests::fixture();
        let (old, old_bytes) = version(&root, "old");
        let (mut current, current_bytes) = version(&root, "current");
        current["history"] = serde_json::json!([old]);
        fs::write(
            root.join("metadata/asset-import-registry.v1.json"),
            serde_json::to_vec(&serde_json::json!({"schema_version":1,"packs":{"demo":current}}))
                .unwrap(),
        )
        .unwrap();
        (root, old_bytes, current_bytes)
    }

    fn request(bytes: &[u8]) -> LibraryRequest {
        LibraryRequest::ModelReference {
            asset_id: vault_asset_id("demo.arbre-eclaire"),
            sha256: forge_core::ContentHash::from_bytes(Sha256::digest(bytes).into()),
        }
    }

    struct FixtureCleanup(PathBuf);
    impl Drop for FixtureCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn scene_with_tree(
        id: forge_core::AssetId,
        old_pin: forge_core::ContentHash,
    ) -> (
        forge_project::zone_authoring::placements::ManualPlacement,
        Vec<u8>,
    ) {
        use forge_core::{CommandId, EntityId, Transform};
        use forge_project::{
            authoring::new_terrain,
            zone_authoring::{
                placements::{ManualPlacement, PlacementEdit},
                session::ZoneEditSession,
            },
        };
        let mut scene = ZoneEditSession::from_initial_terrain(
            new_terrain("bib24-synthetic", "zone", "Revision proof").unwrap(),
        )
        .unwrap();
        let placement = ManualPlacement {
            id: EntityId::deterministic("bib24-tree"),
            name: "Synthetic tree".into(),
            asset_id: id,
            asset_hash: old_pin,
            transform: Transform::IDENTITY,
            physics: None,
            particles: None,
            local_lights: None,
            locked: false,
        };
        let insert = scene
            .head()
            .prepare_placement(
                CommandId::deterministic("bib24-insert"),
                PlacementEdit::Insert {
                    placement: placement.clone(),
                },
            )
            .unwrap();
        scene.execute(&insert).unwrap();
        let saved_a = scene.delta_archive_bytes().unwrap();
        (placement, saved_a)
    }

    #[test]
    fn bib24_scene_revision_survives_update_and_explicit_replacement() {
        use forge_core::{CommandId, bytes_sha256};
        use forge_project::zone_authoring::{placements::PlacementEdit, session::ZoneEditSession};

        let (root, _) = super::super::tests::fixture();
        let _cleanup = FixtureCleanup(root.clone());
        let write_registry = |entry: &Value| {
            fs::write(
                root.join("metadata/asset-import-registry.v1.json"),
                serde_json::to_vec(&serde_json::json!({"schema_version":1,"packs":{"demo":entry}}))
                    .unwrap(),
            )
            .unwrap();
        };
        let (old_entry, old) = version(&root, "old");
        write_registry(&old_entry);
        let id = vault_asset_id("demo.arbre-eclaire");
        let old_pin = bytes_sha256(&old);
        let (placement, saved_a) = scene_with_tree(id, old_pin);
        let neighbor = saved_a.clone();

        let (mut current_entry, current) = version(&root, "current");
        let new_pin = bytes_sha256(&current);
        assert_ne!(old_pin, new_pin);
        current_entry["history"] = serde_json::json!([old_entry]);
        write_registry(&current_entry);
        let mut library = Library::new(&root).unwrap();
        let reopened = ZoneEditSession::from_archive_bytes(&saved_a).unwrap();
        let export = |library: &mut Library, scene: &ZoneEditSession| {
            let mut pins = Vec::new();
            scene
                .visit_current_model_placements(|p| {
                    pins.push((p.asset_id, p.asset_hash));
                    Ok(())
                })
                .unwrap();
            assert_eq!(pins.len(), 1);
            let exported = library
                .export_private_models(&pins, "2026-12-23", 1024 * 1024)
                .unwrap();
            let asset = &exported.catalog.assets[0];
            (pins[0], exported.files[&asset.payload.path].clone())
        };
        let (pin_a, bytes_a) = export(&mut library, &reopened);
        assert_eq!(pin_a, (id, old_pin));
        assert_eq!(bytes_a, old);

        // The current card is selectable, with the same owner identity and a new hash.
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("expected current card")
        };
        let LibraryResponse::Model { model } = library
            .execute(LibraryRequest::Model {
                id: page.assets[0].id.clone(),
                revision: page.revision,
            })
            .unwrap()
        else {
            panic!("expected selected model")
        };
        assert_eq!((model.asset_id, model.sha256), (id, new_pin));
        assert_eq!(model.bytes, current);
        let mut scene_b = ZoneEditSession::from_archive_bytes(&saved_a).unwrap();
        let replace = scene_b
            .head()
            .prepare_placement(
                CommandId::deterministic("bib24-replace"),
                PlacementEdit::ReplaceAsset {
                    ids: vec![placement.id],
                    expected_asset_id: id,
                    expected_asset_hash: old_pin,
                    asset_id: id,
                    asset_hash: new_pin,
                },
            )
            .unwrap();
        scene_b.execute(&replace).unwrap();
        let reopened_b =
            ZoneEditSession::from_archive_bytes(&scene_b.delta_archive_bytes().unwrap()).unwrap();
        let (pin_b, bytes_b) = export(&mut library, &reopened_b);
        assert_eq!(pin_b, (id, new_pin));
        assert_eq!(bytes_b, current);
        // The last 36 bytes are the embedded triangle's three float32 positions.
        let width = |glb: &[u8]| {
            f32::from_le_bytes(glb[glb.len() - 24..glb.len() - 20].try_into().unwrap())
        };
        assert_eq!(width(&bytes_a).to_bits(), 1.0_f32.to_bits());
        assert_eq!(width(&bytes_b).to_bits(), 2.0_f32.to_bits());
        let replay = ZoneEditSession::from_archive_bytes(&neighbor).unwrap();
        assert_eq!(export(&mut library, &replay), (pin_a, bytes_a));
        fs::remove_file(root.join("normalized/demo/old/models/a.glb")).unwrap();
        assert!(library.execute(request(&old)).is_err());
        assert!(library.execute(request(&current)).is_ok());
    }

    #[test]
    fn saved_version_returns_old_bytes_and_search_keeps_only_current_card() {
        let (root, old, current) = fixture();
        let mut library = Library::new(&root).unwrap();
        for bytes in [&old, &current] {
            let LibraryResponse::Model { model } = library.execute(request(bytes)).unwrap() else {
                panic!()
            };
            assert_eq!(&model.bytes, bytes);
        }
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(page.total_assets, 1);
        assert!(library.execute(request(b"unknown version")).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn compressed_historical_metadata_keeps_saved_models_and_rejects_corruption() {
        use std::io::Write;
        let (root, old, current) = fixture();
        let historical = root.join("metadata/rev/demo/old");
        for name in ["details.v1.json", "profiles.v1.json"] {
            let path = historical.join(name);
            let bytes = fs::read(&path).unwrap();
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&bytes).unwrap();
            fs::write(
                historical.join(format!("{name}.gz")),
                encoder.finish().unwrap(),
            )
            .unwrap();
            fs::remove_file(path).unwrap();
        }
        let mut library = Library::new(&root).unwrap();
        for bytes in [&old, &current] {
            let LibraryResponse::Model { model } = library.execute(request(bytes)).unwrap() else {
                panic!()
            };
            assert_eq!(&model.bytes, bytes);
        }
        fs::write(historical.join("details.v1.json.gz"), b"not a gzip").unwrap();
        assert!(library.execute(request(&old)).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Requires an explicitly selected private Vault historical snapshot"]
    fn live_compressed_history_metadata_matches_registry_pin() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let pack = std::env::var("OPENRPG_HISTORY_PROBE_PACK").unwrap();
        let revision = std::env::var("OPENRPG_HISTORY_PROBE_REVISION").unwrap();
        let library = Library::new(Path::new(&root)).unwrap();
        let registry: Value = serde_json::from_slice(&library.read_registry().unwrap()).unwrap();
        let entry = registry["packs"][&pack]["history"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["revision"] == revision)
            .expect("historical revision absent");
        let directory = library
            .safe_relative(entry["path"].as_str().unwrap())
            .unwrap();
        let files = entry["files"].as_object().unwrap();
        let mut total = 0;
        for name in ["details.v1.json", "profiles.v1.json"] {
            assert!(
                !directory.join(name).exists(),
                "original still present: {name}"
            );
            let bytes = library
                .checked_historical_pack_file(&directory, files, name, &mut total)
                .unwrap();
            assert_eq!(sha256(&bytes), files[name]);
        }
        eprintln!("Verified both compressed historical metadata files against the registry");
    }

    #[test]
    fn private_export_keeps_historical_model_and_metadata() {
        let (root, old, current) = fixture();
        let mut library = Library::new(&root).unwrap();
        let pin = forge_core::bytes_sha256(&old);
        let exported = library
            .export_private_models(
                &[(vault_asset_id("demo.arbre-eclaire"), pin)],
                "2026-10-22",
                1024 * 1024,
            )
            .unwrap();
        let asset = &exported.catalog.assets[0];
        assert_eq!(exported.files[&asset.payload.path], old);
        assert_ne!(exported.files[&asset.payload.path], current);
        let proof: Value =
            serde_json::from_slice(&exported.files[&asset.provenance.evidence]).unwrap();
        assert_eq!(proof["source_catalog_entry"]["sha256"], pin.to_string());
        assert!(
            proof["metadata"]["source_catalog"]
                .as_str()
                .unwrap()
                .contains("old")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn corrupted_historical_snapshot_and_payload_are_refused() {
        let (root, old, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        fs::write(root.join("normalized/demo/old/models/a.glb"), b"changed").unwrap();
        assert!(
            library
                .execute(request(&old))
                .unwrap_err()
                .contains("empreinte")
        );
        fs::write(root.join("metadata/rev/demo/old/details.v1.json"), b"{}").unwrap();
        assert!(library.execute(request(&old)).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn historical_escape_and_unbounded_history_are_refused() {
        let (root, old, _) = fixture();
        let path = root.join("metadata/asset-import-registry.v1.json");
        let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let mut registry = original.clone();
        registry["packs"]["demo"]["history"][0]["path"] = "../outside".into();
        fs::write(&path, serde_json::to_vec(&registry).unwrap()).unwrap();
        assert!(Library::new(&root).unwrap().execute(request(&old)).is_err());
        let mut registry = original;
        let pointer = registry["packs"]["demo"]["history"][0].clone();
        registry["packs"]["demo"]["history"] = Value::Array(vec![pointer; 257]);
        fs::write(&path, serde_json::to_vec(&registry).unwrap()).unwrap();
        assert!(
            Library::new(&root)
                .unwrap()
                .execute(request(&old))
                .unwrap_err()
                .contains("trop de révisions")
        );
        fs::remove_dir_all(root).unwrap();
    }
}
