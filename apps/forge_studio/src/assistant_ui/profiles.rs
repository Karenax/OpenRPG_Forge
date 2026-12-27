//! Choose a native profile or test a keyless loopback server.
use leptos::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;

async fn invoke(request: Value) -> Result<Value, String> {
    let arguments = js_sys::Object::new();
    js_sys::Reflect::set(
        &arguments,
        &JsValue::from_str("request"),
        &JsValue::from_str(&request.to_string()),
    )
    .map_err(|_| "Préparation des profils impossible.")?;
    let value =
        crate::web::invoke_tauri_raw("manage_assistant_profiles", arguments.as_ref()).await?;
    serde_wasm_bindgen::from_value(value).map_err(|_| "Réponse des profils non reconnue.".into())
}

#[component]
pub(super) fn Profiles() -> impl IntoView {
    let local_name = RwSignal::new(String::new());
    let local_url = RwSignal::new("http://127.0.0.1:1234/v1".to_owned());
    let local_model = RwSignal::new(String::new());
    let profiles = RwSignal::new(Vec::<Value>::new());
    let active = RwSignal::new(String::new());
    let selected = RwSignal::new(String::new());
    let tested = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let revision = RwSignal::new(0_u64);
    let interrupted = RwSignal::new(false);
    view! {
        <details><summary>"Choisir un fournisseur"</summary>
            <p>"Chargez les profils existants ou ajoutez un serveur local sans clé."</p>
            <button type="button" disabled=move ||busy.get() on:click=move |_| {
                busy.set(true); tested.set(String::new());
                wasm_bindgen_futures::spawn_local(async move {
                    match invoke(json!({"action":"list"})).await {
                        Ok(value) => { active.set(value["active"].as_str().unwrap_or("").to_owned()); profiles.set(value["profiles"].as_array().cloned().unwrap_or_default()); interrupted.set(value["interrupted"].as_bool().unwrap_or(false)); revision.set(value["revision"].as_u64().unwrap_or(0)); status.set("Profils chargés.".into()); }
                        Err(error) => status.set(error),
                    }
                    busy.set(false);
                });
            }>"Charger les profils"</button>
            <Show when=move ||interrupted.get()>
                <p>"Un enregistrement interrompu attend une décision. Le profil précédent reste disponible."</p>
                <button type="button" disabled=move ||busy.get() on:click=move |_| {
                    busy.set(true);
                    wasm_bindgen_futures::spawn_local(async move {
                        match invoke(json!({"action":"discard_interrupted"})).await {
                            Ok(value) => {interrupted.set(false); status.set(value["message"].as_str().unwrap_or("Enregistrement interrompu écarté.").to_owned());}
                            Err(error) => status.set(error),
                        }
                        busy.set(false);
                    });
                }>"Écarter l’enregistrement interrompu"</button>
            </Show>
            <p>{move || if active.get().is_empty(){"Aucun profil enregistré.".to_owned()}else{format!("Profil enregistré : {}",active.get())}}</p>
            <label>"Fournisseur"
                <select disabled=move ||busy.get() prop:value=move ||selected.get() on:change=move |event| {selected.set(event_target_value(&event)); tested.set(String::new());}>
                    <option value="">"Choisir un profil"</option>
                    <For each=move ||profiles.get() key=|profile|profile["id"].as_str().unwrap_or("").to_owned() let:profile>
                        {let title=profile["id"].as_str().unwrap_or("").to_owned(); let value=title.clone(); view!{<option value=value>{title}</option>}}
                    </For>
                </select>
            </label>
            <p>{move || profiles.get().iter().find(|p|p["id"].as_str()==Some(selected.get().as_str())).map(|p|format!("{} · {}",p["destination"].as_str().unwrap_or(""),p["model"].as_str().unwrap_or(""))).unwrap_or_default()}</p>
            <p>"Le test contacte cette adresse sans données de carte et peut être facturé."</p>
            <button type="button" disabled=move ||busy.get()||selected.get().is_empty() on:click=move |_| {
                let id=selected.get_untracked(); let revision=revision.get_untracked(); busy.set(true); tested.set(String::new()); status.set("Test de connexion en cours…".into());
                wasm_bindgen_futures::spawn_local(async move {
                    match invoke(json!({"action":"test","id":id,"revision":revision})).await {
                        Ok(value) => { tested.set(id); status.set(value["message"].as_str().unwrap_or("Connexion réussie.").to_owned()); }
                        Err(error) => status.set(format!("Test non réussi : {error}")),
                    }
                    busy.set(false);
                });
            }>"Tester la connexion"</button>
            <details><summary>"Ajouter un serveur local"</summary>
                <p>"Démarrez votre serveur sur cet ordinateur. Ce profil utilise une API compatible Chat Completions, sans clé."</p><p>"Le service peut appliquer des frais qui ne sont pas suivis dans ce profil."</p>
                <label>"Nom du profil" <input type="text" disabled=move ||busy.get() prop:value=move ||local_name.get() on:input=move |e| {local_name.set(event_target_value(&e)); tested.set(String::new());}/></label>
                <label>"Adresse du serveur" <input type="url" disabled=move ||busy.get() prop:value=move ||local_url.get() on:input=move |e| {local_url.set(event_target_value(&e)); tested.set(String::new());}/></label>
                <label>"Nom exact du modèle" <input type="text" disabled=move ||busy.get() prop:value=move ||local_model.get() on:input=move |e| {local_model.set(event_target_value(&e)); tested.set(String::new());}/></label>
                <button type="button" disabled=move ||busy.get() || local_name.get().is_empty() || local_model.get().is_empty() || revision.get()==0 on:click=move |_| {
                    let name=local_name.get_untracked(); let url=local_url.get_untracked(); let model=local_model.get_untracked(); let rev=revision.get_untracked();
                    busy.set(true); tested.set(String::new()); status.set("Test de connexion en cours…".into());
                    wasm_bindgen_futures::spawn_local(async move {
                        match invoke(json!({"action":"test_local","name":name,"base_url":url,"model":model,"revision":rev})).await {
                            Ok(_) => { selected.set(name.clone()); tested.set(name); status.set(format!("Connexion réussie pour « {} ». Vous pouvez enregistrer ce profil.", local_name.get_untracked())); }
                            Err(error) => status.set(format!("Test non réussi : {error}")),
                        }
                        busy.set(false);
                    });
                }>"Tester ce serveur"</button>
                <p>"Chargez d’abord les profils, puis testez le serveur avant de l’enregistrer."</p>
            </details>
            <button type="button" disabled=move ||busy.get()||tested.get().is_empty()||tested.get()!=selected.get() on:click=move |_| {
                let id=tested.get_untracked(); busy.set(true);
                wasm_bindgen_futures::spawn_local(async move {
                    match invoke(json!({"action":"activate","id":id})).await {
                        Ok(value) => status.set(value["message"].as_str().unwrap_or("Profil enregistré.").to_owned()),
                        Err(error) => status.set(format!("Profil non enregistré : {error}")),
                    }
                    tested.set(String::new()); busy.set(false);
                });
            }>"Enregistrer ce profil"</button>
            <p>"Relancez le Studio pour utiliser le profil enregistré."</p>
            <output aria-live="polite">{move ||status.get()}</output>
        </details>
    }
}
