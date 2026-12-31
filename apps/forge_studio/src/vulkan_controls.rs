//! Open the native viewport and return through the normal preview and Apply flow.
use super::{AuthoringRequest, AuthoringState, DraftRegistry};
use forge_project::zone_authoring::session::ZoneRequest;
use leptos::prelude::*;
use wasm_bindgen::JsValue;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    request: ZoneRequest,
    remaining: usize,
}

#[component]
pub(super) fn VulkanView(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    preview: RwSignal<Option<AuthoringRequest>>,
    send: Callback<Result<AuthoringRequest, String>>,
    events: RwSignal<Vec<super::ActionEvent>>,
) -> impl IntoView {
    let drafts = expect_context::<DraftRegistry>();
    let documents = use_context::<crate::authoring_documents::DocumentNavigation>();
    let running = RwSignal::new(false);
    // Continue only after the normal Studio Apply has acknowledged this
    // exact command. Cancelling an overview never applies the next step.
    let pending = RwSignal::new(None::<(forge_core::CommandId, usize)>);
    let review = move |hash: String, after: Option<forge_core::CommandId>| {
        running.set(true);
        busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            let result = launch(&hash, after).await;
            if running.is_disposed() || busy.is_disposed() || pending.is_disposed() {
                return;
            }
            running.set(false);
            busy.set(false);
            match result {
                Ok(Some(Step { request, remaining })) => {
                    if remaining > 0 {
                        pending.set(Some((request.command_id, remaining)));
                    }
                    send.run(Ok(AuthoringRequest::PreviewZone { request }));
                }
                // No preview follows a clean return. Mark completion in the same
                // action log as failures, leaving independent save issues intact.
                Ok(None) => super::record_event(
                    events,
                    "success",
                    "Retour au Studio sans nouvelle retouche.",
                ),
                Err(message) => send.run(Err(message)),
            }
        });
    };
    Effect::new(move |_| {
        let Some((id, _)) = pending.get() else { return };
        if busy.get() || preview.with(Option::is_some) {
            return;
        }
        pending.set(None);
        if drafts.applied_command() != Some(id) {
            return;
        }
        if drafts.is_dirty() {
            send.run(Err(
                "Retouches en attente. Le brouillon Vulkan est conservé.".into(),
            ));
            return;
        }
        if let Some(hash) =
            state.with_untracked(|s| s.as_ref()?.zone_head.as_ref()?.content_hash().ok())
        {
            review(hash.to_string(), Some(id));
        }
    });
    let native = web_sys::window().is_some_and(|w| {
        js_sys::Reflect::has(&w, &JsValue::from_str("__TAURI__")).unwrap_or(false)
    });
    let enabled = move || {
        state.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.zone_head.is_some() && s.playtest_hash.is_none())
        })
    };
    let open = move |_| {
        if busy.get_untracked() || preview.get_untracked().is_some() || !enabled() {
            return;
        }
        if drafts.is_dirty() {
            send.run(Err(
                "Terminez vos retouches en cours avant de passer à Vulkan.".into(),
            ));
            return;
        }
        let hash = state.with_untracked(|s| {
            s.as_ref()
                .and_then(|s| s.zone_head.as_ref())
                .and_then(|h| h.content_hash().ok())
        });
        let Some(hash) = hash else {
            send.run(Err("Impossible de lire la révision de la carte.".into()));
            return;
        };
        // The native child follows the canvas visibility. A document covering
        // the map must yield first, otherwise the child starts at zero size.
        if let Some(docs) = documents
            && docs.active.get_untracked() != crate::authoring_documents::DocumentKind::Map
        {
            docs.back_to_map();
        }
        review(hash.to_string(), None);
    };
    view! {
        <button type="button" hidden=move || !native || !enabled()
            title="Modifier la carte en 3D puis examiner les retouches dans le Studio"
            disabled=move || busy.get() || preview.get().is_some() on:click=open>
            {move || if running.get() { "Ouverture…".to_owned() }
              else if let Some((_, n)) = pending.get() { format!("Vulkan · {} à examiner", n+1) }
              else { "Vue Vulkan".to_owned() }}
        </button>
    }
}

async fn launch(
    expected: &str,
    after: Option<forge_core::CommandId>,
) -> Result<Option<Step>, String> {
    let args = js_sys::Object::new();
    js_sys::Reflect::set(
        &args,
        &JsValue::from_str("expected"),
        &JsValue::from_str(expected),
    )
    .map_err(|_| "Impossible de préparer la vue Vulkan.")?;
    let cursor = after.map_or_else(|| "start".to_owned(), |id| id.to_string());
    js_sys::Reflect::set(
        &args,
        &JsValue::from_str("cursor"),
        &JsValue::from_str(&cursor),
    )
    .map_err(|_| "Impossible de préparer la revue Vulkan.")?;
    let reply = crate::web::invoke_tauri_raw("edit_vulkan", args.as_ref()).await?;
    if reply.is_null() || reply.is_undefined() {
        return Ok(None);
    }
    let data = reply.as_string().ok_or("Réponse Vulkan illisible.")?;
    let request = serde_json::from_str(&data).map_err(|_| "Retouches Vulkan illisibles.")?;
    Ok(Some(request))
}
