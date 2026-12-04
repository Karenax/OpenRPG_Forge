//! Observes browser input capture without weakening focus or pointer-lock requirements.
use leptos::prelude::*;
use std::cell::RefCell;
use wasm_bindgen::{JsCast, closure::Closure};

type ErrorListener = (web_sys::Document, Closure<dyn FnMut(web_sys::Event)>);
thread_local! {
    static FAILED: RefCell<bool> = const { RefCell::new(false) };
    static OUTPUT: RefCell<Option<WriteSignal<&'static str>>> = const { RefCell::new(None) };
    static LISTENER: RefCell<Option<ErrorListener>> = const { RefCell::new(None) };
    static LAST: RefCell<&'static str> = const { RefCell::new("") };
    static KEY_OUTPUT: RefCell<Option<WriteSignal<&'static str>>> = const { RefCell::new(None) };
}

/// Reports only a canvas DOM event category; does not prove Bevy consumed a command.
pub fn observe_key(code: &str) {
    KEY_OUTPUT.with(|slot| {
        if let Some(output) = *slot.borrow() {
            output.set(super::input_key_observation::physical_key_label(code));
        }
    });
}

fn show(message: &'static str) {
    LAST.with(|last| {
        if *last.borrow() == message {
            return;
        }
        *last.borrow_mut() = message;
        OUTPUT.with(|output| {
            if let Some(output) = *output.borrow() {
                output.set(message);
            }
        });
    });
}

pub fn begin_request() {
    FAILED.with(|failed| *failed.borrow_mut() = false);
    show("Capture demandée · en attente du navigateur");
}

pub fn observe(active: bool, focused: bool) {
    if active {
        FAILED.with(|failed| *failed.borrow_mut() = false);
        show("Exploration active · Échap pour libérer");
    } else if FAILED.with(|failed| *failed.borrow()) {
        show("Capture refusée par le navigateur · cliquer pour réessayer dans une fenêtre active");
    } else if !focused {
        show("Entrées suspendues · fenêtre non focalisée");
    } else {
        show("Entrées libres · cliquer dans la vue pour explorer");
    }
}

#[component]
pub fn InputCaptureStatus() -> impl IntoView {
    let (status, output) = signal("Entrées libres · cliquer dans la vue pour explorer");
    let (key_status, key_output) = signal("aucune touche observée");
    KEY_OUTPUT.with(|slot| slot.replace(Some(key_output)));
    OUTPUT.with(|slot| slot.replace(Some(output)));
    LAST.with(|last| *last.borrow_mut() = "");
    FAILED.with(|failed| *failed.borrow_mut() = false);
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        let listener = Closure::<dyn FnMut(web_sys::Event)>::new(|_| {
            FAILED.with(|failed| *failed.borrow_mut() = true);
            observe(false, true);
        });
        if document
            .add_event_listener_with_callback("pointerlockerror", listener.as_ref().unchecked_ref())
            .is_ok()
        {
            LISTENER.with(|slot| slot.replace(Some((document, listener))));
        } else {
            show("Diagnostic de capture indisponible");
        }
    }
    on_cleanup(|| {
        KEY_OUTPUT.with(|slot| slot.replace(None));
        OUTPUT.with(|slot| slot.replace(None));
        LISTENER.with(|slot| {
            if let Some((document, listener)) = slot.borrow_mut().take() {
                let _ = document.remove_event_listener_with_callback(
                    "pointerlockerror",
                    listener.as_ref().unchecked_ref(),
                );
            }
        });
    });
    view! {
        <span id="studio-input-capture-status" role="status">{move || status.get()}</span>
        <span id="studio-keyboard-event-status">" · Clavier canvas : "{move || key_status.get()}" (réception DOM seulement)"</span>
    }
}
