//! Read-only private asset-library transport. The Vault remains the source of truth.
use forge_assets::source_graph_bundle::derived_mask_texture::MaskTrustedIdentityAnchor;
use forge_assets::source_graph_bundle::derived_texture::NormalPairTrustedIdentityAnchor;
use forge_assets::source_graph_bundle::derived_texture_bindings::DerivedTextureFamily;
use forge_core::{AssetId, ContentHash};
use forge_project::zone_authoring::placements::{
    DerivedMaskAnchor, DerivedNormalPairAnchor, DerivedTextureAnchor,
    DerivedTextureAnchorReference, DerivedTextureFamily as PinnedDerivedTextureFamily,
    DerivedTextureReference,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LibraryQuery {
    pub text: String,
    pub pack: String,
    pub family: String,
    pub asset_type: String,
    pub subtype: String,
    /// Empty, `converted_model`, or `source_support`.
    pub availability: String,
    /// Empty, `metadata_ready`, `needs_review`, or `runtime_qualified`.
    pub status: String,
    /// Empty/name, triangles, or height; all ascending, with ID as a stable tie breaker.
    pub sort: String,
    pub offset: usize,
    pub limit: usize,
    pub refresh: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LibraryRequest {
    Search {
        query: LibraryQuery,
    },
    Details {
        id: String,
        revision: String,
    },
    Thumbnail {
        id: String,
        revision: String,
    },
    Model {
        id: String,
        revision: String,
    },
    /// Persisted placements pin content independently of a search-page revision.
    ModelReference {
        asset_id: forge_core::AssetId,
        sha256: forge_core::ContentHash,
    },
    /// Read-only admission of the pinned attestation sidecar for one active card.
    /// The pack and id are catalog identities; the revision is the displayed page
    /// pin, never a filesystem path or a registry SHA supplied by the `WebView`.
    Attestations {
        pack: String,
        id: String,
        revision: String,
    },
    /// Reopen the exact attestation document a saved placement was authored
    /// against. Identity and pins are supplied by the persisted placement; the
    /// native host never accepts a path, registry hash or module hash.
    SavedAttestations {
        asset_id: AssetId,
        card_id: String,
        pack: String,
        pack_revision: String,
        model_sha256: ContentHash,
        details_sha256: ContentHash,
        sidecar_sha256: ContentHash,
        contract_revision: String,
    },
}

/// Dedicated native channel for one card's attestation projection.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryAttestationRequest {
    pub schema_version: u32,
    pub pack: String,
    pub id: String,
    pub revision: String,
}

/// Dedicated native channel for a saved placement's historical attestation pins.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibrarySavedAttestationRequest {
    pub schema_version: u32,
    pub asset_id: AssetId,
    pub card_id: String,
    pub pack: String,
    pub pack_revision: String,
    pub model_sha256: ContentHash,
    pub details_sha256: ContentHash,
    pub sidecar_sha256: ContentHash,
    pub contract_revision: String,
}

/// Wire schema of the native attestation projection.
pub const VAULT_ATTESTATION_REPORT_SCHEMA_VERSION: u32 = 2;

/// Honest absence or registry-pinned admission. Absence is not an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultAttestationReportState {
    Absent,
    AttestedByRegistryPin,
}

/// Why an active card exposes no admitted anchors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultAttestationReportAbsence {
    NoAssetCard,
    NoAttestationPointer,
}

/// Path-free projection of the native admission. It carries no Vault path, no
/// derived byte and no rendering, placement or qualification permission.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultAttestationReport {
    pub schema_version: u32,
    pub asset_id: String,
    pub pack_id: String,
    /// Revision of the pack that carried the attestation pointer.
    pub pack_revision: String,
    pub state: VaultAttestationReportState,
    pub absence: Option<VaultAttestationReportAbsence>,
    /// Exact card binding. `None` only while the card has no model pin.
    pub model_sha256: Option<ContentHash>,
    /// Registry pin the native host followed.
    pub registry_sha256: ContentHash,
    pub details_sha256: ContentHash,
    pub sidecar_sha256: Option<ContentHash>,
    pub contract_revision: String,
    pub entries: Vec<VaultAttestedAnchorReport>,
}

/// One admitted anchor, still without paths or storage bytes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultAttestedAnchorReport {
    pub slot: usize,
    pub record_index: usize,
    pub family: DerivedTextureFamily,
    pub identity: ContentHash,
    pub anchor: VaultTrustedAnchorWire,
}

/// Product anchor selected by family.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VaultTrustedAnchorWire {
    NormalPair(NormalPairTrustedIdentityAnchor),
    Mask(MaskTrustedIdentityAnchor),
}

fn pinned_family(family: DerivedTextureFamily) -> PinnedDerivedTextureFamily {
    match family {
        DerivedTextureFamily::NormalPair => PinnedDerivedTextureFamily::NormalPair,
        DerivedTextureFamily::Mask => PinnedDerivedTextureFamily::Mask,
    }
}

fn pinned_anchor(entry: &VaultAttestedAnchorReport) -> Result<DerivedTextureAnchor, String> {
    match (entry.family, &entry.anchor) {
        (DerivedTextureFamily::NormalPair, VaultTrustedAnchorWire::NormalPair(anchor)) => {
            Ok(DerivedTextureAnchor::NormalPair(DerivedNormalPairAnchor {
                identity: anchor.identity,
                schema_version: anchor.schema_version,
                source_a_png_sha256: anchor.source_a_png_sha256,
                source_a_meta_sha256: anchor.source_a_meta_sha256,
                source_a_capture_sha256: anchor.source_a_capture_sha256,
                source_b_png_sha256: anchor.source_b_png_sha256,
                source_b_meta_sha256: anchor.source_b_meta_sha256,
                source_b_capture_sha256: anchor.source_b_capture_sha256,
                storage_sha256: anchor.storage_sha256,
                width: anchor.width,
                height: anchor.height,
                mip_count: anchor.mip_count,
            }))
        }
        (DerivedTextureFamily::Mask, VaultTrustedAnchorWire::Mask(anchor)) => {
            Ok(DerivedTextureAnchor::Mask(DerivedMaskAnchor {
                identity: anchor.identity,
                exr_sha256: anchor.exr_sha256,
                source_meta_sha256: anchor.source_meta_sha256,
                decode_receipt_sha256: anchor.decode_receipt_sha256,
                storage_sha256: anchor.storage_sha256,
                width: anchor.width,
                height: anchor.height,
                mip_count: anchor.mip_count,
            }))
        }
        _ => Err("Famille et ancre attestées incohérentes".into()),
    }
}

/// Build the persisted reference from one native admission. The catalog page
/// revision is the displayed pin, never trusted as a registry or module hash.
pub fn derived_reference_from_report(
    report: &VaultAttestationReport,
    catalog_revision: ContentHash,
) -> Result<DerivedTextureReference, String> {
    if report.schema_version != VAULT_ATTESTATION_REPORT_SCHEMA_VERSION {
        return Err("Version de projection d’attestations inattendue".into());
    }
    if report.state != VaultAttestationReportState::AttestedByRegistryPin {
        return Err("La fiche ne porte pas d’ancres attestées".into());
    }
    let model_sha256 = report
        .model_sha256
        .ok_or("Carte attestée sans empreinte de modèle")?;
    let sidecar_sha256 = report
        .sidecar_sha256
        .ok_or("Attestation admise sans empreinte de fichier")?;
    if report.pack_revision.trim().is_empty() {
        return Err("Révision de pack absente de l’attestation".into());
    }
    if report.entries.is_empty() {
        return Err("Attestation admise sans ancre".into());
    }
    let mut entries = report
        .entries
        .iter()
        .map(|entry| {
            Ok(DerivedTextureAnchorReference {
                slot: u32::try_from(entry.slot).map_err(|_| "Slot d’attestation hors bornes")?,
                record_index: u32::try_from(entry.record_index)
                    .map_err(|_| "Index d’attestation hors bornes")?,
                family: pinned_family(entry.family),
                identity: entry.identity,
                anchor: pinned_anchor(entry)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    entries.sort_by_key(|entry| (entry.family, entry.record_index));
    Ok(DerivedTextureReference {
        schema_version: 1,
        card_id: report.asset_id.clone(),
        pack_id: report.pack_id.clone(),
        pack_revision: report.pack_revision.clone(),
        catalog_revision,
        registry_sha256: report.registry_sha256,
        contract_revision: report.contract_revision.clone(),
        model_sha256,
        details_sha256: report.details_sha256,
        sidecar_sha256,
        entries,
    })
}

/// Compare one reopened admission with its persisted pins. Anchor identities,
/// pack revision and the exact attestation document must agree; a divergence
/// is a refusal, never a fallback to the current sidecar.
pub fn verify_derived_reference(
    reference: &DerivedTextureReference,
    report: &VaultAttestationReport,
) -> Result<(), String> {
    if report.schema_version != VAULT_ATTESTATION_REPORT_SCHEMA_VERSION {
        return Err("Version de projection d’attestations inattendue".into());
    }
    if report.state != VaultAttestationReportState::AttestedByRegistryPin {
        return Err("La fiche ne porte plus d’ancres attestées".into());
    }
    if report.asset_id != reference.card_id
        || report.pack_id != reference.pack_id
        || report.pack_revision != reference.pack_revision
    {
        return Err("Pins de carte ou de pack divergents".into());
    }
    if report.model_sha256 != Some(reference.model_sha256) {
        return Err("Pin de modèle divergent".into());
    }
    if report.details_sha256 != reference.details_sha256
        || report.sidecar_sha256 != Some(reference.sidecar_sha256)
    {
        return Err("Pins du document d’attestations divergents".into());
    }
    if report.contract_revision != reference.contract_revision {
        return Err("Contrat d’attestation divergent".into());
    }
    if report.entries.len() != reference.entries.len() {
        return Err("Nombre d’ancres attestées divergent".into());
    }
    let mut report_entries = report.entries.clone();
    report_entries.sort_by_key(|entry| (entry.family, entry.record_index));
    for (pinned, current) in reference.entries.iter().zip(&report_entries) {
        if pinned.family != pinned_family(current.family)
            || usize::try_from(pinned.record_index).ok() != Some(current.record_index)
            || usize::try_from(pinned.slot).ok() != Some(current.slot)
            || pinned.identity != current.identity
            || pinned.anchor != pinned_anchor(current)?
        {
            return Err("Ancres attestées divergentes".into());
        }
    }
    Ok(())
}

/// A current library revision authorizes the metadata-owned package path.
/// Client requests contain only identity and content pins, never paths.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryPhysicsRequest {
    pub schema_version: u32,
    pub id: String,
    pub revision: String,
    pub carrier_sha256: ContentHash,
    pub manifest_sha256: ContentHash,
}

/// Metadata-owned particle package; the client never supplies a filesystem path.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryParticleRequest {
    pub schema_version: u32,
    pub id: String,
    pub revision: String,
    pub carrier_sha256: ContentHash,
    pub manifest_sha256: ContentHash,
    pub package_sha256: ContentHash,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibrarySavedParticleRequest {
    pub schema_version: u32,
    pub asset_id: forge_core::AssetId,
    pub carrier_sha256: ContentHash,
    pub manifest_sha256: ContentHash,
    pub package_sha256: ContentHash,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParticleReadRequest {
    Current(LibraryParticleRequest),
    Saved(LibrarySavedParticleRequest),
}

/// A saved placement pins its package independently of the current search page.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibrarySavedPhysicsRequest {
    pub schema_version: u32,
    pub asset_id: forge_core::AssetId,
    pub carrier_sha256: ContentHash,
    pub manifest_sha256: ContentHash,
    pub package_sha256: ContentHash,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PhysicsReadRequest {
    Current(LibraryPhysicsRequest),
    Saved(LibrarySavedPhysicsRequest),
}

/// Installed modules keep their published UUIDs; they are not Vault identities.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModuleModelRequest {
    ModuleModelReference {
        schema_version: u32,
        asset_id: forge_core::AssetId,
        sha256: forge_core::ContentHash,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ModelReadRequest {
    Vault(LibraryRequest),
    Module(ModuleModelRequest),
}

#[derive(Clone, Debug)]
pub struct ModuleModel {
    pub asset_id: forge_core::AssetId,
    pub sha256: forge_core::ContentHash,
    pub catalog_sha256: forge_core::ContentHash,
    /// Optional authority from the host-pinned catalog, never inferred from a filename.
    pub collision: Option<ModuleCollisionPolicy>,
    pub bytes: Vec<u8>,
}

/// Explicit collision interpretation of the verified module's static Scene0.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleCollisionPolicy {
    StaticTriangleMeshes,
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "web")))]
impl ModuleCollisionPolicy {
    /// A primitive must belong to this placement's scene, even under an explicit policy.
    pub(crate) fn selects_primitive<T: Copy + Eq>(
        self,
        mut entity: T,
        root: T,
        is_mesh: bool,
        mut parent: impl FnMut(T) -> Option<T>,
    ) -> bool {
        match self {
            Self::StaticTriangleMeshes => {
                if !is_mesh || entity == root {
                    return false;
                }
                for _ in 0..128 {
                    let Some(next) = parent(entity) else {
                        return false;
                    };
                    if next == root {
                        return true;
                    }
                    entity = next;
                }
                false
            }
        }
    }
}

/// A missing entry is a distinct successful wire result, allowing a Vault lookup.
/// A corrupt catalogue, stale pin or unavailable file never produces this result.
#[derive(Clone, Debug)]
pub enum ModuleModelReply {
    Model(ModuleModel),
    Missing {
        asset_id: forge_core::AssetId,
        sha256: forge_core::ContentHash,
    },
}

/// Width, height and depth are meaningful together, including a measured zero.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct LibraryDimensions {
    #[serde(rename = "dimensions")]
    pub metres: [f64; 3],
    #[serde(rename = "dimensions_known", default)]
    pub known: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryCard {
    pub id: String,
    pub name: String,
    pub description: String,
    pub pack: String,
    pub family: String,
    pub asset_type: String,
    pub subtype: String,
    /// `converted_model` for a usable GLB, `source_support` for a preserved
    /// source that cannot honestly be exposed as a placement model.
    pub availability: String,
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub size: LibraryDimensions,
    pub triangles: u64,
    pub metadata_ready: bool,
    pub runtime_qualified: bool,
    pub has_thumbnail: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LibraryFacets {
    pub packs: Vec<String>,
    pub families: Vec<String>,
    pub types: Vec<String>,
    pub subtypes: Vec<String>,
    pub availabilities: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryPage {
    /// SHA-256 of the registry; selection and image requests pin this snapshot.
    pub revision: String,
    pub vault_path: String,
    pub total_assets: usize,
    pub matched_assets: usize,
    pub offset: usize,
    pub limit: usize,
    pub facets: LibraryFacets,
    pub assets: Vec<LibraryCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_coverage: Option<SearchCoverage>,
    /// Coverage of every active card, not merely those admitted by the current filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalogue_coverage: Option<SearchCoverage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalogue_statistics: Option<LibraryStatistics>,
}

/// Counts cards only. Work items, complete objects, playable placements and
/// redistribution rights have independent evidence and are not inferred here.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryStatistics {
    pub converted_cards: usize,
    pub source_cards: usize,
    pub other_cards: usize,
    pub observed_at_unix_seconds: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchCoverage {
    Hybrid,
    Indexing,
    LexicalOnly,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryDetail {
    pub card: LibraryCard,
    pub details: serde_json::Value,
    pub profile: serde_json::Value,
    pub catalog_asset: serde_json::Value,
    pub license: String,
    pub model_path: Option<String>,
    pub source_path: Option<String>,
    pub preview_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LibraryResponse {
    Page {
        page: LibraryPage,
    },
    Details {
        detail: Box<LibraryDetail>,
    },
    Thumbnail {
        bytes: Vec<u8>,
    },
    Model {
        model: LibraryModel,
    },
    Attestations {
        attestations: VaultAttestationReport,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryModel {
    pub id: String,
    pub asset_id: forge_core::AssetId,
    pub sha256: forge_core::ContentHash,
    pub bytes: Vec<u8>,
}

/// A separate domain prevents collisions with assets in the distributed kit.
#[must_use]
pub fn vault_asset_id(id: &str) -> forge_core::AssetId {
    forge_assets::governed_import::vault_asset_id(id)
}

#[cfg(test)]
mod module_collision_tests {
    use super::ModuleCollisionPolicy;

    #[test]
    fn vault_identity_keeps_the_existing_namespace() {
        let id = "demo.arbre-eclaire";
        let existing = super::vault_asset_id(id);
        assert_eq!(existing, forge_assets::governed_import::vault_asset_id(id));
        assert_eq!(existing.to_string(), "65c7370e-c994-55ff-b7fc-f9b64ce3a714");
    }

    #[test]
    fn static_primitives_must_be_meshes_owned_by_the_expected_placement() {
        let policy = ModuleCollisionPolicy::StaticTriangleMeshes;
        let parent = |entity| match entity {
            3 => Some(2),
            2 => Some(1),
            5 => Some(4),
            _ => None,
        };
        assert!(policy.selects_primitive(3, 1, true, parent));
        assert!(policy.selects_primitive(2, 1, true, parent));
        assert!(!policy.selects_primitive(3, 4, true, parent));
        assert!(!policy.selects_primitive(5, 1, true, parent));
        assert!(!policy.selects_primitive(3, 1, false, parent));
        assert!(!policy.selects_primitive(1, 1, true, parent));
        assert!(!policy.selects_primitive(6, 1, true, parent));
    }

    #[test]
    fn cycles_and_excessive_parent_depth_never_admit_a_primitive() {
        let policy = ModuleCollisionPolicy::StaticTriangleMeshes;
        assert!(!policy.selects_primitive(3, 1, true, |_| Some(3)));
        assert!(!policy.selects_primitive(130_u16, 1, true, |entity| entity.checked_sub(1)));
        assert!(policy.selects_primitive(129_u16, 1, true, |entity| entity.checked_sub(1)));
    }

    #[test]
    fn collision_policy_has_one_explicit_spelling_and_no_default() {
        let policy = ModuleCollisionPolicy::StaticTriangleMeshes;
        assert_eq!(
            serde_json::to_value(policy).unwrap(),
            "static_triangle_meshes"
        );
        for value in ["null", "\"convex\"", "\"STATIC_TRIANGLE_MESHES\"", "{}"] {
            assert!(serde_json::from_str::<ModuleCollisionPolicy>(value).is_err());
        }
    }
}

#[cfg(test)]
mod attestation_wire_tests {
    use super::*;
    use forge_assets::source_graph_bundle::derived_mask_texture::MaskTrustedIdentityAnchor;
    use forge_assets::source_graph_bundle::derived_texture::NormalPairTrustedIdentityAnchor;

    fn hash(byte: u8) -> ContentHash {
        ContentHash::from_bytes([byte; 32])
    }

    fn pair() -> NormalPairTrustedIdentityAnchor {
        NormalPairTrustedIdentityAnchor {
            identity: hash(1),
            schema_version: 2,
            source_a_png_sha256: hash(2),
            source_a_meta_sha256: hash(3),
            source_a_capture_sha256: hash(4),
            source_b_png_sha256: hash(5),
            source_b_meta_sha256: hash(6),
            source_b_capture_sha256: hash(7),
            storage_sha256: hash(8),
            width: 4,
            height: 4,
            mip_count: 3,
        }
    }

    fn mask() -> MaskTrustedIdentityAnchor {
        MaskTrustedIdentityAnchor {
            identity: hash(9),
            exr_sha256: hash(10),
            source_meta_sha256: hash(11),
            decode_receipt_sha256: hash(12),
            storage_sha256: hash(13),
            width: 4,
            height: 4,
            mip_count: 3,
        }
    }

    fn attested_report() -> VaultAttestationReport {
        VaultAttestationReport {
            schema_version: VAULT_ATTESTATION_REPORT_SCHEMA_VERSION,
            asset_id: "demo.mountain-c-abc00000000003615645591284168090".into(),
            pack_id: "demo".into(),
            pack_revision: "rev-one".into(),
            state: VaultAttestationReportState::AttestedByRegistryPin,
            absence: None,
            model_sha256: Some(hash(14)),
            registry_sha256: hash(15),
            details_sha256: hash(16),
            sidecar_sha256: Some(hash(17)),
            contract_revision: "openrpg.derived-texture-contract.v1".into(),
            entries: vec![
                VaultAttestedAnchorReport {
                    slot: 5,
                    record_index: 0,
                    family: DerivedTextureFamily::NormalPair,
                    identity: hash(1),
                    anchor: VaultTrustedAnchorWire::NormalPair(pair()),
                },
                VaultAttestedAnchorReport {
                    slot: 1,
                    record_index: 0,
                    family: DerivedTextureFamily::Mask,
                    identity: hash(9),
                    anchor: VaultTrustedAnchorWire::Mask(mask()),
                },
            ],
        }
    }

    #[test]
    fn path_free_report_round_trips_both_anchor_families() {
        let report = attested_report();
        let text = serde_json::to_string(&report).unwrap();
        assert!(!text.contains("vault_path"));
        assert!(!text.contains("originals/"));
        let decoded: VaultAttestationReport = serde_json::from_str(&text).unwrap();
        assert_eq!(decoded, report);
    }

    #[test]
    fn saved_reference_keeps_every_pin_and_refuses_divergence() {
        let report = attested_report();
        let reference = derived_reference_from_report(&report, hash(18)).unwrap();
        assert_eq!(reference.entries.len(), 2);
        assert_eq!(reference.pack_revision, "rev-one");
        assert_eq!(reference.catalog_revision, hash(18));
        verify_derived_reference(&reference, &report).unwrap();

        let mut changed = report.clone();
        changed.pack_revision = "rev-two".into();
        assert!(
            verify_derived_reference(&reference, &changed)
                .unwrap_err()
                .contains("pack")
        );

        let mut changed = report.clone();
        changed.sidecar_sha256 = Some(hash(19));
        assert!(verify_derived_reference(&reference, &changed).is_err());

        let mut changed = report.clone();
        let VaultTrustedAnchorWire::Mask(anchor) = &mut changed.entries[1].anchor else {
            panic!("mask")
        };
        anchor.storage_sha256 = hash(19);
        assert!(
            verify_derived_reference(&reference, &changed)
                .unwrap_err()
                .contains("divergentes")
        );

        let mut changed = report;
        changed.state = VaultAttestationReportState::Absent;
        assert!(verify_derived_reference(&reference, &changed).is_err());
    }

    #[test]
    fn an_unknown_field_is_never_silently_admitted() {
        let text = r#"{
            "schema_version": 2,
            "asset_id": "demo.x-abc00000000003615645591284168090",
            "pack_id": "demo",
            "pack_revision": "rev-one",
            "state": "absent",
            "absence": "no_attestation_pointer",
            "model_sha256": null,
            "registry_sha256": "0000000000000000000000000000000000000000000000000000000000000001",
            "details_sha256": "0000000000000000000000000000000000000000000000000000000000000002",
            "sidecar_sha256": null,
            "contract_revision": "openrpg.derived-texture-contract.v1",
            "entries": [],
            "vault_path": "originals/forged"
        }"#;
        assert!(serde_json::from_str::<VaultAttestationReport>(text).is_err());
    }
}
