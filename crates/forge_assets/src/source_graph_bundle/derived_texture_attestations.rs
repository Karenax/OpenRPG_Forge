//! Read-only admission of Vault-pinned derived-texture attestations.
//!
//! This module is the shared domain reader for the published attestation
//! sidecar carried by the Vault registry. It performs no I/O: the host reads
//! the registry, the pinned details document and, only when a card carries a
//! pointer, the pinned sidecar, then supplies those exact bytes here. A GLB, a
//! material or a native capture is never an input, so an anchor can never be
//! inferred from the asset being checked.
//!
//! The trust root is the host-supplied registry SHA-256 pin. From there the
//! reader follows the registry pack entry, the pinned `details.v1.json`, the
//! exact asset card, the card-scoped sidecar pointer and the pinned sidecar.
//! The sidecar authenticates anchors but never itself: its asset binding,
//! contract pins, versions, paths, hashes, bindings and recomputed identities
//! are all checked against host expectations.
//!
//! Absence is preserved. A missing card or a card without an attestation
//! pointer returns [`VaultAttestationAdmission::Absent`] without reading a
//! sidecar and without any fallback, including same-name cards with another
//! source GUID.
//!
//! The returned [`VaultTrustedAnchor`] values are exactly the product types
//! consumed by `verify_trusted_identity(views, anchor)`. This reader verifies
//! identities, geometry, mip counts, samplers, channel maps and declarations;
//! it does not read storage bytes, so it does not replace the final
//! `verify_trusted_identity` check. Nothing here qualifies an asset, a render,
//! a licence or a GPU result.
use super::SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION;
use super::derived_mask_texture::{
    MASK_BC6H_RGBA16_FLOAT_OPERATION, MASK_TEXTURE_SCHEMA_VERSION, MaskTrustedIdentityAnchor,
};
use super::derived_texture::{
    NORMAL_PAIR_RGBA8_OPERATION, NormalPairChannelMap, NormalPairSampler, NormalPairSourceRole,
    NormalPairTrustedIdentityAnchor,
};
use super::derived_texture_bindings::{
    DERIVED_TEXTURE_BINDING_SCHEMA_VERSION, DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR,
    DerivedTextureBinding, DerivedTextureBindingError, DerivedTextureBindings,
    DerivedTextureFamily,
};
use forge_core::{ContentHash, bytes_sha256};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use thiserror::Error;

/// Canonical Vault-relative path of the registry the host pins.
pub const VAULT_ATTESTATION_REGISTRY_PATH: &str = "metadata/asset-import-registry.v1.json";
/// Published sidecar schema tag.
pub const PUBLISHED_DERIVED_ATTESTATION_SCHEMA: &str =
    "openrpg.vault.derived-texture-attestations.v1";
/// Published sidecar schema version.
pub const PUBLISHED_DERIVED_ATTESTATION_SCHEMA_VERSION: u32 = 1;
/// Card-scoped pointer schema version.
pub const DERIVED_ATTESTATION_POINTER_SCHEMA_VERSION: u32 = 1;

const PUBLISHED_STATUS: &str = "active";
const WORKSPACE_PINNED: &str = "workspace_pinned";
const NORMAL_PAIR_TYPE: &str = "DerivedTexture::NormalPairRgba8";
const MASK_TYPE: &str = "DerivedMaskTexture::MaskBc6hRgba16Float";
const NORMAL_PAIR_STORAGE_KIND: &str = "vault_concatenated_rgba8_mips";
const MASK_STORAGE_KIND: &str = "vault_concatenated_rgba16f_mips";
const NORMAL_PAIR_IDENTITY_DOMAIN: &[u8] = b"openrpg.derived-texture.identity.v1\0";
const MASK_IDENTITY_DOMAIN: &[u8] = b"openrpg.attested-mask-texture.identity.v1\0";

const MAX_REGISTRY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DETAILS_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SIDECAR_BYTES: u64 = 1024 * 1024;
const MAX_CARDS: usize = 100_000;
const MAX_ATTESTATIONS: usize = 64;
const MAX_SLOT: u32 = 1_023;
const MAX_IDENTIFIER: usize = 512;
const MAX_LABEL: usize = 128;
const MAX_UV: usize = 32;
const MAX_VAULT_PATH: usize = 4_096;
const MAX_CONTRACT_REVISION: usize = 128;
const MAX_TEXTURE_DIMENSION: u32 = 16_384;
const MAX_TEXTURE_MIPS: u32 = 32;
const MAX_PAIR_STORAGE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_MASK_STORAGE_BYTES: u64 = 3 * 1024 * 1024 * 1024;

/// Host-supplied request. It contains catalog identity and a registry pin,
/// never a filesystem path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultAttestationRequest {
    /// Registry pack identifier.
    pub pack: String,
    /// Exact `details.v1.json` asset card identifier.
    pub id: String,
    /// SHA-256 of the exact registry bytes held by the host. The `WebView` never
    /// supplies this value or a path.
    pub registry_sha256: ContentHash,
}

/// One module expected by the host contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultContractModule {
    /// Repository-relative module path.
    pub path: String,
    /// SHA-256 of the exact tracked module bytes.
    pub sha256: ContentHash,
}

/// Host expectation of the tracked contract. A sidecar can never choose its
/// own contract identity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultAttestationContract {
    /// Tracked contract revision.
    pub revision: String,
    /// Schema 8 material version.
    pub material_schema_version: u32,
    /// Derived normal-pair schema version (1 or 2).
    pub derived_texture_schema_version: u32,
    /// Derived mask schema version (1).
    pub derived_mask_schema_version: u32,
    /// Binding declaration schema version (1 or 2).
    pub binding_schema_version: u32,
    /// Derived normal-pair module pin.
    pub derived_texture: VaultContractModule,
    /// Derived mask module pin.
    pub derived_mask: VaultContractModule,
    /// Binding declaration module pin.
    pub derived_texture_bindings: VaultContractModule,
    /// Source-graph bundle module pin.
    pub source_graph_bundle: VaultContractModule,
}

/// Why a card exposes no admitted anchors.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultAttestationAbsenceReason {
    /// No asset card matches the requested identifier.
    NoAssetCard,
    /// The asset card carries no attestation pointer.
    NoAttestationPointer,
}

/// Honest absence: no anchor exists for this request.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct VaultAttestationAbsence {
    /// Why the card exposes nothing.
    pub reason: VaultAttestationAbsenceReason,
    /// SHA-256 of the pinned details document that was inspected.
    pub details_sha256: ContentHash,
}

/// Admission result. `Absent` is not an error and carries no fallback.
#[derive(Clone, Debug, PartialEq)]
pub enum VaultAttestationAdmission {
    /// The pinned card exposes no attestation.
    Absent(VaultAttestationAbsence),
    /// The sidecar was pinned and every declaration was admitted.
    Present(VaultAttestedAnchors),
}

/// Admission state. It says only that the registry pin was followed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultAttestationState {
    /// Anchors were authenticated by the host registry pin.
    AttestedByRegistryPin,
}

/// Qualification state. Admission never qualifies an asset.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultAttestationQualification {
    /// No asset, render or GPU qualification is granted.
    NotQualified,
}

/// One admitted anchor, still without paths or storage bytes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct VaultAttestedAnchor {
    /// Authored material slot, not a GPU binding number.
    pub slot: usize,
    /// Derived family.
    pub family: DerivedTextureFamily,
    /// Zero-based index in the family's record vector.
    pub record_index: usize,
    /// Recomputed canonical identity.
    pub identity: ContentHash,
    /// Product anchor consumed by `verify_trusted_identity`.
    pub anchor: VaultTrustedAnchor,
}

/// Product anchor selected by family.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum VaultTrustedAnchor {
    /// Attested normal-pair anchor.
    NormalPair(NormalPairTrustedIdentityAnchor),
    /// Attested mask anchor.
    Mask(MaskTrustedIdentityAnchor),
}

/// Admitted sidecar projection. It contains no filesystem path and no byte.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct VaultAttestedAnchors {
    /// Exact asset card identifier.
    pub asset_id: String,
    /// Registry pack identifier.
    pub pack_id: String,
    /// Host registry pin that authenticated the chain.
    pub registry_sha256: ContentHash,
    /// SHA-256 of the pinned details document.
    pub details_sha256: ContentHash,
    /// SHA-256 of the pinned sidecar.
    pub sidecar_sha256: ContentHash,
    /// Tracked contract revision.
    pub contract_revision: String,
    /// Admission state.
    pub state: VaultAttestationState,
    /// Qualification state.
    pub qualification: VaultAttestationQualification,
    /// Product binding declaration carried by the sidecar.
    pub bindings: DerivedTextureBindings,
    /// Admitted anchors, in sidecar order.
    pub entries: Vec<VaultAttestedAnchor>,
}

/// Typed refusal for Vault attestation admission.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum VaultAttestationError {
    /// A document exceeds its admitted bound.
    #[error("a Vault document exceeds its admitted bound")]
    Limit,
    /// A document is not valid JSON.
    #[error("a Vault document is not valid JSON: {0}")]
    Json(String),
    /// The host could not read a pinned document.
    #[error("the host could not read a pinned Vault document: {0}")]
    Read(String),
    /// The registry bytes differ from the host pin.
    #[error("the registry revision differs from the host pin")]
    RegistryPin,
    /// The registry is not the admitted shape.
    #[error("the registry document is not the admitted shape")]
    RegistryShape,
    /// The requested pack is absent.
    #[error("the requested pack is absent from the pinned registry")]
    PackMissing,
    /// The pack entry is not the admitted shape.
    #[error("the pack entry is not the admitted shape")]
    PackShape,
    /// The details document differs from the registry pin.
    #[error("the details document differs from the registry pin")]
    DetailsPin,
    /// The details document is not the admitted shape.
    #[error("the details document is not the admitted shape")]
    DetailsShape,
    /// Two asset cards declare the same identifier.
    #[error("the requested asset card is duplicated in the pinned details")]
    CardAmbiguous,
    /// The card does not bind the requested source identity.
    #[error("the card does not bind the requested source identity")]
    CardBinding,
    /// The pointer is not the admitted shape.
    #[error("the derived-attestation pointer is not the admitted shape")]
    PointerShape,
    /// The pointer leaves the pinned pack revision.
    #[error("the derived-attestation pointer leaves the pinned pack revision")]
    PointerPath,
    /// The sidecar differs from the card pin.
    #[error("the sidecar differs from the card pin")]
    SidecarPin,
    /// A private proposal cannot be admitted.
    #[error("a private or unpublished proposal cannot be admitted")]
    Unpublished,
    /// The sidecar is not the admitted published shape.
    #[error("the sidecar is not the admitted published shape")]
    SidecarShape,
    /// The sidecar schema or status is not admitted.
    #[error("the sidecar schema or status is not admitted")]
    Schema,
    /// The sidecar is bound to another pack, card or source GUID.
    #[error("the sidecar is bound to another pack, card or source GUID")]
    AssetBinding,
    /// The contract revision differs from the host expectation.
    #[error("the contract revision differs from the host expectation")]
    ContractRevision,
    /// A contract module path differs from the host expectation.
    #[error("a contract module path differs from the host expectation")]
    ContractPath,
    /// A contract module hash differs from the host expectation.
    #[error("a contract module hash differs from the host expectation")]
    ContractHash,
    /// A contract module is not pinned to the workspace snapshot.
    #[error("a contract module is not pinned to the workspace snapshot")]
    ContractTracking,
    /// A contract schema version differs from the host expectation.
    #[error("a contract schema version differs from the host expectation")]
    ContractSchema,
    /// The binding declaration is refused by the product contract.
    #[error("the binding declaration is refused: {0}")]
    Binding(#[from] DerivedTextureBindingError),
    /// The binding declaration and the attestations do not match.
    #[error("the binding declaration and the attestations do not match")]
    Bindings,
    /// Two attestations or bindings declare the same authored slot.
    #[error("two attestations declare the same authored slot")]
    DuplicateSlot,
    /// Two attestations declare the same record.
    #[error("two attestations declare the same record")]
    DuplicateRecord,
    /// Two attestations declare the same identity.
    #[error("two attestations declare the same identity")]
    DuplicateIdentity,
    /// An attestation family, type or operation is inconsistent.
    #[error("an attestation family, type or operation is inconsistent")]
    AttestationFamily,
    /// An attestation field set is inconsistent with its family.
    #[error("an attestation field set is inconsistent with its family")]
    AttestationFields,
    /// An anchor field set or value is inconsistent.
    #[error("an anchor field set or value is inconsistent")]
    AnchorShape,
    /// An anchor field value differs from its attestation.
    #[error("an anchor field value differs from its attestation")]
    AnchorFields,
    /// An anchor identity differs from its recomputation.
    #[error("an anchor identity differs from its recomputation")]
    Identity,
    /// An attestation geometry is not an admitted power-of-two chain.
    #[error("an attestation geometry is not an admitted power-of-two chain")]
    Geometry,
    /// An attestation mip count differs from its geometry.
    #[error("an attestation mip count differs from its declared geometry")]
    MipCount,
    /// The sampler is not the pinned declaration.
    #[error("the sampler is not the pinned declaration")]
    Sampler,
    /// The channel map is not the layout admitted by its schema version.
    #[error("the channel map is not the layout admitted by its schema version")]
    ChannelMap,
    /// The storage kind is not an admitted published kind.
    #[error("the storage kind is not an admitted published kind")]
    StorageKind,
    /// The storage byte count differs from its declared chain.
    #[error("the storage byte count differs from its declared chain")]
    StorageBytes,
    /// A source path is not a confined `originals/` provenance path.
    #[error("a source path is not a confined Vault-relative provenance path")]
    SourcePath,
    /// A path leaves its admitted root.
    #[error("a path leaves its admitted root")]
    PathEscape,
    /// A Studio identifier contains a refused separator or control character.
    #[error("a Studio identifier contains a refused separator or control character")]
    Identifier,
}

/// Read the published sidecar pinned by a Vault asset card.
///
/// The module performs no filesystem access. `registry_bytes` and
/// `details_bytes` are the exact bytes the host read from its pinned Vault
/// snapshot. `read_sidecar` is called at most once, with the already confined
/// pointer path, and only when the card actually carries a pointer; the host
/// must still enforce its own Vault-root confinement and refuse symlinks.
///
/// A missing card or a card without a pointer returns
/// [`VaultAttestationAdmission::Absent`]. Every other divergence is a typed
/// refusal; a malformed pin is never downgraded to absence. A GLB, material or
/// capture byte is never accepted as an anchor source.
pub fn read_vault_derived_attestations<F>(
    registry_bytes: &[u8],
    details_bytes: &[u8],
    request: &VaultAttestationRequest,
    contract: &VaultAttestationContract,
    read_sidecar: F,
) -> Result<VaultAttestationAdmission, VaultAttestationError>
where
    F: FnOnce(&str) -> Result<Vec<u8>, VaultAttestationError>,
{
    validate_identifier(&request.pack)?;
    validate_identifier(&request.id)?;
    validate_contract(contract)?;
    check_limit(registry_bytes.len(), MAX_REGISTRY_BYTES)?;
    check_limit(details_bytes.len(), MAX_DETAILS_BYTES)?;
    if bytes_sha256(registry_bytes) != request.registry_sha256 {
        return Err(VaultAttestationError::RegistryPin);
    }

    let registry: Value = parse_json(registry_bytes)?;
    let pack = pinned_pack(&registry, &request.pack)?;

    let details_sha256 = bytes_sha256(details_bytes);
    if details_sha256 != pack.details_sha256 {
        return Err(VaultAttestationError::DetailsPin);
    }
    let details: Value = parse_json(details_bytes)?;
    let Some(card) = find_asset_card(&details, &request.pack, &request.id)? else {
        return Ok(VaultAttestationAdmission::Absent(VaultAttestationAbsence {
            reason: VaultAttestationAbsenceReason::NoAssetCard,
            details_sha256,
        }));
    };
    let Some(pointer_value) = card.get("derived_texture_attestations") else {
        return Ok(VaultAttestationAdmission::Absent(VaultAttestationAbsence {
            reason: VaultAttestationAbsenceReason::NoAttestationPointer,
            details_sha256,
        }));
    };
    let pointer: AttestationPointer = serde_json::from_value(pointer_value.clone())
        .map_err(|_| VaultAttestationError::PointerShape)?;
    if pointer.schema_version != DERIVED_ATTESTATION_POINTER_SCHEMA_VERSION {
        return Err(VaultAttestationError::PointerShape);
    }
    let revision_prefix = format!("{}/", pack.path);
    if !pointer.path.starts_with(&revision_prefix) || pointer.path.len() <= revision_prefix.len() {
        return Err(VaultAttestationError::PointerPath);
    }
    validate_vault_relative(&pointer.path)?;
    let model_sha256 = card
        .get("model_sha256")
        .and_then(Value::as_str)
        .and_then(parse_hash)
        .ok_or(VaultAttestationError::CardBinding)?;
    let source_guid = source_guid_from_card(card)?;

    let sidecar_bytes = read_sidecar(&pointer.path)?;
    check_limit(sidecar_bytes.len(), MAX_SIDECAR_BYTES)?;
    let sidecar_sha256 = bytes_sha256(&sidecar_bytes);
    if sidecar_sha256 != pointer.sha256 {
        return Err(VaultAttestationError::SidecarPin);
    }
    let sidecar_value: Value = parse_json(&sidecar_bytes)?;
    if is_private_sidecar(&sidecar_value) {
        return Err(VaultAttestationError::Unpublished);
    }
    let sidecar: Sidecar =
        serde_json::from_value(sidecar_value).map_err(|_| VaultAttestationError::SidecarShape)?;
    let entries = sidecar.validate(
        &request.pack,
        &request.id,
        &source_guid,
        model_sha256,
        contract,
    )?;
    let bindings = sidecar.bindings.into_product();

    Ok(VaultAttestationAdmission::Present(VaultAttestedAnchors {
        asset_id: request.id.clone(),
        pack_id: request.pack.clone(),
        registry_sha256: request.registry_sha256,
        details_sha256,
        sidecar_sha256,
        contract_revision: contract.revision.clone(),
        state: VaultAttestationState::AttestedByRegistryPin,
        qualification: VaultAttestationQualification::NotQualified,
        bindings,
        entries,
    }))
}

struct PinnedPack<'a> {
    path: &'a str,
    details_sha256: ContentHash,
}

fn pinned_pack<'a>(
    registry: &'a Value,
    pack_id: &str,
) -> Result<PinnedPack<'a>, VaultAttestationError> {
    if registry.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(VaultAttestationError::RegistryShape);
    }
    let packs = registry
        .get("packs")
        .and_then(Value::as_object)
        .ok_or(VaultAttestationError::RegistryShape)?;
    let pack = packs
        .get(pack_id)
        .ok_or(VaultAttestationError::PackMissing)?
        .as_object()
        .ok_or(VaultAttestationError::PackShape)?;
    let files = pack
        .get("files")
        .and_then(Value::as_object)
        .ok_or(VaultAttestationError::PackShape)?;
    let details_sha256 = hash_from_value(
        files.get("details.v1.json"),
        VaultAttestationError::PackShape,
    )?;
    let path = pack
        .get("path")
        .and_then(Value::as_str)
        .ok_or(VaultAttestationError::PackShape)?;
    let revision = pack
        .get("revision")
        .and_then(Value::as_str)
        .ok_or(VaultAttestationError::PackShape)?;
    if !is_content_hash(revision) {
        return Err(VaultAttestationError::PackShape);
    }
    let expected = format!("metadata/asset-import-revisions/{pack_id}/{revision}");
    if path != expected.as_str() {
        return Err(VaultAttestationError::PackShape);
    }
    Ok(PinnedPack {
        path,
        details_sha256,
    })
}

fn find_asset_card<'a>(
    details: &'a Value,
    pack_id: &str,
    id: &str,
) -> Result<Option<&'a Value>, VaultAttestationError> {
    if details.get("pack_id").and_then(Value::as_str) != Some(pack_id) {
        return Err(VaultAttestationError::DetailsShape);
    }
    let cards = details
        .get("assets")
        .and_then(Value::as_array)
        .ok_or(VaultAttestationError::DetailsShape)?;
    if cards.len() > MAX_CARDS {
        return Err(VaultAttestationError::Limit);
    }
    let mut found: Option<&Value> = None;
    for card in cards {
        if card.get("id").and_then(Value::as_str) == Some(id) {
            if found.is_some() {
                return Err(VaultAttestationError::CardAmbiguous);
            }
            found = Some(card);
        }
    }
    Ok(found)
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct AttestationPointer {
    schema_version: u32,
    path: String,
    sha256: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    schema: String,
    schema_version: u32,
    status: String,
    asset: Asset,
    contract_pins: ContractPins,
    bindings: WireBindings,
    attestations: Vec<Attestation>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    pack_id: String,
    source_guid: String,
    active_asset_card: ActiveAssetCard,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActiveAssetCard {
    state: String,
    vault_asset_id: String,
    model_sha256: ContentHash,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ContractPins {
    contract_revision: String,
    material_schema_version: u32,
    derived_texture_schema_version: u32,
    derived_mask_schema_version: u32,
    binding_schema_version: u32,
    derived_texture_module: ModulePin,
    derived_mask_module: ModulePin,
    derived_texture_bindings_module: ModulePin,
    source_graph_bundle_module: ModulePin,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModulePin {
    path: String,
    sha256: ContentHash,
    tracking: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireBindings {
    schema_version: u32,
    material_schema_version: u32,
    entries: Vec<DerivedTextureBinding>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Attestation {
    family: DerivedTextureFamily,
    record_index: u32,
    slot: u32,
    role: String,
    uv: String,
    record: Record,
    anchor: Value,
    sources: Value,
    #[serde(default)]
    decode_receipt: Option<DecodeReceipt>,
    storage: Storage,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    schema_version: u32,
    operation: String,
    width: u32,
    height: u32,
    mip_count: u32,
    identity: ContentHash,
    #[serde(default)]
    channel_map: Option<NormalPairChannelMap>,
    #[serde(default)]
    sampler: Option<NormalPairSampler>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Storage {
    kind: String,
    bytes: u64,
    sha256: ContentHash,
    mip_sha256: Vec<ContentHash>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceFile {
    sha256: ContentHash,
    vault_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairCapture {
    chain_sha256: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairSource {
    role: NormalPairSourceRole,
    texture_guid: String,
    png: SourceFile,
    source_meta: SourceFile,
    capture: PairCapture,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaskSources {
    exr: SourceFile,
    source_meta: SourceFile,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct DecodeReceipt {
    sha256: ContentHash,
}

impl Sidecar {
    fn validate(
        &self,
        request_pack: &str,
        request_id: &str,
        source_guid: &str,
        model_sha256: ContentHash,
        contract: &VaultAttestationContract,
    ) -> Result<Vec<VaultAttestedAnchor>, VaultAttestationError> {
        if self.schema != PUBLISHED_DERIVED_ATTESTATION_SCHEMA
            || self.schema_version != PUBLISHED_DERIVED_ATTESTATION_SCHEMA_VERSION
            || self.status != PUBLISHED_STATUS
        {
            return Err(VaultAttestationError::Schema);
        }
        if self.asset.pack_id != request_pack
            || self.asset.source_guid != source_guid
            || self.asset.active_asset_card.state != "present"
            || self.asset.active_asset_card.vault_asset_id != request_id
            || self.asset.active_asset_card.model_sha256 != model_sha256
        {
            return Err(VaultAttestationError::AssetBinding);
        }
        self.contract_pins.validate(contract)?;
        if self.bindings.material_schema_version != contract.material_schema_version
            || self.bindings.schema_version != contract.binding_schema_version
        {
            return Err(VaultAttestationError::ContractSchema);
        }
        if self.attestations.is_empty() || self.attestations.len() > MAX_ATTESTATIONS {
            return Err(VaultAttestationError::Limit);
        }
        let pair_records = self
            .attestations
            .iter()
            .filter(|attestation| attestation.family == DerivedTextureFamily::NormalPair)
            .count();
        let mask_records = self.attestations.len() - pair_records;
        let bindings = self.bindings.as_product();
        let slot_capacity =
            usize::try_from(MAX_SLOT).map_err(|_| VaultAttestationError::Limit)? + 1;
        bindings.validate(
            contract.material_schema_version,
            slot_capacity,
            pair_records,
            mask_records,
        )?;
        if bindings.entries.len() != self.attestations.len() {
            return Err(VaultAttestationError::Bindings);
        }
        let mut slots = BTreeSet::new();
        let mut records = BTreeSet::new();
        let mut identities = BTreeSet::new();
        let mut entries = Vec::with_capacity(self.attestations.len());
        for attestation in &self.attestations {
            let entry = attestation.validate(contract)?;
            if !slots.insert(entry.slot) {
                return Err(VaultAttestationError::DuplicateSlot);
            }
            if !records.insert((entry.family, entry.record_index)) {
                return Err(VaultAttestationError::DuplicateRecord);
            }
            if !identities.insert(entry.identity) {
                return Err(VaultAttestationError::DuplicateIdentity);
            }
            entries.push(entry);
        }
        for binding in &bindings.entries {
            if !entries.iter().any(|entry| {
                entry.slot == binding.slot
                    && entry.family == binding.family
                    && entry.record_index == binding.record_index
            }) {
                return Err(VaultAttestationError::Bindings);
            }
        }
        Ok(entries)
    }
}

impl ContractPins {
    fn validate(&self, contract: &VaultAttestationContract) -> Result<(), VaultAttestationError> {
        if self.contract_revision != contract.revision {
            return Err(VaultAttestationError::ContractRevision);
        }
        if self.material_schema_version != contract.material_schema_version
            || self.derived_texture_schema_version != contract.derived_texture_schema_version
            || self.derived_mask_schema_version != contract.derived_mask_schema_version
            || self.binding_schema_version != contract.binding_schema_version
        {
            return Err(VaultAttestationError::ContractSchema);
        }
        self.derived_texture_module
            .validate(&contract.derived_texture)?;
        self.derived_mask_module.validate(&contract.derived_mask)?;
        self.derived_texture_bindings_module
            .validate(&contract.derived_texture_bindings)?;
        self.source_graph_bundle_module
            .validate(&contract.source_graph_bundle)
    }
}

impl ModulePin {
    fn validate(&self, expected: &VaultContractModule) -> Result<(), VaultAttestationError> {
        if self.tracking != WORKSPACE_PINNED {
            return Err(VaultAttestationError::ContractTracking);
        }
        if self.path != expected.path {
            return Err(VaultAttestationError::ContractPath);
        }
        if self.sha256 != expected.sha256 {
            return Err(VaultAttestationError::ContractHash);
        }
        Ok(())
    }
}

impl WireBindings {
    fn as_product(&self) -> DerivedTextureBindings {
        DerivedTextureBindings {
            schema_version: self.schema_version,
            entries: self.entries.clone(),
        }
    }

    fn into_product(self) -> DerivedTextureBindings {
        DerivedTextureBindings {
            schema_version: self.schema_version,
            entries: self.entries,
        }
    }
}

impl Attestation {
    fn validate(
        &self,
        contract: &VaultAttestationContract,
    ) -> Result<VaultAttestedAnchor, VaultAttestationError> {
        if self.role.is_empty()
            || self.role.len() > MAX_LABEL
            || self.uv.is_empty()
            || self.uv.len() > MAX_UV
        {
            return Err(VaultAttestationError::AttestationFields);
        }
        let expected_schema = match self.family {
            DerivedTextureFamily::NormalPair => contract.derived_texture_schema_version,
            DerivedTextureFamily::Mask => contract.derived_mask_schema_version,
        };
        if self.record.schema_version != expected_schema {
            return Err(VaultAttestationError::AttestationFamily);
        }
        let slot = usize::try_from(self.slot).map_err(|_| VaultAttestationError::Limit)?;
        if self.slot > MAX_SLOT {
            return Err(VaultAttestationError::Bindings);
        }
        let record_index =
            usize::try_from(self.record_index).map_err(|_| VaultAttestationError::Limit)?;
        let anchor = match self.family {
            DerivedTextureFamily::NormalPair => VaultTrustedAnchor::NormalPair(
                serde_json::from_value(self.anchor.clone())
                    .map_err(|_| VaultAttestationError::AnchorShape)?,
            ),
            DerivedTextureFamily::Mask => VaultTrustedAnchor::Mask(
                serde_json::from_value(self.anchor.clone())
                    .map_err(|_| VaultAttestationError::AnchorShape)?,
            ),
        };
        let (anchor_identity, width, height, mip_count, storage_sha256) = match &anchor {
            VaultTrustedAnchor::NormalPair(anchor) => (
                anchor.identity,
                anchor.width,
                anchor.height,
                anchor.mip_count,
                anchor.storage_sha256,
            ),
            VaultTrustedAnchor::Mask(anchor) => (
                anchor.identity,
                anchor.width,
                anchor.height,
                anchor.mip_count,
                anchor.storage_sha256,
            ),
        };
        if self.record.width != width
            || self.record.height != height
            || self.record.mip_count != mip_count
            || self.storage.sha256 != storage_sha256
        {
            return Err(VaultAttestationError::AnchorFields);
        }
        let bytes_per_texel = match self.family {
            DerivedTextureFamily::NormalPair => 4_u64,
            DerivedTextureFamily::Mask => 8_u64,
        };
        let expected_bytes = expected_chain_bytes(
            self.record.width,
            self.record.height,
            self.record.mip_count,
            bytes_per_texel,
        )?;
        if self.storage.bytes != expected_bytes {
            return Err(VaultAttestationError::StorageBytes);
        }
        let limit = match self.family {
            DerivedTextureFamily::NormalPair => MAX_PAIR_STORAGE_BYTES,
            DerivedTextureFamily::Mask => MAX_MASK_STORAGE_BYTES,
        };
        if self.storage.bytes > limit {
            return Err(VaultAttestationError::Limit);
        }
        let expected_mips =
            usize::try_from(self.record.mip_count).map_err(|_| VaultAttestationError::Limit)?;
        if self.storage.mip_sha256.len() != expected_mips {
            return Err(VaultAttestationError::MipCount);
        }
        let identity = match (&anchor, self.family) {
            (VaultTrustedAnchor::NormalPair(anchor), DerivedTextureFamily::NormalPair) => {
                self.validate_normal_pair(anchor)?
            }
            (VaultTrustedAnchor::Mask(anchor), DerivedTextureFamily::Mask) => {
                self.validate_mask(anchor)?
            }
            _ => return Err(VaultAttestationError::AttestationFamily),
        };
        if identity != self.record.identity || identity != anchor_identity {
            return Err(VaultAttestationError::Identity);
        }
        Ok(VaultAttestedAnchor {
            slot,
            family: self.family,
            record_index,
            identity,
            anchor,
        })
    }

    fn validate_normal_pair(
        &self,
        anchor: &NormalPairTrustedIdentityAnchor,
    ) -> Result<ContentHash, VaultAttestationError> {
        if self.record.kind != NORMAL_PAIR_TYPE
            || self.record.operation != NORMAL_PAIR_RGBA8_OPERATION
            || self.decode_receipt.is_some()
        {
            return Err(VaultAttestationError::AttestationFamily);
        }
        if self.storage.kind != NORMAL_PAIR_STORAGE_KIND {
            return Err(VaultAttestationError::StorageKind);
        }
        if self.record.width != self.record.height {
            return Err(VaultAttestationError::Geometry);
        }
        let channel_map = self
            .record
            .channel_map
            .ok_or(VaultAttestationError::ChannelMap)?;
        let admitted = match self.record.schema_version {
            1 => NormalPairChannelMap::ADMITTED,
            2 => NormalPairChannelMap::ADMITTED_V2,
            _ => return Err(VaultAttestationError::AttestationFamily),
        };
        if channel_map != admitted {
            return Err(VaultAttestationError::ChannelMap);
        }
        let sampler = self.record.sampler.ok_or(VaultAttestationError::Sampler)?;
        if sampler.filter_mode != NormalPairSampler::PINNED.filter_mode
            || sampler.wrap != NormalPairSampler::PINNED.wrap
            || sampler.anisotropy != NormalPairSampler::PINNED.anisotropy
            || sampler.mip_bias.to_bits() != NormalPairSampler::PINNED.mip_bias.to_bits()
        {
            return Err(VaultAttestationError::Sampler);
        }
        let sources: Vec<PairSource> = serde_json::from_value(self.sources.clone())
            .map_err(|_| VaultAttestationError::AttestationFields)?;
        if sources.len() != 2
            || sources[0].role != NormalPairSourceRole::A
            || sources[1].role != NormalPairSourceRole::B
        {
            return Err(VaultAttestationError::AttestationFields);
        }
        validate_source_file(&sources[0].png)?;
        validate_source_file(&sources[0].source_meta)?;
        validate_source_file(&sources[1].png)?;
        validate_source_file(&sources[1].source_meta)?;
        let first_guid = parse_guid(&sources[0].texture_guid)?;
        let second_guid = parse_guid(&sources[1].texture_guid)?;
        if first_guid == second_guid || sources[0].png.sha256 == sources[1].png.sha256 {
            return Err(VaultAttestationError::AttestationFields);
        }
        if anchor.schema_version != self.record.schema_version
            || anchor.source_a_png_sha256 != sources[0].png.sha256
            || anchor.source_a_meta_sha256 != sources[0].source_meta.sha256
            || anchor.source_a_capture_sha256 != sources[0].capture.chain_sha256
            || anchor.source_b_png_sha256 != sources[1].png.sha256
            || anchor.source_b_meta_sha256 != sources[1].source_meta.sha256
            || anchor.source_b_capture_sha256 != sources[1].capture.chain_sha256
        {
            return Err(VaultAttestationError::AnchorFields);
        }
        Ok(normal_pair_identity(
            &self.record,
            &sources,
            channel_map,
            sampler,
            [first_guid, second_guid],
            self.storage.sha256,
        ))
    }

    fn validate_mask(
        &self,
        anchor: &MaskTrustedIdentityAnchor,
    ) -> Result<ContentHash, VaultAttestationError> {
        if self.record.kind != MASK_TYPE
            || self.record.operation != MASK_BC6H_RGBA16_FLOAT_OPERATION
            || self.record.channel_map.is_some()
            || self.record.sampler.is_some()
            || self.record.schema_version != MASK_TEXTURE_SCHEMA_VERSION
        {
            return Err(VaultAttestationError::AttestationFamily);
        }
        if self.storage.kind != MASK_STORAGE_KIND {
            return Err(VaultAttestationError::StorageKind);
        }
        let sources: MaskSources = serde_json::from_value(self.sources.clone())
            .map_err(|_| VaultAttestationError::AttestationFields)?;
        validate_source_file(&sources.exr)?;
        validate_source_file(&sources.source_meta)?;
        let receipt = self
            .decode_receipt
            .as_ref()
            .ok_or(VaultAttestationError::AttestationFields)?;
        if anchor.exr_sha256 != sources.exr.sha256
            || anchor.source_meta_sha256 != sources.source_meta.sha256
            || anchor.decode_receipt_sha256 != receipt.sha256
        {
            return Err(VaultAttestationError::AnchorFields);
        }
        Ok(mask_identity(
            &self.record,
            sources.exr.sha256,
            sources.source_meta.sha256,
            receipt.sha256,
            self.storage.sha256,
        ))
    }
}

fn normal_pair_identity(
    record: &Record,
    sources: &[PairSource],
    channel_map: NormalPairChannelMap,
    sampler: NormalPairSampler,
    guids: [[u8; 16]; 2],
    storage_sha256: ContentHash,
) -> ContentHash {
    let mut buffer = Vec::with_capacity(512);
    buffer.extend_from_slice(NORMAL_PAIR_IDENTITY_DOMAIN);
    buffer.extend_from_slice(NORMAL_PAIR_RGBA8_OPERATION.as_bytes());
    buffer.push(0);
    buffer.extend_from_slice(&record.schema_version.to_be_bytes());
    for (guid, source) in guids.iter().zip(sources) {
        buffer.extend_from_slice(guid);
        buffer.extend_from_slice(source.png.sha256.as_bytes());
        buffer.extend_from_slice(source.source_meta.sha256.as_bytes());
        buffer.extend_from_slice(source.capture.chain_sha256.as_bytes());
    }
    for lane in [channel_map.r, channel_map.g, channel_map.b, channel_map.a] {
        buffer.push(source_role_index(lane.source));
        buffer.push(lane.channel.index());
    }
    buffer.extend_from_slice(&record.width.to_be_bytes());
    buffer.extend_from_slice(&record.height.to_be_bytes());
    buffer.extend_from_slice(&record.mip_count.to_be_bytes());
    buffer.push(sampler.filter_mode);
    buffer.extend_from_slice(&sampler.wrap);
    buffer.push(sampler.anisotropy);
    buffer.extend_from_slice(&sampler.mip_bias.to_bits().to_be_bytes());
    buffer.extend_from_slice(storage_sha256.as_bytes());
    bytes_sha256(&buffer)
}

fn mask_identity(
    record: &Record,
    exr_sha256: ContentHash,
    source_meta_sha256: ContentHash,
    decode_receipt_sha256: ContentHash,
    storage_sha256: ContentHash,
) -> ContentHash {
    let mut buffer = Vec::with_capacity(256);
    buffer.extend_from_slice(MASK_IDENTITY_DOMAIN);
    buffer.extend_from_slice(MASK_BC6H_RGBA16_FLOAT_OPERATION.as_bytes());
    buffer.push(0);
    buffer.extend_from_slice(&record.schema_version.to_be_bytes());
    buffer.extend_from_slice(exr_sha256.as_bytes());
    buffer.extend_from_slice(source_meta_sha256.as_bytes());
    buffer.extend_from_slice(decode_receipt_sha256.as_bytes());
    buffer.extend_from_slice(&record.width.to_be_bytes());
    buffer.extend_from_slice(&record.height.to_be_bytes());
    buffer.extend_from_slice(&record.mip_count.to_be_bytes());
    buffer.extend_from_slice(&8_u64.to_be_bytes());
    buffer.extend_from_slice(storage_sha256.as_bytes());
    bytes_sha256(&buffer)
}

const fn source_role_index(role: NormalPairSourceRole) -> u8 {
    match role {
        NormalPairSourceRole::A => 0,
        NormalPairSourceRole::B => 1,
    }
}

fn validate_contract(contract: &VaultAttestationContract) -> Result<(), VaultAttestationError> {
    if contract.revision.trim().is_empty()
        || contract.revision.len() > MAX_CONTRACT_REVISION
        || contract.revision.chars().any(char::is_control)
    {
        return Err(VaultAttestationError::ContractRevision);
    }
    if contract.material_schema_version != SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION
        || !matches!(contract.derived_texture_schema_version, 1 | 2)
        || contract.derived_mask_schema_version != MASK_TEXTURE_SCHEMA_VERSION
        || !matches!(
            contract.binding_schema_version,
            DERIVED_TEXTURE_BINDING_SCHEMA_VERSION
                | DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR
        )
    {
        return Err(VaultAttestationError::ContractSchema);
    }
    for module in [
        &contract.derived_texture,
        &contract.derived_mask,
        &contract.derived_texture_bindings,
        &contract.source_graph_bundle,
    ] {
        validate_vault_relative(&module.path).map_err(|_| VaultAttestationError::ContractPath)?;
    }
    Ok(())
}

fn validate_identifier(value: &str) -> Result<(), VaultAttestationError> {
    if value.trim().is_empty()
        || value.len() > MAX_IDENTIFIER
        || value.contains('/')
        || value.contains('\\')
        || value.chars().any(char::is_control)
        || value == "."
        || value == ".."
    {
        return Err(VaultAttestationError::Identifier);
    }
    Ok(())
}

fn validate_vault_relative(value: &str) -> Result<(), VaultAttestationError> {
    if value.is_empty()
        || value.len() > MAX_VAULT_PATH
        || value.contains('\0')
        || value.starts_with('/')
        || value.contains('\\')
        || value.contains(':')
    {
        return Err(VaultAttestationError::PathEscape);
    }
    for segment in value.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.chars().any(char::is_control)
        {
            return Err(VaultAttestationError::PathEscape);
        }
    }
    Ok(())
}

fn validate_source_file(file: &SourceFile) -> Result<(), VaultAttestationError> {
    if !file.vault_path.starts_with("originals/") {
        return Err(VaultAttestationError::SourcePath);
    }
    validate_vault_relative(&file.vault_path).map_err(|_| VaultAttestationError::SourcePath)
}

/// Bind the card to its source GUID through the card id suffix and, when the
/// prefab record carries one, its guid. Mesh `source_fbx` GUIDs are a different
/// identity domain and are deliberately not used.
fn source_guid_from_card(card: &Value) -> Result<String, VaultAttestationError> {
    let id = card
        .get("id")
        .and_then(Value::as_str)
        .ok_or(VaultAttestationError::CardBinding)?;
    let (_, suffix) = id
        .rsplit_once('-')
        .ok_or(VaultAttestationError::CardBinding)?;
    if !is_guid(suffix) {
        return Err(VaultAttestationError::CardBinding);
    }
    if card
        .get("source_prefab")
        .and_then(|prefab| prefab.get("guid"))
        .and_then(Value::as_str)
        .is_some_and(|guid| !guid.eq_ignore_ascii_case(suffix))
    {
        return Err(VaultAttestationError::CardBinding);
    }
    Ok(suffix.to_owned())
}

fn is_guid(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn parse_guid(value: &str) -> Result<[u8; 16], VaultAttestationError> {
    if !is_guid(value) {
        return Err(VaultAttestationError::AttestationFields);
    }
    let mut bytes = [0_u8; 16];
    for (index, pair) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let high = hex_nibble(pair[0]).ok_or(VaultAttestationError::AttestationFields)?;
        let low = hex_nibble(pair[1]).ok_or(VaultAttestationError::AttestationFields)?;
        bytes[index] = (high << 4) | low;
    }
    Ok(bytes)
}

const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

fn expected_chain_bytes(
    width: u32,
    height: u32,
    mip_count: u32,
    bytes_per_texel: u64,
) -> Result<u64, VaultAttestationError> {
    if width < 2
        || height < 2
        || width > MAX_TEXTURE_DIMENSION
        || height > MAX_TEXTURE_DIMENSION
        || !width.is_power_of_two()
        || !height.is_power_of_two()
    {
        return Err(VaultAttestationError::Geometry);
    }
    let expected_levels = width.max(height).trailing_zeros() + 1;
    if mip_count == 0 || mip_count > MAX_TEXTURE_MIPS || mip_count != expected_levels {
        return Err(VaultAttestationError::MipCount);
    }
    let mut total = 0_u64;
    for level in 0..mip_count {
        let level_width = (width >> level).max(1);
        let level_height = (height >> level).max(1);
        let texels = u64::from(level_width)
            .checked_mul(u64::from(level_height))
            .ok_or(VaultAttestationError::Limit)?;
        let bytes = texels
            .checked_mul(bytes_per_texel)
            .ok_or(VaultAttestationError::Limit)?;
        total = total
            .checked_add(bytes)
            .ok_or(VaultAttestationError::Limit)?;
    }
    Ok(total)
}

fn parse_hash(value: &str) -> Option<ContentHash> {
    ContentHash::parse(value).ok()
}

fn hash_from_value(
    value: Option<&Value>,
    error: VaultAttestationError,
) -> Result<ContentHash, VaultAttestationError> {
    value
        .and_then(Value::as_str)
        .and_then(parse_hash)
        .ok_or(error)
}

fn is_content_hash(value: &str) -> bool {
    ContentHash::parse(value).is_ok()
}

fn is_private_sidecar(value: &Value) -> bool {
    value.get("private_only").and_then(Value::as_bool) == Some(true)
        || value.get("no_vault_write").and_then(Value::as_bool) == Some(true)
        || value
            .get("status")
            .and_then(Value::as_str)
            .is_some_and(|status| status.starts_with("private"))
}

fn check_limit(length: usize, limit: u64) -> Result<(), VaultAttestationError> {
    let length = u64::try_from(length).map_err(|_| VaultAttestationError::Limit)?;
    if length > limit {
        return Err(VaultAttestationError::Limit);
    }
    Ok(())
}

fn parse_json(bytes: &[u8]) -> Result<Value, VaultAttestationError> {
    serde_json::from_slice(bytes).map_err(|error| VaultAttestationError::Json(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const PACK: &str = "hivemind.modular-haunted-village";
    const GUID: &str = "abc00000000003615645591284168090";
    const ASSET_ID: &str =
        "hivemind.modular-haunted-village.prefab-sm-mountain-c-abc00000000003615645591284168090";
    const MODEL: &str = "9372c470eeadd5ecd9c3c74c2b3cb633f8e2f2fad799250a0f70d652b6b825e4";

    const A_GUID: &str = "abc00000000000000000000000000001";
    const B_GUID: &str = "abc00000000000000000000000000002";
    const C_GUID: &str = "abc00000000000000000000000000003";
    const D_GUID: &str = "abc00000000000000000000000000004";

    const A_PNG: &str = "cca498bc98892f2f2f4b8e372083f2ee893c67c4ec9ad029f194e862cb9bdce6";
    const A_META: &str = "28b37adee06fb24a8c2c14366746853e07303d28a84003e64ba9514bc2c6b108";
    const A_CAP: &str = "6d6eefc1add13fc70efe21b13140a4c834462a723000d86fe1e664c961cc9e24";
    const B_PNG: &str = "10741b02b4c84694e19ec020b78499ad6576df05485f6004742a92d1c7733e89";
    const B_META: &str = "ce2ec8e6ae6fe98dc9bf9b1d745a815c7bdd8437aa859c8785c43d3fb204ca28";
    const B_CAP: &str = "7cbb619f544c359d91bd5311af21804f1551f3a705bd4404cd4cfc232b32feea";
    const PAIR0_STORAGE: &str = "b77fa976bbe3861095fcaec7bc626591fb0e935b56a1defd7c34e3ba2316e804";
    const PAIR0_ID: &str = "932a965248d4a6935cc370612a56d8bd009f5af9067ed1c1d0aab1ec0f9b2c9b";

    const C_PNG: &str = "26b3adf020ccdfe4f210340c5a7b1b7cfc27fb46e8ab848b633926877b33fbf3";
    const C_META: &str = "3a3f05ff1554859161b21e362d446673b6a05a410e5f6c33d87d1cc09ca3c6fa";
    const C_CAP: &str = "96fb851937a5a0ae2f077d4641b15d64ad513f80305974e3879d3afec9ce6aca";
    const D_PNG: &str = "0f63f64c947cdb71350b59704e704fc632c10aa9a9a2145f3a3b764dfed5f10f";
    const D_META: &str = "2253868020fe988356a0b9e24e7b5bd1726a6c0610269facb3478d3253124994";
    const D_CAP: &str = "18f88da7810f6780d9d268167a59f2d0f894e7608e803d28b970ed48064adc8b";
    const PAIR1_STORAGE: &str = "1fbed36527ab9ca6085a1a40d77a85224aae41831dcd509b48a71a8f2a7d58f9";
    const PAIR1_ID: &str = "760ac35d67cee31433b79b522ed9546546b09e3ee005668d5f303b05bb613c62";

    const EXR: &str = "90cdf2e6691fd37b23063311a3f9a45459f48a02baede39aeaf42d5d974d9948";
    const MASK_META: &str = "05e2d05e13e21acb2d8a1e8fd8e1deacec4e7b45db03451828d41c5fbed39622";
    const MASK_DECODE: &str = "7b2c744c4f550a5737b31cc7b4474d24dbf48a832272323c997739cccfbed0f7";
    const MASK_STORAGE: &str = "251a225867781cd135fbcde9c50248c7e689b2b4d190456453967a5e33aa0ea5";
    const MASK_ID: &str = "93e6451fb3c62ec410d5c6f5c074a7fd986ac9a4101b4df920abcee07c52db75";

    fn hash_text(value: &str) -> String {
        bytes_sha256(value.as_bytes()).to_string()
    }

    fn contract() -> VaultAttestationContract {
        VaultAttestationContract {
            revision: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            material_schema_version: 8,
            derived_texture_schema_version: 2,
            derived_mask_schema_version: 1,
            binding_schema_version: 1,
            derived_texture: VaultContractModule {
                path: "crates/forge_assets/src/source_graph_bundle/derived_texture.rs".to_owned(),
                sha256: bytes_sha256(b"module-derived-texture"),
            },
            derived_mask: VaultContractModule {
                path: "crates/forge_assets/src/source_graph_bundle/derived_mask_texture.rs"
                    .to_owned(),
                sha256: bytes_sha256(b"module-derived-mask"),
            },
            derived_texture_bindings: VaultContractModule {
                path: "crates/forge_assets/src/source_graph_bundle/derived_texture_bindings.rs"
                    .to_owned(),
                sha256: bytes_sha256(b"module-bindings"),
            },
            source_graph_bundle: VaultContractModule {
                path: "crates/forge_assets/src/source_graph_bundle.rs".to_owned(),
                sha256: bytes_sha256(b"module-bundle"),
            },
        }
    }

    fn source_file(path: &str, sha256: &str) -> Value {
        json!({"sha256": sha256, "vault_path": path})
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the synthetic helper mirrors one published pair attestation field by field"
    )]
    fn pair_attestation(
        slot: u32,
        record_index: u32,
        guid_a: &str,
        guid_b: &str,
        png_a: &str,
        meta_a: &str,
        cap_a: &str,
        png_b: &str,
        meta_b: &str,
        cap_b: &str,
        identity: &str,
        storage: &str,
        mip_hashes: &[String],
    ) -> Value {
        json!({
            "family": "normal_pair",
            "record_index": record_index,
            "slot": slot,
            "role": "normal_pair_test",
            "uv": "UV0",
            "record": {
                "type": "DerivedTexture::NormalPairRgba8",
                "schema_version": 2,
                "operation": "normal_pair_rgba8",
                "width": 4,
                "height": 4,
                "mip_count": 3,
                "identity": identity,
                "channel_map": {
                    "r": {"source": "a", "channel": "a"},
                    "g": {"source": "a", "channel": "g"},
                    "b": {"source": "b", "channel": "a"},
                    "a": {"source": "b", "channel": "g"}
                },
                "sampler": {
                    "filter_mode": 1,
                    "wrap": [0, 0, 0],
                    "anisotropy": 1,
                    "mip_bias": 0.0
                }
            },
            "anchor": {
                "identity": identity,
                "schema_version": 2,
                "source_a_png_sha256": png_a,
                "source_a_meta_sha256": meta_a,
                "source_a_capture_sha256": cap_a,
                "source_b_png_sha256": png_b,
                "source_b_meta_sha256": meta_b,
                "source_b_capture_sha256": cap_b,
                "storage_sha256": storage,
                "width": 4,
                "height": 4,
                "mip_count": 3
            },
            "sources": [
                {
                    "role": "a",
                    "texture_guid": guid_a,
                    "png": source_file("originals/test/a.png", png_a),
                    "source_meta": source_file("originals/test/a.png.meta", meta_a),
                    "capture": {"chain_sha256": cap_a}
                },
                {
                    "role": "b",
                    "texture_guid": guid_b,
                    "png": source_file("originals/test/b.png", png_b),
                    "source_meta": source_file("originals/test/b.png.meta", meta_b),
                    "capture": {"chain_sha256": cap_b}
                }
            ],
            "storage": {
                "kind": "vault_concatenated_rgba8_mips",
                "bytes": 84,
                "sha256": storage,
                "mip_sha256": mip_hashes
            }
        })
    }

    fn mask_attestation() -> Value {
        json!({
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

    struct Fixture {
        registry: Value,
        details: Value,
        sidecar: Value,
        expectation: VaultAttestationContract,
        registry_sha: ContentHash,
        pack_revision: String,
        sidecar_rel: String,
    }

    impl Fixture {
        #[allow(
            clippy::too_many_lines,
            reason = "one synthetic fixture builds the complete pinned registry, details and sidecar chain"
        )]
        fn new() -> Self {
            let expectation = contract();
            let pack_revision = hash_text("pack-revision");
            let sidecar_rel =
                format!("metadata/asset-import-revisions/{PACK}/{pack_revision}/attestations.json");
            let sidecar = json!({
                "schema": PUBLISHED_DERIVED_ATTESTATION_SCHEMA,
                "schema_version": 1,
                "status": "active",
                "asset": {
                    "pack_id": PACK,
                    "source_guid": GUID,
                    "active_asset_card": {
                        "state": "present",
                        "vault_asset_id": ASSET_ID,
                        "model_sha256": MODEL
                    }
                },
                "contract_pins": {
                    "contract_revision": expectation.revision.clone(),
                    "material_schema_version": expectation.material_schema_version,
                    "derived_texture_schema_version": expectation.derived_texture_schema_version,
                    "derived_mask_schema_version": expectation.derived_mask_schema_version,
                    "binding_schema_version": expectation.binding_schema_version,
                    "derived_texture_module": {
                        "path": expectation.derived_texture.path.clone(),
                        "sha256": expectation.derived_texture.sha256.to_string(),
                        "tracking": "workspace_pinned"
                    },
                    "derived_mask_module": {
                        "path": expectation.derived_mask.path.clone(),
                        "sha256": expectation.derived_mask.sha256.to_string(),
                        "tracking": "workspace_pinned"
                    },
                    "derived_texture_bindings_module": {
                        "path": expectation.derived_texture_bindings.path.clone(),
                        "sha256": expectation.derived_texture_bindings.sha256.to_string(),
                        "tracking": "workspace_pinned"
                    },
                    "source_graph_bundle_module": {
                        "path": expectation.source_graph_bundle.path.clone(),
                        "sha256": expectation.source_graph_bundle.sha256.to_string(),
                        "tracking": "workspace_pinned"
                    }
                },
                "bindings": {
                    "schema_version": 1,
                    "material_schema_version": 8,
                    "entries": [
                        {"slot": 5, "family": "normal_pair", "record_index": 0},
                        {"slot": 8, "family": "normal_pair", "record_index": 1},
                        {"slot": 1, "family": "mask", "record_index": 0}
                    ]
                },
                "attestations": [
                    pair_attestation(
                        5,
                        0,
                        A_GUID,
                        B_GUID,
                        A_PNG,
                        A_META,
                        A_CAP,
                        B_PNG,
                        B_META,
                        B_CAP,
                        PAIR0_ID,
                        PAIR0_STORAGE,
                        &[
                            hash_text("pair0-mip-0"),
                            hash_text("pair0-mip-1"),
                            hash_text("pair0-mip-2")
                        ]
                    ),
                    pair_attestation(
                        8,
                        1,
                        C_GUID,
                        D_GUID,
                        C_PNG,
                        C_META,
                        C_CAP,
                        D_PNG,
                        D_META,
                        D_CAP,
                        PAIR1_ID,
                        PAIR1_STORAGE,
                        &[
                            hash_text("pair1-mip-0"),
                            hash_text("pair1-mip-1"),
                            hash_text("pair1-mip-2")
                        ]
                    ),
                    mask_attestation()
                ]
            });
            let details = json!({
                "schema": "openrpg.asset-import-details",
                "schema_version": 1,
                "pack_id": PACK,
                "assets": [{
                    "id": ASSET_ID,
                    "model_path": "normalized/test/model.glb",
                    "model_sha256": MODEL,
                    "source_fbx": [{
                        "guid": GUID,
                        "path": "Assets/test/SM_Mountain_C.fbx",
                        "sha256": hash_text("source-fbx")
                    }],
                    "derived_texture_attestations": {
                        "schema_version": 1,
                        "path": sidecar_rel.clone(),
                        "sha256": "00"
                    }
                }]
            });
            let registry = {
                let mut packs = serde_json::Map::new();
                packs.insert(
                    PACK.to_owned(),
                    json!({
                        "files": {
                            "details.v1.json": "00",
                            "profiles.v1.json": hash_text("profiles")
                        },
                        "history": [],
                        "path": format!("metadata/asset-import-revisions/{PACK}/{pack_revision}"),
                        "revision": pack_revision.clone(),
                        "transaction": "test"
                    }),
                );
                json!({"schema_version": 1, "packs": Value::Object(packs)})
            };
            let mut fixture = Self {
                registry,
                details,
                sidecar,
                expectation,
                registry_sha: bytes_sha256(b"placeholder"),
                pack_revision,
                sidecar_rel,
            };
            fixture.repin_from_sidecar();
            fixture
        }

        fn repin_from_sidecar(&mut self) {
            let sidecar_bytes = serde_json::to_vec(&self.sidecar).unwrap();
            let sidecar_sha = bytes_sha256(&sidecar_bytes);
            self.details["assets"][0]["derived_texture_attestations"]["sha256"] =
                json!(sidecar_sha.to_string());
            self.repin_details();
        }

        fn repin_details(&mut self) {
            let details_bytes = serde_json::to_vec(&self.details).unwrap();
            let details_sha = bytes_sha256(&details_bytes);
            self.registry["packs"][PACK]["files"]["details.v1.json"] =
                json!(details_sha.to_string());
            self.repin_registry();
        }

        fn repin_registry(&mut self) {
            let registry_bytes = serde_json::to_vec(&self.registry).unwrap();
            self.registry_sha = bytes_sha256(&registry_bytes);
        }

        fn request(&self) -> VaultAttestationRequest {
            VaultAttestationRequest {
                pack: PACK.to_owned(),
                id: ASSET_ID.to_owned(),
                registry_sha256: self.registry_sha,
            }
        }

        fn details_sha(&self) -> ContentHash {
            bytes_sha256(&serde_json::to_vec(&self.details).unwrap())
        }

        fn read(&self) -> Result<VaultAttestationAdmission, VaultAttestationError> {
            let sidecar = serde_json::to_vec(&self.sidecar).unwrap();
            let expected_path = self.sidecar_rel.clone();
            self.read_with(move |path| {
                assert_eq!(path, expected_path);
                Ok(sidecar)
            })
        }

        fn read_with<F>(&self, load: F) -> Result<VaultAttestationAdmission, VaultAttestationError>
        where
            F: FnOnce(&str) -> Result<Vec<u8>, VaultAttestationError>,
        {
            let registry = serde_json::to_vec(&self.registry).unwrap();
            let details = serde_json::to_vec(&self.details).unwrap();
            read_vault_derived_attestations(
                &registry,
                &details,
                &self.request(),
                &self.expectation,
                load,
            )
        }

        fn present(&self) -> VaultAttestedAnchors {
            match self.read().unwrap() {
                VaultAttestationAdmission::Present(present) => present,
                VaultAttestationAdmission::Absent(absence) => {
                    panic!("expected present admission, got {absence:?}")
                }
            }
        }
    }

    #[test]
    fn published_exr_binding_version_is_admitted_without_qualification() {
        let mut fixture = Fixture::new();
        fixture.expectation.binding_schema_version =
            DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR;
        fixture.sidecar["contract_pins"]["binding_schema_version"] = json!(2);
        fixture.sidecar["bindings"]["schema_version"] = json!(2);
        fixture.repin_from_sidecar();
        let admitted = fixture.present();
        assert_eq!(admitted.bindings.schema_version, 2);
        assert_eq!(
            admitted.qualification,
            VaultAttestationQualification::NotQualified
        );
    }

    #[test]
    fn published_chain_is_admitted_without_qualification() {
        let fixture = Fixture::new();
        let admitted = fixture.present();
        assert_eq!(admitted.state, VaultAttestationState::AttestedByRegistryPin);
        assert_eq!(
            admitted.qualification,
            VaultAttestationQualification::NotQualified
        );
        assert_eq!(admitted.registry_sha256, fixture.registry_sha);
        assert_eq!(admitted.details_sha256, fixture.details_sha());
        assert_eq!(admitted.entries.len(), 3);
        assert_eq!(admitted.entries[0].slot, 5);
        assert_eq!(admitted.entries[0].family, DerivedTextureFamily::NormalPair);
        assert_eq!(admitted.entries[0].identity.to_string(), PAIR0_ID);
        assert_eq!(admitted.entries[1].slot, 8);
        assert_eq!(admitted.entries[1].identity.to_string(), PAIR1_ID);
        assert_eq!(admitted.entries[2].slot, 1);
        assert_eq!(admitted.entries[2].family, DerivedTextureFamily::Mask);
        assert_eq!(admitted.entries[2].identity.to_string(), MASK_ID);
        assert_eq!(admitted.bindings.entries.len(), 3);
        assert!(matches!(
            admitted.entries[0].anchor,
            VaultTrustedAnchor::NormalPair(_)
        ));
        assert!(matches!(
            admitted.entries[2].anchor,
            VaultTrustedAnchor::Mask(_)
        ));
    }

    #[test]
    fn missing_card_or_pointer_preserves_absence_without_reading_a_sidecar() {
        let mut no_pointer = Fixture::new();
        no_pointer.details["assets"][0]
            .as_object_mut()
            .unwrap()
            .remove("derived_texture_attestations");
        no_pointer.repin_details();
        let result = no_pointer
            .read_with(|_| panic!("the sidecar loader must not run when the card has no pointer"));
        match result.unwrap() {
            VaultAttestationAdmission::Absent(absence) => {
                assert_eq!(
                    absence.reason,
                    VaultAttestationAbsenceReason::NoAttestationPointer
                );
                assert_eq!(absence.details_sha256, no_pointer.details_sha());
            }
            VaultAttestationAdmission::Present(_) => panic!("absence expected, got anchors"),
        }

        let mut no_card = Fixture::new();
        no_card.details["assets"][0]["id"] = json!("hivemind.other.prefab-other");
        no_card.repin_details();
        let result =
            no_card.read_with(|_| panic!("the sidecar loader must not run when no card matches"));
        match result.unwrap() {
            VaultAttestationAdmission::Absent(absence) => {
                assert_eq!(absence.reason, VaultAttestationAbsenceReason::NoAssetCard);
                assert_eq!(absence.details_sha256, no_card.details_sha());
            }
            VaultAttestationAdmission::Present(_) => panic!("absence expected, got anchors"),
        }
    }

    #[test]
    fn registry_details_and_sidecar_pins_are_enforced() {
        let fixture = Fixture::new();
        let mut request = fixture.request();
        request.registry_sha256 = bytes_sha256(b"wrong-registry");
        let registry = serde_json::to_vec(&fixture.registry).unwrap();
        let details = serde_json::to_vec(&fixture.details).unwrap();
        let result = read_vault_derived_attestations(
            &registry,
            &details,
            &request,
            &fixture.expectation,
            |_| panic!("the sidecar loader must not run after a registry pin mismatch"),
        );
        assert_eq!(result, Err(VaultAttestationError::RegistryPin));

        let mut details_pin = Fixture::new();
        details_pin.registry["packs"][PACK]["files"]["details.v1.json"] =
            json!(hash_text("wrong-details"));
        details_pin.repin_registry();
        let result = details_pin
            .read_with(|_| panic!("the sidecar loader must not run after a details pin mismatch"));
        assert_eq!(result, Err(VaultAttestationError::DetailsPin));

        let mut sidecar_pin = Fixture::new();
        sidecar_pin.details["assets"][0]["derived_texture_attestations"]["sha256"] =
            json!(hash_text("wrong-sidecar"));
        sidecar_pin.repin_details();
        assert_eq!(
            sidecar_pin.read().unwrap_err(),
            VaultAttestationError::SidecarPin
        );
    }

    // __MORE_TESTS__

    #[test]
    fn private_or_glb_claimed_sidecars_are_refused() {
        let mut private = Fixture::new();
        private.sidecar["private_only"] = json!(true);
        private.sidecar["no_vault_write"] = json!(true);
        private.sidecar["status"] = json!("private_proposal_unauthenticated_not_admitted");
        private.repin_from_sidecar();
        assert_eq!(
            private.read().unwrap_err(),
            VaultAttestationError::Unpublished
        );

        let mut top_level = Fixture::new();
        top_level.sidecar["trusted_anchor_source"] = json!("glb");
        top_level.repin_from_sidecar();
        assert_eq!(
            top_level.read().unwrap_err(),
            VaultAttestationError::SidecarShape
        );

        let mut anchor_level = Fixture::new();
        anchor_level.sidecar["attestations"][0]["anchor"]["glb_sha256"] =
            json!(hash_text("a-glb-is-not-an-anchor-source"));
        anchor_level.repin_from_sidecar();
        assert_eq!(
            anchor_level.read().unwrap_err(),
            VaultAttestationError::AnchorShape
        );
    }

    #[test]
    fn pointer_source_and_identifier_paths_are_confined() {
        let mut pointer_outside = Fixture::new();
        pointer_outside.details["assets"][0]["derived_texture_attestations"]["path"] =
            json!("metadata/outside.json");
        pointer_outside.repin_details();
        assert_eq!(
            pointer_outside.read().unwrap_err(),
            VaultAttestationError::PointerPath
        );

        let mut pointer_escape = Fixture::new();
        let prefix = format!(
            "metadata/asset-import-revisions/{PACK}/{}/",
            pointer_escape.pack_revision
        );
        pointer_escape.details["assets"][0]["derived_texture_attestations"]["path"] =
            json!(format!("{prefix}../outside.json"));
        pointer_escape.repin_details();
        assert_eq!(
            pointer_escape.read().unwrap_err(),
            VaultAttestationError::PathEscape
        );

        let mut source_escape = Fixture::new();
        source_escape.sidecar["attestations"][0]["sources"][0]["png"]["vault_path"] =
            json!("originals/../../outside.png");
        source_escape.repin_from_sidecar();
        assert_eq!(
            source_escape.read().unwrap_err(),
            VaultAttestationError::SourcePath
        );

        let bad_identifier = Fixture::new();
        let mut request = bad_identifier.request();
        request.pack = "../evil".to_owned();
        let registry = serde_json::to_vec(&bad_identifier.registry).unwrap();
        let details = serde_json::to_vec(&bad_identifier.details).unwrap();
        let result = read_vault_derived_attestations(
            &registry,
            &details,
            &request,
            &bad_identifier.expectation,
            |_| panic!("the sidecar loader must not run for a refused identifier"),
        );
        assert_eq!(result, Err(VaultAttestationError::Identifier));

        let mut card_binding = Fixture::new();
        card_binding.details["assets"][0]["source_prefab"] =
            json!({"guid": "abc000000000000000000000000000ff"});
        card_binding.repin_details();
        assert_eq!(
            card_binding.read().unwrap_err(),
            VaultAttestationError::CardBinding
        );
    }

    #[test]
    fn contract_pins_must_match_the_host_expectation() {
        let mut revision = Fixture::new();
        revision.sidecar["contract_pins"]["contract_revision"] =
            json!("fedcba9876543210fedcba9876543210fedcba98");
        revision.repin_from_sidecar();
        assert_eq!(
            revision.read().unwrap_err(),
            VaultAttestationError::ContractRevision
        );

        let mut hash = Fixture::new();
        hash.sidecar["contract_pins"]["derived_texture_module"]["sha256"] =
            json!(hash_text("another-module"));
        hash.repin_from_sidecar();
        assert_eq!(
            hash.read().unwrap_err(),
            VaultAttestationError::ContractHash
        );

        let mut path = Fixture::new();
        path.sidecar["contract_pins"]["source_graph_bundle_module"]["path"] =
            json!("crates/forge_assets/src/other.rs");
        path.repin_from_sidecar();
        assert_eq!(
            path.read().unwrap_err(),
            VaultAttestationError::ContractPath
        );

        let mut tracking = Fixture::new();
        tracking.sidecar["contract_pins"]["derived_mask_module"]["tracking"] =
            json!("untracked_working_tree");
        tracking.repin_from_sidecar();
        assert_eq!(
            tracking.read().unwrap_err(),
            VaultAttestationError::ContractTracking
        );

        let mut schema = Fixture::new();
        schema.sidecar["contract_pins"]["binding_schema_version"] = json!(2);
        schema.repin_from_sidecar();
        assert_eq!(
            schema.read().unwrap_err(),
            VaultAttestationError::ContractSchema
        );
    }

    // __MORE_TESTS_2__

    #[test]
    fn substituted_asset_anchor_storage_or_identity_is_refused() {
        let mut asset = Fixture::new();
        asset.sidecar["asset"]["active_asset_card"]["vault_asset_id"] =
            json!("hivemind.modular-haunted-village.other-asset");
        asset.repin_from_sidecar();
        assert_eq!(
            asset.read().unwrap_err(),
            VaultAttestationError::AssetBinding
        );

        let mut another_record = Fixture::new();
        let first = another_record.sidecar["attestations"][0]["anchor"].clone();
        let second = another_record.sidecar["attestations"][1]["anchor"].clone();
        another_record.sidecar["attestations"][0]["anchor"] = second;
        another_record.sidecar["attestations"][1]["anchor"] = first;
        another_record.repin_from_sidecar();
        assert_eq!(
            another_record.read().unwrap_err(),
            VaultAttestationError::AnchorFields
        );

        let mut substituted_storage = Fixture::new();
        substituted_storage.sidecar["attestations"][0]["anchor"]["storage_sha256"] =
            json!(hash_text("substituted-storage"));
        substituted_storage.repin_from_sidecar();
        assert_eq!(
            substituted_storage.read().unwrap_err(),
            VaultAttestationError::AnchorFields
        );

        let mut duplicate_identity = Fixture::new();
        let mut duplicate = duplicate_identity.sidecar["attestations"][0].clone();
        duplicate["slot"] = json!(8);
        duplicate["record_index"] = json!(1);
        duplicate_identity.sidecar["attestations"][1] = duplicate;
        duplicate_identity.repin_from_sidecar();
        assert_eq!(
            duplicate_identity.read().unwrap_err(),
            VaultAttestationError::DuplicateIdentity
        );
    }

    #[test]
    fn bindings_must_cover_every_attestation_exactly() {
        let mut duplicate_slot = Fixture::new();
        duplicate_slot.sidecar["bindings"]["entries"][1]["slot"] = json!(5);
        duplicate_slot.repin_from_sidecar();
        assert_eq!(
            duplicate_slot.read().unwrap_err(),
            VaultAttestationError::Binding(DerivedTextureBindingError::DuplicateSlot)
        );

        let mut duplicate_record = Fixture::new();
        duplicate_record.sidecar["bindings"]["entries"][1]["record_index"] = json!(0);
        duplicate_record.repin_from_sidecar();
        assert_eq!(
            duplicate_record.read().unwrap_err(),
            VaultAttestationError::Binding(DerivedTextureBindingError::DuplicateRecord)
        );

        let mut swapped = Fixture::new();
        swapped.sidecar["bindings"]["entries"][1]["slot"] = json!(9);
        swapped.repin_from_sidecar();
        assert_eq!(swapped.read().unwrap_err(), VaultAttestationError::Bindings);
    }

    #[test]
    fn family_fields_and_schema_versions_are_exact() {
        let mut mask_anchor = Fixture::new();
        mask_anchor.sidecar["attestations"][2]["anchor"]["source_a_png_sha256"] = json!(A_PNG);
        mask_anchor.repin_from_sidecar();
        assert_eq!(
            mask_anchor.read().unwrap_err(),
            VaultAttestationError::AnchorShape
        );

        let mut mask_record = Fixture::new();
        mask_record.sidecar["attestations"][2]["record"]["channel_map"] = json!({
            "r": {"source": "a", "channel": "a"},
            "g": {"source": "a", "channel": "g"},
            "b": {"source": "b", "channel": "a"},
            "a": {"source": "b", "channel": "g"}
        });
        mask_record.repin_from_sidecar();
        assert_eq!(
            mask_record.read().unwrap_err(),
            VaultAttestationError::AttestationFamily
        );

        let mut pair_receipt = Fixture::new();
        pair_receipt.sidecar["attestations"][0]["decode_receipt"] = json!({"sha256": A_CAP});
        pair_receipt.repin_from_sidecar();
        assert_eq!(
            pair_receipt.read().unwrap_err(),
            VaultAttestationError::AttestationFamily
        );

        let mut sidecar_schema = Fixture::new();
        sidecar_schema.sidecar["schema_version"] = json!(2);
        sidecar_schema.repin_from_sidecar();
        assert_eq!(
            sidecar_schema.read().unwrap_err(),
            VaultAttestationError::Schema
        );

        let mut pointer_schema = Fixture::new();
        pointer_schema.details["assets"][0]["derived_texture_attestations"]["schema_version"] =
            json!(2);
        pointer_schema.repin_details();
        assert_eq!(
            pointer_schema.read().unwrap_err(),
            VaultAttestationError::PointerShape
        );

        let mut record_schema = Fixture::new();
        record_schema.sidecar["attestations"][0]["record"]["schema_version"] = json!(1);
        record_schema.repin_from_sidecar();
        assert_eq!(
            record_schema.read().unwrap_err(),
            VaultAttestationError::AttestationFamily
        );

        let mut sampler = Fixture::new();
        sampler.sidecar["attestations"][0]["record"]["sampler"]["filter_mode"] = json!(0);
        sampler.repin_from_sidecar();
        assert_eq!(sampler.read().unwrap_err(), VaultAttestationError::Sampler);

        let mut channel_map = Fixture::new();
        channel_map.sidecar["attestations"][0]["record"]["channel_map"]["r"]["source"] = json!("b");
        channel_map.repin_from_sidecar();
        assert_eq!(
            channel_map.read().unwrap_err(),
            VaultAttestationError::ChannelMap
        );
    }

    #[test]
    fn geometry_mips_and_storage_bounds_are_exact() {
        let mut mips = Fixture::new();
        mips.sidecar["attestations"][0]["record"]["mip_count"] = json!(10);
        mips.sidecar["attestations"][0]["anchor"]["mip_count"] = json!(10);
        mips.repin_from_sidecar();
        assert_eq!(mips.read().unwrap_err(), VaultAttestationError::MipCount);

        let mut bytes = Fixture::new();
        bytes.sidecar["attestations"][0]["storage"]["bytes"] = json!(999);
        bytes.repin_from_sidecar();
        assert_eq!(
            bytes.read().unwrap_err(),
            VaultAttestationError::StorageBytes
        );

        let mut kind = Fixture::new();
        kind.sidecar["attestations"][0]["storage"]["kind"] =
            json!("private_concatenated_rgba8_mips");
        kind.repin_from_sidecar();
        assert_eq!(kind.read().unwrap_err(), VaultAttestationError::StorageKind);

        let mut source_identity = Fixture::new();
        source_identity.sidecar["attestations"][0]["sources"][1]["texture_guid"] = json!(A_GUID);
        source_identity.repin_from_sidecar();
        assert_eq!(
            source_identity.read().unwrap_err(),
            VaultAttestationError::AttestationFields
        );
    }

    #[test]
    fn model_hash_binds_the_card_but_never_enters_the_anchor_identity() {
        let mut sidecar_only = Fixture::new();
        sidecar_only.sidecar["asset"]["active_asset_card"]["model_sha256"] =
            json!(hash_text("another-model"));
        sidecar_only.repin_from_sidecar();
        assert_eq!(
            sidecar_only.read().unwrap_err(),
            VaultAttestationError::AssetBinding
        );

        let mut card_only = Fixture::new();
        card_only.details["assets"][0]["model_sha256"] = json!(hash_text("card-model"));
        card_only.repin_details();
        assert_eq!(
            card_only.read().unwrap_err(),
            VaultAttestationError::AssetBinding
        );

        let mut rebound = Fixture::new();
        let before = rebound.present().entries;
        let new_model = hash_text("rebound-model");
        rebound.sidecar["asset"]["active_asset_card"]["model_sha256"] = json!(new_model.clone());
        rebound.details["assets"][0]["model_sha256"] = json!(new_model);
        rebound.repin_from_sidecar();
        assert_eq!(rebound.present().entries, before);
    }
}
