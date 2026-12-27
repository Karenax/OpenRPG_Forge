//! Presentation-only document navigation. Native sessions, the canvas and drafts stay mounted.
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[path = "authoring_document_policy.rs"]
mod policy;
pub(crate) use policy::DocumentKind;

#[derive(Clone, Copy)]
pub(crate) struct DocumentNavigation {
    pub(crate) active: RwSignal<DocumentKind>,
    map_only: Option<RwSignal<bool>>,
    return_focus_id: RwSignal<Option<String>>,
    scroll_positions: StoredValue<(Option<String>, [Option<i32>; 5])>,
}

impl DocumentNavigation {
    pub(crate) fn new() -> Self {
        Self {
            active: RwSignal::new(DocumentKind::Map),
            map_only: use_context::<super::atelier_ui::Link>().map(|link| link.map_only),
            return_focus_id: RwSignal::new(None),
            scroll_positions: StoredValue::new((None, [None; 5])),
        }
    }

    pub(crate) fn open(self, kind: DocumentKind) {
        self.open_document(kind, None, false);
    }

    pub(crate) fn open_gameplay_from_map(self, id: String) {
        self.open_document(DocumentKind::Gameplay, Some(id), false);
    }

    fn open_document(
        self,
        kind: DocumentKind,
        return_target: Option<String>,
        restore_scroll: bool,
    ) {
        let previous = self.active.get_untracked();
        let panel = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id("studio-content-document"));
        let area = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
            .and_then(|root| root.get_attribute("data-forge-zone-id"));
        self.scroll_positions
            .update_value(|(stored_area, positions)| {
                if *stored_area != area {
                    *stored_area = area;
                    *positions = [None; 5];
                } else if previous != kind && previous != DocumentKind::Map {
                    positions[previous.index()] = panel.as_ref().map(|panel| panel.scroll_top());
                }
            });
        let saved_scroll = (restore_scroll && previous != kind).then(|| {
            self.scroll_positions
                .with_value(|(_, positions)| positions[kind.index()])
                .unwrap_or(0)
        });
        if kind != DocumentKind::Map {
            self.reveal_panels();
        }
        if self.active.get_untracked() == DocumentKind::Map && kind != DocumentKind::Map {
            let focused = remember_map_focus();
            self.return_focus_id.set(return_target.or(focused));
            // End the current pointer gesture without changing the map's selected tool.
            super::authoring_brush_pointer::suspend();
        }
        self.active.set(kind);
        leptos::leptos_dom::helpers::request_animation_frame(move || {
            if self.active.get_untracked() != kind {
                return;
            }
            if kind == DocumentKind::Map {
                if let Some(id) = self.return_focus_id.get_untracked() {
                    if !(focus(&format!("#{id}"))
                        || id.starts_with("forge-project-entry-") && focus("#forge-project-search"))
                    {
                        focus("#forge-authoring-canvas");
                    }
                    self.return_focus_id.set(None);
                } else {
                    restore_map_focus();
                }
            } else {
                focus("#studio-content-document");
                if let Some(position) = saved_scroll
                    && let Some(panel) = web_sys::window()
                        .and_then(|window| window.document())
                        .and_then(|document| document.get_element_by_id("studio-content-document"))
                {
                    panel.set_scroll_top(position);
                }
            }
        });
    }

    pub(crate) fn back_to_map(self) {
        self.open(DocumentKind::Map);
    }

    pub(crate) fn reveal_panels(self) {
        if let Some(map_only) = self.map_only {
            map_only.set(false);
        }
    }
}

fn remember_map_focus() -> Option<String> {
    let document = web_sys::window().and_then(|window| window.document())?;
    if let Ok(Some(previous)) = document.query_selector("[data-forge-map-return-focus]") {
        let _ = previous.remove_attribute("data-forge-map-return-focus");
    }
    if let Some(element) = document.active_element()
        && element
            .closest(".authoring-view, .forge-topic-window, .gameplay-project-documents")
            .ok()
            .flatten()
            .is_some()
    {
        let _ = element.set_attribute("data-forge-map-return-focus", "true");
        let id = element.id();
        return id.starts_with("forge-project-entry-").then_some(id);
    }
    None
}

fn restore_map_focus() {
    if !focus("[data-forge-map-return-focus]") {
        focus("#forge-authoring-canvas");
    }
}

fn focus(selector: &str) -> bool {
    use wasm_bindgen::JsCast;
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    document
        .query_selector(selector)
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        .is_some_and(|element| {
            element.focus().is_ok() && document.active_element().as_ref() == Some(element.as_ref())
        })
}

#[component]
pub(crate) fn DocumentTabs(
    navigation: DocumentNavigation,
    state: RwSignal<Option<AuthoringState>>,
) -> impl IntoView {
    let gameplay = expect_context::<super::authoring_gameplay::GameplayNavigation>();
    let drafts = expect_context::<super::authoring_controls::DraftRegistry>();
    let available = move |kind: DocumentKind| {
        state.with(|current| {
            let source = current
                .as_ref()
                .and_then(|state| state.zone_head.as_ref())
                .and_then(|head| head.corrections.gameplay.as_deref());
            kind.available(
                source,
                navigation.active.get() == kind,
                drafts.is_dirty_for(kind.draft_prefixes()),
            )
        })
    };
    let title = move |kind: DocumentKind| {
        state.with(|session| {
            if kind == DocumentKind::Map {
                session
                    .as_ref()
                    .and_then(|session| session.document.as_ref())
                    .map_or_else(|| kind.label().to_owned(), |document| document.name.clone())
            } else {
                gameplay.document_title(kind, session.as_ref())
            }
        })
    };
    view! {
        <nav class="forge-document-tabs" aria-label="Documents d’auteur">
            {DocumentKind::ALL.into_iter().map(move |kind| view! {
                <button type="button" data-document-tab=kind.key()
                    aria-label=move || format!("{} : {}", kind.label(), title(kind))
                    aria-current=move || if navigation.active.get() == kind { "page" } else { "false" }
                    disabled=move || !available(kind)
                    on:click=move |_| if available(kind) { navigation.open_document(kind, None, true) }>
                    {move || title(kind)}
                </button>
            }).collect_view()}
        </nav>
    }
}
