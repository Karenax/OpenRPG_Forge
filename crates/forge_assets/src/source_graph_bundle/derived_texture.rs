//! Attested derived textures, kept separate from native capture storage.
//!
//! This slice admits one operation, `normal_pair_rgba8`, under two envelope
//! schema versions: two RGBA8 render-to-texture rows composed byte for byte
//! into one RGBA8 mip chain. The module performs no I/O; callers provide the
//! exact referenced bytes through `views`, indexed by
//! `SourceGraphBlob::buffer_view`.
//!
//! Schema version 1 is unchanged: source A carries its two data lanes in `G`
//! and `A`, source B in `R` and `G`, and the derived bytes are `R = A.G`,
//! `G = B.R`, `B = A.A`, `A = B.G`. Schema version 2 admits exactly the
//! separate-per-source layout `R = A.A`, `G = A.G`, `B = B.A`, `A = B.G`,
//! recorded by the 2026-12-15 lot100 lane-check receipt for reconstructed
//! individual-source captures. Each version admits only its own map and
//! refuses the other's. These are byte layouts, not a normal decode, an `X`/`Y`
//! semantic claim, capture provenance, or a GPU sampling proof. A further
//! layout requires another schema version; it is not a silent relaxation of
//! either version.
//!
//! Integrity admission grants no GPU, sampler, renderer, HDRP, Studio, runtime
//! or asset qualification. `ImportedTextureStorage`, `NativeCaptureProtocol`
//! and the BC6H guard keep their objects and refusals unchanged: this module
//! cannot represent a native protocol, and its source rows are explicitly
//! derived. The material contract and loader are not extended here.
//!
//! `NormalPairRgba8Texture::verify_trusted_identity` is a separate, opt-in
//! comparison: it re-runs `validate_integrity` on the caller-supplied `views`
//! on every call, then checks the admitted record against an anchor that must
//! be authenticated outside the GLB. A `DerivedTextureAdmission` is never
//! accepted as proof: its fields are public. There is no default anchor, and a
//! match proves neither licence provenance nor a GPU, renderer or asset
//! qualification.
//!
//! Known limit of this slice: PNG admission is structural (signature, `IHDR`,
//! critical chunks, `IDAT` presence and exact end-of-file). `IDAT` inflation,
//! CRC verification, source import format and normal decoding are out of
//! scope, so a valid hash proves the exact bytes, not their visual meaning.
use super::SourceGraphBlob;
use forge_core::{ContentHash, bytes_sha256};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Historical schema version 1 of this derived-texture envelope. It admits
/// only [`NormalPairChannelMap::ADMITTED`] and its identities are unchanged.
pub const DERIVED_TEXTURE_SCHEMA_VERSION: u32 = 1;
/// Schema version 2 of the same envelope. It admits only
/// [`NormalPairChannelMap::ADMITTED_V2`] and otherwise keeps every source,
/// storage, sampler and identity rule of version 1.
pub const DERIVED_TEXTURE_SCHEMA_VERSION_V2: u32 = 2;
/// The only operation admitted by both schema versions.
pub const NORMAL_PAIR_RGBA8_OPERATION: &str = "normal_pair_rgba8";
/// Largest admitted source or derived extent.
pub const MAX_DERIVED_TEXTURE_DIMENSION: u32 = 16_384;
/// Largest admitted mip count.
pub const MAX_DERIVED_TEXTURE_MIPS: usize = 32;
/// Largest admitted concatenated RGBA8 storage.
pub const MAX_DERIVED_TEXTURE_STORAGE_BYTES: u64 = 512 * 1024 * 1024;

/// Versioned derived-texture family. Unknown operations are refused by the
/// wire format; both envelope versions use the single `normal_pair_rgba8`
/// operation and are distinguished by `schema_version`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum DerivedTexture {
    NormalPairRgba8(NormalPairRgba8Texture),
}

impl DerivedTexture {
    /// Validate every referenced byte, identity and mip level.
    pub fn validate_integrity(
        &self,
        views: &[&[u8]],
    ) -> Result<DerivedTextureAdmission, DerivedTextureError> {
        match self {
            Self::NormalPairRgba8(texture) => texture.validate_integrity(views),
        }
    }
}

/// A two-source RGBA8 normal pair, composed mip by mip without filtering.
///
/// Version 1 admits only [`NormalPairChannelMap::ADMITTED`]; version 2 admits
/// only [`NormalPairChannelMap::ADMITTED_V2`]. Every other rule, including the
/// identity recomputation, is shared. Neither version proves capture
/// provenance, normal semantics or rendered output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairRgba8Texture {
    /// Envelope schema version: 1 or 2. Each version admits exactly one
    /// channel map and refuses the other.
    pub schema_version: u32,
    pub source_a: NormalPairSource,
    pub source_b: NormalPairSource,
    pub channel_map: NormalPairChannelMap,
    pub derived: NormalPairStorage,
    /// Canonical fingerprint over both sources, the admitted layout,
    /// dimensions, sampler and exact derived storage bytes. Per-mip rows are
    /// validated separately and are not a second identity input. The domain
    /// tag and field order are those of schema version 1, whose identities are
    /// bit-for-bit unchanged; the envelope version is hashed in, separating
    /// version 2.
    pub identity: ContentHash,
}

impl NormalPairRgba8Texture {
    /// Recompute and check the exact composition, hashes, mips and identity.
    ///
    /// The source captures are derived RGBA8 rows, never native captures.
    pub fn validate_integrity(
        &self,
        views: &[&[u8]],
    ) -> Result<DerivedTextureAdmission, DerivedTextureError> {
        let channel_map = admitted_channel_map(self.schema_version)?;
        if self.channel_map != channel_map {
            return Err(DerivedTextureError::ChannelLayout);
        }
        self.derived.sampler.validate()?;
        let first_guid = parse_guid(&self.source_a.texture_guid)?;
        let second_guid = parse_guid(&self.source_b.texture_guid)?;
        if first_guid == second_guid || self.source_a.png.sha256 == self.source_b.png.sha256 {
            return Err(DerivedTextureError::SourceIdentity);
        }
        let derived_bytes = read_blob(&self.derived.storage, views)?;
        let plan = validate_chain(
            self.derived.width,
            self.derived.height,
            &self.derived.mips,
            derived_bytes,
        )?;
        let first_bytes = validate_source(&self.source_a, views, &plan)?;
        let second_bytes = validate_source(&self.source_b, views, &plan)?;
        validate_non_lane_alpha(channel_map, NormalPairSourceRole::A, first_bytes)?;
        validate_non_lane_alpha(channel_map, NormalPairSourceRole::B, second_bytes)?;
        verify_lane_equations(channel_map, &plan, derived_bytes, first_bytes, second_bytes)?;
        let identity = normal_pair_identity(self, first_guid, second_guid);
        if identity != self.identity {
            return Err(DerivedTextureError::Identity);
        }
        Ok(DerivedTextureAdmission {
            levels: u32::try_from(plan.levels.len()).map_err(|_| DerivedTextureError::Limit)?,
            total_texels: plan.total_texels,
            total_bytes: plan.total_bytes,
            identity,
        })
    }

    /// Compare an admitted record with a caller-supplied trust anchor.
    ///
    /// The referenced bytes are re-validated through [`Self::validate_integrity`]
    /// on every call, so the hashes declared by the record are always checked
    /// against `views`. A [`DerivedTextureAdmission`] is deliberately not
    /// accepted here: its fields are public, any caller can forge one, and it
    /// therefore proves nothing. The anchor is expected to come from an
    /// independent, authenticated receipt rather than from the GLB being
    /// checked; the schema version, both ordered source rows, the derived
    /// storage, the dimensions and the mip count must all agree. The sampler
    /// and channel map are pinned, so they cannot diverge without the identity
    /// or sampler admission already refusing. A match grants no licence,
    /// sampler, GPU, renderer or asset verdict.
    pub fn verify_trusted_identity(
        &self,
        views: &[&[u8]],
        anchor: &NormalPairTrustedIdentityAnchor,
    ) -> Result<(), DerivedTextureError> {
        let admission = self.validate_integrity(views)?;
        let mip_count =
            u32::try_from(self.derived.mips.len()).map_err(|_| DerivedTextureError::Limit)?;
        let first_guid = parse_guid(&self.source_a.texture_guid)?;
        let second_guid = parse_guid(&self.source_b.texture_guid)?;
        if admission.identity != self.identity
            || admission.levels != mip_count
            || normal_pair_identity(self, first_guid, second_guid) != self.identity
        {
            return Err(DerivedTextureError::Identity);
        }
        if anchor.identity != self.identity
            || anchor.schema_version != self.schema_version
            || anchor.source_a_png_sha256 != self.source_a.png.sha256
            || anchor.source_a_meta_sha256 != self.source_a.source_meta.sha256
            || anchor.source_a_capture_sha256 != self.source_a.capture.sha256
            || anchor.source_b_png_sha256 != self.source_b.png.sha256
            || anchor.source_b_meta_sha256 != self.source_b.source_meta.sha256
            || anchor.source_b_capture_sha256 != self.source_b.capture.sha256
            || anchor.storage_sha256 != self.derived.storage.sha256
            || anchor.width != self.derived.width
            || anchor.height != self.derived.height
            || anchor.mip_count != mip_count
        {
            return Err(DerivedTextureError::TrustedIdentity);
        }
        Ok(())
    }
}

/// The single map admitted by each envelope version.
fn admitted_channel_map(schema_version: u32) -> Result<NormalPairChannelMap, DerivedTextureError> {
    match schema_version {
        DERIVED_TEXTURE_SCHEMA_VERSION => Ok(NormalPairChannelMap::ADMITTED),
        DERIVED_TEXTURE_SCHEMA_VERSION_V2 => Ok(NormalPairChannelMap::ADMITTED_V2),
        _ => Err(DerivedTextureError::Schema),
    }
}

/// One pair source: original PNG/meta identity plus its derived RGBA8 row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairSource {
    /// 32 lowercase hexadecimal Unity GUID, bound to the metadata's single
    /// `guid:` line.
    pub texture_guid: String,
    pub png: SourceGraphBlob,
    pub source_meta: SourceGraphBlob,
    /// Linear RGBA8 render-to-RGBA8 row. This is never a native capture.
    pub capture: SourceGraphBlob,
    /// Full chain, level 0 first, contiguous and without trailing bytes.
    pub capture_mips: Vec<NormalPairMip>,
}

/// The composed linear, non-sRGB RGBA8 storage and its pinned sampler declaration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairStorage {
    pub storage: SourceGraphBlob,
    pub width: u32,
    pub height: u32,
    /// Full chain, level 0 first, contiguous and without trailing bytes.
    pub mips: Vec<NormalPairMip>,
    pub sampler: NormalPairSampler,
}

/// One contiguous RGBA8 mip level; its position is the level index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairMip {
    pub width: u32,
    pub height: u32,
    pub offset: u64,
    pub bytes: u64,
    pub sha256: ContentHash,
}

/// Declared candidate sampler. It is not a GPU filtering proof.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairSampler {
    pub filter_mode: u8,
    pub wrap: [u8; 3],
    pub anisotropy: u8,
    pub mip_bias: f64,
}

impl NormalPairSampler {
    /// The only sampler admitted by both schema versions, matching the recorded
    /// source imports: `filterMode` 1, wrap 0, `aniso` 1, `mipBias` 0.
    pub const PINNED: Self = Self {
        filter_mode: 1,
        wrap: [0; 3],
        anisotropy: 1,
        mip_bias: 0.0,
    };

    fn validate(self) -> Result<(), DerivedTextureError> {
        if self.filter_mode != Self::PINNED.filter_mode
            || self.wrap != Self::PINNED.wrap
            || self.anisotropy != Self::PINNED.anisotropy
            || self.mip_bias.to_bits() != Self::PINNED.mip_bias.to_bits()
        {
            return Err(DerivedTextureError::Sampler);
        }
        Ok(())
    }
}

/// A source role in the pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalPairSourceRole {
    A,
    B,
}

impl NormalPairSourceRole {
    #[must_use]
    const fn index(self) -> u8 {
        match self {
            Self::A => 0,
            Self::B => 1,
        }
    }
}

/// One RGBA8 channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalPairChannel {
    R,
    G,
    B,
    A,
}

impl NormalPairChannel {
    /// Zero-based channel index in an RGBA8 texel.
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::R => 0,
            Self::G => 1,
            Self::B => 2,
            Self::A => 3,
        }
    }
}

/// One declared source channel bound to one derived output channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairLane {
    pub source: NormalPairSourceRole,
    pub channel: NormalPairChannel,
}

/// Byte layout of the derived RGBA8 texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairChannelMap {
    pub r: NormalPairLane,
    pub g: NormalPairLane,
    pub b: NormalPairLane,
    pub a: NormalPairLane,
}

impl NormalPairChannelMap {
    /// The only layout admitted by schema version 1, preserved unchanged from
    /// the historical two-source packed interpretation measured on the
    /// `Mountain_C` receipts and the bounded Rust prototype. It is not reused
    /// by version 2.
    pub const ADMITTED: Self = Self {
        r: NormalPairLane {
            source: NormalPairSourceRole::A,
            channel: NormalPairChannel::G,
        },
        g: NormalPairLane {
            source: NormalPairSourceRole::B,
            channel: NormalPairChannel::R,
        },
        b: NormalPairLane {
            source: NormalPairSourceRole::A,
            channel: NormalPairChannel::A,
        },
        a: NormalPairLane {
            source: NormalPairSourceRole::B,
            channel: NormalPairChannel::G,
        },
    };

    /// The only layout admitted by schema version 2: separate per-source RGBA8
    /// captures carry their data lanes in alpha and green, so the derived bytes
    /// are `R = A.A`, `G = A.G`, `B = B.A`, `A = B.G`. The 2026-12-15 lot100
    /// lane-check receipt records this layout for reconstructed individual-
    /// source captures. It remains a byte layout, not capture provenance or a
    /// render proof.
    pub const ADMITTED_V2: Self = Self {
        r: NormalPairLane {
            source: NormalPairSourceRole::A,
            channel: NormalPairChannel::A,
        },
        g: NormalPairLane {
            source: NormalPairSourceRole::A,
            channel: NormalPairChannel::G,
        },
        b: NormalPairLane {
            source: NormalPairSourceRole::B,
            channel: NormalPairChannel::A,
        },
        a: NormalPairLane {
            source: NormalPairSourceRole::B,
            channel: NormalPairChannel::G,
        },
    };

    #[must_use]
    const fn outputs(self) -> [NormalPairLane; 4] {
        [self.r, self.g, self.b, self.a]
    }

    #[must_use]
    fn uses_alpha(self, source: NormalPairSourceRole) -> bool {
        self.outputs()
            .iter()
            .any(|lane| lane.source == source && lane.channel == NormalPairChannel::A)
    }
}

/// Typed refusal for a derived-texture contract.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum DerivedTextureError {
    #[error("derived texture schema version is not admitted")]
    Schema,
    #[error("source GUIDs or source identities are duplicated or malformed")]
    SourceIdentity,
    #[error("source metadata is not the admitted TextureImporter document")]
    SourceMetadata,
    #[error("a referenced blob view is absent")]
    MissingBlob,
    #[error("a blob or mip SHA-256 differs from its declared bytes")]
    Hash,
    #[error("a source PNG is not the admitted 8-bit RGBA layout")]
    Png,
    #[error("source or derived dimensions do not match the admitted chain")]
    Dimensions,
    #[error("the mip chain is not the exact contiguous RGBA8 chain")]
    MipChain,
    #[error("the sampler is not the pinned declaration")]
    Sampler,
    #[error("the channel map is not the layout admitted by its schema version")]
    ChannelLayout,
    #[error("a non-lane alpha channel is not opaque")]
    NonLaneAlpha,
    #[error("a derived texel does not reproduce its source lanes")]
    ByteExact,
    #[error("the declared derived identity differs from its recomputation")]
    Identity,
    #[error("the trusted identity anchor diverges from the admitted derived texture")]
    TrustedIdentity,
    #[error("the derived storage exceeds the admitted bound")]
    Limit,
}

/// Successful integrity admission. It is not a GPU, sampler or asset verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DerivedTextureAdmission {
    pub levels: u32,
    pub total_texels: u64,
    pub total_bytes: u64,
    pub identity: ContentHash,
}

/// Caller-supplied identity of one attested normal pair, authenticated outside
/// the GLB. No field has a default; every field must agree with the admitted
/// record.
///
/// The provider is responsible for authenticating this anchor by its own
/// means. A match does not prove licence provenance or any GPU result, and it
/// is not a sampler or channel-layout claim beyond the pinned declarations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalPairTrustedIdentityAnchor {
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct PlannedLevel {
    width: u32,
    height: u32,
    offset: u64,
    bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ChainPlan {
    width: u32,
    height: u32,
    levels: Vec<PlannedLevel>,
    total_texels: u64,
    total_bytes: u64,
}

fn read_blob<'a>(
    blob: &SourceGraphBlob,
    views: &'a [&[u8]],
) -> Result<&'a [u8], DerivedTextureError> {
    let bytes = views
        .get(blob.buffer_view)
        .copied()
        .ok_or(DerivedTextureError::MissingBlob)?;
    if bytes_sha256(bytes) != blob.sha256 {
        return Err(DerivedTextureError::Hash);
    }
    Ok(bytes)
}

fn parse_guid(text: &str) -> Result<[u8; 16], DerivedTextureError> {
    let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() || pairs.len() != 16 {
        return Err(DerivedTextureError::SourceIdentity);
    }
    let mut bytes = [0u8; 16];
    for (index, pair) in pairs.iter().enumerate() {
        let high = hex_nibble(pair[0]).ok_or(DerivedTextureError::SourceIdentity)?;
        let low = hex_nibble(pair[1]).ok_or(DerivedTextureError::SourceIdentity)?;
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

fn validate_chain(
    width: u32,
    height: u32,
    mips: &[NormalPairMip],
    storage: &[u8],
) -> Result<ChainPlan, DerivedTextureError> {
    if width != height
        || !width.is_power_of_two()
        || !(2..=MAX_DERIVED_TEXTURE_DIMENSION).contains(&width)
    {
        return Err(DerivedTextureError::Dimensions);
    }
    let expected_levels =
        usize::try_from(width.trailing_zeros() + 1).map_err(|_| DerivedTextureError::Limit)?;
    if mips.len() != expected_levels || mips.len() > MAX_DERIVED_TEXTURE_MIPS {
        return Err(DerivedTextureError::MipChain);
    }
    if u64::try_from(storage.len()).map_err(|_| DerivedTextureError::Limit)?
        > MAX_DERIVED_TEXTURE_STORAGE_BYTES
    {
        return Err(DerivedTextureError::Limit);
    }
    let mut levels = Vec::with_capacity(mips.len());
    let mut offset = 0u64;
    let mut total_texels = 0u64;
    for (index, mip) in mips.iter().enumerate() {
        let shift = u32::try_from(index).map_err(|_| DerivedTextureError::Limit)?;
        let expected_width = (width >> shift).max(1);
        let expected_height = (height >> shift).max(1);
        let texels = u64::from(expected_width)
            .checked_mul(u64::from(expected_height))
            .ok_or(DerivedTextureError::Limit)?;
        let bytes = texels.checked_mul(4).ok_or(DerivedTextureError::Limit)?;
        if mip.width != expected_width
            || mip.height != expected_height
            || mip.offset != offset
            || mip.bytes != bytes
        {
            return Err(DerivedTextureError::MipChain);
        }
        let end = offset
            .checked_add(bytes)
            .ok_or(DerivedTextureError::Limit)?;
        let start_index = usize::try_from(offset).map_err(|_| DerivedTextureError::Limit)?;
        let end_index = usize::try_from(end).map_err(|_| DerivedTextureError::Limit)?;
        let slice = storage
            .get(start_index..end_index)
            .ok_or(DerivedTextureError::MipChain)?;
        if bytes_sha256(slice) != mip.sha256 {
            return Err(DerivedTextureError::Hash);
        }
        levels.push(PlannedLevel {
            width: expected_width,
            height: expected_height,
            offset,
            bytes,
        });
        total_texels = total_texels
            .checked_add(texels)
            .ok_or(DerivedTextureError::Limit)?;
        offset = end;
    }
    if offset != u64::try_from(storage.len()).map_err(|_| DerivedTextureError::Limit)? {
        return Err(DerivedTextureError::MipChain);
    }
    Ok(ChainPlan {
        width,
        height,
        levels,
        total_texels,
        total_bytes: offset,
    })
}

fn validate_source<'a>(
    source: &NormalPairSource,
    views: &'a [&[u8]],
    expected: &ChainPlan,
) -> Result<&'a [u8], DerivedTextureError> {
    let png = read_blob(&source.png, views)?;
    inspect_png(png, expected.width, expected.height)?;
    let meta = read_blob(&source.source_meta, views)?;
    validate_meta(meta, &source.texture_guid)?;
    let storage = read_blob(&source.capture, views)?;
    let plan = validate_chain(
        expected.width,
        expected.height,
        &source.capture_mips,
        storage,
    )?;
    if &plan != expected {
        return Err(DerivedTextureError::MipChain);
    }
    Ok(storage)
}

fn validate_non_lane_alpha(
    map: NormalPairChannelMap,
    source: NormalPairSourceRole,
    storage: &[u8],
) -> Result<(), DerivedTextureError> {
    if map.uses_alpha(source) {
        return Ok(());
    }
    if storage
        .as_chunks::<4>()
        .0
        .iter()
        .any(|texel| texel[3] != 255)
    {
        return Err(DerivedTextureError::NonLaneAlpha);
    }
    Ok(())
}

fn verify_lane_equations(
    map: NormalPairChannelMap,
    plan: &ChainPlan,
    derived: &[u8],
    first: &[u8],
    second: &[u8],
) -> Result<(), DerivedTextureError> {
    let outputs = map.outputs();
    for level in &plan.levels {
        let range = level_range(level)?;
        let derived_level = derived
            .get(range.clone())
            .ok_or(DerivedTextureError::MipChain)?;
        let first_level = first
            .get(range.clone())
            .ok_or(DerivedTextureError::MipChain)?;
        let second_level = second.get(range).ok_or(DerivedTextureError::MipChain)?;
        for ((derived_texel, first_texel), second_texel) in derived_level
            .as_chunks::<4>()
            .0
            .iter()
            .zip(first_level.as_chunks::<4>().0)
            .zip(second_level.as_chunks::<4>().0)
        {
            for (output, lane) in outputs.iter().enumerate() {
                let texel = match lane.source {
                    NormalPairSourceRole::A => first_texel,
                    NormalPairSourceRole::B => second_texel,
                };
                if derived_texel[output] != texel[usize::from(lane.channel.index())] {
                    return Err(DerivedTextureError::ByteExact);
                }
            }
        }
    }
    Ok(())
}

fn level_range(level: &PlannedLevel) -> Result<std::ops::Range<usize>, DerivedTextureError> {
    let start = usize::try_from(level.offset).map_err(|_| DerivedTextureError::Limit)?;
    let end = level
        .offset
        .checked_add(level.bytes)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or(DerivedTextureError::Limit)?;
    Ok(start..end)
}

fn inspect_png(
    bytes: &[u8],
    expected_width: u32,
    expected_height: u32,
) -> Result<(), DerivedTextureError> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() < 33 || bytes.get(..8) != Some(&SIGNATURE[..]) {
        return Err(DerivedTextureError::Png);
    }
    let mut offset = 8usize;
    let mut first_chunk = true;
    let mut saw_header = false;
    let mut saw_end = false;
    let mut idat_bytes = 0u64;
    while offset + 12 <= bytes.len() {
        let length = u32::from_be_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| DerivedTextureError::Png)?,
        );
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(usize::try_from(length).map_err(|_| DerivedTextureError::Png)?)
            .ok_or(DerivedTextureError::Png)?;
        let chunk_end = data_end.checked_add(4).ok_or(DerivedTextureError::Png)?;
        if chunk_end > bytes.len() {
            return Err(DerivedTextureError::Png);
        }
        if first_chunk {
            if kind != &b"IHDR"[..] {
                return Err(DerivedTextureError::Png);
            }
            first_chunk = false;
        }
        if kind == &b"IHDR"[..] {
            if saw_header || length != 13 {
                return Err(DerivedTextureError::Png);
            }
            let data = &bytes[data_start..data_end];
            let width = u32::from_be_bytes(
                data[0..4]
                    .try_into()
                    .map_err(|_| DerivedTextureError::Png)?,
            );
            let height = u32::from_be_bytes(
                data[4..8]
                    .try_into()
                    .map_err(|_| DerivedTextureError::Png)?,
            );
            if width != expected_width || height != expected_height {
                return Err(DerivedTextureError::Dimensions);
            }
            if data[8] != 8 || data[9] != 6 || data[10..13] != [0, 0, 0] {
                return Err(DerivedTextureError::Png);
            }
            saw_header = true;
        } else if kind == &b"IDAT"[..] {
            idat_bytes = idat_bytes
                .checked_add(u64::from(length))
                .ok_or(DerivedTextureError::Limit)?;
        } else if kind == &b"IEND"[..] {
            if length != 0 {
                return Err(DerivedTextureError::Png);
            }
            saw_end = true;
            offset = chunk_end;
            break;
        } else if kind == &b"PLTE"[..] || kind == &b"tRNS"[..] || kind[0].is_ascii_uppercase() {
            return Err(DerivedTextureError::Png);
        }
        offset = chunk_end;
    }
    if !saw_header || !saw_end || idat_bytes == 0 || offset != bytes.len() {
        return Err(DerivedTextureError::Png);
    }
    Ok(())
}

fn validate_meta(bytes: &[u8], texture_guid: &str) -> Result<(), DerivedTextureError> {
    if bytes.len() > 1024 * 1024 {
        return Err(DerivedTextureError::SourceMetadata);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| DerivedTextureError::SourceMetadata)?;
    if text.contains('\0') {
        return Err(DerivedTextureError::SourceMetadata);
    }
    let mut importer = false;
    let mut srgb = false;
    let mut texture_type = false;
    let mut mipmaps = false;
    let mut guid_count = 0u32;
    let mut guid_value = None;
    for line in text.lines() {
        if line == "TextureImporter:" {
            importer = true;
        }
        if let Some(value) = line.strip_prefix("guid: ") {
            guid_count += 1;
            guid_value = Some(value.trim());
        }
        let trimmed = line.trim_start();
        if trimmed == "sRGBTexture: 0" {
            srgb = true;
        }
        if trimmed == "textureType: 1" {
            texture_type = true;
        }
        if trimmed == "enableMipMap: 1" {
            mipmaps = true;
        }
    }
    if !importer
        || !srgb
        || !texture_type
        || !mipmaps
        || guid_count != 1
        || guid_value != Some(texture_guid)
    {
        return Err(DerivedTextureError::SourceMetadata);
    }
    Ok(())
}

/// Recompute the canonical identity. The `identity.v1` domain tag and field
/// order are deliberately unchanged so schema version 1 identities stay
/// bit-for-bit identical; the envelope version is hashed in, which separates
/// version 2.
#[must_use]
fn normal_pair_identity(
    texture: &NormalPairRgba8Texture,
    first_guid: [u8; 16],
    second_guid: [u8; 16],
) -> ContentHash {
    let mut buffer = Vec::with_capacity(512);
    buffer.extend_from_slice(b"openrpg.derived-texture.identity.v1\0");
    buffer.extend_from_slice(NORMAL_PAIR_RGBA8_OPERATION.as_bytes());
    buffer.push(0);
    buffer.extend_from_slice(&texture.schema_version.to_be_bytes());
    for (guid, source) in [
        (first_guid, &texture.source_a),
        (second_guid, &texture.source_b),
    ] {
        buffer.extend_from_slice(&guid);
        buffer.extend_from_slice(source.png.sha256.as_bytes());
        buffer.extend_from_slice(source.source_meta.sha256.as_bytes());
        buffer.extend_from_slice(source.capture.sha256.as_bytes());
    }
    for lane in texture.channel_map.outputs() {
        buffer.push(lane.source.index());
        buffer.push(lane.channel.index());
    }
    buffer.extend_from_slice(&texture.derived.width.to_be_bytes());
    buffer.extend_from_slice(&texture.derived.height.to_be_bytes());
    buffer.extend_from_slice(
        &u32::try_from(texture.derived.mips.len())
            .unwrap_or(u32::MAX)
            .to_be_bytes(),
    );
    buffer.push(texture.derived.sampler.filter_mode);
    buffer.extend_from_slice(&texture.derived.sampler.wrap);
    buffer.push(texture.derived.sampler.anisotropy);
    buffer.extend_from_slice(&texture.derived.sampler.mip_bias.to_bits().to_be_bytes());
    buffer.extend_from_slice(texture.derived.storage.sha256.as_bytes());
    bytes_sha256(&buffer)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use forge_core::bytes_sha256;

    const ROCKY_GUID: &str = "abc00000000002446826695156919884";
    const FOREST_GUID: &str = "abc00000000009216694136908906504";
    const OTHER_GUID: &str = "abc00000000003615645591284168090";
    const WIDTH: u32 = 4;
    const MIP_COUNT: u32 = 3;

    pub(crate) struct Fixture {
        pub(crate) views: Vec<Vec<u8>>,
        pub(crate) record: DerivedTexture,
    }

    impl Fixture {
        pub(crate) fn new() -> Self {
            Self::with_layout(
                DERIVED_TEXTURE_SCHEMA_VERSION,
                NormalPairChannelMap::ADMITTED,
                source_capture(WIDTH, MIP_COUNT, 1, true),
                source_capture(WIDTH, MIP_COUNT, 2, false),
            )
        }

        pub(crate) fn new_v2() -> Self {
            // Separate per-source captures carry their lanes in alpha and
            // green, so both fixture rows use the alpha-bearing style.
            Self::with_layout(
                DERIVED_TEXTURE_SCHEMA_VERSION_V2,
                NormalPairChannelMap::ADMITTED_V2,
                source_capture(WIDTH, MIP_COUNT, 1, true),
                source_capture(WIDTH, MIP_COUNT, 2, true),
            )
        }

        fn with_layout(
            schema_version: u32,
            channel_map: NormalPairChannelMap,
            capture_first: Vec<u8>,
            capture_second: Vec<u8>,
        ) -> Self {
            let png_first = png(WIDTH, WIDTH, 1);
            let meta_first = meta(ROCKY_GUID);
            let png_second = png(WIDTH, WIDTH, 2);
            let meta_second = meta(FOREST_GUID);
            let derived = compose_with(channel_map, &capture_first, &capture_second);
            let views = vec![
                png_first,
                meta_first,
                capture_first,
                png_second,
                meta_second,
                capture_second,
                derived,
            ];
            let record = DerivedTexture::NormalPairRgba8(NormalPairRgba8Texture {
                schema_version,
                source_a: NormalPairSource {
                    texture_guid: ROCKY_GUID.to_owned(),
                    png: blob(0, &views[0]),
                    source_meta: blob(1, &views[1]),
                    capture: blob(2, &views[2]),
                    capture_mips: mips_for(WIDTH, MIP_COUNT, &views[2]),
                },
                source_b: NormalPairSource {
                    texture_guid: FOREST_GUID.to_owned(),
                    png: blob(3, &views[3]),
                    source_meta: blob(4, &views[4]),
                    capture: blob(5, &views[5]),
                    capture_mips: mips_for(WIDTH, MIP_COUNT, &views[5]),
                },
                channel_map,
                derived: NormalPairStorage {
                    storage: blob(6, &views[6]),
                    width: WIDTH,
                    height: WIDTH,
                    mips: mips_for(WIDTH, MIP_COUNT, &views[6]),
                    sampler: NormalPairSampler::PINNED,
                },
                identity: ContentHash::from_bytes([0; 32]),
            });
            let mut fixture = Self { views, record };
            fixture.reseal();
            fixture
        }

        fn views(&self) -> Vec<&[u8]> {
            self.views.iter().map(Vec::as_slice).collect()
        }

        fn validate(&self) -> Result<DerivedTextureAdmission, DerivedTextureError> {
            self.record.validate_integrity(&self.views())
        }

        fn verify(
            &self,
            anchor: &NormalPairTrustedIdentityAnchor,
        ) -> Result<(), DerivedTextureError> {
            self.record().verify_trusted_identity(&self.views(), anchor)
        }

        fn record(&self) -> &NormalPairRgba8Texture {
            let DerivedTexture::NormalPairRgba8(record) = &self.record;
            record
        }

        fn record_mut(&mut self) -> &mut NormalPairRgba8Texture {
            let DerivedTexture::NormalPairRgba8(record) = &mut self.record;
            record
        }

        fn reseal(&mut self) {
            let record = self.record_mut();
            let first_guid = parse_guid(&record.source_a.texture_guid).unwrap();
            let second_guid = parse_guid(&record.source_b.texture_guid).unwrap();
            record.identity = normal_pair_identity(record, first_guid, second_guid);
        }

        fn swap_sources(&mut self) {
            let DerivedTexture::NormalPairRgba8(record) = &mut self.record;
            std::mem::swap(&mut record.source_a, &mut record.source_b);
        }

        fn rehash(&mut self, view: usize) {
            let hash = bytes_sha256(&self.views[view]);
            let mips = match view {
                2 | 5 | 6 => Some(mips_for(WIDTH, MIP_COUNT, &self.views[view])),
                _ => None,
            };
            let DerivedTexture::NormalPairRgba8(record) = &mut self.record;
            match view {
                0 => record.source_a.png.sha256 = hash,
                1 => record.source_a.source_meta.sha256 = hash,
                2 => {
                    record.source_a.capture.sha256 = hash;
                    record.source_a.capture_mips = mips.unwrap_or_default();
                }
                3 => record.source_b.png.sha256 = hash,
                4 => record.source_b.source_meta.sha256 = hash,
                5 => {
                    record.source_b.capture.sha256 = hash;
                    record.source_b.capture_mips = mips.unwrap_or_default();
                }
                6 => {
                    record.derived.storage.sha256 = hash;
                    record.derived.mips = mips.unwrap_or_default();
                }
                _ => panic!("test fixture has only seven views"),
            }
        }
    }

    #[test]
    fn admitted_channel_map_is_the_measured_pair_layout() {
        let map = NormalPairChannelMap::ADMITTED;
        assert_eq!(
            map.r,
            NormalPairLane {
                source: NormalPairSourceRole::A,
                channel: NormalPairChannel::G
            }
        );
        assert_eq!(
            map.g,
            NormalPairLane {
                source: NormalPairSourceRole::B,
                channel: NormalPairChannel::R
            }
        );
        assert_eq!(
            map.b,
            NormalPairLane {
                source: NormalPairSourceRole::A,
                channel: NormalPairChannel::A
            }
        );
        assert_eq!(
            map.a,
            NormalPairLane {
                source: NormalPairSourceRole::B,
                channel: NormalPairChannel::G
            }
        );
        assert_eq!(
            serde_json::to_value(map).unwrap(),
            serde_json::json!({
                "r": {"source": "a", "channel": "g"},
                "g": {"source": "b", "channel": "r"},
                "b": {"source": "a", "channel": "a"},
                "a": {"source": "b", "channel": "g"}
            })
        );
    }

    #[test]
    fn exact_composition_admits_and_reports_totals() {
        let fixture = Fixture::new();
        let admission = fixture.validate().unwrap();
        assert_eq!(admission.levels, MIP_COUNT);
        assert_eq!(admission.total_texels, 21);
        assert_eq!(admission.total_bytes, 84);
        assert_eq!(admission.identity, fixture.record().identity);
    }

    #[test]
    fn valid_wire_round_trip_is_readable() {
        let fixture = Fixture::new();
        let value = serde_json::to_value(&fixture.record).unwrap();
        let reopened: DerivedTexture = serde_json::from_value(value).unwrap();
        assert_eq!(reopened, fixture.record);
    }

    #[test]
    fn v2_per_source_capture_map_is_the_measured_layout() {
        let map = NormalPairChannelMap::ADMITTED_V2;
        assert_eq!(
            map.r,
            NormalPairLane {
                source: NormalPairSourceRole::A,
                channel: NormalPairChannel::A
            }
        );
        assert_eq!(
            map.g,
            NormalPairLane {
                source: NormalPairSourceRole::A,
                channel: NormalPairChannel::G
            }
        );
        assert_eq!(
            map.b,
            NormalPairLane {
                source: NormalPairSourceRole::B,
                channel: NormalPairChannel::A
            }
        );
        assert_eq!(
            map.a,
            NormalPairLane {
                source: NormalPairSourceRole::B,
                channel: NormalPairChannel::G
            }
        );
        assert_eq!(
            serde_json::to_value(map).unwrap(),
            serde_json::json!({
                "r": {"source": "a", "channel": "a"},
                "g": {"source": "a", "channel": "g"},
                "b": {"source": "b", "channel": "a"},
                "a": {"source": "b", "channel": "g"}
            })
        );
    }

    #[test]
    fn v1_composition_keeps_the_historical_byte_layout() {
        let first = [1, 2, 3, 4];
        let second = [5, 6, 7, 8];
        assert_eq!(compose(&first, &second), vec![2, 5, 4, 6]);
    }

    #[test]
    fn v2_composition_keeps_the_per_source_byte_layout() {
        let first = [1, 2, 3, 4];
        let second = [5, 6, 7, 8];
        assert_eq!(
            compose_with(NormalPairChannelMap::ADMITTED_V2, &first, &second),
            vec![4, 2, 8, 6]
        );
    }

    #[test]
    fn v2_exact_composition_admits_and_reports_totals() {
        let fixture = Fixture::new_v2();
        let admission = fixture.validate().unwrap();
        assert_eq!(admission.levels, MIP_COUNT);
        assert_eq!(admission.total_texels, 21);
        assert_eq!(admission.total_bytes, 84);
        assert_eq!(admission.identity, fixture.record().identity);
        assert_eq!(
            fixture.record().schema_version,
            DERIVED_TEXTURE_SCHEMA_VERSION_V2
        );
        assert_eq!(
            fixture.record().channel_map,
            NormalPairChannelMap::ADMITTED_V2
        );
    }

    #[test]
    fn v2_wire_round_trip_keeps_the_operation_and_version() {
        let fixture = Fixture::new_v2();
        let value = serde_json::to_value(&fixture.record).unwrap();
        assert_eq!(value["operation"], "normal_pair_rgba8");
        assert_eq!(
            value["schema_version"].as_u64(),
            Some(u64::from(DERIVED_TEXTURE_SCHEMA_VERSION_V2))
        );
        let reopened: DerivedTexture = serde_json::from_value(value).unwrap();
        assert_eq!(reopened, fixture.record);
    }

    #[test]
    fn v2_schema_version_and_map_must_match() {
        let mut fixture = Fixture::new();
        fixture.record_mut().channel_map = NormalPairChannelMap::ADMITTED_V2;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::ChannelLayout));

        let mut fixture = Fixture::new_v2();
        fixture.record_mut().channel_map = NormalPairChannelMap::ADMITTED;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::ChannelLayout));

        let mut fixture = Fixture::new_v2();
        fixture.record_mut().channel_map.r = NormalPairLane {
            source: NormalPairSourceRole::A,
            channel: NormalPairChannel::G,
        };
        assert_eq!(fixture.validate(), Err(DerivedTextureError::ChannelLayout));
    }

    #[test]
    fn v2_refuses_the_historical_composition() {
        let mut fixture = Fixture::new_v2();
        let first = fixture.views[2].clone();
        let second = fixture.views[5].clone();
        fixture.views[6] = compose(&first, &second);
        fixture.rehash(6);
        fixture.reseal();
        assert_eq!(fixture.validate(), Err(DerivedTextureError::ByteExact));
    }

    #[test]
    fn v2_altered_bytes_refuse_after_rehash_and_reseal() {
        for view in [2_usize, 5, 6] {
            let mut fixture = Fixture::new_v2();
            fixture.views[view][1] ^= 1;
            fixture.rehash(view);
            fixture.reseal();
            assert_eq!(
                fixture.validate(),
                Err(DerivedTextureError::ByteExact),
                "view {view}"
            );
        }
    }

    #[test]
    fn v2_unrehashed_or_missing_blobs_are_refused() {
        let mut fixture = Fixture::new_v2();
        fixture.views[6][0] ^= 1;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Hash));

        let mut fixture = Fixture::new_v2();
        fixture.record_mut().source_b.capture.buffer_view = 99;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::MissingBlob));
    }

    #[test]
    fn v2_identity_and_sampler_refusals_are_shared() {
        let mut fixture = Fixture::new_v2();
        fixture.record_mut().identity = ContentHash::from_bytes([0; 32]);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Identity));

        let mut fixture = Fixture::new_v2();
        fixture.views[4].extend_from_slice(b"userData: \n");
        fixture.rehash(4);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Identity));

        let mut fixture = Fixture::new_v2();
        fixture.record_mut().derived.sampler.filter_mode = 0;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Sampler));
    }

    #[test]
    fn other_operations_are_refused_at_the_wire_boundary() {
        let fixture = Fixture::new();
        let value = serde_json::to_value(&fixture.record).unwrap();
        assert_eq!(value["operation"], "normal_pair_rgba8");
        for operation in [
            "normal_pair_bc6h",
            "mask_bc6h_decode",
            "normal_pair_rgba16float",
            "single_normal_rgba8",
            "normal_pair_rgba8_v2",
        ] {
            let mut changed = value.clone();
            changed["operation"] = operation.into();
            assert!(
                serde_json::from_value::<DerivedTexture>(changed).is_err(),
                "{operation}"
            );
        }
    }

    #[test]
    fn schema_version_and_unknown_fields_are_refused() {
        for schema_version in [0, 3, u32::MAX] {
            let mut fixture = Fixture::new();
            fixture.record_mut().schema_version = schema_version;
            assert_eq!(
                fixture.validate(),
                Err(DerivedTextureError::Schema),
                "{schema_version}"
            );
        }

        for fixture in [Fixture::new(), Fixture::new_v2()] {
            let mut value = serde_json::to_value(&fixture.record).unwrap();
            value["auto_repair"] = true.into();
            assert!(serde_json::from_value::<DerivedTexture>(value).is_err());

            let mut value = serde_json::to_value(&fixture.record).unwrap();
            value["source_a"]["auto_repair"] = true.into();
            assert!(serde_json::from_value::<DerivedTexture>(value).is_err());
        }
    }

    #[test]
    fn changed_channel_map_and_sampler_are_refused() {
        let mut fixture = Fixture::new();
        fixture.record_mut().channel_map.r = NormalPairLane {
            source: NormalPairSourceRole::B,
            channel: NormalPairChannel::G,
        };
        assert_eq!(fixture.validate(), Err(DerivedTextureError::ChannelLayout));

        for sampler in [
            NormalPairSampler {
                filter_mode: 0,
                ..NormalPairSampler::PINNED
            },
            NormalPairSampler {
                wrap: [1, 0, 0],
                ..NormalPairSampler::PINNED
            },
            NormalPairSampler {
                anisotropy: 2,
                ..NormalPairSampler::PINNED
            },
            NormalPairSampler {
                mip_bias: -0.0,
                ..NormalPairSampler::PINNED
            },
            NormalPairSampler {
                mip_bias: 0.5,
                ..NormalPairSampler::PINNED
            },
        ] {
            let mut fixture = Fixture::new();
            fixture.record_mut().derived.sampler = sampler;
            assert_eq!(
                fixture.validate(),
                Err(DerivedTextureError::Sampler),
                "{sampler:?}"
            );
        }
    }

    #[test]
    fn altered_bytes_refuse_even_after_rehash_and_reseal() {
        for view in [2_usize, 5, 6] {
            let mut fixture = Fixture::new();
            fixture.views[view][1] ^= 1;
            fixture.rehash(view);
            fixture.reseal();
            assert_eq!(
                fixture.validate(),
                Err(DerivedTextureError::ByteExact),
                "view {view}"
            );
        }
    }

    #[test]
    fn missing_and_changed_blobs_are_refused() {
        let mut fixture = Fixture::new();
        fixture.views[0][0] ^= 1;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Hash));

        let mut fixture = Fixture::new();
        fixture.record_mut().source_b.capture.buffer_view = 99;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::MissingBlob));
    }

    #[test]
    fn mip_chain_layout_and_hashes_are_exact() {
        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips[1].offset += 1;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::MipChain));

        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips[2].sha256 = ContentHash::from_bytes([0; 32]);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Hash));

        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips.pop();
        assert_eq!(fixture.validate(), Err(DerivedTextureError::MipChain));

        let mut fixture = Fixture::new();
        fixture.views[6].push(0);
        let hash = bytes_sha256(&fixture.views[6]);
        fixture.record_mut().derived.storage.sha256 = hash;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::MipChain));
    }

    #[test]
    fn duplicate_or_malformed_source_identity_is_refused() {
        let mut fixture = Fixture::new();
        fixture.record_mut().source_b.texture_guid = ROCKY_GUID.to_owned();
        assert_eq!(fixture.validate(), Err(DerivedTextureError::SourceIdentity));

        let hash = fixture.record().source_a.png.sha256;
        let mut fixture = Fixture::new();
        fixture.record_mut().source_b.png.sha256 = hash;
        assert_eq!(fixture.validate(), Err(DerivedTextureError::SourceIdentity));

        let mut fixture = Fixture::new();
        fixture.record_mut().source_a.texture_guid = "not-a-guid".to_owned();
        assert_eq!(fixture.validate(), Err(DerivedTextureError::SourceIdentity));
    }

    #[test]
    fn metadata_and_png_are_bound_to_the_pair() {
        let mut fixture = Fixture::new();
        fixture.record_mut().source_a.texture_guid = OTHER_GUID.to_owned();
        assert_eq!(fixture.validate(), Err(DerivedTextureError::SourceMetadata));

        let mut fixture = Fixture::new();
        fixture.views[1] = b"fileFormatVersion: 2\n".to_vec();
        fixture.rehash(1);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::SourceMetadata));

        let mut fixture = Fixture::new();
        fixture.views[0] = png(8, 8, 1);
        fixture.rehash(0);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Dimensions));

        let mut fixture = Fixture::new();
        fixture.views[0][24] = 2;
        fixture.rehash(0);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Png));
    }

    #[test]
    fn non_lane_alpha_must_remain_opaque() {
        let mut fixture = Fixture::new();
        fixture.views[5][3] = 254;
        fixture.rehash(5);
        fixture.reseal();
        assert_eq!(fixture.validate(), Err(DerivedTextureError::NonLaneAlpha));
    }

    #[test]
    fn identity_is_recomputed_from_sources_layout_and_bytes() {
        let mut fixture = Fixture::new();
        fixture.record_mut().identity = ContentHash::from_bytes([0; 32]);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Identity));

        let mut fixture = Fixture::new();
        fixture.views[1].extend_from_slice(b"userData: \n");
        fixture.rehash(1);
        assert_eq!(fixture.validate(), Err(DerivedTextureError::Identity));
    }

    #[test]
    fn swapped_source_roles_do_not_reinterpret_the_map() {
        let mut fixture = Fixture::new();
        fixture.swap_sources();
        fixture.reseal();
        // Source B would now carry a data alpha lane; the pinned map still
        // treats B alpha as non-lane, so the swap is refused before composition.
        assert_eq!(fixture.validate(), Err(DerivedTextureError::NonLaneAlpha));
    }

    #[test]
    fn trusted_anchor_matches_an_admitted_pair() {
        for fixture in [Fixture::new(), Fixture::new_v2()] {
            fixture.validate().unwrap();
            let anchor = trusted_anchor(fixture.record());
            assert_eq!(fixture.verify(&anchor), Ok(()));
        }
    }

    #[test]
    fn v2_trusted_anchor_is_separated_by_schema_version() {
        let fixture = Fixture::new_v2();
        let mut anchor = trusted_anchor(fixture.record());
        anchor.schema_version = DERIVED_TEXTURE_SCHEMA_VERSION;
        assert_eq!(
            fixture.verify(&anchor),
            Err(DerivedTextureError::TrustedIdentity)
        );
    }

    #[test]
    fn diverging_trusted_anchor_field_is_refused() {
        let fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        let divergent_hash = ContentHash::from_bytes([0x5A; 32]);
        let mut cases = Vec::new();

        let mut changed = anchor.clone();
        changed.identity = divergent_hash;
        cases.push(("identity", changed));

        let mut changed = anchor.clone();
        changed.schema_version = DERIVED_TEXTURE_SCHEMA_VERSION_V2;
        cases.push(("schema_version", changed));

        let mut changed = anchor.clone();
        changed.source_a_png_sha256 = divergent_hash;
        cases.push(("source_a_png_sha256", changed));

        let mut changed = anchor.clone();
        changed.source_a_meta_sha256 = divergent_hash;
        cases.push(("source_a_meta_sha256", changed));

        let mut changed = anchor.clone();
        changed.source_a_capture_sha256 = divergent_hash;
        cases.push(("source_a_capture_sha256", changed));

        let mut changed = anchor.clone();
        changed.source_b_png_sha256 = divergent_hash;
        cases.push(("source_b_png_sha256", changed));

        let mut changed = anchor.clone();
        changed.source_b_meta_sha256 = divergent_hash;
        cases.push(("source_b_meta_sha256", changed));

        let mut changed = anchor.clone();
        changed.source_b_capture_sha256 = divergent_hash;
        cases.push(("source_b_capture_sha256", changed));

        let mut changed = anchor.clone();
        changed.storage_sha256 = divergent_hash;
        cases.push(("storage_sha256", changed));

        let mut changed = anchor.clone();
        changed.width ^= 1;
        cases.push(("width", changed));

        let mut changed = anchor.clone();
        changed.height ^= 1;
        cases.push(("height", changed));

        let mut changed = anchor.clone();
        changed.mip_count += 1;
        cases.push(("mip_count", changed));

        for (field, changed) in cases {
            assert_eq!(
                fixture.verify(&changed),
                Err(DerivedTextureError::TrustedIdentity),
                "{field}"
            );
        }
    }

    #[test]
    fn public_admission_fields_are_not_accepted_as_proof() {
        let mut fixture = Fixture::new();
        fixture.validate().unwrap();
        // `DerivedTextureAdmission` has public fields: this token agrees with
        // every declared field, yet it proves nothing once the bytes change.
        let forged = DerivedTextureAdmission {
            levels: MIP_COUNT,
            total_texels: 21,
            total_bytes: 84,
            identity: fixture.record().identity,
        };
        let anchor = trusted_anchor(fixture.record());
        fixture.views[6][0] ^= 0x01;
        assert_eq!(forged.identity, fixture.record().identity);
        assert_eq!(fixture.verify(&anchor), Err(DerivedTextureError::Hash));
    }

    #[test]
    fn altered_blob_is_refused_even_when_the_anchor_matches_declared_fields() {
        let mut fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        fixture.views[6][0] ^= 0x01;
        assert_eq!(fixture.verify(&anchor), Err(DerivedTextureError::Hash));

        let mut fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        fixture.views[0][0] ^= 0x01;
        assert_eq!(fixture.verify(&anchor), Err(DerivedTextureError::Hash));

        let mut fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        fixture.views.pop();
        assert_eq!(
            fixture.verify(&anchor),
            Err(DerivedTextureError::MissingBlob)
        );
    }

    #[test]
    fn matching_anchor_cannot_launder_a_recomputed_identity_mismatch() {
        let mut fixture = Fixture::new();
        fixture.record_mut().identity = ContentHash::from_bytes([0x44; 32]);
        let anchor = trusted_anchor(fixture.record());
        assert_eq!(fixture.verify(&anchor), Err(DerivedTextureError::Identity));
    }

    #[test]
    fn trusted_anchor_wire_requires_every_field() {
        let fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        let value = serde_json::to_value(&anchor).unwrap();
        assert_eq!(
            serde_json::from_value::<NormalPairTrustedIdentityAnchor>(value.clone()).unwrap(),
            anchor
        );

        let mut extra = value.clone();
        extra["default_anchor"] = true.into();
        assert!(serde_json::from_value::<NormalPairTrustedIdentityAnchor>(extra).is_err());

        for field in [
            "identity",
            "schema_version",
            "source_a_png_sha256",
            "source_a_meta_sha256",
            "source_a_capture_sha256",
            "source_b_png_sha256",
            "source_b_meta_sha256",
            "source_b_capture_sha256",
            "storage_sha256",
            "width",
            "height",
            "mip_count",
        ] {
            let mut missing = value.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<NormalPairTrustedIdentityAnchor>(missing).is_err(),
                "{field}"
            );
        }
    }

    fn trusted_anchor(record: &NormalPairRgba8Texture) -> NormalPairTrustedIdentityAnchor {
        NormalPairTrustedIdentityAnchor {
            identity: record.identity,
            schema_version: record.schema_version,
            source_a_png_sha256: record.source_a.png.sha256,
            source_a_meta_sha256: record.source_a.source_meta.sha256,
            source_a_capture_sha256: record.source_a.capture.sha256,
            source_b_png_sha256: record.source_b.png.sha256,
            source_b_meta_sha256: record.source_b.source_meta.sha256,
            source_b_capture_sha256: record.source_b.capture.sha256,
            storage_sha256: record.derived.storage.sha256,
            width: record.derived.width,
            height: record.derived.height,
            mip_count: u32::try_from(record.derived.mips.len()).unwrap(),
        }
    }

    fn blob(buffer_view: usize, bytes: &[u8]) -> SourceGraphBlob {
        SourceGraphBlob {
            buffer_view,
            sha256: bytes_sha256(bytes),
        }
    }

    fn source_capture(width: u32, mip_count: u32, seed: u32, first_style: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        for level in 0..mip_count {
            let extent = (width >> level).max(1);
            for texel in 0..extent * extent {
                let index = seed * 13 + level * 7 + texel * 3;
                let lane0 = u8::try_from((index + 5) % 251).unwrap();
                let lane1 = u8::try_from((index * 5 + 11) % 241).unwrap();
                if first_style {
                    bytes.extend_from_slice(&[255, lane0, 0, lane1]);
                } else {
                    bytes.extend_from_slice(&[lane0, lane1, 0, 255]);
                }
            }
        }
        bytes
    }

    fn compose(first: &[u8], second: &[u8]) -> Vec<u8> {
        compose_with(NormalPairChannelMap::ADMITTED, first, second)
    }

    fn compose_with(map: NormalPairChannelMap, first: &[u8], second: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(first.len());
        for (first_texel, second_texel) in first
            .as_chunks::<4>()
            .0
            .iter()
            .zip(second.as_chunks::<4>().0)
        {
            let mut output = [0u8; 4];
            for (channel, lane) in map.outputs().iter().enumerate() {
                let source = match lane.source {
                    NormalPairSourceRole::A => first_texel,
                    NormalPairSourceRole::B => second_texel,
                };
                output[channel] = source[usize::from(lane.channel.index())];
            }
            bytes.extend_from_slice(&output);
        }
        bytes
    }

    fn mips_for(width: u32, mip_count: u32, storage: &[u8]) -> Vec<NormalPairMip> {
        let mut mips = Vec::new();
        let mut offset = 0u64;
        for level in 0..mip_count {
            let extent = (width >> level).max(1);
            let bytes = u64::from(extent) * u64::from(extent) * 4;
            let start = usize::try_from(offset).unwrap();
            let end = usize::try_from(offset + bytes).unwrap();
            mips.push(NormalPairMip {
                width: extent,
                height: extent,
                offset,
                bytes,
                sha256: bytes_sha256(&storage[start..end]),
            });
            offset += bytes;
        }
        mips
    }

    fn png(width: u32, height: u32, seed: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut header = Vec::new();
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&height.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        push_chunk(&mut bytes, *b"IHDR", &header);
        push_chunk(&mut bytes, *b"IDAT", &[seed]);
        push_chunk(&mut bytes, *b"IEND", &[]);
        bytes
    }

    fn push_chunk(bytes: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        let length = u32::try_from(data.len()).unwrap();
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(&kind);
        bytes.extend_from_slice(data);
        bytes.extend_from_slice(&[0; 4]);
    }

    fn meta(guid: &str) -> Vec<u8> {
        format!(
            "fileFormatVersion: 2\nguid: {guid}\nTextureImporter:\n  mipmaps:\n    enableMipMap: 1\n    sRGBTexture: 0\n  textureType: 1\n"
        )
        .into_bytes()
    }
}
