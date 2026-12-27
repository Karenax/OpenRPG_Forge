//! Native, read-only implementation of the private Asset Vault library.
//!
//! The registry is the authority for the imported metadata.  Nothing in this
//! module accepts a client-supplied filesystem path, and the Vault is never
//! written to.
use crate::asset_library_protocol::{
    LibraryCard, LibraryDetail, LibraryFacets, LibraryModel, LibraryPage, LibraryQuery,
    LibraryRequest, LibraryResponse, VaultAttestationReport, VaultAttestationReportAbsence,
    VaultAttestationReportState, VaultAttestedAnchorReport, VaultTrustedAnchorWire, vault_asset_id,
};
use forge_assets::source_graph_bundle::derived_texture_attestations::{
    VaultAttestationAbsenceReason, VaultAttestationAdmission, VaultAttestationError,
    VaultAttestationRequest, read_vault_derived_attestations,
};
use forge_assets::source_graph_bundle::{VaultAttestedAnchor, VaultTrustedAnchor};
use serde_json::Value;
#[cfg(test)]
mod companion_storage_tests;
mod history;
mod legacy;
mod module_export;
mod particle_transport;
mod physics_transport;
mod pipeline_lod_binding;
mod relevance;
mod semantic;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

const MAX_JSON: u64 = 64 * 1024 * 1024;
// The current private Vault references about 273 MiB of JSON across 46 packs.
// Keep a bounded aggregate while allowing that library and reasonable growth;
// individual files and the number of packs/assets remain separately bounded.
const MAX_TOTAL_JSON: u64 = 512 * 1024 * 1024;
const MAX_PACKS: usize = 1024;
const MAX_ASSETS: usize = 100_000;
const MAX_ID: usize = 512;
const MAX_QUERY: usize = 256;
const MAX_THUMBNAIL: u64 = 512 * 1024;
const MAX_ATTESTATION_SIDECAR: u64 = 1024 * 1024;
const MAX_MODEL: u64 = crate::asset_library_model_wire::MAX_MODEL_BYTES as u64;
const MAX_SOURCE_SUPPORT: u64 = 256 * 1024 * 1024;
const DEFAULT_LIMIT: usize = 24;
const MAX_LIMIT: usize = 48;
const SOURCE_SUPPORT_REGISTRY: &str = "metadata/asset-source-support-registry.v1.json";
const ASSET_IMPORT_LOCK: &str = "metadata/asset-import.lock";

// A source card and a converted model may use the same original identity in
// different pipeline packs. Remove only the syntactic pack-variant marker;
// the full asset name, original GUID and LOD suffix remain part of the key.
fn counterpart_identity(id: &str) -> String {
    if let Some((base, rest)) = id.split_once(".variant-")
        && let Some((variant, asset)) = rest.split_once('.')
        && !variant.is_empty()
        && variant.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return format!("{base}.{asset}");
    }
    id.to_owned()
}

// A unified converted model may own its historical numerical LOD identities
// (`<owner>-lod1`, `<owner>-lod2`, ...). The canonical medieval importer
// records those LOD source cards as `converted_counterpart` aliases of the
// unified owner. This is an explicit child identity, not a separate family.
fn numeric_lod_alias(owner: &str, retired: &str) -> bool {
    let Some(number) = retired
        .strip_prefix(owner)
        .and_then(|rest| rest.strip_prefix("-lod"))
    else {
        return false;
    };
    !number.is_empty()
        && number.len() <= 3
        && !number.starts_with('0')
        && number.bytes().all(|byte| byte.is_ascii_digit())
}

// Compare the Unity asset path while retaining every segment except the render
// pipeline. The Vault prefix on source_file is not part of the Unity path.
fn pipeline_asset_key(path: &str) -> Option<String> {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    let start = if normalized.starts_with("assets/") {
        0
    } else {
        normalized.find("/assets/")? + 1
    };
    let asset = &normalized[start..];
    let mut found = false;
    let mut result = Vec::new();
    for part in asset.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        if matches!(part, "urp" | "hdrp" | "hdrp(default)" | "hdrp (default)") {
            if found {
                return None;
            }
            found = true;
            result.push("<pipeline>");
        } else {
            result.push(part);
        }
    }
    found.then(|| result.join("/"))
}

fn converted_pipeline_counterpart(
    owner: &Value,
    source: &Value,
    variation: &Value,
    owner_pack: &str,
) -> bool {
    let Some(source_pack) = source.get("pack_id").and_then(Value::as_str) else {
        return false;
    };
    if source_pack.split(".variant-").next() != owner_pack.split(".variant-").next() {
        return false;
    }
    let Some(owner_prefab) = owner
        .get("source_prefab")
        .and_then(Value::as_str)
        .and_then(pipeline_asset_key)
    else {
        return false;
    };
    let Some(source_prefab) = source
        .get("source_file")
        .and_then(Value::as_str)
        .and_then(pipeline_asset_key)
    else {
        return false;
    };
    let Some(owner_mesh) = owner
        .get("source_fbx")
        .and_then(Value::as_str)
        .and_then(pipeline_asset_key)
    else {
        return false;
    };
    let Some(components) = source.get("source_components").and_then(Value::as_array) else {
        return false;
    };
    if components.len() != 1 {
        return false;
    }
    let component = &components[0];
    let source_mesh = component
        .get("mesh_source")
        .and_then(Value::as_str)
        .and_then(pipeline_asset_key);
    let pin = variation.get("fbx_sha256").and_then(Value::as_str);
    owner_prefab == source_prefab
        && source_mesh.as_deref() == Some(owner_mesh.as_str())
        && pin.is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        && component.get("mesh_source_sha256").and_then(Value::as_str) == pin
}

#[derive(Clone, Debug)]
struct StoredAsset {
    card: LibraryCard,
    details: Arc<Value>,
    profile: Value,
    catalog_asset: Arc<Value>,
    license: String,
    model_path: Option<String>,
    source_path: Option<String>,
    preview: Option<(PathBuf, String)>,
    catalog_root: Option<PathBuf>,
    preview_reference: Option<String>,
}

#[derive(Clone, Debug)]
struct SourceSupportCatalog {
    registry_raw: Vec<u8>,
    catalog_raw: Vec<u8>,
}

struct CatalogIndex {
    assets: Vec<Arc<Value>>,
    by_id: HashMap<String, usize>,
    root: PathBuf,
}

#[derive(Default)]
struct BuildCache {
    catalogs: HashMap<PathBuf, CatalogIndex>,
    canonical_paths: HashMap<(PathBuf, String), PathBuf>,
    #[cfg(test)]
    stats: BuildCacheStats,
}

#[cfg(test)]
#[derive(Clone, Debug, Default)]
struct BuildCacheStats {
    canonical_hits: usize,
    canonical_misses: usize,
    profile_lookups: usize,
    catalog_lookups: usize,
    catalog_cache_hits: usize,
    catalog_cache_misses: usize,
}

#[derive(Clone, Debug)]
struct Snapshot {
    revision: String,
    registry_raw: Vec<u8>,
    source_support_registry_raw: Option<Vec<u8>>,
    assets: Vec<StoredAsset>,
    by_id: HashMap<String, usize>,
    legacy_sources: HashMap<String, StoredAsset>,
    #[cfg(test)]
    build_cache_stats: BuildCacheStats,
}

/// Read-only, bounded view over an Asset Vault rooted at `root`.
#[derive(Debug)]
pub struct Library {
    root: PathBuf,
    reference_root: PathBuf,
    previous_root: Option<PathBuf>,
    snapshot: Option<Snapshot>,
    semantic: Option<semantic::SemanticSearch>,
    #[cfg(test)]
    physical_access_checks: std::cell::Cell<usize>,
    #[cfg(test)]
    after_build_hook: Option<fn(&Path)>,
    #[cfg(test)]
    before_reply_hook: Option<fn(&Path)>,
}

impl BuildCache {
    fn safe_absolute(&mut self, library: &Library, value: &str) -> Result<PathBuf, String> {
        let path = Path::new(value);
        if !path.is_absolute() {
            return Err("chemin absolu attendu".to_owned());
        }
        let key = (library.root.clone(), value.to_owned());
        if let Some(cached) = self.canonical_paths.get(&key).cloned() {
            inside(&library.root, &cached)?;
            ensure_path_exists(&cached)?;
            #[cfg(test)]
            {
                self.stats.canonical_hits += 1;
            }
            return Ok(cached);
        }
        let canonical = library.safe_absolute(value)?;
        self.canonical_paths.insert(key, canonical.clone());
        #[cfg(test)]
        {
            self.stats.canonical_misses += 1;
        }
        Ok(canonical)
    }

    fn catalog_model_path(
        &mut self,
        library: &Library,
        base: &Path,
        value: &str,
    ) -> Result<Option<PathBuf>, String> {
        validate_relative(value)?;
        let key = (base.to_path_buf(), value.to_owned());
        if let Some(cached) = self.canonical_paths.get(&key).cloned() {
            inside(base, &cached)?;
            inside(&library.root, &cached)?;
            if ensure_path_exists(&cached).is_err() {
                self.canonical_paths.remove(&key);
                return Ok(None);
            }
            #[cfg(test)]
            {
                self.stats.canonical_hits += 1;
            }
            return Ok(Some(cached));
        }
        let joined = base.join(value);
        match joined.canonicalize() {
            Ok(canonical) => {
                inside(base, &canonical)?;
                inside(&library.root, &canonical)?;
                self.canonical_paths.insert(key, canonical.clone());
                #[cfg(test)]
                {
                    self.stats.canonical_misses += 1;
                }
                Ok(Some(canonical))
            }
            Err(_) => Ok(None),
        }
    }
}

impl Library {
    pub fn new(root: &Path) -> Result<Self, String> {
        Self::with_previous_root(root, None)
    }

    pub fn with_previous_root(root: &Path, previous_root: Option<PathBuf>) -> Result<Self, String> {
        if previous_root.as_ref().is_some_and(|path| {
            !path.is_absolute()
                || path.file_name().is_none()
                || path
                    .components()
                    .any(|part| matches!(part, Component::ParentDir))
        }) {
            return Err("la racine précédente du Vault doit être un dossier absolu".to_owned());
        }
        // Keep the configured spelling for metadata produced through a root
        // alias (including Windows short paths). Physical reads use `root`.
        let reference_root = std::path::absolute(root)
            .map_err(|error| format!("impossible de résoudre la référence du Vault: {error}"))?;
        let root = root
            .canonicalize()
            .map_err(|error| format!("impossible de résoudre le Vault: {error}"))?;
        if !root.is_dir() {
            return Err("la racine du Vault doit être un répertoire".to_owned());
        }
        Ok(Self {
            root,
            reference_root,
            previous_root,
            snapshot: None,
            semantic: None,
            #[cfg(test)]
            physical_access_checks: std::cell::Cell::new(0),
            #[cfg(test)]
            after_build_hook: None,
            #[cfg(test)]
            before_reply_hook: None,
        })
    }

    /// Configure only from a native workspace, outside the private Vault.
    pub fn enable_semantic_search(&mut self, workspace: &Path) {
        if let Ok(workspace) = workspace.canonicalize()
            && workspace.is_dir()
            && !workspace.starts_with(&self.root)
        {
            self.semantic =
                semantic::SemanticSearch::configured(workspace.join("asset-search-eg2-v1.bin"));
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Request routing retains validation and errors beside each read-only library operation"
    )]
    pub fn execute(&mut self, request: LibraryRequest) -> Result<LibraryResponse, String> {
        // A consolidation swaps the source-support pointer before the model
        // registry. The writer holds this lock for that whole transition;
        // refuse an external read instead of exposing the incomplete pair.
        // The final pin check below still closes the race where a writer
        // acquires the lock after this check.
        self.ensure_no_active_publication()?;
        // An unreadable registry must invalidate the metadata snapshot even on
        // an ordinary request. Restoring identical registry bytes after an
        // error must not permit reuse of stale details or profiles.
        let registry = match self.read_registry() {
            Ok(registry) => registry,
            Err(error) => {
                self.snapshot = None;
                return Err(error);
            }
        };
        let source_support_registry = match self.read_source_support_registry() {
            Ok(registry) => registry,
            Err(error) => {
                self.snapshot = None;
                return Err(error);
            }
        };
        let refresh = matches!(&request, LibraryRequest::Search { query } if query.refresh);
        if refresh
            || self.snapshot.as_ref().is_none_or(|snapshot| {
                snapshot.registry_raw != registry
                    || snapshot.source_support_registry_raw != source_support_registry
            })
        {
            // A failed refresh must not leave an old snapshot available as an
            // implicit fallback on the next ordinary request.
            self.snapshot = None;
            let source_support =
                self.read_source_support_catalog(source_support_registry.as_deref())?;
            let revision = snapshot_revision(&registry, source_support.as_ref());
            let candidate = self.build_snapshot(
                &registry,
                source_support
                    .as_ref()
                    .map(|support| support.catalog_raw.as_slice()),
                source_support_registry.as_deref(),
                revision,
            )?;
            #[cfg(test)]
            if let Some(hook) = self.after_build_hook.take() {
                hook(&self.root);
            }
            self.verify_registry_pins(&registry, source_support_registry.as_deref())?;
            self.snapshot = Some(candidate);
        }
        let response = {
            let snapshot = self.snapshot.as_ref().expect("snapshot was populated");
            if let Some(semantic) = &self.semantic {
                semantic.prepare(&snapshot.revision, || {
                    snapshot
                        .assets
                        .iter()
                        .map(|asset| (asset.card.id.clone(), embedding_text(asset)))
                        .collect()
                });
            }
            match request {
                LibraryRequest::Search { query } => LibraryResponse::Page {
                    page: self.search(snapshot, &query)?,
                },
                LibraryRequest::Details { id, revision } => {
                    let asset = Self::pinned_asset(snapshot, &id, &revision)?;
                    let access = self.resolve_access(asset, true)?;
                    LibraryResponse::Details {
                        detail: Box::new(LibraryDetail {
                            card: asset.card.clone(),
                            details: asset.details.as_ref().clone(),
                            profile: asset.profile.clone(),
                            catalog_asset: asset.catalog_asset.as_ref().clone(),
                            license: asset.license.clone(),
                            model_path: access.model.map(|path| path.display().to_string()),
                            source_path: access.source.map(|path| path.display().to_string()),
                            preview_path: access
                                .preview
                                .map(|(path, _)| path.display().to_string()),
                        }),
                    }
                }
                LibraryRequest::Thumbnail { id, revision } => {
                    let asset = Self::pinned_asset(snapshot, &id, &revision)?;
                    let access = self.resolve_access(asset, false)?;
                    let (path, expected) = access
                        .preview
                        .ok_or_else(|| "vignette absente".to_owned())?;
                    let bytes = read_thumbnail(&path, &expected, &id)?;
                    LibraryResponse::Thumbnail { bytes }
                }
                LibraryRequest::Model { id, revision } => {
                    let asset = Self::pinned_asset(snapshot, &id, &revision)?;
                    LibraryResponse::Model {
                        model: self.read_model(asset)?,
                    }
                }
                LibraryRequest::ModelReference { asset_id, sha256 } => {
                    let mut matches = snapshot
                        .assets
                        .iter()
                        .filter(|asset| vault_asset_id(&asset.card.id) == asset_id);
                    let direct = matches.next();
                    if matches.next().is_some() {
                        return Err("référence du Vault ambiguë".to_owned());
                    }
                    let legacy_match = find_legacy_alias(snapshot, asset_id)?;
                    if direct.is_some() && legacy_match.is_some() {
                        return Err("référence du Vault ambiguë".to_owned());
                    }
                    if direct.is_none()
                        && legacy_match.is_none()
                        && snapshot
                            .legacy_sources
                            .keys()
                            .any(|id| vault_asset_id(id) == asset_id)
                    {
                        return Err("source conservée non plaçable".to_owned());
                    }
                    if let Some((candidate, variant)) = legacy_match {
                        LibraryResponse::Model {
                            model: self.read_legacy_model(candidate, variant, asset_id, sha256)?,
                        }
                    } else {
                        let asset = direct.ok_or("référence du Vault inconnue")?;
                        if asset.card.availability != "converted_model" {
                            return Err("source conservée non plaçable".to_owned());
                        }
                        // Check the saved pin before reading any payload.
                        if forge_core::ContentHash::parse(required(&asset.details, "model_sha256")?)
                            .map_err(|e| e.to_string())?
                            == sha256
                        {
                            LibraryResponse::Model {
                                model: self.read_model(asset)?,
                            }
                        } else {
                            LibraryResponse::Model {
                                model: self.read_historical_model(snapshot, asset, sha256)?,
                            }
                        }
                    }
                }
                LibraryRequest::Attestations { pack, id, revision } => {
                    let asset = Self::pinned_asset(snapshot, &id, &revision)?;
                    if asset.card.pack != pack {
                        return Err("pack d’attestations différent de la fiche".to_owned());
                    }
                    LibraryResponse::Attestations {
                        attestations: self.read_attestations(snapshot, asset, &pack)?,
                    }
                }
                LibraryRequest::SavedAttestations {
                    asset_id,
                    card_id,
                    pack,
                    pack_revision,
                    model_sha256,
                    details_sha256,
                    sidecar_sha256,
                    contract_revision,
                } => {
                    let asset = Self::saved_attested_asset(
                        snapshot,
                        asset_id,
                        &card_id,
                        &pack,
                        model_sha256,
                    )?;
                    let attestations = self.read_attestations(snapshot, asset, &pack)?;
                    if attestations.state != VaultAttestationReportState::AttestedByRegistryPin {
                        return Err("Attestations Vault refusées : carte non attestée".to_owned());
                    }
                    if attestations.pack_revision != pack_revision
                        || attestations.details_sha256 != details_sha256
                        || attestations.sidecar_sha256 != Some(sidecar_sha256)
                        || attestations.contract_revision != contract_revision
                    {
                        return Err("Attestations Vault refusées : pins divergents".to_owned());
                    }
                    LibraryResponse::Attestations { attestations }
                }
            }
        };
        #[cfg(test)]
        if let Some(hook) = self.before_reply_hook.take() {
            hook(&self.root);
        }
        let snapshot = self.snapshot.as_ref().expect("snapshot was populated");
        if let Err(error) = self.verify_registry_pins(
            &snapshot.registry_raw,
            snapshot.source_support_registry_raw.as_deref(),
        ) {
            self.snapshot = None;
            return Err(error);
        }
        Ok(response)
    }

    fn read_model(&self, asset: &StoredAsset) -> Result<LibraryModel, String> {
        if asset.card.availability != "converted_model" {
            return Err("source conservée non plaçable".to_owned());
        }
        let path = self
            .resolve_access(asset, false)?
            .model
            .ok_or("modèle absent")?;
        let (bytes, actual) = read_model_limited(&self.root, &path, MAX_MODEL)?;
        let expected = required(&asset.details, "model_sha256")?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err("empreinte de modèle incohérente".to_owned());
        }
        // Envelope admission only; the existing governed GLB validator must
        // still run before GPU loading. This does not qualify geometry/rendering.
        if bytes.len() < 20
            || &bytes[..4] != b"glTF"
            || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) != 2
            || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
        {
            return Err("enveloppe GLB invalide ou tronquée".to_owned());
        }
        Ok(LibraryModel {
            id: asset.card.id.clone(),
            asset_id: vault_asset_id(&asset.card.id),
            sha256: forge_core::ContentHash::parse(&actual).map_err(|e| e.to_string())?,
            bytes,
        })
    }

    fn pinned_pack_details(
        &self,
        snapshot: &Snapshot,
        pack: &str,
    ) -> Result<(String, Vec<u8>), String> {
        let registry: Value = parse_json(&snapshot.registry_raw, "registre")?;
        let entry = registry
            .get("packs")
            .and_then(|packs| packs.get(pack))
            .ok_or_else(|| "pack d’attestations absent du registre".to_owned())?;
        let pack_revision = entry
            .get("revision")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let pack_path = required(entry, "path")?;
        let details_path = self.safe_relative(&format!("{pack_path}/details.v1.json"))?;
        let details_raw = read_limited(&details_path, MAX_JSON)?;
        let details_pin = entry
            .get("files")
            .and_then(|files| files.get("details.v1.json"))
            .and_then(Value::as_str)
            .ok_or_else(|| "empreinte details absente du registre".to_owned())?;
        if !same_hash(&details_raw, details_pin) {
            return Err(
                "registre ou details modifiés pendant la lecture ; relancez la recherche"
                    .to_owned(),
            );
        }
        Ok((pack_revision, details_raw))
    }

    /// Admit the pinned attestation sidecar for one active card.
    ///
    /// The pack comes from the card, the details document is re-read and checked
    /// against the registry pack pin, and the sidecar is read only through a
    /// canonicalized path confined to the Vault. The registry pin is verified
    /// again by `execute` after this projection is built, so a concurrent
    /// publication cannot be exposed. No GLB, material, derived byte or path
    /// enters the projection.
    fn read_attestations(
        &self,
        snapshot: &Snapshot,
        asset: &StoredAsset,
        pack: &str,
    ) -> Result<VaultAttestationReport, String> {
        let (pack_revision, details_raw) = self.pinned_pack_details(snapshot, pack)?;
        let contract = crate::asset_attestation_contract::tracked_contract();
        let request = VaultAttestationRequest {
            pack: pack.to_owned(),
            id: asset.card.id.clone(),
            registry_sha256: forge_core::bytes_sha256(&snapshot.registry_raw),
        };
        let admission = read_vault_derived_attestations(
            &snapshot.registry_raw,
            &details_raw,
            &request,
            &contract,
            |pointer| {
                let path = self.safe_relative(pointer).map_err(|_| {
                    VaultAttestationError::Read("attestation épinglée hors du Vault".into())
                })?;
                read_limited(&path, MAX_ATTESTATION_SIDECAR).map_err(|_| {
                    VaultAttestationError::Read("attestation épinglée illisible".into())
                })
            },
        )
        .map_err(|error| format!("Attestations Vault refusées : {error}"))?;
        let model_sha256 = asset
            .details
            .get("model_sha256")
            .and_then(Value::as_str)
            .map(forge_core::ContentHash::parse)
            .transpose()
            .map_err(|e| e.to_string())?;
        match admission {
            VaultAttestationAdmission::Absent(absence) => Ok(VaultAttestationReport {
                schema_version:
                    crate::asset_library_protocol::VAULT_ATTESTATION_REPORT_SCHEMA_VERSION,
                asset_id: asset.card.id.clone(),
                pack_id: pack.to_owned(),
                pack_revision,
                state: VaultAttestationReportState::Absent,
                absence: Some(match absence.reason {
                    VaultAttestationAbsenceReason::NoAssetCard => {
                        VaultAttestationReportAbsence::NoAssetCard
                    }
                    VaultAttestationAbsenceReason::NoAttestationPointer => {
                        VaultAttestationReportAbsence::NoAttestationPointer
                    }
                }),
                model_sha256,
                registry_sha256: request.registry_sha256,
                details_sha256: absence.details_sha256,
                sidecar_sha256: None,
                contract_revision: contract.revision.clone(),
                entries: Vec::new(),
            }),
            VaultAttestationAdmission::Present(anchors) => {
                if anchors.asset_id != request.id || anchors.pack_id != request.pack {
                    return Err("attestations liées à une autre fiche".to_owned());
                }
                let Some(model_sha256) = model_sha256 else {
                    return Err("carte attestée sans empreinte de modèle".to_owned());
                };
                Ok(VaultAttestationReport {
                    schema_version:
                        crate::asset_library_protocol::VAULT_ATTESTATION_REPORT_SCHEMA_VERSION,
                    asset_id: asset.card.id.clone(),
                    pack_id: pack.to_owned(),
                    pack_revision,
                    state: VaultAttestationReportState::AttestedByRegistryPin,
                    absence: None,
                    model_sha256: Some(model_sha256),
                    registry_sha256: anchors.registry_sha256,
                    details_sha256: anchors.details_sha256,
                    sidecar_sha256: Some(anchors.sidecar_sha256),
                    contract_revision: anchors.contract_revision,
                    entries: anchors
                        .entries
                        .into_iter()
                        .map(project_attested_anchor)
                        .collect(),
                })
            }
        }
    }

    fn read_legacy_model(
        &self,
        candidate: &StoredAsset,
        variant: &Value,
        asset_id: forge_core::AssetId,
        sha256: forge_core::ContentHash,
    ) -> Result<LibraryModel, String> {
        let retired = required(variant, "retired_id")?;
        let pin = required(variant, "retired_model_sha256")?;
        if vault_asset_id(retired) != asset_id
            || required(variant, "retired_uuid")? != asset_id.to_string()
            || pin != sha256.to_string()
            || variant["original_detail"]["id"].as_str() != Some(retired)
            || variant["original_detail"]["model_sha256"].as_str() != Some(pin)
            || variant["original_profile"]["external_id"].as_str() != Some(retired)
        {
            return Err("référence historique incohérente".to_owned());
        }
        let recipe = &variant["legacy_recipe"];
        let bytes = if recipe.get("schema").and_then(Value::as_str)
            == Some("openrpg.legacy-vault-descriptor.v1")
        {
            if recipe.get("logical_sha256").and_then(Value::as_str) != Some(pin) {
                return Err("empreinte historique incohérente".to_owned());
            }
            let descriptor: forge_delivery::vault_storage::Descriptor =
                serde_json::from_value(recipe["descriptor"].clone())
                    .map_err(|_| "descripteur historique invalide".to_owned())?;
            if descriptor.sha256 != pin
                || recipe.get("logical_bytes").and_then(Value::as_u64) != Some(descriptor.bytes)
            {
                return Err("descripteur historique incohérent".to_owned());
            }
            let bytes = forge_delivery::vault_storage::read_embedded_descriptor(
                &self.root,
                &descriptor,
                MAX_MODEL,
            )?;
            if bytes.len() < 20
                || &bytes[..4] != b"glTF"
                || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) != 2
                || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
                || !same_hash(&bytes, pin)
            {
                return Err("modèle historique invalide".to_owned());
            }
            bytes
        } else if recipe.get("schema").and_then(Value::as_str)
            == Some("openrpg.legacy-inline-glb.v1")
        {
            legacy::reconstruct_inline(recipe, pin)?
        } else {
            let current = self.read_model(candidate)?;
            legacy::reconstruct(&current.bytes, recipe, pin)?
        };
        Ok(LibraryModel {
            id: retired.to_owned(),
            asset_id,
            sha256,
            bytes,
        })
    }

    fn verify_registry_pins(&self, expected: &[u8], support: Option<&[u8]>) -> Result<(), String> {
        let registry = self.read_registry()?;
        let source_support = self.read_source_support_registry()?;
        // A lock appearing while the two pins are being read means that a
        // writer may have started the two-pointer swap. If it completed
        // between reads, the byte comparison still rejects the stale view.
        let locked = self.publication_lock_present()?;
        if locked || registry != expected || source_support.as_deref() != support {
            if locked {
                return Err(
                    "bibliothèque temporairement indisponible pendant la publication ; réessayez"
                        .to_owned(),
                );
            }
            return Err("registre modifié pendant la lecture ; relancez la recherche".to_owned());
        }
        Ok(())
    }

    fn ensure_no_active_publication(&self) -> Result<(), String> {
        if self.publication_lock_present()? {
            return Err(
                "bibliothèque temporairement indisponible pendant la publication ; réessayez"
                    .to_owned(),
            );
        }
        Ok(())
    }

    fn publication_lock_present(&self) -> Result<bool, String> {
        // This is a fixed control path, not client input. Do not use
        // `safe_relative`: an absent lock is the normal quiescent state and
        // canonicalizing it would turn that state into a read error.
        let path = self.root.join(ASSET_IMPORT_LOCK);
        match fs::read(path) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("verrou de publication inaccessible: {error}")),
        }
    }

    /// Explicit read-only audit of indexed model/source-support/preview payloads.
    /// This is deliberately distinct from Search, and never grants qualification.
    /// Purchased archive payloads are read only when `include_archives` is explicit.
    pub fn audit_indexed_integrity(&mut self, include_archives: bool) -> Result<Value, String> {
        // An explicit audit builds fresh metadata and never reuses a prior
        // snapshot. Any initial or final registry failure therefore leaves no
        // stale snapshot available for a subsequent interactive request.
        self.snapshot = None;
        self.ensure_no_active_publication()?;
        let registry = self.read_registry()?;
        let support_registry = self.read_source_support_registry()?;
        let support = self.read_source_support_catalog(support_registry.as_deref())?;
        let revision = snapshot_revision(&registry, support.as_ref());
        let candidate = self.build_snapshot(
            &registry,
            support.as_ref().map(|s| s.catalog_raw.as_slice()),
            support_registry.as_deref(),
            revision.clone(),
        )?;
        self.verify_registry_pins(&registry, support_registry.as_deref())?;
        let mut rows = Vec::with_capacity(candidate.assets.len());
        let mut archives = HashMap::<PathBuf, (String, bool)>::new();
        let mut errors = 0_usize;
        for asset in &candidate.assets {
            let result = (|| -> Result<Value, String> {
                let access = self.resolve_access(asset, true)?;
                let mut preview_checked = false;
                if let Some((path, expected)) = access.preview {
                    read_thumbnail(&path, &expected, &asset.card.id)?;
                    preview_checked = true;
                }
                if include_archives && asset.card.availability == "source_support" {
                    let path = self.safe_relative(required(&asset.details, "source_archive")?)?;
                    let expected = required(&asset.details, "source_archive_sha256")?;
                    if let Some((prior, valid)) = archives.get(&path) {
                        if prior != expected {
                            return Err("SHA divergents pour la même archive".to_owned());
                        }
                        if !valid {
                            return Err("SHA d'archive incohérent".to_owned());
                        }
                    } else {
                        let size = fs::metadata(&path)
                            .map_err(|e| format!("archive inaccessible: {e}"))?
                            .len();
                        let valid = same_file_hash(&path, expected, size)?;
                        archives.insert(path, (expected.to_owned(), valid));
                        if !valid {
                            return Err("SHA d'archive incohérent".to_owned());
                        }
                    }
                }
                Ok(
                    serde_json::json!({"id":asset.card.id,"availability":asset.card.availability,"status":"pass","model_full_sha_checked":access.model.is_some(),"source_and_meta_full_sha_checked":access.source.is_some(),"preview_png_sha_checked":preview_checked}),
                )
            })();
            match result {
                Ok(row) => rows.push(row),
                Err(error) => {
                    errors += 1;
                    rows.push(
                        serde_json::json!({"id":asset.card.id,"status":"refused","error":error}),
                    );
                }
            }
        }
        self.verify_registry_pins(&registry, support_registry.as_deref())?;
        Ok(serde_json::json!({
            "schema":"openrpg.indexed-library-integrity-audit.v1", "revision":revision,
            "registry_sha256":sha256(&registry),"source_support_registry_sha256":support_registry.as_ref().map(|r|sha256(r)),
            "indexed_count":candidate.assets.len(),"passed_count":candidate.assets.len()-errors,"refused_count":errors,
            "archives_requested":include_archives,"unique_archive_payloads_hashed":archives.len(),
            "scope":"Every indexed GLB or source-support source/meta and declared preview. Optional purchased archives referenced by source-support entries only. Raw FBX dependency closures, Unity parity, shader semantics and rendering are not requalified.",
            "runtime_qualified":false,"human_review":false,"placement_qualified":false,"unity_parity":false,"full_import":false,
            "rows":rows
        }))
    }

    fn read_registry(&self) -> Result<Vec<u8>, String> {
        let path = self.safe_relative("metadata/asset-import-registry.v1.json")?;
        read_limited(&path, MAX_JSON)
    }

    fn read_source_support_registry(&self) -> Result<Option<Vec<u8>>, String> {
        let registry_path = self.root.join(SOURCE_SUPPORT_REGISTRY);
        if !registry_path.exists() {
            return Ok(None);
        }
        let registry_path = self.safe_relative(SOURCE_SUPPORT_REGISTRY)?;
        read_limited(&registry_path, MAX_JSON).map(Some)
    }

    fn read_source_support_catalog(
        &self,
        registry_raw: Option<&[u8]>,
    ) -> Result<Option<SourceSupportCatalog>, String> {
        let Some(registry_raw) = registry_raw else {
            return Ok(None);
        };
        let registry: Value = parse_json(registry_raw, "registre des sources conservées")?;
        if registry.get("schema_version").and_then(Value::as_u64) != Some(1) {
            return Err("schéma du registre des sources conservées non pris en charge".to_owned());
        }
        let expected = required(&registry, "sha256")?;
        let catalog_path = self.safe_relative(required(&registry, "path")?)?;
        let catalog_raw = read_limited(&catalog_path, MAX_JSON)?;
        if !same_hash(&catalog_raw, expected) {
            return Err("empreinte du catalogue des sources conservées incohérente".to_owned());
        }
        if registry.get("revision").and_then(Value::as_str) != Some(expected) {
            return Err("révision du catalogue des sources conservées incohérente".to_owned());
        }
        Ok(Some(SourceSupportCatalog {
            registry_raw: registry_raw.to_vec(),
            catalog_raw,
        }))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "Validate all catalogue entries against one registry read and one shared budget"
    )]
    fn build_snapshot(
        &self,
        registry_raw: &[u8],
        source_support_raw: Option<&[u8]>,
        source_support_registry_raw: Option<&[u8]>,
        revision: String,
    ) -> Result<Snapshot, String> {
        let registry: Value = parse_json(registry_raw, "registre")?;
        if registry.get("schema_version").and_then(Value::as_u64) != Some(1) {
            return Err("schéma de registre non pris en charge".to_owned());
        }
        let packs = registry
            .get("packs")
            .and_then(Value::as_object)
            .ok_or_else(|| "packs absent du registre".to_owned())?;
        if packs.len() > MAX_PACKS {
            return Err("trop de packs dans le registre".to_owned());
        }
        let mut assets = Vec::new();
        let mut total_json = registry_raw.len() as u64;
        let mut cache = BuildCache::default();
        for (pack_id, entry) in packs {
            let path = entry
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "chemin de pack absent".to_owned())?;
            let pack_dir = self.safe_relative(path)?;
            let files = entry
                .get("files")
                .and_then(Value::as_object)
                .ok_or_else(|| "empreintes de pack absentes".to_owned())?;
            let details_raw =
                self.checked_pack_file(&pack_dir, files, "details.v1.json", &mut total_json)?;
            let profiles_raw =
                self.checked_pack_file(&pack_dir, files, "profiles.v1.json", &mut total_json)?;
            let details: Value = parse_json(&details_raw, "details")?;
            let profiles: Value = parse_json(&profiles_raw, "profiles")?;
            if details.get("schema_version").and_then(Value::as_u64) != Some(1)
                || profiles.get("schema_version").and_then(Value::as_u64) != Some(1)
                || details.get("pack_id").and_then(Value::as_str) != Some(pack_id)
                || profiles
                    .get("pack_id")
                    .is_some_and(|value| value.as_str() != Some(pack_id))
            {
                return Err(format!("métadonnées incohérentes pour {pack_id}"));
            }
            let profile_list = profiles
                .get("profiles")
                .and_then(Value::as_array)
                .ok_or_else(|| "profiles absent".to_owned())?;
            let entries = details
                .get("assets")
                .and_then(Value::as_array)
                .ok_or_else(|| "assets absent".to_owned())?;
            validate_pack_metadata(pack_id, entries, profile_list)?;
            if assets.len().saturating_add(entries.len()) > MAX_ASSETS {
                return Err("limite d’assets dépassée".to_owned());
            }
            let profile_index = profile_index(profile_list)?;
            for item in entries {
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("<identifiant absent>");
                assets.push(
                    self.make_asset(
                        pack_id,
                        item,
                        profile_list,
                        &profile_index,
                        &mut total_json,
                        &mut cache,
                    )
                    .map_err(|error| format!("{pack_id}/{id}: {error}"))?,
                );
            }
        }
        if let Some(raw) = source_support_raw {
            self.append_source_support_assets(raw, &mut total_json, &mut assets, &mut cache)?;
        }
        let mut by_id = HashMap::with_capacity(assets.len());
        for (index, asset) in assets.iter().enumerate() {
            if asset.card.id.len() > MAX_ID || by_id.insert(asset.card.id.clone(), index).is_some()
            {
                return Err("identifiant d'asset invalide ou dupliqué".to_owned());
            }
        }
        let mut legacy_sources = HashMap::new();
        let mut seen_aliases = BTreeSet::new();
        for asset in &assets {
            let Some(variants) = asset.details.get("consolidated_sources") else {
                continue;
            };
            let converted_owner = asset.card.availability != "source_support";
            let variants = variants.as_array().ok_or("variantes source invalides")?;
            for variant in variants {
                let id = required(variant, "retired_id")?;
                let original = variant
                    .get("original_detail")
                    .ok_or("source originale absente")?;
                let variation = variant.get("source_variation");
                let known_variation = variation
                    == Some(&serde_json::json!({"kind":"lod_thresholds_only"}))
                    || variation == Some(&serde_json::json!({"kind":"lod_collider_only"}))
                    || variation == Some(&serde_json::json!({"kind":"pipeline_light_only"}))
                    || variation == Some(&serde_json::json!({"kind":"prefab_root_name_only"}));
                let distinct_guid =
                    variation == Some(&serde_json::json!({"kind":"shared_source_distinct_guid"}));
                let converted_counterpart =
                    variation == Some(&serde_json::json!({"kind":"converted_counterpart"}));
                let pipeline_counterpart = variation
                    .and_then(|v| v.get("kind"))
                    .and_then(Value::as_str)
                    == Some("converted_pipeline_counterpart")
                    && variation.is_some_and(|v| {
                        converted_pipeline_counterpart(
                            &asset.details,
                            original,
                            v,
                            &asset.card.pack,
                        )
                    });
                let lod_alias = converted_counterpart && numeric_lod_alias(&asset.card.id, id);
                let source_card =
                    original.get("availability").and_then(Value::as_str) == Some("source_support");
                let historical_card = !source_card
                    && lod_alias
                    && original
                        .get("model_sha256")
                        .and_then(Value::as_str)
                        .is_some_and(valid_hash);
                let distinct_preview =
                    variant.get("preserve_distinct_preview") == Some(&Value::Bool(true));
                if converted_owner {
                    let same_identity = |candidate: &str| {
                        counterpart_identity(candidate) == counterpart_identity(id)
                    };
                    let matches_owner = same_identity(&asset.card.id)
                        || asset
                            .details
                            .get("consolidated_variants")
                            .and_then(Value::as_array)
                            .is_some_and(|aliases| {
                                aliases.iter().any(|alias| {
                                    alias
                                        .get("retired_id")
                                        .and_then(Value::as_str)
                                        .is_some_and(same_identity)
                                })
                            });
                    // A numeric LOD alias is either a preserved source card or a
                    // historical converted card; its identity is anchored exactly
                    // on the owner and the card keeps its own verified preview.
                    if !(converted_counterpart && (matches_owner || lod_alias)
                        || pipeline_counterpart)
                        || (!source_card && !historical_card)
                        || original.get("license").and_then(Value::as_str)
                            != Some(asset.license.as_str())
                        || (source_card && !distinct_preview && !lod_alias)
                    {
                        return Err("correspondance de source convertie invalide".to_owned());
                    }
                }
                let allowed_variation = known_variation
                    || distinct_guid
                    || (converted_owner && (converted_counterpart || pipeline_counterpart));
                if id.len() > MAX_ID
                    || required(original, "id")? != id
                    || by_id.contains_key(id)
                    || original
                        .get("consolidated_sources")
                        .is_some_and(|nested| !nested.as_array().is_some_and(Vec::is_empty))
                    || (original.get("source_sha256") != asset.details.get("source_sha256")
                        && !known_variation
                        && !converted_owner)
                    || (variation.is_some() && !allowed_variation)
                    || (original.get("source_meta_sha256")
                        != asset.details.get("source_meta_sha256")
                        && !distinct_guid
                        && !converted_owner)
                    || (original.get("preview_sha256") != asset.details.get("preview_sha256")
                        && !distinct_preview
                        && !lod_alias)
                {
                    return Err("identité ou contenu de variante source invalide".to_owned());
                }
                if !seen_aliases.insert(id.to_owned()) {
                    return Err(
                        "identifiant de variante source dupliqué ou limite dépassée".to_owned()
                    );
                }
                if distinct_guid {
                    self.verify_distinct_guid_metadata(original, &asset.details)?;
                }
                if variation == Some(&serde_json::json!({"kind":"prefab_root_name_only"})) {
                    self.verify_prefab_root_name_only(original, &asset.details)?;
                }
                // Source-support aliases stay directly consultable by their old
                // identity. A historical converted LOD card has no source file
                // closure, so it contributes to search identity only rather than
                // inventing source paths the Vault never recorded.
                if source_card {
                    let legacy = self.make_source_support_asset(original, &mut cache)?;
                    if legacy_sources.insert(id.to_owned(), legacy).is_some()
                        || assets.len().saturating_add(legacy_sources.len()) > MAX_ASSETS
                    {
                        return Err(
                            "identifiant de variante source dupliqué ou limite dépassée".to_owned()
                        );
                    }
                }
            }
        }
        pipeline_lod_binding::validate(self, &assets, &by_id)?;
        Ok(Snapshot {
            revision,
            registry_raw: registry_raw.to_vec(),
            source_support_registry_raw: source_support_registry_raw.map(<[u8]>::to_vec),
            assets,
            by_id,
            legacy_sources,
            #[cfg(test)]
            build_cache_stats: cache.stats,
        })
    }

    fn append_source_support_assets(
        &self,
        raw: &[u8],
        total_json: &mut u64,
        assets: &mut Vec<StoredAsset>,
        cache: &mut BuildCache,
    ) -> Result<(), String> {
        *total_json = total_json.saturating_add(raw.len() as u64);
        if *total_json > MAX_TOTAL_JSON {
            return Err("limite JSON totale dépassée".to_owned());
        }
        let support: Value = parse_json(raw, "catalogue des sources conservées")?;
        if support.get("schema_version").and_then(Value::as_u64) != Some(1) {
            return Err("schéma du catalogue des sources conservées non pris en charge".to_owned());
        }
        let entries = support
            .get("assets")
            .and_then(Value::as_array)
            .ok_or_else(|| "assets absent du catalogue des sources conservées".to_owned())?;
        if assets.len().saturating_add(entries.len()) > MAX_ASSETS {
            return Err("limite d'assets dépassée".to_owned());
        }
        for item in entries {
            let support_pack = required(item, "pack_id")?;
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("<identifiant absent>");
            assets.push(
                self.make_source_support_asset(item, cache)
                    .map_err(|error| format!("{support_pack}/{id}: {error}"))?,
            );
        }
        Ok(())
    }

    fn checked_pack_file(
        &self,
        pack: &Path,
        hashes: &serde_json::Map<String, Value>,
        name: &str,
        total: &mut u64,
    ) -> Result<Vec<u8>, String> {
        let expected = hashes
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("empreinte {name} absente"))?;
        let path = self.safe_from(pack, name)?;
        #[cfg(not(test))]
        let raw = read_limited(&path, MAX_JSON)?;
        #[cfg(test)]
        let raw = if name == "details.v1.json" {
            match std::env::var("OPENRPG_TEST_STAGED_DETAILS") {
                Ok(staged) => {
                    let bytes = read_limited(Path::new(&staged), MAX_JSON)?;
                    if same_hash(&bytes, expected) {
                        bytes
                    } else {
                        read_limited(&path, MAX_JSON)?
                    }
                }
                Err(_) => read_limited(&path, MAX_JSON)?,
            }
        } else {
            read_limited(&path, MAX_JSON)?
        };
        *total = total.saturating_add(raw.len() as u64);
        if *total > MAX_TOTAL_JSON || !same_hash(&raw, expected) {
            return Err(format!("limite ou empreinte invalide pour {name}"));
        }
        Ok(raw)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Asset metadata and provenance are validated before a complete immutable stored asset is returned"
    )]
    fn make_asset(
        &self,
        pack: &str,
        item: &Value,
        profiles: &[Value],
        profile_index: &HashMap<&str, usize>,
        total: &mut u64,
        cache: &mut BuildCache,
    ) -> Result<StoredAsset, String> {
        let id = required(item, "id")?;
        if !id.starts_with(&format!("{pack}.")) {
            return Err(format!("asset hors pack: {id}"));
        }
        #[cfg(test)]
        {
            cache.stats.profile_lookups += 1;
        }
        let profile = profile_index
            .get(id)
            .and_then(|index| profiles.get(*index))
            .cloned()
            .ok_or_else(|| format!("profil absent pour {id}"))?;
        let catalog_reference = required(item, "source_catalog")?;
        let catalog_key = (self.root.clone(), catalog_reference.to_owned());
        let already_loaded = cache
            .canonical_paths
            .get(&catalog_key)
            .filter(|path| cache.catalogs.contains_key(*path))
            .cloned();
        let catalog_path = if let Some(path) = already_loaded {
            inside(&self.root, &path)?;
            #[cfg(test)]
            {
                cache.stats.canonical_hits += 1;
            }
            path
        } else {
            cache.safe_absolute(self, catalog_reference)?
        };
        if cache.catalogs.contains_key(&catalog_path) {
            #[cfg(test)]
            {
                cache.stats.catalog_cache_hits += 1;
            }
        } else {
            let catalog_raw = read_limited(&catalog_path, MAX_JSON)?;
            *total = total.saturating_add(catalog_raw.len() as u64);
            if *total > MAX_TOTAL_JSON {
                return Err("limite JSON totale dépassée".to_owned());
            }
            let mut catalog = parse_json(&catalog_raw, "catalogue")?;
            validate_catalog(pack, &catalog)?;
            let root = catalog_path
                .parent()
                .ok_or_else(|| "catalogue sans répertoire".to_owned())?
                .to_path_buf();
            let by_id = catalog_index(&catalog)?;
            // Keep one immutable copy of each catalog row across the build
            // cache and the snapshot. Full JSON is cloned only for the single
            // requested detail response, rather than for the whole library.
            let catalog_assets = std::mem::take(
                catalog
                    .get_mut("assets")
                    .and_then(Value::as_array_mut)
                    .expect("validated catalog assets"),
            )
            .into_iter()
            .map(Arc::new)
            .collect();
            cache.catalogs.insert(
                catalog_path.clone(),
                CatalogIndex {
                    assets: catalog_assets,
                    by_id,
                    root,
                },
            );
            #[cfg(test)]
            {
                cache.stats.catalog_cache_misses += 1;
            }
        }
        #[cfg(test)]
        {
            cache.stats.catalog_lookups += 1;
        }
        let catalog = cache.catalogs.get(&catalog_path).expect("catalogue inséré");
        let catalog_index = catalog
            .by_id
            .get(id)
            .copied()
            .ok_or_else(|| format!("asset {id} absent du catalogue"))?;
        let (catalog_root, catalog_item) = (
            catalog.root.clone(),
            catalog
                .assets
                .get(catalog_index)
                .cloned()
                .ok_or_else(|| format!("asset {id} absent du catalogue"))?,
        );
        let model_reference = required(&catalog_item, "model")?.to_owned();
        validate_relative(&model_reference)?;
        let declared_model = self.lexical_absolute(required(item, "model_path")?)?;
        let asset_root =
            self.lexical_asset_root(&catalog_root, &model_reference, &declared_model)?;
        if !valid_hash(required(item, "model_sha256")?)
            || !same_value(item, "model_sha256", &catalog_item, "sha256")
            || profile.get("model_content_sha256") != item.get("model_sha256")
        {
            return Err(format!("modèle incohérent pour {id}"));
        }
        let preview = match (
            catalog_item.get("preview").and_then(Value::as_str),
            catalog_item.get("preview_sha256").and_then(Value::as_str),
        ) {
            (Some(path), Some(hash)) => {
                if !valid_hash(hash) {
                    return Err(format!("empreinte de vignette invalide pour {id}"));
                }
                let location = match catalog_item.get("preview_vault") {
                    Some(value) => self.lexical_from(
                        &self.root,
                        value.as_str().ok_or("vignette partagée invalide")?,
                    )?,
                    None => self.lexical_from(&asset_root, path)?,
                };
                Some((location, hash.to_owned()))
            }
            (None, None) if catalog_item.get("preview_vault").is_none() => None,
            _ => return Err(format!("vignette incohérente pour {id}")),
        };
        let preview_reference = catalog_item
            .get("preview")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(StoredAsset {
            card: library_card(pack, id, item, preview.is_some(), "converted_model"),
            details: Arc::new(item.clone()),
            profile,
            catalog_asset: catalog_item,
            license: item
                .get("license")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            model_path: Some(declared_model.display().to_string()),
            source_path: None,
            preview_reference,
            catalog_root: Some(catalog_root),
            preview,
        })
    }

    fn make_source_support_asset(
        &self,
        item: &Value,
        _cache: &mut BuildCache,
    ) -> Result<StoredAsset, String> {
        let id = required(item, "id")?;
        let pack = required(item, "pack_id")?;
        if !id.starts_with(&format!("{pack}."))
            || item.get("availability").and_then(Value::as_str) != Some("source_support")
        {
            return Err(format!("source conservée incohérente: {id}"));
        }
        let source = self.lexical_from(&self.root, required(item, "source_file")?)?;
        let expected = required(item, "source_sha256")?;
        if !valid_hash(expected) {
            return Err(format!("source conservée absente ou invalide: {id}"));
        }
        self.lexical_from(&self.root, required(item, "source_meta_file")?)?;
        let expected_meta = required(item, "source_meta_sha256")?;
        if !valid_hash(expected_meta) {
            return Err(format!(
                "métadonnées Unity de source absentes ou invalides: {id}"
            ));
        }
        self.lexical_from(&self.root, required(item, "source_archive")?)?;
        if item
            .get("source_archive_sha256")
            .and_then(Value::as_str)
            .is_none_or(|hash| !valid_hash(hash))
        {
            return Err(format!("archive source absente ou invalide: {id}"));
        }
        let preview = match (
            item.get("preview").and_then(Value::as_str),
            item.get("preview_sha256").and_then(Value::as_str),
        ) {
            (Some(path), Some(hash)) => {
                if !valid_hash(hash) {
                    return Err(format!("empreinte de vignette invalide pour {id}"));
                }
                Some((self.lexical_from(&self.root, path)?, hash.to_owned()))
            }
            (None, None) => None,
            _ => return Err(format!("vignette incohérente pour {id}")),
        };
        let profile = serde_json::json!({
            "schema_version": 1,
            "external_id": id,
            "readiness": "source-support",
            "review_status": "source-preserved-not-placeable",
            "support_kind": item.get("support_kind").cloned().unwrap_or(Value::Null),
            "reason": item.get("reason").cloned().unwrap_or(Value::Null),
            "source_asset_path": item.get("source_asset_path").cloned().unwrap_or(Value::Null)
        });
        let shared_details = Arc::new(item.clone());
        Ok(StoredAsset {
            card: library_card(pack, id, item, preview.is_some(), "source_support"),
            details: Arc::clone(&shared_details),
            profile,
            catalog_asset: shared_details,
            license: item
                .get("license")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            model_path: None,
            source_path: Some(source.display().to_string()),
            preview_reference: item
                .get("preview")
                .and_then(Value::as_str)
                .map(str::to_owned),
            catalog_root: None,
            preview,
        })
    }

    fn verify_source_support_files(&self, item: &Value) -> Result<(), String> {
        let source = self.safe_relative(required(item, "source_file")?)?;
        if !same_file_hash(
            &source,
            required(item, "source_sha256")?,
            MAX_SOURCE_SUPPORT,
        )? {
            return Err("empreinte de source conservée incohérente".to_owned());
        }
        let meta = self.safe_relative(required(item, "source_meta_file")?)?;
        if !same_file_hash(&meta, required(item, "source_meta_sha256")?, MAX_JSON)? {
            return Err("empreinte des métadonnées Unity incohérente".to_owned());
        }
        Ok(())
    }

    fn verify_distinct_guid_metadata(&self, original: &Value, owner: &Value) -> Result<(), String> {
        if required(original, "source_sha256")? != required(owner, "source_sha256")? {
            return Err("sources de GUID distincts différentes".to_owned());
        }
        let mut normalized = Vec::new();
        for item in [original, owner] {
            let guid = required(item, "source_guid")?;
            if guid.len() != 32 || !guid.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("GUID Unity invalide".to_owned());
            }
            let path = self.safe_relative(required(item, "source_meta_file")?)?;
            let bytes = read_limited(&path, MAX_JSON)?;
            if !same_hash(&bytes, required(item, "source_meta_sha256")?) {
                return Err("empreinte des métadonnées Unity incohérente".to_owned());
            }
            let text = std::str::from_utf8(&bytes).map_err(|_| "métadonnées Unity non UTF-8")?;
            let mut count = 0;
            let mut lines = Vec::new();
            for line in text.lines() {
                if let Some(value) = line.strip_prefix("guid: ") {
                    if value != guid {
                        return Err("GUID et métadonnées Unity incohérents".to_owned());
                    }
                    count += 1;
                    lines.push("guid: <GUID>");
                } else {
                    lines.push(line);
                }
            }
            if count != 1 {
                return Err("GUID Unity absent ou répété".to_owned());
            }
            normalized.push(lines.join("\n"));
        }
        if required(original, "source_guid")? == required(owner, "source_guid")?
            || normalized[0] != normalized[1]
        {
            return Err("métadonnées Unity différentes au-delà du GUID".to_owned());
        }
        Ok(())
    }

    fn verify_prefab_root_name_only(&self, original: &Value, owner: &Value) -> Result<(), String> {
        let mut normalized = Vec::new();
        let mut names = Vec::new();
        for item in [original, owner] {
            let asset_path = required(item, "source_asset_path")?;
            let path = Path::new(asset_path);
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("prefab"))
            {
                return Err("source Unity non prefab".to_owned());
            }
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("nom prefab invalide")?;
            let source = self.safe_relative(required(item, "source_file")?)?;
            let bytes = read_limited(&source, MAX_SOURCE_SUPPORT)?;
            if !same_hash(&bytes, required(item, "source_sha256")?) {
                return Err("empreinte de prefab incohérente".to_owned());
            }
            let text = std::str::from_utf8(&bytes).map_err(|_| "prefab non UTF-8")?;
            let target = format!("  m_Name: {name}");
            let mut count = 0;
            let mut lines = Vec::new();
            for line in text.lines() {
                if line == target {
                    count += 1;
                    lines.push("  m_Name: <ROOT-NAME>");
                } else {
                    lines.push(line);
                }
            }
            if count != 1 {
                return Err("nom prefab absent ou répété".to_owned());
            }
            names.push(name.to_owned());
            normalized.push(lines.join("\n"));
        }
        if names[0] == names[1] || normalized[0] != normalized[1] {
            return Err("prefabs différents au-delà du nom".to_owned());
        }
        Ok(())
    }

    fn search(&self, snapshot: &Snapshot, query: &LibraryQuery) -> Result<LibraryPage, String> {
        if query.text.len() > MAX_QUERY {
            return Err("requête trop longue".to_owned());
        }
        for value in [
            &query.pack,
            &query.family,
            &query.asset_type,
            &query.subtype,
            &query.availability,
            &query.status,
            &query.sort,
        ] {
            if value.len() > MAX_QUERY {
                return Err("filtre trop long".to_owned());
            }
        }
        if !matches!(
            query.status.as_str(),
            "" | "metadata_ready" | "needs_review" | "runtime_qualified"
        ) || !matches!(
            query.availability.as_str(),
            "" | "converted_model" | "source_support"
        ) || !matches!(query.sort.as_str(), "" | "name" | "triangles" | "height")
        {
            return Err("filtre ou tri non pris en charge".to_owned());
        }
        let (matched, search_coverage) = self.ranked_assets(snapshot, query);
        let limit = if query.limit == 0 {
            DEFAULT_LIMIT
        } else {
            query.limit.min(MAX_LIMIT)
        };
        let global = snapshot.assets.iter().collect::<Vec<_>>();
        let facets = facets(&global);
        let assets = matched
            .iter()
            .skip(query.offset)
            .take(limit)
            .map(|asset| {
                self.resolve_access(asset, false)?;
                Ok(asset.card.clone())
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(LibraryPage {
            revision: snapshot.revision.clone(),
            vault_path: self.root.display().to_string(),
            total_assets: snapshot.assets.len(),
            matched_assets: matched.len(),
            offset: query.offset,
            limit,
            facets,
            assets,
            search_coverage,
            catalogue_coverage: Some(self.semantic.as_ref().map_or(
                crate::asset_library_protocol::SearchCoverage::LexicalOnly,
                |semantic| {
                    semantic.catalogue_coverage(
                        &snapshot.revision,
                        snapshot.assets.iter().map(|asset| asset.card.id.as_str()),
                    )
                },
            )),
            catalogue_statistics: Some(catalogue_statistics(snapshot)),
        })
    }

    fn ranked_assets<'a>(
        &self,
        snapshot: &'a Snapshot,
        query: &LibraryQuery,
    ) -> (
        Vec<&'a StoredAsset>,
        Option<crate::asset_library_protocol::SearchCoverage>,
    ) {
        let eligible: Vec<_> = snapshot
            .assets
            .iter()
            .filter(|asset| matches_filters(asset, query))
            .collect();
        let needle = normalized(query.text.trim());
        let (search_coverage, scores) = if let Some(semantic) = self
            .semantic
            .as_ref()
            .filter(|_| !needle.is_empty() && !eligible.is_empty())
        {
            let (coverage, scores) = semantic.scores(
                &snapshot.revision,
                query.text.trim(),
                eligible.iter().map(|asset| asset.card.id.as_str()),
            );
            (Some(coverage), scores)
        } else {
            let coverage = (!needle.is_empty() && self.semantic.is_none())
                .then_some(crate::asset_library_protocol::SearchCoverage::LexicalOnly);
            (coverage, HashMap::new())
        };
        let terms = relevance::Keywords::new(&needle);
        let mut matched: Vec<_> = eligible
            .into_iter()
            .filter_map(|asset| {
                let exact = !needle.is_empty()
                    && (normalized(&asset.card.id) == needle
                        || normalized(&asset.card.name) == needle
                        || ["fr", "en"].iter().any(|locale| {
                            asset.details["names"][locale]
                                .as_str()
                                .is_some_and(|name| normalized(name) == needle)
                        }));
                if exact {
                    return Some((asset, 0, 0.0));
                }
                let semantic = scores.get(asset.card.id.as_str()).copied();
                if let Some(rank) = terms.rank(asset) {
                    // Similarity breaks lexical ties, never overrides an exact name.
                    let bonus = semantic.unwrap_or_default().clamp(0.0, 1.0) * 0.25;
                    return Some((asset, 1, rank + bonus));
                }
                semantic.map(|score| (asset, 2, score))
            })
            .collect();
        matched.sort_by(|(a, tier_a, score_a), (b, tier_b, score_b)| {
            let relevance = if query.sort.is_empty() {
                score_b.total_cmp(score_a)
            } else {
                std::cmp::Ordering::Equal
            };
            tier_a.cmp(tier_b).then_with(|| match query.sort.as_str() {
                "triangles" => a
                    .card
                    .triangles
                    .cmp(&b.card.triangles)
                    .then_with(|| a.card.id.cmp(&b.card.id)),
                "height" => b
                    .card
                    .size
                    .known
                    .cmp(&a.card.size.known)
                    .then_with(|| a.card.size.metres[1].total_cmp(&b.card.size.metres[1]))
                    .then_with(|| a.card.id.cmp(&b.card.id)),
                _ => relevance.then_with(|| {
                    normalized(&a.card.name)
                        .cmp(&normalized(&b.card.name))
                        .then_with(|| a.card.id.cmp(&b.card.id))
                }),
            })
        });
        (
            matched.into_iter().map(|(asset, _, _)| asset).collect(),
            search_coverage,
        )
    }

    fn pinned_asset<'a>(
        snapshot: &'a Snapshot,
        id: &str,
        revision: &str,
    ) -> Result<&'a StoredAsset, String> {
        if id.len() > MAX_ID || revision != snapshot.revision {
            return Err("révision périmée ou identifiant invalide".to_owned());
        }
        snapshot
            .by_id
            .get(id)
            .and_then(|index| snapshot.assets.get(*index))
            .or_else(|| snapshot.legacy_sources.get(id))
            .ok_or_else(|| "asset inconnu".to_owned())
    }

    /// A saved placement resolves only its exact catalog card. Legacy aliases
    /// are never substituted and a model pin must still match the card.
    fn saved_attested_asset<'a>(
        snapshot: &'a Snapshot,
        asset_id: forge_core::AssetId,
        card_id: &str,
        pack: &str,
        model_sha256: forge_core::ContentHash,
    ) -> Result<&'a StoredAsset, String> {
        let mut matches = snapshot
            .assets
            .iter()
            .filter(|asset| vault_asset_id(&asset.card.id) == asset_id);
        let asset = matches
            .next()
            .ok_or_else(|| "carte attestée du Vault inconnue".to_owned())?;
        if matches.next().is_some() {
            return Err("carte attestée du Vault ambiguë".to_owned());
        }
        if asset.card.id != card_id || asset.card.pack != pack {
            return Err("pins de carte divergents".to_owned());
        }
        if asset.card.availability != "converted_model" {
            return Err("carte attestée non plaçable".to_owned());
        }
        let pinned = asset
            .details
            .get("model_sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| "carte attestée sans empreinte de modèle".to_owned())?;
        if forge_core::ContentHash::parse(pinned).map_err(|e| e.to_string())? != model_sha256 {
            return Err("pins de modèle divergents".to_owned());
        }
        Ok(asset)
    }

    fn lexical_from(&self, base: &Path, value: &str) -> Result<PathBuf, String> {
        validate_relative(value)?;
        inside(&self.root, base)?;
        let path = base.join(value);
        inside(base, &path)?;
        inside(&self.root, &path)?;
        Ok(path)
    }

    fn lexical_absolute(&self, value: &str) -> Result<PathBuf, String> {
        let path = Path::new(value);
        if !path.is_absolute()
            || path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return Err("chemin absolu confiné attendu".to_owned());
        }
        let parts: Vec<_> = path
            .components()
            .filter(|part| !matches!(part, Component::CurDir))
            .collect();
        let suffix = [&self.root, &self.reference_root]
            .into_iter()
            .chain(self.previous_root.iter())
            .find_map(|base| {
                let base: Vec<_> = base
                    .components()
                    .filter(|part| !matches!(part, Component::CurDir))
                    .collect();
                if parts.len() <= base.len()
                    || !base
                        .iter()
                        .zip(&parts)
                        .all(|(a, b)| reference_component_equal(*a, *b))
                {
                    return None;
                }
                Some(&parts[base.len()..])
            })
            .ok_or_else(|| "chemin hors racine autorisée".to_owned())?;
        // Rebase only the validated tail. Canonical access checks still reject
        // descendant links escaping the physical Vault.
        let mut confined = self.root.clone();
        for part in suffix {
            match part {
                Component::Normal(name) => confined.push(name),
                _ => return Err("composant de chemin individuel refusé".to_owned()),
            }
        }
        Ok(confined)
    }

    fn lexical_asset_root(
        &self,
        catalog_root: &Path,
        reference: &str,
        model: &Path,
    ) -> Result<PathBuf, String> {
        let relative = Path::new(reference);
        validate_relative(reference)?;
        if model.ends_with(relative) {
            let mut root = model.to_path_buf();
            for _ in relative.components() {
                if !root.pop() {
                    return Err("racine d'asset introuvable".to_owned());
                }
            }
            inside(&self.root, &root)?;
            Ok(root)
        } else {
            // Actual aliases need a real filesystem resolution on access.
            Ok(catalog_root.to_path_buf())
        }
    }

    fn resolve_access(&self, asset: &StoredAsset, full_hash: bool) -> Result<AccessPaths, String> {
        #[cfg(test)]
        self.physical_access_checks
            .set(self.physical_access_checks.get().saturating_add(1));
        let resolve = || -> Result<AccessPaths, String> {
            let (model, source, base) = if asset.card.availability == "converted_model" {
                let declared = self.safe_absolute(
                    asset
                        .model_path
                        .as_deref()
                        .ok_or_else(|| "référence de modèle absente".to_owned())?,
                )?;
                let metadata =
                    fs::metadata(&declared).map_err(|error| format!("lecture refusée: {error}"))?;
                if !metadata.is_file() {
                    return Err("modèle absent ou non régulier".to_owned());
                }
                let catalog_root = asset
                    .catalog_root
                    .as_deref()
                    .ok_or_else(|| "racine de catalogue absente".to_owned())?;
                let mut paths = BuildCache::default();
                let base = self.catalog_asset_root(
                    catalog_root,
                    required(&asset.catalog_asset, "model")?,
                    &declared,
                    &mut paths,
                )?;
                if full_hash
                    && !forge_delivery::vault_storage::file_hash(&self.root, &declared, MAX_MODEL)?
                        .eq_ignore_ascii_case(required(&asset.details, "model_sha256")?)
                {
                    return Err("empreinte de modèle incohérente".to_owned());
                }
                (Some(declared), None, base)
            } else {
                let source = self.safe_absolute(
                    asset
                        .source_path
                        .as_deref()
                        .ok_or_else(|| "référence de source absente".to_owned())?,
                )?;
                let meta = self.safe_relative(required(&asset.details, "source_meta_file")?)?;
                if !regular_file_within_limit(&source, MAX_SOURCE_SUPPORT)?
                    || !regular_file_within_limit(&meta, MAX_JSON)?
                {
                    return Err("source conservée ou métadonnées absentes, non régulières ou trop volumineuses".to_owned());
                }
                let archive = self.safe_relative(required(&asset.details, "source_archive")?)?;
                if !archive.is_file() {
                    return Err("archive source absente ou non régulière".to_owned());
                }
                // Historical source/.meta integrity guards remain fresh for every
                // selected support, including Search and Thumbnail. Only model
                // payload hashing is deferred until Details or the global audit.
                self.verify_source_support_files(&asset.details)?;
                (None, Some(source), self.root.clone())
            };
            let preview = match (&asset.preview_reference, &asset.preview) {
                (Some(reference), Some((_, expected))) => {
                    let path = if asset.card.availability == "converted_model" {
                        if let Some(shared) = asset.catalog_asset.get("preview_vault") {
                            self.safe_relative(
                                shared.as_str().ok_or("vignette partagée invalide")?,
                            )?
                        } else {
                            self.safe_from(&base, reference)?
                        }
                    } else {
                        self.safe_from(&base, reference)?
                    };
                    if !regular_file_within_limit(&path, MAX_THUMBNAIL)? {
                        return Err(
                            "vignette absente, non régulière ou trop volumineuse".to_owned()
                        );
                    }
                    Some((path, expected.clone()))
                }
                (None, None) => None,
                _ => return Err("référence de vignette incohérente".to_owned()),
            };
            Ok(AccessPaths {
                model,
                source,
                preview,
            })
        };
        resolve().map_err(|error| format!("{}/{}: {error}", asset.card.pack, asset.card.id))
    }

    fn safe_relative(&self, value: &str) -> Result<PathBuf, String> {
        self.safe_from(&self.root, value)
    }
    fn safe_absolute(&self, value: &str) -> Result<PathBuf, String> {
        let path = Path::new(value);
        if !path.is_absolute() {
            return Err("chemin absolu attendu".to_owned());
        }
        let relocated = self
            .previous_root
            .as_ref()
            .and_then(|_| self.lexical_absolute(value).ok());
        let path = relocated
            .as_deref()
            .unwrap_or(path)
            .canonicalize()
            .map_err(|error| format!("chemin introuvable: {error}"))?;
        inside(&self.root, &path)?;
        Ok(path)
    }
    fn catalog_asset_root(
        &self,
        catalog_root: &Path,
        model_reference: &str,
        declared_model: &Path,
        cache: &mut BuildCache,
    ) -> Result<PathBuf, String> {
        let relative = Path::new(model_reference);
        validate_relative(model_reference)?;

        if let Some(direct) = cache.catalog_model_path(self, catalog_root, model_reference)?
            && direct == declared_model
        {
            return Ok(catalog_root.to_path_buf());
        }

        if !declared_model.ends_with(relative) {
            return Err("le modèle déclaré ne correspond pas au catalogue".to_owned());
        }
        let mut asset_root = declared_model.to_path_buf();
        for _ in relative.components() {
            if !asset_root.pop() {
                return Err("racine d'asset introuvable".to_owned());
            }
        }
        inside(&self.root, &asset_root)?;
        if !asset_root.is_dir() {
            return Err("racine d'asset introuvable".to_owned());
        }
        Ok(asset_root)
    }
    /// Converted cards declare `physics/...` relative to their normalized asset
    /// root, while older cards use a Vault-relative or absolute spelling. Keep
    /// all three bounded to the Vault and never guess a package outside it.
    fn registered_package_path(&self, base: &Path, value: &str) -> Result<PathBuf, String> {
        if Path::new(value).is_absolute() {
            return self.safe_absolute(value);
        }
        if let Ok(path) = self.safe_from(base, value) {
            return Ok(path);
        }
        self.safe_from(&self.root, value)
    }

    fn asset_root_from_model(
        &self,
        declared_model: &Path,
        model_reference: &str,
    ) -> Result<PathBuf, String> {
        let relative = Path::new(model_reference);
        validate_relative(model_reference)?;
        if !declared_model.ends_with(relative) {
            return Err("le modèle déclaré ne correspond pas au catalogue".to_owned());
        }
        let mut asset_root = declared_model.to_path_buf();
        for _ in relative.components() {
            if !asset_root.pop() {
                return Err("racine d'asset introuvable".to_owned());
            }
        }
        inside(&self.root, &asset_root)?;
        if !asset_root.is_dir() {
            return Err("racine d'asset introuvable".to_owned());
        }
        Ok(asset_root)
    }

    fn safe_from(&self, base: &Path, value: &str) -> Result<PathBuf, String> {
        validate_relative(value)?;
        let relative = Path::new(value);
        let path = base
            .join(relative)
            .canonicalize()
            .map_err(|error| format!("chemin introuvable: {error}"))?;
        inside(base, &path)?;
        inside(&self.root, &path)?;
        Ok(path)
    }
}

fn catalogue_statistics(snapshot: &Snapshot) -> crate::asset_library_protocol::LibraryStatistics {
    let converted_cards = snapshot
        .assets
        .iter()
        .filter(|asset| asset.card.availability == "converted_model")
        .count();
    let source_cards = snapshot
        .assets
        .iter()
        .filter(|asset| asset.card.availability == "source_support")
        .count();
    crate::asset_library_protocol::LibraryStatistics {
        converted_cards,
        source_cards,
        other_cards: snapshot.assets.len() - converted_cards - source_cards,
        observed_at_unix_seconds: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|duration| duration.as_secs()),
    }
}

struct AccessPaths {
    model: Option<PathBuf>,
    source: Option<PathBuf>,
    preview: Option<(PathBuf, String)>,
}

fn reference_component_equal(left: Component<'_>, right: Component<'_>) -> bool {
    if left == right {
        return true;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        match (left, right) {
            (Component::Prefix(a), Component::Prefix(b)) => match (a.kind(), b.kind()) {
                (
                    Prefix::Disk(x) | Prefix::VerbatimDisk(x),
                    Prefix::Disk(y) | Prefix::VerbatimDisk(y),
                ) => x.eq_ignore_ascii_case(&y),
                (
                    Prefix::UNC(a, b) | Prefix::VerbatimUNC(a, b),
                    Prefix::UNC(c, d) | Prefix::VerbatimUNC(c, d),
                ) => a == c && b == d,
                _ => false,
            },
            (Component::Normal(a), Component::Normal(b)) => a
                .to_str()
                .zip(b.to_str())
                .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b)),
            _ => false,
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn library_card(
    pack: &str,
    id: &str,
    item: &Value,
    has_thumbnail: bool,
    availability: &str,
) -> LibraryCard {
    let readiness = item.get("readiness").and_then(Value::as_object);
    let measured = item
        .pointer("/measurement/dimensions")
        .and_then(Value::as_array)
        .filter(|d| d.len() == 3)
        .and_then(|d| {
            let values = [d[0].as_f64()?, d[1].as_f64()?, d[2].as_f64()?];
            values
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
                .then_some(values)
        });
    LibraryCard {
        id: id.to_owned(),
        name: localized(item.get("names")),
        description: localized(item.get("descriptions")),
        pack: pack.to_owned(),
        family: taxonomy(item, "family"),
        asset_type: taxonomy(item, "type"),
        subtype: taxonomy(item, "subtype"),
        availability: availability.to_owned(),
        tags: strings(item.get("tags")),
        size: crate::asset_library_protocol::LibraryDimensions {
            metres: measured.unwrap_or([0.0; 3]),
            known: measured.is_some(),
        },
        triangles: item
            .pointer("/measurement/triangles")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        metadata_ready: readiness
            .and_then(|r| r.get("metadata_ready"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        runtime_qualified: readiness
            .and_then(|r| r.get("runtime_qualified"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        has_thumbnail,
    }
}
fn taxonomy(item: &Value, field: &str) -> String {
    item.pointer(&format!("/taxonomy/{field}"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}
fn matches_filters(asset: &StoredAsset, query: &LibraryQuery) -> bool {
    let eq = |left: &str, right: &str| right.is_empty() || normalized(left) == normalized(right);
    let primary = eq(&asset.card.pack, &query.pack)
        && eq(&asset.card.family, &query.family)
        && eq(&asset.card.asset_type, &query.asset_type)
        && eq(&asset.card.subtype, &query.subtype);
    let legacy = asset
        .details
        .get("consolidated_sources")
        .and_then(Value::as_array)
        .is_some_and(|variants| {
            variants.iter().any(|variant| {
                let detail = &variant["original_detail"];
                eq(
                    detail
                        .get("pack_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    &query.pack,
                ) && eq(&taxonomy(detail, "family"), &query.family)
                    && eq(&taxonomy(detail, "type"), &query.asset_type)
                    && eq(&taxonomy(detail, "subtype"), &query.subtype)
            })
        });
    if !(primary || legacy) || !eq(&asset.card.availability, &query.availability) {
        return false;
    }
    match query.status.as_str() {
        "" => true,
        "metadata_ready" => asset.card.metadata_ready,
        "needs_review" => !asset.card.metadata_ready || !asset.card.runtime_qualified,
        "runtime_qualified" => asset.card.runtime_qualified,
        _ => false,
    }
}

fn embedding_text(asset: &StoredAsset) -> String {
    let field = |key: &str, fallback: &str| {
        let fr = asset.details[key]["fr"].as_str().unwrap_or(fallback);
        let en = asset.details[key]["en"].as_str().filter(|en| *en != fr);
        en.map_or_else(|| fr.to_owned(), |en| format!("{en} / {fr}"))
    };
    format!(
        "title: {} | text: {} {} {} {} {}",
        field("names", &asset.card.name),
        field("descriptions", &asset.card.description),
        asset.card.family,
        asset.card.asset_type,
        asset.card.subtype,
        asset.card.tags.join(", ")
    )
    .chars()
    .take(4000)
    .collect()
}

fn searchable_text(asset: &StoredAsset) -> String {
    let mut text = format!(
        "{} {} {} {} {} {} {} {} {}",
        asset.card.id,
        asset.card.name,
        asset.card.description,
        asset.card.pack,
        asset.card.family,
        asset.card.asset_type,
        asset.card.subtype,
        asset.card.availability,
        asset.card.tags.join(" ")
    );
    for locale in ["fr", "en"] {
        if let Some(name) = asset.details["names"][locale].as_str()
            && name != asset.card.name
        {
            text.push(' ');
            text.push_str(name);
        }
    }
    // Descriptive uses are search hints, not a physical qualification.
    text.push(' ');
    text.push_str(&strings(asset.profile.get("use_cases")).join(" "));
    text.push(' ');
    text.push_str(&strings(asset.details.get("use_cases")).join(" "));
    // A consolidated card remains discoverable by the former identity, name,
    // description and tags as well as by its current metadata.
    if let Some(variants) = asset
        .details
        .get("consolidated_variants")
        .and_then(Value::as_array)
    {
        for variant in variants {
            let detail = &variant["original_detail"];
            text.push(' ');
            text.push_str(
                variant
                    .get("retired_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            );
            text.push(' ');
            text.push_str(&localized(detail.get("names")));
            text.push(' ');
            text.push_str(&localized(detail.get("descriptions")));
            text.push(' ');
            text.push_str(&strings(detail.get("tags")).join(" "));
        }
    }
    if let Some(variants) = asset
        .details
        .get("consolidated_sources")
        .and_then(Value::as_array)
    {
        for variant in variants {
            let detail = &variant["original_detail"];
            text.push(' ');
            text.push_str(
                variant
                    .get("retired_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            );
            text.push(' ');
            text.push_str(&localized(detail.get("names")));
            text.push(' ');
            text.push_str(&localized(detail.get("descriptions")));
            text.push(' ');
            text.push_str(&strings(detail.get("tags")).join(" "));
        }
    }
    normalized(&text)
}

fn facets(items: &[&StoredAsset]) -> LibraryFacets {
    let collect = |field: fn(&LibraryCard) -> &String| -> Vec<String> {
        items
            .iter()
            .map(|asset| field(&asset.card).clone())
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    let with_legacy = |primary: Vec<String>, field: &str| -> Vec<String> {
        let mut values: BTreeSet<String> = primary.into_iter().collect();
        for asset in items {
            if let Some(variants) = asset
                .details
                .get("consolidated_sources")
                .and_then(Value::as_array)
            {
                for variant in variants {
                    let detail = &variant["original_detail"];
                    let value = if field == "pack_id" {
                        detail
                            .get(field)
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned()
                    } else {
                        taxonomy(detail, field)
                    };
                    if !value.is_empty() {
                        values.insert(value);
                    }
                }
            }
        }
        values.into_iter().collect()
    };
    LibraryFacets {
        packs: with_legacy(collect(|c| &c.pack), "pack_id"),
        families: with_legacy(collect(|c| &c.family), "family"),
        types: with_legacy(collect(|c| &c.asset_type), "type"),
        subtypes: with_legacy(collect(|c| &c.subtype), "subtype"),
        availabilities: collect(|c| &c.availability),
    }
}

fn find_legacy_alias(
    snapshot: &Snapshot,
    asset_id: forge_core::AssetId,
) -> Result<Option<(&StoredAsset, &Value)>, String> {
    let mut found = None;
    for candidate in &snapshot.assets {
        if let Some(variants) = candidate.details.get("consolidated_variants") {
            for variant in variants
                .as_array()
                .ok_or("variantes consolidées invalides")?
            {
                if vault_asset_id(required(variant, "retired_id")?) == asset_id {
                    if found.is_some() {
                        return Err("référence du Vault ambiguë".to_owned());
                    }
                    found = Some((candidate, variant));
                }
            }
        }
    }
    Ok(found)
}

fn profile_index(profiles: &[Value]) -> Result<HashMap<&str, usize>, String> {
    let mut index = HashMap::with_capacity(profiles.len());
    for (position, profile) in profiles.iter().enumerate() {
        let id = required(profile, "external_id")?;
        if index.insert(id, position).is_some() {
            return Err("identifiant de profil dupliqué".to_owned());
        }
    }
    Ok(index)
}

fn catalog_index(catalog: &Value) -> Result<HashMap<String, usize>, String> {
    let assets = catalog
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "assets absent du catalogue".to_owned())?;
    let mut index = HashMap::with_capacity(assets.len());
    for (position, asset) in assets.iter().enumerate() {
        let id = required(asset, "id")?;
        if index.insert(id.to_owned(), position).is_some() {
            return Err("identifiant de catalogue dupliqué".to_owned());
        }
    }
    Ok(index)
}

fn validate_pack_metadata(pack: &str, details: &[Value], profiles: &[Value]) -> Result<(), String> {
    let detail_ids = details
        .iter()
        .map(|asset| required(asset, "id"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if detail_ids.len() != details.len()
        || detail_ids
            .iter()
            .any(|id| !id.starts_with(&format!("{pack}.")))
    {
        return Err(format!("IDs détails invalides pour {pack}"));
    }
    let profile_ids = profiles
        .iter()
        .map(|profile| required(profile, "external_id"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if profile_ids.len() != profiles.len() || profile_ids != detail_ids {
        return Err(format!("ensemble de profils incohérent pour {pack}"));
    }
    Ok(())
}
fn validate_catalog(pack: &str, catalog: &Value) -> Result<(), String> {
    if catalog.get("id").and_then(Value::as_str) != Some(pack) {
        return Err(format!("catalogue de pack incohérent pour {pack}"));
    }
    let assets = catalog
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "assets absent du catalogue".to_owned())?;
    let ids = assets
        .iter()
        .map(|asset| required(asset, "id"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if ids.len() != assets.len() || ids.iter().any(|id| !id.starts_with(&format!("{pack}."))) {
        return Err(format!("IDs catalogue invalides pour {pack}"));
    }
    Ok(())
}
fn project_attested_anchor(entry: VaultAttestedAnchor) -> VaultAttestedAnchorReport {
    VaultAttestedAnchorReport {
        slot: entry.slot,
        record_index: entry.record_index,
        family: entry.family,
        identity: entry.identity,
        anchor: match entry.anchor {
            VaultTrustedAnchor::NormalPair(anchor) => VaultTrustedAnchorWire::NormalPair(anchor),
            VaultTrustedAnchor::Mask(anchor) => VaultTrustedAnchorWire::Mask(anchor),
        },
    }
}

fn required<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{key} absent"))
}
fn localized(value: Option<&Value>) -> String {
    value
        .and_then(|v| v.get("fr").or_else(|| v.get("en")))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}
fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
fn same_value(left: &Value, left_key: &str, right: &Value, right_key: &str) -> bool {
    left.get(left_key).and_then(Value::as_str) == right.get(right_key).and_then(Value::as_str)
}
fn parse_json(raw: &[u8], label: &str) -> Result<Value, String> {
    serde_json::from_slice(raw).map_err(|error| format!("JSON {label} invalide: {error}"))
}

/// Reserve packet headroom before reading a bounded model. Metadata size is
/// checked first; shrink/growth during reading remains a refusal.
fn read_model_limited(root: &Path, path: &Path, limit: u64) -> Result<(Vec<u8>, String), String> {
    let (mut bytes, digest) =
        forge_delivery::vault_storage::read_file_with_hash(root, path, limit)?;
    bytes
        .try_reserve_exact(crate::asset_library_model_wire::MODEL_HEADER_HEADROOM)
        .map_err(|error| format!("allocation de modèle refusée: {error}"))?;
    Ok((bytes, digest))
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|error| format!("lecture refusée: {error}"))?;
    if !file
        .metadata()
        .map_err(|error| format!("lecture refusée: {error}"))?
        .is_file()
    {
        return Err("fichier absent, non régulier ou trop volumineux".to_owned());
    }
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("lecture impossible: {error}"))?;
    if bytes.len() as u64 > limit {
        return Err("fichier absent, non régulier ou trop volumineux".to_owned());
    }
    Ok(bytes)
}
fn sha256(bytes: &[u8]) -> String {
    hex_digest(Sha256::digest(bytes))
}
fn hex_digest(bytes: impl AsRef<[u8]>) -> String {
    use std::fmt::Write;
    bytes
        .as_ref()
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}
fn snapshot_revision(registry: &[u8], support: Option<&SourceSupportCatalog>) -> String {
    let mut digest = Sha256::new();
    for bytes in std::iter::once(registry).chain(
        support
            .into_iter()
            .flat_map(|value| [&value.registry_raw[..], &value.catalog_raw[..]]),
    ) {
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
    }
    hex_digest(digest.finalize())
}
fn valid_hash(expected: &str) -> bool {
    expected.len() == 64 && expected.bytes().all(|byte| byte.is_ascii_hexdigit())
}
fn same_hash(bytes: &[u8], expected: &str) -> bool {
    valid_hash(expected) && sha256(bytes).eq_ignore_ascii_case(expected)
}
fn regular_file_within_limit(path: &Path, limit: u64) -> Result<bool, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("lecture refusée: {error}"))?;
    Ok(metadata.is_file() && metadata.len() <= limit)
}
fn same_file_hash(path: &Path, expected: &str, limit: u64) -> Result<bool, String> {
    if !valid_hash(expected) {
        return Ok(false);
    }
    let mut file = fs::File::open(path).map_err(|error| format!("lecture refusée: {error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("lecture refusée: {error}"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err("fichier absent, non régulier ou trop volumineux".to_owned());
    }
    let mut digest = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024].into_boxed_slice();
    let mut total_read = 0_u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("lecture impossible: {error}"))?;
        if read == 0 {
            break;
        }
        total_read = total_read.saturating_add(read as u64);
        if total_read > limit {
            return Err("fichier agrandi pendant la lecture".to_owned());
        }
        digest.update(&buffer[..read]);
    }
    Ok(hex_digest(digest.finalize()).eq_ignore_ascii_case(expected))
}
fn read_thumbnail(path: &Path, expected: &str, id: &str) -> Result<Vec<u8>, String> {
    use forge_assets::media_validation::{MediaFormat, MediaLimits, validate_media};
    let bytes = read_limited(path, MAX_THUMBNAIL)?;
    if !same_hash(&bytes, expected) {
        return Err(format!(
            "La vignette de « {id} » ne correspond plus au catalogue."
        ));
    }
    let format = match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") => {
            if !bytes.ends_with(&[0xff, 0xd9]) {
                return Err(format!("La vignette JPEG de « {id} » est incomplète."));
            }
            MediaFormat::Jpeg
        }
        // Preserve the legacy PNG reader for all other names, including shared pins.
        _ => MediaFormat::Png,
    };
    let limits = MediaLimits {
        max_input_bytes: MAX_THUMBNAIL,
        max_image_pixels: 4096 * 4096,
        max_decoded_bytes: 64 * 1024 * 1024,
        ..MediaLimits::default()
    };
    validate_media(&bytes, format, limits)
        .map_err(|_| format!("Impossible de lire la vignette de « {id} »."))?;
    Ok(bytes)
}

#[cfg(test)]
fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}
fn inside(base: &Path, value: &Path) -> Result<(), String> {
    if value.starts_with(base) {
        Ok(())
    } else {
        Err("chemin hors racine autorisée".to_owned())
    }
}
fn validate_relative(value: &str) -> Result<(), String> {
    let relative = Path::new(value);
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("sortie de répertoire refusée".to_owned());
    }
    Ok(())
}
fn ensure_path_exists(path: &Path) -> Result<(), String> {
    fs::metadata(path)
        .map(|_| ())
        .map_err(|error| format!("chemin introuvable: {error}"))
}
fn normalized(value: &str) -> String {
    value.chars().map(fold).collect::<String>().to_lowercase()
}
fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' | 'À' | 'Á' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'a',
        'ç' | 'Ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ñ' | 'Ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' | 'Ò' | 'Ó' | 'Ô' | 'Ö' | 'Õ' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ý' | 'ÿ' | 'Ý' => 'y',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    type FixtureMutation = (&'static str, fn(&std::path::Path));
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn registered_physics_paths_accept_asset_root_vault_root_and_absolute_shapes() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("forge-physics-path-{}-{stamp}", std::process::id()));
        let asset_root = root.join("normalized/pack");
        fs::create_dir_all(asset_root.join("models")).unwrap();
        fs::create_dir_all(asset_root.join("physics")).unwrap();
        let model = asset_root.join("models/model.glb");
        let package = asset_root.join("physics/model.orpp");
        fs::write(&model, b"glTF").unwrap();
        fs::write(&package, b"package").unwrap();
        let library = Library::new(&root).unwrap();
        let base = library
            .asset_root_from_model(
                &root
                    .canonicalize()
                    .unwrap()
                    .join("normalized/pack/models/model.glb"),
                "models/model.glb",
            )
            .unwrap();
        assert_eq!(base, asset_root.canonicalize().unwrap());
        for (value, expected) in [
            ("physics/model.orpp", package.clone()),
            ("normalized/pack/physics/model.orpp", package.clone()),
            (package.to_str().unwrap(), package.clone()),
        ] {
            assert_eq!(
                library.registered_package_path(&base, value).unwrap(),
                expected.canonicalize().unwrap()
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Requires an explicitly prepared private consolidation stage"]
    fn staged_consolidation_pack_metadata_uses_native_validation() {
        let stage = std::env::var("OPENRPG_CONSOLIDATION_STAGE")
            .expect("OPENRPG_CONSOLIDATION_STAGE is required");
        let stage = Path::new(&stage);
        let manifest: Value =
            serde_json::from_slice(&fs::read(stage.join("transition.json")).unwrap()).unwrap();
        assert_eq!(manifest["state"], "prepared_only");
        let packs = manifest["packs"].as_object().unwrap();
        let aliases = manifest["aliases_requiring_project_migration"]
            .as_array()
            .unwrap();
        assert!(!packs.is_empty() && !aliases.is_empty());
        let mut actual_ids = BTreeSet::new();
        let mut preserved = BTreeSet::new();
        for (pack, pins) in packs {
            let mut parsed = Vec::new();
            for name in ["details.v1.json", "profiles.v1.json"] {
                let raw = fs::read(stage.join(pack).join(name)).unwrap();
                assert_eq!(
                    forge_core::bytes_sha256(&raw).to_string(),
                    pins[name].as_str().unwrap()
                );
                parsed.push(serde_json::from_slice::<Value>(&raw).unwrap());
            }
            let details = parsed[0]["assets"].as_array().unwrap();
            let profiles = parsed[1]["profiles"].as_array().unwrap();
            assert_eq!(parsed[0]["pack_id"].as_str(), Some(pack.as_str()));
            validate_pack_metadata(pack, details, profiles).unwrap();
            for asset in details {
                let id = required(asset, "id").unwrap();
                assert!(actual_ids.insert(id.to_owned()));
                if let Some(variants) = asset.get("consolidated_variants").and_then(Value::as_array)
                {
                    for variant in variants {
                        let retired = required(variant, "retired_id").unwrap();
                        assert_eq!(variant["original_detail"]["id"], retired);
                        assert_eq!(variant["original_profile"]["external_id"], retired);
                        assert!(preserved.insert((id.to_owned(), retired.to_owned())));
                    }
                }
            }
        }
        for alias in aliases {
            let kept = required(alias, "retained_id").unwrap();
            let retired = required(alias, "retired_id").unwrap();
            assert!(actual_ids.contains(kept));
            assert!(!actual_ids.contains(retired));
            assert!(preserved.contains(&(kept.to_owned(), retired.to_owned())));
        }
        eprintln!(
            "Validated {} staged packs and {} identity pairs; no publication or rendering checked",
            packs.len(),
            aliases.len()
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and prepared consolidation stage"]
    #[allow(
        clippy::too_many_lines,
        reason = "Qualifies one private fixture from pin lookup through export"
    )]
    fn staged_real_consolidation_resolves_and_exports_legacy_models() {
        let stage = std::env::var("OPENRPG_CONSOLIDATION_STAGE").unwrap();
        let vault = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = Path::new(&stage);
        let manifest: Value =
            serde_json::from_slice(&fs::read(stage.join("transition.json")).unwrap()).unwrap();
        assert_eq!(manifest["state"], "prepared_only");
        let aliases = manifest["aliases_requiring_project_migration"]
            .as_array()
            .unwrap();
        assert!(!aliases.is_empty());
        let planned_retained: BTreeSet<_> = aliases
            .iter()
            .map(|a| required(a, "retained_id").unwrap().to_owned())
            .collect();
        let mut staged = HashMap::new();
        for (pack, pins) in manifest["packs"].as_object().unwrap() {
            let raw = fs::read(stage.join(pack).join("details.v1.json")).unwrap();
            assert!(same_hash(&raw, pins["details.v1.json"].as_str().unwrap()));
            let details: Value = serde_json::from_slice(&raw).unwrap();
            for asset in details["assets"].as_array().unwrap() {
                if asset.get("consolidated_variants").is_some()
                    && planned_retained.contains(required(asset, "id").unwrap())
                {
                    assert!(
                        staged
                            .insert(required(asset, "id").unwrap().to_owned(), asset.clone())
                            .is_none()
                    );
                }
            }
        }
        let retired: BTreeSet<_> = aliases
            .iter()
            .map(|a| required(a, "retired_id").unwrap().to_owned())
            .collect();
        let mut library = Library::new(Path::new(&vault)).unwrap();
        library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    limit: 1,
                    ..LibraryQuery::default()
                },
            })
            .unwrap();
        {
            let snapshot = library.snapshot.as_mut().unwrap();
            let mut replaced = 0;
            snapshot
                .assets
                .retain(|asset| !retired.contains(&asset.card.id));
            for asset in &mut snapshot.assets {
                if let Some(detail) = staged.remove(&asset.card.id) {
                    asset.details = Arc::new(detail);
                    replaced += 1;
                }
            }
            assert!(staged.is_empty());
            assert_eq!(replaced, planned_retained.len());
            snapshot.by_id = snapshot
                .assets
                .iter()
                .enumerate()
                .map(|(i, a)| (a.card.id.clone(), i))
                .collect();
        }
        let mut baseline: Option<Library> = None;
        let mut matching_export_failures = 0;
        let mut export_baseline = serde_json::Map::new();
        for (index, alias) in aliases.iter().enumerate() {
            let id = required(alias, "retired_id").unwrap();
            let pin =
                forge_core::ContentHash::parse(required(alias, "retired_sha256").unwrap()).unwrap();
            let LibraryResponse::Model { model } = library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id(id),
                    sha256: pin,
                })
                .unwrap_or_else(|error| panic!("{id}: {error}"))
            else {
                panic!("model expected")
            };
            assert_eq!(model.id, id);
            assert_eq!(forge_core::bytes_sha256(&model.bytes), pin);
            let exported = library.export_private_models(
                &[(vault_asset_id(id), pin)],
                "2026-11-11",
                crate::asset_import_native::MAX_EXPORT_BYTES,
            );
            match exported {
                Ok(exported) => {
                    assert_eq!(exported.catalog.assets[0].id, vault_asset_id(id));
                    assert_eq!(
                        exported.files.get(&format!("assets/{pin}.glb")),
                        Some(&model.bytes)
                    );
                    let original =
                        baseline.get_or_insert_with(|| Library::new(Path::new(&vault)).unwrap());
                    let before = original
                        .export_private_models(
                            &[(vault_asset_id(id), pin)],
                            "2026-11-11",
                            crate::asset_import_native::MAX_EXPORT_BYTES,
                        )
                        .unwrap_or_else(|error| {
                            panic!("{id}: staged export succeeds but original fails: {error}")
                        });
                    assert_eq!(
                        before.files.get(&format!("assets/{pin}.glb")),
                        Some(&model.bytes)
                    );
                    export_baseline.insert(
                        id.to_owned(),
                        serde_json::json!({"sha256": pin.to_string(), "outcome": "success"}),
                    );
                }
                Err(error) => {
                    let original =
                        baseline.get_or_insert_with(|| Library::new(Path::new(&vault)).unwrap());
                    let baseline_error = original
                        .export_private_models(
                            &[(vault_asset_id(id), pin)],
                            "2026-11-11",
                            crate::asset_import_native::MAX_EXPORT_BYTES,
                        )
                        .err()
                        .unwrap_or_else(|| {
                            panic!("{id}: staged export fails but original succeeds: {error}")
                        });
                    assert_eq!(error, baseline_error, "{id}: export failure changed");
                    export_baseline.insert(id.to_owned(), serde_json::json!({"sha256": pin.to_string(), "outcome": "error", "error": error}));
                    eprintln!("Pre-existing export failure for {id}: {error}");
                    matching_export_failures += 1;
                }
            }
            if (index + 1) % 25 == 0 {
                eprintln!(
                    "Checked {} of {} references; {} matching pre-existing export failures",
                    index + 1,
                    aliases.len(),
                    matching_export_failures
                );
            }
        }
        if let Ok(path) = std::env::var("OPENRPG_EXPORT_BASELINE_OUTPUT") {
            let baseline = serde_json::json!({
                "schema": "openrpg.variant-export-baseline.v1",
                "stage_manifest_sha256": forge_core::bytes_sha256(&fs::read(stage.join("transition.json")).unwrap()).to_string(),
                "exports": export_baseline,
            });
            let file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            serde_json::to_writer_pretty(file, &baseline).unwrap();
        }
        eprintln!(
            "Verified {} real legacy references against staged snapshot; {} exports succeeded, {} reproduced existing failures; Vault unchanged",
            aliases.len(),
            aliases.len() - matching_export_failures,
            matching_export_failures
        );
    }

    #[test]
    #[ignore = "Requires the published consolidation and private Vault"]
    #[expect(
        clippy::too_many_lines,
        reason = "Follows the same published model aliases from resolution to export."
    )]
    fn published_consolidation_resolves_and_exports_all_legacy_models() {
        let stage = std::env::var("OPENRPG_CONSOLIDATION_STAGE").unwrap();
        let vault = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let manifest: Value =
            serde_json::from_slice(&fs::read(Path::new(&stage).join("transition.json")).unwrap())
                .unwrap();
        let registry: Value = serde_json::from_slice(
            &fs::read(Path::new(&vault).join("metadata/asset-import-registry.v1.json")).unwrap(),
        )
        .unwrap();
        for (pack, pins) in manifest["packs"].as_object().unwrap() {
            assert_eq!(registry["packs"][pack]["revision"], pins["revision"]);
        }
        let aliases = manifest["aliases_requiring_project_migration"]
            .as_array()
            .unwrap();
        assert!(!aliases.is_empty());
        let baseline = std::env::var("OPENRPG_EXPORT_BASELINE").ok().map(|path| {
            let value: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(value["schema"], "openrpg.variant-export-baseline.v1");
            assert_eq!(
                value["stage_manifest_sha256"],
                forge_core::bytes_sha256(
                    &fs::read(Path::new(&stage).join("transition.json")).unwrap()
                )
                .to_string()
            );
            assert_eq!(value["exports"].as_object().unwrap().len(), aliases.len());
            value
        });
        let mut library = Library::new(Path::new(&vault)).unwrap();
        library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    limit: 1,
                    ..LibraryQuery::default()
                },
            })
            .unwrap();
        for (index, alias) in aliases.iter().enumerate() {
            let kept = required(alias, "retained_id").unwrap();
            let retired = required(alias, "retired_id").unwrap();
            let snapshot = library.snapshot.as_ref().unwrap();
            assert!(snapshot.by_id.contains_key(kept));
            assert!(!snapshot.by_id.contains_key(retired));
            let pin =
                forge_core::ContentHash::parse(required(alias, "retired_sha256").unwrap()).unwrap();
            let LibraryResponse::Model { model } = library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id(retired),
                    sha256: pin,
                })
                .unwrap_or_else(|error| panic!("{retired}: {error}"))
            else {
                panic!("model expected")
            };
            assert_eq!(model.id, retired);
            assert_eq!(forge_core::bytes_sha256(&model.bytes), pin);
            let exported = library.export_private_models(
                &[(vault_asset_id(retired), pin)],
                "2026-11-11",
                crate::asset_import_native::MAX_EXPORT_BYTES,
            );
            let expectation = baseline.as_ref().map(|v| &v["exports"][retired]);
            if let Some(expected) = expectation {
                assert_eq!(expected["sha256"], pin.to_string());
            }
            match exported {
                Ok(exported) => {
                    if let Some(expected) = expectation {
                        assert_eq!(expected["outcome"], "success");
                    }
                    assert_eq!(
                        exported.files.get(&format!("assets/{pin}.glb")),
                        Some(&model.bytes)
                    );
                }
                Err(error) => {
                    let expected =
                        expectation.unwrap_or_else(|| panic!("{retired} export: {error}"));
                    assert_eq!(expected["outcome"], "error");
                    assert_eq!(expected["error"], error);
                }
            }
            if (index + 1) % 25 == 0 {
                eprintln!(
                    "Verified {} of {} published references and exports",
                    index + 1,
                    aliases.len()
                );
            }
        }
        if baseline.is_some() {
            eprintln!(
                "Verified {} published legacy references, baseline export outcomes and unique visible IDs; models not removed",
                aliases.len()
            );
        } else {
            eprintln!(
                "Verified {} published legacy references, exports and unique visible IDs; models not removed",
                aliases.len()
            );
        }
    }

    #[test]
    fn vault_model_transport_refuses_preserved_sources_and_invalid_envelopes() {
        let (root, _) = fixture();
        let support_id = add_source_support(&root);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!()
        };
        assert!(
            library
                .execute(LibraryRequest::Model {
                    id: support_id.clone(),
                    revision: page.revision.clone(),
                })
                .unwrap_err()
                .contains("non plaçable")
        );
        assert!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id(&support_id),
                    sha256: forge_core::ContentHash::from_bytes([0; 32]),
                })
                .unwrap_err()
                .contains("non plaçable")
        );
        // This fixture has matching metadata hashes but deliberately contains
        // only three bytes. Metadata integrity is not model admission.
        assert!(
            library
                .execute(LibraryRequest::Model {
                    id: "demo.arbre-eclaire".into(),
                    revision: page.revision,
                })
                .unwrap_err()
                .contains("GLB")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn vault_model_transport_refuses_oversized_payload_before_reading() {
        let (root, revision) = fixture();
        let file = fs::OpenOptions::new()
            .write(true)
            .open(root.join("normalized/demo/models/a.glb"))
            .unwrap();
        file.set_len(MAX_MODEL + 1).unwrap();
        drop(file);
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Model {
                    id: "demo.arbre-eclaire".into(),
                    revision,
                })
                .is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn valid_model_fixture(root: &Path) -> Vec<u8> {
        // Minimal aligned GLB, deliberately not a geometry/runtime qualification.
        let mut json = br#"{"asset":{"version":"2.0"}}"#.to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut bytes = b"glTF".to_vec();
        bytes.extend_from_slice(&2_u32.to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(20 + json.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(json.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(b"JSON");
        bytes.extend_from_slice(&json);
        set_model_fixture(root, &bytes);
        bytes
    }

    pub(super) fn set_model_fixture(root: &Path, bytes: &[u8]) {
        let catalog_path = root.join("normalized/demo/catalog.v1.json");
        let pack = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(pack.join("details.v1.json")).unwrap()).unwrap();
        let mut profiles: Value =
            serde_json::from_slice(&fs::read(pack.join("profiles.v1.json")).unwrap()).unwrap();
        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let hash = sha256(bytes);
        details["assets"][0]["model_sha256"] = hash.clone().into();
        profiles["profiles"][0]["model_content_sha256"] = hash.clone().into();
        catalog["assets"][0]["sha256"] = hash.clone().into();
        fs::write(root.join("normalized/demo/models/a.glb"), bytes).unwrap();
        write_pack_fixture(root, "demo", &details, &profiles, &catalog, &catalog_path);
    }

    fn compacted_model_fixture(root: &Path, bytes: &[u8]) -> Vec<u8> {
        fs::create_dir_all(root.join(".forge-storage/packs")).unwrap();
        fs::write(
            root.join(".forge-storage/root.v1.json"),
            br#"{"schema":1,"vault_id":"11111111111111111111111111111111"}"#,
        )
        .unwrap();
        fs::write(
            root.join(".forge-storage/packs/22222222222222222222222222222222.pack"),
            bytes,
        )
        .unwrap();
        let descriptor = forge_delivery::vault_storage::Descriptor {
            schema: 1,
            vault_id: "1".repeat(32),
            bytes: bytes.len() as u64,
            sha256: sha256(bytes),
            segments: vec![forge_delivery::vault_storage::Segment {
                pack: "2".repeat(32),
                offset: 0,
                stored_bytes: bytes.len() as u64,
                bytes: bytes.len() as u64,
                sha256: sha256(bytes),
                codec: "raw".into(),
            }],
        };
        let mut envelope = forge_delivery::vault_storage::MAGIC.to_vec();
        envelope.extend(serde_json::to_vec(&descriptor).unwrap());
        fs::write(root.join("normalized/demo/models/a.glb"), &envelope).unwrap();
        envelope
    }

    #[test]
    fn vault_model_transport_pins_selection_and_persisted_content() {
        let (root, _) = fixture();
        let mut bytes = valid_model_fixture(&root);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!()
        };
        let id = page.assets[0].id.clone();
        let LibraryResponse::Model { model } = library
            .execute(LibraryRequest::Model {
                id: id.clone(),
                revision: page.revision.clone(),
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(model.bytes, bytes);
        assert_eq!(model.asset_id, vault_asset_id(&id));
        assert!(matches!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: model.asset_id,
                    sha256: model.sha256
                })
                .unwrap(),
            LibraryResponse::Model { .. }
        ));
        assert!(
            library
                .execute(LibraryRequest::Model {
                    id,
                    revision: "stale".into()
                })
                .is_err()
        );
        assert!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: model.asset_id,
                    sha256: forge_core::ContentHash::from_bytes([0; 32])
                })
                .is_err()
        );
        assert!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id("unknown"),
                    sha256: model.sha256
                })
                .is_err()
        );
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        fs::write(root.join("normalized/demo/models/a.glb"), bytes).unwrap();
        assert!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: model.asset_id,
                    sha256: model.sha256
                })
                .is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "Validates card, original model bytes and export against the same fixture"
    )]
    fn consolidated_legacy_reference_returns_original_bytes_without_an_extra_card() {
        fn model(id: &str) -> Vec<u8> {
            let mut json =
                format!(r#"{{"asset":{{"version":"2.0"}},"extras":{{"id":"{id}"}}}}"#).into_bytes();
            while !json.len().is_multiple_of(4) {
                json.push(b' ');
            }
            let total = 20 + json.len() + 8 + 4;
            let mut bytes = b"glTF".to_vec();
            let total = u32::try_from(total).unwrap();
            let json_size = u32::try_from(json.len()).unwrap();
            for n in [2_u32, total, json_size, 0x4e4f_534a] {
                bytes.extend_from_slice(&n.to_le_bytes());
            }
            bytes.extend_from_slice(&json);
            bytes.extend_from_slice(&4_u32.to_le_bytes());
            bytes.extend_from_slice(b"BIN\0data");
            bytes
        }
        let (root, _) = fixture();
        let kept = model("kept");
        let old = model("old");
        set_model_fixture(&root, &kept);
        let old_id = "demo.variant-abc.arbre-eclaire";
        let old_sha = sha256(&old);
        let json_len = u32::from_le_bytes(old[12..16].try_into().unwrap()) as usize;
        let prefix = &old[..20 + json_len];
        let tail = &old[20 + json_len..];
        let recipe = serde_json::json!({"schema":"openrpg.legacy-glb-recipe.v1",
            "prefix_hex":legacy::encode_test_hex(prefix),
            "shared_tail_sha256":sha256(tail),"logical_sha256":old_sha,"logical_bytes":old.len()});
        let pack = root.join("metadata/rev/demo/one");
        let catalog_path = root.join("normalized/demo/catalog.v1.json");
        let mut details: Value =
            serde_json::from_slice(&fs::read(pack.join("details.v1.json")).unwrap()).unwrap();
        let profiles: Value =
            serde_json::from_slice(&fs::read(pack.join("profiles.v1.json")).unwrap()).unwrap();
        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let mut old_detail = details["assets"][0].clone();
        old_detail["id"] = old_id.into();
        old_detail["names"] = serde_json::json!({"fr":"Ancienne lanterne"});
        old_detail["tags"] = serde_json::json!(["lucioles"]);
        old_detail["model_sha256"] = old_sha.clone().into();
        old_detail["model_path"] = root
            .join("normalized/demo/models/old.glb")
            .display()
            .to_string()
            .into();
        let mut old_profile = profiles["profiles"][0].clone();
        old_profile["external_id"] = old_id.into();
        old_profile["model_content_sha256"] = old_sha.clone().into();
        let mut old_catalog = catalog["assets"][0].clone();
        old_catalog["id"] = old_id.into();
        old_catalog["sha256"] = old_sha.clone().into();
        old_catalog["model"] = "models/old.glb".into();
        catalog["assets"].as_array_mut().unwrap().push(old_catalog);
        details["assets"][0]["consolidated_variants"] = serde_json::json!([{
            "retired_id":old_id, "retired_uuid":vault_asset_id(old_id).to_string(),
            "retired_model_sha256":old_sha,
            "original_detail":old_detail,
            "original_profile":old_profile, "legacy_recipe":recipe
        }]);
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &catalog_path);
        let mut library = Library::new(&root).unwrap();
        let pin = forge_core::ContentHash::parse(&old_sha).unwrap();
        let LibraryResponse::Model { model } = library
            .execute(LibraryRequest::ModelReference {
                asset_id: vault_asset_id(old_id),
                sha256: pin,
            })
            .unwrap()
        else {
            panic!("legacy model expected")
        };
        assert_eq!(model.id, old_id);
        assert_eq!(model.sha256, pin);
        assert_eq!(model.bytes, old);
        let exported = library
            .export_private_models(
                &[(vault_asset_id(old_id), pin)],
                "2026-11-11",
                8 * 1024 * 1024,
            )
            .unwrap();
        assert_eq!(exported.catalog.assets[0].id, vault_asset_id(old_id));
        assert_eq!(exported.files.get(&format!("assets/{pin}.glb")), Some(&old));
        let canonical_pin = forge_core::bytes_sha256(&kept);
        let canonical = library
            .export_private_models(
                &[(vault_asset_id("demo.arbre-eclaire"), canonical_pin)],
                "2026-11-11",
                8 * 1024 * 1024,
            )
            .unwrap();
        let proof = canonical
            .files
            .iter()
            .find(|(path, _)| path.starts_with("licenses/"))
            .unwrap()
            .1;
        let proof: Value = serde_json::from_slice(proof).unwrap();
        assert_eq!(
            proof["metadata"]["consolidated_variants"][0]["retired_id"],
            old_id
        );
        assert!(
            proof["metadata"]["consolidated_variants"][0]
                .get("legacy_recipe")
                .is_none()
        );
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("page expected")
        };
        assert_eq!(page.assets.len(), 1);
        for text in ["ancienne lanterne", "lucioles", old_id] {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: text.to_owned(),
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("page expected")
            };
            assert_eq!(page.assets.len(), 1, "search by former metadata: {text}");
            assert_eq!(page.assets[0].id, "demo.arbre-eclaire");
        }
        assert!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id(old_id),
                    sha256: forge_core::ContentHash::from_bytes([0; 32]),
                })
                .is_err()
        );
        // A legacy version may have a different binary payload. Its verified
        // shared-storage descriptor remains in the registry, with no old GLB.
        fs::create_dir_all(root.join(".forge-storage/packs")).unwrap();
        fs::write(
            root.join(".forge-storage/root.v1.json"),
            br#"{"schema":1,"vault_id":"11111111111111111111111111111111"}"#,
        )
        .unwrap();
        fs::write(
            root.join(".forge-storage/packs/22222222222222222222222222222222.pack"),
            &old,
        )
        .unwrap();
        let descriptor = forge_delivery::vault_storage::Descriptor {
            schema: 1,
            vault_id: "1".repeat(32),
            bytes: old.len() as u64,
            sha256: old_sha.clone(),
            segments: vec![forge_delivery::vault_storage::Segment {
                pack: "2".repeat(32),
                offset: 0,
                stored_bytes: old.len() as u64,
                bytes: old.len() as u64,
                sha256: old_sha.clone(),
                codec: "raw".to_owned(),
            }],
        };
        details["assets"][0]["consolidated_variants"][0]["legacy_recipe"] = serde_json::json!({
            "schema":"openrpg.legacy-vault-descriptor.v1", "logical_sha256":old_sha,
            "logical_bytes":old.len(), "descriptor":descriptor
        });
        let second_id = "demo.variant-def.arbre-eclaire";
        let mut second_variant = details["assets"][0]["consolidated_variants"][0].clone();
        second_variant["retired_id"] = second_id.into();
        second_variant["retired_uuid"] = vault_asset_id(second_id).to_string().into();
        second_variant["original_detail"]["id"] = second_id.into();
        second_variant["original_profile"]["external_id"] = second_id.into();
        details["assets"][0]["consolidated_variants"]
            .as_array_mut()
            .unwrap()
            .push(second_variant);
        let mut second_catalog = catalog["assets"][1].clone();
        second_catalog["id"] = second_id.into();
        catalog["assets"]
            .as_array_mut()
            .unwrap()
            .push(second_catalog);
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &catalog_path);
        let mut library = Library::new(&root).unwrap();
        for historical_id in [old_id, second_id] {
            let LibraryResponse::Model { model } = library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id(historical_id),
                    sha256: pin,
                })
                .unwrap()
            else {
                panic!("embedded legacy model expected")
            };
            assert_eq!(model.bytes, old);
            let exported = library
                .export_private_models(
                    &[(vault_asset_id(historical_id), pin)],
                    "2026-11-11",
                    8 * 1024 * 1024,
                )
                .unwrap();
            assert_eq!(exported.files.get(&format!("assets/{pin}.glb")), Some(&old));
        }
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("page expected")
        };
        assert_eq!(page.assets.len(), 1);
        library.before_reply_hook = Some(|root| {
            fs::write(root.join("metadata/asset-import-registry.v1.json"), b"{}").unwrap();
        });
        assert!(
            library
                .execute(LibraryRequest::ModelReference {
                    asset_id: vault_asset_id(old_id),
                    sha256: pin,
                })
                .unwrap_err()
                .contains("registre modifié")
        );
        fs::remove_dir_all(root).unwrap();
    }

    pub(super) fn fixture() -> (PathBuf, String) {
        let root = std::env::temp_dir().join(format!(
            "forge-library-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        fixture_at(root)
    }

    #[test]
    fn compacted_vault_model_keeps_library_pins_and_exports_real_glb() {
        let (root, _) = fixture();
        let bytes = valid_model_fixture(&root);
        let model = root.join("normalized/demo/models/a.glb");
        let registry = fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap();
        let envelope = compacted_model_fixture(&root, &bytes);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!()
        };
        let pin = forge_core::bytes_sha256(&bytes);
        let id = vault_asset_id(&page.assets[0].id);
        let exported = library
            .export_private_models(&[(id, pin)], "2026-10-27", 1024 * 1024)
            .unwrap();
        let asset = &exported.catalog.assets[0];
        assert_eq!(asset.payload.bytes, bytes.len() as u64);
        assert_eq!(asset.payload.sha256, pin);
        assert_eq!(exported.files[&asset.payload.path], bytes);
        assert_eq!(fs::read(&model).unwrap(), envelope);
        assert_eq!(
            fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap(),
            registry
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_graph_private_export_reads_compacted_model_and_refuses_tampered_program() {
        let (root, _) = fixture();
        let mut bytes = crate::source_graph_test_fixture::fixture().unwrap();
        set_model_fixture(&root, &bytes);
        let envelope = compacted_model_fixture(&root, &bytes);
        let registry_path = root.join("metadata/asset-import-registry.v1.json");
        let registry = fs::read(&registry_path).unwrap();
        let model = root.join("normalized/demo/models/a.glb");
        let id = vault_asset_id("demo.arbre-eclaire");
        let mut library = Library::new(&root).unwrap();
        let exported = library
            .export_private_models(
                &[(id, forge_core::bytes_sha256(&bytes))],
                "2026-11-02",
                1024 * 1024,
            )
            .unwrap();
        let asset = &exported.catalog.assets[0];
        assert_eq!(exported.files[&asset.payload.path], bytes);
        assert_eq!(fs::read(&model).unwrap(), envelope);
        assert_eq!(fs::read(&registry_path).unwrap(), registry);

        let offset = bytes
            .windows(crate::source_graph_test_fixture::FORWARD.len())
            .position(|window| window == crate::source_graph_test_fixture::FORWARD.as_bytes())
            .unwrap();
        bytes[offset] ^= 1;
        set_model_fixture(&root, &bytes);
        let envelope = compacted_model_fixture(&root, &bytes);
        let registry = fs::read(&registry_path).unwrap();
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .export_private_models(
                    &[(id, forge_core::bytes_sha256(&bytes))],
                    "2026-11-02",
                    1024 * 1024
                )
                .is_err()
        );
        assert_eq!(fs::read(&model).unwrap(), envelope);
        assert_eq!(fs::read(&registry_path).unwrap(), registry);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn private_vault_export_captures_exact_bytes_and_declared_provenance_without_writes() {
        let (root, _) = fixture();
        let bytes = valid_model_fixture(&root);
        let registry = fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap();
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!()
        };
        let pin = forge_core::bytes_sha256(&bytes);
        let id = vault_asset_id(&page.assets[0].id);
        let exported = library
            .export_private_models(&[(id, pin)], "2026-10-22", 1024 * 1024)
            .unwrap();
        assert_eq!(exported.catalog.assets.len(), 1);
        let asset = &exported.catalog.assets[0];
        assert_eq!(asset.id, id);
        assert_eq!(asset.payload.sha256, pin);
        assert_eq!(exported.files[&asset.payload.path], bytes);
        assert_eq!(asset.provenance.license, "CC0");
        assert!(asset.provenance.rights.local_use);
        assert_eq!(
            asset.provenance.rights.redistribution,
            forge_assets::governed_import::RedistributionRights::Forbidden
        );
        assert!(exported.catalog.validate_for_publication().is_err());
        let proof: Value =
            serde_json::from_slice(&exported.files[&asset.provenance.evidence]).unwrap();
        assert_eq!(proof["package_copy_acquired_on"], "2026-10-22");
        assert!(proof["original_acquisition_date"].is_null());
        assert_eq!(proof["model_sha256"], pin.to_string());
        assert_eq!(proof["library_id"], page.assets[0].id);
        assert_eq!(
            fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap(),
            registry
        );
        assert_eq!(
            fs::read(root.join("normalized/demo/models/a.glb")).unwrap(),
            bytes
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn private_vault_export_refuses_missing_pins_budget_date_and_corrupt_models() {
        let (root, _) = fixture();
        let mut bytes = valid_model_fixture(&root);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!()
        };
        let pair = (
            vault_asset_id(&page.assets[0].id),
            forge_core::bytes_sha256(&bytes),
        );
        assert!(
            library
                .export_private_models(&[pair], "2026-10-22", 1)
                .is_err()
        );
        assert!(
            library
                .export_private_models(&[pair], "unknown", 1024 * 1024)
                .is_err()
        );
        assert!(
            library
                .export_private_models(&[pair, pair], "2026-10-22", 1024 * 1024)
                .is_err()
        );
        assert!(
            library
                .export_private_models(
                    &[(pair.0, forge_core::bytes_sha256(b"missing"))],
                    "2026-10-22",
                    1024 * 1024
                )
                .is_err()
        );
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        fs::write(root.join("normalized/demo/models/a.glb"), bytes).unwrap();
        assert!(
            library
                .export_private_models(&[pair], "2026-10-22", 1024 * 1024)
                .is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Requires an explicit private Vault model pin and a fresh external evidence path"]
    fn live_selected_private_vault_export() {
        use std::io::Write;
        let root = PathBuf::from(std::env::var("OPENRPG_ASSET_VAULT").expect("explicit Vault"));
        let id: forge_core::AssetId = std::env::var("OPENRPG_GATE6_TEST_ASSET_ID")
            .unwrap()
            .parse()
            .unwrap();
        let pin = forge_core::ContentHash::parse(
            &std::env::var("OPENRPG_GATE6_TEST_ASSET_SHA256").unwrap(),
        )
        .unwrap();
        let utc = std::env::var("OPENRPG_GATE6_TEST_UTC").unwrap();
        let output = PathBuf::from(std::env::var("OPENRPG_GATE6_TEST_REPORT").unwrap());
        let mut library = Library::new(&root).unwrap();
        let started = std::time::Instant::now();
        let snapshot = library
            .export_private_models(
                &[(id, pin)],
                utc.get(..10).unwrap(),
                crate::asset_import_native::MAX_EXPORT_BYTES,
            )
            .unwrap();
        assert_eq!(snapshot.catalog.assets.len(), 1);
        assert!(snapshot.catalog.validate_for_publication().is_err());
        let asset = &snapshot.catalog.assets[0];
        assert_eq!(asset.id, id);
        assert_eq!(asset.payload.sha256, pin);
        assert_eq!(
            forge_core::bytes_sha256(&snapshot.files[&asset.payload.path]),
            pin
        );
        let report = serde_json::json!({"schema":"forge.gate6.live-vault-private-export.v1","utc":utc,"asset_id":id,"model_sha256":pin,"model_bytes":asset.payload.bytes,"license":asset.provenance.license,"proof_file":asset.provenance.evidence,"export_files":snapshot.files.len(),"export_bytes":snapshot.files.values().map(|bytes|bytes.len() as u64).sum::<u64>(),"seconds":started.elapsed().as_secs_f64(),"local_catalog_valid":true,"public_export_refused":true,"vault_written":false,"provider_called":false,"native_game_qualified":false,"gate_closed":false});
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)
            .unwrap();
        file.write_all(&serde_json::to_vec_pretty(&report).unwrap())
            .unwrap();
        println!("{report}");
    }

    #[test]
    fn assistant_asset_search_shares_bounded_metadata_without_private_paths() {
        use crate::{assistant_asset_protocol::AssetQuery, assistant_assets_native};
        let (root, _) = fixture();
        valid_model_fixture(&root);
        let mut library = Library::new(&root).unwrap();
        let page = assistant_assets_native::search(
            &mut library,
            &AssetQuery {
                text: "Arbre".into(),
                pack: "demo".into(),
                offset: 0,
            },
        )
        .unwrap();
        assert_eq!(page.assets.len(), 1);
        assert_eq!(page.assets[0].asset.name, "Arbre éclairé");
        assert!(!page.assets[0].asset.model_verified);
        let bytes = serde_json::to_string(&page).unwrap();
        assert!(!bytes.contains(&root.display().to_string()));
        assert!(!bytes.contains("model_path"));
        assert!(!bytes.contains("source_path"));
        assert!(!bytes.contains("catalog_asset"));
        assert!(!page.assets[0].asset.runtime_qualified);
        drop(library);
        discard_assistant_fixture(&root);
    }

    #[test]
    fn mcp_asset_search_requires_reviewed_permission_and_keeps_results_read_only() {
        use crate::{
            assistant_asset_protocol::{AssetQuery, AssetSearchPage},
            assistant_assets_native,
            assistant_mcp::ToolCall,
            mcp_protocol::McpRequest,
        };
        let (root, _) = fixture();
        valid_model_fixture(&root);
        let mut library = Library::new(&root).unwrap();
        let (mut host, mut scope) = mcp_asset_fixture(&root, &mut library);
        scope.assets = None;
        let mut controller = mcp_asset_controller(&root);
        let preview = controller
            .ui(
                &mut host,
                McpRequest::Preview {
                    scope: scope.clone(),
                },
            )
            .unwrap();
        let authorize = |scope| McpRequest::Authorize {
            scope,
            expected_context_hash: preview.context_hash.unwrap(),
        };
        let search = || {
            ToolCall::SearchAssets(AssetQuery {
                text: "Arbre".into(),
                pack: "demo".into(),
                offset: 0,
            })
        };
        let utc = "2026-10-22T20:00:00Z";
        scope.allow_asset_search = true;
        assert!(controller.ui(&mut host, authorize(scope.clone())).is_err());
        assert!(!controller.allows_asset_search(&mut host).unwrap());
        let preview = controller
            .ui(
                &mut host,
                McpRequest::Preview {
                    scope: scope.clone(),
                },
            )
            .unwrap();
        assert!(
            controller
                .tool_with_asset_search(&mut host, utc, search(), |_| panic!(
                    "search before approval"
                ))
                .is_err()
        );
        controller
            .ui(
                &mut host,
                McpRequest::Authorize {
                    scope,
                    expected_context_hash: preview.context_hash.unwrap(),
                },
            )
            .unwrap();
        assert!(controller.allows_asset_search(&mut host).unwrap());
        let result = controller
            .tool_with_asset_search(&mut host, utc, search(), |query| {
                assistant_assets_native::search(&mut library, query)
            })
            .unwrap();
        let page: AssetSearchPage = serde_json::from_value(result).unwrap();
        assert_eq!(page.assets.len(), 1);
        assert!(!page.assets[0].asset.model_verified);
        assert!(
            controller
                .context(&mut host)
                .unwrap()
                .unwrap()
                .asset_catalog
                .is_none()
        );
        assert!(controller.status().unwrap().proposals.is_empty());
        controller.revoke_view().unwrap();
        assert!(!controller.allows_asset_search(&mut host).unwrap());
        assert!(
            controller
                .tool_with_asset_search(&mut host, utc, search(), |_| panic!(
                    "search after revocation"
                ))
                .is_err()
        );
        drop(host);
        drop(library);
        discard_assistant_fixture(&root);
    }

    #[test]
    fn assistant_asset_resolution_verifies_model_pins_and_rejects_corruption_or_stale_catalog() {
        use crate::{
            assistant_asset_protocol::{AssetQuery, AssetSelection},
            assistant_assets_native,
        };
        let (root, _) = fixture();
        valid_model_fixture(&root);
        let mut library = Library::new(&root).unwrap();
        let page = assistant_assets_native::search(
            &mut library,
            &AssetQuery {
                text: "Arbre".into(),
                pack: "demo".into(),
                offset: 0,
            },
        )
        .unwrap();
        let selection = AssetSelection {
            revision: page.revision,
            ids: vec![page.assets[0].library_id.clone()],
            allow_placement: false,
        };
        let verified = assistant_assets_native::resolve(&mut library, &selection).unwrap();
        assert!(verified.catalog_for(&selection).unwrap().context().assets[0].model_verified);
        let creation = AssetSelection {
            allow_placement: true,
            ..selection.clone()
        };
        assert!(verified.catalog_for(&creation).is_err());
        let allowed = assistant_assets_native::resolve(&mut library, &creation).unwrap();
        assert!(
            allowed
                .catalog_for(&creation)
                .unwrap()
                .context()
                .allow_placement
        );
        let mut changed = selection.clone();
        changed.ids.push(changed.ids[0].clone());
        assert!(verified.catalog_for(&changed).is_err());
        assert!(assistant_assets_native::resolve(&mut library, &changed).is_err());
        let path = root.join("normalized/demo/models/a.glb");
        let original = fs::read(&path).unwrap();
        fs::write(&path, b"corrupt").unwrap();
        assert!(assistant_assets_native::resolve(&mut library, &selection).is_err());
        fs::write(&path, &original).unwrap();
        let registry = root.join("metadata/asset-import-registry.v1.json");
        let mut bytes = fs::read(&registry).unwrap();
        bytes.push(b'\n');
        fs::write(&registry, bytes).unwrap();
        assert!(assistant_assets_native::resolve(&mut library, &selection).is_err());
        drop(library);
        discard_assistant_fixture(&root);
    }

    fn mcp_asset_fixture(
        root: &Path,
        library: &mut Library,
    ) -> (
        forge_project::authoring::host::AuthoringHost,
        crate::mcp_protocol::ScopeRequest,
    ) {
        use crate::{
            assistant_asset_protocol::{AssetQuery, AssetSelection},
            assistant_assets_native,
        };
        use forge_project::{
            assistant::selection::{Region, Selection},
            authoring::{AuthoringRequest, host::AuthoringHost, new_terrain},
        };
        let page = assistant_assets_native::search(
            library,
            &AssetQuery {
                text: "Arbre".into(),
                pack: "demo".into(),
                offset: 0,
            },
        )
        .unwrap();
        fs::create_dir(root.join("mcp-authoring")).unwrap();
        let mut host = AuthoringHost::new(&root.join("mcp-authoring")).unwrap();
        let state = host
            .execute(AuthoringRequest::CreateZone {
                document: Box::new(new_terrain("mcp-assets", "zone", "Original").unwrap()),
            })
            .unwrap();
        let scope = crate::mcp_protocol::ScopeRequest {
            allow_asset_search: false,
            expected_head: state.zone_head.unwrap().content_hash().unwrap(),
            selection: Selection {
                zone_properties: true,
                ..Selection::default()
            },
            region: Region {
                minimum: forge_core::Vec3::new(-5.0, -5.0, -5.0),
                maximum: forge_core::Vec3::new(5.0, 5.0, 5.0),
            },
            assets: Some(AssetSelection {
                revision: page.revision,
                ids: vec![page.assets[0].library_id.clone()],
                allow_placement: true,
            }),
        };
        (host, scope)
    }

    fn authorize_mcp_assets(
        controller: &mut crate::assistant_mcp_controller::Controller,
        host: &mut forge_project::authoring::host::AuthoringHost,
        library: &mut Library,
        scope: &crate::mcp_protocol::ScopeRequest,
    ) -> forge_project::assistant::selection::PlanningContext {
        use crate::{assistant_assets_native, mcp_protocol::McpRequest};
        let preview = controller
            .ui_with_assets(
                host,
                McpRequest::Preview {
                    scope: scope.clone(),
                },
                |selection| assistant_assets_native::resolve(library, selection),
            )
            .unwrap();
        assert!(controller.context(host).unwrap().is_none());
        let authorized = controller
            .ui_with_assets(
                host,
                McpRequest::Authorize {
                    scope: scope.clone(),
                    expected_context_hash: preview.context_hash.unwrap(),
                },
                |selection| assistant_assets_native::resolve(library, selection),
            )
            .unwrap();
        assert_eq!(authorized.context_hash, preview.context_hash);
        controller.context(host).unwrap().unwrap()
    }

    fn mcp_tree_proposal(
        context: &forge_project::assistant::selection::PlanningContext,
    ) -> forge_project::assistant::planning::PlanProposal {
        use forge_project::assistant::planning::{PlanProposal, PlannedOperation};
        PlanProposal {
            context_hash: context.content_hash().unwrap(),
            summary: "Place verified tree".into(),
            missing_capabilities: vec![],
            operations: vec![PlannedOperation::PlaceAsset {
                key: "tree".into(),
                name: "Arbre relu".into(),
                asset_id: context.asset_catalog.as_ref().unwrap().assets[0].asset_id,
                position: forge_core::Vec3::ZERO,
                yaw_degrees: 0.0,
                scale: 1.0,
            }],
        }
    }

    fn mcp_asset_controller(root: &Path) -> crate::assistant_mcp_controller::Controller {
        let mut controller = crate::assistant_mcp_controller::Controller::default();
        controller
            .set_storage_root(&root.join("mcp-authoring"))
            .unwrap();
        controller.set_transport_open(true);
        controller
    }

    #[test]
    fn mcp_asset_scope_requires_native_verification_and_preserves_exact_catalog_on_restart() {
        use crate::{assistant_assets_native, assistant_mcp::ToolCall, mcp_protocol::McpRequest};
        use forge_core::CommandId;
        let (root, _) = fixture();
        valid_model_fixture(&root);
        let mut library = Library::new(&root).unwrap();
        let (mut host, scope) = mcp_asset_fixture(&root, &mut library);
        let mut controller = mcp_asset_controller(&root);
        assert!(
            controller
                .ui(
                    &mut host,
                    McpRequest::Preview {
                        scope: scope.clone()
                    }
                )
                .is_err()
        );
        let context = authorize_mcp_assets(&mut controller, &mut host, &mut library, &scope);
        let hash = context.content_hash().unwrap();
        let catalog = context.asset_catalog.as_ref().unwrap();
        assert_eq!(catalog.assets.len(), 1);
        assert!(catalog.allow_placement && catalog.assets[0].model_verified);
        assert!(
            !serde_json::to_string(&context)
                .unwrap()
                .contains(&root.display().to_string())
        );
        let staged = controller
            .tool(
                &mut host,
                "2026-10-22T20:00:00Z",
                ToolCall::ProposeEdits(Box::new(mcp_tree_proposal(&context))),
            )
            .unwrap();
        let old_review = controller.status().unwrap().proposals[0].review_hash;
        let id: CommandId = serde_json::from_value(staged["command_id"].clone()).unwrap();
        drop(controller);
        let mut controller = mcp_asset_controller(&root);
        authorize_mcp_assets(&mut controller, &mut host, &mut library, &scope);
        let restored = controller.status().unwrap();
        assert_eq!(restored.proposals.len(), 1);
        assert_eq!(restored.proposals[0].command_id, id);
        assert_ne!(restored.proposals[0].review_hash, old_review);
        assert_eq!(controller.context(&mut host).unwrap().unwrap(), context);
        assert!(
            controller
                .ui(
                    &mut host,
                    McpRequest::Apply {
                        command_id: id,
                        review_hash: old_review
                    }
                )
                .is_err()
        );
        controller.ui(&mut host, McpRequest::Revoke).unwrap();
        let mut changed = scope.clone();
        changed.assets.as_mut().unwrap().allow_placement = false;
        let changed_preview = controller
            .ui_with_assets(
                &mut host,
                McpRequest::Preview {
                    scope: changed.clone(),
                },
                |selection| assistant_assets_native::resolve(&mut library, selection),
            )
            .unwrap();
        assert_ne!(changed_preview.context_hash, Some(hash));
        assert!(
            controller
                .ui_with_assets(
                    &mut host,
                    McpRequest::Authorize {
                        scope: changed,
                        expected_context_hash: hash
                    },
                    |selection| assistant_assets_native::resolve(&mut library, selection)
                )
                .is_err()
        );
        fs::write(root.join("normalized/demo/models/a.glb"), b"corrupt").unwrap();
        assert!(
            controller
                .ui_with_assets(&mut host, McpRequest::Preview { scope }, |selection| {
                    assistant_assets_native::resolve(&mut library, selection)
                })
                .is_err()
        );
        drop(controller);
        drop(host);
        drop(library);
        discard_assistant_fixture(&root);
    }

    fn discard_assistant_fixture(root: &Path) {
        let absolute = root.canonicalize().unwrap();
        assert_eq!(
            absolute.parent(),
            Some(std::env::temp_dir().canonicalize().unwrap().as_path())
        );
        assert!(
            absolute
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("forge-library-")
        );
        fs::remove_dir_all(absolute).unwrap();
    }

    fn fixture_at(root: PathBuf) -> (PathBuf, String) {
        let pack = root.join("metadata/rev/demo/one");
        let catalog = root.join("normalized/demo");
        fs::create_dir_all(catalog.join("previews")).unwrap();
        fs::create_dir_all(catalog.join("models")).unwrap();
        fs::create_dir_all(&pack).unwrap();
        let png = include_bytes!("../icons/32x32.png");
        fs::write(catalog.join("previews/a.png"), png).unwrap();
        fs::write(catalog.join("models/a.glb"), b"glb").unwrap();
        let id = "demo.arbre-eclaire";
        let detail = serde_json::json!({"schema_version":1,"pack_id":"demo","assets":[{"id":id,"names":{"fr":"Arbre éclairé"},"descriptions":{"fr":"Grand chêne magique"},"tags":["forêt","vert"],"taxonomy":{"family":"nature","type":"tree","subtype":"oak"},"license":"CC0","model_path":catalog.join("models/a.glb").display().to_string(),"model_sha256":sha256(b"glb"),"source_catalog":catalog.join("catalog.v1.json").display().to_string(),"measurement":{"dimensions":[1.0,4.0,2.0],"triangles":12},"readiness":{"metadata_ready":true,"runtime_qualified":false}}]});
        let profile = serde_json::json!({"schema_version":1,"profiles":[{"external_id":id,"model_content_sha256":sha256(b"glb")}]});
        let cat = serde_json::json!({"id":"demo","assets":[{"id":id,"model":"models/a.glb","sha256":sha256(b"glb"),"preview":"previews/a.png","preview_sha256":sha256(png)}]});
        fs::write(
            catalog.join("catalog.v1.json"),
            serde_json::to_vec(&cat).unwrap(),
        )
        .unwrap();
        let d = serde_json::to_vec(&detail).unwrap();
        let p = serde_json::to_vec(&profile).unwrap();
        fs::write(pack.join("details.v1.json"), &d).unwrap();
        fs::write(pack.join("profiles.v1.json"), &p).unwrap();
        let reg = serde_json::json!({"schema_version":1,"packs":{"demo":{"path":"metadata/rev/demo/one","files":{"details.v1.json":sha256(&d),"profiles.v1.json":sha256(&p)}}}});
        let raw = serde_json::to_vec(&reg).unwrap();
        fs::create_dir_all(root.join("metadata")).unwrap();
        fs::write(root.join("metadata/asset-import-registry.v1.json"), &raw).unwrap();
        (root, snapshot_revision(&raw, None))
    }

    #[test]
    fn moved_vault_opens_pinned_metadata_from_its_previous_root() {
        let (previous_root, _) = fixture();
        let bytes = valid_model_fixture(&previous_root);
        let root = previous_root.with_extension("moved");
        fs::rename(&previous_root, &root).unwrap();
        let mut library = Library::with_previous_root(&root, Some(previous_root.clone())).unwrap();
        assert_eq!(
            search_page(&mut library, LibraryQuery::default()).total_assets,
            1
        );
        let response = library.execute(LibraryRequest::ModelReference {
            asset_id: vault_asset_id("demo.arbre-eclaire"),
            sha256: forge_core::ContentHash::from_bytes(Sha256::digest(&bytes).into()),
        });
        let LibraryResponse::Model { model } = response.unwrap() else {
            panic!("model expected from the moved Vault");
        };
        assert_eq!(model.bytes, bytes);
        assert!(
            library
                .safe_absolute(&previous_root.join("../secret.glb").to_string_lossy())
                .is_err()
        );
        discard_assistant_fixture(&root);
    }

    #[test]
    fn pinned_thumbnail_rejects_bad_content_and_changed_hash_separately() {
        let (root, _) = fixture();
        let preview = root.join("normalized/demo/previews/a.png");
        let bytes = fs::read(&preview).unwrap();
        let expected = sha256(&bytes);
        let id = "demo.arbre-eclaire";
        assert_eq!(read_thumbnail(&preview, &expected, id).unwrap(), bytes);
        let changed = read_thumbnail(&preview, &sha256(b"old"), id).unwrap_err();
        assert!(changed.contains(id) && changed.contains("catalogue"));
        let partial = &bytes[..24];
        fs::write(&preview, partial).unwrap();
        assert!(
            read_thumbnail(&preview, &sha256(partial), id)
                .unwrap_err()
                .contains("lire")
        );
        let other = preview.with_extension("JpEg");
        fs::write(&other, &bytes).unwrap();
        assert!(read_thumbnail(&other, &expected, id).is_err());
        let fake = [0xff, 0xd8, 0xff, 0xe0, 0xff, 0xd9];
        fs::write(&other, fake).unwrap();
        assert!(
            read_thumbnail(&other, &sha256(&fake), id)
                .unwrap_err()
                .contains("lire")
        );
        discard_assistant_fixture(&root);
    }

    #[test]
    fn shared_model_preview_loads_from_vault_without_legacy_copy() {
        let (root, _) = fixture();
        let catalog = root.join("normalized/demo/catalog.v1.json");
        let mut doc: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
        let image = fs::read(root.join("normalized/demo/previews/a.png")).unwrap();
        fs::create_dir_all(root.join("shared")).unwrap();
        fs::write(root.join("shared/preview.png"), &image).unwrap();
        doc["assets"][0]["preview_vault"] = Value::String("shared/preview.png".into());
        fs::write(&catalog, serde_json::to_vec(&doc).unwrap()).unwrap();
        fs::remove_file(root.join("normalized/demo/previews/a.png")).unwrap();
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("search expected")
        };
        let LibraryResponse::Thumbnail { bytes } = library
            .execute(LibraryRequest::Thumbnail {
                id: "demo.arbre-eclaire".into(),
                revision: page.revision,
            })
            .unwrap()
        else {
            panic!("thumbnail expected")
        };
        assert_eq!(bytes, image);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn shared_model_preview_refuses_path_traversal() {
        let (root, _) = fixture();
        let catalog = root.join("normalized/demo/catalog.v1.json");
        let mut doc: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
        doc["assets"][0]["preview_vault"] = Value::String("../outside.png".into());
        fs::write(&catalog, serde_json::to_vec(&doc).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(any(windows, unix))]
    #[test]
    fn configured_root_alias_keeps_reads_confined_to_canonical_vault() {
        let temporary = std::env::temp_dir();
        let parent = temporary.join(format!(
            "forge-library-root-alias-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&parent).unwrap();
        let physical = parent.join("physical-vault");
        let alias = parent.join("selected-vault");
        fs::create_dir(&physical).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&physical, &alias).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            // A junction needs no symlink privilege. Paths are data, never shell code.
            let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
            let output = std::process::Command::new(powershell)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "New-Item -ItemType Junction -Path $env:FORGE_TEST_ROOT_ALIAS -Target $env:FORGE_TEST_ROOT_TARGET -ErrorAction Stop | Out-Null",
                ])
                .env("FORGE_TEST_ROOT_ALIAS", &alias)
                .env("FORGE_TEST_ROOT_TARGET", &physical)
                .creation_flags(0x0800_0000)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        assert_eq!(
            alias.canonicalize().unwrap(),
            physical.canonicalize().unwrap()
        );
        let (configured, _) = fixture_at(alias.clone());
        let bytes = valid_model_fixture(&configured);
        let mut library = Library::new(&configured).unwrap();
        let page = search_page(&mut library, LibraryQuery::default());
        assert_eq!(page.total_assets, 1);
        let LibraryResponse::Model { model } = library
            .execute(LibraryRequest::ModelReference {
                asset_id: vault_asset_id("demo.arbre-eclaire"),
                sha256: forge_core::ContentHash::from_bytes(Sha256::digest(&bytes).into()),
            })
            .unwrap()
        else {
            panic!("model expected through the configured root alias");
        };
        assert_eq!(model.bytes, bytes);
        assert!(
            library
                .lexical_absolute(
                    &parent
                        .join("selected-vault-sibling/secret.glb")
                        .display()
                        .to_string()
                )
                .is_err()
        );
        assert!(
            library
                .lexical_absolute(&alias.join("../secret.glb").display().to_string())
                .is_err()
        );
        assert!(
            parent
                .canonicalize()
                .unwrap()
                .starts_with(temporary.canonicalize().unwrap())
        );
        #[cfg(windows)]
        fs::remove_dir(&alias).unwrap();
        #[cfg(unix)]
        fs::remove_file(&alias).unwrap();
        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn snapshot_reuses_indexes_and_canonical_paths_for_all_matching_assets() {
        let (root, _) = fixture();
        let pack = root.join("metadata/rev/demo/one");
        let catalog_root = root.join("normalized/demo");
        let details_path = pack.join("details.v1.json");
        let profiles_path = pack.join("profiles.v1.json");
        let catalog_path = catalog_root.join("catalog.v1.json");

        let mut details: Value = serde_json::from_slice(&fs::read(&details_path).unwrap()).unwrap();
        let mut second_details = details["assets"][0].clone();
        second_details["id"] = Value::String("demo.arbre-second".into());
        second_details["names"]["fr"] = Value::String("Second arbre".into());
        details["assets"]
            .as_array_mut()
            .unwrap()
            .push(second_details);
        let details_raw = serde_json::to_vec(&details).unwrap();
        fs::write(&details_path, &details_raw).unwrap();

        let mut profiles: Value =
            serde_json::from_slice(&fs::read(&profiles_path).unwrap()).unwrap();
        let mut second_profile = profiles["profiles"][0].clone();
        second_profile["external_id"] = Value::String("demo.arbre-second".into());
        profiles["profiles"]
            .as_array_mut()
            .unwrap()
            .push(second_profile);
        let profiles_raw = serde_json::to_vec(&profiles).unwrap();
        fs::write(&profiles_path, &profiles_raw).unwrap();

        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let mut second_catalog_asset = catalog["assets"][0].clone();
        second_catalog_asset["id"] = Value::String("demo.arbre-second".into());
        catalog["assets"]
            .as_array_mut()
            .unwrap()
            .push(second_catalog_asset);
        fs::write(&catalog_path, serde_json::to_vec(&catalog).unwrap()).unwrap();

        let registry_path = root.join("metadata/asset-import-registry.v1.json");
        let mut registry: Value =
            serde_json::from_slice(&fs::read(&registry_path).unwrap()).unwrap();
        registry["packs"]["demo"]["files"]["details.v1.json"] = Value::String(sha256(&details_raw));
        registry["packs"]["demo"]["files"]["profiles.v1.json"] =
            Value::String(sha256(&profiles_raw));
        fs::write(&registry_path, serde_json::to_vec(&registry).unwrap()).unwrap();

        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("la recherche doit retourner une page")
        };
        assert_eq!(page.total_assets, 2);
        assert_eq!(
            page.assets
                .iter()
                .map(|asset| asset.id.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["demo.arbre-eclaire", "demo.arbre-second"])
        );

        let stats = &library.snapshot.as_ref().unwrap().build_cache_stats;
        assert_eq!(stats.profile_lookups, 2);
        assert_eq!(stats.catalog_lookups, 2);
        assert_eq!(stats.catalog_cache_misses, 1);
        assert_eq!(stats.catalog_cache_hits, 1);
        assert!(stats.canonical_misses > 0);
        assert!(stats.canonical_hits > 0);
        eprintln!(
            "cache proof: profiles={} catalogs={} catalog_hits={} catalog_misses={} canonical_hits={} canonical_misses={}",
            stats.profile_lookups,
            stats.catalog_lookups,
            stats.catalog_cache_hits,
            stats.catalog_cache_misses,
            stats.canonical_hits,
            stats.canonical_misses
        );
        let _ = fs::remove_dir_all(root);
    }

    fn add_source_support(root: &Path) -> String {
        add_source_support_with_pack(root, "demo")
    }

    #[test]
    fn distinct_guid_alias_requires_matching_payload_and_metadata() {
        let (root, _) = fixture();
        let lib = Library::new(&root).unwrap();
        let a_guid = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let b_guid = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let meta_a =
            format!("fileFormatVersion: 2\nguid: {a_guid}\nPrefabImporter:\n  userData: \n");
        let meta_b =
            format!("fileFormatVersion: 2\nguid: {b_guid}\nPrefabImporter:\n  userData: \n");
        fs::write(root.join("a.meta"), &meta_a).unwrap();
        fs::write(root.join("b.meta"), &meta_b).unwrap();
        let a = serde_json::json!({"source_guid":a_guid,"source_sha256":sha256(b"shared"),
            "source_meta_file":"a.meta","source_meta_sha256":sha256(meta_a.as_bytes())});
        let mut b = serde_json::json!({"source_guid":b_guid,"source_sha256":sha256(b"shared"),
            "source_meta_file":"b.meta","source_meta_sha256":sha256(meta_b.as_bytes())});
        assert!(lib.verify_distinct_guid_metadata(&a, &b).is_ok());
        b["source_sha256"] = sha256(b"different").into();
        assert!(lib.verify_distinct_guid_metadata(&a, &b).is_err());
        b["source_sha256"] = sha256(b"shared").into();
        let changed = meta_b.replace("userData: ", "userData: changed");
        fs::write(root.join("b.meta"), &changed).unwrap();
        b["source_meta_sha256"] = sha256(changed.as_bytes()).into();
        assert!(lib.verify_distinct_guid_metadata(&a, &b).is_err());
        fs::write(root.join("b.meta"), &meta_b).unwrap();
        assert!(lib.verify_distinct_guid_metadata(&a, &b).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn prefab_name_alias_requires_all_other_fields_to_match() {
        let (root, _) = fixture();
        let lib = Library::new(&root).unwrap();
        let text_a = "GameObject:\n  m_Name: Smoke\n  m_Layer: 0\n";
        let text_b = "GameObject:\n  m_Name: Fire\n  m_Layer: 0\n";
        fs::write(root.join("a.prefab"), text_a).unwrap();
        fs::write(root.join("b.prefab"), text_b).unwrap();
        let a = serde_json::json!({"source_asset_path":"Assets/Smoke.prefab","source_file":"a.prefab",
            "source_sha256":sha256(text_a.as_bytes())});
        let mut b = serde_json::json!({"source_asset_path":"Assets/Fire.prefab","source_file":"b.prefab",
            "source_sha256":sha256(text_b.as_bytes())});
        assert!(lib.verify_prefab_root_name_only(&a, &b).is_ok());
        let changed = text_b.replace("m_Layer: 0", "m_Layer: 1");
        fs::write(root.join("b.prefab"), &changed).unwrap();
        b["source_sha256"] = sha256(changed.as_bytes()).into();
        assert!(lib.verify_prefab_root_name_only(&a, &b).is_err());
        fs::write(root.join("b.prefab"), text_b).unwrap();
        assert!(lib.verify_prefab_root_name_only(&a, &b).is_err());
        let _ = fs::remove_dir_all(root);
    }

    fn add_source_support_with_pack(root: &Path, pack: &str) -> String {
        let id = format!("{pack}.source-helper");
        let source_rel = "originals/source-support/helper.fbx";
        let meta_rel = "originals/source-support/helper.fbx.meta";
        let archive_rel = "originals/demo.unitypackage";
        let source = b"source-fbx";
        let meta = b"fileFormatVersion: 2";
        fs::create_dir_all(root.join("originals/source-support")).unwrap();
        fs::write(root.join(source_rel), source).unwrap();
        fs::write(root.join(meta_rel), meta).unwrap();
        fs::write(root.join(archive_rel), b"archive").unwrap();
        let catalog = serde_json::json!({
            "schema":"openrpg.asset-source-support",
            "schema_version":1,
            "private_only":true,
            "assets":[{
                "id":id,
                "pack_id":pack,
                "availability":"source_support",
                "names":{"fr":"Source sans modèle"},
                "descriptions":{"fr":"Nœud Unity conservé sans géométrie visible"},
                "taxonomy":{"family":"source-support","type":"helper","subtype":"empty-fbx-node"},
                "tags":["source-support","not-placeable"],
                "license":"CC0",
                "source_file":source_rel,
                "source_sha256":sha256(source),
                "source_meta_file":meta_rel,
                "source_meta_sha256":sha256(meta),
                "source_archive":archive_rel,
                "source_archive_sha256":sha256(b"archive"),
                "source_asset_path":"Assets/helper.fbx",
                "support_kind":"source_support_no_visible_geometry",
                "reason":"no visible mesh",
                "measurement":{"dimensions":null,"triangles":0},
                "readiness":{"source_preserved":true,"metadata_ready":true,"runtime_qualified":false}
            }]
        });
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        let relative =
            format!("metadata/asset-source-support-revisions/{hash}/source-support.v1.json");
        let catalog_path = root.join(&relative);
        fs::create_dir_all(catalog_path.parent().unwrap()).unwrap();
        fs::write(&catalog_path, raw).unwrap();
        let pointer = serde_json::json!({
            "schema_version":1,
            "path":relative,
            "revision":hash,
            "sha256":hash
        });
        fs::write(
            root.join(SOURCE_SUPPORT_REGISTRY),
            serde_json::to_vec(&pointer).unwrap(),
        )
        .unwrap();
        id
    }

    #[test]
    fn pipeline_counterpart_remains_searchable_by_previous_id() {
        let (root, _) = fixture();
        add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let source_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&source_path).unwrap()).unwrap();
        let mut old = catalog["assets"][0].clone();
        let old_id = "demo.variant-deadbeef.prefab-a-different-guid";
        let pin = "a".repeat(64);
        old["id"] = old_id.into();
        old["pack_id"] = "demo.variant-deadbeef".into();
        let prior_source = root.join(old["source_file"].as_str().unwrap());
        let new_source = root.join("normalized/demo/source/Assets/Demo/URP/A.prefab");
        fs::create_dir_all(new_source.parent().unwrap()).unwrap();
        fs::copy(prior_source, new_source).unwrap();
        old["source_file"] = "normalized/demo/source/Assets/Demo/URP/A.prefab".into();
        old["source_components"] =
            serde_json::json!([{"mesh_source":"Assets/Demo/URP/A.fbx", "mesh_source_sha256":pin}]);
        catalog["assets"] = serde_json::json!([]);
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(source_path, raw).unwrap();
        pointer["sha256"] = hash.clone().into();
        pointer["revision"] = hash.into();
        fs::write(pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        let pack_dir = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("details.v1.json")).unwrap()).unwrap();
        let profiles: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("profiles.v1.json")).unwrap()).unwrap();
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let catalog: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        details["assets"][0]["source_prefab"] = "Assets/Demo/HDRP(Default)/A.prefab".into();
        details["assets"][0]["source_fbx"] = "Assets/Demo/HDRP(Default)/A.fbx".into();
        details["assets"][0]["consolidated_sources"] = serde_json::json!([{
            "retired_id":old_id,"original_detail":old,
            "source_variation":{"kind":"converted_pipeline_counterpart","fbx_sha256":pin},
            "preserve_distinct_preview":true
        }]);
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: old_id.into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(page.assets.len(), 1);
        assert_eq!(page.assets[0].id, "demo.arbre-eclaire");
        let LibraryResponse::Details { detail } = library
            .execute(LibraryRequest::Details {
                id: old_id.into(),
                revision: page.revision,
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(detail.card.id, old_id);
        details["assets"][0]["consolidated_sources"][0]["original_detail"]["source_components"]
            [0]["mesh_source_sha256"] = "b".repeat(64).into();
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        assert!(
            Library::new(&root)
                .unwrap()
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pipeline_counterpart_requires_matching_paths_pack_and_mesh_pin() {
        let pin = "a".repeat(64);
        let owner = serde_json::json!({"source_prefab":"Assets/HIVEMIND/Demo/HDRP(Default)/Props/A.prefab",
            "source_fbx":"Assets/HIVEMIND/Demo/HDRP(Default)/Props/A.fbx"});
        let mut source = serde_json::json!({"pack_id":"demo.variant-deadbeef",
            "source_file":"normalized/demo/source/Assets/HIVEMIND/Demo/URP/Props/A.prefab",
            "source_components":[{"mesh_source":"Assets/HIVEMIND/Demo/URP/Props/A.fbx","mesh_source_sha256":pin}]});
        let variation =
            serde_json::json!({"kind":"converted_pipeline_counterpart","fbx_sha256":pin});
        assert!(converted_pipeline_counterpart(
            &owner, &source, &variation, "demo"
        ));
        source["source_components"][0]["mesh_source_sha256"] = "b".repeat(64).into();
        assert!(!converted_pipeline_counterpart(
            &owner, &source, &variation, "demo"
        ));
        source["source_components"][0]["mesh_source_sha256"] = pin.into();
        source["source_file"] =
            "normalized/demo/source/Assets/HIVEMIND/Demo/URP/Props/B.prefab".into();
        assert!(!converted_pipeline_counterpart(
            &owner, &source, &variation, "demo"
        ));
        assert!(pipeline_asset_key("Assets/Demo/URP/../A.prefab").is_none());
    }

    #[test]
    fn converted_counterpart_keeps_source_details_and_search_identity() {
        let (root, _) = fixture();
        add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let source_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&source_path).unwrap()).unwrap();
        let mut old = catalog["assets"][0].clone();
        let old_id = "demo.variant-deadbeef.arbre-eclaire";
        old["id"] = old_id.into();
        old["pack_id"] = "demo.variant-deadbeef".into();
        catalog["assets"] = serde_json::json!([]);
        let source_raw = serde_json::to_vec(&catalog).unwrap();
        let source_hash = sha256(&source_raw);
        fs::write(source_path, source_raw).unwrap();
        pointer["sha256"] = source_hash.clone().into();
        pointer["revision"] = source_hash.into();
        fs::write(pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();

        let pack_dir = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("details.v1.json")).unwrap()).unwrap();
        let profiles: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("profiles.v1.json")).unwrap()).unwrap();
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let catalog: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        details["assets"][0]["consolidated_sources"] = serde_json::json!([{
            "retired_id":old_id, "original_detail":old,
            "source_variation":{"kind":"converted_counterpart"},
            "preserve_distinct_preview":true
        }]);
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: old_id.into(),
                    pack: "demo.variant-deadbeef".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(page.assets.len(), 1);
        assert_eq!(page.assets[0].id, "demo.arbre-eclaire");
        let LibraryResponse::Details { detail } = library
            .execute(LibraryRequest::Details {
                id: old_id.into(),
                revision: page.revision.clone(),
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(detail.card.id, old_id);
        assert_eq!(detail.card.availability, "source_support");
        assert!(
            library
                .execute(LibraryRequest::Model {
                    id: old_id.into(),
                    revision: page.revision
                })
                .is_err()
        );

        details["assets"][0]["consolidated_sources"][0]["retired_id"] =
            "demo.variant-deadbeef.unrelated".into();
        details["assets"][0]["consolidated_sources"][0]["original_detail"]["id"] =
            "demo.variant-deadbeef.unrelated".into();
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        assert!(
            Library::new(&root)
                .unwrap()
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        details["assets"][0]["consolidated_sources"][0]["retired_id"] = old_id.into();
        details["assets"][0]["consolidated_sources"][0]["original_detail"]["id"] = old_id.into();
        details["assets"][0]["consolidated_sources"][0]["original_detail"]["license"] =
            "different".into();
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        assert!(
            Library::new(&root)
                .unwrap()
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        fs::remove_dir_all(&root).unwrap();
    }

    fn attach_lod_alias(root: &Path, old_id: &str, old: &Value, owner_id: &str) {
        let pack_dir = root.join("metadata/rev/demo/one");
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let mut details: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("details.v1.json")).unwrap()).unwrap();
        let profiles: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("profiles.v1.json")).unwrap()).unwrap();
        let catalog: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        let card = details["assets"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|asset| asset["id"] == owner_id)
            .unwrap();
        card["consolidated_sources"] = serde_json::json!([{
            "retired_id": old_id,
            "original_detail": old,
            "source_variation": {"kind":"converted_counterpart"}
        }]);
        write_pack_fixture(root, "demo", &details, &profiles, &catalog, &cat_path);
    }

    #[test]
    fn converted_owner_accepts_numeric_lod_source_alias_with_its_preview() {
        let (root, _) = fixture();
        add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let source_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&source_path).unwrap()).unwrap();
        let mut old = catalog["assets"][0].clone();
        let owner_id = "demo.arbre-eclaire";
        let old_id = format!("{owner_id}-lod1");
        old["id"] = old_id.clone().into();
        old["pack_id"] = "demo".into();
        let png = include_bytes!("../icons/Square30x30Logo.png");
        fs::create_dir_all(root.join("originals")).unwrap();
        fs::write(root.join("originals/lod.png"), png).unwrap();
        old["preview"] = Value::String("originals/lod.png".into());
        old["preview_sha256"] = Value::String(sha256(png));
        catalog["assets"] = serde_json::json!([]);
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(&source_path, raw).unwrap();
        pointer["sha256"] = Value::String(hash.clone());
        pointer["revision"] = Value::String(hash);
        fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        attach_lod_alias(&root, &old_id, &old, owner_id);
        let mut library = Library::new(&root).unwrap();
        let page = search_page(
            &mut library,
            LibraryQuery {
                text: old_id.clone(),
                ..LibraryQuery::default()
            },
        );
        assert_eq!(page.matched_assets, 1);
        assert_eq!(page.assets[0].id, owner_id);
        let LibraryResponse::Thumbnail { bytes } = library
            .execute(LibraryRequest::Thumbnail {
                id: old_id.clone(),
                revision: page.revision.clone(),
            })
            .unwrap()
        else {
            panic!("ancienne vignette LOD attendue");
        };
        assert_eq!(bytes, png);
        let LibraryResponse::Details { detail } = library
            .execute(LibraryRequest::Details {
                id: old_id,
                revision: page.revision,
            })
            .unwrap()
        else {
            panic!("détails de l’alias LOD attendus");
        };
        assert_eq!(detail.card.availability, "source_support");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn converted_owner_accepts_numeric_lod_historical_card() {
        let (root, _) = fixture();
        let owner_id = "demo.arbre-eclaire";
        let old_id = format!("{owner_id}-lod2");
        let pack_dir = root.join("metadata/rev/demo/one");
        let details: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("details.v1.json")).unwrap()).unwrap();
        let mut old = details["assets"][0].clone();
        old["id"] = old_id.clone().into();
        old["consolidated_sources"] = serde_json::json!([]);
        attach_lod_alias(&root, &old_id, &old, owner_id);
        let mut library = Library::new(&root).unwrap();
        let page = search_page(
            &mut library,
            LibraryQuery {
                text: old_id,
                ..LibraryQuery::default()
            },
        );
        assert_eq!(page.matched_assets, 1);
        assert_eq!(page.assets[0].id, owner_id);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn converted_owner_rejects_unbound_or_foreign_lod_alias() {
        for retired in [
            "demo.arbre-eclaire-lodX",
            "demo.other-arbre-lod1",
            "demo.arbre-eclaire-extra",
        ] {
            let (root, _) = fixture();
            let pack_dir = root.join("metadata/rev/demo/one");
            let details: Value =
                serde_json::from_slice(&fs::read(pack_dir.join("details.v1.json")).unwrap())
                    .unwrap();
            let mut old = details["assets"][0].clone();
            old["id"] = Value::String(retired.into());
            attach_lod_alias(&root, retired, &old, "demo.arbre-eclaire");
            assert!(
                Library::new(&root)
                    .unwrap()
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err(),
                "alias LOD non lié accepté: {retired}"
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn consolidated_source_is_searchable_and_old_identity_keeps_its_details() {
        let (root, _) = fixture();
        let kept = add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let catalog_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let card = &mut catalog["assets"][0];
        let mut old = card.clone();
        old["id"] = Value::String("demo.source-old".into());
        old["names"]["fr"] = Value::String("Ancienne source".into());
        old["taxonomy"] = serde_json::json!({"family":"legacy-family","type":"legacy-type","subtype":"legacy-subtype"});
        card["consolidated_sources"] =
            serde_json::json!([{ "retired_id":"demo.source-old", "original_detail":old }]);
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(&catalog_path, raw).unwrap();
        pointer["revision"] = Value::String(hash.clone());
        pointer["sha256"] = Value::String(hash);
        fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: "demo.source-old".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("search must return a page")
        };
        assert_eq!(page.matched_assets, 1);
        assert_eq!(page.assets[0].id, kept);
        assert!(page.facets.families.contains(&"legacy-family".to_owned()));
        assert!(page.facets.types.contains(&"legacy-type".to_owned()));
        assert!(page.facets.subtypes.contains(&"legacy-subtype".to_owned()));
        let LibraryResponse::Page { page: filtered } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    family: "legacy-family".into(),
                    asset_type: "legacy-type".into(),
                    subtype: "legacy-subtype".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("legacy filters must return a page")
        };
        assert_eq!(filtered.assets.len(), 1);
        assert_eq!(filtered.assets[0].id, kept);
        let LibraryResponse::Page { page: mixed } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    family: "legacy-family".into(),
                    asset_type: "helper".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("mixed filters must return a page")
        };
        assert_eq!(mixed.matched_assets, 0);
        let LibraryResponse::Details { detail } = library
            .execute(LibraryRequest::Details {
                id: "demo.source-old".into(),
                revision: page.revision,
            })
            .unwrap()
        else {
            panic!("old source must retain its details")
        };
        assert_eq!(detail.card.id, "demo.source-old");
        assert_eq!(detail.card.name, "Ancienne source");
        assert!(detail.model_path.is_none());
        let error = library
            .execute(LibraryRequest::ModelReference {
                asset_id: vault_asset_id("demo.source-old"),
                sha256: forge_core::bytes_sha256(b"source-fbx"),
            })
            .unwrap_err();
        assert_eq!(error, "source conservée non plaçable");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn consolidated_source_accepts_explicit_lod_variation_and_keeps_both_sources() {
        let (root, _) = fixture();
        let kept = add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let catalog_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let card = &mut catalog["assets"][0];
        let mut old = card.clone();
        old["id"] = Value::String("demo.source-lod-old".into());
        let old_bytes = b"old source with distinct LOD";
        fs::write(root.join("originals/old-lod.prefab"), old_bytes).unwrap();
        old["source_file"] = Value::String("originals/old-lod.prefab".into());
        old["source_sha256"] = Value::String(sha256(old_bytes));
        card["consolidated_sources"] = serde_json::json!([{
            "retired_id":"demo.source-lod-old", "original_detail":old,
            "source_variation":{"kind":"lod_thresholds_only"}
        }]);
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(&catalog_path, raw).unwrap();
        pointer["revision"] = Value::String(hash.clone());
        pointer["sha256"] = Value::String(hash);
        fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: "demo.source-lod-old".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("search expected")
        };
        assert!(page.assets.iter().any(|card| card.id == kept));
        let LibraryResponse::Details { detail } = library
            .execute(LibraryRequest::Details {
                id: "demo.source-lod-old".into(),
                revision: page.revision,
            })
            .unwrap()
        else {
            panic!("old source details expected")
        };
        assert_eq!(detail.details["source_sha256"], sha256(old_bytes));
        for kind in ["lod_collider_only", "pipeline_light_only"] {
            catalog["assets"][0]["consolidated_sources"][0]["source_variation"] =
                serde_json::json!({"kind":kind});
            let raw = serde_json::to_vec(&catalog).unwrap();
            let hash = sha256(&raw);
            fs::write(&catalog_path, raw).unwrap();
            pointer["revision"] = Value::String(hash.clone());
            pointer["sha256"] = Value::String(hash);
            fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
            let mut library = Library::new(&root).unwrap();
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: "demo.source-lod-old".into(),
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == kept));
            let LibraryResponse::Details { detail } = library
                .execute(LibraryRequest::Details {
                    id: "demo.source-lod-old".into(),
                    revision: page.revision,
                })
                .unwrap()
            else {
                panic!("old source variation details expected")
            };
            assert_eq!(detail.details["source_sha256"], sha256(old_bytes));
        }
        catalog["assets"][0]["consolidated_sources"][0]["source_variation"] =
            serde_json::json!({"kind":"unknown"});
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(&catalog_path, raw).unwrap();
        pointer["revision"] = Value::String(hash.clone());
        pointer["sha256"] = Value::String(hash);
        fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        let mut invalid = Library::new(&root).unwrap();
        assert!(
            invalid
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default(),
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn consolidated_source_preserves_distinct_legacy_thumbnail() {
        let (root, _) = fixture();
        let kept = add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let catalog_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let old_png = include_bytes!("../icons/Square30x30Logo.png");
        let new_png = include_bytes!("../icons/32x32.png");
        fs::write(root.join("originals/old.png"), old_png).unwrap();
        fs::write(root.join("originals/new.png"), new_png).unwrap();
        let card = &mut catalog["assets"][0];
        card["preview"] = Value::String("originals/new.png".into());
        card["preview_sha256"] = Value::String(sha256(new_png));
        let mut old = card.clone();
        old["id"] = Value::String("demo.source-old".into());
        old["preview"] = Value::String("originals/old.png".into());
        old["preview_sha256"] = Value::String(sha256(old_png));
        card["consolidated_sources"] = serde_json::json!([{
            "retired_id":"demo.source-old", "original_detail":old, "preserve_distinct_preview":true
        }]);
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(&catalog_path, raw).unwrap();
        pointer["revision"] = Value::String(hash.clone());
        pointer["sha256"] = Value::String(hash);
        fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: "demo.source-old".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("search expected")
        };
        assert_eq!(page.assets[0].id, kept);
        for (id, expected) in [
            ("demo.source-old", old_png.as_slice()),
            (kept.as_str(), new_png.as_slice()),
        ] {
            let LibraryResponse::Thumbnail { bytes } = library
                .execute(LibraryRequest::Thumbnail {
                    id: id.into(),
                    revision: page.revision.clone(),
                })
                .unwrap()
            else {
                panic!("thumbnail expected")
            };
            assert_eq!(bytes, expected);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn consolidated_source_rejects_duplicate_legacy_identity() {
        let (root, _) = fixture();
        add_source_support(&root);
        let pointer_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut pointer: Value = serde_json::from_slice(&fs::read(&pointer_path).unwrap()).unwrap();
        let catalog_path = root.join(pointer["path"].as_str().unwrap());
        let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
        let card = &mut catalog["assets"][0];
        let mut old = card.clone();
        old["id"] = Value::String("demo.source-old".into());
        let alias = serde_json::json!({"retired_id":"demo.source-old", "original_detail":old});
        card["consolidated_sources"] = serde_json::json!([alias.clone(), alias]);
        let raw = serde_json::to_vec(&catalog).unwrap();
        let hash = sha256(&raw);
        fs::write(&catalog_path, raw).unwrap();
        pointer["revision"] = Value::String(hash.clone());
        pointer["sha256"] = Value::String(hash);
        fs::write(&pointer_path, serde_json::to_vec(&pointer).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        let error = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap_err();
        assert!(error.contains("variante source dupliqué"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn source_support_is_searchable_and_cannot_masquerade_as_a_model() {
        let (root, _) = fixture();
        let id = add_source_support(&root);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    availability: "source_support".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("la recherche doit retourner une page")
        };
        assert_eq!(page.total_assets, 2);
        assert_eq!(page.matched_assets, 1);
        assert_eq!(page.assets[0].id, id);
        assert_eq!(page.assets[0].availability, "source_support");
        match library
            .execute(LibraryRequest::Details {
                id,
                revision: page.revision,
            })
            .unwrap()
        {
            LibraryResponse::Details { detail } => {
                assert!(detail.model_path.is_none());
                assert!(detail.source_path.is_some());
                assert_eq!(detail.profile["readiness"], "source-support");
            }
            _ => panic!("la source conservée doit retourner ses détails"),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn source_support_details_refuse_a_changed_source_after_fast_search() {
        let (root, _) = fixture();
        let id = add_source_support(&root);
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    availability: "source_support".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("la recherche doit retourner une page")
        };
        assert_eq!(page.matched_assets, 1);
        fs::write(
            root.join("originals/source-support/helper.fbx"),
            b"changed-fbx",
        )
        .unwrap();
        assert!(
            library
                .execute(LibraryRequest::Details {
                    id,
                    revision: page.revision,
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn source_only_pack_is_searchable_without_a_converted_model() {
        let (root, _) = fixture();
        let id = add_source_support_with_pack(&root, "source-only");
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    pack: "source-only".into(),
                    availability: "source_support".into(),
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        else {
            panic!("la recherche doit retourner une page")
        };
        assert_eq!(page.matched_assets, 1);
        assert_eq!(page.assets[0].id, id);
        assert_eq!(page.assets[0].availability, "source_support");
        match library
            .execute(LibraryRequest::Details {
                id,
                revision: page.revision,
            })
            .unwrap()
        {
            LibraryResponse::Details { detail } => assert!(detail.model_path.is_none()),
            _ => panic!("la source conservée doit retourner ses détails"),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn source_support_pointer_change_refreshes_an_open_library() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        let LibraryResponse::Page { page: before } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("la recherche doit retourner une page")
        };
        assert_eq!(before.total_assets, 1);
        let id = add_source_support(&root);
        let LibraryResponse::Page { page: after } = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap()
        else {
            panic!("la recherche doit retourner une page")
        };
        assert_eq!(after.total_assets, 2);
        assert_ne!(after.revision, before.revision);
        assert!(
            library
                .execute(LibraryRequest::Details {
                    id: id.clone(),
                    revision: before.revision,
                })
                .is_err()
        );
        assert!(matches!(
            library
                .execute(LibraryRequest::Details {
                    id,
                    revision: after.revision,
                })
                .unwrap(),
            LibraryResponse::Details { .. }
        ));
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn search_is_accent_insensitive_and_filters_metadata() {
        let (root, _) = fixture();
        let mut l = Library::new(&root).unwrap();
        let r = l
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    text: "arbre chene".into(),
                    status: "metadata_ready".into(),
                    limit: 1,
                    ..LibraryQuery::default()
                },
            })
            .unwrap();
        match r {
            LibraryResponse::Page { page } => assert_eq!(page.assets[0].id, "demo.arbre-eclaire"),
            _ => panic!(),
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unconfigured_semantic_search_reports_lexical_coverage() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.semantic = None;
        let lexical = search_page(
            &mut library,
            LibraryQuery {
                text: "arbre chene".into(),
                ..LibraryQuery::default()
            },
        );
        assert_eq!(
            lexical.search_coverage,
            Some(crate::asset_library_protocol::SearchCoverage::LexicalOnly)
        );
        assert_eq!(lexical.matched_assets, 1);
        let missing = search_page(
            &mut library,
            LibraryQuery {
                text: "zzq-no-such-asset".into(),
                ..LibraryQuery::default()
            },
        );
        assert_eq!(missing.search_coverage, lexical.search_coverage);
        assert_eq!(missing.matched_assets, 0);
        let browse = search_page(&mut library, LibraryQuery::default());
        assert_eq!(browse.search_coverage, None);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dimensions_distinguish_unknown_from_a_real_zero_measurement() {
        let missing = library_card(
            "demo",
            "missing",
            &serde_json::json!({"measurement":{"dimensions":null}}),
            false,
            "source_support",
        );
        let measured = library_card(
            "demo",
            "flat",
            &serde_json::json!({"measurement":{"dimensions":[0.0,2.0,3.0]}}),
            false,
            "converted_model",
        );
        let invalid = library_card(
            "demo",
            "bad",
            &serde_json::json!({"measurement":{"dimensions":["inconnu",2.0,3.0]}}),
            false,
            "converted_model",
        );
        assert!(!missing.size.known);
        assert!(!invalid.size.known);
        assert!(measured.size.known);
        assert_eq!(
            measured.size.metres.map(f64::to_bits),
            [0.0, 2.0, 3.0].map(f64::to_bits)
        );
        let mut old = serde_json::to_value(&measured).unwrap();
        assert_eq!(old["dimensions_known"], true);
        assert_eq!(old["dimensions"], serde_json::json!([0.0, 2.0, 3.0]));
        old.as_object_mut().unwrap().remove("dimensions_known");
        assert!(
            !serde_json::from_value::<LibraryCard>(old)
                .unwrap()
                .size
                .known
        );
    }

    #[test]
    fn catalogue_counts_reconcile_cards_without_claiming_playability_or_rights() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.semantic = None;
        let page = search_page(&mut library, LibraryQuery::default());
        let stats = page.catalogue_statistics.unwrap();
        assert_eq!(
            stats.converted_cards + stats.source_cards + stats.other_cards,
            page.total_assets
        );
        assert!(stats.observed_at_unix_seconds.is_some_and(|time| time > 0));
        let wire = serde_json::to_value(stats).unwrap();
        assert!(wire.get("playable_placements").is_none());
        assert!(wire.get("shareable_objects").is_none());
        assert!(wire.get("work_items").is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ranking_prefers_subjects_to_description_mentions_and_preserves_filters() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.semantic = None;
        let _ = search_page(&mut library, LibraryQuery::default());
        let mut snapshot = library.snapshot.take().unwrap();
        let model = |id: &str, name: &str, description: &str| {
            let mut item = snapshot.assets[0].clone();
            id.clone_into(&mut item.card.id);
            name.clone_into(&mut item.card.name);
            description.clone_into(&mut item.card.description);
            let details = Arc::make_mut(&mut item.details);
            details["names"] = serde_json::json!({"fr": name});
            details["descriptions"] = serde_json::json!({"fr":description});
            item
        };
        snapshot.assets = vec![
            model("a", "Chandelier", "Fût central"),
            model("b", "Fût rouge", "Fût en métal"),
            model("c", "Fût 01", "Récipient gris"),
            model("d", "Coffre de trésor", "Contenant fermé"),
            model("e", "Coffre A", "Une boîte"),
        ];
        let ids = |text: &str, sort: &str, pack: &str| {
            library
                .ranked_assets(
                    &snapshot,
                    &LibraryQuery {
                        text: text.into(),
                        sort: sort.into(),
                        pack: pack.into(),
                        ..LibraryQuery::default()
                    },
                )
                .0
                .into_iter()
                .map(|asset| asset.card.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("fut", "", ""), ["b", "c", "a"]);
        assert_eq!(ids("fût", "name", ""), ["a", "c", "b"]);
        assert_eq!(ids("fût", "", "absent"), Vec::<String>::new());
        assert_eq!(ids("coffre au tresor", "", ""), ["d"]);
        assert_eq!(ids("coffre A", "", "")[0], "e");
        assert!(ids("coffre au volcan", "", "").is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn declared_uses_are_searchable_without_claiming_passage_qualification() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.semantic = None;
        let _ = search_page(&mut library, LibraryQuery::default());
        let mut asset = library.snapshot.as_ref().unwrap().assets[0].clone();
        asset.profile["use_cases"] = serde_json::json!(["composition sous une arche"]);
        assert!(
            relevance::Keywords::new("composition arche")
                .rank(&asset)
                .is_some()
        );
        assert!(
            relevance::Keywords::new("franchissable")
                .rank(&asset)
                .is_none()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn search_with_no_eligible_cards_does_not_claim_semantic_coverage() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.semantic = None;
        let _ = search_page(&mut library, LibraryQuery::default());
        library.semantic = Some(semantic::SemanticSearch::test_stub());
        let snapshot = library.snapshot.as_ref().unwrap();
        let (found, coverage) = library.ranked_assets(
            snapshot,
            &LibraryQuery {
                text: "arche".into(),
                family: "unknown-family".into(),
                ..LibraryQuery::default()
            },
        );
        assert!(found.is_empty());
        assert_eq!(coverage, None);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn stale_and_invalid_thumbnail_are_refused() {
        let (root, rev) = fixture();
        let mut l = Library::new(&root).unwrap();
        assert!(
            l.execute(LibraryRequest::Thumbnail {
                id: "demo.arbre-eclaire".into(),
                revision: "stale".into()
            })
            .is_err()
        );
        fs::write(root.join("normalized/demo/previews/a.png"), b"not png").unwrap();
        assert!(
            l.execute(LibraryRequest::Thumbnail {
                id: "demo.arbre-eclaire".into(),
                revision: rev
            })
            .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn details_returns_exact_metadata() {
        let (root, rev) = fixture();
        let mut l = Library::new(&root).unwrap();
        match l
            .execute(LibraryRequest::Details {
                id: "demo.arbre-eclaire".into(),
                revision: rev,
            })
            .unwrap()
        {
            LibraryResponse::Details { detail } => {
                assert_eq!(detail.license, "CC0");
                assert_eq!(detail.profile["external_id"], "demo.arbre-eclaire");
            }
            _ => panic!(),
        }
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn registry_path_escape_is_refused() {
        let (root, _) = fixture();
        let raw = fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap();
        let mut value: Value = serde_json::from_slice(&raw).unwrap();
        value["packs"]["demo"]["path"] = Value::String("../outside".into());
        fs::write(
            root.join("metadata/asset-import-registry.v1.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        let mut l = Library::new(&root).unwrap();
        assert!(
            l.execute(LibraryRequest::Search {
                query: LibraryQuery::default()
            })
            .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn incorrect_metadata_hash_is_refused() {
        let (root, _) = fixture();
        fs::write(root.join("metadata/rev/demo/one/details.v1.json"), b"{}").unwrap();
        let mut l = Library::new(&root).unwrap();
        assert!(
            l.execute(LibraryRequest::Search {
                query: LibraryQuery::default()
            })
            .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn thumbnail_symlink_escape_is_refused_when_supported() {
        let (root, revision) = fixture();
        let mut l = Library::new(&root).unwrap();
        let _ = l
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap();
        let preview = root.join("normalized/demo/previews/a.png");
        let outside = std::env::temp_dir().join("forge-library-outside.png");
        fs::write(&outside, b"\x89PNG\r\n\x1a\noutside").unwrap();
        fs::remove_file(&preview).unwrap();
        #[cfg(windows)]
        let symlink_result = std::os::windows::fs::symlink_file(&outside, &preview);
        #[cfg(unix)]
        let symlink_result = std::os::unix::fs::symlink(&outside, &preview);
        if symlink_result.is_ok() {
            assert!(
                l.execute(LibraryRequest::Thumbnail {
                    id: "demo.arbre-eclaire".into(),
                    revision
                })
                .is_err()
            );
        }
        let _ = fs::remove_file(outside);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn pagination_is_bounded_and_stable() {
        let (root, _) = fixture();
        let mut l = Library::new(&root).unwrap();
        let _ = l
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap();
        let mut snapshot = l.snapshot.clone().unwrap();
        let mut another = snapshot.assets[0].clone();
        another.card.id = "demo.zeta".into();
        another.card.name = "Zèbre".into();
        snapshot.by_id.insert(another.card.id.clone(), 1);
        snapshot.assets.push(another);
        l.snapshot = Some(snapshot);
        match l
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    limit: 1,
                    offset: 1,
                    ..LibraryQuery::default()
                },
            })
            .unwrap()
        {
            LibraryResponse::Page { page } => {
                assert_eq!(page.matched_assets, 2);
                assert_eq!(page.assets[0].id, "demo.zeta");
            }
            _ => panic!(),
        }
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    #[ignore = "Requires a private Vault and an explicit selected-model catalog"]
    fn live_selected_converted_models() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").expect("explicit Vault");
        let catalog = std::env::var("OPENRPG_ASSET_VERIFY_CATALOG").expect("explicit catalog");
        let document: serde_json::Value =
            serde_json::from_slice(&fs::read(catalog).unwrap()).unwrap();
        let assets = document["assets"].as_array().unwrap();
        assert!(!assets.is_empty());
        let mut library = Library::new(Path::new(&root)).unwrap();
        for item in assets {
            let id = item["id"].as_str().unwrap();
            let expected = item["sha256"].as_str().unwrap();
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.into(),
                        availability: "converted_model".into(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("model search did not return a page")
            };
            let card = page
                .assets
                .iter()
                .find(|card| card.id == id)
                .expect("model not indexed");
            assert_eq!(card.availability, "converted_model");
            assert!(!card.runtime_qualified);
            let LibraryResponse::Details { detail } = library
                .execute(LibraryRequest::Details {
                    id: id.into(),
                    revision: page.revision.clone(),
                })
                .unwrap()
            else {
                panic!("model details missing")
            };
            assert!(detail.model_path.is_some() && !detail.license.is_empty());
            let LibraryResponse::Thumbnail { bytes } = library
                .execute(LibraryRequest::Thumbnail {
                    id: id.into(),
                    revision: page.revision.clone(),
                })
                .unwrap()
            else {
                panic!("thumbnail missing")
            };
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            let LibraryResponse::Model { model } = library
                .execute(LibraryRequest::Model {
                    id: id.into(),
                    revision: page.revision,
                })
                .unwrap()
            else {
                panic!("model bytes missing")
            };
            assert_eq!(model.sha256.to_string(), expected);
            assert_eq!(forge_core::bytes_sha256(&model.bytes).to_string(), expected);
            assert!(model.bytes.starts_with(b"glTF"));
        }
        eprintln!(
            "Verified {} indexed model bytes, details and thumbnails; runtime unqualified",
            assets.len()
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and selected source IDs JSON"]
    fn live_selected_source_support() {
        let root = std::env::var("OPENRPG_ASSET_VAULT")
            .expect("OPENRPG_ASSET_VAULT must name the authorized private Vault");
        let selection = std::env::var("OPENRPG_ASSET_VERIFY_IDS_JSON")
            .expect("OPENRPG_ASSET_VERIFY_IDS_JSON must name the selected IDs JSON");
        let ids: Vec<String> = serde_json::from_slice(
            &fs::read(selection).expect("selected IDs JSON must be readable"),
        )
        .expect("selection must be a JSON array of source IDs");
        assert!(!ids.is_empty());
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
        let mut library = Library::new(Path::new(&root)).unwrap();
        let mut images = 0;
        for id in &ids {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        availability: "source_support".into(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("selected source search must return a page");
            };
            let card = page.assets.iter().find(|card| card.id == *id).unwrap();
            let LibraryResponse::Details { detail } = library
                .execute(LibraryRequest::Details {
                    id: id.clone(),
                    revision: page.revision.clone(),
                })
                .unwrap()
            else {
                panic!("selected source must return verified details");
            };
            assert_eq!(detail.card.id, *id);
            assert_eq!(detail.card.availability, "source_support");
            assert!(!detail.card.runtime_qualified);
            assert!(detail.model_path.is_none());
            assert!(detail.source_path.is_some());
            assert!(!detail.license.is_empty());
            let LibraryResponse::Page { page: filtered } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        pack: card.pack.clone(),
                        family: card.family.clone(),
                        asset_type: card.asset_type.clone(),
                        subtype: card.subtype.clone(),
                        availability: "source_support".into(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("source filters must return a page");
            };
            assert!(filtered.assets.iter().any(|card| card.id == *id));
            if card.has_thumbnail {
                let LibraryResponse::Thumbnail { bytes } = library
                    .execute(LibraryRequest::Thumbnail {
                        id: id.clone(),
                        revision: page.revision.clone(),
                    })
                    .unwrap()
                else {
                    panic!("selected preview must return image bytes");
                };
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
                images += 1;
            }
            assert!(
                library
                    .execute(LibraryRequest::Model {
                        id: id.clone(),
                        revision: page.revision,
                    })
                    .is_err(),
                "a preserved source must not become a placement model"
            );
        }
        eprintln!(
            "Selected private sources checked: {} details and filters, {} previews, no placement models",
            ids.len(),
            images
        );
    }

    #[test]
    #[ignore = "Requires an explicitly published private model-source counterpart stage"]
    fn live_model_source_counterparts_keep_search_details_and_previews() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_MODEL_SOURCE_STAGE").unwrap();
        let mapping = std::env::var("OPENRPG_MODEL_SOURCE_MAPPING").unwrap();
        let ids = std::env::var("OPENRPG_MODEL_SOURCE_IDS").unwrap();
        let stage = Path::new(&stage);
        let manifest: Value =
            serde_json::from_slice(&fs::read(stage.join("stage.json")).unwrap()).unwrap();
        let mapping: Value = serde_json::from_slice(&fs::read(mapping).unwrap()).unwrap();
        let ids: Vec<String> = serde_json::from_slice(&fs::read(ids).unwrap()).unwrap();
        assert_eq!(manifest["source_count"].as_u64(), Some(ids.len() as u64));
        let rows: HashMap<_, _> = mapping["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["source_id"].as_str().unwrap(), row))
            .collect();
        let mut library = Library::new(Path::new(&root)).unwrap();
        let mut thumbnails = 0;
        for id in &ids {
            let owner = rows[id.as_str()]["model_ids"][0].as_str().unwrap();
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == owner), "{id}");
            assert!(!page.assets.iter().any(|card| card.id == *id), "{id}");
            let LibraryResponse::Details { detail } = library
                .execute(LibraryRequest::Details {
                    id: id.clone(),
                    revision: page.revision.clone(),
                })
                .unwrap()
            else {
                panic!("legacy source details expected")
            };
            assert_eq!(detail.card.id, *id);
            assert_eq!(detail.card.availability, "source_support");
            assert!(detail.source_path.is_some());
            assert!(detail.model_path.is_none());
            if detail.card.has_thumbnail {
                let LibraryResponse::Thumbnail { bytes } = library
                    .execute(LibraryRequest::Thumbnail {
                        id: id.clone(),
                        revision: page.revision.clone(),
                    })
                    .unwrap()
                else {
                    panic!("source thumbnail expected")
                };
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
                thumbnails += 1;
            }
            assert!(
                library
                    .execute(LibraryRequest::Model {
                        id: id.clone(),
                        revision: page.revision.clone(),
                    })
                    .is_err()
            );
            let LibraryResponse::Details {
                detail: owner_detail,
            } = library
                .execute(LibraryRequest::Details {
                    id: owner.to_owned(),
                    revision: page.revision,
                })
                .unwrap()
            else {
                panic!("converted owner details expected")
            };
            assert!(owner_detail.model_path.is_some());
            assert!(
                owner_detail.details["consolidated_sources"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|alias| alias["retired_id"] == id.as_str())
            );
        }
        eprintln!(
            "Verified {} converted-source aliases and {} source previews",
            ids.len(),
            thumbnails
        );
    }

    #[test]
    #[ignore = "Requires a private Vault and staged shared preview metadata"]
    #[expect(
        clippy::too_many_lines,
        reason = "Uses one staging sequence for source, preview and model aliases."
    )]
    fn staged_shared_preview_deltas_keep_source_and_model_aliases() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_SHARED_PREVIEW_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        let source_raw = fs::read(stage.join("catalog.json")).unwrap();
        assert_eq!(sha256(&source_raw), plan["new_catalog_sha256"]);
        let source: Value = serde_json::from_slice(&source_raw).unwrap();
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry_raw = library.read_registry().unwrap();
        let support = library.read_source_support_registry().unwrap().unwrap();
        assert_eq!(sha256(&registry_raw), plan["model_registry_sha256"]);
        assert_eq!(sha256(&support), plan["source_registry_sha256"]);
        let mut registry: Value = serde_json::from_slice(&registry_raw).unwrap();
        let packs = plan["packs"].as_object().unwrap();
        assert_eq!(packs.len(), 1);
        let (pack, pin) = packs.iter().next().unwrap();
        let details_raw = fs::read(stage.join(pin["file"].as_str().unwrap())).unwrap();
        assert_eq!(sha256(&details_raw), pin["sha256"]);
        registry["packs"][pack]["files"]["details.v1.json"] = pin["sha256"].clone();
        let details: Value = serde_json::from_slice(&details_raw).unwrap();
        let old_paths: std::collections::HashSet<_> = plan["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["old"].as_str().unwrap().to_owned())
            .collect();
        let mut samples: Vec<(String, String)> = Vec::new();
        for card in source["assets"].as_array().unwrap() {
            let owner = card["id"].as_str().unwrap();
            if card
                .get("preview_reconstruction_history")
                .and_then(Value::as_array)
                .is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r["original_path"]
                            .as_str()
                            .is_some_and(|p| old_paths.contains(p))
                    })
                })
            {
                samples.push((owner.to_owned(), owner.to_owned()));
            }
            for alias in card
                .get("consolidated_sources")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if alias["original_preview_reconstruction"]["original_path"]
                    .as_str()
                    .is_some_and(|p| old_paths.contains(p))
                {
                    samples.push((
                        alias["retired_id"].as_str().unwrap().to_owned(),
                        owner.to_owned(),
                    ));
                }
            }
            if samples.len() >= 8 {
                break;
            }
        }
        let source_samples = samples.len();
        for card in details["assets"].as_array().unwrap() {
            let owner = card["id"].as_str().unwrap();
            for alias in card
                .get("consolidated_sources")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if alias["original_preview_reconstruction"]["original_path"]
                    .as_str()
                    .is_some_and(|p| old_paths.contains(p))
                {
                    samples.push((
                        alias["retired_id"].as_str().unwrap().to_owned(),
                        owner.to_owned(),
                    ));
                }
            }
            if samples.len() >= source_samples + 8 {
                break;
            }
        }
        assert!(source_samples > 0 && samples.len() > source_samples);
        let revision = "staged-shared-preview-deltas".to_owned();
        let raw = serde_json::to_vec(&registry).unwrap();
        let mut snapshot = library
            .build_snapshot(&raw, Some(&source_raw), Some(&support), revision.clone())
            .unwrap();
        // Keep the real registry pin so execute() does not replace this test-only staged snapshot.
        snapshot.registry_raw = registry_raw;
        library.snapshot = Some(snapshot);
        for (id, owner) in &samples {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("search expected")
            };
            assert!(page.assets.iter().any(|asset| &asset.id == owner), "{id}");
            let LibraryResponse::Details { detail } = library
                .execute(LibraryRequest::Details {
                    id: id.clone(),
                    revision: revision.clone(),
                })
                .unwrap()
            else {
                panic!("source detail expected")
            };
            assert_eq!(&detail.card.id, id);
            let LibraryResponse::Thumbnail { bytes } = library
                .execute(LibraryRequest::Thumbnail {
                    id: id.clone(),
                    revision: revision.clone(),
                })
                .unwrap()
            else {
                panic!("thumbnail expected")
            };
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
        eprintln!(
            "Verified {} staged source and {} model-alias thumbnails",
            source_samples,
            samples.len() - source_samples
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and staged source aliases"]
    #[expect(
        clippy::too_many_lines,
        reason = "Verifies search and details against the same staged alias fixture."
    )]
    fn staged_source_aliases_preserve_search_and_details() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_SOURCE_ALIAS_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        let raw = fs::read(stage.join("source-support.v1.json")).unwrap();
        assert_eq!(plan["new_catalog_sha256"], sha256(&raw));
        let catalog: Value = serde_json::from_slice(&raw).unwrap();
        let rows: HashMap<_, _> = catalog["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["id"].as_str().unwrap(), row))
            .collect();
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry = library.read_registry().unwrap();
        let support = library.read_source_support_registry().unwrap().unwrap();
        assert_eq!(plan["source_registry_sha256"], sha256(&support));
        assert_eq!(plan["asset_registry_sha256"], sha256(&registry));
        let revision = "staged-source-alias-test".to_owned();
        library.snapshot = Some(
            library
                .build_snapshot(&registry, Some(&raw), Some(&support), revision.clone())
                .unwrap(),
        );
        let pairs = plan["pairs"].as_array().unwrap();
        assert!(!pairs.is_empty());
        for pair in pairs {
            let old = pair["hdrp_id"].as_str().unwrap();
            let kept = pair["urp_id"].as_str().unwrap();
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: old.to_owned(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("source search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == kept), "{old}");
            assert!(!page.assets.iter().any(|card| card.id == old), "{old}");
            let owner = rows[kept];
            let original = owner["consolidated_sources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|alias| alias["retired_id"] == old)
                .unwrap()["original_detail"]
                .clone();
            if plan["preserve_taxonomy"] == true {
                let LibraryResponse::Page { page: filtered } = library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery {
                            text: old.to_owned(),
                            pack: original["pack_id"].as_str().unwrap().to_owned(),
                            family: taxonomy(&original, "family"),
                            asset_type: taxonomy(&original, "type"),
                            subtype: taxonomy(&original, "subtype"),
                            limit: MAX_LIMIT,
                            ..LibraryQuery::default()
                        },
                    })
                    .unwrap()
                else {
                    panic!("legacy classification search expected")
                };
                assert!(
                    filtered.assets.iter().any(|card| card.id == kept),
                    "legacy classification: {old}"
                );
            }
            for (id, expected) in [(old, &original), (kept, owner)] {
                let LibraryResponse::Details { detail } = library
                    .execute(LibraryRequest::Details {
                        id: id.to_owned(),
                        revision: revision.clone(),
                    })
                    .unwrap()
                else {
                    panic!("source details expected")
                };
                assert_eq!(detail.card.id, id);
                assert!(detail.source_path.is_some());
                assert_eq!(&detail.details, expected, "all source metadata: {id}");
                assert_eq!(
                    detail.details.get("descriptions"),
                    expected.get("descriptions"),
                    "{id}"
                );
                assert_eq!(detail.details.get("reason"), expected.get("reason"), "{id}");
                if detail.card.has_thumbnail {
                    let LibraryResponse::Thumbnail { bytes } = library
                        .execute(LibraryRequest::Thumbnail {
                            id: id.to_owned(),
                            revision: revision.clone(),
                        })
                        .unwrap()
                    else {
                        panic!("thumbnail expected")
                    };
                    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
                }
            }
        }
        eprintln!(
            "Verified {} staged source aliases and both original details; Vault unchanged",
            pairs.len()
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and published staged source aliases"]
    #[expect(
        clippy::too_many_lines,
        reason = "Verifies search and thumbnails after publishing the same alias fixture."
    )]
    fn published_source_aliases_preserve_search_and_thumbnails() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_SOURCE_ALIAS_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        let raw = fs::read(stage.join("source-support.v1.json")).unwrap();
        assert_eq!(plan["new_catalog_sha256"], sha256(&raw));
        let catalog: Value = serde_json::from_slice(&raw).unwrap();
        let rows: HashMap<_, _> = catalog["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row["id"].as_str().unwrap(), row))
            .collect();
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry = library.read_registry().unwrap();
        let support = library.read_source_support_registry().unwrap().unwrap();
        assert_eq!(plan["asset_registry_sha256"], sha256(&registry));
        let pointer: Value = serde_json::from_slice(&support).unwrap();
        assert_eq!(pointer["sha256"], plan["new_catalog_sha256"]);
        let pairs = plan["pairs"].as_array().unwrap();
        assert!(!pairs.is_empty());
        for pair in pairs {
            let old = pair["hdrp_id"].as_str().unwrap();
            let kept = pair["urp_id"].as_str().unwrap();
            let owner = rows[kept];
            let original = owner["consolidated_sources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|alias| alias["retired_id"] == old)
                .unwrap()["original_detail"]
                .clone();
            if plan["preserve_taxonomy"] == true {
                let LibraryResponse::Page { page: filtered } = library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery {
                            text: old.to_owned(),
                            pack: original["pack_id"].as_str().unwrap().to_owned(),
                            family: taxonomy(&original, "family"),
                            asset_type: taxonomy(&original, "type"),
                            subtype: taxonomy(&original, "subtype"),
                            limit: MAX_LIMIT,
                            ..LibraryQuery::default()
                        },
                    })
                    .unwrap()
                else {
                    panic!("legacy classification search expected")
                };
                assert!(
                    filtered.assets.iter().any(|card| card.id == kept),
                    "legacy classification: {old}"
                );
            }
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: old.to_owned(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("source search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == kept), "{old}");
            assert!(!page.assets.iter().any(|card| card.id == old), "{old}");
            for (id, expected) in [(old, &original), (kept, owner)] {
                let LibraryResponse::Details { detail } = library
                    .execute(LibraryRequest::Details {
                        id: id.to_owned(),
                        revision: page.revision.clone(),
                    })
                    .unwrap()
                else {
                    panic!("source details expected")
                };
                assert_eq!(detail.card.id, id);
                assert!(detail.source_path.is_some());
                assert_eq!(&detail.details, expected, "all source metadata: {id}");
                assert_eq!(
                    detail.details.get("descriptions"),
                    expected.get("descriptions"),
                    "{id}"
                );
                assert_eq!(detail.details.get("reason"), expected.get("reason"), "{id}");
                if let Some(pin) = expected.get("preview_sha256").and_then(Value::as_str) {
                    let LibraryResponse::Thumbnail { bytes } = library
                        .execute(LibraryRequest::Thumbnail {
                            id: id.to_owned(),
                            revision: page.revision.clone(),
                        })
                        .unwrap()
                    else {
                        panic!("thumbnail expected")
                    };
                    assert_eq!(sha256(&bytes), pin, "{id}");
                }
            }
        }
        eprintln!(
            "Verified {} published source aliases and both pinned thumbnails",
            pairs.len()
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and materialized nested preview stage"]
    fn staged_nested_preview_redirects_preserve_aliases() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_MODEL_PREVIEW_STAGE").unwrap();
        let plan: Value =
            serde_json::from_slice(&fs::read(Path::new(&stage).join("plan.json")).unwrap())
                .unwrap();
        assert!(matches!(
            plan["schema"].as_str(),
            Some("openrpg.nested-preview-stage.v1" | "openrpg.nested-preview-batch-stage.v1")
        ));
        let library = Library::new(Path::new(&root)).unwrap();
        let registry = library.read_registry().unwrap();
        let support = library.read_source_support_registry().unwrap().unwrap();
        let published = std::env::var("OPENRPG_NESTED_PREVIEW_PUBLISHED")
            .ok()
            .as_deref()
            == Some("1");
        if !published {
            assert_eq!(plan["registry_sha256"], sha256(&registry));
        }
        assert_eq!(plan["source_registry_sha256"], sha256(&support));
        let mut staged: Value = serde_json::from_slice(&registry).unwrap();
        for (pack, pins) in plan["packs"].as_object().unwrap() {
            let revision = required(pins, "revision").unwrap();
            let entry = &mut staged["packs"][pack];
            if published {
                assert_eq!(entry["revision"], revision);
                continue;
            }
            entry["path"] =
                Value::String(format!("metadata/asset-import-revisions/{pack}/{revision}"));
            entry["revision"] = Value::String(revision.to_owned());
            entry["files"] = serde_json::json!({
                "details.v1.json": required(pins, "details.v1.json").unwrap(),
                "profiles.v1.json": required(pins, "profiles.v1.json").unwrap()
            });
        }
        let source = library.read_source_support_catalog(Some(&support)).unwrap();
        let snapshot = library
            .build_snapshot(
                &serde_json::to_vec(&staged).unwrap(),
                source.as_ref().map(|s| s.catalog_raw.as_slice()),
                Some(&support),
                "nested-preview-test".to_owned(),
            )
            .unwrap();
        let ids = plan["preview_ids"].as_array().unwrap();
        for id in ids {
            let id = id.as_str().unwrap();
            let (_, variant) = find_legacy_alias(&snapshot, vault_asset_id(id))
                .unwrap()
                .unwrap();
            assert_eq!(variant["original_detail"]["id"], id);
            let source_catalog = variant["original_detail"]["source_catalog"]
                .as_str()
                .unwrap();
            let catalog_entry = plan["catalogs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["new"] == source_catalog)
                .unwrap();
            let catalog_bytes = fs::read(Path::new(source_catalog)).unwrap();
            assert_eq!(
                sha256(&catalog_bytes),
                catalog_entry["new_sha256"].as_str().unwrap()
            );
            let catalog: Value = serde_json::from_slice(&catalog_bytes).unwrap();
            let assets = catalog["assets"].as_array().unwrap();
            let item = assets.iter().find(|asset| asset["id"] == id).unwrap();
            let shared = item["preview_vault"].as_str().unwrap();
            let path = library.lexical_from(&library.root, shared).unwrap();
            let bytes = read_limited(&path, MAX_THUMBNAIL).unwrap();
            assert!(is_png(&bytes));
            assert!(same_hash(&bytes, item["preview_sha256"].as_str().unwrap()));
        }
        eprintln!("Verified {} staged nested preview aliases", ids.len());
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and materialized preview catalogs"]
    #[expect(
        clippy::too_many_lines,
        reason = "Verifies all thumbnails after relinking previews in one staged catalog."
    )]
    fn staged_model_preview_relinks_load_all_thumbnails() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_MODEL_PREVIEW_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        let cross_root = plan["schema"] == "openrpg.cross-root-preview-stage.v1";
        assert!(cross_root || plan["schema"] == "openrpg.model-preview-relink-stage.v1");
        assert_eq!(plan["state"], "prepared_only");
        let id_field = if cross_root {
            "preview_ids"
        } else {
            "changed_ids"
        };
        let ids: BTreeSet<_> = plan[id_field]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let mut expected = HashMap::new();
        for pair in plan["candidate_paths"].as_array().unwrap() {
            for id in pair["ids"].as_array().unwrap() {
                assert!(
                    expected
                        .insert(
                            id.as_str().unwrap().to_owned(),
                            required(pair, "sha256").unwrap().to_owned()
                        )
                        .is_none()
                );
            }
        }
        assert_eq!(ids, expected.keys().cloned().collect());
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry = library.read_registry().unwrap();
        let support = library.read_source_support_registry().unwrap().unwrap();
        assert_eq!(plan["registry_sha256"], sha256(&registry));
        assert_eq!(plan["source_registry_sha256"], sha256(&support));
        let mut staged_registry: Value = serde_json::from_slice(&registry).unwrap();
        for (pack, pins) in plan["packs"].as_object().unwrap() {
            let details_raw = fs::read(stage.join(pack).join("details.v1.json")).unwrap();
            let profiles_raw = fs::read(stage.join(pack).join("profiles.v1.json")).unwrap();
            assert!(same_hash(
                &details_raw,
                required(pins, "details.v1.json").unwrap()
            ));
            assert!(same_hash(
                &profiles_raw,
                required(pins, "profiles.v1.json").unwrap()
            ));
            let revision = required(pins, "revision").unwrap();
            let entry = &mut staged_registry["packs"][pack];
            entry["path"] =
                Value::String(format!("metadata/asset-import-revisions/{pack}/{revision}"));
            entry["revision"] = Value::String(revision.to_owned());
            entry["files"] = serde_json::json!({
                "details.v1.json":required(pins,"details.v1.json").unwrap(),
                "profiles.v1.json":required(pins,"profiles.v1.json").unwrap()
            });
        }
        let source = library.read_source_support_catalog(Some(&support)).unwrap();
        let revision = "staged-model-preview-test".to_owned();
        let mut snapshot = library
            .build_snapshot(
                &serde_json::to_vec(&staged_registry).unwrap(),
                source.as_ref().map(|s| s.catalog_raw.as_slice()),
                Some(&support),
                revision.clone(),
            )
            .unwrap();
        // Keep live registry pins for execute() while testing the synthetic snapshot.
        snapshot.registry_raw = registry.clone();
        library.snapshot = Some(snapshot);
        for (id, pin) in &expected {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("model search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == *id), "{id}");
            let LibraryResponse::Thumbnail { bytes } = library
                .execute(LibraryRequest::Thumbnail {
                    id: id.clone(),
                    revision: revision.clone(),
                })
                .unwrap()
            else {
                panic!("model thumbnail expected")
            };
            assert_eq!(sha256(&bytes), *pin, "{id}");
        }
        eprintln!(
            "Verified {} staged model thumbnails and search results; registry unchanged",
            ids.len()
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and published preview transition"]
    fn published_model_preview_relinks_load_all_thumbnails() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_MODEL_PREVIEW_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry = library.read_registry().unwrap();
        let current: Value = serde_json::from_slice(&registry).unwrap();
        for (pack, pins) in plan["packs"].as_object().unwrap() {
            assert_eq!(current["packs"][pack]["revision"], pins["revision"]);
        }
        let mut expected = HashMap::new();
        for pair in plan["candidate_paths"].as_array().unwrap() {
            for id in pair["ids"].as_array().unwrap() {
                assert!(
                    expected
                        .insert(
                            id.as_str().unwrap().to_owned(),
                            required(pair, "sha256").unwrap().to_owned()
                        )
                        .is_none()
                );
            }
        }
        assert!(!expected.is_empty());
        for (id, pin) in &expected {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("model search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == *id), "{id}");
            let LibraryResponse::Thumbnail { bytes } = library
                .execute(LibraryRequest::Thumbnail {
                    id: id.clone(),
                    revision: page.revision,
                })
                .unwrap()
            else {
                panic!("model thumbnail expected")
            };
            assert_eq!(sha256(&bytes), *pin, "{id}");
        }
        eprintln!(
            "Verified {} published model thumbnails and search results",
            expected.len()
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and materialized catalog redirects"]
    #[expect(
        clippy::too_many_lines,
        reason = "Follows staged redirects through both browse cards and thumbnail resolution."
    )]
    fn staged_model_catalog_redirects_preserve_cards_and_thumbnails() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_MODEL_PREVIEW_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        assert!(matches!(
            plan["schema"].as_str(),
            Some(
                "openrpg.model-catalog-redirect-stage.v1"
                    | "openrpg.nested-archive-relink-stage.v1"
                    | "openrpg.viking-fbx-relink-stage.v1"
            )
        ));
        let ids: BTreeSet<_> = plan["changed_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert!(!ids.is_empty());
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry = library.read_registry().unwrap();
        let support = library.read_source_support_registry().unwrap().unwrap();
        assert_eq!(plan["registry_sha256"], sha256(&registry));
        assert_eq!(plan["source_registry_sha256"], sha256(&support));
        library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    limit: 1,
                    ..LibraryQuery::default()
                },
            })
            .unwrap();
        let original = library.snapshot.as_ref().unwrap();
        let mut expected = HashMap::new();
        for id in &ids {
            let asset = &original.assets[*original.by_id.get(id).unwrap()];
            let card = serde_json::to_value(&asset.card).unwrap();
            let pin = asset
                .catalog_asset
                .get("preview_sha256")
                .and_then(Value::as_str)
                .map(str::to_owned);
            assert_eq!(asset.card.has_thumbnail, pin.is_some());
            expected.insert(id.clone(), (card, pin));
        }
        let mut staged_registry: Value = serde_json::from_slice(&registry).unwrap();
        for (pack, pins) in plan["packs"].as_object().unwrap() {
            let revision = required(pins, "revision").unwrap();
            let entry = &mut staged_registry["packs"][pack];
            entry["path"] =
                Value::String(format!("metadata/asset-import-revisions/{pack}/{revision}"));
            entry["revision"] = Value::String(revision.to_owned());
            entry["files"] = serde_json::json!({
                "details.v1.json":required(pins,"details.v1.json").unwrap(),
                "profiles.v1.json":required(pins,"profiles.v1.json").unwrap()
            });
        }
        let source = library.read_source_support_catalog(Some(&support)).unwrap();
        let revision = "staged-model-catalog-redirect-test".to_owned();
        let mut snapshot = library
            .build_snapshot(
                &serde_json::to_vec(&staged_registry).unwrap(),
                source.as_ref().map(|s| s.catalog_raw.as_slice()),
                Some(&support),
                revision.clone(),
            )
            .unwrap();
        snapshot.registry_raw = registry;
        library.snapshot = Some(snapshot);
        let mut images = 0;
        for (id, (card, pin)) in &expected {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("search expected")
            };
            let found = page
                .assets
                .iter()
                .find(|a| a.id == *id)
                .unwrap_or_else(|| panic!("missing {id}"));
            assert_eq!(&serde_json::to_value(found).unwrap(), card, "{id}");
            if let Some(pin) = pin {
                let LibraryResponse::Thumbnail { bytes } = library
                    .execute(LibraryRequest::Thumbnail {
                        id: id.clone(),
                        revision: revision.clone(),
                    })
                    .unwrap()
                else {
                    panic!("thumbnail expected")
                };
                assert_eq!(sha256(&bytes), *pin, "{id}");
                images += 1;
            }
        }
        eprintln!(
            "Verified {} staged catalog redirects and {} thumbnails; registry unchanged",
            ids.len(),
            images
        );
    }

    #[test]
    #[ignore = "Requires an explicit private Vault and published model catalog redirects"]
    fn published_model_catalog_redirects_load_all_thumbnails() {
        let root = std::env::var("OPENRPG_ASSET_VAULT").unwrap();
        let stage = std::env::var("OPENRPG_MODEL_PREVIEW_STAGE").unwrap();
        let stage = Path::new(&stage);
        let plan: Value =
            serde_json::from_slice(&fs::read(stage.join("plan.json")).unwrap()).unwrap();
        assert!(matches!(
            plan["schema"].as_str(),
            Some(
                "openrpg.model-catalog-redirect-stage.v1"
                    | "openrpg.nested-archive-relink-stage.v1"
                    | "openrpg.viking-fbx-relink-stage.v1"
            )
        ));
        let ids: BTreeSet<_> = plan["changed_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let mut library = Library::new(Path::new(&root)).unwrap();
        let registry: Value = serde_json::from_slice(&library.read_registry().unwrap()).unwrap();
        for (pack, pins) in plan["packs"].as_object().unwrap() {
            assert_eq!(registry["packs"][pack]["revision"], pins["revision"]);
        }
        let mut expected = HashMap::new();
        let mut catalogs = HashMap::new();
        for (pack, pins) in plan["packs"].as_object().unwrap() {
            let raw = fs::read(stage.join(pack).join("details.v1.json")).unwrap();
            assert!(same_hash(&raw, required(pins, "details.v1.json").unwrap()));
            let details: Value = serde_json::from_slice(&raw).unwrap();
            for item in details["assets"].as_array().unwrap() {
                let id = required(item, "id").unwrap();
                if !ids.contains(id) {
                    continue;
                }
                let path = required(item, "source_catalog").unwrap();
                if !catalogs.contains_key(path) {
                    let catalog: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
                    catalogs.insert(path.to_owned(), catalog);
                }
                let catalog = catalogs.get(path).unwrap();
                let row = catalog["assets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|x| x["id"].as_str() == Some(id))
                    .unwrap();
                let pin = row
                    .get("preview_sha256")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                assert!(expected.insert(id.to_owned(), pin).is_none());
            }
        }
        assert_eq!(expected.len(), ids.len());
        let mut images = 0;
        for (id, pin) in &expected {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        text: id.clone(),
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("search expected")
            };
            assert!(page.assets.iter().any(|card| card.id == *id), "{id}");
            if let Some(pin) = pin {
                let LibraryResponse::Thumbnail { bytes } = library
                    .execute(LibraryRequest::Thumbnail {
                        id: id.clone(),
                        revision: page.revision,
                    })
                    .unwrap()
                else {
                    panic!("thumbnail expected")
                };
                assert_eq!(sha256(&bytes), *pin, "{id}");
                images += 1;
            }
        }
        eprintln!(
            "Verified {} published catalog redirects and {} thumbnails",
            ids.len(),
            images
        );
    }

    #[test]
    #[ignore = "Requires OPENRPG_ASSET_VAULT pointing to the real private asset library"]
    fn live_source_support_catalog() {
        let root = std::env::var("OPENRPG_ASSET_VAULT")
            .expect("OPENRPG_ASSET_VAULT doit désigner le Vault réel pour ce test ignoré");
        let mut library = Library::new(Path::new(&root)).unwrap();
        let mut offset = 0;
        let mut matched_assets = None;
        let mut total_assets = None;
        let mut ids = BTreeSet::new();
        loop {
            let LibraryResponse::Page { page } = library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        availability: "source_support".into(),
                        offset,
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("la recherche doit retourner une page")
            };
            assert!(page.matched_assets > 0);
            assert!(page.total_assets >= page.matched_assets);
            if let Some(expected) = matched_assets {
                assert_eq!(page.matched_assets, expected);
            } else {
                matched_assets = Some(page.matched_assets);
            }
            if let Some(expected) = total_assets {
                assert_eq!(page.total_assets, expected);
            } else {
                total_assets = Some(page.total_assets);
            }
            let page_len = page.assets.len();
            for card in page.assets {
                assert!(ids.insert(card.id.clone()), "ID dupliqué: {}", card.id);
                assert_eq!(card.availability, "source_support");
                match library
                    .execute(LibraryRequest::Details {
                        id: card.id,
                        revision: page.revision.clone(),
                    })
                    .unwrap()
                {
                    LibraryResponse::Details { detail } => {
                        assert!(detail.model_path.is_none());
                        assert!(detail.source_path.is_some());
                    }
                    _ => panic!("la source conservée doit retourner ses détails"),
                }
            }
            offset += page_len;
            if offset >= page.matched_assets {
                break;
            }
            assert!(
                page_len > 0,
                "la pagination source-support ne doit pas stagner"
            );
        }
        let matched_assets = matched_assets.unwrap();
        assert_eq!(ids.len(), matched_assets);
        eprintln!(
            "Asset Vault source support checked: {} records, {} total library entries",
            matched_assets,
            total_assets.unwrap()
        );
    }

    fn assert_card_detail(card: &LibraryCard, detail: &LibraryDetail) {
        assert_eq!(detail.card.id, card.id);
        assert_eq!(detail.card.name, card.name);
        assert_eq!(detail.card.description, card.description);
        assert_eq!(detail.card.pack, card.pack);
        assert_eq!(detail.card.family, card.family);
        assert_eq!(detail.card.asset_type, card.asset_type);
        assert_eq!(detail.card.subtype, card.subtype);
        assert_eq!(detail.card.availability, card.availability);
        assert_eq!(detail.card.tags, card.tags);
        assert_eq!(detail.card.size.known, card.size.known);
        assert_eq!(
            detail.card.size.metres.map(f64::to_bits),
            card.size.metres.map(f64::to_bits)
        );
        assert_eq!(detail.card.triangles, card.triangles);
        assert_eq!(detail.card.metadata_ready, card.metadata_ready);
        assert_eq!(detail.card.runtime_qualified, card.runtime_qualified);
        assert_eq!(detail.card.has_thumbnail, card.has_thumbnail);
        if card.availability == "source_support" {
            assert!(detail.model_path.is_none());
            assert!(detail.source_path.is_some());
        } else {
            assert!(detail.model_path.is_some());
        }
    }

    #[test]
    #[ignore = "Requires OPENRPG_ASSET_VAULT pointing to the real private asset library"]
    fn live_vault_library() {
        let root = std::env::var("OPENRPG_ASSET_VAULT")
            .expect("OPENRPG_ASSET_VAULT doit désigner le Vault réel pour ce test ignoré");
        let mut l = Library::new(Path::new(&root)).unwrap();
        let mut offset = 0;
        let mut total = None;
        let mut ids = BTreeSet::new();
        let mut packs = BTreeSet::new();
        loop {
            let LibraryResponse::Page { page } = l
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        offset,
                        limit: MAX_LIMIT,
                        ..LibraryQuery::default()
                    },
                })
                .unwrap()
            else {
                panic!("la recherche doit retourner une page")
            };
            assert_eq!(page.matched_assets, page.total_assets);
            if let Some(expected_total) = total {
                assert_eq!(page.total_assets, expected_total);
            } else {
                total = Some(page.total_assets);
            }
            for card in &page.assets {
                assert!(ids.insert(card.id.clone()), "ID dupliqué: {}", card.id);
                assert!(page.facets.packs.contains(&card.pack));
                packs.insert(card.pack.clone());
                match l
                    .execute(LibraryRequest::Details {
                        id: card.id.clone(),
                        revision: page.revision.clone(),
                    })
                    .unwrap()
                {
                    LibraryResponse::Details { detail } => assert_card_detail(card, &detail),
                    _ => panic!("un asset doit retourner ses détails"),
                }
                if card.has_thumbnail {
                    match l
                        .execute(LibraryRequest::Thumbnail {
                            id: card.id.clone(),
                            revision: page.revision.clone(),
                        })
                        .unwrap()
                    {
                        LibraryResponse::Thumbnail { bytes } => {
                            assert!(
                                is_png(&bytes)
                                    || (bytes.starts_with(&[0xff, 0xd8, 0xff])
                                        && bytes.ends_with(&[0xff, 0xd9]))
                            );
                            let asset = Library::pinned_asset(
                                l.snapshot.as_ref().unwrap(),
                                &card.id,
                                &page.revision,
                            )
                            .unwrap();
                            assert!(same_hash(&bytes, &asset.preview.as_ref().unwrap().1));
                        }
                        _ => panic!("vignette attendue pour {}", card.id),
                    }
                }
            }
            offset = offset.saturating_add(page.assets.len());
            if offset >= page.total_assets {
                assert_eq!(offset, page.total_assets);
                assert_eq!(packs.len(), page.facets.packs.len());
                break;
            }
            assert_eq!(
                page.assets.len(),
                page.limit,
                "page intermédiaire incomplète"
            );
        }
        assert_eq!(ids.len(), total.expect("au moins une page"));
        eprintln!(
            "Asset Vault library checked: {} assets, {} packs",
            ids.len(),
            packs.len()
        );
    }

    pub(super) fn write_pack_fixture(
        root: &Path,
        pack: &str,
        details: &Value,
        profiles: &Value,
        catalog: &Value,
        catalog_path: &Path,
    ) {
        let pack_dir = root.join(format!("metadata/rev/{pack}/one"));
        fs::create_dir_all(&pack_dir).unwrap();
        fs::create_dir_all(catalog_path.parent().unwrap()).unwrap();
        fs::write(catalog_path, serde_json::to_vec(catalog).unwrap()).unwrap();
        let d = serde_json::to_vec(details).unwrap();
        let p = serde_json::to_vec(profiles).unwrap();
        fs::write(pack_dir.join("details.v1.json"), &d).unwrap();
        fs::write(pack_dir.join("profiles.v1.json"), &p).unwrap();
        let reg_path = root.join("metadata/asset-import-registry.v1.json");
        let mut registry: Value = serde_json::from_slice(&fs::read(&reg_path).unwrap()).unwrap();
        registry["packs"][pack] = serde_json::json!({"path":format!("metadata/rev/{pack}/one"),"files":{"details.v1.json":sha256(&d),"profiles.v1.json":sha256(&p)}});
        fs::write(reg_path, serde_json::to_vec(&registry).unwrap()).unwrap();
    }
    fn add_second_model(root: &Path, materialize: bool) -> String {
        let pack_dir = root.join("metadata/rev/demo/one");
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let mut details: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("details.v1.json")).unwrap()).unwrap();
        let mut profiles: Value =
            serde_json::from_slice(&fs::read(pack_dir.join("profiles.v1.json")).unwrap()).unwrap();
        let mut catalog: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        let id = "demo.second-model";
        let mut detail = details["assets"][0].clone();
        detail["id"] = Value::String(id.into());
        detail["names"]["fr"] = Value::String("ZZ deuxième modèle".into());
        detail["model_path"] = Value::String(
            root.join("normalized/demo/models/b.glb")
                .display()
                .to_string(),
        );
        detail["readiness"]["model_conversion_qualified"] = Value::Bool(false);
        let mut profile = profiles["profiles"][0].clone();
        profile["external_id"] = Value::String(id.into());
        let mut cat = catalog["assets"][0].clone();
        cat["id"] = Value::String(id.into());
        cat["model"] = Value::String("models/b.glb".into());
        details["assets"].as_array_mut().unwrap().push(detail);
        profiles["profiles"].as_array_mut().unwrap().push(profile);
        catalog["assets"].as_array_mut().unwrap().push(cat);
        if materialize {
            fs::write(root.join("normalized/demo/models/b.glb"), b"glb").unwrap();
        }
        write_pack_fixture(root, "demo", &details, &profiles, &catalog, &cat_path);
        id.into()
    }
    fn search_page(library: &mut Library, query: LibraryQuery) -> LibraryPage {
        match library.execute(LibraryRequest::Search { query }).unwrap() {
            LibraryResponse::Page { page } => page,
            _ => panic!("page attendue"),
        }
    }
    fn bump_registry(root: &Path) {
        let path = root.join("metadata/asset-import-registry.v1.json");
        let mut raw = fs::read(&path).unwrap();
        raw.push(b' ');
        fs::write(path, raw).unwrap();
    }
    fn create_publication_lock(root: &Path) {
        fs::write(root.join(ASSET_IMPORT_LOCK), b"fixture-writer").unwrap();
    }
    #[test]
    fn active_publication_lock_refuses_reads_until_the_swap_is_complete() {
        let (root, _) = fixture();
        fs::write(root.join(ASSET_IMPORT_LOCK), b"fixture-writer").unwrap();
        let mut library = Library::new(&root).unwrap();
        let error = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap_err();
        assert!(error.contains("publication"));
        assert!(library.audit_indexed_integrity(false).is_err());

        fs::remove_file(root.join(ASSET_IMPORT_LOCK)).unwrap();
        let page = search_page(&mut library, LibraryQuery::default());
        assert_eq!(page.total_assets, 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn publication_lock_appearing_during_build_refuses_the_partial_view() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.after_build_hook = Some(create_publication_lock);
        let error = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery::default(),
            })
            .unwrap_err();
        assert!(error.contains("publication"));
        assert!(library.snapshot.is_none());

        fs::remove_file(root.join(ASSET_IMPORT_LOCK)).unwrap();
        let page = search_page(&mut library, LibraryQuery::default());
        assert_eq!(page.total_assets, 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn missing_model_outside_page_does_not_block_index_or_valid_page() {
        let (root, _) = fixture();
        let missing = add_second_model(&root, false);
        let mut library = Library::new(&root).unwrap();
        let page = search_page(
            &mut library,
            LibraryQuery {
                limit: 1,
                ..LibraryQuery::default()
            },
        );
        assert_eq!(page.total_assets, 2);
        assert_eq!(page.matched_assets, 2);
        assert_eq!(page.assets[0].id, "demo.arbre-eclaire");
        assert_eq!(library.physical_access_checks.get(), 1);
        let error = library
            .execute(LibraryRequest::Search {
                query: LibraryQuery {
                    limit: 1,
                    offset: 1,
                    ..LibraryQuery::default()
                },
            })
            .unwrap_err();
        assert!(error.contains(&missing));
        let audit = library.audit_indexed_integrity(false).unwrap();
        assert_eq!(audit["refused_count"], 1);
        assert_eq!(audit["indexed_count"], 2);
        assert_eq!(audit["full_import"], false);
        assert_eq!(audit["human_review"], false);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn displayed_model_deleted_after_search_is_refused_on_every_access() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        let page = search_page(&mut library, LibraryQuery::default());
        fs::remove_file(root.join("normalized/demo/models/a.glb")).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Details {
                    id: page.assets[0].id.clone(),
                    revision: page.revision.clone()
                })
                .is_err()
        );
        assert!(
            library
                .execute(LibraryRequest::Thumbnail {
                    id: page.assets[0].id.clone(),
                    revision: page.revision
                })
                .is_err()
        );
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn same_length_model_tamper_is_refused_before_details_exposes_path() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        let page = search_page(&mut library, LibraryQuery::default());
        fs::write(root.join("normalized/demo/models/a.glb"), b"bad").unwrap();
        let error = library
            .execute(LibraryRequest::Details {
                id: page.assets[0].id.clone(),
                revision: page.revision,
            })
            .unwrap_err();
        assert!(error.contains("empreinte de modèle incohérente"));
        let audit = library.audit_indexed_integrity(false).unwrap();
        assert_eq!(audit["refused_count"], 1);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn directory_cannot_masquerade_as_a_model() {
        let (root, _) = fixture();
        let path = root.join("normalized/demo/models/a.glb");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn metadata_build_performs_zero_individual_payload_access_checks() {
        let (root, _) = fixture();
        add_second_model(&root, false);
        let library = Library::new(&root).unwrap();
        let raw = library.read_registry().unwrap();
        let snapshot = library
            .build_snapshot(&raw, None, None, snapshot_revision(&raw, None))
            .unwrap();
        assert_eq!(snapshot.assets.len(), 2);
        assert_eq!(library.physical_access_checks.get(), 0);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn model_reference_traversal_is_refused_during_metadata_build() {
        let (root, _) = fixture();
        let path = root.join("normalized/demo/catalog.v1.json");
        let mut cat: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        cat["assets"][0]["model"] = Value::String("../outside.glb".into());
        fs::write(path, serde_json::to_vec(&cat).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn lexical_outside_model_is_refused_even_when_not_on_page() {
        let (root, _) = fixture();
        add_second_model(&root, false);
        let path = root.join("metadata/rev/demo/one/details.v1.json");
        let mut details: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        details["assets"][1]["model_path"] = Value::String(
            std::env::temp_dir()
                .join("outside.glb")
                .display()
                .to_string(),
        );
        let p: Value =
            serde_json::from_slice(&fs::read(path.with_file_name("profiles.v1.json")).unwrap())
                .unwrap();
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let cat: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        write_pack_fixture(&root, "demo", &details, &p, &cat, &cat_path);
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        limit: 1,
                        ..LibraryQuery::default()
                    }
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn registry_change_after_build_refuses_publication() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.after_build_hook = Some(bump_registry);
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        assert!(library.snapshot.is_none());
        search_page(&mut library, LibraryQuery::default());
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn registry_change_after_access_refuses_the_response() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        library.before_reply_hook = Some(bump_registry);
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        search_page(&mut library, LibraryQuery::default());
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn alternative_asset_root_keeps_preview_binding_and_full_hash() {
        let (root, _) = fixture();
        let alt = root.join("normalized/alternative");
        fs::create_dir_all(alt.join("models")).unwrap();
        fs::create_dir_all(alt.join("previews")).unwrap();
        fs::write(alt.join("models/a.glb"), b"glb").unwrap();
        fs::copy(
            root.join("normalized/demo/previews/a.png"),
            alt.join("previews/a.png"),
        )
        .unwrap();
        let dir = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(dir.join("details.v1.json")).unwrap()).unwrap();
        details["assets"][0]["model_path"] =
            Value::String(alt.join("models/a.glb").display().to_string());
        let profiles: Value =
            serde_json::from_slice(&fs::read(dir.join("profiles.v1.json")).unwrap()).unwrap();
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let catalog: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        let mut library = Library::new(&root).unwrap();
        let page = search_page(&mut library, LibraryQuery::default());
        match library
            .execute(LibraryRequest::Details {
                id: page.assets[0].id.clone(),
                revision: page.revision,
            })
            .unwrap()
        {
            LibraryResponse::Details { detail } => {
                assert_eq!(
                    detail.model_path.unwrap(),
                    alt.join("models/a.glb")
                        .canonicalize()
                        .unwrap()
                        .display()
                        .to_string()
                );
                assert_eq!(
                    detail.preview_path.unwrap(),
                    alt.join("previews/a.png")
                        .canonicalize()
                        .unwrap()
                        .display()
                        .to_string()
                );
            }
            _ => panic!(),
        }
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn metadata_only_source_support_missing_outside_model_query_is_still_indexed() {
        let (root, _) = fixture();
        let support_id = add_source_support(&root);
        fs::remove_file(root.join("originals/source-support/helper.fbx")).unwrap();
        let mut library = Library::new(&root).unwrap();
        let page = search_page(
            &mut library,
            LibraryQuery {
                availability: "converted_model".into(),
                ..LibraryQuery::default()
            },
        );
        assert_eq!(page.total_assets, 2);
        assert_eq!(page.matched_assets, 1);
        assert!(
            library
                .execute(LibraryRequest::Details {
                    id: support_id,
                    revision: page.revision
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn invalid_model_sha_declaration_is_refused_before_any_file_access() {
        let (root, _) = fixture();
        let dir = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(dir.join("details.v1.json")).unwrap()).unwrap();
        let mut profiles: Value =
            serde_json::from_slice(&fs::read(dir.join("profiles.v1.json")).unwrap()).unwrap();
        let cat_path = root.join("normalized/demo/catalog.v1.json");
        let mut catalog: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
        details["assets"][0]["model_sha256"] = Value::String("not-sha".into());
        profiles["profiles"][0]["model_content_sha256"] = Value::String("not-sha".into());
        catalog["assets"][0]["sha256"] = Value::String("not-sha".into());
        write_pack_fixture(&root, "demo", &details, &profiles, &catalog, &cat_path);
        let mut library = Library::new(&root).unwrap();
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        assert_eq!(library.physical_access_checks.get(), 0);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn audit_reports_full_index_payload_scope_without_qualifying_import() {
        let (root, _) = fixture();
        add_second_model(&root, true);
        let mut library = Library::new(&root).unwrap();
        let report = library.audit_indexed_integrity(false).unwrap();
        assert_eq!(report["indexed_count"], 2);
        assert_eq!(report["passed_count"], 2);
        assert_eq!(report["refused_count"], 0);
        assert_eq!(report["archives_requested"], false);
        for row in report["rows"].as_array().unwrap() {
            assert_eq!(row["model_full_sha_checked"], true);
            assert_eq!(row["preview_png_sha_checked"], true);
        }
        for key in [
            "full_import",
            "human_review",
            "runtime_qualified",
            "placement_qualified",
            "unity_parity",
        ] {
            assert_eq!(report[key], false);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_metadata_refresh_cannot_fall_back_to_an_old_snapshot() {
        let (root, _) = fixture();
        let mut library = Library::new(&root).unwrap();
        search_page(&mut library, LibraryQuery::default());
        fs::write(root.join("metadata/rev/demo/one/details.v1.json"), b"{}").unwrap();
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery {
                        refresh: true,
                        ..LibraryQuery::default()
                    }
                })
                .is_err()
        );
        assert!(library.snapshot.is_none());
        assert!(
            library
                .execute(LibraryRequest::Search {
                    query: LibraryQuery::default()
                })
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn registry_failure_invalidation_initial_import_ordinary_and_refresh() {
        for refresh in [false, true] {
            let (root, _) = fixture();
            let mut library = Library::new(&root).unwrap();
            search_page(&mut library, LibraryQuery::default());
            let registry = root.join("metadata/asset-import-registry.v1.json");
            let pinned_bytes = fs::read(&registry).unwrap();
            fs::remove_file(&registry).unwrap();
            fs::create_dir(&registry).unwrap();
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery {
                            refresh,
                            ..LibraryQuery::default()
                        }
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            fs::write(root.join("metadata/rev/demo/one/details.v1.json"), b"{}").unwrap();
            fs::remove_dir(&registry).unwrap();
            fs::write(&registry, &pinned_bytes).unwrap();
            assert_eq!(fs::read(&registry).unwrap(), pinned_bytes);
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn registry_failure_invalidation_initial_support_ordinary_and_refresh() {
        for refresh in [false, true] {
            let (root, _) = fixture();
            add_source_support(&root);
            let mut library = Library::new(&root).unwrap();
            search_page(&mut library, LibraryQuery::default());
            let registry = root.join(SOURCE_SUPPORT_REGISTRY);
            let pinned_bytes = fs::read(&registry).unwrap();
            fs::remove_file(&registry).unwrap();
            fs::create_dir(&registry).unwrap();
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery {
                            refresh,
                            ..LibraryQuery::default()
                        }
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            fs::write(root.join("metadata/rev/demo/one/details.v1.json"), b"{}").unwrap();
            fs::remove_dir(&registry).unwrap();
            fs::write(&registry, &pinned_bytes).unwrap();
            assert_eq!(fs::read(&registry).unwrap(), pinned_bytes);
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn registry_failure_invalidation_final_import_and_support_read_and_divergence() {
        fn unreadable_import(root: &Path) {
            let path = root.join("metadata/asset-import-registry.v1.json");
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
        }
        fn changed_import(root: &Path) {
            fs::write(root.join("metadata/asset-import-registry.v1.json"), b"{}").unwrap();
        }
        fn unreadable_support(root: &Path) {
            let path = root.join(SOURCE_SUPPORT_REGISTRY);
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
        }
        fn changed_support(root: &Path) {
            fs::write(root.join(SOURCE_SUPPORT_REGISTRY), b"{}").unwrap();
        }
        let cases: [FixtureMutation; 4] = [
            ("metadata/asset-import-registry.v1.json", unreadable_import),
            ("metadata/asset-import-registry.v1.json", changed_import),
            (SOURCE_SUPPORT_REGISTRY, unreadable_support),
            (SOURCE_SUPPORT_REGISTRY, changed_support),
        ];
        for (relative, hook) in cases {
            let (root, _) = fixture();
            add_source_support(&root);
            let mut library = Library::new(&root).unwrap();
            search_page(&mut library, LibraryQuery::default());
            let registry = root.join(relative);
            let pinned_bytes = fs::read(&registry).unwrap();
            library.before_reply_hook = Some(hook);
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            fs::write(root.join("metadata/rev/demo/one/details.v1.json"), b"{}").unwrap();
            if registry.is_dir() {
                fs::remove_dir(&registry).unwrap();
            }
            fs::write(&registry, &pinned_bytes).unwrap();
            assert_eq!(fs::read(&registry).unwrap(), pinned_bytes);
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn registry_failure_invalidation_explicit_audit_leaves_no_reusable_snapshot() {
        for relative in [
            "metadata/asset-import-registry.v1.json",
            SOURCE_SUPPORT_REGISTRY,
        ] {
            let (root, _) = fixture();
            add_source_support(&root);
            let mut library = Library::new(&root).unwrap();
            search_page(&mut library, LibraryQuery::default());
            let registry = root.join(relative);
            let pinned_bytes = fs::read(&registry).unwrap();
            fs::remove_file(&registry).unwrap();
            fs::create_dir(&registry).unwrap();
            assert!(library.audit_indexed_integrity(false).is_err());
            assert!(library.snapshot.is_none());
            fs::write(root.join("metadata/rev/demo/one/details.v1.json"), b"{}").unwrap();
            fs::remove_dir(&registry).unwrap();
            fs::write(&registry, &pinned_bytes).unwrap();
            assert_eq!(fs::read(&registry).unwrap(), pinned_bytes);
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err()
            );
            assert!(library.snapshot.is_none());
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn multi_pack_search_preserves_exact_licence_metadata_and_flags() {
        let (root, _) = fixture();
        let source = root.join("metadata/rev/demo/one");
        let mut details: Value =
            serde_json::from_slice(&fs::read(source.join("details.v1.json")).unwrap()).unwrap();
        let mut profiles: Value =
            serde_json::from_slice(&fs::read(source.join("profiles.v1.json")).unwrap()).unwrap();
        let mut catalog: Value = serde_json::from_slice(
            &fs::read(root.join("normalized/demo/catalog.v1.json")).unwrap(),
        )
        .unwrap();
        let cat_path = root.join("normalized/other/catalog.v1.json");
        let model = root.join("normalized/other/models/a.glb");
        let png = root.join("normalized/other/previews/a.png");
        fs::create_dir_all(model.parent().unwrap()).unwrap();
        fs::create_dir_all(png.parent().unwrap()).unwrap();
        fs::write(&model, b"glb").unwrap();
        fs::copy(root.join("normalized/demo/previews/a.png"), &png).unwrap();
        details["pack_id"] = Value::String("other".into());
        details["assets"][0]["id"] = Value::String("other.object".into());
        details["assets"][0]["names"]["fr"] = Value::String("ZZ objet autre".into());
        details["assets"][0]["license"] = Value::String("LicenseRef-Test-Private".into());
        details["assets"][0]["model_path"] = Value::String(model.display().to_string());
        details["assets"][0]["source_catalog"] = Value::String(cat_path.display().to_string());
        details["assets"][0]["readiness"] = serde_json::json!({"metadata_ready":false,"runtime_qualified":false,"human_review":false,"model_conversion_qualified":false,"full_import":false});
        profiles["profiles"][0]["external_id"] = Value::String("other.object".into());
        catalog["id"] = Value::String("other".into());
        catalog["assets"][0]["id"] = Value::String("other.object".into());
        let expected_details = details["assets"][0].clone();
        let expected_profile = profiles["profiles"][0].clone();
        let expected_catalog = catalog["assets"][0].clone();
        write_pack_fixture(&root, "other", &details, &profiles, &catalog, &cat_path);
        let mut library = Library::new(&root).unwrap();
        let page = search_page(
            &mut library,
            LibraryQuery {
                pack: "other".into(),
                status: "needs_review".into(),
                ..LibraryQuery::default()
            },
        );
        assert_eq!(page.total_assets, 2);
        assert_eq!(page.matched_assets, 1);
        assert_eq!(page.facets.packs, vec!["demo", "other"]);
        assert!(!page.assets[0].runtime_qualified);
        assert!(!page.assets[0].metadata_ready);
        match library
            .execute(LibraryRequest::Details {
                id: "other.object".into(),
                revision: page.revision,
            })
            .unwrap()
        {
            LibraryResponse::Details { detail } => {
                assert_eq!(detail.license, "LicenseRef-Test-Private");
                assert_eq!(detail.details, expected_details);
                assert_eq!(detail.profile, expected_profile);
                assert_eq!(detail.catalog_asset, expected_catalog);
            }
            _ => panic!(),
        }
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn duplicate_profile_and_model_hash_mismatch_are_refused_without_payload_reads() {
        for duplicate in [true, false] {
            let (root, _) = fixture();
            let dir = root.join("metadata/rev/demo/one");
            let details: Value =
                serde_json::from_slice(&fs::read(dir.join("details.v1.json")).unwrap()).unwrap();
            let mut profiles: Value =
                serde_json::from_slice(&fs::read(dir.join("profiles.v1.json")).unwrap()).unwrap();
            let cat_path = root.join("normalized/demo/catalog.v1.json");
            let cat: Value = serde_json::from_slice(&fs::read(&cat_path).unwrap()).unwrap();
            if duplicate {
                let extra = profiles["profiles"][0].clone();
                profiles["profiles"].as_array_mut().unwrap().push(extra);
            } else {
                profiles["profiles"][0]["model_content_sha256"] =
                    Value::String(sha256(b"different"));
            }
            write_pack_fixture(&root, "demo", &details, &profiles, &cat, &cat_path);
            let mut library = Library::new(&root).unwrap();
            assert!(
                library
                    .execute(LibraryRequest::Search {
                        query: LibraryQuery::default()
                    })
                    .is_err()
            );
            assert_eq!(library.physical_access_checks.get(), 0);
            let _ = fs::remove_dir_all(root);
        }
    }
    #[test]
    fn explicit_audit_hashes_a_shared_archive_once_and_preserves_support_scope() {
        let (root, _) = fixture();
        add_source_support(&root);
        let reg_path = root.join(SOURCE_SUPPORT_REGISTRY);
        let mut reg: Value = serde_json::from_slice(&fs::read(&reg_path).unwrap()).unwrap();
        let old_path = root.join(reg["path"].as_str().unwrap());
        let mut support: Value = serde_json::from_slice(&fs::read(old_path).unwrap()).unwrap();
        let mut second = support["assets"][0].clone();
        second["id"] = Value::String("demo.source-helper-second".into());
        support["assets"].as_array_mut().unwrap().push(second);
        let raw = serde_json::to_vec(&support).unwrap();
        let hash = sha256(&raw);
        let rel = format!("metadata/asset-source-support-revisions/{hash}/source-support.v1.json");
        let target = root.join(&rel);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, raw).unwrap();
        reg["path"] = Value::String(rel);
        reg["sha256"] = Value::String(hash.clone());
        reg["revision"] = Value::String(hash);
        fs::write(reg_path, serde_json::to_vec(&reg).unwrap()).unwrap();
        let mut library = Library::new(&root).unwrap();
        let report = library.audit_indexed_integrity(true).unwrap();
        assert_eq!(report["indexed_count"], 3);
        assert_eq!(report["refused_count"], 0);
        assert_eq!(report["unique_archive_payloads_hashed"], 1);
        let source_row = report["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["availability"] == "source_support")
            .unwrap();
        assert_eq!(source_row["model_full_sha_checked"], false);
        assert_eq!(source_row["source_and_meta_full_sha_checked"], true);
        assert_eq!(report["full_import"], false);
        fs::write(root.join("originals/demo.unitypackage"), b"damaged").unwrap();
        let changed = library.audit_indexed_integrity(true).unwrap();
        assert_eq!(changed["refused_count"], 2);
        assert_eq!(changed["unique_archive_payloads_hashed"], 1);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn bounded_pagination_checks_only_returned_entries_without_model_payload_hash() {
        let (root, _) = fixture();
        add_second_model(&root, true);
        let mut library = Library::new(&root).unwrap();
        let page = search_page(
            &mut library,
            LibraryQuery {
                limit: 1,
                offset: 1,
                ..LibraryQuery::default()
            },
        );
        assert_eq!(page.assets.len(), 1);
        assert_eq!(library.physical_access_checks.get(), 1);
        // Search does not claim payload integrity; Details must discover a same-
        // length tamper before exposing that model path.
        fs::write(root.join("normalized/demo/models/b.glb"), b"bad").unwrap();
        let warm = search_page(
            &mut library,
            LibraryQuery {
                limit: 1,
                offset: 1,
                ..LibraryQuery::default()
            },
        );
        assert_eq!(warm.assets[0].id, page.assets[0].id);
        assert!(!warm.assets[0].runtime_qualified);
        assert!(
            library
                .execute(LibraryRequest::Details {
                    id: warm.assets[0].id.clone(),
                    revision: warm.revision
                })
                .is_err()
        );
        assert_eq!(library.physical_access_checks.get(), 3);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn selected_support_source_and_meta_sha_are_fresh_for_every_access() {
        for (relative, payload, expected_error) in [
            (
                "originals/source-support/helper.fbx",
                b"tamper-fbx".as_slice(),
                "empreinte de source conservee incoherente",
            ),
            (
                "originals/source-support/helper.fbx.meta",
                b"fileFormatVersion: 3".as_slice(),
                "empreinte des metadonnees Unity incoherente",
            ),
        ] {
            let (root, _) = fixture();
            let id = add_source_support(&root);
            let mut library = Library::new(&root).unwrap();
            let query = LibraryQuery {
                availability: "source_support".into(),
                ..LibraryQuery::default()
            };
            let page = search_page(&mut library, query.clone());
            assert_eq!(page.assets.len(), 1);
            assert_eq!(
                fs::metadata(root.join(relative)).unwrap().len(),
                payload.len() as u64
            );
            fs::write(root.join(relative), payload).unwrap();
            // A missing/corrupted support off the chosen model page remains an
            // indexed fiche; selection must refuse it with its identity.
            let models = search_page(
                &mut library,
                LibraryQuery {
                    availability: "converted_model".into(),
                    ..LibraryQuery::default()
                },
            );
            assert_eq!(models.total_assets, 2);
            assert_eq!(models.assets.len(), 1);
            for request in [
                LibraryRequest::Search {
                    query: query.clone(),
                },
                LibraryRequest::Thumbnail {
                    id: id.clone(),
                    revision: page.revision.clone(),
                },
                LibraryRequest::Details {
                    id: id.clone(),
                    revision: page.revision.clone(),
                },
            ] {
                let error = library.execute(request).unwrap_err();
                assert!(error.contains(&id), "{error}");
                let normalized = error.replace('é', "e");
                assert!(normalized.contains(expected_error), "{error}");
            }
            let _ = fs::remove_dir_all(root);
        }
    }

    mod attestation_tests {
        use super::*;
        use crate::asset_library_protocol::{
            VaultAttestationReportAbsence, VaultAttestationReportState, VaultTrustedAnchorWire,
        };

        const GUID: &str = "abc00000000003615645591284168090";
        const EXR: &str = "90cdf2e6691fd37b23063311a3f9a45459f48a02baede39aeaf42d5d974d9948";
        const MASK_META: &str = "05e2d05e13e21acb2d8a1e8fd8e1deacec4e7b45db03451828d41c5fbed39622";
        const MASK_DECODE: &str =
            "7b2c744c4f550a5737b31cc7b4474d24dbf48a832272323c997739cccfbed0f7";
        const MASK_STORAGE: &str =
            "251a225867781cd135fbcde9c50248c7e689b2b4d190456453967a5e33aa0ea5";
        const MASK_ID: &str = "93e6451fb3c62ec410d5c6f5c074a7fd986ac9a4101b4df920abcee07c52db75";
        const PACK_REVISION: &str =
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        const PACK_DIR: &str = "metadata/asset-import-revisions/demo/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

        fn hash_text(value: &str) -> String {
            forge_core::bytes_sha256(value.as_bytes()).to_string()
        }

        fn card_id() -> String {
            format!("demo.mountain-c-{GUID}")
        }

        fn source_file(path: &str, sha256: &str) -> Value {
            serde_json::json!({"sha256": sha256, "vault_path": path})
        }

        fn mask_attestation() -> Value {
            serde_json::json!({
                "family": "mask",
                "record_index": 0,
                "slot": 1,
                "role": "blend_mask",
                "uv": "UV0",
                "record": {
                    "type": "DerivedMaskTexture::MaskBc6hRgba16Float",
                    "schema_version": 1,
                    "operation": "mask_bc6h_rgba16_float",
                    "width": 4,
                    "height": 4,
                    "mip_count": 3,
                    "identity": MASK_ID
                },
                "anchor": {
                    "identity": MASK_ID,
                    "exr_sha256": EXR,
                    "source_meta_sha256": MASK_META,
                    "decode_receipt_sha256": MASK_DECODE,
                    "storage_sha256": MASK_STORAGE,
                    "width": 4,
                    "height": 4,
                    "mip_count": 3
                },
                "sources": {
                    "exr": source_file("originals/test/mask.exr", EXR),
                    "source_meta": source_file("originals/test/mask.exr.meta", MASK_META)
                },
                "decode_receipt": {"sha256": MASK_DECODE},
                "storage": {
                    "kind": "vault_concatenated_rgba16f_mips",
                    "bytes": 168,
                    "sha256": MASK_STORAGE,
                    "mip_sha256": [
                        hash_text("mask-mip-0"),
                        hash_text("mask-mip-1"),
                        hash_text("mask-mip-2")
                    ]
                }
            })
        }

        fn sidecar(id: &str) -> Value {
            let contract = crate::asset_attestation_contract::tracked_contract();
            let module = |path: &str, sha256: forge_core::ContentHash| {
                serde_json::json!({
                    "path": path,
                    "sha256": sha256.to_string(),
                    "tracking": "workspace_pinned"
                })
            };
            serde_json::json!({
                "schema": "openrpg.vault.derived-texture-attestations.v1",
                "schema_version": 1,
                "status": "active",
                "asset": {
                    "pack_id": "demo",
                    "source_guid": GUID,
                    "active_asset_card": {
                        "state": "present",
                        "vault_asset_id": id,
                        "model_sha256": sha256(b"glb")
                    }
                },
                "contract_pins": {
                    "contract_revision": contract.revision,
                    "material_schema_version": contract.material_schema_version,
                    "derived_texture_schema_version": contract.derived_texture_schema_version,
                    "derived_mask_schema_version": contract.derived_mask_schema_version,
                    "binding_schema_version": contract.binding_schema_version,
                    "derived_texture_module": module(&contract.derived_texture.path, contract.derived_texture.sha256),
                    "derived_mask_module": module(&contract.derived_mask.path, contract.derived_mask.sha256),
                    "derived_texture_bindings_module": module(&contract.derived_texture_bindings.path, contract.derived_texture_bindings.sha256),
                    "source_graph_bundle_module": module(&contract.source_graph_bundle.path, contract.source_graph_bundle.sha256)
                },
                "bindings": {
                    "schema_version": contract.binding_schema_version,
                    "material_schema_version": 8,
                    "entries": [{"slot": 1, "family": "mask", "record_index": 0}]
                },
                "attestations": [mask_attestation()]
            })
        }

        fn repin_vault(root: &Path, details: &Value, profiles: &Value) -> String {
            let details = serde_json::to_vec(details).unwrap();
            let profiles = serde_json::to_vec(profiles).unwrap();
            fs::write(root.join(PACK_DIR).join("details.v1.json"), &details).unwrap();
            fs::write(root.join(PACK_DIR).join("profiles.v1.json"), &profiles).unwrap();
            let path = root.join("metadata/asset-import-registry.v1.json");
            let mut registry: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            registry["packs"]["demo"]["files"]["details.v1.json"] = Value::String(sha256(&details));
            registry["packs"]["demo"]["files"]["profiles.v1.json"] =
                Value::String(sha256(&profiles));
            let raw = serde_json::to_vec(&registry).unwrap();
            fs::write(&path, &raw).unwrap();
            snapshot_revision(&raw, None)
        }

        fn write_sidecar_and_repin(
            root: &Path,
            details: &mut Value,
            profiles: &Value,
            sidecar: &Value,
        ) -> String {
            let raw = serde_json::to_vec(sidecar).unwrap();
            let relative = details["assets"][0]["derived_texture_attestations"]["path"]
                .as_str()
                .unwrap()
                .to_owned();
            fs::write(root.join(&relative), &raw).unwrap();
            details["assets"][0]["derived_texture_attestations"]["sha256"] =
                Value::String(sha256(&raw));
            repin_vault(root, details, profiles)
        }

        fn attestation_vault(pointer: bool) -> (PathBuf, String, String) {
            let (root, _) = fixture();
            let pack = root.join(PACK_DIR);
            fs::create_dir_all(pack.parent().unwrap()).unwrap();
            fs::rename(root.join("metadata/rev/demo/one"), &pack).unwrap();
            let registry_path = root.join("metadata/asset-import-registry.v1.json");
            let mut registry: Value =
                serde_json::from_slice(&fs::read(&registry_path).unwrap()).unwrap();
            registry["packs"]["demo"]["path"] = Value::String(PACK_DIR.to_owned());
            registry["packs"]["demo"]["revision"] = Value::String(PACK_REVISION.to_owned());
            fs::write(&registry_path, serde_json::to_vec(&registry).unwrap()).unwrap();
            let id = card_id();
            let catalog_path = root.join("normalized/demo/catalog.v1.json");
            let mut details: Value =
                serde_json::from_slice(&fs::read(pack.join("details.v1.json")).unwrap()).unwrap();
            let mut profiles: Value =
                serde_json::from_slice(&fs::read(pack.join("profiles.v1.json")).unwrap()).unwrap();
            let mut catalog: Value =
                serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
            details["assets"][0]["id"] = Value::String(id.clone());
            profiles["profiles"][0]["external_id"] = Value::String(id.clone());
            catalog["assets"][0]["id"] = Value::String(id.clone());
            fs::write(&catalog_path, serde_json::to_vec(&catalog).unwrap()).unwrap();
            let revision = if pointer {
                details["assets"][0]["derived_texture_attestations"] = serde_json::json!({
                    "schema_version": 1,
                    "path": format!("{PACK_DIR}/attestations.json"),
                    "sha256": "00"
                });
                write_sidecar_and_repin(&root, &mut details, &profiles, &sidecar(&id))
            } else {
                repin_vault(&root, &details, &profiles)
            };
            (root, revision, id)
        }

        fn request(pack: &str, id: &str, revision: &str) -> LibraryRequest {
            LibraryRequest::Attestations {
                pack: pack.to_owned(),
                id: id.to_owned(),
                revision: revision.to_owned(),
            }
        }

        fn execute_report(
            library: &mut Library,
            pack: &str,
            id: &str,
            revision: &str,
        ) -> VaultAttestationReport {
            match library.execute(request(pack, id, revision)).unwrap() {
                LibraryResponse::Attestations { attestations } => attestations,
                _ => panic!("attestation report expected"),
            }
        }

        #[test]
        fn absent_without_pointer_is_honest_and_path_free() {
            let (root, revision, id) = attestation_vault(false);
            let mut library = Library::new(&root).unwrap();
            let report = execute_report(&mut library, "demo", &id, &revision);
            assert_eq!(report.state, VaultAttestationReportState::Absent);
            assert_eq!(
                report.absence,
                Some(VaultAttestationReportAbsence::NoAttestationPointer)
            );
            assert_eq!(report.asset_id, id);
            assert_eq!(report.pack_id, "demo");
            assert_eq!(report.model_sha256, Some(forge_core::bytes_sha256(b"glb")));
            assert_eq!(
                report.contract_revision,
                "openrpg.derived-texture-contract.v1"
            );
            assert!(report.sidecar_sha256.is_none());
            assert!(report.entries.is_empty());
            let text = serde_json::to_string(&report).unwrap();
            assert!(!text.contains("metadata/"));
            assert!(!text.contains("originals/"));
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn pinned_mask_is_projected_without_bytes_and_round_trips() {
            let (root, revision, id) = attestation_vault(true);
            let mut library = Library::new(&root).unwrap();
            let report = execute_report(&mut library, "demo", &id, &revision);
            assert_eq!(
                report.state,
                VaultAttestationReportState::AttestedByRegistryPin
            );
            assert!(report.absence.is_none());
            assert_eq!(report.asset_id, id);
            assert_eq!(report.pack_id, "demo");
            assert_eq!(report.model_sha256, Some(forge_core::bytes_sha256(b"glb")));
            assert_eq!(
                report.contract_revision,
                "openrpg.derived-texture-contract.v1"
            );
            assert!(report.sidecar_sha256.is_some());
            assert_eq!(report.entries.len(), 1);
            let entry = &report.entries[0];
            assert_eq!(entry.slot, 1);
            assert_eq!(entry.record_index, 0);
            assert_eq!(
                entry.family,
                forge_assets::source_graph_bundle::derived_texture_bindings::DerivedTextureFamily::Mask
            );
            assert_eq!(entry.identity.to_string(), MASK_ID);
            let VaultTrustedAnchorWire::Mask(anchor) = &entry.anchor else {
                panic!("mask anchor expected");
            };
            assert_eq!(anchor.identity.to_string(), MASK_ID);
            assert_eq!(anchor.storage_sha256.to_string(), MASK_STORAGE);
            let text = serde_json::to_string(&report).unwrap();
            assert!(!text.contains("metadata/"));
            assert!(!text.contains("originals/"));
            let decoded: VaultAttestationReport = serde_json::from_str(&text).unwrap();
            assert_eq!(decoded, report);
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn saved_attestation_reopens_exact_pins_and_refuses_a_changed_document() {
            let (root, revision, id) = attestation_vault(true);
            let mut library = Library::new(&root).unwrap();
            let report = execute_report(&mut library, "demo", &id, &revision);
            let saved = |report: &VaultAttestationReport| LibraryRequest::SavedAttestations {
                asset_id: vault_asset_id(&report.asset_id),
                card_id: report.asset_id.clone(),
                pack: report.pack_id.clone(),
                pack_revision: report.pack_revision.clone(),
                model_sha256: report.model_sha256.unwrap(),
                details_sha256: report.details_sha256,
                sidecar_sha256: report.sidecar_sha256.unwrap(),
                contract_revision: report.contract_revision.clone(),
            };
            let LibraryResponse::Attestations { attestations } =
                library.execute(saved(&report)).unwrap()
            else {
                panic!("saved attestation report expected")
            };
            assert_eq!(attestations, report);

            let pack = root.join(PACK_DIR);
            let mut details: Value =
                serde_json::from_slice(&fs::read(pack.join("details.v1.json")).unwrap()).unwrap();
            let profiles: Value =
                serde_json::from_slice(&fs::read(pack.join("profiles.v1.json")).unwrap()).unwrap();
            let mut changed = sidecar(&id);
            changed["attestations"][0]["sources"]["exr"]["vault_path"] =
                Value::String("originals/test/mask-copy.exr".into());
            write_sidecar_and_repin(&root, &mut details, &profiles, &changed);
            let error = library.execute(saved(&report)).unwrap_err();
            assert!(error.contains("pins divergents"), "{error}");

            let mut wrong = saved(&report);
            let LibraryRequest::SavedAttestations { model_sha256, .. } = &mut wrong else {
                panic!("saved request")
            };
            *model_sha256 = forge_core::bytes_sha256(b"another");
            assert!(
                library
                    .execute(wrong)
                    .unwrap_err()
                    .contains("pins de modèle divergents")
            );
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn saved_attestation_refuses_card_or_pack_substitution() {
            let (root, revision, id) = attestation_vault(true);
            let mut library = Library::new(&root).unwrap();
            let report = execute_report(&mut library, "demo", &id, &revision);
            let request = |card: &str, pack: &str| LibraryRequest::SavedAttestations {
                asset_id: vault_asset_id(card),
                card_id: card.to_owned(),
                pack: pack.to_owned(),
                pack_revision: report.pack_revision.clone(),
                model_sha256: report.model_sha256.unwrap(),
                details_sha256: report.details_sha256,
                sidecar_sha256: report.sidecar_sha256.unwrap(),
                contract_revision: report.contract_revision.clone(),
            };
            assert!(
                library
                    .execute(request(&id, "other"))
                    .unwrap_err()
                    .contains("pins de carte divergents")
            );
            assert!(
                library
                    .execute(request("demo.other-card", "demo"))
                    .unwrap_err()
                    .contains("inconnue")
            );
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn stale_page_revision_and_foreign_pack_are_refused() {
            let (root, revision, id) = attestation_vault(true);
            let mut library = Library::new(&root).unwrap();
            let stale = "00".repeat(32);
            assert!(
                library
                    .execute(request("demo", &id, &stale))
                    .unwrap_err()
                    .contains("révision périmée")
            );
            assert!(
                library
                    .execute(request("other", &id, &revision))
                    .unwrap_err()
                    .contains("différent de la fiche")
            );
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn pointer_outside_the_pinned_pack_revision_is_refused() {
            let (root, _revision, id) = attestation_vault(true);
            let pack = root.join(PACK_DIR);
            let mut details: Value =
                serde_json::from_slice(&fs::read(pack.join("details.v1.json")).unwrap()).unwrap();
            let profiles: Value =
                serde_json::from_slice(&fs::read(pack.join("profiles.v1.json")).unwrap()).unwrap();
            details["assets"][0]["derived_texture_attestations"]["path"] =
                Value::String("metadata/rev/demo/two/attestations.json".into());
            let revision = repin_vault(&root, &details, &profiles);
            let mut library = Library::new(&root).unwrap();
            let error = library
                .execute(request("demo", &id, &revision))
                .unwrap_err();
            assert!(
                error.contains("pointer leaves the pinned pack revision"),
                "{error}"
            );
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn tampered_sidecar_bytes_are_refused_by_the_card_pin() {
            let (root, _revision, id) = attestation_vault(true);
            let sidecar = root.join(PACK_DIR).join("attestations.json");
            let mut bytes = fs::read(&sidecar).unwrap();
            bytes.push(b' ');
            fs::write(&sidecar, bytes).unwrap();
            let mut library = Library::new(&root).unwrap();
            let revision = fixture_revision(&root);
            let error = library
                .execute(request("demo", &id, &revision))
                .unwrap_err();
            assert!(
                error.contains("sidecar differs from the card pin"),
                "{error}"
            );
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn foreign_contract_revision_is_refused_after_a_full_repin() {
            let (root, _revision, id) = attestation_vault(true);
            let pack = root.join(PACK_DIR);
            let mut details: Value =
                serde_json::from_slice(&fs::read(pack.join("details.v1.json")).unwrap()).unwrap();
            let profiles: Value =
                serde_json::from_slice(&fs::read(pack.join("profiles.v1.json")).unwrap()).unwrap();
            let mut sidecar: Value =
                serde_json::from_slice(&fs::read(pack.join("attestations.json")).unwrap()).unwrap();
            sidecar["contract_pins"]["contract_revision"] =
                Value::String("openrpg.derived-texture-contract.v0".into());
            let revision = write_sidecar_and_repin(&root, &mut details, &profiles, &sidecar);
            let mut library = Library::new(&root).unwrap();
            let error = library
                .execute(request("demo", &id, &revision))
                .unwrap_err();
            assert!(
                error.contains("contract revision differs from the host expectation"),
                "{error}"
            );
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn concurrent_registry_swap_is_refused_after_the_projection() {
            let (root, revision, id) = attestation_vault(true);
            let mut library = Library::new(&root).unwrap();
            library.before_reply_hook = Some(bump_registry);
            let error = library
                .execute(request("demo", &id, &revision))
                .unwrap_err();
            assert!(error.contains("registre modifié"), "{error}");
            fs::remove_dir_all(&root).unwrap();
        }

        fn fixture_revision(root: &Path) -> String {
            let raw = fs::read(root.join("metadata/asset-import-registry.v1.json")).unwrap();
            snapshot_revision(&raw, None)
        }
    }
}

#[cfg(test)]
mod model_headroom_tests {
    use super::*;
    #[test]
    fn model_reader_reserves_packet_headroom_and_refuses_oversized_or_non_regular_files() {
        let root =
            std::env::temp_dir().join(format!("forge-model-headroom-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("body.bin");
        fs::write(&path, b"original-body").unwrap();
        let (body, _) = read_model_limited(&root, &path, 13).unwrap();
        assert_eq!(body, b"original-body");
        assert!(
            body.capacity() >= body.len() + crate::asset_library_model_wire::MODEL_HEADER_HEADROOM
        );
        let pointer = body.as_ptr();
        let id = "headroom-model".to_owned();
        let model = LibraryModel {
            asset_id: vault_asset_id(&id),
            sha256: forge_core::bytes_sha256(&body),
            id,
            bytes: body,
        };
        let packet = crate::asset_library_model_wire::encode(model).unwrap();
        assert_eq!(packet.as_ptr(), pointer);
        assert!(read_model_limited(&root, &path, 12).is_err());
        assert!(read_model_limited(&root, &root, 13).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&root).unwrap();
    }
}
