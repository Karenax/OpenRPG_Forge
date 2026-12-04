use forge_assets::governed_import::*;
use forge_core::{AssetId, CommandId, EntityId, ModuleId, Transform, Vec3, bytes_sha256};
use forge_delivery::{module_builder::*, module_runtime, orpmod};
use forge_project::{
    authoring::new_terrain,
    module_gameplay_visuals::{GameplayVisualBinding, VisualAssetPin},
    module_package::ModuleRights,
    zone_authoring::session::ZoneEditSession,
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
#[path = "module_builder/fish_packages.rs"]
mod fish_packages;
#[path = "module_builder/light_packages.rs"]
mod light_packages;
#[path = "module_builder/object_packages.rs"]
mod object_packages;
#[path = "support/ocean_package.rs"]
mod ocean_fixture;
#[path = "module_builder/ocean_packages.rs"]
mod ocean_packages;
#[path = "module_builder/origin_companions.rs"]
mod origin_companions;
#[path = "module_builder/rectangular_runtime.rs"]
mod rectangular_runtime;
#[path = "module_builder/terrain_packages.rs"]
mod terrain_packages;
#[path = "module_builder/vault_packages.rs"]
mod vault_packages;
#[path = "support/water_package.rs"]
mod water_fixture;
#[path = "module_builder/wind.rs"]
mod wind;
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "forge-module-builder-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if self.0.is_absolute() && self.0.parent() == Some(std::env::temp_dir().as_path()) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

struct Fixture {
    zone: ZoneEditSession,
    catalog: GovernedImportCatalog,
    payloads: BTreeMap<String, Vec<u8>>,
}
impl Fixture {
    fn new(raster: bool) -> Self {
        let mut terrain = new_terrain("builder-review", "camp", "Le camp").unwrap();
        if raster {
            terrain.schema_version = 4;
            terrain.height_sampling.algorithm =
                forge_project::HeightSamplingAlgorithm::SampledRasterV1;
            terrain.height_sampling.base_frequency_cycles_per_m = 1.0;
            terrain.sampled_source = Some(forge_project::sampled_terrain::SampledTerrainSource {
                schema: forge_project::sampled_terrain::SAMPLED_TERRAIN_SCHEMA.into(),
                schema_version: 1,
                width: 256,
                height: 256,
                origin_xz_m: [-256., -256.],
                sample_spacing_m: 2.,
                outside_height_m: 0.,
                encoding: forge_project::sampled_terrain::HeightEncoding::Float32Le,
                samples_sha256: bytes_sha256(&vec![0; 256 * 256 * 4]),
            });
        }
        let mut zone = ZoneEditSession::from_initial_terrain(terrain).unwrap();
        let player = EntityId::deterministic("builder/player");
        let npc = EntityId::deterministic("builder/npc");
        let document=serde_json::from_value(json!({
            "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("builder/module"),
            "area_id":zone.head().base.terrain.area_id,"player":player,
            "profile":{"id":"forge.gate3-minimal","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
                "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
            "actors":[{"id":player,"name":"Player","role":"player","position":{"x":0.,"y":1.,"z":0.},
                "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false},
                {"id":npc,"name":"Keeper","role":"friendly","position":{"x":0.,"y":1.,"z":-2.},
                "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}],
            "objects":[],"items":[],"places":[],"dialogues":[],"quests":[]
        })).unwrap();
        let request = zone
            .head()
            .prepare_gameplay(Some(document), CommandId::deterministic("builder/gameplay"))
            .unwrap();
        zone.execute(&request).unwrap();
        let mesh = triangle();
        let recipe = br#"{"schema":"authored-triangle","version":1}"#.to_vec();
        let asset = GovernedImportAsset {
            id: AssetId::deterministic("builder/mesh"),
            name: "Authored triangle".into(),
            kind: GovernedAssetKind::Mesh,
            payload: GovernedAssetFile {
                path: "assets/triangle.glb".into(),
                sha256: bytes_sha256(&mesh),
                bytes: mesh.len() as u64,
            },
            provenance: AssetProvenance {
                source: "Original fixture geometry".into(),
                author: "Forge tests".into(),
                license: "CC0-1.0".into(),
                evidence: "licenses/mesh.txt".into(),
                acquired_on: "2026-10-15".into(),
                rights: AssetRights {
                    local_use: true,
                    redistribution: RedistributionRights::Allowed,
                    redistribution_evidence: Some("licenses/mesh.txt".into()),
                },
            },
            derived_from: None,
            transformations: vec![],
            authored_changes: true,
            durable_source: Some(DurableAssetSource::Recipe {
                file: GovernedAssetFile {
                    path: "recipes/triangle.json".into(),
                    sha256: bytes_sha256(&recipe),
                    bytes: recipe.len() as u64,
                },
            }),
            thumbnail: None,
        };
        let request = zone
            .head()
            .prepare_gameplay_visuals(
                Some(vec![GameplayVisualBinding {
                    area_id: zone.head().base.terrain.area_id,
                    entity_id: npc,
                    asset: VisualAssetPin {
                        asset_id: asset.id,
                        sha256: asset.payload.sha256,
                    },
                    local_transform: Transform::from_translation(Vec3::new(0., -0.5, 0.)),
                }]),
                &[VisualAssetPin {
                    asset_id: asset.id,
                    sha256: asset.payload.sha256,
                }],
                CommandId::deterministic("builder/binding"),
            )
            .unwrap();
        zone.execute(&request).unwrap();
        Self {
            zone,
            catalog: GovernedImportCatalog {
                schema: GOVERNED_IMPORT_SCHEMA.into(),
                schema_version: GOVERNED_IMPORT_VERSION,
                assets: vec![asset],
            },
            payloads: BTreeMap::from([
                ("assets/triangle.glb".into(), mesh),
                ("recipes/triangle.json".into(), recipe),
                (
                    "licenses/mesh.txt".into(),
                    b"Original test geometry CC0-1.0".to_vec(),
                ),
            ]),
        }
    }
    fn metadata() -> ExportMetadata {
        ExportMetadata {
            name: "Le camp exporté".into(),
            version: "1.0.0".into(),
            publisher: "Forge tests".into(),
            license_text: "Original adventure authored for local regression.".into(),
            rights: ModuleRights::PrivateLocalOnly,
        }
    }
    fn build(&self, root: &std::path::Path) -> Result<ExportedModule, String> {
        build_zone(
            root,
            &self.zone.archive_bytes().unwrap(),
            self.zone.head().content_hash().unwrap(),
            Self::metadata(),
            self.catalog.clone(),
            self.payloads.clone(),
        )
    }
}

fn triangle() -> Vec<u8> {
    let mut binary = Vec::new();
    for value in [0_f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        binary.extend(value.to_le_bytes());
    }
    for index in [0_u16, 1, 2] {
        binary.extend(index.to_le_bytes());
    }
    while !binary.len().is_multiple_of(4) {
        binary.push(0);
    }
    let mut document=serde_json::to_vec(&json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":binary.len()}],
        "bufferViews":[{"buffer":0,"byteLength":36,"target":34962},{"buffer":0,"byteOffset":36,"byteLength":6,"target":34963}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0})).unwrap();
    while !document.len().is_multiple_of(4) {
        document.push(b' ');
    }
    let mut glb = b"glTF".to_vec();
    glb.extend(2_u32.to_le_bytes());
    glb.extend(((28 + document.len() + binary.len()) as u32).to_le_bytes());
    glb.extend((document.len() as u32).to_le_bytes());
    glb.extend(b"JSON");
    glb.extend(document);
    glb.extend((binary.len() as u32).to_le_bytes());
    glb.extend(b"BIN\0");
    glb.extend(binary);
    glb
}

fn origin(exported: &ExportedModule) -> ExportOrigin {
    let bytes: std::sync::Arc<[u8]> = fs::read(&exported.package_path).unwrap().into();
    ExportOrigin {
        expected_package_sha256: bytes_sha256(&bytes),
        package_bytes: bytes,
    }
}

fn build_with_origin(
    fixture: &Fixture,
    root: &std::path::Path,
    metadata: ExportMetadata,
    source: Option<ExportOrigin>,
) -> Result<ExportedModule, String> {
    build_zone_with_origin(
        root,
        &fixture.zone.archive_bytes().unwrap(),
        fixture.zone.head().content_hash().unwrap(),
        metadata,
        fixture.catalog.clone(),
        fixture.payloads.clone(),
        source,
    )
}

#[test]
fn memory_origin_admission_preserves_exact_module_transport_and_rights_documents() {
    let temp = Temp::new();
    let fixture = Fixture::new(false);
    let original = fixture.build(&temp.0.join("Original")).unwrap();
    let input = origin(&original);
    let read = orpmod::read_origin_documents(input.package_bytes.clone()).unwrap();
    assert_eq!(
        read.module,
        orpmod::inspect(&original.package_path, false).unwrap()
    );
    assert_eq!(
        read.module_manifest,
        fs::read(original.source_root.join("module.json")).unwrap()
    );
    assert_eq!(
        forge_delivery::hash(&read.transport_manifest),
        original.transport_manifest_sha256
    );
    for path in read
        .module
        .provenance
        .license_paths
        .iter()
        .chain(&read.module.provenance.proof_paths)
        .chain(std::iter::once(&read.module.provenance.credits_path))
    {
        assert_eq!(
            read.evidence[path],
            fs::read(original.source_root.join(path)).unwrap()
        );
    }
    let mut corrupted = input.package_bytes.to_vec();
    let last = corrupted.len() - 1;
    corrupted[last] ^= 1;
    assert!(orpmod::read_origin_documents(corrupted.into()).is_err());
}

#[test]
fn edited_module_reexport_preserves_origin_documents_byte_for_byte() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    let original = fixture.build(&temp.0.join("Original")).unwrap();
    let old = orpmod::inspect(&original.package_path, false).unwrap();
    let mut document = (**fixture.zone.head().corrections.gameplay.as_ref().unwrap()).clone();
    document.actors[1].name = "Retouched keeper".into();
    let edit = fixture
        .zone
        .head()
        .prepare_gameplay(Some(document), CommandId::deterministic("origin-retouch"))
        .unwrap();
    fixture.zone.execute(&edit).unwrap();
    let mut metadata = Fixture::metadata();
    metadata.version = "1.1.0".into();
    metadata.publisher = "New author".into();
    metadata.license_text = "Conditions of the new authored changes".into();
    let exported = build_with_origin(
        &fixture,
        &temp.0.join("Reexport"),
        metadata,
        Some(origin(&original)),
    )
    .unwrap();
    let module = orpmod::inspect(&exported.package_path, false).unwrap();
    assert_eq!(module.module_id, old.module_id);
    assert_eq!(module.provenance.rights, ModuleRights::PrivateLocalOnly);
    for path in old
        .provenance
        .license_paths
        .iter()
        .chain(&old.provenance.proof_paths)
        .chain(std::iter::once(&old.provenance.credits_path))
    {
        let preserved = format!("_forge-export/origin/files/{path}");
        assert_eq!(
            fs::read(exported.source_root.join(&preserved)).unwrap(),
            fs::read(original.source_root.join(path)).unwrap()
        );
        assert!(
            module.provenance.license_paths.contains(&preserved)
                || module.provenance.proof_paths.contains(&preserved)
        );
    }
    assert_eq!(
        fs::read(
            exported
                .source_root
                .join("_forge-export/origin/module.json")
        )
        .unwrap(),
        fs::read(original.source_root.join("module.json")).unwrap()
    );
    let proof: serde_json::Value = serde_json::from_slice(
        &fs::read(
            exported
                .source_root
                .join("_forge-export/origin/source-package.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(proof["package_sha256"], original.package_sha256.to_string());
    assert_eq!(proof["origin_rights"], "private_local_only");
    assert!(
        fs::read_to_string(exported.source_root.join("_forge-export/credits.txt"))
            .unwrap()
            .contains("_forge-export/origin/")
    );
}

#[test]
fn private_origin_cannot_be_relabelled_redistributable_by_a_freeform_new_license() {
    let temp = Temp::new();
    let fixture = Fixture::new(false);
    let original = fixture.build(&temp.0.join("Original")).unwrap();
    let mut metadata = Fixture::metadata();
    metadata.rights = ModuleRights::Redistributable;
    metadata.license_text = "CC0-1.0 declared by the importing user".into();
    let output = temp.0.join("Forbidden publication");
    let error =
        build_with_origin(&fixture, &output, metadata, Some(origin(&original))).unwrap_err();
    assert!(error.to_lowercase().contains("origin"), "{error}");
    assert!(!output.exists());
}

#[test]
fn corrupt_wrong_hash_or_foreign_module_origin_fails_before_any_output() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    let original = fixture.build(&temp.0.join("Original")).unwrap();
    let mut wrong = origin(&original);
    wrong.expected_package_sha256 = bytes_sha256(b"unreviewed origin");
    let output = temp.0.join("Wrong hash");
    assert!(build_with_origin(&fixture, &output, Fixture::metadata(), Some(wrong)).is_err());
    assert!(!output.exists());
    let mut corrupt = origin(&original);
    let mut bytes = corrupt.package_bytes.to_vec();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    corrupt.expected_package_sha256 = bytes_sha256(&bytes);
    corrupt.package_bytes = bytes.into();
    let output = temp.0.join("Corrupt payload");
    assert!(build_with_origin(&fixture, &output, Fixture::metadata(), Some(corrupt)).is_err());
    assert!(!output.exists());
    let mut document = (**fixture.zone.head().corrections.gameplay.as_ref().unwrap()).clone();
    document.module_id = ModuleId::deterministic("foreign-export-module");
    let edit = fixture
        .zone
        .head()
        .prepare_gameplay(Some(document), CommandId::deterministic("foreign-origin"))
        .unwrap();
    fixture.zone.execute(&edit).unwrap();
    let output = temp.0.join("Foreign origin");
    assert!(
        build_with_origin(
            &fixture,
            &output,
            Fixture::metadata(),
            Some(origin(&original))
        )
        .is_err()
    );
    assert!(!output.exists());
}

#[test]
fn authored_export_without_an_origin_keeps_the_legacy_builder_contract() {
    let temp = Temp::new();
    let fixture = Fixture::new(false);
    let original = fixture.build(&temp.0.join("Existing API")).unwrap();
    let exported = build_with_origin(
        &fixture,
        &temp.0.join("New API authored"),
        Fixture::metadata(),
        None,
    )
    .unwrap();
    assert_eq!(original.package_sha256, exported.package_sha256);
    assert_eq!(
        orpmod::inspect(&original.package_path, false).unwrap(),
        orpmod::inspect(&exported.package_path, false).unwrap()
    );
}

#[test]
fn reviewed_zone_exports_an_independent_installable_package_with_exact_visuals_and_recipe() {
    let temp = Temp::new();
    let fixture = Fixture::new(false);
    let exported = fixture.build(&temp.0.join("Exports Élan")).unwrap();
    assert!(exported.package_path.is_file() && exported.package_path.is_absolute());
    assert_eq!(
        exported.module_id,
        fixture
            .zone
            .head()
            .corrections
            .gameplay
            .as_ref()
            .unwrap()
            .module_id
    );
    assert_eq!(
        exported.head_hash,
        fixture.zone.head().content_hash().unwrap()
    );
    assert_eq!(
        exported.package_sha256.to_string(),
        forge_delivery::file_hash(&exported.package_path).unwrap()
    );
    let manifest = orpmod::inspect(&exported.package_path, false).unwrap();
    assert_eq!(
        manifest.gameplay_visuals,
        fixture
            .zone
            .head()
            .corrections
            .gameplay_visuals
            .clone()
            .unwrap()
    );
    let moved = temp.0.join("unavailable-authoring");
    assert!(exported.source_root.starts_with(&temp.0) && moved.starts_with(&temp.0));
    fs::rename(&exported.source_root, moved).unwrap();
    let loaded = module_runtime::load(
        &exported.package_path,
        exported.area_id,
        Some(&temp.0.join("Independent Cache")),
    )
    .unwrap();
    assert_eq!(loaded.zone.head(), fixture.zone.head());
    assert_eq!(
        loaded.read_payload("recipes/triangle.json", 4096).unwrap(),
        fixture.payloads["recipes/triangle.json"]
    );
}

#[test]
fn repeated_exports_keep_both_packages_and_never_overwrite_the_first_revision() {
    let temp = Temp::new();
    let fixture = Fixture::new(false);
    let root = temp.0.join("exports");
    let first = fixture.build(&root).unwrap();
    let first_bytes = fs::read(&first.package_path).unwrap();
    let second = fixture.build(&root).unwrap();
    assert_ne!(first.package_path, second.package_path);
    assert_ne!(first.source_root, second.source_root);
    assert_eq!(fs::read(&first.package_path).unwrap(), first_bytes);
    assert_eq!(
        orpmod::inspect(&first.package_path, false).unwrap(),
        orpmod::inspect(&second.package_path, false).unwrap()
    );
}

#[test]
fn stale_source_unclosed_payloads_missing_assets_and_malformed_media_leave_no_output() {
    for fault in 0..5 {
        let temp = Temp::new();
        let mut fixture = Fixture::new(false);
        let root = temp.0.join("exports");
        let mut payloads = fixture.payloads.clone();
        let mut catalog = fixture.catalog.clone();
        let mut expected = fixture.zone.head().content_hash().unwrap();
        match fault {
            0 => expected = bytes_sha256(b"stale source"),
            1 => {
                payloads.insert("extra.bin".into(), b"unreferenced".to_vec());
            }
            2 => catalog.assets[0].payload.sha256 = bytes_sha256(b"missing revision"),
            3 => {
                payloads.remove("recipes/triangle.json");
            }
            _ => {
                let bytes = b"invalid GLB".to_vec();
                catalog.assets[0].payload.bytes = bytes.len() as u64;
                catalog.assets[0].payload.sha256 = bytes_sha256(&bytes);
                payloads.insert("assets/triangle.glb".into(), bytes);
                let pin = VisualAssetPin {
                    asset_id: catalog.assets[0].id,
                    sha256: catalog.assets[0].payload.sha256,
                };
                let mut bindings = fixture
                    .zone
                    .head()
                    .corrections
                    .gameplay_visuals
                    .clone()
                    .unwrap();
                bindings[0].asset = pin;
                let request = fixture
                    .zone
                    .head()
                    .prepare_gameplay_visuals(
                        Some(bindings),
                        &[pin],
                        CommandId::deterministic("builder/corrupt-media-pin"),
                    )
                    .unwrap();
                fixture.zone.execute(&request).unwrap();
                expected = fixture.zone.head().content_hash().unwrap();
            }
        }
        assert!(
            build_zone(
                &root,
                &fixture.zone.archive_bytes().unwrap(),
                expected,
                Fixture::metadata(),
                catalog,
                payloads
            )
            .is_err()
        );
        assert!(
            !root.exists(),
            "fault {fault} created output before validation"
        );
    }
}

#[test]
fn publication_requires_explicit_asset_rights_and_embedded_evidence_before_output() {
    let temp = Temp::new();
    let fixture = Fixture::new(false);
    let root = temp.0.join("exports");
    let mut metadata = Fixture::metadata();
    metadata.rights = ModuleRights::Redistributable;
    let mut catalog = fixture.catalog.clone();
    catalog.assets[0].provenance.rights.redistribution = RedistributionRights::Unknown;
    assert!(
        build_zone(
            &root,
            &fixture.zone.archive_bytes().unwrap(),
            fixture.zone.head().content_hash().unwrap(),
            metadata,
            catalog,
            fixture.payloads.clone()
        )
        .is_err()
    );
    assert!(!root.exists());
    let mut payloads = fixture.payloads.clone();
    payloads.remove("licenses/mesh.txt");
    assert!(
        build_zone(
            &root,
            &fixture.zone.archive_bytes().unwrap(),
            fixture.zone.head().content_hash().unwrap(),
            Fixture::metadata(),
            fixture.catalog.clone(),
            payloads
        )
        .is_err()
    );
    assert!(!root.exists());
}

#[test]
fn missing_raster_or_missing_rpg_is_refused_without_creating_an_export() {
    let temp = Temp::new();
    let fixture = Fixture::new(true);
    let root = temp.0.join("exports");
    ZoneEditSession::from_archive_bytes(&fixture.zone.archive_bytes().unwrap()).unwrap();
    assert!(fixture.build(&root).is_err());
    assert!(!root.exists());
    let zone = ZoneEditSession::from_initial_terrain(
        new_terrain("builder-review", "walk", "Walk").unwrap(),
    )
    .unwrap();
    assert!(
        build_zone(
            &root,
            &zone.archive_bytes().unwrap(),
            zone.head().content_hash().unwrap(),
            Fixture::metadata(),
            fixture.catalog.clone(),
            fixture.payloads.clone()
        )
        .is_err()
    );
    assert!(!root.exists());
}

#[test]
fn a_single_raster_export_transports_the_exact_source_and_preserves_legacy_api_admission() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(true);
    let raster = vec![0; 256 * 256 * 4];
    let hash = bytes_sha256(&raster);
    let path = format!("_forge-export/source-blobs/{hash}.bin");
    fixture.payloads.insert(path.clone(), raster.clone());
    let before = fixture.zone.archive_bytes().unwrap();
    let exported = fixture.build(&temp.0.join("exports")).unwrap();
    let loaded = module_runtime::load(
        &exported.package_path,
        exported.area_id,
        Some(&temp.0.join("cache")),
    )
    .unwrap();
    assert_eq!(loaded.archive, before);
    assert_eq!(loaded.source_blobs, BTreeMap::from([(hash, raster)]));
    assert_eq!(loaded.manifest.zones[0].source_blobs, vec![hash]);
    assert_eq!(loaded.manifest.compatibility.module_api_version, 2);
    assert_eq!(fixture.zone.archive_bytes().unwrap(), before);

    // A v1 current-only module remains a distinct supported input. Repack this
    // no-history fixture with its original API contract rather than relabeling
    // any historical receipt or previously installed package.
    let mut legacy = loaded.manifest;
    legacy.compatibility.module_api_version = 1;
    fs::write(
        exported.source_root.join("module.json"),
        legacy.to_bytes().unwrap(),
    )
    .unwrap();
    let descriptor = forge_delivery::archive::inspect(&exported.package_path)
        .unwrap()
        .0;
    let legacy_path = temp.0.join("legacy-api1.orpmod");
    orpmod::pack(&exported.source_root, descriptor, &legacy_path, false).unwrap();
    assert_eq!(orpmod::inspect(&legacy_path, false).unwrap(), legacy);
}

#[test]
fn invalid_or_extra_raster_payloads_never_create_an_export() {
    let temp = Temp::new();
    let raster = vec![0; 256 * 256 * 4];
    let path = format!("_forge-export/source-blobs/{}.bin", bytes_sha256(&raster));
    for fault in 0..4 {
        let mut fixture = Fixture::new(true);
        match fault {
            0 => (),
            1 => {
                let mut bytes = raster.clone();
                bytes[0] = 1;
                fixture.payloads.insert(path.clone(), bytes);
            }
            2 => {
                fixture
                    .payloads
                    .insert(path.clone(), raster[..raster.len() - 1].to_vec());
            }
            _ => {
                fixture.payloads.insert(path.clone(), raster.clone());
                fixture.payloads.insert(
                    "_forge-export/source-blobs/unused.bin".into(),
                    b"unused".to_vec(),
                );
            }
        }
        let root = temp.0.join(format!("fault-{fault}"));
        assert!(fixture.build(&root).is_err(), "fault {fault}");
        assert!(!root.exists(), "fault {fault}");
    }
}

fn regenerate_raster(zone: &mut ZoneEditSession, hash: forge_core::ContentHash, key: &str) {
    assert!(zone.head().base.terrain.sampled_source.is_some());
    let mut base = zone.head().base.clone();
    configure_raster(&mut base.terrain, hash);
    let request = zone
        .head()
        .prepare_regeneration(base, CommandId::deterministic(key))
        .unwrap();
    zone.execute(&request).unwrap();
}

fn configure_raster(document: &mut forge_project::TerrainDocument, hash: forge_core::ContentHash) {
    let raster = Fixture::new(true).zone.head().base.terrain.clone();
    document.schema_version = raster.schema_version;
    document.height_sampling = raster.height_sampling;
    document.extent_m = raster.extent_m;
    document.sampled_source = raster.sampled_source;
    document.sampled_source.as_mut().unwrap().samples_sha256 = hash;
}

#[test]
fn aggregate_export_deduplicates_sources_and_keeps_undo_only_sources_in_every_area_closure() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(true);
    let mut snapshot = aggregate_snapshot(&mut fixture);
    let first = vec![0; 256 * 256 * 4];
    let mut second = first.clone();
    second[..4].copy_from_slice(&1_f32.to_le_bytes());
    let mut third = first.clone();
    third[..4].copy_from_slice(&2_f32.to_le_bytes());
    let first_hash = bytes_sha256(&first);
    let second_hash = bytes_sha256(&second);
    let third_hash = bytes_sha256(&third);
    for (index, source) in snapshot.zones.iter_mut().enumerate() {
        let mut zone = ZoneEditSession::from_archive_bytes(&source.bytes).unwrap();
        regenerate_raster(
            &mut zone,
            if index == 1 { third_hash } else { second_hash },
            &format!("raster/current/{index}"),
        );
        source.head_hash = zone.head().content_hash().unwrap();
        source.bytes = zone.archive_bytes().unwrap();
    }
    snapshot.primary_head = snapshot.zones[0].head_hash;
    snapshot.source_blobs = BTreeMap::from([
        (first_hash, first),
        (second_hash, second),
        (third_hash, third),
    ]);
    assert_eq!(snapshot.source_requirements().unwrap().len(), 3);
    let mut missing = snapshot.source_blobs.remove(&first_hash).unwrap();
    let rejected = temp.0.join("missing-undo-source");
    assert!(
        build_module_with_origin(
            &rejected,
            &snapshot,
            Fixture::metadata(),
            fixture.catalog.clone(),
            fixture.payloads.clone(),
            None
        )
        .is_err()
    );
    assert!(!rejected.exists());
    snapshot.source_blobs.insert(first_hash, missing.clone());
    missing[0] = 1;
    snapshot.source_blobs.insert(first_hash, missing);
    let rejected = temp.0.join("corrupt-undo-source");
    assert!(
        build_module_with_origin(
            &rejected,
            &snapshot,
            Fixture::metadata(),
            fixture.catalog.clone(),
            fixture.payloads.clone(),
            None
        )
        .is_err()
    );
    assert!(!rejected.exists());
    snapshot
        .source_blobs
        .insert(first_hash, vec![0; 256 * 256 * 4]);
    let exported = build_module_with_origin(
        &temp.0.join("exports"),
        &snapshot,
        Fixture::metadata(),
        fixture.catalog,
        fixture.payloads,
        None,
    )
    .unwrap();
    let manifest = orpmod::inspect(&exported.package_path, false).unwrap();
    assert_eq!(
        manifest
            .files
            .iter()
            .filter(|file| file.role == forge_project::module_package::ModuleFileRole::SourceBlob)
            .count(),
        3
    );
    for source in &snapshot.zones {
        let loaded = module_runtime::load(
            &exported.package_path,
            source.area_id,
            Some(&temp.0.join("cache")),
        )
        .unwrap();
        let required = ZoneEditSession::from_archive_bytes(&source.bytes)
            .unwrap()
            .required_source_blobs()
            .unwrap();
        assert_eq!(loaded.archive, source.bytes);
        assert_eq!(
            loaded.source_blobs.keys().copied().collect::<Vec<_>>(),
            required.keys().copied().collect::<Vec<_>>()
        );
        for (hash, bytes) in loaded.source_blobs {
            assert_eq!(bytes, snapshot.source_blobs[&hash]);
        }
    }
}

fn aggregate_snapshot(
    fixture: &mut Fixture,
) -> forge_project::workspace::export::ModuleExportSnapshot {
    use forge_project::workspace::{
        creator::ModuleCreatorProfile,
        export::{ModuleAreaArchive, ModuleExportSnapshot},
    };
    let original = fixture
        .zone
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let definition = ModuleCreatorProfile::for_documents(
        original.module_id,
        original.profile.clone(),
        vec![forge_project::workspace::creator::CreatorSurface::Rules],
        &[&original],
    )
    .unwrap();
    let document = definition.apply_to(&original).unwrap();
    let request = fixture
        .zone
        .head()
        .prepare_gameplay(
            Some(document.clone()),
            CommandId::deterministic("builder/shared"),
        )
        .unwrap();
    fixture.zone.execute(&request).unwrap();
    let terrain_for_area = |key, name| {
        let mut document = new_terrain("builder-review", key, name).unwrap();
        if let Some(source) = &fixture.zone.head().base.terrain.sampled_source {
            configure_raster(&mut document, source.samples_sha256);
        }
        document
    };
    let mut second =
        ZoneEditSession::from_initial_terrain(terrain_for_area("second", "Second")).unwrap();
    let mut document = document;
    document.area_id = second.head().base.terrain.area_id;
    document.actors[1].name = "Second keeper".into();
    let request = second
        .head()
        .prepare_gameplay(Some(document), CommandId::deterministic("builder/second"))
        .unwrap();
    second.execute(&request).unwrap();
    let blank = ZoneEditSession::from_initial_terrain(terrain_for_area("blank", "Blank")).unwrap();
    ModuleExportSnapshot {
        source_blobs: BTreeMap::new(),
        module_id: original.module_id,
        project_id: fixture.zone.head().base.terrain.project_id,
        primary_area: fixture.zone.head().base.terrain.area_id,
        primary_head: fixture.zone.head().content_hash().unwrap(),
        workspace_hash: Some(bytes_sha256(b"explicit test workspace revision")),
        creator: Some(definition),
        passages: Vec::new(),
        zones: [&fixture.zone, &second, &blank]
            .into_iter()
            .map(|zone| ModuleAreaArchive {
                area_id: zone.head().base.terrain.area_id,
                head_hash: zone.head().content_hash().unwrap(),
                bytes: zone.archive_bytes().unwrap(),
            })
            .collect(),
    }
}

#[test]
fn complete_module_export_transports_common_profile_all_areas_and_exact_archives() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    let snapshot = aggregate_snapshot(&mut fixture);
    let exported = build_module_with_origin(
        &temp.0.join("exports"),
        &snapshot,
        Fixture::metadata(),
        fixture.catalog,
        fixture.payloads,
        None,
    )
    .unwrap();
    assert_eq!(exported.module_hash, Some(snapshot.content_hash().unwrap()));
    for source in &snapshot.zones {
        let loaded = module_runtime::load(
            &exported.package_path,
            source.area_id,
            Some(&temp.0.join("cache")),
        )
        .unwrap();
        assert_eq!(loaded.archive, source.bytes);
        assert_eq!(loaded.manifest.zones.len(), 3);
        assert_eq!(
            loaded.manifest.version,
            forge_project::module_package::MODULE_PACKAGE_CREATOR_VERSION
        );
        assert_eq!(loaded.manifest.creator, snapshot.creator);
    }
}

#[test]
fn authored_zone_passage_survives_workspace_save_and_pinned_module_export() {
    use forge_gameplay::{ObjectDefinition, ObjectKind, ObjectPhysics};
    use forge_project::{
        authoring::{host::AuthoringHost, workspace::WorkspaceHostRequest},
        module_package::{MODULE_PASSAGES_API_VERSION, ModulePassage},
        workspace::{
            file_session::FileWorkspaceSession,
            session::{WorkspaceAction, WorkspaceRequest},
            source_blobs::SourceBlobStore,
        },
    };

    let temp = Temp::new();
    let mut workspace = FileWorkspaceSession::create(&temp.0).unwrap();
    let fixture = Fixture::new(true);
    let template = fixture.zone.head().corrections.gameplay.as_ref().unwrap();
    let project_id = fixture.zone.head().base.terrain.project_id;
    let module_id = template.module_id;
    let request = |workspace: &FileWorkspaceSession, key: &str, action| {
        let head = workspace.session().head();
        WorkspaceRequest {
            command_id: CommandId::deterministic(key),
            base_revision: head.revision,
            base_hash: head.content_hash().unwrap(),
            action,
        }
    };
    for (key, action) in [
        (
            "passage/project",
            WorkspaceAction::CreateProject {
                id: project_id,
                name: "Le relais".into(),
            },
        ),
        (
            "passage/module",
            WorkspaceAction::CreateModule {
                project_id,
                id: module_id,
                name: "Les deux cartes".into(),
            },
        ),
    ] {
        workspace
            .execute(&request(&workspace, key, action))
            .unwrap();
    }
    let source = fixture.zone.head().base.terrain.clone();
    let raster = vec![0; 256 * 256 * 4];
    let raster_hash = bytes_sha256(&raster);
    SourceBlobStore::open(&temp.0.join("workspace-v1"))
        .unwrap()
        .publish(raster_hash, &raster)
        .unwrap();
    let mut destination = new_terrain("builder-review", "passage-target", "La cour").unwrap();
    configure_raster(&mut destination, raster_hash);
    let passage = ModulePassage {
        source: source.area_id,
        door: EntityId::deterministic("passage/door"),
        destination: destination.area_id,
    };
    for terrain in [source, destination] {
        let area = terrain.area_id;
        let review = workspace
            .review_new_zone(module_id, terrain.clone())
            .unwrap();
        workspace.create_new_zone(&review.request, terrain).unwrap();
        let mut document = template.as_ref().clone();
        document.area_id = area;
        if area == passage.source {
            document.objects.push(ObjectDefinition {
                id: passage.door,
                name: "Porte de la cour".into(),
                position: Vec3::new(2.0, 1.0, 0.0),
                kind: ObjectKind::Door {
                    initially_open: false,
                },
                physics: ObjectPhysics::default(),
            });
        }
        let zone = workspace.read_zone(area).unwrap();
        let edit = zone
            .head()
            .prepare_gameplay(
                Some(document),
                CommandId::deterministic(format!("passage/gameplay/{area}")),
            )
            .unwrap();
        let (review, _) = workspace
            .preview_zone_edit(
                area,
                &edit,
                CommandId::deterministic(format!("passage/edit/{area}")),
            )
            .unwrap();
        workspace.apply_zone_edit(&review.request, &edit).unwrap();
    }
    let configure = |passages| WorkspaceAction::ConfigurePassages {
        project_id,
        module_id,
        passages,
    };
    let before = workspace.session().head().content_hash().unwrap();
    let revision_without_passages = workspace.module_content_hash(module_id).unwrap();
    for (key, invalid) in [
        (
            "passage/missing",
            vec![ModulePassage {
                door: template.player,
                ..passage
            }],
        ),
        ("passage/duplicate", vec![passage, passage]),
        (
            "passage/cycle-one",
            vec![ModulePassage {
                destination: passage.source,
                ..passage
            }],
        ),
    ] {
        assert!(
            workspace
                .execute(&request(&workspace, key, configure(invalid)))
                .is_err()
        );
        assert_eq!(workspace.session().head().content_hash().unwrap(), before);
    }
    let missing_door = request(
        &workspace,
        "passage/missing-door-review",
        configure(vec![ModulePassage {
            door: template.player,
            ..passage
        }]),
    );
    let author = request(&workspace, "passage/set", configure(vec![passage]));
    workspace.save().unwrap();
    drop(workspace);
    let mut host = AuthoringHost::new(&temp.0).unwrap();
    host.execute_workspace(WorkspaceHostRequest::Open).unwrap();
    assert!(
        host.execute_workspace(WorkspaceHostRequest::Preview {
            request: Box::new(missing_door.clone())
        })
        .is_err()
    );
    assert!(
        host.execute_workspace(WorkspaceHostRequest::Apply {
            request: Box::new(missing_door)
        })
        .is_err()
    );
    let reviewed = host
        .execute_workspace(WorkspaceHostRequest::Preview {
            request: Box::new(author.clone()),
        })
        .unwrap();
    let expected = reviewed.receipt.unwrap().after.content_hash().unwrap();
    for _ in 0..2 {
        let applied = host
            .execute_workspace(WorkspaceHostRequest::Apply {
                request: Box::new(author.clone()),
            })
            .unwrap();
        assert_eq!(applied.head.unwrap().content_hash().unwrap(), expected);
    }
    let saved = host.execute_workspace(WorkspaceHostRequest::Save).unwrap();
    let authored = saved.head.unwrap().content_hash().unwrap();
    assert_eq!(authored, expected);
    drop(host);
    let workspace = FileWorkspaceSession::open(&temp.0).unwrap();
    let head = workspace
        .read_zone(passage.source)
        .unwrap()
        .head()
        .content_hash()
        .unwrap();
    let snapshot = workspace
        .module_export_snapshot(module_id, passage.source, head, authored)
        .unwrap();
    assert_eq!(snapshot.passages, vec![passage]);
    assert_eq!(snapshot.zones.len(), 2);
    let exported = build_module_with_origin(
        &temp.0.join("exports"),
        &snapshot,
        Fixture::metadata(),
        fixture.catalog,
        fixture.payloads,
        None,
    )
    .unwrap();
    let package = orpmod::inspect(&exported.package_path, false).unwrap();
    assert_eq!(package.passages, vec![passage]);
    assert_eq!(
        package.compatibility.module_api_version,
        MODULE_PASSAGES_API_VERSION
    );
    for area in [passage.source, passage.destination] {
        let loaded =
            module_runtime::load(&exported.package_path, area, Some(&temp.0.join("cache")))
                .unwrap();
        assert_eq!(loaded.manifest, package);
        assert_eq!(loaded.zone.head().base.terrain.area_id, area);
        let head = loaded.zone.head();
        let (session, roster) =
            module_runtime::prepare_cooperative_party(head, head.content_hash().unwrap(), 4)
                .unwrap();
        assert_eq!(roster.len(), 4);
        assert_eq!(session.document().area_id, area);
    }
    assert_eq!(exported.module_hash, Some(snapshot.content_hash().unwrap()));
    assert_eq!(
        exported.module_hash,
        Some(workspace.module_content_hash(module_id).unwrap())
    );
    assert_ne!(exported.module_hash, Some(revision_without_passages));
    println!(
        "passage package_sha256={} transport_sha256={} source={} destination={} playable_seats_per_area=4",
        exported.package_sha256,
        exported.transport_manifest_sha256,
        passage.source,
        passage.destination,
    );
    let mut incompatible = package;
    incompatible.passages[0].door = template.player;
    let source_archive = snapshot
        .zones
        .iter()
        .find(|zone| zone.area_id == passage.source)
        .unwrap();
    assert!(
        incompatible
            .validate_zone_archive(passage.source, &source_archive.bytes)
            .is_err()
    );
    incompatible.passages[0] = passage;
    incompatible.compatibility.module_api_version -= 1;
    assert!(incompatible.validate().is_err());
}

#[test]
fn module_export_refuses_revised_duplicate_and_inconsistent_areas_before_output() {
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    let mut snapshot = aggregate_snapshot(&mut fixture);
    let root = temp.0.join("exports");
    let original = snapshot.zones[1].head_hash;
    snapshot.zones[1].head_hash = bytes_sha256(b"stale area");
    assert!(
        build_module_with_origin(
            &root,
            &snapshot,
            Fixture::metadata(),
            fixture.catalog.clone(),
            fixture.payloads.clone(),
            None
        )
        .is_err()
    );
    assert!(!root.exists());
    snapshot.zones[1].head_hash = original;
    let mut zone = ZoneEditSession::from_archive_bytes(&snapshot.zones[1].bytes).unwrap();
    let mut document = zone.head().corrections.gameplay.as_deref().unwrap().clone();
    document.profile.attack_damage = 99;
    let request = zone
        .head()
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic("builder/inconsistent"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    snapshot.zones[1].head_hash = zone.head().content_hash().unwrap();
    snapshot.zones[1].bytes = zone.archive_bytes().unwrap();
    assert!(
        build_module_with_origin(
            &root,
            &snapshot,
            Fixture::metadata(),
            fixture.catalog.clone(),
            fixture.payloads.clone(),
            None
        )
        .is_err()
    );
    assert!(!root.exists());
    snapshot.zones[1].area_id = snapshot.primary_area;
    assert!(
        build_module_with_origin(
            &root,
            &snapshot,
            Fixture::metadata(),
            fixture.catalog,
            fixture.payloads,
            None
        )
        .is_err()
    );
    assert!(!root.exists());
}

#[test]
fn export_refuses_unsupported_companions_retained_only_in_undo_history() {
    use forge_project::zone_authoring::placements::{
        ManualPlacement, ParticlePackageReference, PhysicsPackageReference, PlacementEdit,
    };

    let temp = Temp::new();
    for particle in [false, true] {
        let mut fixture = Fixture::new(false);
        let asset = &fixture.catalog.assets[0];
        let mut object = ManualPlacement {
            id: EntityId::deterministic("history-only-companion"),
            name: "Historical companion".into(),
            asset_id: asset.id,
            asset_hash: asset.payload.sha256,
            physics: None,
            particles: None,
            local_lights: None,
            transform: Transform::IDENTITY,
            locked: false,
        };
        if particle {
            object.particles = Some(Box::new(ParticlePackageReference {
                schema_version: 1,
                carrier_sha256: object.asset_hash,
                manifest_sha256: bytes_sha256(b"particle-manifest"),
                package_sha256: bytes_sha256(b"particle-package"),
            }));
        } else {
            object.physics = Some(Box::new(PhysicsPackageReference {
                schema_version: 1,
                carrier_sha256: object.asset_hash,
                manifest_sha256: bytes_sha256(b"physics-manifest"),
                package_sha256: bytes_sha256(b"physics-package"),
            }));
        }
        for (key, action) in [
            (
                "insert",
                PlacementEdit::Insert {
                    placement: object.clone(),
                },
            ),
            ("remove", PlacementEdit::Remove { id: object.id }),
        ] {
            let request = fixture
                .zone
                .head()
                .prepare_placement(CommandId::deterministic(key), action)
                .unwrap();
            fixture.zone.execute(&request).unwrap();
        }
        let output = temp.0.join(if particle { "particle" } else { "physics" });
        let error = fixture.build(&output).unwrap_err();
        assert!(error.contains("physics and particle companion"));
        assert!(!output.exists());
    }
}

#[test]
fn procedural_module_allows_only_a_valid_empty_catalog_without_asset_references() {
    let temp = Temp::new();
    let terrain = new_terrain("procedural-empty", "start", "Carte").unwrap();
    let mut zone = ZoneEditSession::from_initial_terrain(terrain).unwrap();
    let area = zone.head().base.terrain.area_id;
    let module = ModuleId::deterministic("procedural-empty-module");
    let player = EntityId::deterministic("procedural-empty-player");
    let npc = EntityId::deterministic("procedural-empty-npc");
    let gameplay = serde_json::from_value(json!({
        "schema":"forge.gameplay","version":1,"module_id":module,"area_id":area,"player":player,
        "profile":{"id":"forge.gate3-minimal","version":1,"interaction_range_m":3.0,
            "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,
            "max_action_receipts":512,"max_events_per_tick":128},
        "actors":[{"id":player,"name":"Player","role":"player","position":{"x":0.0,"y":0.0,"z":0.0},
            "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false},
            {"id":npc,"name":"Keeper","role":"friendly","position":{"x":0.0,"y":0.0,"z":-2.0},
            "max_vitality":100,"protection":0,"inventory_capacity":12,"dialogue":null,"patrol":[],"flees_danger":false}],
        "objects":[],"items":[],"places":[],"dialogues":[],"quests":[]
    })).unwrap();
    let request = zone
        .head()
        .prepare_gameplay(
            Some(gameplay),
            CommandId::deterministic("procedural-empty-gameplay"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let catalog = GovernedImportCatalog {
        schema: GOVERNED_IMPORT_SCHEMA.into(),
        schema_version: GOVERNED_IMPORT_VERSION,
        assets: Vec::new(),
    };
    let exported = build_zone(
        &temp.0.join("valid"),
        &zone.archive_bytes().unwrap(),
        zone.head().content_hash().unwrap(),
        Fixture::metadata(),
        catalog.clone(),
        BTreeMap::new(),
    )
    .unwrap();
    let admitted = orpmod::inspect(&exported.package_path, false).unwrap();
    assert!(admitted.assets.is_empty());
    let mut invalid = catalog.clone();
    invalid.schema_version += 1;
    assert!(
        build_zone(
            &temp.0.join("bad-schema"),
            &zone.archive_bytes().unwrap(),
            zone.head().content_hash().unwrap(),
            Fixture::metadata(),
            invalid,
            BTreeMap::new()
        )
        .is_err()
    );
    let pin = VisualAssetPin {
        asset_id: AssetId::deterministic("absent-mesh"),
        sha256: bytes_sha256(b"absent"),
    };
    let binding = GameplayVisualBinding {
        area_id: area,
        entity_id: npc,
        asset: pin,
        local_transform: Transform::from_translation(Vec3::new(0.0, 0.0, 0.0)),
    };
    let request = zone
        .head()
        .prepare_gameplay_visuals(
            Some(vec![binding]),
            &[pin],
            CommandId::deterministic("procedural-empty-missing-asset"),
        )
        .unwrap();
    zone.execute(&request).unwrap();
    let error = build_zone(
        &temp.0.join("missing-asset"),
        &zone.archive_bytes().unwrap(),
        zone.head().content_hash().unwrap(),
        Fixture::metadata(),
        catalog,
        BTreeMap::new(),
    )
    .unwrap_err();
    assert!(error.contains("no exact governed mesh revision"));
}
