use forge_core::{AreaId, AssetId, ContentHash, ModuleId, bytes_sha256};
#[path = "module_package/fish.rs"]
mod fish_contracts;
#[path = "module_package/objects.rs"]
mod object_contracts;
#[path = "module_package/ocean.rs"]
mod ocean_contracts;
#[path = "module_package/placement_companions.rs"]
mod placement_companion_contracts;
#[path = "module_package/terrain.rs"]
mod terrain_contracts;
use forge_project::{
    authoring::new_terrain,
    module_package::{
        MAX_MODULE_FILE_BYTES, MAX_MODULE_MANIFEST_BYTES, MODULE_PACKAGE_SCHEMA,
        MODULE_PACKAGE_VERSION, ModuleAsset, ModuleCompatibility, ModuleFile, ModuleFileRole,
        ModulePackageError, ModulePackageManifest, ModuleProvenance, ModuleRights, ModuleZone,
    },
    terrain_edit::TerrainEditSession,
    zone_authoring::{GeneratorStamp, migration::ZoneMigrationProposal, session::ZoneEditSession},
};

fn fixture(key: &str) -> (ModulePackageManifest, Vec<u8>) {
    let terrain = new_terrain(&format!("project-{key}"), key, "Test zone").unwrap();
    let project_id = terrain.project_id;
    let area_id = terrain.area_id;
    let terrain_hash = terrain.content_hash().unwrap();
    let legacy = TerrainEditSession::new(terrain).unwrap();
    let zone = ZoneEditSession::from_migration(
        ZoneMigrationProposal::prepare(
            &legacy.archive_bytes().unwrap(),
            terrain_hash,
            GeneratorStamp {
                name: "package-test".into(),
                version: "1".into(),
                inputs_hash: terrain_hash,
            },
            None,
        )
        .unwrap(),
    )
    .unwrap();
    let archive = zone.archive_bytes().unwrap();
    let archive_sha256 = bytes_sha256(&archive);
    let asset_id = AssetId::deterministic(format!("asset-{key}"));
    let asset_hash = bytes_sha256(b"asset payload");
    (
        ModulePackageManifest {
            terrain_surfaces: Vec::new(),
            ocean_inputs: Vec::new(),
            local_light_packages: Vec::new(),
            historical_models: Vec::new(),
            placement_companions: Vec::new(),
            environments: Vec::new(),
            objects: Vec::new(),
            scanned_debris: Vec::new(),
            source_stalls: Vec::new(),
            fish_profiles: Vec::new(),
            vegetation: Vec::new(),
            creator: None,
            passages: Vec::new(),
            schema: MODULE_PACKAGE_SCHEMA.into(),
            version: MODULE_PACKAGE_VERSION,
            project_id,
            module_id: ModuleId::deterministic(key),
            name: "ÃŽle de test".into(),
            module_version: "1.0.0".into(),
            compatibility: ModuleCompatibility {
                engine_version: "0.1.0".into(),
                module_api_version: 1,
            },
            provenance: ModuleProvenance {
                publisher: "Forge test author".into(),
                source: "authored fixture".into(),
                source_revision: "fixture-1".into(),
                rights: ModuleRights::PrivateLocalOnly,
                license_paths: vec!["licenses/module.txt".into()],
                proof_paths: vec!["provenance/source.json".into()],
                credits_path: "credits.txt".into(),
            },
            asset_catalog_path: "assets/catalog.json".into(),
            files: vec![
                ModuleFile {
                    path: "zones/start.json".into(),
                    bytes: archive.len() as u64,
                    sha256: archive_sha256,
                    role: ModuleFileRole::ZoneArchive,
                },
                file("assets/catalog.json", ModuleFileRole::AssetCatalog),
                ModuleFile {
                    path: "assets/object.glb".into(),
                    bytes: 13,
                    sha256: asset_hash,
                    role: ModuleFileRole::Asset,
                },
                file("licenses/module.txt", ModuleFileRole::License),
                file("provenance/source.json", ModuleFileRole::Provenance),
                file("credits.txt", ModuleFileRole::Credits),
            ],
            zones: vec![ModuleZone {
                area_id,
                archive_path: "zones/start.json".into(),
                archive_sha256,
                head_hash: zone.head().content_hash().unwrap(),
                gameplay_sha256: None,
                source_blobs: Vec::new(),
            }],
            assets: vec![ModuleAsset {
                asset_id,
                file_path: "assets/object.glb".into(),
                sha256: asset_hash,
                dependencies: Vec::new(),
            }],
            gameplay_visuals: Vec::new(),
        },
        archive,
    )
}

fn file(path: &str, role: ModuleFileRole) -> ModuleFile {
    ModuleFile {
        path: path.into(),
        bytes: 1,
        sha256: bytes_sha256(b"x"),
        role,
    }
}

#[test]
fn two_independent_modules_roundtrip_without_an_engine_or_filesystem() {
    let (first, archive) = fixture("harbor");
    let (second, second_archive) = fixture("mountain");
    assert_ne!(first.module_id, second.module_id);
    assert_ne!(first.zones[0].area_id, second.zones[0].area_id);
    for (manifest, bytes) in [(first, archive), (second, second_archive)] {
        manifest.validate().unwrap();
        manifest
            .validate_zone_archive(manifest.zones[0].area_id, &bytes)
            .unwrap();
        let encoded = manifest.to_bytes().unwrap();
        let decoded = ModulePackageManifest::from_bytes(&encoded).unwrap();
        assert_eq!(decoded, manifest);
        assert_eq!(
            decoded.content_hash().unwrap(),
            manifest.content_hash().unwrap()
        );
    }
}

#[test]
fn unsupported_module_api_is_refused_before_serialization_or_admission() {
    let (manifest, _) = fixture("api-boundary");
    let mut current = manifest.clone();
    current.compatibility.module_api_version =
        forge_project::module_package::MAX_SUPPORTED_MODULE_API_VERSION;
    let bytes = current.to_bytes().unwrap();
    assert_eq!(ModulePackageManifest::from_bytes(&bytes).unwrap(), current);

    for api in [
        0,
        forge_project::module_package::MAX_SUPPORTED_MODULE_API_VERSION + 1,
    ] {
        let mut invalid = current.clone();
        invalid.compatibility.module_api_version = api;
        assert!(matches!(
            invalid.validate(),
            Err(ModulePackageError::Compatibility)
        ));
        assert!(matches!(
            invalid.to_bytes(),
            Err(ModulePackageError::Compatibility)
        ));
        // Encode the invalid wire value without using the validating writer.
        let wire = serde_json::to_vec(&invalid).unwrap();
        assert!(matches!(
            ModulePackageManifest::from_bytes(&wire),
            Err(ModulePackageError::Compatibility)
        ));
    }
}

#[test]
fn old_future_and_unknown_field_manifests_are_refused() {
    let (manifest, _) = fixture("versions");
    for version in [1, 3, u32::MAX] {
        let mut changed = manifest.clone();
        changed.version = version;
        assert!(matches!(
            changed.validate(),
            Err(ModulePackageError::Schema)
        ));
    }
    let mut changed = serde_json::to_value(&manifest).unwrap();
    changed["native_entrypoint"] = serde_json::json!("evil.dll");
    assert!(matches!(
        ModulePackageManifest::from_bytes(&serde_json::to_vec(&changed).unwrap()),
        Err(ModulePackageError::Json(_))
    ));
}

#[test]
fn paths_are_portable_and_cannot_alias_the_transport_manifest() {
    let (manifest, _) = fixture("paths");
    for path in [
        "../zone.json",
        "/zone.json",
        "C:/zone.json",
        "a\\b.json",
        "a//b.json",
        "a/./b.json",
        "a/NUL.json",
        "a/COM1.txt",
        "a/file. ",
        "MODULE.JSON",
        "a/evil.dll",
        "a/run.exe",
        "a/script.ps1",
        "a/script.cmd",
    ] {
        let mut changed = manifest.clone();
        changed.files[0].path = path.into();
        assert!(
            matches!(changed.validate(), Err(ModulePackageError::Path(_))),
            "{path}"
        );
    }
}

#[test]
fn duplicate_case_paths_parent_conflicts_and_zone_ids_are_refused() {
    let (manifest, _) = fixture("duplicates");
    let mut changed = manifest.clone();
    changed
        .files
        .push(file("ASSETS/OBJECT.GLB", ModuleFileRole::Asset));
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Duplicate)
    ));
    let mut changed = manifest.clone();
    changed.files.push(file("assets", ModuleFileRole::Asset));
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Duplicate)
    ));
    let mut changed = manifest;
    changed.zones.push(changed.zones[0].clone());
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Duplicate)
    ));
}

#[test]
fn quotas_are_checked_before_an_archive_or_asset_is_read() {
    let (manifest, _) = fixture("quotas");
    let mut changed = manifest;
    changed.files[0].bytes = MAX_MODULE_FILE_BYTES + 1;
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Limit(_))
    ));
    assert!(matches!(
        ModulePackageManifest::from_bytes(&vec![b' '; MAX_MODULE_MANIFEST_BYTES + 1]),
        Err(ModulePackageError::Limit(_))
    ));
}

#[test]
fn compatibility_requires_both_exact_engine_and_module_api() {
    let (manifest, _) = fixture("compatibility");
    manifest.check_compatibility("0.1.0", 1).unwrap();
    for (engine, api) in [("0.2.0", 1), ("0.1.0", 2), ("", 0)] {
        assert!(matches!(
            manifest.check_compatibility(engine, api),
            Err(ModulePackageError::Compatibility)
        ));
    }
}

#[test]
fn asset_dependencies_and_payload_pins_are_closed() {
    let (manifest, _) = fixture("dependencies");
    let mut changed = manifest.clone();
    changed.assets[0]
        .dependencies
        .push(AssetId::deterministic("absent"));
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Reference(_))
    ));
    let mut changed = manifest.clone();
    let same_id = changed.assets[0].asset_id;
    changed.assets[0].dependencies.push(same_id);
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Reference(_))
    ));
    let mut changed = manifest.clone();
    changed.assets[0].sha256 = ContentHash::from_bytes([0; 32]);
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Reference(_))
    ));
    let mut changed = manifest;
    changed.asset_catalog_path = "assets/absent.json".into();
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Reference(_))
    ));
}

#[test]
fn actual_inventory_rejects_missing_extra_changed_or_duplicate_payloads() {
    let (manifest, _) = fixture("inventory");
    let mut reordered = manifest.files.clone();
    reordered.reverse();
    manifest.validate_inventory(&reordered).unwrap();
    let mut variants = Vec::new();
    variants.push(manifest.files[1..].to_vec());
    let mut extra = manifest.files.clone();
    extra.push(file("unlisted.txt", ModuleFileRole::Provenance));
    variants.push(extra);
    let mut changed = manifest.files.clone();
    changed[0].sha256 = bytes_sha256(b"changed");
    variants.push(changed);
    let mut duplicate = manifest.files.clone();
    duplicate.push(duplicate[0].clone());
    variants.push(duplicate);
    for actual in variants {
        assert!(matches!(
            manifest.validate_inventory(&actual),
            Err(ModulePackageError::Inventory)
        ));
    }
}

#[test]
fn zone_archive_bytes_and_domain_identity_must_match_the_manifest() {
    let (manifest, archive) = fixture("identity");
    let area = manifest.zones[0].area_id;
    let mut changed = manifest.clone();
    changed.project_id = forge_core::ProjectId::deterministic("wrong-project");
    assert!(matches!(
        changed.validate_zone_archive(area, &archive),
        Err(ModulePackageError::Archive(_))
    ));
    let mut changed = manifest.clone();
    changed.zones[0].head_hash = bytes_sha256(b"wrong-head");
    assert!(matches!(
        changed.validate_zone_archive(area, &archive),
        Err(ModulePackageError::Archive(_))
    ));
    assert!(matches!(
        manifest.validate_zone_archive(AreaId::deterministic("absent"), &archive),
        Err(ModulePackageError::Archive(_))
    ));
    let mut tampered = archive;
    tampered.push(b' ');
    assert!(matches!(
        manifest.validate_zone_archive(area, &tampered),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn provenance_and_credits_are_required_payload_references() {
    let (manifest, _) = fixture("provenance");
    let mut changed = manifest.clone();
    changed.provenance.license_paths.clear();
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Reference(_))
    ));
    let mut changed = manifest.clone();
    changed.provenance.credits_path = "missing.txt".into();
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Reference(_))
    ));
    let mut changed = manifest;
    changed.provenance.source_revision = " ".into();
    assert!(matches!(
        changed.validate(),
        Err(ModulePackageError::Text(_))
    ));
}

fn repin_archive(manifest: &mut ModulePackageManifest, zone: &ZoneEditSession) -> Vec<u8> {
    let archive = zone.archive_bytes().unwrap();
    let hash = bytes_sha256(&archive);
    manifest.zones[0].archive_sha256 = hash;
    manifest.zones[0].head_hash = zone.head().content_hash().unwrap();
    manifest.zones[0].gameplay_sha256 = zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .map(forge_core::canonical_json_sha256)
        .transpose()
        .unwrap();
    let file = manifest
        .files
        .iter_mut()
        .find(|file| file.role == ModuleFileRole::ZoneArchive)
        .unwrap();
    file.bytes = archive.len() as u64;
    file.sha256 = hash;
    archive
}

#[test]
fn gameplay_module_identity_is_checked_inside_the_canonical_archive() {
    let (mut manifest, archive) = fixture("gameplay");
    let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let player = forge_core::EntityId::deterministic("package-player");
    let gameplay: forge_gameplay::GameplayDocument = serde_json::from_value(serde_json::json!({
        "schema": "forge.gameplay", "version": 1,
        "module_id": manifest.module_id, "area_id": manifest.zones[0].area_id,
        "profile": {
            "id": "forge.gate3-minimal", "version": 1,
            "interaction_range_m": 3.0, "attack_range_m": 2.0,
            "attack_damage": 20, "attack_stamina_cost": 5, "max_stamina": 100,
            "max_action_receipts": 512, "max_events_per_tick": 128
        },
        "player": player,
        "actors": [{
            "id": player, "name": "Player", "role": "player",
            "position": {"x": 0.0, "y": 0.0, "z": 0.0},
            "max_vitality": 100, "protection": 0, "inventory_capacity": 12,
            "dialogue": null, "patrol": [], "flees_danger": false
        }],
        "items": [], "objects": [], "places": [], "dialogues": [], "quests": []
    }))
    .unwrap();
    let request = zone
        .head()
        .prepare_gameplay(
            Some(gameplay),
            forge_core::CommandId::deterministic("package-gameplay"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let archive = repin_archive(&mut manifest, &zone);
    manifest
        .validate_zone_archive(manifest.zones[0].area_id, &archive)
        .unwrap();
    manifest.module_id = ModuleId::deterministic("another-module");
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn authored_placement_requires_the_same_asset_id_and_payload_pin() {
    let (mut manifest, archive) = fixture("placement");
    let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let mut corrections = zone.head().corrections.clone();
    corrections.placements = Some(vec![
        forge_project::zone_authoring::placements::ManualPlacement {
            local_lights: None,
            id: forge_core::EntityId::deterministic("package-placement"),
            name: "Authored object".into(),
            asset_id: manifest.assets[0].asset_id,
            asset_hash: manifest.assets[0].sha256,
            physics: None,
            particles: None,
            transform: forge_core::Transform::IDENTITY,
            locked: true,
        },
    ]);
    zone.execute(&forge_project::zone_authoring::session::ZoneRequest {
        command_id: forge_core::CommandId::deterministic("insert-placement"),
        expected_hash: zone.head().content_hash().unwrap(),
        expected_revision: zone.head().revision,
        action: forge_project::zone_authoring::session::ZoneAction::edit(corrections),
    })
    .unwrap();
    let archive = repin_archive(&mut manifest, &zone);
    manifest
        .validate_zone_archive(manifest.zones[0].area_id, &archive)
        .unwrap();
    manifest.assets[0].asset_id = AssetId::deterministic("different-asset");
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn cyclic_dependencies_and_orphan_payload_files_are_refused() {
    let (mut manifest, _) = fixture("cycle");
    let first_id = manifest.assets[0].asset_id;
    let second_id = AssetId::deterministic("cycle-second");
    let second_file = file("assets/second.png", ModuleFileRole::Asset);
    manifest.assets[0].dependencies = vec![second_id];
    manifest.assets.push(ModuleAsset {
        asset_id: second_id,
        file_path: second_file.path.clone(),
        sha256: second_file.sha256,
        dependencies: vec![first_id],
    });
    manifest.files.push(second_file);
    assert!(matches!(
        manifest.validate(),
        Err(ModulePackageError::Reference(_))
    ));
    manifest.assets[1].dependencies.clear();
    manifest.validate().unwrap();
    manifest
        .files
        .push(file("orphan.bin", ModuleFileRole::SourceBlob));
    assert!(matches!(
        manifest.validate(),
        Err(ModulePackageError::Reference(_))
    ));
}

#[test]
fn zone_blob_references_must_match_its_canonical_source_documents() {
    let (mut manifest, archive) = fixture("blob-closure");
    let extra_blob = file("sources/not-used.bin", ModuleFileRole::SourceBlob);
    manifest.zones[0].source_blobs.push(extra_blob.sha256);
    manifest.files.push(extra_blob);
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn unicode_filename_aliases_are_refused_but_display_names_remain_unicode() {
    let (manifest, _) = fixture("portable-names");
    assert_eq!(manifest.name, "ÃŽle de test");
    manifest.validate().unwrap();
    for path in ["assets/Ïƒ.glb", "assets/Ï‚.glb", "assets/maison-Ã©.glb"] {
        let mut changed = manifest.clone();
        changed.assets[0].file_path = path.into();
        changed
            .files
            .iter_mut()
            .find(|file| file.role == ModuleFileRole::Asset)
            .unwrap()
            .path = path.into();
        assert!(
            matches!(changed.validate(), Err(ModulePackageError::Path(_))),
            "{path}"
        );
    }
    let mut aliases = manifest;
    aliases.assets[0].file_path = "assets/Ïƒ.glb".into();
    aliases
        .files
        .iter_mut()
        .find(|file| file.role == ModuleFileRole::Asset)
        .unwrap()
        .path = "assets/Ïƒ.glb".into();
    let mut second = aliases.assets[0].clone();
    second.asset_id = AssetId::deterministic("final-sigma-alias");
    second.file_path = "assets/Ï‚.glb".into();
    let mut second_file = aliases
        .files
        .iter()
        .find(|file| file.role == ModuleFileRole::Asset)
        .unwrap()
        .clone();
    second_file.path = second.file_path.clone();
    aliases.assets.push(second);
    aliases.files.push(second_file);
    assert!(matches!(
        aliases.validate(),
        Err(ModulePackageError::Path(_))
    ));
}

fn vegetation_package(
    key: &str,
    imported: bool,
) -> (
    ModulePackageManifest,
    ZoneEditSession,
    forge_project::VegetationLayerId,
    ContentHash,
) {
    use forge_project::imported_vegetation::{
        ImportedInstanceEncoding, ImportedVegetationBlock, ImportedVegetationSource,
    };
    let (mut manifest, archive) = fixture(key);
    let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let mut vegetation = forge_project::VegetationDocument::from_json(include_str!(
        "../../../examples/visual_valley/vegetation.v1.json"
    ))
    .unwrap();
    vegetation.project_id = manifest.project_id;
    vegetation.area_id = manifest.zones[0].area_id;
    vegetation.extent_m.size_x_m = zone.head().base.terrain.extent_m.size_x_m;
    vegetation.extent_m.size_z_m = zone.head().base.terrain.extent_m.size_z_m;
    vegetation
        .layers
        .retain(|layer| layer.kind == forge_project::VegetationKind::Tree);
    vegetation.layers.truncate(1);
    vegetation.layers[0].material_filter = None;
    vegetation.layers[0].density_mask = None;
    vegetation.exclusions.clear();
    let layer_id = vegetation.layers[0].id.clone();
    let source_key = bytes_sha256(b"governed-imported-instance");
    if imported {
        let mut blob = source_key.as_bytes().to_vec();
        for value in [0.0_f64, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0] {
            blob.extend_from_slice(&value.to_le_bytes());
        }
        let blob_hash = bytes_sha256(&blob);
        vegetation.schema_version = 2;
        vegetation.imported_source = Some(ImportedVegetationSource {
            grass: None,
            schema: "forge.imported-vegetation".into(),
            version: 1,
            blocks: vec![ImportedVegetationBlock {
                layer_id: layer_id.to_string(),
                prototype_key: "unresolved_source_tree".into(),
                count: 1,
                encoding: ImportedInstanceEncoding::TransformF64LeV1,
                instances_sha256: blob_hash,
                parameter_names: Vec::new(),
            }],
        });
        manifest.files.push(ModuleFile {
            path: "sources/trees.bin".into(),
            bytes: blob.len() as u64,
            sha256: blob_hash,
            role: ModuleFileRole::SourceBlob,
        });
        manifest.zones[0].source_blobs = vec![blob_hash];
    }
    let mut base = zone.head().base.clone();
    base.vegetation = Some(vegetation);
    let request = zone
        .head()
        .prepare_regeneration(
            base,
            forge_core::CommandId::deterministic(format!("package-vegetation-{key}")),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    (manifest, zone, layer_id, source_key)
}

#[test]
fn unresolved_species_catalogs_are_refused_after_canonical_archive_validation() {
    use forge_project::zone_authoring::species::SpeciesReference;
    let (mut manifest, mut zone, layer_id, _) = vegetation_package("species-gap", false);
    let request = zone
        .head()
        .prepare_species(
            layer_id.clone(),
            Some(vec![SpeciesReference {
                catalog_sha256: bytes_sha256(b"catalog-not-in-module"),
                source_layer_id: layer_id,
                asset_id: "unresolved-source-tree".into(),
            }]),
            forge_core::CommandId::deterministic("package-species-gap"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let archive = repin_archive(&mut manifest, &zone);
    ZoneEditSession::from_archive_bytes(&archive).unwrap();
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

fn api3_vegetation(imported: bool) -> (ModulePackageManifest, Vec<u8>) {
    use forge_project::module_package::{
        MODULE_VEGETATION_API_VERSION, ModuleFilePin, ModuleVegetationBinding,
        ModuleVegetationSource,
    };
    let (mut module, mut zone, layer, _) = vegetation_package("api3-vegetation", imported);
    module.compatibility.module_api_version = MODULE_VEGETATION_API_VERSION;
    let mut sources = Vec::new();
    let pin = |path: &str| ModuleFilePin {
        path: path.into(),
        sha256: bytes_sha256(b"x"),
    };
    if imported {
        module
            .files
            .push(file("plants/index.json", ModuleFileRole::Vegetation));
        module
            .files
            .push(file("plants/data.bin", ModuleFileRole::Vegetation));
        sources.push(ModuleVegetationSource::ImportedPrototypes {
            index: pin("plants/index.json"),
            resources: vec![pin("plants/data.bin"), pin("licenses/module.txt")],
        });
    } else {
        module
            .files
            .push(file("plants/catalog.json", ModuleFileRole::Vegetation));
        module
            .files
            .push(file("plants/kit.json", ModuleFileRole::Vegetation));
        let request = zone
            .head()
            .prepare_species(
                layer.clone(),
                Some(vec![
                    forge_project::zone_authoring::species::SpeciesReference {
                        catalog_sha256: bytes_sha256(b"x"),
                        source_layer_id: layer,
                        asset_id: "governed-tree".into(),
                    },
                ]),
                forge_core::CommandId::deterministic("api3-species"),
            )
            .unwrap();
        zone.execute(&request).unwrap();
        sources.push(ModuleVegetationSource::GovernedSpecies {
            catalogs: vec![pin("plants/catalog.json")],
            asset_kit: pin("plants/kit.json"),
        });
    }
    module.vegetation.push(ModuleVegetationBinding {
        area_id: module.zones[0].area_id,
        vegetation_sha256: zone
            .head()
            .effective()
            .unwrap()
            .1
            .unwrap()
            .content_hash()
            .unwrap(),
        sources,
    });
    let archive = repin_archive(&mut module, &zone);
    (module, archive)
}

#[test]
fn api3_closes_vegetation_references_without_claiming_payload_or_renderer_validation() {
    for imported in [false, true] {
        let (module, archive) = api3_vegetation(imported);
        module.validate().unwrap();
        module
            .validate_zone_archive(module.zones[0].area_id, &archive)
            .unwrap();
        assert_eq!(
            ModulePackageManifest::from_bytes(&module.to_bytes().unwrap()).unwrap(),
            module
        );
        for api in [1, 2] {
            let mut old = module.clone();
            old.compatibility.module_api_version = api;
            assert!(old.validate().is_err());
        }
        let mut stale = module.clone();
        stale.vegetation[0].vegetation_sha256 = bytes_sha256(b"changed-head");
        assert!(
            stale
                .validate_zone_archive(stale.zones[0].area_id, &archive)
                .is_err()
        );
        let mut orphan = module.clone();
        orphan.vegetation[0].area_id = AreaId::deterministic("orphan-vegetation");
        assert!(orphan.validate().is_err());
        let mut duplicate = module.clone();
        duplicate.vegetation.push(duplicate.vegetation[0].clone());
        assert!(duplicate.validate().is_err());
    }
}

#[test]
fn legacy_apis_keep_their_serialization_and_refuse_even_an_empty_new_field() {
    let (mut module, _) = fixture("legacy-vegetation-field");
    for api in [1, 2] {
        module.compatibility.module_api_version = api;
        let original = module.to_bytes().unwrap();
        let mut wire: serde_json::Value = serde_json::from_slice(&original).unwrap();
        assert!(wire.get("vegetation").is_none());
        assert_eq!(
            ModulePackageManifest::from_bytes(&original).unwrap(),
            module
        );
        wire["vegetation"] = serde_json::json!([]);
        assert!(matches!(
            ModulePackageManifest::from_bytes(&serde_json::to_vec(&wire).unwrap()),
            Err(ModulePackageError::Compatibility)
        ));
    }
}

#[test]
fn vegetation_companion_roles_hashes_orphans_and_byte_budget_are_enforced() {
    let (module, archive) = api3_vegetation(false);
    for kind in 0..5 {
        let mut changed = module.clone();
        let declared = changed
            .files
            .iter_mut()
            .find(|file| file.path == "plants/catalog.json")
            .unwrap();
        match kind {
            0 => declared.sha256 = bytes_sha256(b"changed"),
            1 => declared.role = ModuleFileRole::License,
            2 => {
                declared.bytes =
                    forge_project::module_package::vegetation::MAX_MODULE_VEGETATION_BYTES + 1;
            }
            3 => changed.vegetation.clear(),
            4 => changed
                .files
                .push(file("plants/unused.bin", ModuleFileRole::Vegetation)),
            _ => unreachable!(),
        }
        assert!(changed.validate().is_err());
    }
    let mut missing = module.clone();
    missing.vegetation[0].sources.clear();
    assert!(missing.validate().is_err());
    let mut foreign = module;
    let forge_project::module_package::ModuleVegetationSource::GovernedSpecies { catalogs, .. } =
        &mut foreign.vegetation[0].sources[0]
    else {
        unreachable!()
    };
    catalogs[0].sha256 = bytes_sha256(b"different-catalog");
    assert!(
        foreign
            .validate_zone_archive(foreign.zones[0].area_id, &archive)
            .is_err()
    );
}

#[test]
fn declared_shared_vegetation_files_are_charged_once_across_two_authored_areas() {
    use forge_project::module_package::vegetation::MAX_MODULE_VEGETATION_BYTES;
    let (mut module, first_archive) = api3_vegetation(false);
    let first = ZoneEditSession::from_archive_bytes(&first_archive).unwrap();
    let second_area = AreaId::deterministic("shared-vegetation-second-area");
    let mut terrain = first.head().base.terrain.clone();
    terrain.area_id = second_area;
    let mut second = ZoneEditSession::from_initial_terrain(terrain).unwrap();
    let mut base = second.head().base.clone();
    let mut vegetation = first.head().base.vegetation.clone().unwrap();
    vegetation.area_id = second_area;
    base.vegetation = Some(vegetation);
    let request = second
        .head()
        .prepare_regeneration(
            base,
            forge_core::CommandId::deterministic("shared-vegetation-base"),
        )
        .unwrap();
    second.execute(&request).unwrap();
    let selected = &first.head().corrections.species.as_ref().unwrap()[0];
    let request = second
        .head()
        .prepare_species(
            selected.layer_id.clone(),
            Some(selected.prototypes.clone()),
            forge_core::CommandId::deterministic("shared-vegetation-species"),
        )
        .unwrap();
    second.execute(&request).unwrap();
    let archive = second.archive_bytes().unwrap();
    module.zones.push(ModuleZone {
        area_id: second_area,
        archive_path: "zones/second.json".into(),
        archive_sha256: bytes_sha256(&archive),
        head_hash: second.head().content_hash().unwrap(),
        gameplay_sha256: None,
        source_blobs: Vec::new(),
    });
    module.files.push(ModuleFile {
        path: "zones/second.json".into(),
        bytes: archive.len() as u64,
        sha256: bytes_sha256(&archive),
        role: ModuleFileRole::ZoneArchive,
    });
    let mut binding = module.vegetation[0].clone();
    binding.area_id = second_area;
    binding.vegetation_sha256 = second
        .head()
        .effective()
        .unwrap()
        .1
        .unwrap()
        .content_hash()
        .unwrap();
    module.vegetation.push(binding);
    // Exercise declared-byte accounting, not payload decoding: no large file is produced.
    for file in module
        .files
        .iter_mut()
        .filter(|file| file.role == ModuleFileRole::Vegetation)
    {
        file.bytes = MAX_MODULE_VEGETATION_BYTES / 2;
    }
    module.validate().unwrap();
    module
        .validate_zone_archive(first.head().base.terrain.area_id, &first_archive)
        .unwrap();
    module.validate_zone_archive(second_area, &archive).unwrap();
}

#[test]
fn source_object_copy_cannot_hide_an_unresolved_light_package() {
    use forge_project::zone_authoring::{
        placements::{LocalLightAnchor, LocalLightPackageReference, ManualPlacement},
        session::{ZoneAction, ZoneRequest},
        source_objects::{SourceObjectEdit, SourceObjectState},
    };
    let (mut manifest, archive) = fixture("source-copy-light-gap");
    let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let source = ManualPlacement {
        id: forge_core::EntityId::deterministic("source-without-light"),
        name: "Source object".into(),
        asset_id: manifest.assets[0].asset_id,
        asset_hash: manifest.assets[0].sha256,
        physics: None,
        particles: None,
        local_lights: None,
        transform: forge_core::Transform::IDENTITY,
        locked: false,
    };
    let mut copy = source.clone();
    copy.id = forge_core::EntityId::deterministic("copy-with-light");
    copy.local_lights = Some(Box::new(LocalLightPackageReference {
        schema_version: 1,
        carrier_sha256: source.asset_hash,
        manifest_sha256: bytes_sha256(b"missing-copy-light-manifest"),
        descriptor_sha256: bytes_sha256(b"missing-copy-light-descriptor"),
        light_ids: vec![bytes_sha256(b"copy-light")],
        anchors: vec![LocalLightAnchor {
            frame_id: "owner".into(),
            transform: forge_core::Transform::IDENTITY,
        }],
    }));
    let mut corrections = zone.head().corrections.clone();
    corrections.source_object_edits = Some(vec![SourceObjectEdit {
        source,
        state: SourceObjectState::Removed,
        copies: vec![copy],
    }]);
    zone.execute(&ZoneRequest {
        command_id: forge_core::CommandId::deterministic("insert-copy-light"),
        expected_hash: zone.head().content_hash().unwrap(),
        expected_revision: zone.head().revision,
        action: ZoneAction::edit(corrections),
    })
    .unwrap();
    let archive = repin_archive(&mut manifest, &zone);
    manifest.validate().unwrap();
    let error = manifest
        .validate_zone_archive(manifest.zones[0].area_id, &archive)
        .unwrap_err();
    assert!(error.to_string().contains("local-light companion"));
}

#[test]
fn private_history_models_preserve_old_pins_without_substituting_the_playable_model() {
    use forge_project::{
        module_package::{
            MODULE_HISTORICAL_MODELS_API_VERSION, ModuleFilePin, ModuleHistoricalModel,
        },
        zone_authoring::{
            placements::ManualPlacement,
            session::{ZoneAction, ZoneRequest},
        },
    };
    let (mut manifest, archive) = fixture("historical-model-revision");
    let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let older = bytes_sha256(b"older model");
    let active = manifest.assets[0].sha256;
    let asset_id = manifest.assets[0].asset_id;
    manifest.compatibility.module_api_version = MODULE_HISTORICAL_MODELS_API_VERSION;
    let historical = ModuleFilePin {
        path: "history/older.glb".into(),
        sha256: older,
    };
    manifest.files.push(ModuleFile {
        path: historical.path.clone(),
        bytes: 11,
        sha256: older,
        role: ModuleFileRole::HistoricalModel,
    });
    manifest.historical_models.push(ModuleHistoricalModel {
        asset_id,
        payload: historical,
        license_path: manifest.provenance.license_paths[0].clone(),
        static_triangle_meshes: true,
    });
    for (index, pin) in [older, active].into_iter().enumerate() {
        let mut corrections = zone.head().corrections.clone();
        corrections.placements = Some(vec![ManualPlacement {
            id: forge_core::EntityId::deterministic("same placement"),
            name: "Historical model".into(),
            asset_id,
            asset_hash: pin,
            physics: None,
            particles: None,
            local_lights: None,
            transform: forge_core::Transform::IDENTITY,
            locked: false,
        }]);
        zone.execute(&ZoneRequest {
            command_id: forge_core::CommandId::deterministic(format!("model revision {index}")),
            expected_hash: zone.head().content_hash().unwrap(),
            expected_revision: zone.head().revision,
            action: ZoneAction::edit(corrections),
        })
        .unwrap();
        if index == 0 {
            let archive = repin_archive(&mut manifest, &zone);
            assert!(
                manifest
                    .validate_zone_archive(manifest.zones[0].area_id, &archive)
                    .is_err()
            );
        }
    }
    let archive = repin_archive(&mut manifest, &zone);
    let restored = ModulePackageManifest::from_bytes(&manifest.to_bytes().unwrap()).unwrap();
    restored
        .validate_zone_archive(restored.zones[0].area_id, &archive)
        .unwrap();
    let mut missing = restored.clone();
    missing.historical_models.clear();
    missing
        .files
        .retain(|file| file.role != ModuleFileRole::HistoricalModel);
    assert!(
        missing
            .validate_zone_archive(missing.zones[0].area_id, &archive)
            .is_err()
    );
    let mut public = restored;
    public.provenance.rights = ModuleRights::Redistributable;
    assert!(matches!(
        public.validate(),
        Err(ModulePackageError::Compatibility)
    ));
}

#[test]
fn unresolved_placement_companions_are_refused_on_authored_assets() {
    use forge_project::zone_authoring::{
        placements::{
            LocalLightAnchor, LocalLightPackageReference, ManualPlacement,
            ParticlePackageReference, PhysicsPackageReference,
        },
        session::{ZoneAction, ZoneRequest},
    };
    for kind in 0..3 {
        let (mut manifest, archive) = fixture("annex-gap");
        let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
        let mut placement = ManualPlacement {
            local_lights: None,
            id: forge_core::EntityId::deterministic("package-annex"),
            name: "Object with unresolved companion package".into(),
            asset_id: manifest.assets[0].asset_id,
            asset_hash: manifest.assets[0].sha256,
            physics: None,
            particles: None,
            transform: forge_core::Transform::IDENTITY,
            locked: false,
        };
        if kind == 2 {
            placement.local_lights = Some(Box::new(LocalLightPackageReference {
                schema_version: 1,
                carrier_sha256: placement.asset_hash,
                manifest_sha256: bytes_sha256(b"absent-light-manifest"),
                descriptor_sha256: bytes_sha256(b"absent-light-descriptor"),
                light_ids: vec![bytes_sha256(b"emitter")],
                anchors: vec![LocalLightAnchor {
                    frame_id: "owner".into(),
                    transform: forge_core::Transform::IDENTITY,
                }],
            }));
        } else if kind == 1 {
            placement.particles = Some(Box::new(ParticlePackageReference {
                schema_version: 1,
                carrier_sha256: placement.asset_hash,
                manifest_sha256: bytes_sha256(b"absent-particle-manifest"),
                package_sha256: bytes_sha256(b"absent-particle-package"),
            }));
        } else {
            placement.physics = Some(Box::new(PhysicsPackageReference {
                schema_version: 1,
                carrier_sha256: placement.asset_hash,
                manifest_sha256: bytes_sha256(b"absent-physics-manifest"),
                package_sha256: bytes_sha256(b"absent-physics-package"),
            }));
        }
        let mut corrections = zone.head().corrections.clone();
        corrections.placements = Some(vec![placement]);
        zone.execute(&ZoneRequest {
            command_id: forge_core::CommandId::deterministic("package-annex-edit"),
            expected_hash: zone.head().content_hash().unwrap(),
            expected_revision: zone.head().revision,
            action: ZoneAction::edit(corrections),
        })
        .unwrap();
        let archive = repin_archive(&mut manifest, &zone);
        ZoneEditSession::from_archive_bytes(&archive).unwrap();
        manifest.validate().unwrap();
        let error = manifest
            .validate_zone_archive(manifest.zones[0].area_id, &archive)
            .unwrap_err();
        assert!(matches!(error, ModulePackageError::Archive(_)));
        let mut corrections = zone.head().corrections.clone();
        let placement = &mut corrections.placements.as_mut().unwrap()[0];
        match kind {
            0 => placement.physics = None,
            1 => placement.particles = None,
            _ => placement.local_lights = None,
        }
        zone.execute(&ZoneRequest {
            command_id: forge_core::CommandId::deterministic("remove-current-companion"),
            expected_hash: zone.head().content_hash().unwrap(),
            expected_revision: zone.head().revision,
            action: ZoneAction::edit(corrections),
        })
        .unwrap();
        let archive = repin_archive(&mut manifest, &zone);
        let error = manifest
            .validate_zone_archive(manifest.zones[0].area_id, &archive)
            .unwrap_err();
        assert!(error.to_string().contains(if kind == 2 {
            "local-light companion"
        } else {
            "physics and particle companion"
        }));
    }
}

#[test]
fn unresolved_imported_prototypes_are_refused_even_when_instance_blob_is_present() {
    let (mut manifest, zone, _, _) = vegetation_package("prototype-gap", true);
    let archive = repin_archive(&mut manifest, &zone);
    ZoneEditSession::from_archive_bytes(&archive).unwrap();
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn imported_plant_copies_cannot_hide_unresolved_source_asset_references() {
    use forge_project::zone_authoring::imported_plants::{
        ImportedPlantPlacement, ImportedPlantPlacementEdit,
    };
    let (mut manifest, mut zone, layer_id, source_key) = vegetation_package("plant-copy-gap", true);
    let request = zone
        .head()
        .prepare_imported_plant_placement(
            ImportedPlantPlacementEdit::Insert {
                placement: ImportedPlantPlacement {
                    id: forge_core::EntityId::deterministic("package-imported-copy"),
                    layer_id,
                    source_key,
                    translation_m: [1.0, 0.0, 1.0],
                    yaw_degrees: None,
                    scale_factor: None,
                },
            },
            forge_core::CommandId::deterministic("package-imported-copy-edit"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let archive = repin_archive(&mut manifest, &zone);
    ZoneEditSession::from_archive_bytes(&archive).unwrap();
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

fn visual_binding(
    manifest: &ModulePackageManifest,
) -> forge_project::module_gameplay_visuals::GameplayVisualBinding {
    forge_project::module_gameplay_visuals::GameplayVisualBinding {
        contact_anchor: None,
        animation: None,
        area_id: manifest.zones[0].area_id,
        entity_id: forge_core::EntityId::deterministic("manifest-visual-target"),
        asset: forge_project::module_gameplay_visuals::VisualAssetPin {
            asset_id: manifest.assets[0].asset_id,
            sha256: manifest.assets[0].sha256,
        },
        local_transform: forge_core::Transform::IDENTITY,
    }
}

#[test]
fn manifest_visual_catalog_references_require_a_declared_area_and_exact_asset_pin() {
    let (manifest, _) = fixture("visual-catalog");
    for absent_area in [false, true] {
        let mut changed = manifest.clone();
        let mut binding = visual_binding(&changed);
        if absent_area {
            binding.area_id = AreaId::deterministic("absent-visual-area");
        } else {
            binding.asset.sha256 = bytes_sha256(b"incorrect-visual-pin");
        }
        changed.gameplay_visuals.push(binding);
        assert!(matches!(
            changed.validate(),
            Err(ModulePackageError::Reference(_))
        ));
    }
}

#[test]
fn authored_visual_bindings_cannot_target_a_zone_without_gameplay() {
    let (mut manifest, archive) = fixture("visual-no-gameplay");
    let binding = visual_binding(&manifest);
    manifest.gameplay_visuals.push(binding);
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

fn visual_zone() -> (ModulePackageManifest, ZoneEditSession) {
    let (mut manifest, archive) = fixture("canonical-visuals");
    let mut zone = ZoneEditSession::from_archive_bytes(&archive).unwrap();
    let player = forge_core::EntityId::deterministic("canonical-visuals/player");
    let target = visual_binding(&manifest).entity_id;
    let document = serde_json::from_value(serde_json::json!({
        "schema":"forge.gameplay","version":1,
        "module_id":manifest.module_id,"area_id":manifest.zones[0].area_id,"player":player,
        "profile":{"id":"forge.gate3-minimal","version":1,"interaction_range_m":3.0,
            "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,
            "max_action_receipts":512,"max_events_per_tick":128},
        "actors":[
            {"id":player,"name":"Player","role":"player","position":{"x":0.0,"y":0.0,"z":0.0},
                "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false},
            {"id":target,"name":"Keeper","role":"friendly","position":{"x":0.0,"y":0.0,"z":0.0},
                "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}
        ],"items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
    })).unwrap();
    let request = zone
        .head()
        .prepare_gameplay(
            Some(document),
            forge_core::CommandId::deterministic("canonical-visuals/gameplay"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    repin_archive(&mut manifest, &zone);
    (manifest, zone)
}

#[test]
fn manifest_cannot_introduce_a_visual_absent_from_its_canonical_zone() {
    let (mut manifest, zone) = visual_zone();
    manifest.gameplay_visuals.push(visual_binding(&manifest));
    let archive = repin_archive(&mut manifest, &zone);
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn manifest_cannot_omit_or_retarget_a_canonical_gameplay_visual() {
    use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};
    let (mut manifest, mut zone) = visual_zone();
    let binding = visual_binding(&manifest);
    let mut corrections = zone.head().corrections.clone();
    corrections.gameplay_visuals = Some(vec![binding.clone()]);
    zone.execute(&ZoneRequest {
        command_id: forge_core::CommandId::deterministic("canonical-visuals/bind"),
        expected_revision: zone.head().revision,
        expected_hash: zone.head().content_hash().unwrap(),
        action: ZoneAction::edit(corrections),
    })
    .unwrap();
    manifest.gameplay_visuals = vec![binding];
    let archive = repin_archive(&mut manifest, &zone);
    manifest
        .validate_zone_archive(manifest.zones[0].area_id, &archive)
        .unwrap();
    let mut omitted = manifest.clone();
    omitted.gameplay_visuals.clear();
    assert!(matches!(
        omitted.validate_zone_archive(omitted.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
    manifest.gameplay_visuals[0].local_transform.translation_m.y = 2.0;
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &archive),
        Err(ModulePackageError::Archive(_))
    ));
}

#[test]
fn distinct_catalog_identities_may_reference_the_same_exact_payload_file() {
    let (mut manifest, archive) = fixture("shared-content-addressed-model");
    let file_count = manifest.files.len();
    let mut second_identity = manifest.assets[0].clone();
    second_identity.asset_id = AssetId::deterministic("second-semantic-identity-same-model");
    second_identity.dependencies = vec![manifest.assets[0].asset_id];
    manifest.assets.push(second_identity);
    manifest.validate().unwrap();
    assert_eq!(manifest.assets.len(), 2);
    assert_eq!(manifest.files.len(), file_count);
    manifest
        .validate_zone_archive(manifest.zones[0].area_id, &archive)
        .unwrap();
    let reopened = ModulePackageManifest::from_bytes(&manifest.to_bytes().unwrap()).unwrap();
    assert_eq!(reopened, manifest);
    let mut conflicting = manifest;
    conflicting.assets[1].sha256 = bytes_sha256(b"different revision under the same filename");
    assert!(conflicting.validate().is_err());
}

fn shared_creator_zone() -> (ModulePackageManifest, ZoneEditSession) {
    use forge_gameplay::{CreatorSurface, ModuleCreatorProfile};
    let (mut manifest, mut zone) = visual_zone();
    let document = zone.head().corrections.gameplay.as_deref().unwrap();
    let definition = ModuleCreatorProfile::for_documents(
        manifest.module_id,
        document.profile.clone(),
        vec![CreatorSurface::Rules],
        &[document],
    )
    .unwrap();
    let materialized = definition.apply_to(document).unwrap();
    let request = zone
        .head()
        .prepare_gameplay(
            Some(materialized),
            forge_core::CommandId::deterministic("package-shared/materialize"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    manifest.version = forge_project::module_package::MODULE_PACKAGE_CREATOR_VERSION;
    manifest.creator = Some(definition);
    repin_archive(&mut manifest, &zone);
    (manifest, zone)
}

#[test]
fn package_versions_distinguish_legacy_and_shared_creator_without_changing_legacy_bytes() {
    let (legacy, _) = fixture("legacy-creator");
    let bytes = legacy.to_bytes().unwrap();
    assert!(
        serde_json::from_slice::<serde_json::Value>(&bytes)
            .unwrap()
            .get("creator")
            .is_none()
    );
    assert_eq!(
        ModulePackageManifest::from_bytes(&bytes)
            .unwrap()
            .to_bytes()
            .unwrap(),
        bytes
    );
    let (mut shared, zone) = shared_creator_zone();
    shared
        .validate_zone_archive(
            zone.head().base.terrain.area_id,
            &zone.archive_bytes().unwrap(),
        )
        .unwrap();
    assert_eq!(
        ModulePackageManifest::from_bytes(&shared.to_bytes().unwrap()).unwrap(),
        shared
    );
    shared.version = MODULE_PACKAGE_VERSION;
    assert!(matches!(shared.validate(), Err(ModulePackageError::Schema)));
    shared.creator = None;
    shared.version = forge_project::module_package::MODULE_PACKAGE_CREATOR_VERSION;
    assert!(matches!(shared.validate(), Err(ModulePackageError::Schema)));
}

#[test]
fn resigning_an_area_cannot_bypass_its_common_rules_or_surface_configuration() {
    let (mut manifest, mut zone) = shared_creator_zone();
    let original = manifest.clone();
    let mut document = zone.head().corrections.gameplay.as_deref().unwrap().clone();
    document.profile.attack_damage = 99;
    let request = zone
        .head()
        .prepare_gameplay(
            Some(document),
            forge_core::CommandId::deterministic("package-shared/tamper-rules"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let bytes = repin_archive(&mut manifest, &zone);
    manifest.validate().unwrap();
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &bytes),
        Err(ModulePackageError::Creator(_))
    ));
    let (mut manifest, mut zone) = shared_creator_zone();
    let mut document = zone.head().corrections.gameplay.as_deref().unwrap().clone();
    document
        .creator
        .as_mut()
        .unwrap()
        .surfaces
        .push(forge_gameplay::CreatorSurface::Actors);
    let request = zone
        .head()
        .prepare_gameplay(
            Some(document),
            forge_core::CommandId::deterministic("package-shared/tamper-surfaces"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let bytes = repin_archive(&mut manifest, &zone);
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &bytes),
        Err(ModulePackageError::Creator(_))
    ));
    assert_eq!(
        original.creator.unwrap().surfaces,
        vec![forge_gameplay::CreatorSurface::Rules]
    );
}

#[test]
fn package_refuses_foreign_and_future_creator_definitions() {
    let (manifest, _) = shared_creator_zone();
    let mut foreign = manifest.clone();
    foreign.creator.as_mut().unwrap().module_id = ModuleId::deterministic("foreign-shared");
    assert!(matches!(
        foreign.validate(),
        Err(ModulePackageError::Creator(_))
    ));
    let mut future = manifest;
    future.creator.as_mut().unwrap().version = 999;
    assert!(matches!(
        future.validate(),
        Err(ModulePackageError::Creator(_))
    ));
}

#[test]
fn environment_omission_preserves_old_wire_and_api_three_refuses_the_new_field() {
    for api in [1, 2, 3] {
        let (mut module, _) = fixture("environment-legacy");
        module.compatibility.module_api_version = api;
        let bytes = module.to_bytes().unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(value.get("environments").is_none());
        assert_eq!(ModulePackageManifest::from_bytes(&bytes).unwrap(), module);
        value["environments"] = serde_json::json!([]);
        assert!(matches!(
            ModulePackageManifest::from_bytes(&serde_json::to_vec(&value).unwrap()),
            Err(ModulePackageError::Compatibility)
        ));
    }
}

#[test]
fn environment_declarations_are_explicit_closed_bounded_and_area_owned() {
    use forge_project::module_package::{
        ModuleEnvironmentBinding, ModuleEnvironmentFiles, ModuleEnvironmentSource, ModuleFilePin,
    };
    let (mut module, archive) = fixture("environment-closure");
    module.compatibility.module_api_version = 4;
    let index = file("environment/package.json", ModuleFileRole::Environment);
    let shader = file("environment/sky.wgsl", ModuleFileRole::Environment);
    module.environments.push(ModuleEnvironmentBinding {
        solar_clock: None,
        area_id: module.zones[0].area_id,
        source: ModuleEnvironmentSource::SourceProfile {
            environment: ModuleEnvironmentFiles {
                manifest: ModuleFilePin {
                    path: index.path.clone(),
                    sha256: index.sha256,
                },
                resources: vec![ModuleFilePin {
                    path: shader.path.clone(),
                    sha256: shader.sha256,
                }],
            },
            programs: None,
        },
    });
    module.files.extend([index, shader]);
    module.validate().unwrap();
    module
        .validate_zone_archive(module.zones[0].area_id, &archive)
        .unwrap();
    for mutation in 0..9 {
        let mut invalid = module.clone();
        match mutation {
            0 => invalid.compatibility.module_api_version = 3,
            1 => invalid.environments.push(invalid.environments[0].clone()),
            2 => invalid.environments[0].area_id = AreaId::deterministic("foreign-environment"),
            3 => {
                let ModuleEnvironmentSource::SourceProfile { environment, .. } =
                    &mut invalid.environments[0].source;
                environment.resources[0].sha256 = bytes_sha256(b"foreign");
            }
            4 => {
                let ModuleEnvironmentSource::SourceProfile { environment, .. } =
                    &mut invalid.environments[0].source;
                environment.resources[0] = environment.manifest.clone();
            }
            5 => invalid.files.last_mut().unwrap().role = ModuleFileRole::Asset,
            6 => invalid
                .files
                .push(file("environment/orphan", ModuleFileRole::Environment)),
            7 => invalid.files.last_mut().unwrap().bytes = 64 * 1024 * 1024 + 1,
            _ => {
                let ModuleEnvironmentSource::SourceProfile { environment, .. } =
                    &mut invalid.environments[0].source;
                environment.resources.clear();
            }
        }
        assert!(invalid.validate().is_err(), "mutation {mutation}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Compares clock variants and authored bounds in a single package fixture."
)]
fn solar_clock_is_explicit_versioned_bounded_and_requires_live_programs() {
    use forge_project::module_package::{
        MODULE_CAPTURED_DIFFUSE_API_VERSION, ModuleDiffuseLighting, ModuleEnvironmentBinding,
        ModuleEnvironmentFiles, ModuleEnvironmentSource, ModuleFilePin, ModuleSolarClock,
    };
    let (mut module, archive) = fixture("solar-clock");
    let clock = ModuleSolarClock {
        captured_minutes: 972,
        start_minutes: 0,
        azimuth_degrees: 0,
        day_length_seconds: None,
        diffuse_lighting: None,
    };
    let files: Vec<_> = [
        "solar/index.json",
        "solar/sky.wgsl",
        "solar/programs.json",
        "solar/program.wgsl",
    ]
    .into_iter()
    .map(|p| file(p, ModuleFileRole::Environment))
    .collect();
    let package = |index: usize| ModuleEnvironmentFiles {
        manifest: ModuleFilePin {
            path: files[index].path.clone(),
            sha256: files[index].sha256,
        },
        resources: vec![ModuleFilePin {
            path: files[index + 1].path.clone(),
            sha256: files[index + 1].sha256,
        }],
    };
    module.compatibility.module_api_version = 6;
    module.environments.push(ModuleEnvironmentBinding {
        area_id: module.zones[0].area_id,
        solar_clock: Some(clock),
        source: ModuleEnvironmentSource::SourceProfile {
            environment: package(0),
            programs: Some(package(2)),
        },
    });
    module.files.extend(files);
    module.validate().unwrap();
    module
        .validate_zone_archive(module.zones[0].area_id, &archive)
        .unwrap();
    assert_eq!(
        ModulePackageManifest::from_bytes(&module.to_bytes().unwrap()).unwrap(),
        module
    );
    let mut captured = module.clone();
    captured.environments[0]
        .solar_clock
        .as_mut()
        .unwrap()
        .diffuse_lighting = Some(ModuleDiffuseLighting::CapturedIrradiance);
    assert!(captured.validate().is_err());
    captured.compatibility.module_api_version = MODULE_CAPTURED_DIFFUSE_API_VERSION;
    assert_eq!(
        ModulePackageManifest::from_bytes(&captured.to_bytes().unwrap()).unwrap(),
        captured
    );
    captured
        .validate_zone_archive(captured.zones[0].area_id, &archive)
        .unwrap();
    let ModuleEnvironmentSource::SourceProfile { programs, .. } =
        &mut captured.environments[0].source;
    *programs = None;
    captured.files.retain(|file| {
        !matches!(
            file.path.as_str(),
            "solar/programs.json" | "solar/program.wgsl"
        )
    });
    assert_eq!(
        ModulePackageManifest::from_bytes(&captured.to_bytes().unwrap()).unwrap(),
        captured
    );
    for case in 0..6 {
        let mut bad = module.clone();
        match case {
            0 => bad.compatibility.module_api_version = 5,
            1 => {
                bad.environments[0]
                    .solar_clock
                    .as_mut()
                    .unwrap()
                    .captured_minutes = 1441;
            }
            2 => {
                bad.environments[0]
                    .solar_clock
                    .as_mut()
                    .unwrap()
                    .start_minutes = 1441;
            }
            3 => {
                bad.environments[0]
                    .solar_clock
                    .as_mut()
                    .unwrap()
                    .azimuth_degrees = 181;
            }
            4 => {
                bad.environments[0]
                    .solar_clock
                    .as_mut()
                    .unwrap()
                    .day_length_seconds = Some(0);
            }
            _ => {
                let ModuleEnvironmentSource::SourceProfile { programs, .. } =
                    &mut bad.environments[0].source;
                *programs = None;
            }
        }
        assert!(bad.validate().is_err(), "case {case}");
    }
    module.environments[0].solar_clock = None;
    for api in [4, 5] {
        module.compatibility.module_api_version = api;
        let bytes = module.to_bytes().unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(value["environments"][0].get("solar_clock").is_none());
        ModulePackageManifest::from_bytes(&bytes).unwrap();
        value["environments"][0]["solar_clock"] = serde_json::Value::Null;
        assert!(ModulePackageManifest::from_bytes(&serde_json::to_vec(&value).unwrap()).is_err());
    }
}

#[test]
fn optional_visual_contact_requires_api_29_including_null() {
    use forge_project::module_gameplay_visuals::{VisualContactAnchor, VisualContactAnchorKind};
    let (mut manifest, _) = visual_zone();
    let mut binding = visual_binding(&manifest);
    binding.contact_anchor = Some(VisualContactAnchor {
        version: 1,
        anchor: VisualContactAnchorKind::Handle {
            local_offset_m: forge_core::Vec3::ZERO,
        },
    });
    manifest.gameplay_visuals.push(binding);
    manifest.compatibility.module_api_version = 28;
    assert!(matches!(
        manifest.validate(),
        Err(ModulePackageError::Compatibility)
    ));
    manifest.compatibility.module_api_version = 29;
    let bytes = manifest.to_bytes().unwrap();
    assert_eq!(ModulePackageManifest::from_bytes(&bytes).unwrap(), manifest);
    let mut raw = serde_json::to_value(&manifest).unwrap();
    raw["compatibility"]["module_api_version"] = serde_json::json!(28);
    raw["gameplay_visuals"][0]["contact_anchor"] = serde_json::Value::Null;
    assert!(matches!(
        ModulePackageManifest::from_bytes(&serde_json::to_vec(&raw).unwrap()),
        Err(ModulePackageError::Compatibility)
    ));
}

#[test]
fn old_module_rejects_null_contact_field_hidden_in_a_zone_archive() {
    use forge_project::zone_authoring::session::{ZoneAction, ZoneRequest};
    let (mut manifest, mut zone) = visual_zone();
    let binding = visual_binding(&manifest);
    let mut corrections = zone.head().corrections.clone();
    corrections.gameplay_visuals = Some(vec![binding.clone()]);
    zone.execute(&ZoneRequest {
        command_id: forge_core::CommandId::deterministic("contact-null/set"),
        expected_revision: zone.head().revision,
        expected_hash: zone.head().content_hash().unwrap(),
        action: ZoneAction::edit(corrections),
    })
    .unwrap();
    manifest.gameplay_visuals = vec![binding];
    manifest.compatibility.module_api_version = 28;
    let archive = repin_archive(&mut manifest, &zone);
    manifest
        .validate_zone_archive(manifest.zones[0].area_id, &archive)
        .unwrap();
    let mut raw: serde_json::Value = serde_json::from_slice(&archive).unwrap();
    raw["head"]["corrections"]["gameplay_visuals"][0]["contact_anchor"] = serde_json::Value::Null;
    let bytes = serde_json::to_vec(&raw).unwrap();
    let hash = bytes_sha256(&bytes);
    manifest.zones[0].archive_sha256 = hash;
    let file = manifest
        .files
        .iter_mut()
        .find(|file| file.role == ModuleFileRole::ZoneArchive)
        .unwrap();
    file.bytes = u64::try_from(bytes.len()).unwrap();
    file.sha256 = hash;
    assert!(matches!(
        manifest.validate_zone_archive(manifest.zones[0].area_id, &bytes),
        Err(ModulePackageError::Compatibility)
    ));
}
