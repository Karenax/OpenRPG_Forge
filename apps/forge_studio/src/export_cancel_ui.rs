use leptos::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};
use wasm_bindgen::JsValue;

static NEXT: AtomicU32 = AtomicU32::new(1);

pub(crate) fn begin(active: RwSignal<Option<u32>>) -> u32 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    active.set(Some(id));
    id
}

pub(crate) fn arguments(id: u32) -> Result<js_sys::Object, String> {
    let args = js_sys::Object::new();
    js_sys::Reflect::set(
        &args,
        &JsValue::from_str("operation"),
        &JsValue::from_f64(f64::from(id)),
    )
    .map_err(|_| "Préparation de l’export impossible".to_owned())?;
    Ok(args)
}

#[component]
pub(crate) fn CancelExport(
    active: RwSignal<Option<u32>>,
    status: RwSignal<String>,
) -> impl IntoView {
    let pending = RwSignal::new(false);
    Effect::new(move |_| {
        let _ = active.get();
        pending.set(false);
    });
    view! {
        <Show when=move || active.get().is_some()>
            <button type="button" disabled=move || pending.get() on:click=move |_| {
                let Some(id) = active.get_untracked() else { return; };
                let Ok(args) = arguments(id) else {return;};
                pending.set(true);
                wasm_bindgen_futures::spawn_local(async move {
                    let result = crate::web::invoke_tauri_raw("cancel_export", args.as_ref()).await;
                    if active.try_get_untracked() != Some(Some(id)) {return;}
                    match result {
                        Ok(value) if value.as_bool()==Some(true) => {
                            let _ = status.try_set("Annulation demandée. Fin de l’écriture en cours…".into());
                        }
                        _ => {
                            let _ = pending.try_set(false);
                            let _ = status.try_set("Annulation indisponible. Attendez le résultat de l’export.".into());
                        }
                    }
                });
            }>"Annuler l’export"</button>
        </Show>
    }
}
