//! CPU preparation for attested derived textures: linear RGBA8 normal pairs
//! (`normal_pair_rgba8`) and linear `RGBA16Float` decoded masks
//! (`mask_bc6h_rgba16_float`), the two operations admitted by ADR-0070. The
//! exact storage hash, every mip hash, the contiguous chain, shifted
//! dimensions, exact texel bytes and (for `RGBA16Float`) half finiteness are
//! rechecked before a Bevy `Image` is built.
//!
//! This is CPU storage preparation only. It proves neither GPU format support,
//! half decoding, orientation, filtering, material parity nor rendered output;
//! the host must qualify those separately. It does not modify or relax the
//! native imported-texture format, its enum or its guards.
//!
//! `prepare_source_graph_derived_normal_pair_texture` and
//! `prepare_source_graph_derived_mask_texture` are the attested entry points:
//! each first requires a caller-authenticated anchor match before reusing the
//! same storage checks.
//!
//! `prepare_source_graph_schema8_slot_images` assembles one CPU image per
//! authored slot from native captures and bound derived records. Every bound
//! derived record needs an explicit caller-authenticated anchor; absence,
//! duplication and divergence are refused. A slot that carries native
//! `imported_storage` keeps it: a binding never replaces measured native bytes.
//! The output stays in authored slot order, scene textures are refused, no
//! image is registered, and the schema-8 loader guard is unchanged.
use crate::source_graph::{SourceGraphSamplerSettings, source_graph_image_sampler};
use crate::source_graph_glb::captured_texture::prepare_captured_source_graph_texture;
use bevy::{asset::RenderAssetUsages, image::ImageSampler, prelude::Image};
use forge_assets::source_graph_bundle::derived_mask_texture::{
    DerivedMaskTexture, MAX_MASK_TEXTURE_STORAGE_BYTES, MaskRgba16FloatTexture,
    MaskTrustedIdentityAnchor,
};
use forge_assets::source_graph_bundle::derived_texture::{
    DerivedTexture, MAX_DERIVED_TEXTURE_STORAGE_BYTES, NormalPairRgba8Texture, NormalPairSampler,
    NormalPairTrustedIdentityAnchor,
};
use forge_assets::source_graph_bundle::{
    DerivedTextureBinding, DerivedTextureFamily, SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION,
    SourceGraphMaterialContract, SourceGraphTexture,
};
use forge_core::{ContentHash, bytes_sha256};
use wgpu::{Extent3d, TextureDimension, TextureFormat};

/// Derived storage formats admitted by this slice. Both are linear and
/// non-sRGB; sRGB variants are deliberately absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceGraphDerivedTextureFormat {
    /// Four bytes per texel, composed from the attested normal-pair lanes.
    Rgba8Unorm,
    /// Four little-endian binary16 channels, eight bytes per texel, decoded
    /// from the attested BC6H mask.
    Rgba16Float,
}

impl SourceGraphDerivedTextureFormat {
    const fn native(self) -> (TextureFormat, usize) {
        match self {
            Self::Rgba8Unorm => (TextureFormat::Rgba8Unorm, 4),
            Self::Rgba16Float => (TextureFormat::Rgba16Float, 8),
        }
    }

    const fn max_storage_bytes(self) -> u64 {
        match self {
            Self::Rgba8Unorm => MAX_DERIVED_TEXTURE_STORAGE_BYTES,
            Self::Rgba16Float => MAX_MASK_TEXTURE_STORAGE_BYTES,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SourceGraphDerivedMip {
    pub width: u32,
    pub height: u32,
    pub offset: usize,
    pub bytes: usize,
    pub sha256: ContentHash,
}

pub struct SourceGraphDerivedTextureMetadata {
    pub storage_sha256: ContentHash,
    pub width: u32,
    pub height: u32,
    pub format: SourceGraphDerivedTextureFormat,
    /// Ordered complete mip chain, level 0 first and contiguous.
    pub mips: Vec<SourceGraphDerivedMip>,
    pub sampler: SourceGraphSamplerSettings,
}

pub struct SourceGraphDerivedTexture {
    image: Image,
}

impl SourceGraphDerivedTexture {
    #[must_use]
    pub fn image(&self) -> &Image {
        &self.image
    }

    /// Exact CPU storage, not proof of device support, orientation, half
    /// decoding, material parity or placement. The host must qualify those.
    #[must_use]
    pub fn into_unqualified_image(self) -> Image {
        self.image
    }
}

/// Build an unqualified CPU image from an already-attested derived record.
///
/// The full-storage SHA-256, every mip SHA-256, the contiguous layout without
/// gaps or trailing bytes, the shifted mip dimensions, the exact four- or
/// eight-byte texel unit and, for `RGBA16Float`, half finiteness are rechecked.
/// The declared sampler is mapped explicitly; invalid settings are refused
/// rather than replaced by a default. Values above 1.0, negative values and
/// signed zero are copied byte for byte, never clamped or normalized.
///
/// The attestation layer remains responsible for operation-specific geometry
/// such as a square normal-pair extent. No GPU or rendered result is claimed.
pub fn prepare_source_graph_derived_texture(
    bytes: &[u8],
    metadata: &SourceGraphDerivedTextureMetadata,
) -> Result<SourceGraphDerivedTexture, String> {
    let (format, texel_bytes) = metadata.format.native();
    let storage_len =
        u64::try_from(bytes.len()).map_err(|_| "Derived texture storage length overflow")?;
    if metadata.width == 0
        || metadata.height == 0
        || metadata.width > 16384
        || metadata.height > 16384
        || metadata.mips.is_empty()
        || metadata.mips.len() > 32
        || storage_len > metadata.format.max_storage_bytes()
    {
        return Err("Derived texture size/mip allocation limit".into());
    }
    if bytes_sha256(bytes) != metadata.storage_sha256 {
        return Err("Derived texture full storage SHA mismatch".into());
    }
    let mip_count = u32::try_from(metadata.mips.len()).map_err(|_| "Mip count overflow")?;
    let sampler =
        source_graph_image_sampler(metadata.sampler, metadata.width, metadata.height, mip_count)?;
    let mut offset = 0usize;
    for (level, mip) in metadata.mips.iter().enumerate() {
        let width = (metadata.width >> level).max(1);
        let height = (metadata.height >> level).max(1);
        let texels = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .ok_or("Derived mip texel count overflow")?;
        let expected = texels
            .checked_mul(texel_bytes)
            .ok_or("Derived mip byte count overflow")?;
        if mip.width != width
            || mip.height != height
            || mip.offset != offset
            || mip.bytes != expected
        {
            return Err("Derived mip dimensions, order or exact storage differ".into());
        }
        let end = offset
            .checked_add(expected)
            .ok_or("Derived mip offset overflow")?;
        let data = bytes
            .get(offset..end)
            .ok_or("Truncated derived mip storage")?;
        if bytes_sha256(data) != mip.sha256 {
            return Err("Derived mip SHA mismatch".into());
        }
        offset = end;
    }
    if offset != bytes.len() {
        return Err("Trailing derived texture storage".into());
    }
    if metadata.format == SourceGraphDerivedTextureFormat::Rgba16Float {
        validate_finite_halves(bytes)?;
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: metadata.width,
            height: metadata.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = mip_count;
    // Both admitted formats are stored in the exact byte layout WebGPU expects,
    // so nothing is decoded, expanded, padded or re-encoded here.
    image.data = Some(bytes.to_vec());
    image.sampler = ImageSampler::Descriptor(sampler);
    Ok(SourceGraphDerivedTexture { image })
}

/// Prepare an attested `RGBA16Float` mask as an unqualified CPU image.
///
/// [`MaskRgba16FloatTexture::verify_trusted_identity`] runs first: the
/// caller-supplied `views` are re-hashed, the declared chain and identity are
/// re-validated, and every anchored field must agree. The anchor must be
/// authenticated by an independent caller, never taken from the GLB under
/// check. Only the storage view named by `record.derived.storage.buffer_view`
/// is then read; mip offsets and sizes are converted with checked arithmetic,
/// and [`prepare_source_graph_derived_texture`] re-verifies the exact storage
/// hash, every mip hash, the contiguous chain, eight bytes per texel and half
/// finiteness before building the image.
///
/// The sampler is supplied separately because the mask record deliberately
/// carries none: no sampler is inferred or defaulted here. This is CPU
/// preparation only and grants no GPU format support, half decoding, sampler
/// qualification, orientation, material parity or rendered output. It
/// registers no image, and the schema 8 loading refusal is unchanged.
pub fn prepare_source_graph_derived_mask_texture(
    record: &MaskRgba16FloatTexture,
    views: &[&[u8]],
    anchor: &MaskTrustedIdentityAnchor,
    sampler: SourceGraphSamplerSettings,
) -> Result<SourceGraphDerivedTexture, String> {
    record
        .verify_trusted_identity(views, anchor)
        .map_err(|error| format!("Attested mask trusted identity refused: {error}"))?;
    let mut mips = Vec::with_capacity(record.derived.mips.len());
    for mip in &record.derived.mips {
        mips.push(SourceGraphDerivedMip {
            width: mip.width,
            height: mip.height,
            offset: usize::try_from(mip.offset)
                .map_err(|_| "Attested mask mip offset exceeds the platform index width")?,
            bytes: usize::try_from(mip.bytes)
                .map_err(|_| "Attested mask mip size exceeds the platform index width")?,
            sha256: mip.sha256,
        });
    }
    let storage = views
        .get(record.derived.storage.buffer_view)
        .copied()
        .ok_or("Attested mask storage view is absent")?;
    let metadata = SourceGraphDerivedTextureMetadata {
        storage_sha256: record.derived.storage.sha256,
        width: record.derived.width,
        height: record.derived.height,
        format: SourceGraphDerivedTextureFormat::Rgba16Float,
        mips,
        sampler,
    };
    prepare_source_graph_derived_texture(storage, &metadata)
}

/// Prepare an attested `normal_pair_rgba8` as an unqualified linear RGBA8 CPU
/// image.
///
/// [`NormalPairRgba8Texture::verify_trusted_identity`] runs first: the
/// caller-supplied `views` are re-hashed, the declared chain and identity are
/// re-validated, and every anchored field must agree. The anchor must be
/// authenticated by an independent caller, never taken from the GLB under
/// check. Only the storage view named by `record.derived.storage.buffer_view`
/// is then read; mip offsets and sizes are converted with checked arithmetic,
/// and [`prepare_source_graph_derived_texture`] re-verifies the exact storage
/// hash, every mip hash, the contiguous chain and the exact four-byte texel
/// unit before building the image.
///
/// The pinned sampler is carried by the record and projected as declared:
/// there is no caller override, default or silent fallback. This is CPU
/// preparation only and grants no GPU format support, orientation, filtering,
/// material parity or rendered output. It registers no image, and the schema 8
/// loading guard is unchanged.
pub fn prepare_source_graph_derived_normal_pair_texture(
    record: &NormalPairRgba8Texture,
    views: &[&[u8]],
    anchor: &NormalPairTrustedIdentityAnchor,
) -> Result<SourceGraphDerivedTexture, String> {
    record
        .verify_trusted_identity(views, anchor)
        .map_err(|error| format!("Attested normal pair trusted identity refused: {error}"))?;
    let mut mips = Vec::with_capacity(record.derived.mips.len());
    for mip in &record.derived.mips {
        mips.push(SourceGraphDerivedMip {
            width: mip.width,
            height: mip.height,
            offset: usize::try_from(mip.offset)
                .map_err(|_| "Attested normal pair mip offset exceeds the platform index width")?,
            bytes: usize::try_from(mip.bytes)
                .map_err(|_| "Attested normal pair mip size exceeds the platform index width")?,
            sha256: mip.sha256,
        });
    }
    let storage = views
        .get(record.derived.storage.buffer_view)
        .copied()
        .ok_or("Attested normal pair storage view is absent")?;
    let metadata = SourceGraphDerivedTextureMetadata {
        storage_sha256: record.derived.storage.sha256,
        width: record.derived.width,
        height: record.derived.height,
        format: SourceGraphDerivedTextureFormat::Rgba8Unorm,
        mips,
        sampler: pinned_normal_pair_sampler(record.derived.sampler),
    };
    prepare_source_graph_derived_texture(storage, &metadata)
}

/// Map the record's pinned sampler onto the engine settings with no fallback.
/// The contract admits only the pinned values; any divergence was already
/// refused by `verify_trusted_identity`, and
/// [`prepare_source_graph_derived_texture`] re-validates the projection.
fn pinned_normal_pair_sampler(sampler: NormalPairSampler) -> SourceGraphSamplerSettings {
    let [wrap_u, wrap_v, wrap_w] = sampler.wrap;
    SourceGraphSamplerSettings {
        filter_mode: sampler.filter_mode,
        wrap_u,
        wrap_v,
        wrap_w,
        anisotropy: u16::from(sampler.anisotropy),
        mip_bias: normal_pair_mip_bias(sampler.mip_bias),
        // The contract requires the complete chain for the declared extent, so
        // the source mipmaps are necessarily enabled.
        source_mipmaps_enabled: true,
    }
}

/// The admitted bias is bit-exact `+0.0`, which is exactly representable in
/// `f32`; this projection therefore cannot round an unqualified setting.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The pinned sampler admits only +0.0, exactly representable as f32"
)]
fn normal_pair_mip_bias(mip_bias: f64) -> f32 {
    mip_bias as f32
}

/// Binary16 exponent `0x1F` encodes both infinities and every `NaN`; all finite
/// magnitudes, both signed zeroes and values above 1.0 remain admitted.
const fn half_bits_are_finite(bits: u16) -> bool {
    (bits >> 10) & 0x1F != 0x1F
}

fn validate_finite_halves(bytes: &[u8]) -> Result<(), String> {
    let (halves, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("Derived RGBA16Float storage is not a whole number of halves".into());
    }
    for half in halves {
        if !half_bits_are_finite(u16::from_le_bytes(*half)) {
            return Err("Derived RGBA16Float storage contains a non-finite half".into());
        }
    }
    Ok(())
}

/// One explicit trust anchor for a transported derived record, keyed by the
/// binding declaration's family and zero-based record index.
///
/// The anchor must be authenticated outside the GLB under check; it is never
/// read from the contract. A missing, duplicated or diverging anchor is a
/// refusal, not a fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceGraphDerivedRecordAnchor {
    NormalPair {
        record_index: usize,
        anchor: NormalPairTrustedIdentityAnchor,
    },
    Mask {
        record_index: usize,
        anchor: MaskTrustedIdentityAnchor,
    },
}

/// Where one prepared authored schema-8 slot image came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceGraphSchema8SlotOrigin {
    NativeCapture,
    DerivedNormalPair { record_index: usize },
    DerivedMask { record_index: usize },
}

/// One CPU-prepared image for one authored schema-8 slot. The batch is dense
/// and indexed by authored slot.
pub struct SourceGraphSchema8SlotImage {
    slot: usize,
    origin: SourceGraphSchema8SlotOrigin,
    image: Image,
    requires_texture_compression_bc: bool,
}

impl SourceGraphSchema8SlotImage {
    #[must_use]
    pub fn slot(&self) -> usize {
        self.slot
    }

    #[must_use]
    pub fn origin(&self) -> SourceGraphSchema8SlotOrigin {
        self.origin
    }

    #[must_use]
    pub fn image(&self) -> &Image {
        &self.image
    }

    /// The native capture's block-compression requirement, carried unchanged
    /// from `SourceGraphImportedTexture`. Derived formats are uncompressed.
    #[must_use]
    pub fn requires_texture_compression_bc(&self) -> bool {
        self.requires_texture_compression_bc
    }

    /// Exact CPU storage, not proof of device support, orientation, sampler
    /// qualification, material parity or placement. The host must qualify those.
    #[must_use]
    pub fn into_unqualified_image(self) -> Image {
        self.image
    }
}

/// Prepare exactly one CPU image per authored schema-8 slot from the contract's
/// existing record-to-slot bindings.
///
/// The complete contract is re-admitted first, including every derived record
/// and the binding declaration. Every bound derived record then requires an
/// explicit caller-authenticated anchor: an absent, duplicated or diverging
/// anchor refuses the whole batch before any slot image is returned. Native
/// `imported_storage` remains authoritative on its slot, so a binding never
/// replaces measured native bytes; a record bound to such a slot still has its
/// anchor verified. Slots without native storage must be bound to a derived
/// record, which is prepared through the attested normal-pair or mask entry
/// point.
///
/// The returned vector is dense and indexed by authored slot, preserving the
/// contract's texture order. `mask_sampler` is caller-supplied and never
/// inferred from the slot or defaulted, because the mask record deliberately
/// carries no sampler. Scene textures are refused here: they need their own
/// admitted host bindings.
///
/// This is CPU preparation only. It registers no image, allocates no GPU
/// resource, and leaves the schema-8 loading guard in
/// `source_graph_program_from_glb` unchanged. It proves neither GPU format
/// support, half decoding, sampler qualification, orientation, material parity
/// nor rendered output.
pub fn prepare_source_graph_schema8_slot_images(
    contract: &SourceGraphMaterialContract,
    views: &[&[u8]],
    anchors: &[SourceGraphDerivedRecordAnchor],
    mask_sampler: Option<SourceGraphSamplerSettings>,
) -> Result<Vec<SourceGraphSchema8SlotImage>, String> {
    if contract.schema_version != SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION {
        return Err(
            "Schema 8 slot image preparation requires the derived texture material schema".into(),
        );
    }
    contract
        .validate_integrity(views)
        .map_err(|error| format!("Schema 8 slot images refused: {error:?}"))?;
    if !contract.scene_textures.is_empty() {
        return Err(
            "Required scene textures need explicit admitted bindings, not schema 8 slot images"
                .into(),
        );
    }
    let bindings = contract.derived_texture_bindings.as_ref();
    if bindings.is_none() && !anchors.is_empty() {
        return Err(
            "A derived record anchor is present but no binding declaration names a derived slot"
                .into(),
        );
    }
    let resolved = resolve_schema8_anchors(contract, anchors)?;
    if let Some(bindings) = bindings {
        for binding in &bindings.entries {
            require_schema8_anchor(&resolved, *binding)?;
        }
    }
    let mut images = Vec::with_capacity(contract.textures.len());
    for (slot, texture) in contract.textures.iter().enumerate() {
        let binding = bindings.and_then(|bindings| {
            bindings
                .entries
                .iter()
                .find(|entry| entry.slot == slot)
                .copied()
        });
        if texture.imported_storage.is_some() {
            if let Some(binding) = binding {
                verify_schema8_anchor(contract, views, binding, &resolved)?;
            }
            images.push(prepare_schema8_native_slot(slot, texture, views)?);
        } else {
            let binding = binding.ok_or_else(|| {
                format!("Authored slot {slot} has no native storage and no derived binding")
            })?;
            images.push(prepare_schema8_derived_slot(
                slot,
                contract,
                views,
                binding,
                &resolved,
                mask_sampler,
            )?);
        }
    }
    Ok(images)
}

struct Schema8ResolvedAnchors<'a> {
    normal_pairs: Vec<Option<&'a NormalPairTrustedIdentityAnchor>>,
    masks: Vec<Option<&'a MaskTrustedIdentityAnchor>>,
}

fn resolve_schema8_anchors<'a>(
    contract: &SourceGraphMaterialContract,
    anchors: &'a [SourceGraphDerivedRecordAnchor],
) -> Result<Schema8ResolvedAnchors<'a>, String> {
    let mut resolved = Schema8ResolvedAnchors {
        normal_pairs: vec![None; contract.derived_textures.len()],
        masks: vec![None; contract.derived_mask_textures.len()],
    };
    for entry in anchors {
        match entry {
            SourceGraphDerivedRecordAnchor::NormalPair {
                record_index,
                anchor,
            } => {
                let target = resolved
                    .normal_pairs
                    .get_mut(*record_index)
                    .ok_or_else(|| {
                        format!("Attested normal pair anchor names unknown record {record_index}")
                    })?;
                if target.is_some() {
                    return Err(format!(
                        "Duplicate attested normal pair anchor for record {record_index}"
                    ));
                }
                *target = Some(anchor);
            }
            SourceGraphDerivedRecordAnchor::Mask {
                record_index,
                anchor,
            } => {
                let target = resolved.masks.get_mut(*record_index).ok_or_else(|| {
                    format!("Attested mask anchor names unknown record {record_index}")
                })?;
                if target.is_some() {
                    return Err(format!(
                        "Duplicate attested mask anchor for record {record_index}"
                    ));
                }
                *target = Some(anchor);
            }
        }
    }
    Ok(resolved)
}

fn require_schema8_anchor(
    anchors: &Schema8ResolvedAnchors<'_>,
    binding: DerivedTextureBinding,
) -> Result<(), String> {
    let present = match binding.family {
        DerivedTextureFamily::NormalPair => anchors
            .normal_pairs
            .get(binding.record_index)
            .is_some_and(Option::is_some),
        DerivedTextureFamily::Mask => anchors
            .masks
            .get(binding.record_index)
            .is_some_and(Option::is_some),
    };
    if present {
        Ok(())
    } else {
        let family = schema8_family_name(binding.family);
        let record_index = binding.record_index;
        Err(format!(
            "Attested {family} anchor is absent for bound record {record_index}"
        ))
    }
}

const fn schema8_family_name(family: DerivedTextureFamily) -> &'static str {
    match family {
        DerivedTextureFamily::NormalPair => "normal pair",
        DerivedTextureFamily::Mask => "mask",
    }
}

/// Verify the anchor of a record whose bound slot keeps native storage and
/// therefore produces no derived image. A record bound to a storage-less slot
/// is verified inside its attested preparation instead.
fn verify_schema8_anchor(
    contract: &SourceGraphMaterialContract,
    views: &[&[u8]],
    binding: DerivedTextureBinding,
    anchors: &Schema8ResolvedAnchors<'_>,
) -> Result<(), String> {
    match binding.family {
        DerivedTextureFamily::NormalPair => {
            let record_index = binding.record_index;
            let record = contract
                .derived_textures
                .get(record_index)
                .ok_or_else(|| format!("Bound normal pair record {record_index} is absent"))?;
            let DerivedTexture::NormalPairRgba8(pair) = record;
            let anchor = anchors
                .normal_pairs
                .get(record_index)
                .copied()
                .flatten()
                .ok_or_else(|| {
                    format!("Attested normal pair anchor is absent for record {record_index}")
                })?;
            pair.verify_trusted_identity(views, anchor)
                .map_err(|error| format!("Attested normal pair trusted identity refused: {error}"))
        }
        DerivedTextureFamily::Mask => {
            let record_index = binding.record_index;
            let record = contract
                .derived_mask_textures
                .get(record_index)
                .ok_or_else(|| format!("Bound mask record {record_index} is absent"))?;
            let DerivedMaskTexture::MaskBc6hRgba16Float(mask) = record;
            let anchor = anchors
                .masks
                .get(record_index)
                .copied()
                .flatten()
                .ok_or_else(|| {
                    format!("Attested mask anchor is absent for record {record_index}")
                })?;
            mask.verify_trusted_identity(views, anchor)
                .map_err(|error| format!("Attested mask trusted identity refused: {error}"))
        }
    }
}

fn prepare_schema8_native_slot(
    slot: usize,
    texture: &SourceGraphTexture,
    views: &[&[u8]],
) -> Result<SourceGraphSchema8SlotImage, String> {
    let prepared = prepare_captured_source_graph_texture(texture, views)?;
    let requires_texture_compression_bc = prepared.requires_texture_compression_bc;
    Ok(SourceGraphSchema8SlotImage {
        slot,
        origin: SourceGraphSchema8SlotOrigin::NativeCapture,
        image: prepared.into_unqualified_image(),
        requires_texture_compression_bc,
    })
}

fn prepare_schema8_derived_slot(
    slot: usize,
    contract: &SourceGraphMaterialContract,
    views: &[&[u8]],
    binding: DerivedTextureBinding,
    anchors: &Schema8ResolvedAnchors<'_>,
    mask_sampler: Option<SourceGraphSamplerSettings>,
) -> Result<SourceGraphSchema8SlotImage, String> {
    match binding.family {
        DerivedTextureFamily::NormalPair => {
            let record_index = binding.record_index;
            let record = contract
                .derived_textures
                .get(record_index)
                .ok_or_else(|| format!("Bound normal pair record {record_index} is absent"))?;
            let DerivedTexture::NormalPairRgba8(pair) = record;
            let anchor = anchors
                .normal_pairs
                .get(record_index)
                .copied()
                .flatten()
                .ok_or_else(|| {
                    format!("Attested normal pair anchor is absent for record {record_index}")
                })?;
            let prepared = prepare_source_graph_derived_normal_pair_texture(pair, views, anchor)?;
            Ok(SourceGraphSchema8SlotImage {
                slot,
                origin: SourceGraphSchema8SlotOrigin::DerivedNormalPair { record_index },
                image: prepared.into_unqualified_image(),
                requires_texture_compression_bc: false,
            })
        }
        DerivedTextureFamily::Mask => {
            let record_index = binding.record_index;
            let record = contract
                .derived_mask_textures
                .get(record_index)
                .ok_or_else(|| format!("Bound mask record {record_index} is absent"))?;
            let DerivedMaskTexture::MaskBc6hRgba16Float(mask) = record;
            let anchor = anchors
                .masks
                .get(record_index)
                .copied()
                .flatten()
                .ok_or_else(|| {
                    format!("Attested mask anchor is absent for record {record_index}")
                })?;
            let prepared = prepare_source_graph_derived_mask_texture(
                mask,
                views,
                anchor,
                mask_sampler.ok_or("Mask record requires explicit mask sampler settings")?,
            )?;
            Ok(SourceGraphSchema8SlotImage {
                slot,
                origin: SourceGraphSchema8SlotOrigin::DerivedMask { record_index },
                image: prepared.into_unqualified_image(),
                requires_texture_compression_bc: false,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::image::{ImageAddressMode, ImageFilterMode};
    use forge_assets::source_graph_bundle::SourceGraphBlob;
    use forge_assets::source_graph_bundle::derived_mask_texture::{
        MASK_BC6H_RGBA16_FLOAT_OPERATION, MASK_TEXTURE_SCHEMA_VERSION, MaskRgba16FloatMip,
        MaskRgba16FloatStorage, MaskSource, RGBA16_FLOAT_BYTES_PER_TEXEL,
    };
    use forge_assets::source_graph_bundle::derived_texture::{
        DERIVED_TEXTURE_SCHEMA_VERSION, DERIVED_TEXTURE_SCHEMA_VERSION_V2,
        NORMAL_PAIR_RGBA8_OPERATION, NormalPairChannelMap, NormalPairMip, NormalPairSource,
        NormalPairSourceRole, NormalPairStorage,
    };
    use forge_assets::source_graph_bundle::{
        DERIVED_TEXTURE_BINDING_SCHEMA_VERSION, DerivedTextureBinding, DerivedTextureBindings,
        DerivedTextureFamily, SOURCE_GRAPH_TEXTURE_BINDINGS, SourceGraphImportedStorageFormat,
        SourceGraphImportedStorageMip, SourceGraphImportedTextureStorage,
        SourceGraphMaterialContract, SourceGraphPipelineState, SourceGraphResolvedStorageSampler,
        SourceGraphTexture,
    };

    /// Finite binary16 patterns, including values above 1.0, both signed
    /// zeroes, a subnormal and the largest finite magnitude.
    const FINITE_HALVES: [u16; 10] = [
        0x0000, 0x8000, 0x0001, 0x0400, 0x3800, 0x3C00, 0x3C01, 0x4000, 0x7BFF, 0xBC00,
    ];

    fn sampler_settings() -> SourceGraphSamplerSettings {
        SourceGraphSamplerSettings {
            filter_mode: 1,
            wrap_u: 0,
            wrap_v: 1,
            wrap_w: 0,
            anisotropy: 1,
            mip_bias: 0.0,
            source_mipmaps_enabled: true,
        }
    }

    fn rgba8_fixture() -> (Vec<u8>, SourceGraphDerivedTextureMetadata) {
        let data: Vec<u8> = (0..84).collect();
        let mips = [(4u32, 4u32, 0usize, 64usize), (2, 2, 64, 16), (1, 1, 80, 4)]
            .map(|(width, height, offset, bytes)| SourceGraphDerivedMip {
                width,
                height,
                offset,
                bytes,
                sha256: bytes_sha256(&data[offset..offset + bytes]),
            })
            .to_vec();
        let metadata = SourceGraphDerivedTextureMetadata {
            storage_sha256: bytes_sha256(&data),
            width: 4,
            height: 4,
            format: SourceGraphDerivedTextureFormat::Rgba8Unorm,
            mips,
            sampler: sampler_settings(),
        };
        (data, metadata)
    }

    fn rgba16_fixture() -> (Vec<u8>, SourceGraphDerivedTextureMetadata) {
        let mut data = Vec::with_capacity(168);
        for texel in 0..21usize {
            for channel in 0..4usize {
                let bits = FINITE_HALVES[(texel * 7 + channel * 3 + 6) % FINITE_HALVES.len()];
                data.extend_from_slice(&bits.to_le_bytes());
            }
        }
        for (channel, bits) in [0x3C01u16, 0x4000, 0x7BFF, 0xBC00].into_iter().enumerate() {
            data[channel * 2..channel * 2 + 2].copy_from_slice(&bits.to_le_bytes());
        }
        let mips = [
            (4u32, 4u32, 0usize, 128usize),
            (2, 2, 128, 32),
            (1, 1, 160, 8),
        ]
        .map(|(width, height, offset, bytes)| SourceGraphDerivedMip {
            width,
            height,
            offset,
            bytes,
            sha256: bytes_sha256(&data[offset..offset + bytes]),
        })
        .to_vec();
        let metadata = SourceGraphDerivedTextureMetadata {
            storage_sha256: bytes_sha256(&data),
            width: 4,
            height: 4,
            format: SourceGraphDerivedTextureFormat::Rgba16Float,
            mips,
            sampler: sampler_settings(),
        };
        (data, metadata)
    }

    fn resign(metadata: &mut SourceGraphDerivedTextureMetadata, data: &[u8]) {
        metadata.storage_sha256 = bytes_sha256(data);
        for mip in &mut metadata.mips {
            mip.sha256 = bytes_sha256(&data[mip.offset..mip.offset + mip.bytes]);
        }
    }

    struct MaskFixture {
        views: Vec<Vec<u8>>,
        record: MaskRgba16FloatTexture,
    }

    impl MaskFixture {
        fn new() -> Self {
            Self::with_meta(b"mask-source-meta-bytes".to_vec())
        }

        fn with_meta(source_meta: Vec<u8>) -> Self {
            const WIDTH: u32 = 4;
            const HEIGHT: u32 = 4;
            const MIP_COUNT: u32 = 3;
            // The mask contract stores the same eight-byte finite RGBA16Float
            // texels as the reviewed derived-texture fixture.
            let (storage, _) = rgba16_fixture();
            let views = vec![
                b"mask-source-exr-bytes".to_vec(),
                source_meta,
                b"mask-decode-receipt-bytes".to_vec(),
                storage,
            ];
            let mut record = MaskRgba16FloatTexture {
                schema_version: MASK_TEXTURE_SCHEMA_VERSION,
                source: MaskSource {
                    exr: mask_blob(0, &views[0]),
                    source_meta: mask_blob(1, &views[1]),
                    decode_receipt: mask_blob(2, &views[2]),
                },
                derived: MaskRgba16FloatStorage {
                    storage: mask_blob(3, &views[3]),
                    width: WIDTH,
                    height: HEIGHT,
                    mips: mask_mips(WIDTH, HEIGHT, MIP_COUNT, &views[3]),
                },
                identity: ContentHash::from_bytes([0; 32]),
            };
            record.identity = mask_record_identity(&record);
            Self { views, record }
        }

        fn views(&self) -> Vec<&[u8]> {
            self.views.iter().map(Vec::as_slice).collect()
        }

        fn anchor(&self) -> MaskTrustedIdentityAnchor {
            MaskTrustedIdentityAnchor {
                identity: self.record.identity,
                exr_sha256: self.record.source.exr.sha256,
                source_meta_sha256: self.record.source.source_meta.sha256,
                decode_receipt_sha256: self.record.source.decode_receipt.sha256,
                storage_sha256: self.record.derived.storage.sha256,
                width: self.record.derived.width,
                height: self.record.derived.height,
                mip_count: u32::try_from(self.record.derived.mips.len()).unwrap(),
            }
        }
    }

    /// The mask contract hashes this document without parsing it. A
    /// storage-less authored slot that repeats it must also pass the material
    /// contract's `TextureImporter` metadata admission, so the synthetic bytes
    /// carry that exact line; no real GUID, sampler or source pixel is claimed.
    fn mask_source_meta() -> Vec<u8> {
        b"fileFormatVersion: 2\nguid: abc00000000000000000000000000000\nTextureImporter:\n  mipmaps:\n    enableMipMap: 1\n    sRGBTexture: 1\n  textureType: 0\n".to_vec()
    }

    fn prepare_mask(fixture: &MaskFixture) -> Result<SourceGraphDerivedTexture, String> {
        prepare_source_graph_derived_mask_texture(
            &fixture.record,
            &fixture.views(),
            &fixture.anchor(),
            sampler_settings(),
        )
    }

    fn mask_blob(buffer_view: usize, bytes: &[u8]) -> SourceGraphBlob {
        SourceGraphBlob {
            buffer_view,
            sha256: bytes_sha256(bytes),
        }
    }

    fn mask_mips(
        width: u32,
        height: u32,
        mip_count: u32,
        storage: &[u8],
    ) -> Vec<MaskRgba16FloatMip> {
        let mut mips = Vec::new();
        let mut offset = 0u64;
        for level in 0..mip_count {
            let level_width = (width >> level).max(1);
            let level_height = (height >> level).max(1);
            let bytes =
                u64::from(level_width) * u64::from(level_height) * RGBA16_FLOAT_BYTES_PER_TEXEL;
            let start = usize::try_from(offset).unwrap();
            let end = usize::try_from(offset + bytes).unwrap();
            mips.push(MaskRgba16FloatMip {
                width: level_width,
                height: level_height,
                offset,
                bytes,
                sha256: bytes_sha256(&storage[start..end]),
            });
            offset += bytes;
        }
        mips
    }

    /// Test-side mirror of the pinned `openrpg.attested-mask-texture.identity.v1`
    /// domain. The production function is private to `forge_assets`; if that
    /// pin ever changes, these tests fail their trusted-identity check instead
    /// of silently sealing a divergent record.
    fn mask_record_identity(record: &MaskRgba16FloatTexture) -> ContentHash {
        let mut buffer = Vec::with_capacity(256);
        buffer.extend_from_slice(b"openrpg.attested-mask-texture.identity.v1\0");
        buffer.extend_from_slice(MASK_BC6H_RGBA16_FLOAT_OPERATION.as_bytes());
        buffer.push(0);
        buffer.extend_from_slice(&record.schema_version.to_be_bytes());
        buffer.extend_from_slice(record.source.exr.sha256.as_bytes());
        buffer.extend_from_slice(record.source.source_meta.sha256.as_bytes());
        buffer.extend_from_slice(record.source.decode_receipt.sha256.as_bytes());
        buffer.extend_from_slice(&record.derived.width.to_be_bytes());
        buffer.extend_from_slice(&record.derived.height.to_be_bytes());
        buffer.extend_from_slice(
            &u32::try_from(record.derived.mips.len())
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        buffer.extend_from_slice(&RGBA16_FLOAT_BYTES_PER_TEXEL.to_be_bytes());
        buffer.extend_from_slice(record.derived.storage.sha256.as_bytes());
        bytes_sha256(&buffer)
    }

    #[test]
    fn rgba8_exact_chain_prepares_linear_image_with_explicit_sampler() {
        let (data, metadata) = rgba8_fixture();
        let prepared = prepare_source_graph_derived_texture(&data, &metadata).unwrap();
        assert_eq!(
            prepared.image().texture_descriptor.format,
            TextureFormat::Rgba8Unorm
        );
        assert_eq!(prepared.image().texture_descriptor.mip_level_count, 3);
        assert_eq!(prepared.image().data.as_ref(), Some(&data));
        let ImageSampler::Descriptor(sampler) = &prepared.image().sampler else {
            panic!("derived texture must keep its explicit sampler");
        };
        assert_eq!(sampler.anisotropy_clamp, 1);
        assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.address_mode_w, ImageAddressMode::Repeat);
        assert_eq!(sampler.mipmap_filter, ImageFilterMode::Nearest);
    }

    #[test]
    fn rgba16_float_exact_chain_preserves_values_above_one_and_signed_zero() {
        let (data, metadata) = rgba16_fixture();
        assert_eq!(
            &data[..8],
            &[0x01, 0x3C, 0x00, 0x40, 0xFF, 0x7B, 0x00, 0xBC]
        );
        let prepared = prepare_source_graph_derived_texture(&data, &metadata).unwrap();
        assert_eq!(
            prepared.image().texture_descriptor.format,
            TextureFormat::Rgba16Float
        );
        assert_eq!(prepared.image().texture_descriptor.mip_level_count, 3);
        assert_eq!(prepared.image().data.as_deref(), Some(data.as_slice()));
        // 2.0, 65504.0 and -2.0 stay exact; clamping or normalization would
        // rewrite these bytes.
        assert_eq!(
            &prepared.image().data.as_ref().unwrap()[..8],
            &[0x01, 0x3C, 0x00, 0x40, 0xFF, 0x7B, 0x00, 0xBC]
        );
        assert!(
            data.as_chunks::<2>()
                .0
                .iter()
                .any(|half| u16::from_le_bytes(*half) == 0x8000)
        );
    }

    #[test]
    fn non_finite_half_values_refuse_even_after_rehashing() {
        for bits in [0x7C00u16, 0xFC00, 0x7E00, 0xFE00, 0x7DFF] {
            let (mut data, mut metadata) = rgba16_fixture();
            data[..2].copy_from_slice(&bits.to_le_bytes());
            resign(&mut metadata, &data);
            assert!(
                prepare_source_graph_derived_texture(&data, &metadata).is_err(),
                "{bits:04x}"
            );
        }
    }

    #[test]
    fn altered_storage_mip_offsets_and_trailing_bytes_refuse() {
        let (mut data, metadata) = rgba8_fixture();
        data[0] ^= 1;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (mut data, mut metadata) = rgba8_fixture();
        data[0] ^= 1;
        metadata.storage_sha256 = bytes_sha256(&data);
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.mips[1].offset += 1;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (mut data, mut metadata) = rgba8_fixture();
        data.push(0);
        resign(&mut metadata, &data);
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (mut data, mut metadata) = rgba16_fixture();
        data.pop();
        metadata.storage_sha256 = bytes_sha256(&data);
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());
    }

    #[test]
    fn wrong_dimensions_texel_units_and_incomplete_chains_refuse() {
        let (data, mut metadata) = rgba8_fixture();
        metadata.mips[0].width = 2;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.mips[0].bytes = 63;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba16_fixture();
        metadata.mips[0].bytes = 64;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.format = SourceGraphDerivedTextureFormat::Rgba16Float;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.mips.pop();
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.width = 0;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.height = 32_768;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());
    }

    #[test]
    fn invalid_sampler_settings_refuse_instead_of_falling_back() {
        let (data, mut metadata) = rgba8_fixture();
        metadata.sampler.anisotropy = 2;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.sampler.mip_bias = 0.5;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.sampler.mip_bias = f32::NAN;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.sampler.wrap_w = 3;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.sampler.filter_mode = 255;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.sampler.source_mipmaps_enabled = false;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());
    }

    #[test]
    fn empty_oversized_or_excessive_mip_declarations_refuse() {
        let (data, mut metadata) = rgba8_fixture();
        metadata.mips.clear();
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        let first = metadata.mips[0].clone();
        metadata.mips = vec![first; 33];
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());

        let (data, mut metadata) = rgba8_fixture();
        metadata.width = 16_385;
        assert!(prepare_source_graph_derived_texture(&data, &metadata).is_err());
    }

    #[test]
    fn into_unqualified_image_keeps_exact_bytes_and_descriptor_sampler() {
        let (data, metadata) = rgba16_fixture();
        let image = prepare_source_graph_derived_texture(&data, &metadata)
            .unwrap()
            .into_unqualified_image();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba16Float);
        assert_eq!(image.data.as_deref(), Some(data.as_slice()));
        assert!(matches!(image.sampler, ImageSampler::Descriptor(_)));
    }

    #[test]
    fn attested_mask_prepares_exact_rgba16_float_chain() {
        let fixture = MaskFixture::new();
        let prepared = prepare_mask(&fixture).unwrap();
        assert_eq!(
            prepared.image().texture_descriptor.format,
            TextureFormat::Rgba16Float
        );
        assert_eq!(prepared.image().texture_descriptor.mip_level_count, 3);
        assert_eq!(
            prepared.image().data.as_deref(),
            Some(fixture.views[3].as_slice())
        );
        // 2.0, 65504.0 and -2.0 stay exact: clamping or normalization would
        // rewrite these bytes.
        assert_eq!(
            &prepared.image().data.as_ref().unwrap()[..8],
            &[0x01, 0x3C, 0x00, 0x40, 0xFF, 0x7B, 0x00, 0xBC]
        );
        assert!(
            fixture.views[3]
                .as_chunks::<2>()
                .0
                .iter()
                .any(|half| u16::from_le_bytes(*half) == 0x8000)
        );
        let ImageSampler::Descriptor(sampler) = &prepared.image().sampler else {
            panic!("derived mask must keep its explicit sampler");
        };
        assert_eq!(sampler.anisotropy_clamp, 1);
        assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.address_mode_w, ImageAddressMode::Repeat);
        assert_eq!(sampler.mipmap_filter, ImageFilterMode::Nearest);
    }

    #[test]
    fn attested_mask_refuses_diverging_anchor() {
        let fixture = MaskFixture::new();
        let mut anchor = fixture.anchor();
        anchor.identity = ContentHash::from_bytes([0x5A; 32]);
        let error = prepare_source_graph_derived_mask_texture(
            &fixture.record,
            &fixture.views(),
            &anchor,
            sampler_settings(),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("trusted identity anchor diverges"),
            "{error}"
        );

        let mut anchor = fixture.anchor();
        anchor.storage_sha256 = ContentHash::from_bytes([0x5A; 32]);
        assert!(
            prepare_source_graph_derived_mask_texture(
                &fixture.record,
                &fixture.views(),
                &anchor,
                sampler_settings(),
            )
            .is_err()
        );
    }

    #[test]
    fn attested_mask_refuses_altered_or_missing_storage_bytes() {
        let mut fixture = MaskFixture::new();
        fixture.views[3][0] ^= 1;
        let anchor = fixture.anchor();
        let error = prepare_source_graph_derived_mask_texture(
            &fixture.record,
            &fixture.views(),
            &anchor,
            sampler_settings(),
        )
        .err()
        .unwrap();
        assert!(error.contains("SHA-256"), "{error}");

        let mut fixture = MaskFixture::new();
        let anchor = fixture.anchor();
        fixture.views.pop();
        let error = prepare_source_graph_derived_mask_texture(
            &fixture.record,
            &fixture.views(),
            &anchor,
            sampler_settings(),
        )
        .err()
        .unwrap();
        assert!(error.contains("blob view is absent"), "{error}");
    }

    #[test]
    fn attested_mask_refuses_altered_mip_metadata() {
        let mut fixture = MaskFixture::new();
        fixture.record.derived.mips[1].offset += 8;
        let anchor = fixture.anchor();
        let error = prepare_source_graph_derived_mask_texture(
            &fixture.record,
            &fixture.views(),
            &anchor,
            sampler_settings(),
        )
        .err()
        .unwrap();
        assert!(error.contains("mip chain"), "{error}");

        let mut fixture = MaskFixture::new();
        fixture.record.derived.mips[2].sha256 = ContentHash::from_bytes([0; 32]);
        let anchor = fixture.anchor();
        let error = prepare_source_graph_derived_mask_texture(
            &fixture.record,
            &fixture.views(),
            &anchor,
            sampler_settings(),
        )
        .err()
        .unwrap();
        assert!(error.contains("SHA-256"), "{error}");
    }

    #[test]
    fn attested_mask_refuses_unqualified_sampler_settings() {
        let fixture = MaskFixture::new();
        let mut sampler = sampler_settings();
        sampler.anisotropy = 4;
        assert!(
            prepare_source_graph_derived_mask_texture(
                &fixture.record,
                &fixture.views(),
                &fixture.anchor(),
                sampler,
            )
            .is_err()
        );

        let mut sampler = sampler_settings();
        sampler.source_mipmaps_enabled = false;
        assert!(
            prepare_source_graph_derived_mask_texture(
                &fixture.record,
                &fixture.views(),
                &fixture.anchor(),
                sampler,
            )
            .is_err()
        );
    }

    const PAIR_WIDTH: u32 = 4;
    const PAIR_MIP_COUNT: u32 = 3;
    const PAIR_ROCKY_GUID: &str = "abc00000000002446826695156919884";
    const PAIR_FOREST_GUID: &str = "abc00000000009216694136908906504";

    struct PairFixture {
        views: Vec<Vec<u8>>,
        record: NormalPairRgba8Texture,
    }

    impl PairFixture {
        fn new() -> Self {
            Self::with_layout(
                DERIVED_TEXTURE_SCHEMA_VERSION,
                NormalPairChannelMap::ADMITTED,
                pair_capture(PAIR_WIDTH, PAIR_MIP_COUNT, 1, true),
                pair_capture(PAIR_WIDTH, PAIR_MIP_COUNT, 2, false),
            )
        }

        fn new_v2() -> Self {
            Self::with_layout(
                DERIVED_TEXTURE_SCHEMA_VERSION_V2,
                NormalPairChannelMap::ADMITTED_V2,
                pair_capture(PAIR_WIDTH, PAIR_MIP_COUNT, 1, true),
                pair_capture(PAIR_WIDTH, PAIR_MIP_COUNT, 2, true),
            )
        }

        fn with_layout(
            schema_version: u32,
            channel_map: NormalPairChannelMap,
            first: Vec<u8>,
            second: Vec<u8>,
        ) -> Self {
            let derived = compose_pair(channel_map, &first, &second);
            let views = vec![
                pair_png(PAIR_WIDTH, 1),
                pair_meta(PAIR_ROCKY_GUID),
                first,
                pair_png(PAIR_WIDTH, 2),
                pair_meta(PAIR_FOREST_GUID),
                second,
                derived,
            ];
            let mut record = NormalPairRgba8Texture {
                schema_version,
                source_a: NormalPairSource {
                    texture_guid: PAIR_ROCKY_GUID.to_owned(),
                    png: pair_blob(0, &views[0]),
                    source_meta: pair_blob(1, &views[1]),
                    capture: pair_blob(2, &views[2]),
                    capture_mips: pair_mips(PAIR_WIDTH, PAIR_MIP_COUNT, &views[2]),
                },
                source_b: NormalPairSource {
                    texture_guid: PAIR_FOREST_GUID.to_owned(),
                    png: pair_blob(3, &views[3]),
                    source_meta: pair_blob(4, &views[4]),
                    capture: pair_blob(5, &views[5]),
                    capture_mips: pair_mips(PAIR_WIDTH, PAIR_MIP_COUNT, &views[5]),
                },
                channel_map,
                derived: NormalPairStorage {
                    storage: pair_blob(6, &views[6]),
                    width: PAIR_WIDTH,
                    height: PAIR_WIDTH,
                    mips: pair_mips(PAIR_WIDTH, PAIR_MIP_COUNT, &views[6]),
                    sampler: NormalPairSampler::PINNED,
                },
                identity: ContentHash::from_bytes([0; 32]),
            };
            record.identity = pair_record_identity(&record);
            Self { views, record }
        }

        fn views(&self) -> Vec<&[u8]> {
            self.views.iter().map(Vec::as_slice).collect()
        }

        fn anchor(&self) -> NormalPairTrustedIdentityAnchor {
            NormalPairTrustedIdentityAnchor {
                identity: self.record.identity,
                schema_version: self.record.schema_version,
                source_a_png_sha256: self.record.source_a.png.sha256,
                source_a_meta_sha256: self.record.source_a.source_meta.sha256,
                source_a_capture_sha256: self.record.source_a.capture.sha256,
                source_b_png_sha256: self.record.source_b.png.sha256,
                source_b_meta_sha256: self.record.source_b.source_meta.sha256,
                source_b_capture_sha256: self.record.source_b.capture.sha256,
                storage_sha256: self.record.derived.storage.sha256,
                width: self.record.derived.width,
                height: self.record.derived.height,
                mip_count: u32::try_from(self.record.derived.mips.len()).unwrap(),
            }
        }
    }

    fn prepare_pair(fixture: &PairFixture) -> Result<SourceGraphDerivedTexture, String> {
        prepare_pair_with(fixture, &fixture.anchor())
    }

    fn prepare_pair_with(
        fixture: &PairFixture,
        anchor: &NormalPairTrustedIdentityAnchor,
    ) -> Result<SourceGraphDerivedTexture, String> {
        prepare_source_graph_derived_normal_pair_texture(&fixture.record, &fixture.views(), anchor)
    }

    fn pair_blob(buffer_view: usize, bytes: &[u8]) -> SourceGraphBlob {
        SourceGraphBlob {
            buffer_view,
            sha256: bytes_sha256(bytes),
        }
    }

    fn pair_capture(width: u32, mip_count: u32, seed: u32, first_style: bool) -> Vec<u8> {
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

    fn compose_pair(map: NormalPairChannelMap, first: &[u8], second: &[u8]) -> Vec<u8> {
        let outputs = [map.r, map.g, map.b, map.a];
        let mut bytes = Vec::with_capacity(first.len());
        for (first_texel, second_texel) in first
            .as_chunks::<4>()
            .0
            .iter()
            .zip(second.as_chunks::<4>().0)
        {
            let mut output = [0u8; 4];
            for (channel, lane) in outputs.iter().enumerate() {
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

    fn pair_mips(width: u32, mip_count: u32, storage: &[u8]) -> Vec<NormalPairMip> {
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

    fn pair_png(width: u32, seed: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut header = Vec::new();
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        push_pair_chunk(&mut bytes, *b"IHDR", &header);
        push_pair_chunk(&mut bytes, *b"IDAT", &[seed]);
        push_pair_chunk(&mut bytes, *b"IEND", &[]);
        bytes
    }

    fn push_pair_chunk(bytes: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        let length = u32::try_from(data.len()).unwrap();
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(&kind);
        bytes.extend_from_slice(data);
        bytes.extend_from_slice(&[0; 4]);
    }

    fn pair_meta(guid: &str) -> Vec<u8> {
        format!(
            "fileFormatVersion: 2\nguid: {guid}\nTextureImporter:\n  mipmaps:\n    enableMipMap: 1\n    sRGBTexture: 0\n  textureType: 1\n"
        )
        .into_bytes()
    }

    /// Test-side mirror of `openrpg.derived-texture.identity.v1`. The production
    /// function is private to `forge_assets`; if that pin changes, these tests
    /// fail the trusted-identity check instead of sealing a divergent record.
    fn pair_record_identity(record: &NormalPairRgba8Texture) -> ContentHash {
        let mut buffer = Vec::with_capacity(512);
        buffer.extend_from_slice(b"openrpg.derived-texture.identity.v1\0");
        buffer.extend_from_slice(NORMAL_PAIR_RGBA8_OPERATION.as_bytes());
        buffer.push(0);
        buffer.extend_from_slice(&record.schema_version.to_be_bytes());
        for (guid, source) in [
            (&record.source_a.texture_guid, &record.source_a),
            (&record.source_b.texture_guid, &record.source_b),
        ] {
            buffer.extend_from_slice(&pair_guid_bytes(guid));
            buffer.extend_from_slice(source.png.sha256.as_bytes());
            buffer.extend_from_slice(source.source_meta.sha256.as_bytes());
            buffer.extend_from_slice(source.capture.sha256.as_bytes());
        }
        for lane in [
            record.channel_map.r,
            record.channel_map.g,
            record.channel_map.b,
            record.channel_map.a,
        ] {
            buffer.push(match lane.source {
                NormalPairSourceRole::A => 0,
                NormalPairSourceRole::B => 1,
            });
            buffer.push(lane.channel.index());
        }
        buffer.extend_from_slice(&record.derived.width.to_be_bytes());
        buffer.extend_from_slice(&record.derived.height.to_be_bytes());
        buffer.extend_from_slice(
            &u32::try_from(record.derived.mips.len())
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        buffer.push(record.derived.sampler.filter_mode);
        buffer.extend_from_slice(&record.derived.sampler.wrap);
        buffer.push(record.derived.sampler.anisotropy);
        buffer.extend_from_slice(&record.derived.sampler.mip_bias.to_bits().to_be_bytes());
        buffer.extend_from_slice(record.derived.storage.sha256.as_bytes());
        bytes_sha256(&buffer)
    }

    fn pair_guid_bytes(text: &str) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        for (index, pair) in text.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            bytes[index] = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
        }
        bytes
    }

    #[test]
    fn attested_normal_pair_prepares_exact_rgba8_chain() {
        for fixture in [PairFixture::new(), PairFixture::new_v2()] {
            let prepared = prepare_pair(&fixture).unwrap();
            assert_eq!(
                prepared.image().texture_descriptor.format,
                TextureFormat::Rgba8Unorm
            );
            assert_eq!(
                prepared.image().texture_descriptor.mip_level_count,
                PAIR_MIP_COUNT
            );
            assert_eq!(
                prepared.image().data.as_deref(),
                Some(fixture.views[6].as_slice())
            );
            let ImageSampler::Descriptor(sampler) = &prepared.image().sampler else {
                panic!("derived normal pair must keep its explicit sampler");
            };
            assert_eq!(sampler.anisotropy_clamp, 1);
            assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
            assert_eq!(sampler.address_mode_v, ImageAddressMode::Repeat);
            assert_eq!(sampler.address_mode_w, ImageAddressMode::Repeat);
            assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
            assert_eq!(sampler.mag_filter, ImageFilterMode::Linear);
            assert_eq!(sampler.mipmap_filter, ImageFilterMode::Nearest);
        }
    }

    #[test]
    fn attested_normal_pair_refuses_diverging_anchor() {
        let fixture = PairFixture::new();
        let mut anchor = fixture.anchor();
        anchor.identity = ContentHash::from_bytes([0x5A; 32]);
        let error = prepare_pair_with(&fixture, &anchor).err().unwrap();
        assert!(
            error.contains("trusted identity anchor diverges"),
            "{error}"
        );

        let mut anchor = fixture.anchor();
        anchor.storage_sha256 = ContentHash::from_bytes([0x5A; 32]);
        assert!(prepare_pair_with(&fixture, &anchor).is_err());

        let mut anchor = fixture.anchor();
        anchor.schema_version = DERIVED_TEXTURE_SCHEMA_VERSION_V2;
        assert!(prepare_pair_with(&fixture, &anchor).is_err());
    }

    #[test]
    fn attested_normal_pair_refuses_altered_or_missing_storage_bytes() {
        let mut fixture = PairFixture::new();
        fixture.views[6][0] ^= 1;
        let error = prepare_pair(&fixture).err().unwrap();
        assert!(error.contains("SHA-256"), "{error}");

        let mut fixture = PairFixture::new();
        fixture.views.pop();
        let error = prepare_pair(&fixture).err().unwrap();
        assert!(error.contains("blob view is absent"), "{error}");
    }

    #[test]
    fn attested_normal_pair_refuses_altered_mip_metadata() {
        let mut fixture = PairFixture::new();
        fixture.record.derived.mips[1].offset += 4;
        let error = prepare_pair(&fixture).err().unwrap();
        assert!(error.contains("mip chain"), "{error}");

        let mut fixture = PairFixture::new();
        fixture.record.derived.mips[2].sha256 = ContentHash::from_bytes([0; 32]);
        let error = prepare_pair(&fixture).err().unwrap();
        assert!(error.contains("SHA-256"), "{error}");
    }

    #[test]
    fn attested_normal_pair_refuses_a_sampler_outside_the_pinned_declaration() {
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
                mip_bias: 0.5,
                ..NormalPairSampler::PINNED
            },
        ] {
            let mut fixture = PairFixture::new();
            fixture.record.derived.sampler = sampler;
            let error = prepare_pair(&fixture).err().unwrap();
            assert!(
                error.contains("sampler is not the pinned declaration"),
                "{sampler:?}: {error}"
            );
        }
    }

    fn view_refs(views: &[Vec<u8>]) -> Vec<&[u8]> {
        views.iter().map(Vec::as_slice).collect()
    }

    fn slot_shader(slots: usize) -> String {
        (0..slots)
            .map(|slot| {
                let (texture, sampler) = SOURCE_GRAPH_TEXTURE_BINDINGS[slot];
                format!(
                    "@group(#{{MATERIAL_BIND_GROUP}}) @binding({texture}) var t{slot}:texture_2d<f32>;\n@group(#{{MATERIAL_BIND_GROUP}}) @binding({sampler}) var s{slot}:sampler;"
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn storage_less_slot(views: &[Vec<u8>], png: usize, meta: usize) -> SourceGraphTexture {
        let meta_hash = bytes_sha256(&views[meta]);
        SourceGraphTexture {
            png: SourceGraphBlob {
                buffer_view: png,
                sha256: bytes_sha256(&views[png]),
            },
            source_meta: SourceGraphBlob {
                buffer_view: meta,
                sha256: meta_hash,
            },
            source_meta_sha256: meta_hash,
            is_srgb: false,
            source_mipmaps: true,
            filter_mode: -1,
            wrap: [-1; 3],
            anisotropy: -1,
            mip_bias: 0.0,
            imported_storage: None,
        }
    }

    fn schema8_contract(
        shader_index: usize,
        shader_hash: ContentHash,
        textures: Vec<SourceGraphTexture>,
    ) -> SourceGraphMaterialContract {
        SourceGraphMaterialContract {
            schema_version: 8,
            source_program_sha256: shader_hash,
            source_material_sha256: shader_hash,
            forward: SourceGraphBlob {
                buffer_view: shader_index,
                sha256: shader_hash,
            },
            prepass: SourceGraphBlob {
                buffer_view: shader_index,
                sha256: shader_hash,
            },
            libraries: vec![],
            textures,
            scene_textures: vec![],
            state: SourceGraphPipelineState {
                color_write_mask: Some(15),
                color_blend: [1, 0],
                alpha_blend: [1, 0],
                forward_cull: 2,
                prepass_cull: 2,
                depth_compare: 4,
                write_depth: true,
                transparent: false,
                alpha_test: false,
                alpha_to_coverage: false,
                render_queue: 2000,
                disabled_passes: vec![],
            },
            requires_original_vertex_color: false,
            normal_decode_modes: [None; 8],
            scalar_parameters: None,
            derived_textures: vec![],
            derived_mask_textures: vec![],
            derived_texture_bindings: None,
        }
    }

    fn offset_mask_record(record: &mut MaskRgba16FloatTexture, offset: usize) {
        record.source.exr.buffer_view += offset;
        record.source.source_meta.buffer_view += offset;
        record.source.decode_receipt.buffer_view += offset;
        record.derived.storage.buffer_view += offset;
    }

    fn offset_pair_record(record: &mut NormalPairRgba8Texture, offset: usize) {
        record.source_a.png.buffer_view += offset;
        record.source_a.source_meta.buffer_view += offset;
        record.source_a.capture.buffer_view += offset;
        record.source_b.png.buffer_view += offset;
        record.source_b.source_meta.buffer_view += offset;
        record.source_b.capture.buffer_view += offset;
        record.derived.storage.buffer_view += offset;
    }

    struct NativeFixture {
        texture: SourceGraphTexture,
        png: Vec<u8>,
        meta: Vec<u8>,
        storage: Vec<u8>,
        capture: Vec<u8>,
    }

    fn native_capture(storage: &[u8]) -> Vec<u8> {
        const WIDTH: u32 = 4;
        const MIP_COUNT: u32 = 3;
        const BLOCK_BYTES: u64 = 8;
        serde_json::to_vec(&serde_json::json!({
            "cases": [{
                "width": WIDTH,
                "height": WIDTH,
                "mip_count": MIP_COUNT,
                "raw_whole_bytes": storage.len(),
                "graphics_format": "R_BC4_UNorm",
                "expected_identity_matches": true,
                "error": "",
                "filter_mode": 1,
                "wrap_u": 1,
                "wrap_v": 1,
                "wrap_w": 1,
                "anisotropy": 1,
                "mip_bias": 0.0,
                "importer_srgb": false,
                "imported_settings_json": serde_json::json!({
                    "mipmaps": { "m_EnableMipMap": 1 }
                })
                .to_string(),
                "mips": (0..MIP_COUNT)
                    .map(|level| serde_json::json!({
                        "level": level,
                        "width": (WIDTH >> level).max(1),
                        "height": (WIDTH >> level).max(1),
                        "bytes": BLOCK_BYTES
                    }))
                    .collect::<Vec<_>>()
            }]
        }))
        .unwrap()
    }

    impl NativeFixture {
        fn new() -> Self {
            const WIDTH: u32 = 4;
            const MIP_COUNT: u32 = 3;
            const BLOCK_BYTES: u64 = 8;
            let storage = vec![7_u8; 24];
            let mips = (0..MIP_COUNT)
                .map(|level| {
                    let start = usize::try_from(level).unwrap() * 8;
                    SourceGraphImportedStorageMip {
                        width: (WIDTH >> level).max(1),
                        height: (WIDTH >> level).max(1),
                        offset: u64::from(level) * BLOCK_BYTES,
                        bytes: BLOCK_BYTES,
                        sha256: bytes_sha256(&storage[start..start + 8]),
                    }
                })
                .collect::<Vec<_>>();
            let capture = native_capture(&storage);
            let png = pair_png(WIDTH, 9);
            let meta = b"fileFormatVersion: 2\nTextureImporter:\n  mipmaps:\n    enableMipMap: 1\n    sRGBTexture: 0\n".to_vec();
            let meta_hash = bytes_sha256(&meta);
            let texture = SourceGraphTexture {
                png: SourceGraphBlob {
                    buffer_view: 0,
                    sha256: bytes_sha256(&png),
                },
                source_meta: SourceGraphBlob {
                    buffer_view: 1,
                    sha256: meta_hash,
                },
                source_meta_sha256: meta_hash,
                is_srgb: false,
                source_mipmaps: true,
                filter_mode: 1,
                wrap: [1; 3],
                anisotropy: 1,
                mip_bias: 0.0,
                imported_storage: Some(SourceGraphImportedTextureStorage {
                    native_capture: None,
                    source_binding: None,
                    schema_version: 1,
                    storage: SourceGraphBlob {
                        buffer_view: 2,
                        sha256: bytes_sha256(&storage),
                    },
                    capture: SourceGraphBlob {
                        buffer_view: 3,
                        sha256: bytes_sha256(&capture),
                    },
                    capture_case_index: 0,
                    width: WIDTH,
                    height: WIDTH,
                    format: SourceGraphImportedStorageFormat::Bc4RUnorm,
                    mips,
                    sampler: SourceGraphResolvedStorageSampler {
                        filter_mode: 1,
                        wrap: [1; 3],
                        anisotropy: 1,
                        mip_bias: 0.0,
                        source_mipmaps_enabled: true,
                    },
                }),
            };
            Self {
                texture,
                png,
                meta,
                storage,
                capture,
            }
        }

        fn push_views(&self, views: &mut Vec<Vec<u8>>) -> usize {
            let offset = views.len();
            views.push(self.png.clone());
            views.push(self.meta.clone());
            views.push(self.storage.clone());
            views.push(self.capture.clone());
            offset
        }

        fn offset(&mut self, offset: usize) {
            self.texture.png.buffer_view += offset;
            self.texture.source_meta.buffer_view += offset;
            let storage = self.texture.imported_storage.as_mut().unwrap();
            storage.storage.buffer_view += offset;
            storage.capture.buffer_view += offset;
        }
    }

    struct MixedSchema8Fixture {
        contract: SourceGraphMaterialContract,
        views: Vec<Vec<u8>>,
        pair_anchor: NormalPairTrustedIdentityAnchor,
        mask_anchor: MaskTrustedIdentityAnchor,
        native_storage: Vec<u8>,
        derived_pair_storage: Vec<u8>,
        derived_mask_storage: Vec<u8>,
    }

    fn mixed_schema8_fixture() -> MixedSchema8Fixture {
        let pair = PairFixture::new();
        let mask = MaskFixture::with_meta(mask_source_meta());
        let mut native = NativeFixture::new();
        let pair_anchor = pair.anchor();
        let mask_anchor = mask.anchor();
        let native_storage = native.storage.clone();
        let derived_pair_storage = pair.views[6].clone();
        let derived_mask_storage = mask.views[3].clone();

        let mut views = Vec::new();
        views.extend(pair.views.iter().cloned());
        let mask_offset = views.len();
        views.extend(mask.views.iter().cloned());
        let mask_png = views.len();
        views.push(pair_png(4, 4));
        let native_offset = native.push_views(&mut views);
        native.offset(native_offset);
        let shader_index = views.len();
        views.push(slot_shader(3).into_bytes());
        let shader_hash = bytes_sha256(&views[shader_index]);

        let mut mask_record = mask.record.clone();
        offset_mask_record(&mut mask_record, mask_offset);
        let mut contract = schema8_contract(
            shader_index,
            shader_hash,
            vec![
                storage_less_slot(&views, 0, 1),
                native.texture,
                storage_less_slot(&views, mask_png, mask_offset + 1),
            ],
        );
        contract.derived_textures = vec![DerivedTexture::NormalPairRgba8(pair.record.clone())];
        contract.derived_mask_textures = vec![DerivedMaskTexture::MaskBc6hRgba16Float(mask_record)];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries: vec![
                DerivedTextureBinding {
                    slot: 2,
                    family: DerivedTextureFamily::Mask,
                    record_index: 0,
                },
                DerivedTextureBinding {
                    slot: 0,
                    family: DerivedTextureFamily::NormalPair,
                    record_index: 0,
                },
            ],
        });
        MixedSchema8Fixture {
            contract,
            views,
            pair_anchor,
            mask_anchor,
            native_storage,
            derived_pair_storage,
            derived_mask_storage,
        }
    }

    fn mixed_anchors(fixture: &MixedSchema8Fixture) -> [SourceGraphDerivedRecordAnchor; 2] {
        [
            SourceGraphDerivedRecordAnchor::NormalPair {
                record_index: 0,
                anchor: fixture.pair_anchor.clone(),
            },
            SourceGraphDerivedRecordAnchor::Mask {
                record_index: 0,
                anchor: fixture.mask_anchor.clone(),
            },
        ]
    }

    struct NativeBoundSchema8Fixture {
        contract: SourceGraphMaterialContract,
        views: Vec<Vec<u8>>,
        anchor: NormalPairTrustedIdentityAnchor,
        native_storage: Vec<u8>,
    }

    fn native_bound_schema8_fixture() -> NativeBoundSchema8Fixture {
        let pair = PairFixture::new();
        let anchor = pair.anchor();
        let mut native = NativeFixture::new();
        let native_storage = native.storage.clone();
        let mut views = Vec::new();
        let native_offset = native.push_views(&mut views);
        native.offset(native_offset);
        let pair_offset = views.len();
        views.extend(pair.views.iter().cloned());
        let shader_index = views.len();
        views.push(slot_shader(1).into_bytes());
        let shader_hash = bytes_sha256(&views[shader_index]);
        let mut pair_record = pair.record.clone();
        offset_pair_record(&mut pair_record, pair_offset);
        let mut contract = schema8_contract(shader_index, shader_hash, vec![native.texture]);
        contract.derived_textures = vec![DerivedTexture::NormalPairRgba8(pair_record)];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries: vec![DerivedTextureBinding {
                slot: 0,
                family: DerivedTextureFamily::NormalPair,
                record_index: 0,
            }],
        });
        NativeBoundSchema8Fixture {
            contract,
            views,
            anchor,
            native_storage,
        }
    }

    #[test]
    fn schema8_slot_images_preserve_authored_order_and_native_bytes() {
        let fixture = mixed_schema8_fixture();
        let views = view_refs(&fixture.views);
        let images = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &mixed_anchors(&fixture),
            Some(sampler_settings()),
        )
        .unwrap();
        assert_eq!(images.len(), 3);
        assert_eq!(images[0].slot(), 0);
        assert_eq!(
            images[0].origin(),
            SourceGraphSchema8SlotOrigin::DerivedNormalPair { record_index: 0 }
        );
        assert_eq!(
            images[0].image().texture_descriptor.format,
            TextureFormat::Rgba8Unorm
        );
        assert_eq!(
            images[0].image().data.as_deref(),
            Some(fixture.derived_pair_storage.as_slice())
        );
        assert!(!images[0].requires_texture_compression_bc());

        assert_eq!(images[1].slot(), 1);
        assert_eq!(
            images[1].origin(),
            SourceGraphSchema8SlotOrigin::NativeCapture
        );
        assert_eq!(
            images[1].image().texture_descriptor.format,
            TextureFormat::Bc4RUnorm
        );
        assert_eq!(
            images[1].image().data.as_deref(),
            Some(fixture.native_storage.as_slice())
        );
        assert!(images[1].requires_texture_compression_bc());

        assert_eq!(images[2].slot(), 2);
        assert_eq!(
            images[2].origin(),
            SourceGraphSchema8SlotOrigin::DerivedMask { record_index: 0 }
        );
        assert_eq!(
            images[2].image().texture_descriptor.format,
            TextureFormat::Rgba16Float
        );
        assert_eq!(
            images[2].image().data.as_deref(),
            Some(fixture.derived_mask_storage.as_slice())
        );
        assert!(!images[2].requires_texture_compression_bc());
        let ImageSampler::Descriptor(sampler) = &images[2].image().sampler else {
            panic!("derived mask must keep its explicit sampler");
        };
        assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.mipmap_filter, ImageFilterMode::Nearest);
    }

    #[test]
    fn schema8_absent_or_unknown_anchor_is_refused() {
        let fixture = mixed_schema8_fixture();
        let views = view_refs(&fixture.views);
        let mask_only = [SourceGraphDerivedRecordAnchor::Mask {
            record_index: 0,
            anchor: fixture.mask_anchor.clone(),
        }];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &mask_only,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("normal pair anchor is absent"), "{error}");

        let pair_only = [SourceGraphDerivedRecordAnchor::NormalPair {
            record_index: 0,
            anchor: fixture.pair_anchor.clone(),
        }];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &pair_only,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("mask anchor is absent"), "{error}");

        let unknown = [
            SourceGraphDerivedRecordAnchor::NormalPair {
                record_index: 1,
                anchor: fixture.pair_anchor.clone(),
            },
            SourceGraphDerivedRecordAnchor::Mask {
                record_index: 0,
                anchor: fixture.mask_anchor.clone(),
            },
        ];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &unknown,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("unknown record 1"), "{error}");
    }

    #[test]
    fn schema8_duplicate_or_diverging_anchor_is_refused() {
        let fixture = mixed_schema8_fixture();
        let views = view_refs(&fixture.views);
        let pair = SourceGraphDerivedRecordAnchor::NormalPair {
            record_index: 0,
            anchor: fixture.pair_anchor.clone(),
        };
        let duplicate = [
            pair.clone(),
            pair,
            SourceGraphDerivedRecordAnchor::Mask {
                record_index: 0,
                anchor: fixture.mask_anchor.clone(),
            },
        ];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &duplicate,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("Duplicate attested normal pair anchor"),
            "{error}"
        );

        let mut pair_anchor = fixture.pair_anchor.clone();
        pair_anchor.identity = ContentHash::from_bytes([0x5A; 32]);
        let diverging_pair = [
            SourceGraphDerivedRecordAnchor::NormalPair {
                record_index: 0,
                anchor: pair_anchor,
            },
            SourceGraphDerivedRecordAnchor::Mask {
                record_index: 0,
                anchor: fixture.mask_anchor.clone(),
            },
        ];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &diverging_pair,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("trusted identity anchor diverges"),
            "{error}"
        );

        let mut mask_anchor = fixture.mask_anchor.clone();
        mask_anchor.storage_sha256 = ContentHash::from_bytes([0x5A; 32]);
        let diverging_mask = [
            SourceGraphDerivedRecordAnchor::NormalPair {
                record_index: 0,
                anchor: fixture.pair_anchor.clone(),
            },
            SourceGraphDerivedRecordAnchor::Mask {
                record_index: 0,
                anchor: mask_anchor,
            },
        ];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &diverging_mask,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("trusted identity anchor diverges"),
            "{error}"
        );
    }

    #[test]
    fn schema8_duplicate_binding_is_refused() {
        let mut fixture = mixed_schema8_fixture();
        fixture
            .contract
            .derived_texture_bindings
            .as_mut()
            .unwrap()
            .entries[1]
            .slot = 2;
        let views = view_refs(&fixture.views);
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &mixed_anchors(&fixture),
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("DuplicateSlot"), "{error}");
    }

    #[test]
    fn schema8_storage_less_slot_without_binding_is_refused() {
        let mut fixture = mixed_schema8_fixture();
        fixture.contract.derived_texture_bindings = None;
        let views = view_refs(&fixture.views);
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &[],
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("Schema 8 slot images refused"), "{error}");
    }

    #[test]
    fn schema8_anchor_without_binding_declaration_is_refused() {
        let mut fixture = native_bound_schema8_fixture();
        fixture.contract.derived_texture_bindings = None;
        let views = view_refs(&fixture.views);
        let anchors = [SourceGraphDerivedRecordAnchor::NormalPair {
            record_index: 0,
            anchor: fixture.anchor.clone(),
        }];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &anchors,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("no binding declaration"), "{error}");
    }

    #[test]
    fn schema8_binding_does_not_replace_native_storage_and_checks_its_anchor() {
        let fixture = native_bound_schema8_fixture();
        let views = view_refs(&fixture.views);
        let anchors = [SourceGraphDerivedRecordAnchor::NormalPair {
            record_index: 0,
            anchor: fixture.anchor.clone(),
        }];
        let images = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &anchors,
            Some(sampler_settings()),
        )
        .unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(
            images[0].origin(),
            SourceGraphSchema8SlotOrigin::NativeCapture
        );
        assert_eq!(
            images[0].image().texture_descriptor.format,
            TextureFormat::Bc4RUnorm
        );
        assert_eq!(
            images[0].image().data.as_deref(),
            Some(fixture.native_storage.as_slice())
        );

        let mut diverging = fixture.anchor.clone();
        diverging.identity = ContentHash::from_bytes([0x5A; 32]);
        let anchors = [SourceGraphDerivedRecordAnchor::NormalPair {
            record_index: 0,
            anchor: diverging,
        }];
        let error = prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &anchors,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("trusted identity anchor diverges"),
            "{error}"
        );
    }

    #[test]
    fn schema8_cpu_slot_images_do_not_open_the_loader_guard() {
        let fixture = mixed_schema8_fixture();
        let views = view_refs(&fixture.views);
        prepare_source_graph_schema8_slot_images(
            &fixture.contract,
            &views,
            &mixed_anchors(&fixture),
            Some(sampler_settings()),
        )
        .unwrap();
        let error =
            crate::source_graph_glb::source_graph_program_from_glb(&fixture.contract, &views)
                .err()
                .expect("schema 8 must stay refused by the loader");
        assert!(error.contains("schema 8"), "{error}");
        assert!(error.contains("image registration"), "{error}");
    }

    #[test]
    fn schema8_program_builds_from_external_anchors_and_keeps_external_handles_refused() {
        use crate::source_graph::{
            SourceGraphSceneSampling, SourceGraphShaderRegistry, SourceGraphUniforms,
        };
        use bevy::prelude::{Assets, Mat4, Shader, Vec4};
        let fixture = mixed_schema8_fixture();
        let views = view_refs(&fixture.views);
        let program = crate::source_graph_glb::source_graph_program_from_glb_with_derived_anchors(
            &fixture.contract,
            &views,
            &mixed_anchors(&fixture),
            Some(sampler_settings()),
        )
        .unwrap();
        assert!(program.requires_captured_images());
        assert_eq!(program.program.required_texture_count, 3);
        assert_eq!(program.original_texture_imports.len(), 3);
        assert_eq!(program.original_render_queue, 2000);
        assert!(program.scene_textures.is_empty());
        let program = program
            .with_scene_sampling(SourceGraphSceneSampling::Authored, None)
            .unwrap();
        // The dedicated batch must stay internal: caller-supplied image
        // handles are still refused for this program.
        let source = SourceGraphUniforms {
            source_object_from_target_object: Mat4::IDENTITY,
            target_object_from_source_object: Mat4::IDENTITY,
            source_world_from_target_world: Mat4::IDENTITY,
            source_absolute_world_from_target_world: Mat4::IDENTITY,
            source_time_parameters: Vec4::ZERO,
            source_previous_time_parameters: Vec4::ZERO,
            source_scale_mip_min: Vec4::ONE,
            normal_decode_modes: [Vec4::ZERO; 2],
        };
        let error = program
            .register(
                &mut Assets::<Shader>::default(),
                &mut SourceGraphShaderRegistry::default(),
                source,
                vec![],
            )
            .err()
            .unwrap();
        assert!(error.contains("register_captured_images"), "{error}");
    }

    #[test]
    fn schema8_program_refuses_absent_or_diverging_external_anchors() {
        let fixture = mixed_schema8_fixture();
        let views = view_refs(&fixture.views);
        let error = crate::source_graph_glb::source_graph_program_from_glb_with_derived_anchors(
            &fixture.contract,
            &views,
            &[],
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("anchor is absent"), "{error}");

        let mut diverging = mixed_anchors(&fixture);
        let SourceGraphDerivedRecordAnchor::NormalPair { anchor, .. } = &mut diverging[0] else {
            panic!("first anchor must be the normal pair");
        };
        anchor.identity = ContentHash::from_bytes([0x5A; 32]);
        let error = crate::source_graph_glb::source_graph_program_from_glb_with_derived_anchors(
            &fixture.contract,
            &views,
            &diverging,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(
            error.contains("trusted identity anchor diverges"),
            "{error}"
        );
    }

    #[test]
    fn schema8_program_refuses_unbound_records_and_other_schema_versions() {
        let mut native = native_bound_schema8_fixture();
        native.contract.derived_texture_bindings = None;
        let views = view_refs(&native.views);
        let error = crate::source_graph_glb::source_graph_program_from_glb_with_derived_anchors(
            &native.contract,
            &views,
            &[],
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("must be bound"), "{error}");

        let mut fixture = mixed_schema8_fixture();
        fixture.contract.schema_version = 7;
        let views = view_refs(&fixture.views);
        let anchors = mixed_anchors(&fixture);
        let error = crate::source_graph_glb::source_graph_program_from_glb_with_derived_anchors(
            &fixture.contract,
            &views,
            &anchors,
            Some(sampler_settings()),
        )
        .err()
        .unwrap();
        assert!(error.contains("requires schema 8"), "{error}");
    }
}
