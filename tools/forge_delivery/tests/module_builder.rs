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
#[path = "module_builder/audio_packages.rs"]
mod audio_packages;
#[path = "module_builder/economy_profiles.rs"]
mod economy_profiles;
#[path = "module_builder/fish_packages.rs"]
mod fish_packages;
#[path = "module_builder/game_rules.rs"]
mod game_rules;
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
#[path = "module_builder/player_body.rs"]
mod player_body;
#[path = "module_builder/player_follow.rs"]
mod player_follow;
#[path = "module_builder/rectangular_runtime.rs"]
mod rectangular_runtime;
#[path = "module_builder/scene_look.rs"]
mod scene_look;
#[path = "module_builder/terrain_packages.rs"]
mod terrain_packages;
#[path = "module_builder/vault_packages.rs"]
mod vault_packages;
#[path = "support/water_package.rs"]
mod water_fixture;
#[path = "module_builder/wind.rs"]
mod wind;
#[path = "module_builder/zone_admission.rs"]
mod zone_admission;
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
        Self::new_project("builder-review", raster)
    }
    fn new_project(project: &str, raster: bool) -> Self {
        let mut terrain = new_terrain(project, "camp", "Le camp").unwrap();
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
                    contact_anchor: None,
                    animation: None,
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

/// Reuse the authored ford geometry from gameplay_navigation. This validates
/// archive/export continuity, not an installed graphical traversal.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "The complete ford, quest, regeneration and export share one pinned fixture"
)]
fn ford_regeneration_undo_reopen_and_export_preserve_passage_and_quest() {
    use forge_gameplay::{
        ItemDefinition, ObjectDefinition, ObjectKind, ObjectPhysics, QuestDefinition,
    };
    use forge_project::{
        RiverControlPoint, RiverElevationPolicy, RiverPathAlgorithm,
        module_package::{MODULE_PASSAGE_QUEST_API_VERSION, ModulePassage},
        zone_authoring::{
            paths::{AuthoredPath, PathEdit, PathPoint},
            rivers::{AuthoredRiver, RiverEdit},
            session::{ZoneAction, ZoneRequest},
        },
    };
    use forge_world::{TerrainGenerationPlan, river_projection};
    let temp = Temp::new();
    let mut fixture = Fixture::new(false);
    let mut snapshot = aggregate_snapshot(&mut fixture);
    let mut zone = ZoneEditSession::from_archive_bytes(&snapshot.zones[0].bytes).unwrap();
    let mut document = zone.head().corrections.gameplay.as_deref().unwrap().clone();
    let door = EntityId::deterministic("ford-delivery/mill-door");
    let quest = EntityId::deterministic("ford-delivery/quest");
    let item = EntityId::deterministic("ford-delivery/item");
    document.items.push(ItemDefinition {
        id: item,
        name: "Jeton".into(),
        max_stack: 1,
        rules: None,
    });
    document.quests.push(QuestDefinition {
        id: quest,
        name: "Retrouver le jeton".into(),
        giver: document.actors[1].id,
        required_item: item,
        required_quantity: 1,
        reward_item: None,
        reward_quantity: 0,
    });
    let dialogue = EntityId::deterministic("ford-delivery/dialogue");
    let start = EntityId::deterministic("ford-delivery/start");
    let active = EntityId::deterministic("ford-delivery/active");
    document.actors[1].dialogue = Some(dialogue);
    document.dialogues.push(forge_gameplay::DialogueDefinition {
        id: dialogue,
        start,
        nodes: vec![
            forge_gameplay::DialogueNode {
                id: start,
                text: "Retrouvez le jeton.".into(),
                choices: vec![forge_gameplay::DialogueChoice {
                    id: EntityId::deterministic("ford-delivery/accept"),
                    text: "Je vais le chercher.".into(),
                    condition: forge_gameplay::Condition::Quest {
                        quest,
                        status: forge_gameplay::QuestStatus::Available,
                    },
                    effects: vec![forge_gameplay::DialogueEffect::AcceptQuest { quest }],
                    next: Some(active),
                }],
            },
            forge_gameplay::DialogueNode {
                id: active,
                text: "Avez-vous trouvé le jeton ?".into(),
                choices: vec![forge_gameplay::DialogueChoice {
                    id: EntityId::deterministic("ford-delivery/complete"),
                    text: "Le voici.".into(),
                    condition: forge_gameplay::Condition::HasItem { item, quantity: 1 },
                    effects: vec![forge_gameplay::DialogueEffect::CompleteQuest { quest }],
                    next: None,
                }],
            },
        ],
    });
    document.objects.push(ObjectDefinition {
        id: EntityId::deterministic("ford-delivery/pickup"),
        name: "Jeton".into(),
        position: Vec3::new(1.0, 1.0, 0.0),
        kind: ObjectKind::Pickup { item, quantity: 1 },
        physics: ObjectPhysics::default(),
    });
    document.objects.push(ObjectDefinition {
        id: door,
        name: "Porte du moulin".into(),
        position: Vec3::new(21.0, 1.0, -6.0),
        kind: ObjectKind::Door {
            initially_open: false,
        },
        physics: ObjectPhysics::default(),
    });
    let creator = snapshot.creator.as_mut().unwrap();
    creator
        .required_capabilities
        .extend(document.used_capabilities());
    creator.required_capabilities.sort_unstable();
    creator.required_capabilities.dedup();
    document
        .creator
        .as_mut()
        .unwrap()
        .required_capabilities
        .clone_from(&creator.required_capabilities);
    let mut neighbor = ZoneEditSession::from_archive_bytes(&snapshot.zones[1].bytes).unwrap();
    let mut neighbor_doc = creator
        .apply_to(neighbor.head().corrections.gameplay.as_deref().unwrap())
        .unwrap();
    let return_door = EntityId::deterministic("ford-delivery/return-door");
    neighbor_doc.objects.push(ObjectDefinition {
        id: return_door,
        name: "Porte de retour".into(),
        position: Vec3::new(2.0, 1.0, 0.0),
        kind: ObjectKind::Door {
            initially_open: false,
        },
        physics: ObjectPhysics::default(),
    });
    let edit = neighbor
        .head()
        .prepare_gameplay(
            Some(neighbor_doc),
            CommandId::deterministic("ford-delivery/neighbor-profile"),
        )
        .unwrap();
    neighbor.execute(&edit).unwrap();
    snapshot.zones[1].head_hash = neighbor.head().content_hash().unwrap();
    snapshot.zones[1].bytes = neighbor.archive_bytes().unwrap();
    let unchanged = snapshot.zones[1].bytes.clone();
    let edit = zone
        .head()
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic("ford-delivery/gameplay"),
        )
        .unwrap();
    zone.execute(&edit).unwrap();
    let building = forge_project::zone_authoring::buildings::AuthoredBuilding {
        id: EntityId::deterministic("ford-delivery/mill"),
        name: "Moulin".into(),
        generator_version: 1,
        origin_m: Vec3::new(21.0, 0.0, -3.0),
        yaw_degrees: 0.0,
        locked: false,
        door_offset_override_m: None,
        dimensions: forge_project::building::RoomDimensions {
            width_m: 8.0,
            depth_m: 6.0,
            clear_height_m: 3.0,
            wall_m: 0.25,
            slab_m: 0.2,
            door_width_m: 1.4,
            door_height_m: 2.2,
            door_offset_x_m: 0.0,
        },
    };
    let edit = zone
        .head()
        .prepare_building(
            CommandId::deterministic("ford-delivery/mill-edit"),
            forge_project::zone_authoring::buildings::BuildingEdit::Insert { building },
        )
        .unwrap();
    zone.execute(&edit).unwrap();
    let terrain = &zone.head().base.terrain;
    let mut water = forge_world::embedded_visual_valley_water_document().unwrap();
    water.project_id = terrain.project_id;
    water.area_id = terrain.area_id;
    water.river.algorithm = RiverPathAlgorithm::PiecewiseLinearV1;
    water.river.elevation_policy = RiverElevationPolicy::AuthoredSurfaceV1;
    water.river.control_points = [-30.0, -6.0, 10.0, 30.0]
        .map(|z| RiverControlPoint {
            center_m: Vec3::new(6.0, 0.1, z),
            surface_width_m: 8.0,
            bed_depth_m: 0.4,
        })
        .to_vec();
    if let forge_project::WaterRefractionProfile::ScreenSpace { max_depth_m, .. } =
        &mut water.optics.refraction
    {
        *max_depth_m = 0.4;
    }
    water.banks.shoulder_width_m = 4.0;
    water.banks.blend_width_m = 4.0;
    water.banks.wet_margin_m = 1.0;
    let mut river = AuthoredRiver {
        id: EntityId::deterministic("ford-delivery/river"),
        water,
        maximum_cut_m: 8.0,
        locked: false,
    };
    let path = AuthoredPath {
        id: EntityId::deterministic("ford-delivery/path"),
        name: "Gué".into(),
        width_m: 3.0,
        shoulder_m: 1.0,
        profile: None,
        locked: false,
        points: [-8.0, 42.0]
            .map(|x_m| PathPoint { x_m, z_m: -6.0 })
            .to_vec(),
    };
    let edit = zone
        .head()
        .prepare_path(
            CommandId::deterministic("ford-delivery/path-edit"),
            PathEdit::Insert { path },
        )
        .unwrap();
    zone.execute(&edit).unwrap();
    let edit = river_projection::prepare_edit(
        zone.head(),
        CommandId::deterministic("ford-delivery/river-insert"),
        RiverEdit::Insert {
            river: river.clone(),
        },
    )
    .unwrap();
    zone.execute(&edit).unwrap();
    river.water.river.control_points[1].center_m.x = 8.0;
    let edit = river_projection::prepare_edit(
        zone.head(),
        CommandId::deterministic("ford-delivery/river-move"),
        RiverEdit::Replace { river },
    )
    .unwrap();
    zone.execute(&edit).unwrap();
    let retained = zone.head().corrections.clone();
    let before = zone.head().base.clone();
    let mut regenerated = before.clone();
    regenerated.terrain.seed += 1;
    regenerated.terrain.height_sampling.amplitude_m = 0.15;
    regenerated.generator.inputs_hash = regenerated.terrain.content_hash().unwrap();
    let edit = zone
        .head()
        .prepare_regeneration(
            regenerated.clone(),
            CommandId::deterministic("ford-delivery/regenerate"),
        )
        .unwrap();
    zone.execute(&edit).unwrap();
    assert_eq!(zone.head().corrections, retained);
    let history = |zone: &ZoneEditSession, action, key| ZoneRequest {
        command_id: CommandId::deterministic(key),
        expected_revision: zone.head().revision,
        expected_hash: zone.head().content_hash().unwrap(),
        action,
    };
    zone.execute(&history(&zone, ZoneAction::Undo, "ford-delivery/undo"))
        .unwrap();
    assert_eq!(zone.head().base, before);
    zone.execute(&history(&zone, ZoneAction::Redo, "ford-delivery/redo"))
        .unwrap();
    assert_eq!(zone.head().base, regenerated);
    assert_eq!(zone.head().corrections, retained);
    let regenerated_terrain = river_projection::project(zone.head()).unwrap().terrain;
    let regenerated_plan = TerrainGenerationPlan::from_document(&regenerated_terrain).unwrap();
    zone.execute(&history(&zone, ZoneAction::Undo, "ford-delivery/restore"))
        .unwrap();
    let bytes = zone.archive_bytes().unwrap();
    let reopened = ZoneEditSession::from_archive_bytes(&bytes).unwrap();
    assert_eq!(reopened.head().corrections, retained);
    assert_eq!(reopened.head().base, before);
    let terrain = river_projection::project(reopened.head()).unwrap().terrain;
    let expected_hash = terrain.content_hash().unwrap();
    let plan = TerrainGenerationPlan::from_document(&terrain).unwrap();
    assert!(
        [(-8.0, -6.0), (0.0, 0.0), (8.0, -6.0), (35.0, 15.0)]
            .into_iter()
            .any(|(x, z)| (regenerated_plan.height_at(x, z).unwrap()
                - plan.height_at(x, z).unwrap())
            .abs()
                > 0.00001)
    );
    let ford_height = plan.height_at(8.0, -6.0).unwrap();
    assert!(ford_height < 0.0);
    assert_eq!(
        forge_world::path_surface::project(reopened.head())
            .unwrap()
            .terrain_hash,
        expected_hash
    );
    snapshot.zones[0].head_hash = reopened.head().content_hash().unwrap();
    snapshot.zones[0].bytes = bytes;
    snapshot.primary_head = snapshot.zones[0].head_hash;
    snapshot.passages.push(ModulePassage {
        source: snapshot.zones[0].area_id,
        door,
        destination: snapshot.zones[1].area_id,
        required_quest: Some(quest),
        arrival: Some(forge_project::module_package::PassageArrival {
            version: 1,
            position_mm: [0, 1000, 0],
            facing_millidegrees: 90_000,
        }),
    });
    snapshot.passages.push(ModulePassage {
        source: snapshot.zones[1].area_id,
        door: return_door,
        destination: snapshot.zones[0].area_id,
        required_quest: None,
        arrival: Some(forge_project::module_package::PassageArrival {
            version: 1,
            position_mm: [20_000, 1000, -8000],
            facing_millidegrees: 0,
        }),
    });
    let exported = build_module_with_origin(
        &temp.0.join("exports-ford"),
        &snapshot,
        Fixture::metadata(),
        fixture.catalog.clone(),
        fixture.payloads.clone(),
        None,
    )
    .unwrap();
    let manifest = orpmod::inspect(&exported.package_path, false).unwrap();
    assert!(manifest.compatibility.module_api_version >= MODULE_PASSAGE_QUEST_API_VERSION);
    assert_eq!(manifest.passages, snapshot.passages);
    for cache in ["warm", "cold"] {
        let loaded = module_runtime::load(
            &exported.package_path,
            snapshot.primary_area,
            Some(&temp.0.join(cache)),
        )
        .unwrap();
        assert_eq!(loaded.archive, snapshot.zones[0].bytes);
        assert_exported_ford_route(&loaded, &exported, &temp.0);
        assert_eq!(loaded.zone.head().corrections, retained);
        let loaded_terrain = river_projection::project(loaded.zone.head())
            .unwrap()
            .terrain;
        assert_eq!(loaded_terrain.content_hash().unwrap(), expected_hash);
        assert_eq!(
            TerrainGenerationPlan::from_document(&loaded_terrain)
                .unwrap()
                .height_at(8.0, -6.0)
                .unwrap(),
            ford_height
        );
        let other = module_runtime::load(
            &exported.package_path,
            snapshot.zones[1].area_id,
            Some(&temp.0.join(cache)),
        )
        .unwrap();
        assert_eq!(other.archive, unchanged);
    }
    let mut blocked = ZoneEditSession::from_archive_bytes(&snapshot.zones[1].bytes).unwrap();
    let mut blocked_doc = blocked
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let obstacle = EntityId::deterministic("ford-delivery/arrival-blocker");
    blocked_doc.objects.push(ObjectDefinition {
        id: obstacle,
        name: "Obstacle".into(),
        position: Vec3::new(0.0, 1.0, 0.0),
        kind: ObjectKind::Prop,
        physics: ObjectPhysics::default(),
    });
    let edit = blocked
        .head()
        .prepare_gameplay(
            Some(blocked_doc),
            CommandId::deterministic("ford-delivery/block-arrival"),
        )
        .unwrap();
    blocked.execute(&edit).unwrap();
    snapshot.zones[1].head_hash = blocked.head().content_hash().unwrap();
    snapshot.zones[1].bytes = blocked.archive_bytes().unwrap();
    snapshot.workspace_hash = Some(bytes_sha256(b"blocked ford fixture"));
    let negative = build_module_with_origin(
        &temp.0.join("exports-ford-blocked"),
        &snapshot,
        Fixture::metadata(),
        fixture.catalog,
        fixture.payloads,
        None,
    )
    .unwrap();
    let loaded = module_runtime::load(
        &negative.package_path,
        snapshot.zones[1].area_id,
        Some(&temp.0.join("blocked-cache")),
    )
    .unwrap();
    assert!(
        loaded
            .zone
            .head()
            .corrections
            .gameplay
            .as_deref()
            .unwrap()
            .object(obstacle)
            .is_some()
    );
    assert_eq!(loaded.manifest.passages, snapshot.passages);
    if let Some(name) = std::env::var_os("FORGE_FORD_REPLAY") {
        persist_ford_replay(&name, &exported, &negative);
    }
}

fn assert_exported_ford_route(
    loaded: &module_runtime::LoadedModuleZone,
    exported: &ExportedModule,
    profile_root: &std::path::Path,
) {
    use forge_delivery::installed_modules::{
        AdmittedSoloRoute, admit_linked_solo_route, linked_solo_route,
    };
    let save = profile_root
        .join("games")
        .join(loaded.manifest.project_id.to_string())
        .join("saves");
    let revision = exported.transport_manifest_sha256.parse().unwrap();
    let route = linked_solo_route(&loaded.package_root, &save, exported.area_id, revision).unwrap();
    let Some(AdmittedSoloRoute::RoundTrip(rules)) = route else {
        panic!("expected reciprocal V2 route")
    };
    assert_eq!(rules.arrivals[0].unwrap().position_mm, [0, 1000, 0]);
    assert_eq!(rules.arrivals[0].unwrap().facing_millidegrees, 90_000);
    assert_eq!(
        rules.arrivals[1].unwrap().position_mm,
        [20_000, 1000, -8000]
    );
    assert_eq!(rules.arrivals[1].unwrap().facing_millidegrees, 0);
    assert!(rules.forward.required_quest.is_some());
    assert_eq!(rules.return_required_quest, None);
    assert!(admit_linked_solo_route(loaded, &save, exported.area_id, revision).is_err());
    assert!(
        linked_solo_route(
            &loaded.package_root,
            profile_root,
            exported.area_id,
            revision
        )
        .is_err()
    );
}

/// Opt-in output for the later installed-game replay. Only a new child of TMP
/// is accepted; ordinary tests retain no packages after completion.
fn persist_ford_replay(name: &std::ffi::OsStr, clear: &ExportedModule, blocked: &ExportedModule) {
    use std::{io::Write, path::Component};
    let path = PathBuf::from(name);
    let mut components = path.components();
    assert!(matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none());
    let root = std::env::temp_dir().join(path);
    fs::create_dir(&root).expect("choose a new replay directory in TMP");
    for (label, exported) in [("clear", clear), ("blocked", blocked)] {
        let filename = format!("{label}.orpmod");
        let mut source = fs::File::open(&exported.package_path).unwrap();
        let mut target = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join(&filename))
            .unwrap();
        std::io::copy(&mut source, &mut target).unwrap();
        drop(target);
        assert_eq!(
            forge_delivery::file_hash(&root.join(&filename)).unwrap(),
            exported.package_sha256.to_string()
        );
        let descriptor = serde_json::json!({
            "package": filename, "sha256": exported.package_sha256,
            "transport_manifest_sha256": exported.transport_manifest_sha256,
            "module_id": exported.module_id, "entry_area": exported.area_id,
            "entry_head": exported.head_hash,
        });
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join(format!("{label}.json")))
            .unwrap();
        file.write_all(&serde_json::to_vec_pretty(&descriptor).unwrap())
            .unwrap();
    }
    println!("Ford replay candidates: {}", root.display());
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
        required_quest: None,
        source: source.area_id,
        door: EntityId::deterministic("passage/door"),
        destination: destination.area_id,
        arrival: None,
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
        contact_anchor: None,
        animation: None,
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
