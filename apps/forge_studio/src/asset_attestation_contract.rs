//! Host-owned build-pinned contract expected of Vault derived-texture attestations.
//!
//! The read-only reader in `forge_assets` never lets a sidecar choose its own
//! contract identity: every sidecar pin must equal this expectation, which is
//! compiled from the exact module bytes used by the Studio binary.
//! The `WebView` supplies neither this contract nor a module hash.
//!
//! A publication plan must therefore use [`CONTRACT_REVISION`] as
//! `contract.revision` and the same four module paths and SHA-256 pins. Until a
//! sidecar is regenerated against these bytes, admission refuses the stale
//! pins instead of admitting an older contract.

/// Stable label of the build-pinned derived-texture contract.
///
/// The label names the contract scheme; the four module SHA-256 pins identify
/// the exact compiled bytes. A publication plan has to reuse this exact string.
pub(crate) const CONTRACT_REVISION: &str = "openrpg.derived-texture-contract.v1";

/// Exact contract the native host admits Vault sidecars against.
///
/// Module pins are hashed from the files embedded at build time, so the
/// expectation cannot drift from the compiled reader without a rebuild.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn tracked_contract()
-> forge_assets::source_graph_bundle::derived_texture_attestations::VaultAttestationContract {
    use forge_assets::source_graph_bundle::derived_texture_attestations::{
        VaultAttestationContract, VaultContractModule,
    };
    let module = |path: &str, bytes: &[u8]| VaultContractModule {
        path: path.to_owned(),
        sha256: forge_core::bytes_sha256(bytes),
    };
    VaultAttestationContract {
        revision: CONTRACT_REVISION.to_owned(),
        material_schema_version:
            forge_assets::source_graph_bundle::SOURCE_GRAPH_DERIVED_TEXTURE_SCHEMA_VERSION,
        derived_texture_schema_version:
            forge_assets::source_graph_bundle::derived_texture::DERIVED_TEXTURE_SCHEMA_VERSION_V2,
        derived_mask_schema_version:
            forge_assets::source_graph_bundle::derived_mask_texture::MASK_TEXTURE_SCHEMA_VERSION,
        binding_schema_version:
            forge_assets::source_graph_bundle::DERIVED_TEXTURE_BINDING_SCHEMA_VERSION_MASK_EXR,
        derived_texture: module(
            "crates/forge_assets/src/source_graph_bundle/derived_texture.rs",
            include_bytes!(
                "../../../crates/forge_assets/src/source_graph_bundle/derived_texture.rs"
            ),
        ),
        derived_mask: module(
            "crates/forge_assets/src/source_graph_bundle/derived_mask_texture.rs",
            include_bytes!(
                "../../../crates/forge_assets/src/source_graph_bundle/derived_mask_texture.rs"
            ),
        ),
        derived_texture_bindings: module(
            "crates/forge_assets/src/source_graph_bundle/derived_texture_bindings.rs",
            include_bytes!(
                "../../../crates/forge_assets/src/source_graph_bundle/derived_texture_bindings.rs"
            ),
        ),
        source_graph_bundle: module(
            "crates/forge_assets/src/source_graph_bundle.rs",
            include_bytes!("../../../crates/forge_assets/src/source_graph_bundle.rs"),
        ),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn tracked_contract_names_the_current_reader_and_module_bytes() {
        let contract = tracked_contract();
        assert_eq!(contract.revision, CONTRACT_REVISION);
        assert_eq!(contract.material_schema_version, 8);
        assert_eq!(contract.derived_texture_schema_version, 2);
        assert_eq!(contract.derived_mask_schema_version, 1);
        assert_eq!(contract.binding_schema_version, 2);
        for module in [
            &contract.derived_texture,
            &contract.derived_mask,
            &contract.derived_texture_bindings,
            &contract.source_graph_bundle,
        ] {
            assert!(module.path.starts_with("crates/forge_assets/src/"));
            assert!(!module.path.contains('\\'));
            assert_eq!(module.sha256.to_string().len(), 64);
        }
        assert_ne!(
            contract.derived_texture.sha256,
            contract.derived_mask.sha256
        );
    }
}
