//! Local package export of the currently reviewed RPG map.
use crate::module_export_protocol::{ModuleExportRequest, ModuleExportResult};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
use wasm_bindgen::JsValue;

#[component]
pub(crate) fn ModuleExportControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
) -> impl IntoView {
    let name = RwSignal::new(String::new());
    let version = RwSignal::new("1.0.0".to_owned());
    let publisher = RwSignal::new(String::new());
    let license = RwSignal::new(String::new());
    let publish = RwSignal::new(false);
    let exporting = RwSignal::new(false);
    let active = RwSignal::new(None);
    let launched = RwSignal::new(false);
    let status = RwSignal::new(String::new());
    let last = RwSignal::new(None::<ModuleExportResult>);
    let disabled = move || {
        crate::authoring_native_game::paused()
            || busy.get()
            || exporting.get()
            || state.get().is_none_or(|s| {
                s.playtest_hash.is_some()
                    || s.zone_head.is_none_or(|h| h.corrections.gameplay.is_none())
            })
    };
    view! {
        <details class="gameplay-module-export"><summary>{move ||if state.get().is_some_and(|state|state.module_creator_context.is_some()) {"Exporter le module complet"} else {"Exporter cette carte en module"}}</summary>
            <p>"Le package contient toutes les cartes du module, leur profil commun s’il est configuré, les médias utilisés, leurs sources et licences. Une carte isolée reste exportée seule."</p>
            <label>"Nom du module"<input prop:value=move||name.get() on:input=move|e|name.set(event_target_value(&e))/></label>
            <label>"Version"<input prop:value=move||version.get() on:input=move|e|version.set(event_target_value(&e))/></label>
            <label>"Auteur / éditeur"<input prop:value=move||publisher.get() on:input=move|e|publisher.set(event_target_value(&e))/></label>
            <label>"Conditions du module et de vos retouches"<textarea rows="4" prop:value=move||license.get() on:input=move|e|license.set(event_target_value(&e))/></label>
            <p>"Les droits du contenu importé restent applicables et ses preuves sont conservées dans l’export."</p>
            <label><input type="checkbox" prop:checked=move||publish.get() on:change=move|e|publish.set(event_target_checked(&e))/>"Préparer pour redistribution : vérifier les droits du module et de chaque asset"</label>
            <p>"Module réutilisable (.orpmod) : exports/module-…/module.orpmod dans l’espace auteur."</p>
            <button type="button" disabled=disabled on:click=move |_| {
                let request = (|| {
                    let current = state.get_untracked().ok_or("Ouvrir une carte RPG")?;
                    let expected_workspace_hash = current.module_creator_context.map(|context|context.workspace_hash);
                    let head = current.zone_head.ok_or("Ouvrir une carte RPG")?;
                    Ok::<_,String>(ModuleExportRequest {schema_version:if expected_workspace_hash.is_some() {2} else {1}, expected_head:head.content_hash()?,expected_workspace_hash,
                        name:name.get_untracked(),version:version.get_untracked(),publisher:publisher.get_untracked(),
                        license_text:license.get_untracked(),redistributable:publish.get_untracked()})
                })();
                let request = match request {Ok(r)=>r,Err(e)=>{status.set(e);return;}};
                exporting.set(true);
                launched.set(false);
                let id = crate::export_cancel_ui::begin(active);
                status.set("Vérification de la carte, des médias et des droits…".into());
                wasm_bindgen_futures::spawn_local(async move {
                    let result = export(&request,id).await;
                    let _ = active.try_set(None);
                    let _ = exporting.try_set(false);
                    if let Ok(ref receipt) = result { let _ = last.try_set(Some(receipt.clone())); }
                    let message = result.map_or_else(|e|crate::game_export_protocol::cancellation_message(&e)
                        .map_or_else(|| format!("Export refusé : {e}"), str::to_owned),|r|
                        format!("Module créé : {} carte(s) · {} · SHA-256 {}. {}",r.areas,r.package_path,r.package_sha256,
                            if r.redistributable {"Droits de redistribution déclarés et contrôlés."}
                            else {"Usage local ; redistribution non validée."}));
                    let _ = status.try_set(message);
                });
            }>"Créer le fichier .orpmod"</button>
            <crate::export_cancel_ui::CancelExport active=active status=status/>
            <button type="button" disabled=move ||disabled() || last.get().is_none_or(|r|
                state.get().and_then(|s|s.zone_head).and_then(|h|h.content_hash().ok())!=Some(r.source_hash)
                || state.get().and_then(|s|s.module_creator_context).map(|context|context.module_hash)!=r.module_hash)
                on:click=move |_| {
                    let Some(receipt) = last.get_untracked() else {return;};
                    if !crate::authoring_native_game::game_starting() {return;}
                    launched.set(false);
                    exporting.set(true);
                    status.set("Préparation du module exporté pour le jeu…".into());
                    wasm_bindgen_futures::spawn_local(async move {
                        let result = launch(&receipt).await;
                        if let Err(ref error) = result {crate::authoring_native_game::game_refused(error).await;}
                        let _ = exporting.try_set(false);
                        let message = result.map_or_else(|error|error,|()| {
                            crate::authoring_native_game::game_opened();
                            let _ = launched.try_set(true);
                            "Le module est ouvert dans le jeu séparé. Fermer le jeu pour reprendre l’édition.".into()
                        });
                        let _ = status.try_set(message);
                    });
                }>"Jouer cet export"</button>
            <output aria-live="polite">{move||if launched.get() && !crate::authoring_native_game::paused() {
                crate::authoring_native_game::closed_game_status()
            } else {status.get()}}</output>
        </details>
    }
}

async fn launch(receipt: &ModuleExportResult) -> Result<(), String> {
    let arguments = js_sys::Object::new();
    for (key, value) in [
        ("expectedHash", receipt.source_hash.to_string()),
        ("packageSha256", receipt.package_sha256.to_string()),
    ] {
        js_sys::Reflect::set(
            &arguments,
            &JsValue::from_str(key),
            &JsValue::from_str(&value),
        )
        .map_err(|_| "Préparation du lancement impossible".to_owned())?;
    }
    crate::authoring_native_game::invoke_game("launch_exported_module", arguments.as_ref()).await
}

async fn export(request: &ModuleExportRequest, id: u32) -> Result<ModuleExportResult, String> {
    let arguments = crate::export_cancel_ui::arguments(id)?;
    js_sys::Reflect::set(
        &arguments,
        &JsValue::from_str("request"),
        &JsValue::from_str(&serde_json::to_string(request).map_err(|e| e.to_string())?),
    )
    .map_err(|_| "Préparation de la requête d’export impossible".to_owned())?;
    let value = crate::web::invoke_tauri_raw("export_module", arguments.as_ref()).await?;
    serde_wasm_bindgen::from_value(value).map_err(|e| e.to_string())
}
