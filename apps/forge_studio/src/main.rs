#![deny(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use forge_studio_frontend::{StudioCommand, StudioResponse, decode_tauri_wire, encode_tauri_wire};
use forge_world::embedded_gate0_proof_document;
use std::sync::{Mutex, OnceLock};
use tauri::Manager;
mod aurora_import;
mod native_assistant;
mod native_atelier;
mod native_draft_recovery;
mod native_game;
mod native_local_quest_repair;
mod native_mcp;
mod native_module_resources;
mod native_module_upload;
mod native_recent_projects;
mod native_reconciliation;
mod native_vulkan;
mod native_webview;

#[tauri::command]
async fn manage_assistant_profiles(
    request: String,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    if window.label() != "main" || request.len() > 32 * 1024 {
        return Err(
            "Profils IA réservés à la fenêtre principale ; requête limitée à 32 Kio.".into(),
        );
    }
    let request: native_assistant::ProfileRequest =
        serde_json::from_str(&request).map_err(|_| "Réglages du profil IA invalides.")?;
    if matches!(
        request,
        native_assistant::ProfileRequest::Activate { .. }
            | native_assistant::ProfileRequest::Test { .. }
            | native_assistant::ProfileRequest::TestLocal { .. }
    ) && native_game::native_game_running()?
    {
        return Err("Fermer le jeu séparé avant de changer de fournisseur.".into());
    }
    tauri::async_runtime::spawn_blocking(move || native_assistant::profiles(request))
        .await
        .map_err(|_| "Opération interrompue ; relire les profils avant de réessayer.".to_owned())?
}

static AUTHORING_HOST: OnceLock<
    Mutex<Result<forge_project::authoring::host::AuthoringHost, String>>,
> = OnceLock::new();

#[tauri::command]
async fn search_assistant_assets(
    request: String,
    window: tauri::WebviewWindow,
) -> Result<forge_studio_frontend::assistant_asset_protocol::AssetSearchPage, String> {
    if window.label() != "main" || request.len() > 4096 {
        return Err("Ouvrir la recherche de l’assistant dans la fenêtre principale ; requête limitée à 4 Kio.".into());
    }
    let query: forge_studio_frontend::assistant_asset_protocol::AssetQuery =
        serde_json::from_str(&request).map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        with_asset_library(|library| {
            forge_studio_frontend::assistant_assets_native::search(library, &query)
        })
    })
    .await
    .map_err(|_| "Recherche interrompue ; relancer la recherche.".to_owned())?
}

#[tauri::command]
async fn execute_mcp(
    request: String,
    window: tauri::WebviewWindow,
) -> Result<forge_studio_frontend::mcp_protocol::McpView, String> {
    use forge_studio_frontend::mcp_protocol::McpRequest;
    if window.label() != "main" || request.len() > 32 * 1024 {
        return Err(
            "Confirmation MCP réservée à la fenêtre principale ; requête limitée à 32 Kio.".into(),
        );
    }
    let request: McpRequest = serde_json::from_str(&request).map_err(|error| error.to_string())?;
    if !matches!(request, McpRequest::Status | McpRequest::Revoke)
        && native_game::native_game_running()?
    {
        return Err("Fermer le jeu avant de modifier le périmètre MCP.".into());
    }
    tauri::async_runtime::spawn_blocking(move || native_mcp::execute(request))
        .await
        .map_err(|_| "Opération MCP interrompue ; actualiser son état.".to_owned())?
}

#[tauri::command]
async fn execute_assistant(
    request: String,
    window: tauri::WebviewWindow,
) -> Result<forge_studio_frontend::assistant_protocol::AssistantView, String> {
    if window.label() != "main" {
        return Err(
            "Les confirmations de l'assistant appartiennent à la fenêtre principale.".into(),
        );
    }
    if request.len() > 32 * 1024 {
        return Err("Requête d'assistant trop volumineuse.".into());
    }
    let request: forge_studio_frontend::assistant_protocol::AssistantRequest =
        serde_json::from_str(&request).map_err(|error| error.to_string())?;
    if !matches!(
        request,
        forge_studio_frontend::assistant_protocol::AssistantRequest::Configuration
            | forge_studio_frontend::assistant_protocol::AssistantRequest::Inspect { .. }
            | forge_studio_frontend::assistant_protocol::AssistantRequest::Cancel { .. }
    ) && native_game::native_game_running()?
    {
        return Err("Fermer le jeu séparé avant d'utiliser l'assistant.".into());
    }
    tauri::async_runtime::spawn_blocking(move || native_assistant::execute(request))
        .await
        .map_err(|_| {
            "Opération d'assistant interrompue ; relire le même job avant toute reprise.".to_owned()
        })?
}

fn with_asset_imports<T>(
    operation: impl FnOnce(
        &forge_studio_frontend::asset_import_native::AssetImportStore,
    ) -> Result<T, String>,
) -> Result<T, String> {
    use forge_studio_frontend::asset_import_native::AssetImportStore;
    static IMPORTS: OnceLock<Mutex<Result<AssetImportStore, String>>> = OnceLock::new();
    let store = IMPORTS.get_or_init(|| {
        Mutex::new(
            forge_studio_frontend::launch_configuration::authoring_root()
                .and_then(|root| {
                    root.ok_or_else(|| {
                        "Configurez un espace utilisateur pour importer des assets.".to_owned()
                    })
                })
                .and_then(|root| AssetImportStore::new(&root.join("asset-imports"))),
        )
    });
    let guard = store
        .lock()
        .map_err(|_| "Bibliothèque d’imports temporairement indisponible".to_owned())?;
    operation(guard.as_ref().map_err(Clone::clone)?)
}

/// Typed raw uploads carry bytes and identities, never client filesystem paths.
#[tauri::command]
async fn execute_asset_import(
    request: tauri::ipc::Request<'_>,
) -> Result<tauri::ipc::Response, String> {
    use forge_studio_frontend::asset_import_protocol::{decode_request, encode_response};
    let decoded = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => decode_request(bytes)?,
        tauri::ipc::InvokeBody::Json(_) => return Err("Transfert binaire d’import attendu".into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let response = with_asset_imports(|store| store.execute(decoded))?;
        encode_response(&response).map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|error| format!("Import interrompu : {error}"))?
}

/// Read-only adapter: the `WebView` supplies IDs and filters, never filesystem paths.
#[tauri::command]
async fn read_asset_library(request: String) -> Result<String, String> {
    if request.len() > 8192 {
        return Err("Requête de bibliothèque trop volumineuse".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use forge_studio_frontend::asset_library_protocol::LibraryRequest;
        let request: LibraryRequest = serde_json::from_str(&request).map_err(|e| e.to_string())?;
        match &request {
            LibraryRequest::Model { .. } | LibraryRequest::ModelReference { .. } => {
                return Err("Utiliser le transfert binaire des modèles".into());
            }
            LibraryRequest::Attestations { .. } => {
                return Err("Utiliser la commande d’attestations".into());
            }
            _ => {}
        }
        let response = execute_library_request(request)?;
        serde_json::to_string(&response).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Lecture interrompue : {e}"))?
}

fn execute_library_request(
    request: forge_studio_frontend::asset_library_protocol::LibraryRequest,
) -> Result<forge_studio_frontend::asset_library_protocol::LibraryResponse, String> {
    with_asset_library(|library| library.execute(request))
}

fn with_asset_library<T>(
    operation: impl FnOnce(
        &mut forge_studio_frontend::asset_library_native::Library,
    ) -> Result<T, String>,
) -> Result<T, String> {
    use forge_studio_frontend::asset_library_native::Library;
    static LIBRARY: OnceLock<Mutex<Result<Library, String>>> = OnceLock::new();
    let library = LIBRARY.get_or_init(|| Mutex::new(
            forge_studio_frontend::launch_configuration::asset_vault()
                .and_then(|root| root.ok_or_else(|| "Configurez asset_vault dans forge-studio.local.json pour ouvrir votre bibliothèque locale.".to_owned()))
                .and_then(|vault| {
                    let mut library = Library::with_previous_root(&vault.root, vault.previous_root)?;
                    if let Ok(Some(workspace)) = forge_studio_frontend::launch_configuration::authoring_root() {
                        library.enable_semantic_search(&workspace);
                    }
                    Ok(library)
                })
        ));
    let mut guard = library
        .lock()
        .map_err(|_| "Bibliothèque temporairement indisponible".to_owned())?;
    operation(guard.as_mut().map_err(|e| e.clone())?)
}

#[tauri::command]
async fn read_asset_physics(request: String) -> Result<tauri::ipc::Response, String> {
    if request.len() > 8192 {
        return Err("Requête physique trop volumineuse".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use forge_studio_frontend::asset_library_protocol::PhysicsReadRequest;
        let request: PhysicsReadRequest =
            serde_json::from_str(&request).map_err(|e| e.to_string())?;
        with_asset_library(|library| match request {
            PhysicsReadRequest::Current(request) => library.read_physics_package(request),
            PhysicsReadRequest::Saved(request) => library.read_saved_physics_package(&request),
        })
        .map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| format!("Lecture physique interrompue : {e}"))?
}

/// Raw IPC avoids expanding a GLB into a JSON array of decimal bytes.
#[tauri::command]
async fn read_asset_particles(request: String) -> Result<tauri::ipc::Response, String> {
    if request.len() > 8192 {
        return Err("Requête d’effet trop volumineuse".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let request: forge_studio_frontend::asset_library_protocol::ParticleReadRequest =
            serde_json::from_str(&request).map_err(|e| e.to_string())?;
        with_asset_library(|library| match request {
            forge_studio_frontend::asset_library_protocol::ParticleReadRequest::Current(
                request,
            ) => library.read_particle_package(request),
            forge_studio_frontend::asset_library_protocol::ParticleReadRequest::Saved(request) => {
                library.read_saved_particle_package(&request)
            }
        })
        .map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| format!("Lecture d’effet interrompue : {e}"))?
}

/// Read-only projection of the pinned Vault attestation sidecar. The `WebView`
/// supplies catalog identities and the displayed page revision, never a path,
/// a registry SHA or a module hash.
#[tauri::command]
async fn read_asset_attestations(request: String) -> Result<String, String> {
    if request.len() > 8192 {
        return Err("Requête d’attestations trop volumineuse".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use forge_studio_frontend::asset_library_protocol::{
            LibraryAttestationRequest, LibraryRequest,
        };
        let request: LibraryAttestationRequest =
            serde_json::from_str(&request).map_err(|e| e.to_string())?;
        if request.schema_version != 1 {
            return Err("Version de requête d’attestations invalide".into());
        }
        let response = execute_library_request(LibraryRequest::Attestations {
            pack: request.pack,
            id: request.id,
            revision: request.revision,
        })?;
        serde_json::to_string(&response).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Lecture d’attestations interrompue : {e}"))?
}

/// Reopen the exact attestation pins of a saved placement. The `WebView` never
/// supplies a path, a registry SHA or a module hash; a changed pack, document,
/// model or contract is refused by the native host.
#[tauri::command]
async fn read_asset_saved_attestations(request: String) -> Result<String, String> {
    if request.len() > 8192 {
        return Err("Requête d’attestations sauvegardées trop volumineuse".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use forge_studio_frontend::asset_library_protocol::{
            LibraryRequest, LibrarySavedAttestationRequest,
        };
        let request: LibrarySavedAttestationRequest =
            serde_json::from_str(&request).map_err(|e| e.to_string())?;
        if request.schema_version != 1 {
            return Err("Version de requête d’attestations sauvegardées invalide".into());
        }
        let response = execute_library_request(LibraryRequest::SavedAttestations {
            asset_id: request.asset_id,
            card_id: request.card_id,
            pack: request.pack,
            pack_revision: request.pack_revision,
            model_sha256: request.model_sha256,
            details_sha256: request.details_sha256,
            sidecar_sha256: request.sidecar_sha256,
            contract_revision: request.contract_revision,
        })?;
        serde_json::to_string(&response).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Lecture d’attestations sauvegardées interrompue : {e}"))?
}

/// Raw IPC avoids expanding a GLB into a JSON array of decimal bytes.
#[tauri::command]
async fn read_asset_model(request: String) -> Result<tauri::ipc::Response, String> {
    if request.len() > 8192 {
        return Err("Requête de modèle trop volumineuse".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        use forge_studio_frontend::asset_library_protocol::{
            LibraryRequest, LibraryResponse, ModelReadRequest,
        };
        let request: ModelReadRequest =
            serde_json::from_str(&request).map_err(|e| e.to_string())?;
        let wire = match request {
            ModelReadRequest::Vault(request) => {
                if !matches!(
                    request,
                    LibraryRequest::Model { .. } | LibraryRequest::ModelReference { .. }
                ) {
                    return Err("Requête de modèle attendue".into());
                }
                let LibraryResponse::Model { model } = execute_library_request(request)? else {
                    return Err("Réponse de modèle inattendue".into());
                };
                forge_studio_frontend::asset_library_model_wire::encode(model)?
            }
            ModelReadRequest::Module(request) => execute_module_model_request(&request)?,
        };
        Ok(tauri::ipc::Response::new(wire))
    })
    .await
    .map_err(|e| format!("Lecture interrompue : {e}"))?
}

fn execute_module_model_request(
    request: &forge_studio_frontend::asset_library_protocol::ModuleModelRequest,
) -> Result<Vec<u8>, String> {
    use forge_studio_frontend::asset_library_protocol::{ModuleModelReply, ModuleModelRequest};
    use forge_studio_frontend::module_asset_native::{ModuleAssetResolver, ModuleModelError};
    static RESOLVER: OnceLock<Result<Option<ModuleAssetResolver>, ModuleModelError>> =
        OnceLock::new();
    let ModuleModelRequest::ModuleModelReference {
        schema_version,
        asset_id,
        sha256,
    } = request;
    if *schema_version != 2 {
        return Err("Version de requête de modèle du module invalide".into());
    }
    let (asset_id, sha256) = (*asset_id, *sha256);
    if let Some(root) = forge_studio_frontend::launch_configuration::authoring_root()? {
        match with_asset_imports(|store| store.lookup_model(asset_id, sha256)) {
            Ok(Some(file)) => {
                if file.kind != forge_assets::governed_import::GovernedAssetKind::Mesh {
                    return Err("Cet asset importé n’est pas un modèle 3D".into());
                }
                let reply = ModuleModelReply::Model(
                    forge_studio_frontend::asset_library_protocol::ModuleModel {
                        asset_id,
                        sha256,
                        catalog_sha256: file.catalog_sha256,
                        collision: None,
                        bytes: file.upload.bytes,
                    },
                );
                return forge_studio_frontend::asset_library_model_wire::encode_module(reply);
            }
            unresolved => {
                if let Some(model) =
                    native_module_resources::read_historical_model(&root, asset_id, sha256)?
                {
                    return forge_studio_frontend::asset_library_model_wire::encode_module(
                        ModuleModelReply::Model(model),
                    );
                }
                let _ = unresolved?;
            }
        }
    }
    let resolver = RESOLVER
        .get_or_init(ModuleAssetResolver::from_environment)
        .as_ref()
        .map_err(ToString::to_string)?;
    let reply = match resolver {
        None => ModuleModelReply::Missing { asset_id, sha256 },
        Some(resolver) => match resolver.resolve(asset_id, sha256) {
            Ok(model) => ModuleModelReply::Model(model),
            Err(ModuleModelError::Missing(_)) => ModuleModelReply::Missing { asset_id, sha256 },
            Err(error) => return Err(error.to_string()),
        },
    };
    forge_studio_frontend::asset_library_model_wire::encode_module(reply)
}

fn with_authoring_host<T>(
    operation: impl FnOnce(&mut forge_project::authoring::host::AuthoringHost) -> Result<T, String>,
) -> Result<T, String> {
    let host = AUTHORING_HOST.get_or_init(|| Mutex::new(
        forge_studio_frontend::launch_configuration::authoring_root()
            .and_then(|root| root.ok_or_else(|| "Configurez authoring_root dans forge-studio.local.json pour ouvrir vos modules.".to_owned()))
            .and_then(|root| forge_project::authoring::host::AuthoringHost::new(std::path::Path::new(&root)))
            .map(|host| host.with_zone_validator(validate_studio_zone))
    ));
    host.lock()
        .map_err(|_| "authoring session unavailable after internal error".to_owned())
        .and_then(|mut guard| {
            guard
                .as_mut()
                .map_err(|error| error.clone())
                .and_then(operation)
        })
}

mod native_game_export;
mod native_module_export;

#[tauri::command]
async fn import_module_package(
    request: tauri::ipc::Request<'_>,
    window: tauri::WebviewWindow,
) -> Result<serde_json::Value, String> {
    use forge_studio_frontend::module_import_protocol::{Control, OFFSET_HEADER, UPLOAD_HEADER};
    use tauri::ipc::InvokeBody;

    let label = window.label();
    let bytes = {
        let mut uploads = native_module_upload::UPLOAD
            .lock()
            .map_err(|_| "Import interrompu.")?;
        match request.body() {
            InvokeBody::Json(control) => {
                match serde_json::from_value(control.clone()).map_err(|error| error.to_string())? {
                    Control::Start { bytes } => return Ok(uploads.start(label, bytes)?.into()),
                    Control::Cancel { upload } => {
                        uploads.cancel(label, upload);
                        return Ok(serde_json::Value::Null);
                    }
                    Control::Finish { upload } => uploads.finish(label, upload)?,
                }
            }
            InvokeBody::Raw(chunk) => {
                let header = |name| {
                    request
                        .headers()
                        .get(name)
                        .and_then(|value| value.to_str().ok())
                };
                if !request.headers().contains_key(UPLOAD_HEADER)
                    && !request.headers().contains_key(OFFSET_HEADER)
                {
                    // Preserve the original one-message import within its IPC budget.
                    if chunk.is_empty() || chunk.len() > 256 * 1024 * 1024 {
                        return Err(
                            "Le transfert direct accepte un fichier .orpmod de 256 Mio maximum."
                                .into(),
                        );
                    }
                    chunk.clone()
                } else {
                    let upload = header(UPLOAD_HEADER)
                        .and_then(|value| value.parse().ok())
                        .ok_or("Identifiant d’import invalide.")?;
                    let offset = header(OFFSET_HEADER)
                        .and_then(|value| value.parse().ok())
                        .ok_or("Position de la partie du fichier invalide.")?;
                    uploads.append(label, upload, offset, chunk)?;
                    return Ok(serde_json::Value::Null);
                }
            }
        }
    };
    tauri::async_runtime::spawn_blocking(move || {
        let audit = studio_human_audit()?;
        with_authoring_host(|host| {
            host.import_native_module(|root, workspace| {
                forge_studio_frontend::module_workspace_bootstrap::import_module_into_workspace(
                    root, workspace, bytes, audit,
                )
            })
        })
    })
    .await
    .map_err(|error| format!("Import interrompu ({error})"))?
    .and_then(|state| serde_json::to_value(state).map_err(|error| error.to_string()))
}

#[tauri::command]
async fn export_module(
    request: String,
    operation: Option<u32>,
) -> Result<forge_studio_frontend::module_export_protocol::ModuleExportResult, String> {
    if request.len() > 64 * 1024 {
        return Err("Requête d’export trop volumineuse".into());
    }
    let attempt = forge_studio_frontend::game_export_native::ExportAttempt::begin(operation)?;
    tauri::async_runtime::spawn_blocking(move || {
        let request = serde_json::from_str(&request).map_err(|e| e.to_string())?;
        native_module_export::execute(request, attempt)
    })
    .await
    .map_err(|e| format!("Export interrompu : {e}"))?
}

#[tauri::command]
async fn preview_interface(request: String) -> Result<tauri::ipc::Response, String> {
    if request.len() > 8 * 1024 * 1024 {
        return Err("La disposition à prévisualiser est trop volumineuse.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        native_game_export::preview_interface(&request).map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|error| format!("Aperçu interrompu : {error}"))?
}

#[tauri::command]
async fn export_game(
    request: String,
    operation: Option<u32>,
) -> Result<forge_studio_frontend::game_export_protocol::GameExportResult, String> {
    if request.len() > 64 * 1024 {
        return Err("Requête d’export trop volumineuse".into());
    }
    let attempt = forge_studio_frontend::game_export_native::ExportAttempt::begin(operation)?;
    tauri::async_runtime::spawn_blocking(move || {
        let request = serde_json::from_str(&request).map_err(|error| error.to_string())?;
        native_game_export::execute(&request, attempt)
    })
    .await
    .map_err(|error| format!("Export interrompu : {error}"))?
}

#[tauri::command]
fn cancel_export(operation: u32) -> Result<bool, String> {
    forge_studio_frontend::game_export_native::ExportAttempt::cancel(operation)
}

fn validate_studio_zone(
    head: &forge_project::zone_authoring::ZoneAuthoringHead,
) -> Result<(), String> {
    forge_world::promotion_preflight::validate_origins(head)?;
    let bindings = head
        .corrections
        .gameplay_visuals
        .as_deref()
        .unwrap_or_default();
    let audio = head
        .corrections
        .gameplay
        .as_deref()
        .into_iter()
        .flat_map(forge_gameplay::GameplayDocument::sound_pins)
        .collect::<std::collections::BTreeSet<_>>();
    if bindings.is_empty() && audio.is_empty() {
        return Ok(());
    }
    with_asset_imports(|store| {
        let mut budget = forge_gameplay::MAX_ZONE_SOUND_BYTES;
        let mut used = std::collections::BTreeSet::new();
        for pin in &audio {
            let file = store.read(
                pin.asset_id,
                pin.sha256,
                forge_studio_frontend::asset_import_protocol::ImportReadRole::Payload,
            )?;
            if file.kind != forge_assets::governed_import::GovernedAssetKind::Audio {
                return Err("La piste choisie ne correspond pas à un enregistrement audio.".into());
            }
            if file.upload.bytes.len() > forge_gameplay::MAX_SOUND_CLIP_BYTES {
                return Err("La piste dépasse 32 Mio.".into());
            }
            if used.insert(pin.sha256) {
                budget = budget
                    .checked_sub(file.upload.bytes.len())
                    .ok_or("Les pistes de la zone dépassent 128 Mio.")?;
            }
        }
        forge_studio_frontend::gameplay_visual_native::verify_models(bindings, |id, pin| {
            store.lookup_model(id, pin)
        })
    })
}

fn execute_authoring(request: forge_project::authoring::AuthoringRequest) -> StudioResponse {
    if let Err(reason) = forge_studio_frontend::validate_authoring_mode(&request) {
        return StudioResponse::Rejected { reason };
    }
    native_reconciliation::clear();
    // The automatic inspection at startup is a valid read on the welcome screen.
    // A configured but inaccessible project still goes through the normal error path.
    if matches!(
        &request,
        forge_project::authoring::AuthoringRequest::Inspect
    ) && AUTHORING_HOST.get().is_none()
        && matches!(
            forge_studio_frontend::launch_configuration::authoring_root(),
            Ok(None)
        )
    {
        return StudioResponse::Authoring {
            state: Box::default(),
        };
    }
    let result = if request.uses_audit_context() {
        studio_human_audit()
            .and_then(|audit| with_authoring_host(|host| host.execute_with_audit(request, audit)))
    } else {
        with_authoring_host(|host| host.execute(request))
    };
    match result {
        Ok(state) => StudioResponse::Authoring {
            state: Box::new(state),
        },
        Err(reason) if reason == "unsaved edits: save before closing" => StudioResponse::Rejected {
            reason:
                "Des retouches ne sont pas sauvegardées. Sauvegardez la carte avant de la fermer."
                    .into(),
        },
        Err(reason) => StudioResponse::Rejected { reason },
    }
}

/// Native adapter ownership of local identity and clock. Neither value is read
/// by the project domain; test and automation callers can inject an AI stamp
/// directly through `AuthoringHost::execute_with_audit` instead.
fn studio_human_audit() -> Result<forge_project::audit::AuditStamp, String> {
    let subject = std::env::var("FORGE_AUTHOR_SUBJECT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            std::env::var("USERNAME")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| "studio-local-user".to_owned());
    studio_human_audit_at(subject, utc_now_rfc3339()?)
}

fn studio_human_audit_at(
    subject: impl Into<String>,
    recorded_at_utc: impl Into<String>,
) -> Result<forge_project::audit::AuditStamp, String> {
    forge_project::audit::AuditStamp::human(subject, recorded_at_utc)
}

fn utc_now_rfc3339() -> Result<String, String> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "Horloge système antérieure à l'époque Unix".to_owned())?
        .as_secs();
    let days = i64::try_from(seconds / 86_400)
        .map_err(|_| "Horloge système hors limite du calendrier d'audit".to_owned())?;
    let time = seconds % 86_400;
    let (year, month, day) = civil_from_days(days)?;
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3_600,
        (time % 3_600) / 60,
        time % 60
    ))
}

fn civil_from_days(days: i64) -> Result<(i64, u32, u32), String> {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let month = u32::try_from(month)
        .map_err(|_| "Mois UTC hors limite du calendrier d'audit".to_owned())?;
    let day =
        u32::try_from(day).map_err(|_| "Jour UTC hors limite du calendrier d'audit".to_owned())?;
    Ok((year + i64::from(month <= 2), month, day))
}

#[tauri::command]
async fn read_module_resources(
    request: String,
    window: tauri::WebviewWindow,
) -> Result<tauri::ipc::Response, String> {
    use forge_studio_frontend::module_resources_protocol::{Reply, Request};
    if window.label() != "main" || request.len() > 8192 {
        return Err("Lecture des ressources du module refusée".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let request: Request = decode_tauri_wire(&request)?;
        let reply = native_module_resources::execute(request)?;
        let bytes = match reply {
            Reply::Resource { chunk } => chunk.into_wire()?,
            description @ Reply::Description { .. } => {
                encode_tauri_wire(&description)?.into_bytes()
            }
        };
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|error| format!("Lecture des ressources du module interrompue : {error}"))?
}

fn decode_studio_command(wire: &str) -> Result<StudioCommand, String> {
    // Authoring documents can use the full zone size plus JSON escaping and
    // command metadata. Large binary files have dedicated import commands.
    const LIMIT: usize = 2 * forge_project::zone_authoring::MAX_ZONE_HEAD_BYTES;
    if wire.len() > LIMIT {
        return Err("Commande trop volumineuse. Importez les fichiers depuis le Studio.".into());
    }
    decode_tauri_wire(wire)
}

#[tauri::command]
async fn execute_studio_command(
    command: String,
    window: tauri::WebviewWindow,
) -> Result<String, String> {
    let command = match decode_studio_command(&command) {
        Ok(command) => command,
        Err(reason) => return encode_tauri_wire(&StudioResponse::Rejected { reason }),
    };
    if let StudioCommand::Atelier { request } = command {
        return encode_tauri_wire(
            &native_atelier::execute(&window, *request)
                .unwrap_or_else(|reason| StudioResponse::Rejected { reason }),
        );
    }
    if window.label() != "main" {
        return encode_tauri_wire(&StudioResponse::Rejected {
            reason: "L’atelier secondaire ne peut pas modifier directement les documents".into(),
        });
    }
    if let StudioCommand::CloseWindow { discard_unsaved } = command {
        return finish_window_close(&window, discard_unsaved);
    }
    let response =
        tauri::async_runtime::spawn_blocking(move || execute_studio_command_sync(command))
            .await
            .unwrap_or_else(|error| StudioResponse::Rejected {
                reason: format!("Commande native interrompue : {error}"),
            });
    encode_tauri_wire(&response)
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri commands deserialize request payloads into owned Rust values"
)]
fn execute_studio_command_sync(command: StudioCommand) -> StudioResponse {
    let document = embedded_gate0_proof_document().expect("embedded Gate 0 JSON must remain valid");
    match command {
        StudioCommand::ReviewAssetSubstitution {
            selection,
            original,
            candidate,
            minimum_width_m,
            scale,
        } => review_asset_substitution(selection, &original, &candidate, minimum_width_m, scale),
        StudioCommand::LocalQuestRepair { request } => native_local_quest_repair::execute(*request)
            .map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |reply| StudioResponse::LocalQuestRepair {
                    reply: Box::new(reply),
                },
            ),
        StudioCommand::RecentProjects { request } => native_recent_projects::execute(*request)
            .map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |reply| StudioResponse::RecentProjects {
                    reply: Box::new(reply),
                },
            ),
        StudioCommand::DraftRecovery { request } => native_draft_recovery::execute(*request)
            .map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |reply| StudioResponse::DraftRecovery {
                    reply: Box::new(reply),
                },
            ),
        StudioCommand::ModuleResources { request } => native_module_resources::execute(*request)
            .map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |reply| StudioResponse::ModuleResources {
                    reply: Box::new(reply),
                },
            ),
        StudioCommand::ReadVegetationSource {
            expected_head,
            block_index,
            offset,
        } => with_authoring_host(|host| {
            host.read_vegetation_source(expected_head, block_index, offset)
        })
        .map_or_else(
            |reason| StudioResponse::Rejected { reason },
            |chunk| StudioResponse::VegetationSource { chunk },
        ),
        StudioCommand::ReadTerrainSource {
            expected_document,
            offset,
        } => with_authoring_host(|host| host.read_terrain_source(expected_document, offset))
            .map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |chunk| StudioResponse::TerrainSource { chunk },
            ),
        StudioCommand::Atelier { .. } => StudioResponse::Rejected {
            reason: "L’atelier nécessite la fenêtre native courante".into(),
        },
        StudioCommand::CloseWindow { .. } => StudioResponse::Rejected {
            reason: "La fermeture nécessite la fenêtre native courante".into(),
        },
        StudioCommand::Reconciliation { query } => native_reconciliation::query(&query)
            .map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |page| StudioResponse::Reconciliation {
                    page: Box::new(page),
                },
            ),
        StudioCommand::Authoring { request } => execute_authoring(*request),
        StudioCommand::GameSave { request } => {
            with_authoring_host(|host| host.execute_game_save(*request)).map_or_else(
                |reason| StudioResponse::Rejected { reason },
                |state| StudioResponse::GameSave {
                    state: Box::new(state),
                },
            )
        }
        StudioCommand::Workspace { request } => execute_workspace_command(request),
        StudioCommand::SelectEntity { entity_id }
            if document
                .entities
                .iter()
                .any(|entity| entity.id == entity_id) =>
        {
            StudioResponse::SelectionAccepted { entity_id }
        }
        StudioCommand::SelectEntity { entity_id } => StudioResponse::Rejected {
            reason: format!("entity {entity_id} is not present in the shared scene document"),
        },
        StudioCommand::SceneSummary => StudioResponse::SceneSummary {
            source_hash: document
                .content_hash()
                .expect("validated embedded Gate 0 document must be hashable")
                .to_string(),
            entity_count: document.entities.len(),
        },
    }
}

fn execute_workspace_command(
    request: Box<forge_project::authoring::workspace::WorkspaceHostRequest>,
) -> StudioResponse {
    native_reconciliation::clear();
    let result = if request.persists_audit_receipt() {
        studio_human_audit().and_then(|audit| {
            with_authoring_host(|host| host.execute_workspace_with_audit(*request, audit))
        })
    } else {
        with_authoring_host(|host| host.execute_workspace(*request))
    };
    match result {
        Ok(state) => StudioResponse::Workspace {
            state: Box::new(state),
        },
        Err(reason) => StudioResponse::Rejected { reason },
    }
}

fn review_asset_substitution(
    mut selection: forge_studio_frontend::assistant_asset_protocol::AssetSelection,
    original: &str,
    candidate: &str,
    minimum_width_m: f64,
    scale: f64,
) -> StudioResponse {
    if original == candidate
        || !selection.ids.iter().any(|id| id == original)
        || !selection.ids.iter().any(|id| id == candidate)
    {
        StudioResponse::Rejected {
            reason: "Choisissez deux modèles distincts dans la sélection.".into(),
        }
    } else {
        selection.allow_placement = true;
        with_asset_library(|library| {
            let catalog =
                forge_studio_frontend::assistant_assets_native::resolve(library, &selection)?;
            catalog.catalog_for(&selection)?.review_substitution(
                selection.revision,
                forge_studio_frontend::asset_library_protocol::vault_asset_id(original),
                forge_studio_frontend::asset_library_protocol::vault_asset_id(candidate),
                minimum_width_m,
                scale,
            )
        })
        .map_or_else(
            |reason| StudioResponse::Rejected { reason },
            |review| StudioResponse::AssetSubstitution {
                review: Box::new(review),
            },
        )
    }
}

fn main() -> Result<(), String> {
    let mut context = tauri::generate_context!();
    let data_directory = native_webview::data_directory()?;
    #[cfg(windows)]
    if let Some(adapter) = native_webview::test_adapter()? {
        for window in &mut context.config_mut().app.windows {
            window.additional_browser_args = Some(adapter.clone());
        }
    }
    let windows = native_webview::defer_windows(
        &mut context.config_mut().app.windows,
        data_directory.is_some(),
    );
    tauri::Builder::default()
        .setup(move |app| {
            native_module_export::initialize_resources(app.handle().clone())
                .map_err(std::io::Error::other)?;
            native_mcp::start_if_requested(app.handle().clone()).map_err(std::io::Error::other)?;
            if let Some(directory) = &data_directory {
                for window in &windows {
                    tauri::WebviewWindowBuilder::from_config(app, window)?
                        .data_directory(directory.clone())
                        .build()?;
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
                && native_vulkan::request_return()
            {
                api.prevent_close();
                return;
            }
            if window.label() == native_atelier::LABEL
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                if let Some(webview) = window.get_webview_window(native_atelier::LABEL)
                    && let Err(error) = webview
                        .eval("window.dispatchEvent(new Event('forge-atelier-close-requested'))")
                {
                    eprintln!("Rapatriement indisponible : {error}");
                }
                return;
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if let Ok(mut uploads) = native_module_upload::UPLOAD.lock() {
                    uploads.discard_window(window.label());
                }
                if window.label() == native_atelier::LABEL {
                    native_atelier::closed();
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && let Some(webview) = window.get_webview_window(window.label())
                && webview
                    .url()
                    .is_ok_and(|url| url.query_pairs().any(|(k, v)| k == "authoring" && v == "1"))
            {
                // A clean native document can still have an unaccepted frontend draft.
                api.prevent_close();
                if let Err(error) =
                    webview.eval("window.dispatchEvent(new Event('forge-close-requested'))")
                {
                    eprintln!("Confirmation de fermeture indisponible : {error}");
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            search_assistant_assets,
            execute_mcp,
            execute_assistant,
            manage_assistant_profiles,
            execute_studio_command,
            read_module_resources,
            execute_asset_import,
            import_module_package,
            export_module,
            export_game,
            preview_interface,
            cancel_export,
            aurora_import::run_aurora_gameplay,
            read_asset_library,
            read_asset_model,
            read_asset_physics,
            read_asset_particles,
            read_asset_attestations,
            read_asset_saved_attestations,
            native_vulkan::edit_vulkan,
            native_game::launch_native_game,
            native_game::launch_exported_module,
            native_game::native_game_running,
            native_game::native_game_diagnostics
        ])
        .run(context)
        .map_err(|error| format!("Lancement du Studio impossible : {error}"))
}

fn finish_window_close(
    window: &tauri::WebviewWindow,
    discard_unsaved: bool,
) -> Result<String, String> {
    let result = match AUTHORING_HOST.get() {
        Some(host) => match host.lock() {
            Ok(mut host) => match host.as_mut() {
                Ok(host) => {
                    let inspected =
                        host.execute(forge_project::authoring::AuthoringRequest::Inspect);
                    close_window_when_authorized(
                        inspected.as_ref().ok().map(|state| state.dirty),
                        discard_unsaved,
                        || destroy_confirmed_windows(window),
                    )
                }
                Err(_) => close_window_when_authorized(None, discard_unsaved, || {
                    destroy_confirmed_windows(window)
                }),
            },
            Err(_) => close_window_when_authorized(None, discard_unsaved, || {
                destroy_confirmed_windows(window)
            }),
        },
        None => close_window_when_authorized(None, discard_unsaved, || {
            destroy_confirmed_windows(window)
        }),
    };
    encode_tauri_wire(&match result {
        Ok(()) => StudioResponse::WindowClosed,
        Err(reason) => StudioResponse::Rejected { reason },
    })
}

/// The native authoring host is authoritative when it is available. If it was
/// never initialized or failed during startup, the user may still explicitly
/// abandon the unavailable session; ordinary save-and-close is never upgraded
/// into a discard.
fn close_window_when_authorized(
    dirty: Option<bool>,
    discard_unsaved: bool,
    close: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    match dirty {
        Some(dirty) => check_window_close(dirty, discard_unsaved)?,
        None if !discard_unsaved => return Err(
            "État auteur indisponible : choisissez « Quitter sans enregistrer » pour abandonner explicitement cette session."
                .into(),
        ),
        None => {}
    }
    close()
}

fn destroy_confirmed_windows(window: &tauri::WebviewWindow) -> Result<(), String> {
    if let Some(atelier) = window
        .app_handle()
        .get_webview_window(native_atelier::LABEL)
    {
        atelier.destroy().map_err(|error| error.to_string())?;
        native_atelier::closed();
    }
    // Bypass CloseRequested only after explicit confirmation.
    window.destroy().map_err(|error| error.to_string())
}

fn check_window_close(dirty: bool, discard_unsaved: bool) -> Result<(), String> {
    if dirty && !discard_unsaved {
        Err("Modifications non enregistrées : sauvegarder ou confirmer leur abandon avant de quitter.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::EntityId;
    use serde_json::Value;

    #[test]
    fn retired_playtest_rejects_both_launch_commands_before_opening_a_session() {
        use forge_project::authoring::{AuthoringRequest, playtest::PlaytestStart};
        let hash = forge_core::bytes_sha256(b"old-client-zone");
        for request in [
            AuthoringRequest::StartPlaytest {
                expected_hash: hash,
            },
            AuthoringRequest::StartPlaytestAt {
                expected_hash: hash,
                start: PlaytestStart {
                    x_m: 40.0,
                    z_m: -115.0,
                    facing_degrees: None,
                },
            },
        ] {
            assert_eq!(
                execute_studio_command_sync(StudioCommand::Authoring {
                    request: Box::new(request)
                }),
                StudioResponse::Rejected {
                    reason: forge_studio_frontend::EMBEDDED_PLAYTEST_RETIRED.into()
                },
            );
        }
        assert!(!forge_studio_frontend::embedded_playtest_available());
        assert!(forge_studio_frontend::validate_authoring_mode(&AuthoringRequest::Inspect).is_ok());
        assert!(forge_studio_frontend::validate_authoring_mode(&AuthoringRequest::Save).is_ok());
        assert!(
            forge_studio_frontend::validate_authoring_mode(&AuthoringRequest::StopPlaytest {
                diagnostics: None
            })
            .is_ok()
        );
    }

    #[test]
    fn native_close_never_discards_dirty_work_without_explicit_choice() {
        assert!(check_window_close(true, false).is_err());
        assert!(check_window_close(false, false).is_ok());
        assert!(check_window_close(true, true).is_ok());
    }

    #[test]
    fn unavailable_authoring_state_requires_an_explicit_discard() {
        let mut calls = 0;
        assert!(
            close_window_when_authorized(None, false, || {
                calls += 1;
                Ok(())
            })
            .is_err()
        );
        assert_eq!(calls, 0);

        assert!(
            close_window_when_authorized(None, true, || {
                calls += 1;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn close_policy_keeps_dirty_guard_and_allows_confirmed_paths_once() {
        let mut calls = 0;
        assert!(
            close_window_when_authorized(Some(true), false, || {
                calls += 1;
                Ok(())
            })
            .is_err()
        );
        assert_eq!(calls, 0);

        assert!(
            close_window_when_authorized(Some(false), false, || {
                calls += 1;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(calls, 1);

        assert!(
            close_window_when_authorized(Some(true), true, || {
                calls += 1;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(calls, 2);
    }

    #[test]
    fn close_failure_is_returned_without_retrying_the_action() {
        let mut calls = 0;
        let error = close_window_when_authorized(Some(false), false, || {
            calls += 1;
            Err("native destroy failed".into())
        })
        .unwrap_err();
        assert_eq!(error, "native destroy failed");
        assert_eq!(calls, 1);
    }

    #[test]
    fn save_and_close_is_not_silently_converted_to_discard() {
        let mut calls = 0;
        assert!(
            close_window_when_authorized(None, false, || {
                calls += 1;
                Ok(())
            })
            .is_err()
        );
        assert_eq!(calls, 0);
    }

    #[test]
    fn selection_accepts_only_entities_from_the_shared_document() {
        let document = embedded_gate0_proof_document().unwrap();
        let known = document.entities[0].id;
        assert_eq!(
            execute_studio_command_sync(StudioCommand::SelectEntity { entity_id: known }),
            StudioResponse::SelectionAccepted { entity_id: known }
        );

        let unknown = EntityId::deterministic("not-in-gate-0-scene");
        assert!(matches!(
            execute_studio_command_sync(StudioCommand::SelectEntity { entity_id: unknown }),
            StudioResponse::Rejected { .. }
        ));
    }

    #[test]
    fn embedded_frontend_requires_a_directory_not_a_windows_drive_url() {
        use tauri::utils::config::FrontendDist;
        let ambiguous: FrontendDist = serde_json::from_str(r#""E:/proof/web""#).unwrap();
        assert!(matches!(ambiguous, FrontendDist::Url(_)));
        let relative: FrontendDist = serde_json::from_str(r#""../../../proof/web""#).unwrap();
        assert!(matches!(relative, FrontendDist::Directory(_)));
        let config: tauri::utils::config::Config =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert!(matches!(
            config.build.frontend_dist,
            Some(FrontendDist::Directory(_))
        ));
    }

    #[test]
    fn gate0_capability_grants_no_privileged_tauri_command() {
        let capability: Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let permissions = capability["permissions"].as_array().unwrap();
        let identifiers: Vec<_> = permissions
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(
            identifiers,
            [
                "allow-execute-studio-command",
                "allow-read-module-resources",
                "allow-execute-asset-import",
                "allow-import-module-package",
                "allow-export-module",
                "allow-export-game",
                "allow-cancel-export",
                "allow-read-asset-library",
                "allow-read-asset-model",
                "allow-read-asset-physics",
                "allow-read-asset-particles",
                "allow-read-asset-attestations",
                "allow-read-asset-saved-attestations",
                "allow-launch-native-game",
                "allow-launch-exported-module",
                "allow-native-game-running",
                "allow-native-game-diagnostics",
                "core:window:deny-set-title"
            ]
        );
        let assistant: Value =
            serde_json::from_str(include_str!("../capabilities/assistant.json")).unwrap();
        assert_eq!(assistant["windows"], serde_json::json!(["main"]));
        assert_eq!(assistant["local"], true);
        assert!(assistant.get("remote").is_none());
        assert_eq!(
            assistant["permissions"],
            serde_json::json!([
                "allow-search-assistant-assets",
                "allow-execute-mcp",
                "allow-execute-assistant",
                "allow-manage-assistant-profiles"
            ])
        );
    }

    #[test]
    fn studio_command_bounds_the_wire_before_decoding() {
        let valid = encode_tauri_wire(&StudioCommand::SceneSummary).unwrap();
        assert_eq!(
            decode_studio_command(&valid).unwrap(),
            StudioCommand::SceneSummary
        );
        let oversized = " ".repeat(2 * forge_project::zone_authoring::MAX_ZONE_HEAD_BYTES + 1);
        assert!(
            decode_studio_command(&oversized)
                .unwrap_err()
                .contains("volumineuse")
        );
    }

    #[test]
    fn generated_desktop_acl_is_local_and_bounded() {
        use tauri::ipc::Origin;

        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let acl = context.runtime_authority_mut();
        let local = Origin::Local;
        let remote = Origin::Remote {
            url: tauri::Url::parse("https://untrusted.invalid/").unwrap(),
        };
        let mut errors = Vec::new();
        for command in [
            "execute_studio_command",
            "read_module_resources",
            "import_module_package",
            "export_module",
            "export_game",
            "preview_interface",
            "cancel_export",
            "read_asset_physics",
            "read_asset_particles",
            "read_asset_attestations",
            "read_asset_saved_attestations",
        ] {
            for label in ["main", "atelier"] {
                if acl.resolve_access(command, label, label, &local).is_none() {
                    errors.push(format!("{command}: local {label} refused"));
                }
                if acl.resolve_access(command, label, label, &remote).is_some() {
                    errors.push(format!("{command}: remote {label} accepted"));
                }
            }
            if acl
                .resolve_access(command, "foreign", "foreign", &local)
                .is_some()
            {
                errors.push(format!("{command}: foreign window accepted"));
            }
        }
        for command in [
            #[cfg(windows)]
            "edit_vulkan",
            "run_aurora_gameplay",
            "search_assistant_assets",
            "execute_mcp",
            "execute_assistant",
            "manage_assistant_profiles",
        ] {
            assert!(
                acl.resolve_access(command, "main", "main", &local)
                    .is_some(),
                "{command}"
            );
            assert!(
                acl.resolve_access(command, "main", "main", &remote)
                    .is_none(),
                "{command}"
            );
            for label in ["atelier", "foreign"] {
                assert!(
                    acl.resolve_access(command, label, label, &local).is_none(),
                    "{command}"
                );
                assert!(
                    acl.resolve_access(command, label, label, &remote).is_none(),
                    "{command}"
                );
            }
        }
        for command in ["preview_aurora_bundle", "import_aurora_bundle"] {
            for label in ["main", "atelier"] {
                assert!(acl.resolve_access(command, label, label, &local).is_none());
            }
        }
        if acl
            .resolve_access("plugin:window|set_title", "main", "main", &local)
            .is_some()
        {
            errors.push("core window title mutation accepted".to_owned());
        }
        assert!(errors.is_empty(), "Unexpected generated ACL: {errors:#?}");
    }

    #[test]
    fn gate0_csp_blocks_remote_frames_objects_and_base_retargeting() {
        let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = config["app"]["security"]["csp"].as_str().unwrap();
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("object-src 'none'"));
        assert!(csp.contains("frame-src 'none'"));
        assert!(csp.contains("base-uri 'none'"));
        assert!(!csp.contains("https:"));
    }

    #[test]
    fn native_author_stamp_is_deterministic_when_adapter_inputs_are_injected() {
        let stamp = studio_human_audit_at("alice", "2026-09-22T12:34:56Z").unwrap();
        assert!(
            matches!(stamp.actor, forge_project::audit::AuditActor::Human { ref subject } if subject == "alice")
        );
        assert_eq!(
            stamp.recorded_at_utc.as_deref(),
            Some("2026-09-22T12:34:56Z")
        );
    }
}
