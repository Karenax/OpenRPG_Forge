//! Attested BC6H mask decoded to `RGBA16Float`, kept separate from native
//! storage.
//!
//! This slice admits exactly one operation, `mask_bc6h_rgba16_float`: a
//! linear, non-sRGB `RGBA16Float` mip chain whose four 16-bit half channels are
//! stored little-endian, eight bytes per texel, together with the pinned
//! identities of the source EXR, its importer metadata and the receipt that
//! records the accepted decode. The module performs no I/O and decodes
//! nothing: callers provide the exact referenced bytes through `views`,
//! indexed by `SourceGraphBlob::buffer_view`.
//!
//! Integrity admission checks the pinned SHA-256 identities, the exact
//! contiguous mip chain without trailing bytes, eight bytes per texel, and
//! that every stored half is finite. Values above 1.0, negative values and
//! signed zero are preserved bit for bit: the contract neither clamps nor
//! normalizes the mask. `NaN` and positive or negative infinity are refused.
//!
//! The admitted geometry follows the pinned observation receipt
//! `lot100-mountain-c-mask-full-texel-20261215.v1.json`: its 12 verified levels
//! and 5,592,405 texels are the full chain of a 2048 x 2048 extent, i.e. eight
//! bytes per texel here. The receipt is a Unity reference GPU observation, not
//! a Forge qualification, and this module does not hard-code that asset's
//! hashes or dimensions.
//!
//! Known limits: the source EXR and its metadata are pinned but neither decoded
//! nor interpreted, so a valid hash proves the exact bytes, not their content.
//! This contract does not re-derive the mask from the EXR either: it binds the
//! pinned source identities and decode receipt to the exact stored bytes, and
//! decode equivalence stays a separate qualification.
//!
//! `MaskRgba16FloatTexture::verify_trusted_identity` is a separate, opt-in
//! comparison: it re-runs `validate_integrity` on the caller-supplied `views`
//! on every call, then checks the admitted record against an anchor that must
//! be authenticated outside the GLB. A `MaskTextureAdmission` is never accepted
//! as proof: its fields are public, so any caller can forge one. The derived
//! identity, the EXR, importer metadata, decode receipt and storage hashes, the
//! dimensions and the mip count must all agree. There is no default anchor, and
//! a match proves neither licence provenance nor a GPU, renderer or asset
//! qualification.
//!
//! No sampler, filtering, material, GPU, renderer, HDRP, Studio, runtime or
//! asset qualification is granted. Sampler admission stays a separate step and
//! must not be inferred from this record. `ImportedTextureStorage`,
//! `NativeCaptureProtocol` and the native BC6H guard keep their objects and
//! refusals unchanged.
use super::SourceGraphBlob;
use forge_core::{ContentHash, bytes_sha256};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Schema version of this attested-mask envelope.
pub const MASK_TEXTURE_SCHEMA_VERSION: u32 = 1;
/// The only operation admitted by schema version 1.
pub const MASK_BC6H_RGBA16_FLOAT_OPERATION: &str = "mask_bc6h_rgba16_float";
/// Stored bytes per texel: four little-endian 16-bit half channels.
pub const RGBA16_FLOAT_BYTES_PER_TEXEL: u64 = 8;
/// Largest admitted source or derived extent.
pub const MAX_MASK_TEXTURE_DIMENSION: u32 = 16_384;
/// Largest admitted mip count.
pub const MAX_MASK_TEXTURE_MIPS: usize = 32;
/// Largest admitted concatenated `RGBA16Float` storage.
pub const MAX_MASK_TEXTURE_STORAGE_BYTES: u64 = 3 * 1024 * 1024 * 1024;

/// Versioned attested-mask family. Unknown operations are refused by the wire
/// format; this version admits only `mask_bc6h_rgba16_float`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum DerivedMaskTexture {
    MaskBc6hRgba16Float(MaskRgba16FloatTexture),
}

impl DerivedMaskTexture {
    /// Validate every referenced byte, source identity and mip level.
    pub fn validate_integrity(
        &self,
        views: &[&[u8]],
    ) -> Result<MaskTextureAdmission, DerivedMaskTextureError> {
        match self {
            Self::MaskBc6hRgba16Float(texture) => texture.validate_integrity(views),
        }
    }
}

/// One decoded mask: pinned source identities plus the exact `RGBA16Float`
/// storage. It is never a native capture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskRgba16FloatTexture {
    pub schema_version: u32,
    pub source: MaskSource,
    pub derived: MaskRgba16FloatStorage,
    /// Canonical fingerprint over the ordered source pins, the admitted
    /// operation, dimensions, texel unit and exact derived storage bytes.
    /// Per-mip rows are validated separately and are not a second identity
    /// input.
    pub identity: ContentHash,
}

impl MaskRgba16FloatTexture {
    /// Recompute and check the exact chain, hashes and identity.
    ///
    /// The source rows are pinned provenance inputs, never native captures.
    pub fn validate_integrity(
        &self,
        views: &[&[u8]],
    ) -> Result<MaskTextureAdmission, DerivedMaskTextureError> {
        if self.schema_version != MASK_TEXTURE_SCHEMA_VERSION {
            return Err(DerivedMaskTextureError::Schema);
        }
        read_blob(&self.source.exr, views)?;
        read_blob(&self.source.source_meta, views)?;
        read_blob(&self.source.decode_receipt, views)?;
        let storage = read_blob(&self.derived.storage, views)?;
        let plan = validate_chain(
            self.derived.width,
            self.derived.height,
            &self.derived.mips,
            storage,
        )?;
        validate_finite_halves(storage)?;
        let identity = mask_identity(self);
        if identity != self.identity {
            return Err(DerivedMaskTextureError::Identity);
        }
        Ok(MaskTextureAdmission {
            levels: plan.levels,
            total_texels: plan.total_texels,
            total_bytes: plan.total_bytes,
            identity,
        })
    }

    /// Compare an admitted record with a caller-supplied trust anchor.
    ///
    /// The referenced bytes are re-validated through [`Self::validate_integrity`]
    /// on every call, so the hashes declared by the record are always checked
    /// against `views`. A [`MaskTextureAdmission`] is deliberately not accepted
    /// here: its fields are public, any caller can forge one, and it therefore
    /// proves nothing. The anchor is expected to come from an independent,
    /// authenticated receipt rather than from the GLB being checked; every
    /// anchored field must agree or the comparison fails. A match grants no
    /// licence, sampler, GPU, renderer or asset verdict.
    pub fn verify_trusted_identity(
        &self,
        views: &[&[u8]],
        anchor: &MaskTrustedIdentityAnchor,
    ) -> Result<(), DerivedMaskTextureError> {
        let admission = self.validate_integrity(views)?;
        let mip_count =
            u32::try_from(self.derived.mips.len()).map_err(|_| DerivedMaskTextureError::Limit)?;
        if admission.identity != self.identity
            || admission.levels != mip_count
            || mask_identity(self) != self.identity
        {
            return Err(DerivedMaskTextureError::Identity);
        }
        if anchor.identity != self.identity
            || anchor.exr_sha256 != self.source.exr.sha256
            || anchor.source_meta_sha256 != self.source.source_meta.sha256
            || anchor.decode_receipt_sha256 != self.source.decode_receipt.sha256
            || anchor.storage_sha256 != self.derived.storage.sha256
            || anchor.width != self.derived.width
            || anchor.height != self.derived.height
            || anchor.mip_count != mip_count
        {
            return Err(DerivedMaskTextureError::TrustedIdentity);
        }
        Ok(())
    }
}

/// The pinned provenance inputs. Only their exact bytes are checked; this
/// contract parses none of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskSource {
    /// Original `.exr` bytes; hashed, never decoded here.
    pub exr: SourceGraphBlob,
    /// Original importer metadata bytes; hashed, never interpreted here.
    pub source_meta: SourceGraphBlob,
    /// Receipt recording the accepted BC6H decode; hashed, never parsed here.
    pub decode_receipt: SourceGraphBlob,
}

/// The decoded linear, non-sRGB `RGBA16Float` storage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskRgba16FloatStorage {
    pub storage: SourceGraphBlob,
    pub width: u32,
    pub height: u32,
    /// Full chain, level 0 first, contiguous and without trailing bytes.
    pub mips: Vec<MaskRgba16FloatMip>,
}

/// One contiguous `RGBA16Float` mip level; its position is the level index.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskRgba16FloatMip {
    pub width: u32,
    pub height: u32,
    pub offset: u64,
    pub bytes: u64,
    pub sha256: ContentHash,
}

/// Typed refusal for an attested-mask contract.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum DerivedMaskTextureError {
    #[error("attested mask schema version is not admitted")]
    Schema,
    #[error("a referenced mask blob view is absent")]
    MissingBlob,
    #[error("a mask blob or mip SHA-256 differs from its declared bytes")]
    Hash,
    #[error("mask dimensions are not an admitted power-of-two extent")]
    Dimensions,
    #[error("the mask mip chain is not the exact contiguous chain")]
    MipChain,
    #[error("a mask mip is not eight bytes per texel")]
    TexelSize,
    #[error("a stored half value is NaN or infinite")]
    NonFiniteHalf,
    #[error("the declared mask identity differs from its recomputation")]
    Identity,
    #[error("the trusted identity anchor diverges from the admitted mask")]
    TrustedIdentity,
    #[error("the mask storage exceeds the admitted bound")]
    Limit,
}

/// Successful integrity admission. It is not a GPU, sampler or asset verdict,
/// and never proof of integrity: its fields are public, so any caller can forge
/// one. [`MaskRgba16FloatTexture::verify_trusted_identity`] re-validates the
/// referenced bytes instead of accepting this token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MaskTextureAdmission {
    pub levels: u32,
    pub total_texels: u64,
    pub total_bytes: u64,
    pub identity: ContentHash,
}

/// Caller-supplied identity of one attested mask, authenticated outside the
/// GLB. No field has a default; every field must agree with the admitted
/// record.
///
/// The provider is responsible for authenticating this anchor by its own
/// means. A match does not prove licence provenance or any GPU result.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskTrustedIdentityAnchor {
    pub identity: ContentHash,
    pub exr_sha256: ContentHash,
    pub source_meta_sha256: ContentHash,
    pub decode_receipt_sha256: ContentHash,
    pub storage_sha256: ContentHash,
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ChainPlan {
    levels: u32,
    total_texels: u64,
    total_bytes: u64,
}

fn read_blob<'a>(
    blob: &SourceGraphBlob,
    views: &'a [&[u8]],
) -> Result<&'a [u8], DerivedMaskTextureError> {
    let bytes = views
        .get(blob.buffer_view)
        .copied()
        .ok_or(DerivedMaskTextureError::MissingBlob)?;
    if bytes_sha256(bytes) != blob.sha256 {
        return Err(DerivedMaskTextureError::Hash);
    }
    Ok(bytes)
}

fn validate_chain(
    width: u32,
    height: u32,
    mips: &[MaskRgba16FloatMip],
    storage: &[u8],
) -> Result<ChainPlan, DerivedMaskTextureError> {
    if !width.is_power_of_two()
        || !height.is_power_of_two()
        || !(2..=MAX_MASK_TEXTURE_DIMENSION).contains(&width)
        || !(2..=MAX_MASK_TEXTURE_DIMENSION).contains(&height)
    {
        return Err(DerivedMaskTextureError::Dimensions);
    }
    let expected_levels = usize::try_from(width.max(height).trailing_zeros() + 1)
        .map_err(|_| DerivedMaskTextureError::Limit)?;
    if mips.len() != expected_levels || mips.len() > MAX_MASK_TEXTURE_MIPS {
        return Err(DerivedMaskTextureError::MipChain);
    }
    if u64::try_from(storage.len()).map_err(|_| DerivedMaskTextureError::Limit)?
        > MAX_MASK_TEXTURE_STORAGE_BYTES
    {
        return Err(DerivedMaskTextureError::Limit);
    }
    let mut offset = 0u64;
    let mut total_texels = 0u64;
    for (index, mip) in mips.iter().enumerate() {
        let shift = u32::try_from(index).map_err(|_| DerivedMaskTextureError::Limit)?;
        let expected_width = (width >> shift).max(1);
        let expected_height = (height >> shift).max(1);
        let texels = u64::from(expected_width)
            .checked_mul(u64::from(expected_height))
            .ok_or(DerivedMaskTextureError::Limit)?;
        let bytes = texels
            .checked_mul(RGBA16_FLOAT_BYTES_PER_TEXEL)
            .ok_or(DerivedMaskTextureError::Limit)?;
        if mip.width != expected_width || mip.height != expected_height || mip.offset != offset {
            return Err(DerivedMaskTextureError::MipChain);
        }
        if mip.bytes != bytes {
            return Err(DerivedMaskTextureError::TexelSize);
        }
        let end = offset
            .checked_add(bytes)
            .ok_or(DerivedMaskTextureError::Limit)?;
        let start_index = usize::try_from(offset).map_err(|_| DerivedMaskTextureError::Limit)?;
        let end_index = usize::try_from(end).map_err(|_| DerivedMaskTextureError::Limit)?;
        let slice = storage
            .get(start_index..end_index)
            .ok_or(DerivedMaskTextureError::MipChain)?;
        if bytes_sha256(slice) != mip.sha256 {
            return Err(DerivedMaskTextureError::Hash);
        }
        total_texels = total_texels
            .checked_add(texels)
            .ok_or(DerivedMaskTextureError::Limit)?;
        offset = end;
    }
    if offset != u64::try_from(storage.len()).map_err(|_| DerivedMaskTextureError::Limit)? {
        return Err(DerivedMaskTextureError::MipChain);
    }
    Ok(ChainPlan {
        levels: u32::try_from(mips.len()).map_err(|_| DerivedMaskTextureError::Limit)?,
        total_texels,
        total_bytes: offset,
    })
}

fn validate_finite_halves(storage: &[u8]) -> Result<(), DerivedMaskTextureError> {
    let (halves, remainder) = storage.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(DerivedMaskTextureError::TexelSize);
    }
    for half in halves {
        if !half_bits_are_finite(u16::from_le_bytes(*half)) {
            return Err(DerivedMaskTextureError::NonFiniteHalf);
        }
    }
    Ok(())
}

/// Binary16 exponent `0x1F` encodes both infinities and every `NaN`; both are
/// refused, while all finite magnitudes and both signed zeroes are admitted.
#[must_use]
const fn half_bits_are_finite(bits: u16) -> bool {
    (bits >> 10) & 0x1F != 0x1F
}

#[must_use]
fn mask_identity(texture: &MaskRgba16FloatTexture) -> ContentHash {
    let mut buffer = Vec::with_capacity(256);
    buffer.extend_from_slice(b"openrpg.attested-mask-texture.identity.v1\0");
    buffer.extend_from_slice(MASK_BC6H_RGBA16_FLOAT_OPERATION.as_bytes());
    buffer.push(0);
    buffer.extend_from_slice(&texture.schema_version.to_be_bytes());
    buffer.extend_from_slice(texture.source.exr.sha256.as_bytes());
    buffer.extend_from_slice(texture.source.source_meta.sha256.as_bytes());
    buffer.extend_from_slice(texture.source.decode_receipt.sha256.as_bytes());
    buffer.extend_from_slice(&texture.derived.width.to_be_bytes());
    buffer.extend_from_slice(&texture.derived.height.to_be_bytes());
    buffer.extend_from_slice(
        &u32::try_from(texture.derived.mips.len())
            .unwrap_or(u32::MAX)
            .to_be_bytes(),
    );
    buffer.extend_from_slice(&RGBA16_FLOAT_BYTES_PER_TEXEL.to_be_bytes());
    buffer.extend_from_slice(texture.derived.storage.sha256.as_bytes());
    bytes_sha256(&buffer)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const WIDTH: u32 = 4;
    const HEIGHT: u32 = 4;

    /// Finite binary16 patterns, including values above 1.0, both signed
    /// zeroes, a subnormal and the largest finite magnitude.
    const FINITE_HALVES: [u16; 10] = [
        0x0000, 0x8000, 0x0001, 0x0400, 0x3800, 0x3C00, 0x3C01, 0x4000, 0x7BFF, 0xBC00,
    ];

    pub(crate) struct Fixture {
        pub(crate) views: Vec<Vec<u8>>,
        pub(crate) record: DerivedMaskTexture,
    }

    impl Fixture {
        pub(crate) fn new() -> Self {
            Self::with_extent(WIDTH, HEIGHT)
        }

        /// Build a full chain. The provenance views are opaque bytes: this
        /// contract hashes them without parsing, so no metadata field, GUID or
        /// sampler value is invented here.
        fn with_extent(width: u32, height: u32) -> Self {
            let mip_count = width.max(height).trailing_zeros() + 1;
            let storage = mask_storage(width, height, mip_count);
            let views = vec![
                b"source-exr-bytes".to_vec(),
                b"source-meta-bytes".to_vec(),
                b"prior-decode-receipt-bytes".to_vec(),
                storage,
            ];
            let mips = mask_mips(width, height, mip_count, &views[3]);
            let record = DerivedMaskTexture::MaskBc6hRgba16Float(MaskRgba16FloatTexture {
                schema_version: MASK_TEXTURE_SCHEMA_VERSION,
                source: MaskSource {
                    exr: blob(0, &views[0]),
                    source_meta: blob(1, &views[1]),
                    decode_receipt: blob(2, &views[2]),
                },
                derived: MaskRgba16FloatStorage {
                    storage: blob(3, &views[3]),
                    width,
                    height,
                    mips,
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

        /// Replace the pinned source EXR bytes. The mask contract treats the
        /// EXR as opaque, so this only lets transport tests build a
        /// structurally readable source without inventing a decode.
        pub(crate) fn with_exr_source(exr: &[u8]) -> Self {
            Self::with_sources(exr, b"source-meta-bytes")
        }

        /// Replace the pinned source EXR and importer metadata. Both stay
        /// opaque to this contract; transport tests can supply readable bytes.
        pub(crate) fn with_sources(exr: &[u8], meta: &[u8]) -> Self {
            let mut fixture = Self::new();
            fixture.views[0] = exr.to_vec();
            fixture.views[1] = meta.to_vec();
            let exr_blob = blob(0, &fixture.views[0]);
            let meta_blob = blob(1, &fixture.views[1]);
            let record = fixture.record_mut();
            record.source.exr = exr_blob;
            record.source.source_meta = meta_blob;
            fixture.reseal();
            fixture
        }

        fn validate(&self) -> Result<MaskTextureAdmission, DerivedMaskTextureError> {
            self.record.validate_integrity(&self.views())
        }

        fn verify(
            &self,
            anchor: &MaskTrustedIdentityAnchor,
        ) -> Result<(), DerivedMaskTextureError> {
            self.record().verify_trusted_identity(&self.views(), anchor)
        }

        fn record(&self) -> &MaskRgba16FloatTexture {
            let DerivedMaskTexture::MaskBc6hRgba16Float(record) = &self.record;
            record
        }

        fn record_mut(&mut self) -> &mut MaskRgba16FloatTexture {
            let DerivedMaskTexture::MaskBc6hRgba16Float(record) = &mut self.record;
            record
        }

        /// Recompute the storage hash, every mip row and the identity from the
        /// current views and declared geometry.
        fn reseal(&mut self) {
            let Self { views, record } = self;
            let storage = views[3].as_slice();
            let DerivedMaskTexture::MaskBc6hRgba16Float(record) = record;
            record.derived.storage.sha256 = bytes_sha256(storage);
            let width = record.derived.width;
            let height = record.derived.height;
            let mut offset = 0usize;
            for (index, mip) in record.derived.mips.iter_mut().enumerate() {
                let level_width = (width >> index).max(1);
                let level_height = (height >> index).max(1);
                let bytes = usize::try_from(
                    u64::from(level_width) * u64::from(level_height) * RGBA16_FLOAT_BYTES_PER_TEXEL,
                )
                .unwrap();
                mip.width = level_width;
                mip.height = level_height;
                mip.offset = u64::try_from(offset).unwrap();
                mip.bytes = u64::try_from(bytes).unwrap();
                mip.sha256 = bytes_sha256(&storage[offset..offset + bytes]);
                offset += bytes;
            }
            record.identity = mask_identity(record);
        }
    }

    #[test]
    fn admitted_operation_is_the_mask_decode_family() {
        let fixture = Fixture::new();
        let value = serde_json::to_value(&fixture.record).unwrap();
        assert_eq!(value["operation"], MASK_BC6H_RGBA16_FLOAT_OPERATION);
        let reopened: DerivedMaskTexture = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(reopened, fixture.record);
        for operation in [
            "mask_bc6h_decode",
            "normal_pair_rgba8",
            "mask_rgba16_float",
            "mask_bc6h_rgba16_float_v2",
        ] {
            let mut changed = value.clone();
            changed["operation"] = operation.into();
            assert!(
                serde_json::from_value::<DerivedMaskTexture>(changed).is_err(),
                "{operation}"
            );
        }
    }

    #[test]
    fn exact_mask_admits_and_reports_totals() {
        let fixture = Fixture::new();
        let admission = fixture.validate().unwrap();
        assert_eq!(admission.levels, 3);
        assert_eq!(admission.total_texels, 21);
        assert_eq!(admission.total_bytes, 168);
        assert_eq!(admission.identity, fixture.record().identity);
    }

    #[test]
    fn non_square_power_of_two_chain_is_admitted() {
        let fixture = Fixture::with_extent(8, 2);
        let admission = fixture.validate().unwrap();
        assert_eq!(admission.levels, 4);
        assert_eq!(admission.total_texels, 23);
        assert_eq!(admission.total_bytes, 184);
    }

    #[test]
    fn texel_unit_is_eight_bytes() {
        assert_eq!(RGBA16_FLOAT_BYTES_PER_TEXEL, 8);
        let fixture = Fixture::new();
        let admission = fixture.validate().unwrap();
        assert_eq!(
            admission.total_bytes,
            admission.total_texels * RGBA16_FLOAT_BYTES_PER_TEXEL
        );
    }

    #[test]
    fn half_classification_matches_ieee_binary16() {
        for bits in FINITE_HALVES {
            assert!(half_bits_are_finite(bits), "{bits:04x}");
        }
        assert!(half_bits_are_finite(0xFBFF), "most negative finite");
        assert!(half_bits_are_finite(0x3C01), "just above 1.0");
        for bits in [0x7C00_u16, 0xFC00, 0x7E00, 0xFE00, 0x7DFF, 0x7FFF] {
            assert!(!half_bits_are_finite(bits), "{bits:04x}");
        }
    }

    #[test]
    fn values_above_one_and_signed_zero_are_preserved() {
        let mut fixture = Fixture::new();
        for (channel, bits) in [0x4000_u16, 0x7BFF, 0x8000, 0xBC00].into_iter().enumerate() {
            let start = channel * 2;
            fixture.views[3][start..start + 2].copy_from_slice(&bits.to_le_bytes());
        }
        fixture.reseal();
        let admission = fixture.validate().unwrap();
        assert_eq!(admission.total_bytes, 168);
        // 2.0 and 65504.0 stay exact: clamping to 1.0 would write 0x3C00.
        assert_eq!(
            &fixture.views[3][..8],
            &[0x00, 0x40, 0xFF, 0x7B, 0x00, 0x80, 0x00, 0xBC]
        );
    }

    #[test]
    fn non_finite_half_values_are_refused_even_after_reseal() {
        for bits in [0x7C00_u16, 0xFC00, 0x7E00, 0xFE00, 0x7DFF] {
            let mut fixture = Fixture::new();
            fixture.views[3][..2].copy_from_slice(&bits.to_le_bytes());
            fixture.reseal();
            assert_eq!(
                fixture.validate(),
                Err(DerivedMaskTextureError::NonFiniteHalf),
                "{bits:04x}"
            );
        }
    }

    #[test]
    fn altered_chain_layout_is_refused() {
        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips[1].offset += 1;
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::MipChain));

        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips[0].bytes = 16 * 4;
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::TexelSize));

        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips.pop();
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::MipChain));

        let mut fixture = Fixture::new();
        let duplicate = fixture.record().derived.mips[2].clone();
        fixture.record_mut().derived.mips.push(duplicate);
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::MipChain));

        let mut fixture = Fixture::new();
        fixture.views[3].push(0);
        fixture.reseal();
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::MipChain));
    }

    #[test]
    fn changed_hash_or_missing_view_is_refused() {
        let mut fixture = Fixture::new();
        fixture.views[0][0] ^= 1;
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::Hash));

        let mut fixture = Fixture::new();
        fixture.record_mut().source.decode_receipt.buffer_view = 99;
        assert_eq!(
            fixture.validate(),
            Err(DerivedMaskTextureError::MissingBlob)
        );

        let mut fixture = Fixture::new();
        fixture.record_mut().derived.mips[2].sha256 = ContentHash::from_bytes([0; 32]);
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::Hash));

        let mut fixture = Fixture::new();
        fixture.record_mut().derived.storage.sha256 = ContentHash::from_bytes([0; 32]);
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::Hash));
    }

    #[test]
    fn identity_pins_the_ordered_source_rows() {
        let mut fixture = Fixture::new();
        let exr = fixture.record().source.exr.clone();
        let receipt = fixture.record().source.decode_receipt.clone();
        let record = fixture.record_mut();
        record.source.exr = receipt;
        record.source.decode_receipt = exr;
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::Identity));
    }

    #[test]
    fn trusted_anchor_matches_an_admitted_mask() {
        let fixture = Fixture::new();
        fixture.validate().unwrap();
        let anchor = trusted_anchor(fixture.record());
        assert_eq!(fixture.verify(&anchor), Ok(()));
    }

    #[test]
    fn diverging_trusted_anchor_field_is_refused() {
        let fixture = Fixture::new();
        fixture.validate().unwrap();
        let anchor = trusted_anchor(fixture.record());
        let divergent_hash = ContentHash::from_bytes([0x5A; 32]);
        let mut cases = Vec::new();

        let mut changed = anchor.clone();
        changed.identity = divergent_hash;
        cases.push(("identity", changed));

        let mut changed = anchor.clone();
        changed.exr_sha256 = divergent_hash;
        cases.push(("exr_sha256", changed));

        let mut changed = anchor.clone();
        changed.source_meta_sha256 = divergent_hash;
        cases.push(("source_meta_sha256", changed));

        let mut changed = anchor.clone();
        changed.decode_receipt_sha256 = divergent_hash;
        cases.push(("decode_receipt_sha256", changed));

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
                Err(DerivedMaskTextureError::TrustedIdentity),
                "{field}"
            );
        }
    }

    #[test]
    fn public_admission_fields_are_not_accepted_as_proof() {
        let mut fixture = Fixture::new();
        fixture.validate().unwrap();
        // `MaskTextureAdmission` has public fields: this token agrees with every
        // declared field, yet it proves nothing once the bytes are altered.
        let forged = MaskTextureAdmission {
            levels: 3,
            total_texels: 21,
            total_bytes: 168,
            identity: fixture.record().identity,
        };
        let anchor = trusted_anchor(fixture.record());
        fixture.views[3][0] ^= 0x01;
        assert_eq!(forged.identity, fixture.record().identity);
        assert_eq!(fixture.verify(&anchor), Err(DerivedMaskTextureError::Hash));
    }

    #[test]
    fn altered_blob_is_refused_even_when_the_anchor_matches_declared_fields() {
        let mut fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        fixture.views[3][0] ^= 0x01;
        assert_eq!(fixture.verify(&anchor), Err(DerivedMaskTextureError::Hash));

        let mut fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        fixture.views[0][0] ^= 0x01;
        assert_eq!(fixture.verify(&anchor), Err(DerivedMaskTextureError::Hash));

        let mut fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        fixture.views.pop();
        assert_eq!(
            fixture.verify(&anchor),
            Err(DerivedMaskTextureError::MissingBlob)
        );
    }

    #[test]
    fn matching_anchor_cannot_launder_a_recomputed_identity_mismatch() {
        let mut fixture = Fixture::new();
        fixture.record_mut().identity = ContentHash::from_bytes([0x44; 32]);
        let anchor = trusted_anchor(fixture.record());
        assert_eq!(
            fixture.verify(&anchor),
            Err(DerivedMaskTextureError::Identity)
        );
    }

    #[test]
    fn trusted_anchor_wire_requires_every_field() {
        let fixture = Fixture::new();
        let anchor = trusted_anchor(fixture.record());
        let value = serde_json::to_value(&anchor).unwrap();
        assert_eq!(
            serde_json::from_value::<MaskTrustedIdentityAnchor>(value.clone()).unwrap(),
            anchor
        );

        let mut extra = value.clone();
        extra["default_anchor"] = true.into();
        assert!(serde_json::from_value::<MaskTrustedIdentityAnchor>(extra).is_err());

        for field in [
            "identity",
            "exr_sha256",
            "source_meta_sha256",
            "decode_receipt_sha256",
            "storage_sha256",
            "width",
            "height",
            "mip_count",
        ] {
            let mut missing = value.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<MaskTrustedIdentityAnchor>(missing).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn schema_version_and_unknown_fields_are_refused() {
        let mut fixture = Fixture::new();
        fixture.record_mut().schema_version = 2;
        assert_eq!(fixture.validate(), Err(DerivedMaskTextureError::Schema));

        let fixture = Fixture::new();
        let mut value = serde_json::to_value(&fixture.record).unwrap();
        value["auto_repair"] = true.into();
        assert!(serde_json::from_value::<DerivedMaskTexture>(value).is_err());

        let mut value = serde_json::to_value(&fixture.record).unwrap();
        value["source"]["auto_repair"] = true.into();
        assert!(serde_json::from_value::<DerivedMaskTexture>(value).is_err());

        // A sampler is not part of this integrity contract.
        let mut value = serde_json::to_value(&fixture.record).unwrap();
        value["derived"]["sampler"] = serde_json::json!({"filter_mode": 1});
        assert!(serde_json::from_value::<DerivedMaskTexture>(value).is_err());
    }

    #[test]
    fn dimensions_must_be_bounded_powers_of_two() {
        for (width, height) in [(5, 5), (0, 4), (4, 1), (32_768, 4)] {
            let mut fixture = Fixture::new();
            let record = fixture.record_mut();
            record.derived.width = width;
            record.derived.height = height;
            assert_eq!(
                fixture.validate(),
                Err(DerivedMaskTextureError::Dimensions),
                "{width}x{height}"
            );
        }
    }

    fn trusted_anchor(record: &MaskRgba16FloatTexture) -> MaskTrustedIdentityAnchor {
        MaskTrustedIdentityAnchor {
            identity: record.identity,
            exr_sha256: record.source.exr.sha256,
            source_meta_sha256: record.source.source_meta.sha256,
            decode_receipt_sha256: record.source.decode_receipt.sha256,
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

    fn mask_storage(width: u32, height: u32, mip_count: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for level in 0..mip_count {
            let level_width = (width >> level).max(1);
            let level_height = (height >> level).max(1);
            for texel in 0..level_width * level_height {
                for channel in 0..4 {
                    let index = usize::try_from(level * 101 + texel * 7 + channel * 3).unwrap();
                    bytes.extend_from_slice(
                        &FINITE_HALVES[index % FINITE_HALVES.len()].to_le_bytes(),
                    );
                }
            }
        }
        bytes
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
}
