//! Manual placements live in the authoring head, not in renderer entities or undo alone.
use super::{
    ZoneAuthoringHead,
    session::{ZoneAction, ZoneRequest},
};
use forge_core::{AssetId, CommandId, ContentHash, EntityId, Transform};
use serde::{Deserialize, Serialize};

mod local_lights;
pub use local_lights::{LocalLightAnchor, LocalLightPackageReference};

pub const MAX_MANUAL_PLACEMENTS: usize = 4096;
pub const MAX_PLACEMENT_BATCH: usize = 256;

/// Counts are per field, not mutually exclusive: one object may change several fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlacementChanges {
    pub added: usize,
    pub removed: usize,
    pub references: usize,
    pub transforms: usize,
    pub names: usize,
    pub locks: usize,
    pub unchanged: usize,
}

impl PlacementChanges {
    pub fn between(before: &[ManualPlacement], after: &[ManualPlacement]) -> Result<Self, String> {
        validate(before)?;
        validate(after)?;
        let mut result = Self::default();
        for old in before {
            let Ok(index) = after.binary_search_by_key(&old.id, |p| p.id) else {
                result.removed += 1;
                continue;
            };
            let new = &after[index];
            result.references += usize::from(
                (
                    old.asset_id,
                    old.asset_hash,
                    &old.physics,
                    &old.particles,
                    &old.local_lights,
                ) != (
                    new.asset_id,
                    new.asset_hash,
                    &new.physics,
                    &new.particles,
                    &new.local_lights,
                ),
            );
            result.transforms += usize::from(old.transform != new.transform);
            result.names += usize::from(old.name != new.name);
            result.locks += usize::from(old.locked != new.locked);
            result.unchanged += usize::from(old == new);
        }
        result.added = after
            .iter()
            .filter(|new| before.binary_search_by_key(&new.id, |p| p.id).is_err())
            .count();
        Ok(result)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicsPackageReference {
    pub schema_version: u32,
    pub carrier_sha256: ContentHash,
    pub manifest_sha256: ContentHash,
    pub package_sha256: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParticlePackageReference {
    pub schema_version: u32,
    pub carrier_sha256: ContentHash,
    pub manifest_sha256: ContentHash,
    pub package_sha256: ContentHash,
}

/// Attested derived-texture families admitted by the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DerivedTextureFamily {
    NormalPair,
    Mask,
}

/// Identity anchor of one transported normal pair. No field has a default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedNormalPairAnchor {
    pub identity: ContentHash,
    pub schema_version: u32,
    pub source_a_png_sha256: ContentHash,
    pub source_a_meta_sha256: ContentHash,
    pub source_a_capture_sha256: ContentHash,
    pub source_b_png_sha256: ContentHash,
    pub source_b_meta_sha256: ContentHash,
    pub source_b_capture_sha256: ContentHash,
    pub storage_sha256: ContentHash,
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
}

/// Identity anchor of one transported mask. No field has a default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedMaskAnchor {
    pub identity: ContentHash,
    pub exr_sha256: ContentHash,
    pub source_meta_sha256: ContentHash,
    pub decode_receipt_sha256: ContentHash,
    pub storage_sha256: ContentHash,
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DerivedTextureAnchor {
    NormalPair(DerivedNormalPairAnchor),
    Mask(DerivedMaskAnchor),
}

impl DerivedTextureAnchor {
    #[must_use]
    pub const fn identity(&self) -> ContentHash {
        match self {
            Self::NormalPair(anchor) => anchor.identity,
            Self::Mask(anchor) => anchor.identity,
        }
    }

    const fn family(&self) -> DerivedTextureFamily {
        match self {
            Self::NormalPair(_) => DerivedTextureFamily::NormalPair,
            Self::Mask(_) => DerivedTextureFamily::Mask,
        }
    }
}

/// One admitted anchor, bound to its authored slot and record index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedTextureAnchorReference {
    pub slot: u32,
    pub record_index: u32,
    pub family: DerivedTextureFamily,
    pub identity: ContentHash,
    pub anchor: DerivedTextureAnchor,
}

/// Exact Vault attestation document a placement was authored against.
///
/// The pins are supplied by the native host; no path, registry hash or module
/// hash comes from the `WebView`. A reopened placement is refused when any pin
/// differs, instead of falling back to the current sidecar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedTextureReference {
    pub schema_version: u32,
    /// Catalog card identity, as published by the Vault.
    pub card_id: String,
    pub pack_id: String,
    /// Revision of the pack the attestation belongs to.
    pub pack_revision: String,
    /// Displayed catalog page revision used to select the card.
    pub catalog_revision: ContentHash,
    /// Registry pin followed by the native host.
    pub registry_sha256: ContentHash,
    pub contract_revision: String,
    pub model_sha256: ContentHash,
    pub details_sha256: ContentHash,
    pub sidecar_sha256: ContentHash,
    pub entries: Vec<DerivedTextureAnchorReference>,
}

/// A persisted anchor reference bound to one exact manual placement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedTexturePlacementPin {
    pub placement: EntityId,
    pub asset_id: AssetId,
    pub reference: Box<DerivedTextureReference>,
}

pub const MAX_DERIVED_ANCHORS: usize = 64;
pub const MAX_DERIVED_ID_BYTES: usize = 256;
pub const MAX_DERIVED_REVISION_BYTES: usize = 128;

fn validate_anchor_geometry(width: u32, height: u32, mip_count: u32) -> Result<(), String> {
    if width == 0
        || height == 0
        || mip_count == 0
        || width > 16_384
        || height > 16_384
        || mip_count > 32
    {
        return Err("Derived texture anchor geometry is out of bounds".into());
    }
    Ok(())
}

fn validate_derived_reference(reference: &DerivedTextureReference) -> Result<(), String> {
    if reference.schema_version != 1 {
        return Err("Unsupported derived texture reference schema".into());
    }
    if reference.card_id.trim().is_empty()
        || reference.card_id.len() > MAX_DERIVED_ID_BYTES
        || reference.pack_id.trim().is_empty()
        || reference.pack_id.len() > MAX_DERIVED_ID_BYTES
        || reference.pack_revision.trim().is_empty()
        || reference.pack_revision.len() > MAX_DERIVED_REVISION_BYTES
        || reference.contract_revision.trim().is_empty()
        || reference.contract_revision.len() > MAX_DERIVED_REVISION_BYTES
    {
        return Err("Derived texture reference identity is empty or unbounded".into());
    }
    if reference.entries.is_empty() || reference.entries.len() > MAX_DERIVED_ANCHORS {
        return Err("Derived texture reference requires 1 to 64 anchors".into());
    }
    let mut previous = None;
    for entry in &reference.entries {
        if entry.family != entry.anchor.family() {
            return Err("Derived texture family differs from its anchor".into());
        }
        if entry.identity != entry.anchor.identity() {
            return Err("Derived texture anchor identity differs".into());
        }
        let (width, height, mip_count) = match &entry.anchor {
            DerivedTextureAnchor::NormalPair(anchor) => {
                (anchor.width, anchor.height, anchor.mip_count)
            }
            DerivedTextureAnchor::Mask(anchor) => (anchor.width, anchor.height, anchor.mip_count),
        };
        validate_anchor_geometry(width, height, mip_count)?;
        if previous.is_some_and(|previous| previous >= (entry.family, entry.record_index)) {
            return Err("Derived texture anchors require unique sorted records".into());
        }
        previous = Some((entry.family, entry.record_index));
    }
    Ok(())
}

fn validate_derived_pins(
    pins: Option<&[DerivedTexturePlacementPin]>,
    placements: &[ManualPlacement],
) -> Result<(), String> {
    let Some(pins) = pins else {
        return Ok(());
    };
    if pins.is_empty() || pins.len() > MAX_MANUAL_PLACEMENTS {
        return Err("Derived texture pins require 1 to 4096 placements".into());
    }
    let mut previous = None;
    for pin in pins {
        if previous.is_some_and(|previous| previous >= pin.placement) {
            return Err("Derived texture pins require unique sorted placements".into());
        }
        previous = Some(pin.placement);
        let placement = placements
            .binary_search_by_key(&pin.placement, |placement| placement.id)
            .ok()
            .and_then(|index| placements.get(index))
            .ok_or("A derived texture pin names an absent placement")?;
        if placement.asset_id != pin.asset_id || placement.asset_hash != pin.reference.model_sha256
        {
            return Err("A derived texture pin differs from its placement identity".into());
        }
        validate_derived_reference(&pin.reference)?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualPlacement {
    pub id: EntityId,
    pub name: String,
    pub asset_id: AssetId,
    /// Pin the approved artifact; this is not a filesystem path or a licence grant.
    pub asset_hash: ContentHash,
    /// Exact saved collision package for this carrier; absent on ordinary models.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physics: Option<Box<PhysicsPackageReference>>,
    /// Exact particle resources belonging to this carrier; no renderer state is saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particles: Option<Box<ParticlePackageReference>>,
    /// Reviewed source-unit lights and their authored model-relative anchors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_lights: Option<Box<LocalLightPackageReference>>,
    pub transform: Transform,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlacementEdit {
    /// One reviewed operation, one inverse; never a sequence of partial inserts.
    InsertMany {
        placements: Vec<ManualPlacement>,
    },
    Insert {
        placement: ManualPlacement,
    },
    /// One insertion that also persists the exact Vault attestation pins.
    InsertAttested {
        placement: ManualPlacement,
        derived: Box<DerivedTexturePlacementPin>,
    },
    /// Copy the pinned source, not its identity or its lock, at an explicit transform.
    Duplicate {
        source_id: EntityId,
        id: EntityId,
        transform: Transform,
    },
    Transform {
        id: EntityId,
        transform: Transform,
    },
    /// Explicit replacement of a reviewed pin; all authored transforms remain intact.
    ReplaceAsset {
        ids: Vec<EntityId>,
        expected_asset_id: AssetId,
        expected_asset_hash: ContentHash,
        asset_id: AssetId,
        asset_hash: ContentHash,
    },
    /// Replace the complete reviewed reference, including an explicit absence
    /// of a collision package. Never silently keep or drop the previous package.
    ReplacePinnedAsset {
        ids: Vec<EntityId>,
        expected_asset_id: AssetId,
        expected_asset_hash: ContentHash,
        expected_physics: Option<Box<PhysicsPackageReference>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_particles: Option<Box<ParticlePackageReference>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_local_lights: Option<Box<LocalLightPackageReference>>,
        asset_id: AssetId,
        asset_hash: ContentHash,
        physics: Option<Box<PhysicsPackageReference>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        particles: Option<Box<ParticlePackageReference>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        local_lights: Option<Box<LocalLightPackageReference>>,
    },
    SetLocked {
        id: EntityId,
        locked: bool,
    },
    Remove {
        id: EntityId,
    },
}

pub(super) fn validate_with_pins(
    placements: &[ManualPlacement],
    pins: Option<&[DerivedTexturePlacementPin]>,
) -> Result<(), String> {
    validate(placements)?;
    validate_derived_pins(pins, placements)
}

pub(super) fn validate(placements: &[ManualPlacement]) -> Result<(), String> {
    if placements.len() > MAX_MANUAL_PLACEMENTS {
        return Err("Manual placement limit exceeded".into());
    }
    let mut previous = None;
    for placement in placements {
        if previous.is_some_and(|id| id >= placement.id) {
            return Err("Manual placements require unique sorted IDs".into());
        }
        previous = Some(placement.id);
        if placement.name.trim().is_empty() || placement.name.len() > 128 {
            return Err("Placement name must be nonempty and bounded".into());
        }
        placement.transform.validate().map_err(|e| e.to_string())?;
        if placement.physics.as_ref().is_some_and(|physics| {
            physics.schema_version != 1 || physics.carrier_sha256 != placement.asset_hash
        }) {
            return Err("Physics reference must pin the placement carrier".into());
        }
        if placement.particles.as_ref().is_some_and(|particles| {
            particles.schema_version != 1 || particles.carrier_sha256 != placement.asset_hash
        }) {
            return Err("Particle reference must pin the placement carrier".into());
        }
        if let Some(lights) = &placement.local_lights {
            lights.validate(placement.asset_hash)?;
        }
    }
    Ok(())
}

pub(super) fn validate_locks(
    before: &[ManualPlacement],
    after: &[ManualPlacement],
) -> Result<(), String> {
    for old in before.iter().filter(|p| p.locked) {
        let Some(new) = after.iter().find(|p| p.id == old.id) else {
            return Err("Unlock placement before removing it".into());
        };
        let mut unlocked = old.clone();
        unlocked.locked = new.locked;
        if &unlocked != new {
            return Err("Unlock placement before changing it".into());
        }
    }
    Ok(())
}

fn allow_replacement(ids: &[EntityId], pins: &[DerivedTexturePlacementPin]) -> Result<(), String> {
    if ids
        .iter()
        .any(|id| pins.iter().any(|pin| pin.placement == *id))
    {
        return Err(
            "Replacing an attested placement requires explicit derived texture anchors".into(),
        );
    }
    Ok(())
}

fn duplicate_placement(
    placements: &mut Vec<ManualPlacement>,
    pins: &mut Vec<DerivedTexturePlacementPin>,
    source_id: EntityId,
    id: EntityId,
    transform: Transform,
) -> Result<(), String> {
    if placements.iter().any(|p| p.id == id) || pins.iter().any(|pin| pin.placement == id) {
        return Err("Placement ID already exists".into());
    }
    let mut copy = placements
        .iter()
        .find(|p| p.id == source_id)
        .cloned()
        .ok_or("Unknown placement ID")?;
    copy.id = id;
    copy.transform = transform;
    copy.locked = false;
    placements.push(copy);
    placements.sort_by_key(|p| p.id);
    if let Some(pin) = pins.iter().find(|pin| pin.placement == source_id) {
        let mut copy = pin.clone();
        copy.placement = id;
        pins.push(copy);
        pins.sort_by_key(|pin| pin.placement);
    }

    Ok(())
}

fn insert_placement(
    placements: &mut Vec<ManualPlacement>,
    pins: &mut Vec<DerivedTexturePlacementPin>,
    placement: ManualPlacement,
    derived: Option<DerivedTexturePlacementPin>,
) -> Result<(), String> {
    if placements.iter().any(|p| p.id == placement.id)
        || pins.iter().any(|pin| pin.placement == placement.id)
    {
        return Err("Placement ID already exists".into());
    }
    if let Some(derived) = derived {
        if derived.placement != placement.id
            || derived.asset_id != placement.asset_id
            || derived.reference.model_sha256 != placement.asset_hash
        {
            return Err("Attested placement pins differ from the placement".into());
        }
        validate_derived_reference(&derived.reference)?;
        pins.push(derived);
        pins.sort_by_key(|pin| pin.placement);
    }
    placements.push(placement);
    placements.sort_by_key(|p| p.id);
    Ok(())
}

impl ZoneAuthoringHead {
    pub fn prepare_placement(
        &self,
        command_id: CommandId,
        edit: PlacementEdit,
    ) -> Result<ZoneRequest, String> {
        let expected_hash = self.content_hash()?;
        let mut corrections = self.corrections.clone();
        let mut pins = corrections.derived_texture_pins.take().unwrap_or_default();
        {
            let placements = corrections.placements.get_or_insert_with(Vec::new);
            match edit {
                PlacementEdit::InsertMany {
                    placements: additions,
                } => {
                    if additions.is_empty() || additions.len() > MAX_PLACEMENT_BATCH {
                        return Err("Placement batch requires 1 to 256 objects".into());
                    }
                    if additions
                        .iter()
                        .any(|placement| pins.iter().any(|pin| pin.placement == placement.id))
                    {
                        return Err("Placement carries a stale derived texture pin".into());
                    }
                    placements.extend(additions);
                    placements.sort_by_key(|p| p.id);
                }
                PlacementEdit::Duplicate {
                    source_id,
                    id,
                    transform,
                } => {
                    duplicate_placement(placements, &mut pins, source_id, id, transform)?;
                }
                PlacementEdit::Insert { placement } => {
                    insert_placement(placements, &mut pins, placement, None)?;
                }
                PlacementEdit::InsertAttested { placement, derived } => {
                    insert_placement(placements, &mut pins, placement, Some(*derived))?;
                }
                PlacementEdit::Transform { id, transform } => {
                    find(placements, id)?.transform = transform;
                }
                PlacementEdit::ReplaceAsset {
                    ids,
                    expected_asset_id,
                    expected_asset_hash,
                    asset_id,
                    asset_hash,
                } => {
                    allow_replacement(&ids, &pins)?;
                    replace_asset(
                        placements,
                        ids,
                        (expected_asset_id, expected_asset_hash),
                        (asset_id, asset_hash),
                    )?;
                }
                PlacementEdit::ReplacePinnedAsset {
                    ids,
                    expected_asset_id,
                    expected_asset_hash,
                    expected_physics,
                    expected_particles,
                    expected_local_lights,
                    asset_id,
                    asset_hash,
                    physics,
                    particles,
                    local_lights,
                } => {
                    allow_replacement(&ids, &pins)?;
                    replace_pinned_asset(
                        placements,
                        ids,
                        &(
                            expected_asset_id,
                            expected_asset_hash,
                            expected_physics,
                            expected_particles,
                            expected_local_lights,
                        ),
                        &(asset_id, asset_hash, physics, particles, local_lights),
                    )?;
                }
                PlacementEdit::SetLocked { id, locked } => find(placements, id)?.locked = locked,
                PlacementEdit::Remove { id } => {
                    find(placements, id)?;
                    placements.retain(|p| p.id != id);
                    pins.retain(|pin| pin.placement != id);
                }
            }
            validate_locks(
                self.corrections.placements.as_deref().unwrap_or_default(),
                placements,
            )?;
            validate_with_pins(placements, (!pins.is_empty()).then_some(pins.as_slice()))?;
        }
        corrections.derived_texture_pins = (!pins.is_empty()).then_some(pins);
        Ok(ZoneRequest {
            command_id,
            expected_hash,
            expected_revision: self.revision,
            action: ZoneAction::edit(corrections),
        })
    }
}

fn find(placements: &mut [ManualPlacement], id: EntityId) -> Result<&mut ManualPlacement, String> {
    placements
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or_else(|| "Unknown placement ID".into())
}

type ReplacementPin = (
    AssetId,
    ContentHash,
    Option<Box<PhysicsPackageReference>>,
    Option<Box<ParticlePackageReference>>,
    Option<Box<LocalLightPackageReference>>,
);

fn replace_pinned_asset(
    placements: &mut [ManualPlacement],
    mut ids: Vec<EntityId>,
    expected: &ReplacementPin,
    target: &ReplacementPin,
) -> Result<(), String> {
    if ids.is_empty() || ids.len() > MAX_PLACEMENT_BATCH {
        return Err("Asset replacement requires 1 to 256 objects".into());
    }
    ids.sort_unstable();
    if ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("Asset replacement requires unique object IDs".into());
    }
    if expected == target {
        return Err("Choose a different asset or physics reference".into());
    }
    for id in ids {
        let placement = find(placements, id)?;
        if (
            placement.asset_id,
            placement.asset_hash,
            &placement.physics,
            &placement.particles,
            &placement.local_lights,
        ) != (
            expected.0,
            expected.1,
            &expected.2,
            &expected.3,
            &expected.4,
        ) {
            return Err("Placement reference changed; review replacement again".into());
        }
        placement.asset_id = target.0;
        placement.asset_hash = target.1;
        placement.physics.clone_from(&target.2);
        placement.particles.clone_from(&target.3);
        placement.local_lights.clone_from(&target.4);
    }
    Ok(())
}

fn replace_asset(
    placements: &mut [ManualPlacement],
    mut ids: Vec<EntityId>,
    expected: (AssetId, ContentHash),
    target: (AssetId, ContentHash),
) -> Result<(), String> {
    if ids.is_empty() || ids.len() > MAX_PLACEMENT_BATCH {
        return Err("Asset replacement requires 1 to 256 objects".into());
    }
    ids.sort_unstable();
    if ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("Asset replacement requires unique object IDs".into());
    }
    if expected == target {
        return Err("Choose a different asset reference".into());
    }
    for id in ids {
        let placement = find(placements, id)?;
        if placement.physics.is_some()
            || placement.particles.is_some()
            || placement.local_lights.is_some()
        {
            return Err(
                "Replacing this asset requires explicitly reviewed companion references".into(),
            );
        }
        if (placement.asset_id, placement.asset_hash) != expected {
            return Err("Placement asset changed; review replacement again".into());
        }
        placement.asset_id = target.0;
        placement.asset_hash = target.1;
    }
    Ok(())
}
