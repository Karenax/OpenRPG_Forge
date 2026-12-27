//! Reopen a saved placement's exact Vault attestation pins. The native host
//! rejects a changed pack, document, model or contract before this projection
//! is compared and transmitted to the common placement owner.
use crate::asset_library_protocol::{
    LibraryResponse, LibrarySavedAttestationRequest, VaultAttestationReport,
};
use forge_project::zone_authoring::placements::DerivedTexturePlacementPin;
use wasm_bindgen::JsValue;

async fn read(request: &LibrarySavedAttestationRequest) -> Result<VaultAttestationReport, String> {
    let arguments = js_sys::Object::new();
    let text = serde_json::to_string(request).map_err(|e| e.to_string())?;
    js_sys::Reflect::set(
        &arguments,
        &JsValue::from_str("request"),
        &JsValue::from_str(&text),
    )
    .map_err(|_| "Requête d’attestations sauvegardées illisible".to_owned())?;
    let response =
        crate::web::invoke_tauri_raw("read_asset_saved_attestations", arguments.as_ref()).await?;
    let response = response
        .as_string()
        .ok_or("Réponse d’attestations sauvegardées illisible")?;
    match serde_json::from_str::<LibraryResponse>(&response).map_err(|e| e.to_string())? {
        LibraryResponse::Attestations { attestations } => Ok(attestations),
        _ => Err("Réponse d’attestations sauvegardées inattendue".into()),
    }
}

/// Resolve one persisted pin through the native host. A divergent pin is a
/// refusal, never a fallback to the current sidecar.
pub(in crate::authoring_assets) async fn for_placement(
    pin: &DerivedTexturePlacementPin,
) -> Result<forge_engine::source_graph_placement::SourceDerivedAnchorsPayload, String> {
    let reference = &pin.reference;
    let request = LibrarySavedAttestationRequest {
        schema_version: 1,
        asset_id: pin.asset_id,
        card_id: reference.card_id.clone(),
        pack: reference.pack_id.clone(),
        pack_revision: reference.pack_revision.clone(),
        model_sha256: reference.model_sha256,
        details_sha256: reference.details_sha256,
        sidecar_sha256: reference.sidecar_sha256,
        contract_revision: reference.contract_revision.clone(),
    };
    let report = read(&request).await?;
    crate::asset_library_protocol::verify_derived_reference(reference, &report)?;
    let anchors = forge_engine::source_graph_placement::anchors_from_saved(pin)?;
    Ok(
        forge_engine::source_graph_placement::SourceDerivedAnchorsPayload {
            saved: pin.clone(),
            anchors,
        },
    )
}

/// Concise, path-free summary for the placement inspector.
pub(in crate::authoring_assets) fn summary(pin: &DerivedTexturePlacementPin) -> String {
    let reference = &pin.reference;
    let count = reference.entries.len();
    let anchors = if count == 1 {
        "1 ancre attestée".to_owned()
    } else {
        format!("{count} ancres attestées")
    };
    format!(
        "{anchors} · pack {} · révision {}",
        reference.pack_id, reference.pack_revision
    )
}
