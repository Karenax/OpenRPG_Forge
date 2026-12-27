//! Renderer-neutral wire contract for autonomous GLB source-graph materials.
//! Integrity admission does not qualify shader execution, source texture import,
//! mesh attributes, camera mappings, or rendered equivalence.
use forge_core::{ContentHash, bytes_sha256};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[path = "source_graph_bundle/scene_textures.rs"]
mod scene_textures;
pub use scene_textures::{
    SourceGraphSceneTexture, SourceGraphSceneTextureDimensions, SourceGraphSceneTextureFormat,
};
#[path = "source_graph_bundle/imported_storage.rs"]
mod imported_storage;
pub use imported_storage::{
    ImportedStorageFormat as SourceGraphImportedStorageFormat,
    ImportedStorageMip as SourceGraphImportedStorageMip,
    ImportedTextureStorage as SourceGraphImportedTextureStorage, NativeCaptureIdentity,
    NativeCaptureProtocol, ResolvedStorageSampler as SourceGraphResolvedStorageSampler,
    StorageError as SourceGraphImportedStorageError,
};
/// Attested `RGBA16Float` masks decoded from BC6H are a separate versioned
/// family with their own wire tag, identity domain and eight-byte texel unit.
/// Native capture storage and its guard remain unchanged.
#[path = "source_graph_bundle/derived_mask_texture.rs"]
pub mod derived_mask_texture;
/// Derived textures are a separate versioned family; native capture storage
/// and its guard remain unchanged.
#[path = "source_graph_bundle/derived_texture.rs"]
pub mod derived_texture;
/// Optional schema-8 declaration that links each derived record to one authored
/// slot. It is transport metadata only and grants no loading permission.
#[path = "source_graph_bundle/derived_texture_bindings.rs"]
pub mod derived_texture_bindings;
pub use derived_texture_bindings::{
    DERIVED_TEXTURE_BINDING_SCHEMA_VERSION, DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR,
    DerivedTextureBinding, DerivedTextureBindingError, DerivedTextureBindings,
    DerivedTextureFamily,
};
/// Read-only admission of Vault-pinned derived-texture attestations. The module
/// performs no I/O and never accepts a GLB or material as an anchor source.
#[path = "source_graph_bundle/derived_texture_attestations.rs"]
pub mod derived_texture_attestations;
pub use derived_texture_attestations::{
    VaultAttestationAbsence, VaultAttestationAbsenceReason, VaultAttestationAdmission,
    VaultAttestationContract, VaultAttestationError, VaultAttestationQualification,
    VaultAttestationRequest, VaultAttestationState, VaultAttestedAnchor, VaultAttestedAnchors,
    VaultContractModule, VaultTrustedAnchor, read_vault_derived_attestations,
};

pub const SOURCE_GRAPH_EXTENSION: &str = "OPENRPG_source_graph";

/// Declaration-ordered authored slots. Keep the original seven bindings stable
/// and leave scene/scalar bindings 120..=124 untouched.
pub const SOURCE_GRAPH_TEXTURE_BINDINGS: [(u32, u32); 10] = [
    (101, 102),
    (103, 104),
    (105, 106),
    (107, 108),
    (109, 110),
    (111, 112),
    (113, 114),
    (115, 116),
    (117, 118),
    (125, 126),
];
pub const SOURCE_GRAPH_MAX_TEXTURES: usize = SOURCE_GRAPH_TEXTURE_BINDINGS.len();

/// Schema 8 adds attested derived textures. Their records are validated by
/// this contract and are never represented as native capture storage.
pub const SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION: u32 = 8;
/// A derived record can only ever feed one authored slot, so a material cannot
/// carry more records than its authored texture capacity.
pub const SOURCE_GRAPH_MAX_DERIVED_TEXTURES: usize = SOURCE_GRAPH_MAX_TEXTURES;

/// Wire-version admission is independent of actual device resource limits.
/// Schema 6 expands authored slots without changing the source uniform ABI.
/// Schema 8 keeps that capacity and adds the derived-texture transport.
#[must_use]
pub const fn source_graph_texture_capacity(schema_version: u32) -> Option<usize> {
    match schema_version {
        2..=5 => Some(7),
        6..=8 => Some(SOURCE_GRAPH_MAX_TEXTURES),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceGraphBlob {
    pub buffer_view: usize,
    pub sha256: ContentHash,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceGraphTexture {
    pub png: SourceGraphBlob,
    /// Complete original Unity `TextureImporter` metadata, embedded verbatim.
    /// Sampler fields below alone cannot describe resize, compression or normals.
    pub source_meta: SourceGraphBlob,
    pub source_meta_sha256: ContentHash,
    pub is_srgb: bool,
    pub source_mipmaps: bool,
    /// Preserve serialized Unity defaults (-1); resolve them before native use.
    pub filter_mode: i32,
    pub wrap: [i32; 3],
    pub anisotropy: i32,
    pub mip_bias: f64,
    /// Version 3 material transport retains measured storage; no PNG-only fallback.
    /// Absence remains valid for historical version 2 integrity inspection and,
    /// in schema 8 only, for an authored slot bound to a derived record whose
    /// attested source it repeats. An absent row never becomes native storage
    /// and never authorizes loading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_storage: Option<SourceGraphImportedTextureStorage>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent captured render-pass switches are preserved by the versioned pipeline contract"
)]
pub struct SourceGraphPipelineState {
    /// Renderer channel bits RED=1, GREEN=2, BLUE=4, ALPHA=8.
    /// Mandatory in schema 4; absent in schemas 2/3, whose renderer wrote ALL.
    /// Producers translate named source channels; Unity numeric masks differ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_write_mask: Option<u32>,
    pub color_blend: [u8; 2],
    pub alpha_blend: [u8; 2],
    pub forward_cull: u8,
    pub prepass_cull: u8,
    pub depth_compare: u8,
    pub write_depth: bool,
    pub transparent: bool,
    pub alpha_test: bool,
    pub alpha_to_coverage: bool,
    pub render_queue: i32,
    pub disabled_passes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    clippy::struct_field_names,
    reason = "Versioned wire names mirror textures/scene_textures and the two ADR-0070 derived families"
)]
pub struct SourceGraphMaterialContract {
    pub schema_version: u32,
    pub source_program_sha256: ContentHash,
    pub source_material_sha256: ContentHash,
    pub forward: SourceGraphBlob,
    pub prepass: SourceGraphBlob,
    pub libraries: Vec<SourceGraphBlob>,
    pub textures: Vec<SourceGraphTexture>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scene_textures: Vec<SourceGraphSceneTexture>,
    pub state: SourceGraphPipelineState,
    pub requires_original_vertex_color: bool,
    /// Unknown source packing stays None until independently qualified.
    pub normal_decode_modes: [Option<SourceGraphNormalDecodeMode>; 8],
    /// Schema 5 carries compiler-ordered scalar values for uniform binding 120.
    /// Earlier schemas cannot silently supply zero for a program requiring it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scalar_parameters: Option<SourceGraphScalarParameterContract>,
    /// Schema 8 transport for attested derived normal pairs. Records are
    /// validated independently and are not assigned to authored slots here.
    /// They never replace a texture's native `imported_storage`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived_textures: Vec<derived_texture::DerivedTexture>,
    /// Schema 8 transport for attested decoded masks. Same limits and
    /// non-claims as `derived_textures`; native BC6H remains unrepresentable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derived_mask_textures: Vec<derived_mask_texture::DerivedMaskTexture>,
    /// Optional versioned record-to-slot declaration. Absence keeps the
    /// existing unbound schema-8 transport; presence requires every derived
    /// record to be bound exactly once and lets a bound slot omit native
    /// storage when it repeats that record's attested source. No loader
    /// consumes it yet and it never authorizes loading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived_texture_bindings: Option<DerivedTextureBindings>,
}

#[path = "source_graph_bundle/scalar_parameters.rs"]
mod scalar_parameters;
pub use scalar_parameters::SourceGraphScalarParameterContract;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceGraphNormalDecodeMode {
    Rgb,
    ReconstructZ,
    /// Explicitly qualified RG-or-AG packing; the original alpha participates in X.
    RgOrAg,
}

impl SourceGraphNormalDecodeMode {
    /// Source shader ABI. This conversion does not qualify a texture's packing.
    #[must_use]
    pub const fn shader_value(self) -> f32 {
        match self {
            Self::Rgb => 0.0,
            Self::ReconstructZ => 1.0,
            Self::RgOrAg => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceGraphContractError {
    Schema,
    MissingBufferView,
    ChangedBlob,
    InvalidShader,
    TextureLayout,
    PrivateNamespace,
    InvalidPng,
    /// The declared schema-8 mask source is not a bounded `OpenEXR` header.
    InvalidMaskExrSource,
    InvalidMetadata,
    ImportSettings,
    PipelineState,
    UnqualifiedNormalDecode,
    ScalarParameters,
    SceneTexture,
    ImportedStorage(SourceGraphImportedStorageError),
    DerivedTexture(derived_texture::DerivedTextureError),
    DerivedMaskTexture(derived_mask_texture::DerivedMaskTextureError),
    DerivedTextureBinding(DerivedTextureBindingError),
    DerivedTextureLimit,
}

/// The source image admitted for one authored slot. PNG is the only format
/// admitted outside the single schema-8, declaration-version-2 mask case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceGraphSlotImage {
    /// The slot's `png` blob must be a structurally valid PNG.
    Png,
    /// The slot's `png` blob repeats one bound mask record's pinned `OpenEXR`
    /// source and must carry a bounded `OpenEXR` header.
    MaskExr,
}

pub(crate) fn validate_texture_integrity(
    texture: &SourceGraphTexture,
    views: &[&[u8]],
) -> Result<(), SourceGraphContractError> {
    validate_texture_integrity_with_source(texture, views, SourceGraphSlotImage::Png)
}

pub(crate) fn validate_texture_integrity_with_source(
    texture: &SourceGraphTexture,
    views: &[&[u8]],
    image: SourceGraphSlotImage,
) -> Result<(), SourceGraphContractError> {
    if texture.source_meta.sha256 != texture.source_meta_sha256 {
        return Err(SourceGraphContractError::InvalidMetadata);
    }
    let meta_bytes = blob(&texture.source_meta, views)?;
    let meta =
        std::str::from_utf8(meta_bytes).map_err(|_| SourceGraphContractError::InvalidMetadata)?;
    if meta_bytes.len() > 1024 * 1024
        || meta.contains('\0')
        || !meta.lines().any(|line| line == "TextureImporter:")
    {
        return Err(SourceGraphContractError::InvalidMetadata);
    }
    let source = blob(&texture.png, views)?;
    match image {
        SourceGraphSlotImage::Png => validate_png_source(source)?,
        SourceGraphSlotImage::MaskExr => validate_mask_exr_source(source)?,
    }
    if !(-1..=2).contains(&texture.filter_mode)
        || texture.wrap.iter().any(|x| !(-1..=3).contains(x))
        || texture.anisotropy < -1
        || !texture.mip_bias.is_finite()
    {
        return Err(SourceGraphContractError::ImportSettings);
    }
    if let Some(storage) = &texture.imported_storage {
        if let Some(expected_guid) = storage.source_guid() {
            // A native row may not be attached to a different purchased texture,
            // even when an attacker recomputes the outer metadata hashes.
            let mut guids = meta.lines().filter_map(|line| line.strip_prefix("guid: "));
            if guids.next() != Some(expected_guid) || guids.next().is_some() {
                return Err(SourceGraphContractError::InvalidMetadata);
            }
        }
        storage
            .validate(views)
            .map_err(SourceGraphContractError::ImportedStorage)?;
        storage
            .validate_bound_source(views, texture.png.sha256, texture.source_meta_sha256)
            .map_err(SourceGraphContractError::ImportedStorage)?;
        let srgb = matches!(
            storage.format,
            SourceGraphImportedStorageFormat::Bc1RgbaUnormSrgb
                | SourceGraphImportedStorageFormat::Bc3RgbaUnormSrgb
                | SourceGraphImportedStorageFormat::Rgba8UnormSrgb
        );
        let sampler = &storage.sampler;
        if texture.is_srgb != srgb
            || texture.source_mipmaps != sampler.source_mipmaps_enabled
            || (texture.filter_mode >= 0 && texture.filter_mode != i32::from(sampler.filter_mode))
            || texture
                .wrap
                .iter()
                .zip(sampler.wrap)
                .any(|(original, resolved)| *original >= 0 && *original != i32::from(resolved))
            || (texture.anisotropy > 0 && texture.anisotropy != i32::from(sampler.anisotropy))
            || (texture.anisotropy == 0 && sampler.anisotropy != 1)
            || !shader_mip_bias_matches(texture.mip_bias, sampler.mip_bias)
        {
            return Err(SourceGraphContractError::ImportSettings);
        }
    }
    Ok(())
}

fn validate_png_source(png: &[u8]) -> Result<(), SourceGraphContractError> {
    if png.len() < 33
        || &png[..8] != b"\x89PNG\r\n\x1a\n"
        || &png[12..16] != b"IHDR"
        || png[16..20] == [0; 4]
        || png[20..24] == [0; 4]
    {
        return Err(SourceGraphContractError::InvalidPng);
    }
    Ok(())
}

/// `OpenEXR` magic, little-endian on disk.
const OPENEXR_MAGIC: [u8; 4] = [0x76, 0x2F, 0x31, 0x01];
/// Only the current `OpenEXR` file version is admitted.
const OPENEXR_VERSION: u32 = 2;
/// Long attribute names and tiled layout stay single-part image files. Deep
/// data and multipart files are different content models and are refused.
const OPENEXR_ADMITTED_FLAGS: u32 = 0x400 | 0x200;
/// Maximum admitted first attribute-name length, per the `OpenEXR` header rule.
const OPENEXR_MAX_ATTRIBUTE_NAME: usize = 255;

/// Structural admission of an authored mask source. Only the file signature,
/// the version field and the first NUL-terminated header attribute name are
/// checked; nothing is decoded and no channel, extent or pixel is interpreted.
/// A success therefore proves the exact declared bytes, not their content.
fn validate_mask_exr_source(bytes: &[u8]) -> Result<(), SourceGraphContractError> {
    if bytes.get(..4) != Some(&OPENEXR_MAGIC[..]) {
        return Err(SourceGraphContractError::InvalidMaskExrSource);
    }
    let version = u32::from_le_bytes(
        bytes
            .get(4..8)
            .and_then(|field| field.try_into().ok())
            .ok_or(SourceGraphContractError::InvalidMaskExrSource)?,
    );
    if (version & 0xFF) != OPENEXR_VERSION || (version & !(0xFF | OPENEXR_ADMITTED_FLAGS)) != 0 {
        return Err(SourceGraphContractError::InvalidMaskExrSource);
    }
    let header = bytes
        .get(8..)
        .ok_or(SourceGraphContractError::InvalidMaskExrSource)?;
    let name_end = header
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(SourceGraphContractError::InvalidMaskExrSource)?;
    if name_end == 0
        || name_end > OPENEXR_MAX_ATTRIBUTE_NAME
        || !header[..name_end].iter().all(u8::is_ascii_graphic)
    {
        return Err(SourceGraphContractError::InvalidMaskExrSource);
    }
    Ok(())
}

/// The imported sampler uses f32 on the GPU. Compare that exact projection,
/// retaining the original numerical equality of positive and negative zero.
#[allow(
    clippy::cast_possible_truncation,
    reason = "The native shader sampler explicitly consumes f32 mip bias"
)]
fn shader_mip_bias_matches(original: f64, resolved: f64) -> bool {
    let original = original as f32;
    let resolved = resolved as f32;
    original.to_bits() == resolved.to_bits()
        || (original.abs().to_bits() == 0 && resolved.abs().to_bits() == 0)
}

#[cfg(test)]
mod sampler_projection_tests {
    use super::shader_mip_bias_matches;

    #[test]
    fn sampler_admission_preserves_native_precision_and_signed_zero() {
        assert!(shader_mip_bias_matches(0.0, -0.0));
        assert!(shader_mip_bias_matches(1.0, 1.0 + f64::EPSILON));
        assert!(!shader_mip_bias_matches(
            1.0,
            f64::from(f32::from_bits(1.0_f32.to_bits() + 1))
        ));
    }
}

fn blob<'a>(
    blob: &SourceGraphBlob,
    views: &'a [&[u8]],
) -> Result<&'a [u8], SourceGraphContractError> {
    let bytes = views
        .get(blob.buffer_view)
        .copied()
        .ok_or(SourceGraphContractError::MissingBufferView)?;
    if bytes_sha256(bytes) != blob.sha256 {
        return Err(SourceGraphContractError::ChangedBlob);
    }
    Ok(bytes)
}

/// Exact shared scene dependency, separate from the seven authored image slots.
/// Declaring it does not provide the image or qualify source lighting.
pub const SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION: &str = "@group(#{MATERIAL_BIND_GROUP}) @binding(122) var source_preintegrated_brdf_image:texture_2d<f32>;";
pub const SOURCE_GRAPH_NATIVE_SRGB_THRESHOLDS_DECLARATION: &str = "@group(#{MATERIAL_BIND_GROUP}) @binding(128) var source_native_srgb_thresholds: texture_2d<f32>;";
pub const SOURCE_GRAPH_DEFERRED_SRGB_DECLARATION: &str = "@group(#{MATERIAL_BIND_GROUP}) @binding(127) var source_deferred_srgb_lookup: texture_2d<f32>;";
pub const SOURCE_GRAPH_SKY_CUBE_DECLARATION: &str = "@group(#{MATERIAL_BIND_GROUP}) @binding(123) var source_sky_cube_image:texture_cube_array<f32>;";
pub const SOURCE_GRAPH_SKY_SAMPLER_DECLARATION: &str =
    "@group(#{MATERIAL_BIND_GROUP}) @binding(124) var source_sky_cube_sampler:sampler;";

/// Transient source state supplied by the host, never an implicit GLB default.
/// The compiler owns record layout; this shared binding only transports words.
pub const SOURCE_GRAPH_STATE_BUFFER_DECLARATION: &str =
    "@group(#{MATERIAL_BIND_GROUP}) @binding(130) var<storage,read> source_state:array<vec4<u32>>;";

/// Admit only the shared read-only state ABI and reject conflicting declarations.
/// Absence means no state dependency; it never supplies a zero-filled substitute.
pub fn stage_requires_state_buffer(source: &str) -> Result<bool, SourceGraphContractError> {
    let mut seen = false;
    for line in source.lines().map(str::trim) {
        if line.starts_with("//") {
            continue;
        }
        if line.contains("@binding(")
            && (line.contains("source_state")
                || line.contains("@binding(130)")
                || (line.contains("@group(#{MATERIAL_BIND_GROUP})")
                    && line.contains("var<storage")))
        {
            if seen || line != SOURCE_GRAPH_STATE_BUFFER_DECLARATION {
                return Err(SourceGraphContractError::TextureLayout);
            }
            seen = true;
        }
    }
    Ok(seen)
}

#[cfg(test)]
mod source_state_layout_tests {
    use super::*;

    #[test]
    fn source_state_is_explicit_and_does_not_change_texture_count() {
        assert!(!stage_requires_state_buffer("// @binding(130) source_state").unwrap());
        assert!(stage_requires_state_buffer(SOURCE_GRAPH_STATE_BUFFER_DECLARATION).unwrap());
        assert_eq!(
            stage_texture_count(SOURCE_GRAPH_STATE_BUFFER_DECLARATION).unwrap(),
            0
        );
    }

    #[test]
    fn state_buffer_aliases_writable_types_and_duplicate_bindings_are_rejected() {
        for changed in [
            SOURCE_GRAPH_STATE_BUFFER_DECLARATION.replace("storage,read", "storage,read_write"),
            SOURCE_GRAPH_STATE_BUFFER_DECLARATION.replace("130", "129"),
            SOURCE_GRAPH_STATE_BUFFER_DECLARATION.replace("vec4<u32>", "vec4<f32>"),
            SOURCE_GRAPH_STATE_BUFFER_DECLARATION.replace("#{MATERIAL_BIND_GROUP}", "0"),
            format!(
                "{SOURCE_GRAPH_STATE_BUFFER_DECLARATION}\n{SOURCE_GRAPH_STATE_BUFFER_DECLARATION}"
            ),
        ] {
            assert!(stage_requires_state_buffer(&changed).is_err());
            assert!(stage_texture_count(&changed).is_err());
        }
    }
}

/// Canonical authored slots and explicit scene resources, shared with runtime
/// registration. Scene resources never contribute to the authored slot count.
pub fn stage_texture_count(source: &str) -> Result<usize, SourceGraphContractError> {
    stage_requires_state_buffer(source)?;
    let mut count = 0;
    let mut samplers = 0;
    let mut native_srgb_seen = false;
    let mut deferred_srgb_seen = false;
    let mut scene_brdf_seen = false;
    let mut scene_cube_seen = false;
    let mut scene_cube_sampler_seen = false;
    for line in source.lines() {
        let line = line.trim();
        if line.contains("@binding(") && line.contains("texture_") {
            if line == SOURCE_GRAPH_NATIVE_SRGB_THRESHOLDS_DECLARATION {
                if native_srgb_seen {
                    return Err(SourceGraphContractError::TextureLayout);
                }
                native_srgb_seen = true;
                continue;
            }
            if line == SOURCE_GRAPH_DEFERRED_SRGB_DECLARATION {
                if deferred_srgb_seen {
                    return Err(SourceGraphContractError::TextureLayout);
                }
                deferred_srgb_seen = true;
                continue;
            }
            if line == SOURCE_GRAPH_SKY_CUBE_DECLARATION {
                if scene_cube_seen {
                    return Err(SourceGraphContractError::TextureLayout);
                }
                scene_cube_seen = true;
                continue;
            }
            if line == SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION {
                if scene_brdf_seen {
                    return Err(SourceGraphContractError::TextureLayout);
                }
                scene_brdf_seen = true;
                continue;
            }
            let binding = SOURCE_GRAPH_TEXTURE_BINDINGS
                .get(count)
                .ok_or(SourceGraphContractError::TextureLayout)?
                .0;
            let expected = format!(
                "@group(#{{MATERIAL_BIND_GROUP}}) @binding({binding}) var t{count}:texture_2d<f32>;"
            );
            if line != expected {
                return Err(SourceGraphContractError::TextureLayout);
            }
            count += 1;
        }
        if line.contains("@binding(") && line.contains("sampler") {
            if line == SOURCE_GRAPH_SKY_SAMPLER_DECLARATION {
                if scene_cube_sampler_seen {
                    return Err(SourceGraphContractError::TextureLayout);
                }
                scene_cube_sampler_seen = true;
                continue;
            }
            let binding = SOURCE_GRAPH_TEXTURE_BINDINGS
                .get(samplers)
                .ok_or(SourceGraphContractError::TextureLayout)?
                .1;
            let expected = format!(
                "@group(#{{MATERIAL_BIND_GROUP}}) @binding({binding}) var s{samplers}:sampler;"
            );
            if line != expected {
                return Err(SourceGraphContractError::TextureLayout);
            }
            samplers += 1;
        }
    }
    if samplers != count || scene_cube_seen != scene_cube_sampler_seen {
        return Err(SourceGraphContractError::TextureLayout);
    }
    Ok(count)
}

#[cfg(test)]
mod ten_texture_layout_tests {
    use super::*;
    fn declarations() -> String {
        SOURCE_GRAPH_TEXTURE_BINDINGS.iter().enumerate().map(|(i, (texture, sampler))|
            format!("@group(#{{MATERIAL_BIND_GROUP}}) @binding({texture}) var t{i}:texture_2d<f32>;\n@group(#{{MATERIAL_BIND_GROUP}}) @binding({sampler}) var s{i}:sampler;")
        ).collect::<Vec<_>>().join("\n")
    }
    #[test]
    fn schema6_ten_authored_slots_preserve_scene_bindings_and_legacy_wire_limits() {
        let source = format!(
            "{}\n{}\n{}\n{}",
            declarations(),
            SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION,
            SOURCE_GRAPH_SKY_CUBE_DECLARATION,
            SOURCE_GRAPH_SKY_SAMPLER_DECLARATION
        );
        assert_eq!(stage_texture_count(&source).unwrap(), 10);
        for schema in 2..=5 {
            assert_eq!(source_graph_texture_capacity(schema), Some(7));
        }
        assert_eq!(source_graph_texture_capacity(6), Some(10));
        assert_eq!(source_graph_texture_capacity(7), Some(10));
        assert_eq!(source_graph_texture_capacity(8), Some(10));
        assert_eq!(source_graph_texture_capacity(9), None);
        assert_eq!(
            &SOURCE_GRAPH_TEXTURE_BINDINGS[..7],
            &[
                (101, 102),
                (103, 104),
                (105, 106),
                (107, 108),
                (109, 110),
                (111, 112),
                (113, 114)
            ]
        );
    }
    #[test]
    fn source_slots_reject_scene_collisions_missing_images_and_eleventh_slot() {
        let source = declarations();
        for changed in [
            source.replace("@binding(125)", "@binding(119)"),
            source.replace("@binding(126)", "@binding(120)"),
            source.replace("var t8:", "var t9:"),
            source.replace(
                "@group(#{MATERIAL_BIND_GROUP}) @binding(126) var s9:sampler;",
                "",
            ),
            format!(
                "{source}\n@group(#{{MATERIAL_BIND_GROUP}}) @binding(127) var t10:texture_2d<f32>;\n@group(#{{MATERIAL_BIND_GROUP}}) @binding(128) var s10:sampler;"
            ),
        ] {
            assert!(stage_texture_count(&changed).is_err());
        }
    }
}

#[cfg(test)]
mod scene_sky_texture_layout_tests {
    use super::*;
    fn cube() -> String {
        format!("{SOURCE_GRAPH_SKY_CUBE_DECLARATION}\n{SOURCE_GRAPH_SKY_SAMPLER_DECLARATION}")
    }
    #[test]
    fn scene_cube_and_brdf_preserve_all_seven_authored_slots() {
        let mut source = format!(
            "{}\n{}",
            cube(),
            SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION
        );
        assert_eq!(stage_texture_count(&source).unwrap(), 0);
        for i in 0..7 {
            use std::fmt::Write as _;
            let texture_binding = 101 + 2 * i;
            let sampler_binding = 102 + 2 * i;
            write!(source, "\n@group(#{{MATERIAL_BIND_GROUP}}) @binding({texture_binding}) var t{i}:texture_2d<f32>;\n@group(#{{MATERIAL_BIND_GROUP}}) @binding({sampler_binding}) var s{i}:sampler;").unwrap();
            assert_eq!(stage_texture_count(&source).unwrap(), i + 1);
        }
    }
    #[test]
    fn cube_sampler_must_be_paired_exactly_once() {
        assert!(stage_texture_count(SOURCE_GRAPH_SKY_CUBE_DECLARATION).is_err());
        assert!(stage_texture_count(SOURCE_GRAPH_SKY_SAMPLER_DECLARATION).is_err());
        for declaration in [
            SOURCE_GRAPH_SKY_CUBE_DECLARATION,
            SOURCE_GRAPH_SKY_SAMPLER_DECLARATION,
        ] {
            assert!(stage_texture_count(&format!("{}\n{declaration}", cube())).is_err());
        }
    }
    #[test]
    fn changed_cube_type_binding_name_and_sampler_refused() {
        let source = cube();
        for (before, after) in [
            ("123", "125"),
            ("124", "126"),
            ("source_sky_cube_image", "unknown_cube"),
            ("source_sky_cube_sampler", "unknown_sampler"),
            ("texture_cube_array<f32>", "texture_cube<f32>"),
            ("texture_cube_array<f32>", "texture_cube_array<u32>"),
            (":sampler;", ":sampler_comparison;"),
        ] {
            assert!(
                stage_texture_count(&source.replace(before, after)).is_err(),
                "{before} -> {after}"
            );
        }
    }
}

#[cfg(test)]
mod scene_brdf_texture_layout_tests {
    use super::*;

    #[test]
    fn shared_scene_image_does_not_replace_authored_slots() {
        assert_eq!(
            stage_texture_count(SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION).unwrap(),
            0
        );
        let source = format!(
            "@group(#{{MATERIAL_BIND_GROUP}}) @binding(101) var t0:texture_2d<f32>;\n@group(#{{MATERIAL_BIND_GROUP}}) @binding(102) var s0:sampler;\n{SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION}"
        );
        assert_eq!(stage_texture_count(&source).unwrap(), 1);
        assert!(stage_texture_count(&source.replace("var t0:", "var t1:")).is_err());
    }

    #[test]
    fn duplicate_or_changed_scene_declarations_are_refused() {
        let declaration = SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION;
        assert!(stage_texture_count(&format!("{declaration}\n{declaration}")).is_err());
        for changed in [
            declaration.replace("122", "123"),
            declaration.replace("source_preintegrated_brdf_image", "unknown_scene_image"),
            declaration.replace("texture_2d<f32>", "texture_2d<u32>"),
        ] {
            assert!(stage_texture_count(&changed).is_err());
        }
    }

    #[test]
    fn shared_scene_image_does_not_admit_an_extra_sampler() {
        let source = format!(
            "{SOURCE_GRAPH_PREINTEGRATED_BRDF_DECLARATION}\n@group(#{{MATERIAL_BIND_GROUP}}) @binding(123) var scene_sampler:sampler;"
        );
        assert!(stage_texture_count(&source).is_err());
    }
}

impl SourceGraphMaterialContract {
    /// Require a deliberate decoder choice for every actual uniform read.
    /// A choice still needs original importer/platform and pixel evidence.
    pub fn validate_normal_decode_modes(
        &self,
        views: &[&[u8]],
    ) -> Result<(), SourceGraphContractError> {
        self.validate_integrity(views)
    }

    fn validate_normal_decode_reads(
        &self,
        views: &[&[u8]],
    ) -> Result<(), SourceGraphContractError> {
        for stage in [&self.forward, &self.prepass]
            .into_iter()
            .chain(&self.libraries)
        {
            let source = std::str::from_utf8(blob(stage, views)?)
                .map_err(|_| SourceGraphContractError::InvalidShader)?;
            for part in source.split("source_graph.normal_decode_modes[").skip(1) {
                let (group, tail) = part
                    .split_once("].")
                    .ok_or(SourceGraphContractError::InvalidShader)?;
                let group: usize = group
                    .parse()
                    .map_err(|_| SourceGraphContractError::InvalidShader)?;
                // A vector read consumes every selected profile, not just its
                // first component. Reject unknown members and dynamic selectors.
                let member: String = tail
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if member.is_empty() || member.len() > 4 {
                    return Err(SourceGraphContractError::InvalidShader);
                }
                if group > 1 {
                    return Err(SourceGraphContractError::UnqualifiedNormalDecode);
                }
                for component in member.chars() {
                    let channel = "xyzw"
                        .find(component)
                        .ok_or(SourceGraphContractError::InvalidShader)?;
                    if self.normal_decode_modes[group * 4 + channel].is_none() {
                        return Err(SourceGraphContractError::UnqualifiedNormalDecode);
                    }
                }
            }
        }
        Ok(())
    }
    /// Check referenced bytes and native binding ABI before constructing assets.
    /// Callers must also qualify original import settings, frames and uniforms.
    pub fn validate_integrity(&self, views: &[&[u8]]) -> Result<(), SourceGraphContractError> {
        self.validate_scene_textures()?;
        let texture_capacity = source_graph_texture_capacity(self.schema_version)
            .ok_or(SourceGraphContractError::Schema)?;
        self.validate_derived_declarations()?;
        self.validate_derived_texture_bindings()?;
        self.validate_authored_slot_storage()?;
        if (self.schema_version < 4 && self.state.color_write_mask.is_some())
            || (self.schema_version >= 4 && self.state.color_write_mask.is_none())
            || (self.schema_version < 5 && self.scalar_parameters.is_some())
        {
            return Err(SourceGraphContractError::Schema);
        }
        if self.texture_binding_count() > texture_capacity || self.libraries.len() > 16 {
            return Err(SourceGraphContractError::TextureLayout);
        }
        for stage in [&self.forward, &self.prepass] {
            let bytes = blob(stage, views)?;
            let source =
                std::str::from_utf8(bytes).map_err(|_| SourceGraphContractError::InvalidShader)?;
            if source.contains('\0')
                || source.len() > 1_048_576
                || source
                    .lines()
                    .any(|l| l.trim().starts_with("#define_import_path"))
            {
                return Err(SourceGraphContractError::InvalidShader);
            }
            if stage_texture_count(source)? != self.texture_binding_count() {
                return Err(SourceGraphContractError::TextureLayout);
            }
        }
        let mut namespaces = BTreeSet::new();
        for library in &self.libraries {
            let source = std::str::from_utf8(blob(library, views)?)
                .map_err(|_| SourceGraphContractError::InvalidShader)?;
            let declarations: Vec<_> = source
                .lines()
                .filter_map(|line| line.trim().strip_prefix("#define_import_path "))
                .collect();
            if declarations.len() != 1
                || !declarations[0].starts_with("forge_source_graph::")
                || declarations[0].len() > 256
                || declarations[0].split("::").any(|part| {
                    part.is_empty() || !part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
                || !namespaces.insert(declarations[0])
            {
                return Err(SourceGraphContractError::PrivateNamespace);
            }
        }
        // Preserve the atomic private dependency batch used by the native loader.
        for shader in [&self.forward, &self.prepass]
            .into_iter()
            .chain(&self.libraries)
        {
            let source = std::str::from_utf8(blob(shader, views)?)
                .map_err(|_| SourceGraphContractError::InvalidShader)?;
            for line in source.lines() {
                if let Some(import) = line.trim().strip_prefix("#import ") {
                    let name = import.split_whitespace().next().unwrap_or_default();
                    if name.starts_with("forge_source_graph::") && !namespaces.contains(name) {
                        return Err(SourceGraphContractError::PrivateNamespace);
                    }
                }
            }
        }
        for (slot, texture) in self.textures.iter().enumerate() {
            let image = self.admitted_slot_image(slot, texture);
            validate_texture_integrity_with_source(texture, views, image)?;
        }
        self.validate_derived_records(views)?;
        self.validate_normal_decode_reads(views)?;
        self.read_scalar_parameters(views)?;
        let state = &self.state;
        if state.color_write_mask.is_some_and(|mask| mask > 15)
            || state.forward_cull > 2
            || state.prepass_cull > 2
            || !(1..=8).contains(&state.depth_compare)
            || state
                .color_blend
                .iter()
                .chain(&state.alpha_blend)
                .any(|x| *x > 10)
            || state.disabled_passes.len() > 64
            || state
                .disabled_passes
                .iter()
                .any(|s| s.is_empty() || s.len() > 128 || s.chars().any(char::is_control))
        {
            return Err(SourceGraphContractError::PipelineState);
        }
        Ok(())
    }

    /// Source image admitted for one authored slot. `OpenEXR` exists only for a
    /// storage-less slot that a declaration version 2 binds to one mask record;
    /// every other slot, including any slot with native storage, stays PNG.
    fn admitted_slot_image(
        &self,
        slot: usize,
        texture: &SourceGraphTexture,
    ) -> SourceGraphSlotImage {
        if self.schema_version != SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION
            || texture.imported_storage.is_some()
        {
            return SourceGraphSlotImage::Png;
        }
        let Some(bindings) = &self.derived_texture_bindings else {
            return SourceGraphSlotImage::Png;
        };
        if !bindings.admits_mask_exr_source() {
            return SourceGraphSlotImage::Png;
        }
        match bindings.binding_for_slot(slot) {
            Some(binding) if binding.family == DerivedTextureFamily::Mask => {
                SourceGraphSlotImage::MaskExr
            }
            _ => SourceGraphSlotImage::Png,
        }
    }

    /// Schemas 3 through 7 require measured native storage on every authored
    /// slot. Schema 8 alone admits a storage-less slot, and only through the
    /// binding declaration validated immediately before it; a present row
    /// keeps the complete native guard.
    fn validate_authored_slot_storage(&self) -> Result<(), SourceGraphContractError> {
        if (self.schema_version == 2 && self.textures.iter().any(|t| t.imported_storage.is_some()))
            || (matches!(self.schema_version, 3..=7)
                && self.textures.iter().any(|t| t.imported_storage.is_none()))
        {
            return Err(SourceGraphContractError::Schema);
        }
        Ok(())
    }

    /// Refuse derived declarations below their schema or beyond the admission
    /// bound before any record bytes are read.
    fn validate_derived_declarations(&self) -> Result<(), SourceGraphContractError> {
        if self.schema_version < SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION
            && (!self.derived_textures.is_empty() || !self.derived_mask_textures.is_empty())
        {
            return Err(SourceGraphContractError::Schema);
        }
        if self
            .derived_textures
            .len()
            .saturating_add(self.derived_mask_textures.len())
            > SOURCE_GRAPH_MAX_DERIVED_TEXTURES
        {
            return Err(SourceGraphContractError::DerivedTextureLimit);
        }
        Ok(())
    }

    /// Check every derived record's referenced bytes and native storage.
    fn validate_derived_records(&self, views: &[&[u8]]) -> Result<(), SourceGraphContractError> {
        for texture in &self.derived_textures {
            texture
                .validate_integrity(views)
                .map_err(SourceGraphContractError::DerivedTexture)?;
        }
        for mask in &self.derived_mask_textures {
            mask.validate_integrity(views)
                .map_err(SourceGraphContractError::DerivedMaskTexture)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod normal_decode_tests {
    use super::*;

    #[test]
    fn integrity_admission_refuses_an_unqualified_normal_shader_read() {
        let bytes = b"fn decode() -> f32 { return source_graph.normal_decode_modes[1].w; }";
        let hash = bytes_sha256(bytes);
        let mut contract = SourceGraphMaterialContract {
            schema_version: 2,
            source_program_sha256: hash,
            source_material_sha256: hash,
            forward: SourceGraphBlob {
                buffer_view: 0,
                sha256: hash,
            },
            prepass: SourceGraphBlob {
                buffer_view: 0,
                sha256: hash,
            },
            libraries: vec![],
            textures: vec![],
            scene_textures: vec![],
            state: SourceGraphPipelineState {
                color_write_mask: None,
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
        };
        assert_eq!(
            contract.validate_integrity(&[bytes]),
            Err(SourceGraphContractError::UnqualifiedNormalDecode)
        );
        contract.normal_decode_modes[7] = Some(SourceGraphNormalDecodeMode::RgOrAg);
        assert_eq!(contract.validate_integrity(&[bytes]), Ok(()));
        assert_eq!(contract.normal_decode_modes[0], None);
    }

    #[test]
    fn integrity_admission_requires_every_swizzled_normal_profile() {
        let bytes = b"fn decode() -> vec3<f32> { return source_graph.normal_decode_modes[0].xyz; }";
        let hash = bytes_sha256(bytes);
        let mut contract = SourceGraphMaterialContract {
            schema_version: 2,
            source_program_sha256: hash,
            source_material_sha256: hash,
            forward: SourceGraphBlob {
                buffer_view: 0,
                sha256: hash,
            },
            prepass: SourceGraphBlob {
                buffer_view: 0,
                sha256: hash,
            },
            libraries: vec![],
            textures: vec![],
            scene_textures: vec![],
            state: SourceGraphPipelineState {
                color_write_mask: None,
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
        };
        assert_eq!(
            contract.validate_integrity(&[bytes]),
            Err(SourceGraphContractError::UnqualifiedNormalDecode)
        );
        contract.normal_decode_modes[0] = Some(SourceGraphNormalDecodeMode::RgOrAg);
        assert_eq!(
            contract.validate_integrity(&[bytes]),
            Err(SourceGraphContractError::UnqualifiedNormalDecode)
        );
        contract.normal_decode_modes[1] = Some(SourceGraphNormalDecodeMode::RgOrAg);
        assert_eq!(
            contract.validate_integrity(&[bytes]),
            Err(SourceGraphContractError::UnqualifiedNormalDecode)
        );
        contract.normal_decode_modes[2] = Some(SourceGraphNormalDecodeMode::RgOrAg);
        assert_eq!(contract.validate_integrity(&[bytes]), Ok(()));
        contract.normal_decode_modes[0] = None;
        assert_eq!(
            contract.validate_integrity(&[bytes]),
            Err(SourceGraphContractError::UnqualifiedNormalDecode)
        );
        assert_eq!(contract.normal_decode_modes[3], None);
    }

    #[test]
    fn normal_decode_wire_modes_keep_the_source_shader_abi() {
        for (mode, name, value) in [
            (SourceGraphNormalDecodeMode::Rgb, "rgb", 0.0_f32),
            (
                SourceGraphNormalDecodeMode::ReconstructZ,
                "reconstruct_z",
                1.0,
            ),
            (SourceGraphNormalDecodeMode::RgOrAg, "rg_or_ag", 2.0),
        ] {
            assert_eq!(mode.shader_value().to_bits(), value.to_bits());
            assert_eq!(serde_json::to_value(mode).unwrap(), name);
            assert_eq!(
                serde_json::from_value::<SourceGraphNormalDecodeMode>(serde_json::json!(name))
                    .unwrap(),
                mode
            );
        }
        assert!(
            serde_json::from_value::<SourceGraphNormalDecodeMode>(serde_json::json!("automatic"))
                .is_err()
        );
    }
}

#[cfg(test)]
pub(crate) mod captured_storage_contract_tests {
    use super::*;
    pub(crate) fn fixture() -> (Vec<Vec<u8>>, SourceGraphTexture) {
        let (d, c, storage) = imported_storage::tests::fixture();
        let mut png = vec![0u8; 33];
        png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&4u32.to_be_bytes());
        png[20..24].copy_from_slice(&4u32.to_be_bytes());
        let meta = b"fileFormatVersion: 2\nTextureImporter:\n".to_vec();
        let t = SourceGraphTexture {
            png: SourceGraphBlob {
                buffer_view: 2,
                sha256: bytes_sha256(&png),
            },
            source_meta: SourceGraphBlob {
                buffer_view: 3,
                sha256: bytes_sha256(&meta),
            },
            source_meta_sha256: bytes_sha256(&meta),
            is_srgb: false,
            source_mipmaps: true,
            filter_mode: -1,
            wrap: [-1; 3],
            anisotropy: -1,
            mip_bias: 0.0,
            imported_storage: Some(storage),
        };
        (vec![d, c, png, meta], t)
    }
    #[test]
    fn historical_texture_wire_omits_capture_and_stays_readable() {
        let (v, mut t) = fixture();
        t.imported_storage = None;
        let raw = serde_json::to_value(&t).unwrap();
        assert!(raw.get("imported_storage").is_none());
        let t: SourceGraphTexture = serde_json::from_value(raw).unwrap();
        let views: Vec<_> = v.iter().map(Vec::as_slice).collect();
        assert_eq!(validate_texture_integrity(&t, &views), Ok(()));
    }
    #[test]
    fn captured_texture_uses_existing_blob_integrity() {
        let (v, t) = fixture();
        let raw = serde_json::to_vec(&t).unwrap();
        let roundtrip: SourceGraphTexture = serde_json::from_slice(&raw).unwrap();
        let views: Vec<_> = v.iter().map(Vec::as_slice).collect();
        assert_eq!(validate_texture_integrity(&roundtrip, &views), Ok(()));
    }

    #[test]
    fn rgba8_srgb_storage_requires_matching_parent_color_setting() {
        let (data, capture, storage) = imported_storage::native_protocol_tests::rgba8_srgb_fixture(
            NativeCaptureProtocol::IsolatedReadableMips,
        );
        let mut png = vec![0u8; 33];
        png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&4u32.to_be_bytes());
        png[20..24].copy_from_slice(&4u32.to_be_bytes());
        let guid = storage.source_guid().unwrap();
        let meta = format!("fileFormatVersion: 2\nguid: {guid}\nTextureImporter:\n").into_bytes();
        let mut texture = SourceGraphTexture {
            png: SourceGraphBlob {
                buffer_view: 2,
                sha256: bytes_sha256(&png),
            },
            source_meta: SourceGraphBlob {
                buffer_view: 3,
                sha256: bytes_sha256(&meta),
            },
            source_meta_sha256: bytes_sha256(&meta),
            is_srgb: true,
            source_mipmaps: true,
            filter_mode: -1,
            wrap: [-1; 3],
            anisotropy: -1,
            mip_bias: 0.0,
            imported_storage: Some(storage),
        };
        let resources = [data, capture, png, meta];
        let views: Vec<_> = resources.iter().map(Vec::as_slice).collect();
        assert_eq!(validate_texture_integrity(&texture, &views), Ok(()));

        texture.is_srgb = false;
        assert_eq!(
            validate_texture_integrity(&texture, &views),
            Err(SourceGraphContractError::ImportSettings)
        );
    }

    #[test]
    fn captured_corruption_refuses_without_png_fallback() {
        let (mut v, mut t) = fixture();
        v[0][8] ^= 1;
        t.imported_storage.as_mut().unwrap().storage.sha256 = bytes_sha256(&v[0]);
        let views: Vec<_> = v.iter().map(Vec::as_slice).collect();
        assert_eq!(
            validate_texture_integrity(&t, &views),
            Err(SourceGraphContractError::ImportedStorage(
                SourceGraphImportedStorageError::Hash
            ))
        );
    }
    #[test]
    fn changed_color_mipmap_or_explicit_sampler_refuses() {
        let (v, mut t) = fixture();
        let views: Vec<_> = v.iter().map(Vec::as_slice).collect();
        t.is_srgb = true;
        assert_eq!(
            validate_texture_integrity(&t, &views),
            Err(SourceGraphContractError::ImportSettings)
        );
        t.is_srgb = false;
        t.source_mipmaps = false;
        assert_eq!(
            validate_texture_integrity(&t, &views),
            Err(SourceGraphContractError::ImportSettings)
        );
        t.source_mipmaps = true;
        t.filter_mode = 0;
        assert_eq!(
            validate_texture_integrity(&t, &views),
            Err(SourceGraphContractError::ImportSettings)
        );
    }
}

impl SourceGraphTexture {
    /// Validate original PNG/meta and declared captured storage together.
    /// This is integrity admission, not GPU or source-render equivalence.
    pub fn validate_integrity(&self, views: &[&[u8]]) -> Result<(), SourceGraphContractError> {
        validate_texture_integrity(self, views)
    }
}

#[cfg(test)]
mod deferred_srgb_contract_tests {
    use super::*;
    #[test]
    fn shared_decoder_is_not_authored_texture_and_rejects_malformed_or_duplicate_binding() {
        assert_eq!(
            stage_texture_count(SOURCE_GRAPH_DEFERRED_SRGB_DECLARATION).unwrap(),
            0
        );
        assert!(
            stage_texture_count(&format!(
                "{SOURCE_GRAPH_DEFERRED_SRGB_DECLARATION}\n{SOURCE_GRAPH_DEFERRED_SRGB_DECLARATION}"
            ))
            .is_err()
        );
        assert!(
            stage_texture_count(&SOURCE_GRAPH_DEFERRED_SRGB_DECLARATION.replace("127", "128"))
                .is_err()
        );
    }
}

#[cfg(test)]
mod native_srgb_encoder_contract_tests {
    use super::*;
    #[test]
    fn native_srgb_scene_texture_does_not_count_as_an_authored_slot() {
        assert_eq!(
            stage_texture_count(SOURCE_GRAPH_NATIVE_SRGB_THRESHOLDS_DECLARATION).unwrap(),
            0
        );
    }
    #[test]
    fn native_srgb_scene_texture_rejects_duplicates_renaming_and_wrong_binding() {
        let d = SOURCE_GRAPH_NATIVE_SRGB_THRESHOLDS_DECLARATION;
        for value in [
            format!("{d}\n{d}"),
            d.replace("binding(128)", "binding(129)"),
            d.replace("source_native_srgb_thresholds", "renamed"),
        ] {
            assert!(stage_texture_count(&value).is_err());
        }
    }
}

#[cfg(test)]
mod derived_bundle_contract_tests {
    use super::derived_mask_texture::tests::Fixture as MaskFixture;
    use super::derived_mask_texture::{DerivedMaskTexture, DerivedMaskTextureError};
    use super::derived_texture::tests::Fixture as PairFixture;
    use super::derived_texture::{DerivedTexture, DerivedTextureError};
    use super::*;

    const SHADER: &[u8] = b"fn unused() -> f32 { return 0.0; }";
    const ONE_TEXTURE_SHADER: &[u8] = b"@group(#{MATERIAL_BIND_GROUP}) @binding(101) var t0:texture_2d<f32>;\n@group(#{MATERIAL_BIND_GROUP}) @binding(102) var s0:sampler;";
    const TWO_TEXTURE_SHADER: &[u8] = b"@group(#{MATERIAL_BIND_GROUP}) @binding(101) var t0:texture_2d<f32>;\n@group(#{MATERIAL_BIND_GROUP}) @binding(102) var s0:sampler;\n@group(#{MATERIAL_BIND_GROUP}) @binding(103) var t1:texture_2d<f32>;\n@group(#{MATERIAL_BIND_GROUP}) @binding(104) var s1:sampler;";

    const fn state() -> SourceGraphPipelineState {
        SourceGraphPipelineState {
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
            disabled_passes: Vec::new(),
        }
    }

    fn contract(
        schema_version: u32,
        derived_textures: Vec<DerivedTexture>,
        derived_mask_textures: Vec<DerivedMaskTexture>,
    ) -> SourceGraphMaterialContract {
        let hash = bytes_sha256(SHADER);
        SourceGraphMaterialContract {
            schema_version,
            source_program_sha256: hash,
            source_material_sha256: hash,
            forward: SourceGraphBlob {
                buffer_view: 0,
                sha256: hash,
            },
            prepass: SourceGraphBlob {
                buffer_view: 0,
                sha256: hash,
            },
            libraries: vec![],
            textures: vec![],
            scene_textures: vec![],
            state: state(),
            requires_original_vertex_color: false,
            normal_decode_modes: [None; 8],
            scalar_parameters: None,
            derived_textures,
            derived_mask_textures,
            derived_texture_bindings: None,
        }
    }

    fn offset_pair(record: &mut DerivedTexture, offset: usize) {
        let DerivedTexture::NormalPairRgba8(texture) = record;
        texture.source_a.png.buffer_view += offset;
        texture.source_a.source_meta.buffer_view += offset;
        texture.source_a.capture.buffer_view += offset;
        texture.source_b.png.buffer_view += offset;
        texture.source_b.source_meta.buffer_view += offset;
        texture.source_b.capture.buffer_view += offset;
        texture.derived.storage.buffer_view += offset;
    }

    fn offset_mask(record: &mut DerivedMaskTexture, offset: usize) {
        let DerivedMaskTexture::MaskBc6hRgba16Float(texture) = record;
        texture.source.exr.buffer_view += offset;
        texture.source.source_meta.buffer_view += offset;
        texture.source.decode_receipt.buffer_view += offset;
        texture.derived.storage.buffer_view += offset;
    }

    fn fixture() -> (SourceGraphMaterialContract, Vec<Vec<u8>>) {
        let pair_fixture = PairFixture::new();
        let mask_fixture = MaskFixture::new();
        let mut pair_derived = pair_fixture.record;
        let mut mask_derived = mask_fixture.record;
        offset_pair(&mut pair_derived, 1);
        offset_mask(&mut mask_derived, 1 + pair_fixture.views.len());
        let mut views = Vec::with_capacity(1 + pair_fixture.views.len() + mask_fixture.views.len());
        views.push(SHADER.to_vec());
        views.extend(pair_fixture.views.iter().cloned());
        views.extend(mask_fixture.views.iter().cloned());
        (contract(8, vec![pair_derived], vec![mask_derived]), views)
    }

    /// A schema-8 contract with two authored native slots and both derived
    /// families bound to distinct slots. Nothing here is a loading admission.
    fn bound_fixture() -> (SourceGraphMaterialContract, Vec<Vec<u8>>) {
        let (mut views, texture) = captured_storage_contract_tests::fixture();
        let pair_fixture = PairFixture::new();
        let mask_fixture = MaskFixture::new();
        let mut pair_derived = pair_fixture.record;
        let mut mask_derived = mask_fixture.record;
        let shader_index = views.len();
        let pair_offset = shader_index + 1;
        let mask_offset = pair_offset + pair_fixture.views.len();
        offset_pair(&mut pair_derived, pair_offset);
        offset_mask(&mut mask_derived, mask_offset);
        views.push(TWO_TEXTURE_SHADER.to_vec());
        views.extend(pair_fixture.views.iter().cloned());
        views.extend(mask_fixture.views.iter().cloned());

        let mut contract = contract(8, vec![pair_derived], vec![mask_derived]);
        let hash = bytes_sha256(TWO_TEXTURE_SHADER);
        contract.source_program_sha256 = hash;
        contract.source_material_sha256 = hash;
        contract.forward = SourceGraphBlob {
            buffer_view: shader_index,
            sha256: hash,
        };
        contract.prepass = contract.forward.clone();
        contract.textures = vec![texture.clone(), texture];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries: vec![
                DerivedTextureBinding {
                    slot: 0,
                    family: DerivedTextureFamily::NormalPair,
                    record_index: 0,
                },
                DerivedTextureBinding {
                    slot: 1,
                    family: DerivedTextureFamily::Mask,
                    record_index: 0,
                },
            ],
        });
        (contract, views)
    }

    fn view_refs(views: &[Vec<u8>]) -> Vec<&[u8]> {
        views.iter().map(Vec::as_slice).collect()
    }

    fn attach_shader(
        contract: &mut SourceGraphMaterialContract,
        views: &mut Vec<Vec<u8>>,
        shader: &[u8],
    ) {
        let index = views.len();
        views.push(shader.to_vec());
        let hash = bytes_sha256(shader);
        contract.source_program_sha256 = hash;
        contract.source_material_sha256 = hash;
        contract.forward = SourceGraphBlob {
            buffer_view: index,
            sha256: hash,
        };
        contract.prepass = contract.forward.clone();
    }

    /// Authored slot that repeats the exact original PNG and `.meta` bytes of a
    /// normal-pair source row and declares no native storage.
    fn storage_less_slot(
        views: &[Vec<u8>],
        png_index: usize,
        meta_index: usize,
    ) -> SourceGraphTexture {
        let meta_hash = bytes_sha256(&views[meta_index]);
        SourceGraphTexture {
            png: SourceGraphBlob {
                buffer_view: png_index,
                sha256: bytes_sha256(&views[png_index]),
            },
            source_meta: SourceGraphBlob {
                buffer_view: meta_index,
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

    fn pair_binding(slot: usize, record_index: usize) -> DerivedTextureBindings {
        DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries: vec![DerivedTextureBinding {
                slot,
                family: DerivedTextureFamily::NormalPair,
                record_index,
            }],
        }
    }

    /// Minimal structurally readable `OpenEXR` source: signature, version 2 and
    /// one NUL-terminated header attribute name. Nothing is decoded.
    fn exr_source() -> Vec<u8> {
        let mut bytes = b"\x76\x2f\x31\x01\x02\x00\x00\x00channels\0".to_vec();
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    fn png_source() -> Vec<u8> {
        let mut png = vec![0u8; 33];
        png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        png[12..16].copy_from_slice(b"IHDR");
        png[16..20].copy_from_slice(&4u32.to_be_bytes());
        png[20..24].copy_from_slice(&4u32.to_be_bytes());
        png
    }

    /// Minimal Unity `TextureImporter` document accepted by the slot metadata
    /// guard. The mask contract hashes it without interpreting sampler fields.
    const MASK_SOURCE_META: &[u8] = b"fileFormatVersion: 2\nTextureImporter:\n";

    /// Schema 8 with one storage-less mask-bound slot. The slot repeats the
    /// pinned source image of the mask record, whose EXR bytes are supplied.
    fn mask_slot_fixture(
        declaration_version: u32,
        exr: &[u8],
    ) -> (SourceGraphMaterialContract, Vec<Vec<u8>>) {
        let mut views = Vec::new();
        let mut contract = contract(8, vec![], vec![]);
        attach_shader(&mut contract, &mut views, ONE_TEXTURE_SHADER);
        let mask_fixture = MaskFixture::with_sources(exr, MASK_SOURCE_META);
        let mask_offset = views.len();
        let mut mask_derived = mask_fixture.record;
        offset_mask(&mut mask_derived, mask_offset);
        let DerivedMaskTexture::MaskBc6hRgba16Float(mask) = &mask_derived;
        let exr_blob = mask.source.exr.clone();
        let meta_blob = mask.source.source_meta.clone();
        let meta_hash = mask.source.source_meta.sha256;
        views.extend(mask_fixture.views.iter().cloned());
        contract.derived_mask_textures = vec![mask_derived];
        contract.textures = vec![SourceGraphTexture {
            png: exr_blob,
            source_meta: meta_blob,
            source_meta_sha256: meta_hash,
            is_srgb: true,
            source_mipmaps: true,
            filter_mode: -1,
            wrap: [-1; 3],
            anisotropy: -1,
            mip_bias: 0.0,
            imported_storage: None,
        }];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: declaration_version,
            entries: vec![DerivedTextureBinding {
                slot: 0,
                family: DerivedTextureFamily::Mask,
                record_index: 0,
            }],
        });
        (contract, views)
    }

    /// Schema 8 with one pair record bound to one storage-less authored slot.
    /// Slot and record share the same original PNG and `.meta` views.
    fn bound_storage_less_fixture() -> (SourceGraphMaterialContract, Vec<Vec<u8>>) {
        let pair_fixture = PairFixture::new();
        let mut views = Vec::with_capacity(1 + pair_fixture.views.len());
        let mut contract = contract(8, vec![], vec![]);
        attach_shader(&mut contract, &mut views, ONE_TEXTURE_SHADER);
        let pair_offset = views.len();
        let mut pair_derived = pair_fixture.record;
        offset_pair(&mut pair_derived, pair_offset);
        views.extend(pair_fixture.views.iter().cloned());
        contract.derived_textures = vec![pair_derived];
        contract.textures = vec![storage_less_slot(&views, pair_offset, pair_offset + 1)];
        contract.derived_texture_bindings = Some(pair_binding(0, 0));
        (contract, views)
    }

    /// Schema 8 with one storage-less pair slot and one native slot. The single
    /// entry targets the native slot, leaving the storage-less one unbound.
    fn unbound_storage_less_fixture() -> (SourceGraphMaterialContract, Vec<Vec<u8>>) {
        let pair_fixture = PairFixture::new();
        let (mut views, native) = captured_storage_contract_tests::fixture();
        let mut contract = contract(8, vec![], vec![]);
        attach_shader(&mut contract, &mut views, TWO_TEXTURE_SHADER);
        let pair_offset = views.len();
        let mut pair_derived = pair_fixture.record;
        offset_pair(&mut pair_derived, pair_offset);
        views.extend(pair_fixture.views.iter().cloned());
        contract.derived_textures = vec![pair_derived];
        contract.textures = vec![
            storage_less_slot(&views, pair_offset, pair_offset + 1),
            native,
        ];
        contract.derived_texture_bindings = Some(pair_binding(1, 0));
        (contract, views)
    }

    /// Schema 8 with two pair records and two storage-less slots whose entries
    /// are declared in reverse slot order.
    fn reversed_bound_slots_fixture() -> (SourceGraphMaterialContract, Vec<Vec<u8>>) {
        let first = PairFixture::new();
        let second = PairFixture::new();
        let mut views = Vec::new();
        let mut contract = contract(8, vec![], vec![]);
        attach_shader(&mut contract, &mut views, TWO_TEXTURE_SHADER);
        let first_offset = views.len();
        let mut first_record = first.record;
        offset_pair(&mut first_record, first_offset);
        views.extend(first.views.iter().cloned());
        let second_offset = views.len();
        let mut second_record = second.record;
        offset_pair(&mut second_record, second_offset);
        views.extend(second.views.iter().cloned());
        contract.derived_textures = vec![first_record, second_record];
        contract.textures = vec![
            storage_less_slot(&views, first_offset, first_offset + 1),
            storage_less_slot(&views, second_offset, second_offset + 1),
        ];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries: vec![
                DerivedTextureBinding {
                    slot: 1,
                    family: DerivedTextureFamily::NormalPair,
                    record_index: 1,
                },
                DerivedTextureBinding {
                    slot: 0,
                    family: DerivedTextureFamily::NormalPair,
                    record_index: 0,
                },
            ],
        });
        (contract, views)
    }

    #[test]
    fn schemas_two_through_seven_refuse_derived_fields() {
        for version in 2..=7 {
            let (mut contract, views) = fixture();
            contract.schema_version = version;
            assert_eq!(
                contract.validate_integrity(&view_refs(&views)),
                Err(SourceGraphContractError::Schema),
                "schema {version}"
            );
        }
    }

    #[test]
    fn schema_eight_validates_both_derived_families() {
        let (contract, views) = fixture();
        let wire = serde_json::to_value(&contract).unwrap();
        let reopened: SourceGraphMaterialContract = serde_json::from_value(wire).unwrap();
        assert_eq!(reopened, contract);
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
    }

    #[test]
    fn schema_eight_refuses_corrupted_derived_storage() {
        let (contract, mut views) = fixture();
        let DerivedTexture::NormalPairRgba8(texture) = &contract.derived_textures[0];
        let pair_storage = texture.derived.storage.buffer_view;
        views[pair_storage][0] ^= 1;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTexture(
                DerivedTextureError::Hash
            ))
        );

        let (contract, mut views) = fixture();
        let DerivedMaskTexture::MaskBc6hRgba16Float(texture) = &contract.derived_mask_textures[0];
        let mask_storage = texture.derived.storage.buffer_view;
        views[mask_storage][0] ^= 1;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedMaskTexture(
                DerivedMaskTextureError::Hash
            ))
        );
    }

    #[test]
    fn schema_eight_pins_derived_identity_and_operation() {
        let (mut contract, views) = fixture();
        let DerivedTexture::NormalPairRgba8(texture) = &mut contract.derived_textures[0];
        texture.identity = ContentHash::from_bytes([0; 32]);
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTexture(
                DerivedTextureError::Identity
            ))
        );

        let (mut contract, views) = fixture();
        let DerivedMaskTexture::MaskBc6hRgba16Float(texture) =
            &mut contract.derived_mask_textures[0];
        texture.identity = ContentHash::from_bytes([0; 32]);
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedMaskTexture(
                DerivedMaskTextureError::Identity
            ))
        );

        let (contract, _) = fixture();
        let mut wire = serde_json::to_value(&contract).unwrap();
        wire["derived_textures"][0]["operation"] = "normal_pair_rgba8_v2".into();
        assert!(serde_json::from_value::<SourceGraphMaterialContract>(wire).is_err());
    }

    #[test]
    fn schema_eight_requires_native_storage_on_authored_textures() {
        let (mut views, texture) = captured_storage_contract_tests::fixture();
        let mut contract = contract(8, vec![], vec![]);
        let hash = bytes_sha256(ONE_TEXTURE_SHADER);
        contract.forward = SourceGraphBlob {
            buffer_view: 4,
            sha256: hash,
        };
        contract.prepass = contract.forward.clone();
        contract.textures.push(texture);
        views.push(ONE_TEXTURE_SHADER.to_vec());
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));

        contract.textures[0].imported_storage = None;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::Schema)
        );
    }

    #[test]
    fn schema_eight_bounds_derived_record_count() {
        let record = PairFixture::new().record;
        let records = vec![record; SOURCE_GRAPH_MAX_DERIVED_TEXTURES + 1];
        let contract = contract(8, records, vec![]);
        assert_eq!(
            contract.validate_integrity(&[]),
            Err(SourceGraphContractError::DerivedTextureLimit)
        );
    }

    #[test]
    fn schema_eight_binding_declaration_links_records_to_authored_slots() {
        let (contract, views) = bound_fixture();
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
        let wire = serde_json::to_value(&contract).unwrap();
        assert_eq!(
            wire["derived_texture_bindings"]["schema_version"].as_u64(),
            Some(1)
        );
        assert_eq!(
            wire["derived_texture_bindings"]["entries"][0]["family"],
            "normal_pair"
        );
        assert_eq!(
            wire["derived_texture_bindings"]["entries"][0]["slot"].as_u64(),
            Some(0)
        );
        assert_eq!(
            wire["derived_texture_bindings"]["entries"][1]["family"],
            "mask"
        );
        assert_eq!(
            wire["derived_texture_bindings"]["entries"][1]["record_index"].as_u64(),
            Some(0)
        );
        let reopened: SourceGraphMaterialContract = serde_json::from_value(wire).unwrap();
        assert_eq!(reopened, contract);
    }

    #[test]
    fn schema_eight_without_bindings_keeps_the_unbound_wire_form() {
        let (contract, views) = fixture();
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
        let wire = serde_json::to_value(&contract).unwrap();
        assert!(wire.get("derived_texture_bindings").is_none());
    }

    #[test]
    fn schema_seven_refuses_binding_declaration() {
        let (mut contract, views) = bound_fixture();
        contract.derived_textures.clear();
        contract.derived_mask_textures.clear();
        contract.schema_version = 7;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::Schema)
        );
    }

    #[test]
    fn schema_eight_refuses_invalid_duplicate_or_orphan_bindings() {
        let (contract, views) = bound_fixture();
        let views = view_refs(&views);

        let mut changed = contract.clone();
        changed.derived_texture_bindings.as_mut().unwrap().entries[1].slot = 2;
        assert_eq!(
            changed.validate_integrity(&views),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Slot
            ))
        );

        let mut changed = contract.clone();
        changed.derived_texture_bindings.as_mut().unwrap().entries[1].slot = 0;
        assert_eq!(
            changed.validate_integrity(&views),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::DuplicateSlot
            ))
        );

        let mut changed = contract.clone();
        changed.derived_texture_bindings.as_mut().unwrap().entries[1].record_index = 1;
        assert_eq!(
            changed.validate_integrity(&views),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Record
            ))
        );

        let mut changed = contract.clone();
        changed.derived_texture_bindings.as_mut().unwrap().entries[1] = DerivedTextureBinding {
            slot: 1,
            family: DerivedTextureFamily::NormalPair,
            record_index: 0,
        };
        assert_eq!(
            changed.validate_integrity(&views),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::DuplicateRecord
            ))
        );

        let mut changed = contract.clone();
        changed
            .derived_texture_bindings
            .as_mut()
            .unwrap()
            .entries
            .pop();
        assert_eq!(
            changed.validate_integrity(&views),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Orphan
            ))
        );

        let mut changed = contract;
        changed
            .derived_texture_bindings
            .as_mut()
            .unwrap()
            .schema_version = 3;
        assert_eq!(
            changed.validate_integrity(&views),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Schema
            ))
        );
    }

    #[test]
    fn binding_declaration_wire_refuses_unknown_fields_and_family_names() {
        let (contract, _) = bound_fixture();
        let mut wire = serde_json::to_value(&contract).unwrap();
        wire["derived_texture_bindings"]["entries"][0]["slot_hint"] = 0.into();
        assert!(serde_json::from_value::<SourceGraphMaterialContract>(wire).is_err());

        let (contract, _) = bound_fixture();
        let mut wire = serde_json::to_value(&contract).unwrap();
        wire["derived_texture_bindings"]["auto_repair"] = true.into();
        assert!(serde_json::from_value::<SourceGraphMaterialContract>(wire).is_err());

        let (contract, _) = bound_fixture();
        let mut wire = serde_json::to_value(&contract).unwrap();
        wire["derived_texture_bindings"]["entries"][0]["family"] = "normalPair".into();
        assert!(serde_json::from_value::<SourceGraphMaterialContract>(wire).is_err());
    }

    #[test]
    fn schema_eight_admits_a_bound_slot_without_native_storage() {
        let (contract, mut views) = bound_storage_less_fixture();
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
        let wire = serde_json::to_value(&contract).unwrap();
        assert!(wire["textures"][0].get("imported_storage").is_none());
        let reopened: SourceGraphMaterialContract = serde_json::from_value(wire).unwrap();
        assert_eq!(reopened, contract);

        // The slot's PNG and the record's derived storage are still hashed.
        let png_index = contract.textures[0].png.buffer_view;
        views[png_index][20] ^= 1;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::ChangedBlob)
        );

        let (contract, mut views) = bound_storage_less_fixture();
        let DerivedTexture::NormalPairRgba8(pair) = &contract.derived_textures[0];
        let storage_index = pair.derived.storage.buffer_view;
        views[storage_index][0] ^= 1;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTexture(
                DerivedTextureError::Hash
            ))
        );
    }

    #[test]
    fn schema_eight_storage_less_slot_requires_its_own_valid_binding() {
        let (mut contract, views) = bound_storage_less_fixture();
        contract.derived_texture_bindings = None;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::Schema)
        );

        let (contract, views) = unbound_storage_less_fixture();
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::Schema)
        );

        let (mut contract, views) = bound_storage_less_fixture();
        contract.derived_texture_bindings.as_mut().unwrap().entries[0].slot = 1;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Slot
            ))
        );

        let (mut contract, views) = bound_storage_less_fixture();
        contract.derived_texture_bindings.as_mut().unwrap().entries[0].record_index = 1;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Record
            ))
        );
    }

    #[test]
    fn schema_eight_accepts_declarations_in_reverse_slot_order() {
        let (contract, views) = reversed_bound_slots_fixture();
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
    }

    #[test]
    fn schema_eight_storage_less_slot_must_repeat_one_record_source() {
        // Either role is admitted when its `.meta` and PNG come from one source.
        let (mut contract, views) = bound_storage_less_fixture();
        let DerivedTexture::NormalPairRgba8(pair) = &contract.derived_textures[0];
        let (png_index, meta_index) = (
            pair.source_b.png.buffer_view,
            pair.source_b.source_meta.buffer_view,
        );
        let (png_hash, meta_hash) = (
            bytes_sha256(&views[png_index]),
            bytes_sha256(&views[meta_index]),
        );
        let slot = &mut contract.textures[0];
        slot.png = SourceGraphBlob {
            buffer_view: png_index,
            sha256: png_hash,
        };
        slot.source_meta = SourceGraphBlob {
            buffer_view: meta_index,
            sha256: meta_hash,
        };
        slot.source_meta_sha256 = meta_hash;
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));

        // Source B's `.meta` with source A's PNG is not one repeated source.
        let (mut contract, views) = bound_storage_less_fixture();
        let DerivedTexture::NormalPairRgba8(pair) = &contract.derived_textures[0];
        let meta_index = pair.source_b.source_meta.buffer_view;
        let meta_hash = bytes_sha256(&views[meta_index]);
        contract.textures[0].source_meta = SourceGraphBlob {
            buffer_view: meta_index,
            sha256: meta_hash,
        };
        contract.textures[0].source_meta_sha256 = meta_hash;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Source
            ))
        );

        // A `.meta` that names no pair source is refused.
        let (mut contract, mut views) = bound_storage_less_fixture();
        let unknown = b"fileFormatVersion: 2\nTextureImporter:\n".to_vec();
        let unknown_hash = bytes_sha256(&unknown);
        let unknown_index = views.len();
        views.push(unknown);
        contract.textures[0].source_meta = SourceGraphBlob {
            buffer_view: unknown_index,
            sha256: unknown_hash,
        };
        contract.textures[0].source_meta_sha256 = unknown_hash;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Source
            ))
        );
    }

    #[test]
    fn schema_eight_storage_less_slot_makes_no_srgb_decision() {
        let (mut contract, views) = bound_storage_less_fixture();
        assert!(contract.textures[0].imported_storage.is_none());
        contract.textures[0].is_srgb = true;
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
        contract.textures[0].is_srgb = false;
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
    }

    /// The mask family pins opaque provenance bytes, so this test exercises the
    /// slot/source correspondence rule directly. The recorded mask `.meta`
    /// declares `sRGBTexture: 1` while the derived `RGBA16Float` rows are
    /// linear; the rule links hashes and asserts no sRGB or render parity.
    #[test]
    fn schema_eight_mask_bound_slot_matches_only_the_mask_source_meta_pin() {
        let (mut views, native) = captured_storage_contract_tests::fixture();
        let mask_fixture = MaskFixture::new();
        let mut mask_derived = mask_fixture.record;
        let mask_offset = views.len();
        offset_mask(&mut mask_derived, mask_offset);
        views.extend(mask_fixture.views.iter().cloned());
        let DerivedMaskTexture::MaskBc6hRgba16Float(mask) = &mask_derived;
        let meta_hash = mask.source.source_meta.sha256;
        let meta_index = mask.source.source_meta.buffer_view;
        let mut contract = contract(8, vec![], vec![mask_derived]);
        contract.textures = vec![SourceGraphTexture {
            png: native.png.clone(),
            source_meta: SourceGraphBlob {
                buffer_view: meta_index,
                sha256: meta_hash,
            },
            source_meta_sha256: meta_hash,
            is_srgb: true,
            source_mipmaps: true,
            filter_mode: -1,
            wrap: [-1; 3],
            anisotropy: -1,
            mip_bias: 0.0,
            imported_storage: None,
        }];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries: vec![DerivedTextureBinding {
                slot: 0,
                family: DerivedTextureFamily::Mask,
                record_index: 0,
            }],
        });
        assert_eq!(contract.validate_bound_slot_sources(), Ok(()));

        let divergent = ContentHash::from_bytes([0x33; 32]);
        contract.textures[0].source_meta_sha256 = divergent;
        contract.textures[0].source_meta.sha256 = divergent;
        assert_eq!(
            contract.validate_bound_slot_sources(),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Source
            ))
        );
    }

    #[test]
    fn schema_eight_version_two_admits_a_mask_slot_that_repeats_the_pinned_exr() {
        let exr = exr_source();
        let (contract, views) =
            mask_slot_fixture(DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR, &exr);
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));
        let exr_index = contract.textures[0].png.buffer_view;
        assert_eq!(views[exr_index], exr);

        let wire = serde_json::to_value(&contract).unwrap();
        assert_eq!(
            wire["derived_texture_bindings"]["schema_version"].as_u64(),
            Some(u64::from(DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR))
        );
        let reopened: SourceGraphMaterialContract = serde_json::from_value(wire).unwrap();
        assert_eq!(reopened.validate_integrity(&view_refs(&views)), Ok(()));
    }

    #[test]
    fn schema_eight_version_one_still_requires_a_png_mask_slot() {
        let (contract, views) =
            mask_slot_fixture(DERIVED_TEXTURE_BINDING_SCHEMA_VERSION, &exr_source());
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::InvalidPng)
        );
    }

    #[test]
    fn schema_eight_version_two_mask_slot_never_falls_back_to_a_png() {
        let (mut contract, mut views) = mask_slot_fixture(
            DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR,
            &exr_source(),
        );
        let png = png_source();
        let png_index = views.len();
        let png_hash = bytes_sha256(&png);
        views.push(png);
        contract.textures[0].png = SourceGraphBlob {
            buffer_view: png_index,
            sha256: png_hash,
        };
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Source
            ))
        );
    }

    #[test]
    fn schema_eight_version_two_mask_slot_repeats_exactly_the_pinned_exr() {
        let (mut contract, mut views) = mask_slot_fixture(
            DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR,
            &exr_source(),
        );
        let mut other = exr_source();
        other.push(0xAA);
        let other_index = views.len();
        let other_hash = bytes_sha256(&other);
        views.push(other);
        contract.textures[0].png = SourceGraphBlob {
            buffer_view: other_index,
            sha256: other_hash,
        };
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::DerivedTextureBinding(
                DerivedTextureBindingError::Source
            ))
        );
    }

    #[test]
    fn schema_eight_version_two_mask_exr_slot_refuses_a_corrupted_header() {
        for corrupt in [
            {
                let mut bytes = exr_source();
                bytes[0] ^= 1;
                bytes
            },
            {
                let mut bytes = exr_source();
                bytes[4] = 3;
                bytes
            },
            {
                let mut bytes = exr_source();
                bytes[8..].fill(0);
                bytes
            },
            exr_source()[..8].to_vec(),
        ] {
            let (contract, views) =
                mask_slot_fixture(DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR, &corrupt);
            assert_eq!(
                contract.validate_integrity(&view_refs(&views)),
                Err(SourceGraphContractError::InvalidMaskExrSource),
                "{corrupt:?}"
            );
        }
    }

    #[test]
    fn schema_eight_mask_exr_declaration_never_admits_native_storage() {
        let (mut views, mut native) = captured_storage_contract_tests::fixture();
        let exr = exr_source();
        let exr_index = views.len();
        let exr_hash = bytes_sha256(&exr);
        views.push(exr.clone());
        native.png = SourceGraphBlob {
            buffer_view: exr_index,
            sha256: exr_hash,
        };
        let mask_fixture = MaskFixture::with_exr_source(&exr);
        let mask_offset = views.len();
        let mut mask_derived = mask_fixture.record;
        offset_mask(&mut mask_derived, mask_offset);
        views.extend(mask_fixture.views.iter().cloned());
        let mut contract = contract(8, vec![], vec![mask_derived]);
        attach_shader(&mut contract, &mut views, ONE_TEXTURE_SHADER);
        contract.textures = vec![native];
        contract.derived_texture_bindings = Some(DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR,
            entries: vec![DerivedTextureBinding {
                slot: 0,
                family: DerivedTextureFamily::Mask,
                record_index: 0,
            }],
        });
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::InvalidPng)
        );
    }

    #[test]
    fn schemas_below_eight_never_admit_a_storage_less_slot() {
        for version in 3..=7 {
            let (mut contract, views) = bound_storage_less_fixture();
            contract.derived_textures.clear();
            contract.derived_texture_bindings = None;
            contract.state.color_write_mask = (version >= 4).then_some(15);
            contract.schema_version = version;
            assert_eq!(
                contract.validate_integrity(&view_refs(&views)),
                Err(SourceGraphContractError::Schema),
                "schema {version}"
            );
        }

        // Schema 2 keeps refusing measured native storage.
        let (mut views, native) = captured_storage_contract_tests::fixture();
        let mut contract = contract(2, vec![], vec![]);
        contract.state.color_write_mask = None;
        attach_shader(&mut contract, &mut views, ONE_TEXTURE_SHADER);
        contract.textures = vec![native];
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::Schema)
        );
    }

    #[test]
    fn schema_eight_bound_slot_with_storage_keeps_the_native_guard() {
        let (mut views, native) = captured_storage_contract_tests::fixture();
        let mut contract = contract(8, vec![], vec![]);
        attach_shader(&mut contract, &mut views, TWO_TEXTURE_SHADER);
        let pair_offset = views.len();
        let pair_fixture = PairFixture::new();
        let mut pair_derived = pair_fixture.record;
        offset_pair(&mut pair_derived, pair_offset);
        views.extend(pair_fixture.views.iter().cloned());
        contract.derived_textures = vec![pair_derived];
        contract.textures = vec![native.clone(), native];
        contract.derived_texture_bindings = Some(pair_binding(1, 0));
        assert_eq!(contract.validate_integrity(&view_refs(&views)), Ok(()));

        // A binding is transport metadata; it never weakens a captured row.
        contract.textures[1].is_srgb = true;
        assert_eq!(
            contract.validate_integrity(&view_refs(&views)),
            Err(SourceGraphContractError::ImportSettings)
        );
    }

    #[test]
    fn native_bc6h_stays_unrepresentable() {
        let (_, _, storage) = imported_storage::tests::fixture();
        let mut wire = serde_json::to_value(storage).unwrap();
        wire["format"] = "bc6h_rgb_ufloat".into();
        assert!(serde_json::from_value::<SourceGraphImportedTextureStorage>(wire).is_err());
    }
}
