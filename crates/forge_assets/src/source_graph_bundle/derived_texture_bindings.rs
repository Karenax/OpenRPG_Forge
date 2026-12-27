//! Versioned declaration of where attested derived textures belong.
//!
//! Schema 8 may carry derived normal-pair and mask records without assigning
//! them to authored slots. This optional declaration closes that gap for the
//! transport alone: every record is linked to one explicit authored image slot
//! by family and record index. An absent declaration preserves the existing
//! unbound schema-8 wire form; schemas 2 through 7 cannot declare bindings.
//!
//! In schema 8 only, a slot named here may omit its native `imported_storage`
//! when it repeats the original source identity of the assigned record: the
//! mask's pinned `.meta`, or one normal-pair source's `.meta` together with
//! that same source's PNG. That correspondence is declared hashes over exact
//! bytes, not a native row and not a loading authorization. A slot that keeps
//! `imported_storage` is still held to the complete native capture guard.
//!
//! Declaration schema version 2 adds one bounded case: a storage-less slot
//! bound to a mask record must also repeat that record's pinned OpenEXR source
//! bytes, and its admitted source image is validated as an OpenEXR header
//! instead of a PNG. Version 1 keeps its exact previous meaning, where the
//! source image is always a PNG. No fallback exists: a version-2 mask slot is
//! never read as a PNG, and a version-1 mask slot is never read as an EXR.
//! Native `imported_storage` slots are never admitted as EXR because they keep
//! the complete native PNG guard. The mask record still decodes nothing here;
//! a valid header proves the exact declared bytes, not their content or a
//! rendered equivalence.
//!
//! The declaration is metadata only. No loader, renderer, sampler or GPU path
//! consumes it, and it neither replaces a texture's native `imported_storage`
//! nor authorizes loading, decoding or rendering. It does not establish that
//! a slot's source, sampler or shader use matches the assigned record, and it
//! decides nothing about sRGB or linear encoding: the recorded mask `.meta`
//! declares `sRGBTexture: 1` while the derived `RGBA16Float` row is linear, and
//! their render correspondence stays unqualified.
use super::derived_mask_texture::DerivedMaskTexture;
use super::derived_texture::{DerivedTexture, NormalPairSource};
use super::{
    SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION, SourceGraphContractError,
    SourceGraphMaterialContract, SourceGraphTexture,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use thiserror::Error;

/// Schema version of the binding declaration itself.
pub const DERIVED_TEXTURE_BINDING_SCHEMA_VERSION: u32 = 1;

/// Declaration schema version 2. It keeps every version-1 rule and adds one
/// bounded case: a storage-less slot bound to a mask record repeats that
/// record's pinned `OpenEXR` source bytes, so the slot's source image is
/// admitted as `OpenEXR` instead of PNG. Native storage and normal-pair slots
/// keep their version-1 PNG requirement. A further source format requires
/// another declared version; it is never inferred from the bytes.
pub const DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR: u32 = 2;

/// Versioned set of record-to-slot declarations for schema 8.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedTextureBindings {
    pub schema_version: u32,
    /// Exactly one entry per transported derived record when present.
    pub entries: Vec<DerivedTextureBinding>,
}

/// One derived record assigned to one authored material slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedTextureBinding {
    /// Zero-based index of an existing authored `textures` slot. Scene texture
    /// slots and GPU binding numbers are different domains.
    pub slot: usize,
    pub family: DerivedTextureFamily,
    /// Zero-based index in the selected family's record vector.
    pub record_index: usize,
}

/// The two derived families admitted by schema 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DerivedTextureFamily {
    NormalPair,
    Mask,
}

/// Typed refusal for a binding declaration.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum DerivedTextureBindingError {
    #[error("derived texture bindings require the material schema 8")]
    MaterialSchema,
    #[error("derived texture binding schema version is not admitted")]
    Schema,
    #[error("a derived texture binding declaration is empty")]
    Empty,
    #[error("a binding slot is not an authored texture slot")]
    Slot,
    #[error("a binding record index is outside its declared family")]
    Record,
    #[error("two bindings declare the same authored slot")]
    DuplicateSlot,
    #[error("two bindings reference the same derived record")]
    DuplicateRecord,
    #[error("a transported derived record has no binding")]
    Orphan,
    #[error("a storage-less bound slot does not repeat its record source")]
    Source,
}

impl DerivedTextureBindings {
    pub(super) fn binding_for_slot(&self, slot: usize) -> Option<&DerivedTextureBinding> {
        self.entries.iter().find(|entry| entry.slot == slot)
    }

    /// Version 2 alone declares that storage-less mask slots repeat the pinned
    /// `OpenEXR` source of their assigned record.
    pub(super) const fn admits_mask_exr_source(&self) -> bool {
        self.schema_version == DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR
    }

    pub(crate) fn validate(
        &self,
        material_schema_version: u32,
        slot_capacity: usize,
        normal_pair_records: usize,
        mask_records: usize,
    ) -> Result<(), DerivedTextureBindingError> {
        if material_schema_version != SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION {
            return Err(DerivedTextureBindingError::MaterialSchema);
        }
        if self.schema_version != DERIVED_TEXTURE_BINDING_SCHEMA_VERSION
            && self.schema_version != DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR
        {
            return Err(DerivedTextureBindingError::Schema);
        }
        if self.entries.is_empty() {
            return Err(DerivedTextureBindingError::Empty);
        }
        let mut slots = BTreeSet::new();
        let mut records = BTreeSet::new();
        for binding in &self.entries {
            if binding.slot >= slot_capacity {
                return Err(DerivedTextureBindingError::Slot);
            }
            if !slots.insert(binding.slot) {
                return Err(DerivedTextureBindingError::DuplicateSlot);
            }
            let family_records = match binding.family {
                DerivedTextureFamily::NormalPair => normal_pair_records,
                DerivedTextureFamily::Mask => mask_records,
            };
            if binding.record_index >= family_records {
                return Err(DerivedTextureBindingError::Record);
            }
            if !records.insert((binding.family, binding.record_index)) {
                return Err(DerivedTextureBindingError::DuplicateRecord);
            }
        }
        if records.len() != normal_pair_records.saturating_add(mask_records) {
            return Err(DerivedTextureBindingError::Orphan);
        }
        Ok(())
    }
}

impl SourceGraphMaterialContract {
    /// Reject binding declarations outside schema 8, duplicate destinations,
    /// duplicate records, out-of-range indices and unbound transported records.
    ///
    /// In schema 8, also admit a storage-less authored slot only when the
    /// declaration names it and its original source identity repeats the
    /// assigned record's attested source. Absence stays valid for existing
    /// schema-8 payloads and never grants a loading or rendering permission.
    pub(super) fn validate_derived_texture_bindings(&self) -> Result<(), SourceGraphContractError> {
        if let Some(bindings) = &self.derived_texture_bindings {
            bindings
                .validate(
                    self.schema_version,
                    self.textures.len(),
                    self.derived_textures.len(),
                    self.derived_mask_textures.len(),
                )
                .map_err(|error| match error {
                    DerivedTextureBindingError::MaterialSchema => SourceGraphContractError::Schema,
                    error => SourceGraphContractError::DerivedTextureBinding(error),
                })?;
        }
        if self.schema_version == SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION {
            self.validate_bound_slot_sources()?;
        }
        Ok(())
    }

    /// Schema 8 only: a slot without native storage is admitted solely when the
    /// binding declaration names that slot and the slot repeats one attested
    /// source identity of the assigned record.
    ///
    /// Only declared hashes are compared here. The enclosing integrity pass
    /// hashes every slot blob and every record blob, so a success still proves
    /// the exact bytes those hashes name. The correspondence is transport
    /// metadata: it does not make the slot native storage, does not authorize
    /// loading or sampling, decides nothing about sRGB or linear encoding, and
    /// claims no rendered equivalence between the slot and the derived record.
    /// The recorded mask `.meta` declares `sRGBTexture: 1` while the derived
    /// `RGBA16Float` rows are linear; that difference stays unqualified. A slot
    /// that declares `imported_storage` is skipped here and keeps the complete
    /// native guard.
    pub(super) fn validate_bound_slot_sources(&self) -> Result<(), SourceGraphContractError> {
        for (slot, texture) in self.textures.iter().enumerate() {
            if texture.imported_storage.is_some() {
                continue;
            }
            let bindings = self
                .derived_texture_bindings
                .as_ref()
                .ok_or(SourceGraphContractError::Schema)?;
            let binding = bindings
                .binding_for_slot(slot)
                .ok_or(SourceGraphContractError::Schema)?;
            let attested = match binding.family {
                DerivedTextureFamily::NormalPair => {
                    let record = self
                        .derived_textures
                        .get(binding.record_index)
                        .ok_or_else(missing_bound_record)?;
                    match record {
                        DerivedTexture::NormalPairRgba8(pair) => {
                            slot_matches_pair_source(&pair.source_a, texture)
                                || slot_matches_pair_source(&pair.source_b, texture)
                        }
                    }
                }
                DerivedTextureFamily::Mask => {
                    let record = self
                        .derived_mask_textures
                        .get(binding.record_index)
                        .ok_or_else(missing_bound_record)?;
                    match record {
                        DerivedMaskTexture::MaskBc6hRgba16Float(mask) => {
                            texture.source_meta_sha256 == mask.source.source_meta.sha256
                                && (!bindings.admits_mask_exr_source()
                                    || texture.png.sha256 == mask.source.exr.sha256)
                        }
                    }
                }
            };
            if !attested {
                return Err(SourceGraphContractError::DerivedTextureBinding(
                    DerivedTextureBindingError::Source,
                ));
            }
        }
        Ok(())
    }
}

/// The binding declaration is validated first, so an out-of-range record here
/// is unreachable from `validate_integrity`; keep a typed refusal regardless.
fn missing_bound_record() -> SourceGraphContractError {
    SourceGraphContractError::DerivedTextureBinding(DerivedTextureBindingError::Record)
}

/// The slot must repeat one role's original PNG and importer metadata. The
/// pair's sources are attested inputs, never a native storage row.
fn slot_matches_pair_source(source: &NormalPairSource, texture: &SourceGraphTexture) -> bool {
    texture.source_meta_sha256 == source.source_meta.sha256
        && texture.png.sha256 == source.png.sha256
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(
        slot: usize,
        family: DerivedTextureFamily,
        record_index: usize,
    ) -> DerivedTextureBinding {
        DerivedTextureBinding {
            slot,
            family,
            record_index,
        }
    }

    fn declaration(entries: Vec<DerivedTextureBinding>) -> DerivedTextureBindings {
        DerivedTextureBindings {
            schema_version: DERIVED_TEXTURE_BINDING_SCHEMA_VERSION,
            entries,
        }
    }

    fn complete() -> DerivedTextureBindings {
        declaration(vec![
            binding(0, DerivedTextureFamily::NormalPair, 0),
            binding(1, DerivedTextureFamily::Mask, 0),
        ])
    }

    #[test]
    fn binding_lookup_is_by_slot_and_ignores_declaration_order() {
        let set = declaration(vec![
            binding(1, DerivedTextureFamily::Mask, 0),
            binding(0, DerivedTextureFamily::NormalPair, 0),
        ]);
        assert_eq!(
            set.binding_for_slot(0).unwrap().family,
            DerivedTextureFamily::NormalPair
        );
        assert_eq!(
            set.binding_for_slot(1).unwrap().family,
            DerivedTextureFamily::Mask
        );
        assert!(set.binding_for_slot(2).is_none());
    }

    #[test]
    fn every_record_is_bound_to_one_distinct_authored_slot() {
        assert_eq!(complete().validate(8, 2, 1, 1), Ok(()));
        let reversed = declaration(vec![
            binding(1, DerivedTextureFamily::NormalPair, 0),
            binding(0, DerivedTextureFamily::Mask, 0),
        ]);
        assert_eq!(reversed.validate(8, 2, 1, 1), Ok(()));
    }

    #[test]
    fn older_material_schema_and_unknown_declaration_version_are_refused() {
        assert_eq!(
            complete().validate(7, 2, 1, 1),
            Err(DerivedTextureBindingError::MaterialSchema)
        );
        let mut wrong = complete();
        wrong.schema_version = 3;
        assert_eq!(
            wrong.validate(8, 2, 1, 1),
            Err(DerivedTextureBindingError::Schema)
        );
    }

    #[test]
    fn mask_exr_declaration_version_is_admitted_without_changing_version_one() {
        let mut declaration = complete();
        declaration.schema_version = DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR;
        assert_eq!(declaration.validate(8, 2, 1, 1), Ok(()));
        assert!(declaration.admits_mask_exr_source());

        let version_one = complete();
        assert_eq!(version_one.validate(8, 2, 1, 1), Ok(()));
        assert!(!version_one.admits_mask_exr_source());
    }

    #[test]
    fn empty_declaration_is_refused() {
        assert_eq!(
            declaration(vec![]).validate(8, 2, 0, 0),
            Err(DerivedTextureBindingError::Empty)
        );
    }

    #[test]
    fn slots_outside_authored_textures_are_refused() {
        assert_eq!(
            declaration(vec![binding(1, DerivedTextureFamily::NormalPair, 0)]).validate(8, 1, 1, 0),
            Err(DerivedTextureBindingError::Slot)
        );
    }

    #[test]
    fn duplicated_slots_are_refused_across_families() {
        let duplicate = declaration(vec![
            binding(0, DerivedTextureFamily::NormalPair, 0),
            binding(0, DerivedTextureFamily::Mask, 0),
        ]);
        assert_eq!(
            duplicate.validate(8, 1, 1, 1),
            Err(DerivedTextureBindingError::DuplicateSlot)
        );
    }

    #[test]
    fn record_indices_are_checked_in_their_family() {
        assert_eq!(
            declaration(vec![binding(0, DerivedTextureFamily::NormalPair, 1)]).validate(8, 1, 1, 4),
            Err(DerivedTextureBindingError::Record)
        );
        assert_eq!(
            declaration(vec![binding(0, DerivedTextureFamily::Mask, 2)]).validate(8, 1, 4, 1),
            Err(DerivedTextureBindingError::Record)
        );
    }

    #[test]
    fn duplicated_record_references_are_refused() {
        let duplicate = declaration(vec![
            binding(0, DerivedTextureFamily::NormalPair, 0),
            binding(1, DerivedTextureFamily::NormalPair, 0),
        ]);
        assert_eq!(
            duplicate.validate(8, 2, 1, 0),
            Err(DerivedTextureBindingError::DuplicateRecord)
        );
    }

    #[test]
    fn transported_records_without_a_binding_are_refused() {
        let pair_only = declaration(vec![binding(0, DerivedTextureFamily::NormalPair, 0)]);
        assert_eq!(
            pair_only.validate(8, 1, 1, 1),
            Err(DerivedTextureBindingError::Orphan)
        );
        let mask_only = declaration(vec![binding(0, DerivedTextureFamily::Mask, 0)]);
        assert_eq!(
            mask_only.validate(8, 1, 1, 1),
            Err(DerivedTextureBindingError::Orphan)
        );
    }

    #[test]
    fn wire_names_are_exact_and_unknown_fields_are_refused() {
        let value = serde_json::to_value(complete()).unwrap();
        assert_eq!(value["schema_version"].as_u64(), Some(1));
        assert_eq!(value["entries"][0]["family"], "normal_pair");
        assert_eq!(value["entries"][1]["family"], "mask");
        assert_eq!(
            serde_json::from_value::<DerivedTextureBindings>(value.clone()).unwrap(),
            complete()
        );

        let mut unknown_declaration = value.clone();
        unknown_declaration["auto_repair"] = true.into();
        assert!(serde_json::from_value::<DerivedTextureBindings>(unknown_declaration).is_err());

        let mut unknown_entry = value.clone();
        unknown_entry["entries"][0]["fallback"] = true.into();
        assert!(serde_json::from_value::<DerivedTextureBindings>(unknown_entry).is_err());

        let mut unknown_family = value;
        unknown_family["entries"][0]["family"] = "normalPair".into();
        assert!(serde_json::from_value::<DerivedTextureBindings>(unknown_family).is_err());
    }
}
