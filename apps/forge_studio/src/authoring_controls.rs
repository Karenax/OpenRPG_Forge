//! Authoring commands go to the native session; the preview scene is not canonical.
use super::authoring_feedback::{
    ActionEvent, latest_action_issue, save_issue_message, visible_action_issues,
};
use super::{StudioCommand, StudioResponse};
use forge_core::CommandId;
use forge_project::{
    authoring::{AuthoringRequest, AuthoringState},
    terrain_edit::{TerrainAction, TerrainEdit, TerrainEditRequest},
};
use leptos::prelude::*;

#[path = "authoring_calibrated_relief.rs"]
mod calibrated_relief;

#[derive(Clone, Copy)]
pub(crate) struct DraftRegistry {
    dirty: RwSignal<std::collections::BTreeSet<usize>>,
    next: StoredValue<usize>,
    scopes: StoredValue<std::collections::BTreeMap<usize, &'static str>>,
    reset: RwSignal<u64>,
    applied: RwSignal<Option<CommandId>>,
}

impl DraftRegistry {
    pub(crate) fn applied_command(self) -> Option<CommandId> {
        self.applied.get()
    }
    pub(crate) fn is_dirty(self) -> bool {
        !self.dirty.get().is_empty()
    }
    pub(crate) fn reset_generation(self) -> u64 {
        self.reset.get()
    }
    pub(crate) fn register(self) -> usize {
        let id = self.next.get_value();
        self.next.set_value(id + 1);
        id
    }
    pub(crate) fn register_scoped(self, scope: &'static str) -> usize {
        let id = self.register();
        self.scopes.update_value(|scopes| {
            scopes.insert(id, scope);
        });
        id
    }
    pub(crate) fn is_dirty_for(self, prefixes: &[&str]) -> bool {
        self.dirty.with(|dirty| {
            self.scopes.with_value(|scopes| {
                dirty.iter().any(|id| {
                    scopes.get(id).is_some_and(|scope| {
                        prefixes.iter().any(|prefix| scope.starts_with(*prefix))
                    })
                })
            })
        })
    }
    pub(crate) fn unregister(self, id: usize) {
        self.mark(id, false);
        self.scopes.update_value(|scopes| {
            scopes.remove(&id);
        });
    }
    pub(crate) fn mark(self, id: usize, dirty: bool) {
        if self.dirty.get_untracked().contains(&id) != dirty {
            self.dirty.update(|entries| {
                if dirty {
                    entries.insert(id);
                } else {
                    entries.remove(&id);
                }
            });
        }
    }
}

fn record_event(events: RwSignal<Vec<ActionEvent>>, kind: &'static str, message: &str) {
    events.update(|items| {
        items.push(ActionEvent {
            kind,
            message: message.chars().take(512).collect(),
        });
        if items.len() > 32 {
            items.remove(0);
        }
    });
}

fn command_label(request: &AuthoringRequest) -> &'static str {
    match request {
        AuthoringRequest::Preview { .. }
        | AuthoringRequest::PreviewZone { .. }
        | AuthoringRequest::PreviewModuleCreator { .. }
        | AuthoringRequest::PreviewModuleHistory { .. } => "Aperçu préparé",
        AuthoringRequest::Apply { .. }
        | AuthoringRequest::ApplyZone { .. }
        | AuthoringRequest::ApplyModuleCreator { .. }
        | AuthoringRequest::ApplyModuleHistory { .. } => "Retouche appliquée",
        AuthoringRequest::Save => "Carte sauvegardée",
        AuthoringRequest::Inspect => "Session relue",
        _ => "Commande terminée",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AuthoringTab {
    Project,
    Terrain,
    Nature,
    Routes,
    Water,
    Objects,
    Buildings,
    FollowUp,
}

impl AuthoringTab {
    pub(super) const ALL: [Self; 8] = [
        Self::Project,
        Self::Terrain,
        Self::Nature,
        Self::Routes,
        Self::Water,
        Self::Objects,
        Self::Buildings,
        Self::FollowUp,
    ];

    pub(super) const fn index(self) -> usize {
        self as usize
    }

    pub(super) const fn available(self, zone_open: bool) -> bool {
        super::editor_shortcut::tab_available(self.index(), zone_open)
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Project => "Modules",
            Self::Terrain => "Terrain",
            Self::Nature => "Nature",
            Self::Routes => "Chemins",
            Self::Water => "Eau",
            Self::Objects => "Objets",
            Self::Buildings => "Construire",
            Self::FollowUp => "Départ & suivi",
        }
    }

    const fn icon(self) -> &'static str {
        match self {
            Self::Project => "M3 7h7l2 2h9v11H3Z M3 7V4h7l2 3",
            Self::Terrain => "M2 20 9 5l4 8 3-5 6 12Z M6 11l3 2 3-2",
            Self::Nature => "M12 22v-6 M12 2 5 11h4l-5 6h16l-5-6h4Z",
            Self::Routes => "M3 21c0-8 15-4 15-10S7 7 7 2 M8 21c0-5 15-2 15-10",
            Self::Water => "M12 2C9 7 5 11 5 15a7 7 0 0 0 14 0c0-4-4-8-7-13Z",
            Self::Objects => "m12 2 9 5v10l-9 5-9-5V7Z M3 7l9 5 9-5 M12 12v10",
            Self::Buildings => "m2 11 10-8 10 8 M5 9v12h14V9 M10 21v-7h4v7",
            Self::FollowUp => "m8 4 12 8-12 8Z",
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Terrain => "terrain",
            Self::Nature => "nature",
            Self::Routes => "routes",
            Self::Water => "water",
            Self::Objects => "objects",
            Self::Buildings => "buildings",
            Self::FollowUp => "follow-up",
        }
    }
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "One session owner keeps mounted tool panels and native command state consistent"
)]
pub fn AuthoringControls() -> impl IntoView {
    let drafts = DraftRegistry {
        dirty: RwSignal::new(std::collections::BTreeSet::new()),
        next: StoredValue::new(0),
        scopes: StoredValue::new(std::collections::BTreeMap::new()),
        reset: RwSignal::new(0),
        applied: RwSignal::new(None),
    };
    provide_context(drafts);
    let state = RwSignal::new(None::<AuthoringState>);
    let busy = RwSignal::new(false);
    Effect::new(move |_| super::authoring_brush_pointer::set_command_busy(busy.get()));
    let command_timing = RwSignal::new(String::new());
    let workspace_refresh = RwSignal::new(0_u64);
    let preview = RwSignal::new(None::<AuthoringRequest>);
    let placement_selection = super::authoring_assets::placements::selection::bind();
    let vegetation_selection = bind_vegetation_selection(state);
    let preview_cancelled = RwSignal::new(false);
    let difference = RwSignal::new(String::new());
    let status = RwSignal::new("Édition terrain · backend Tauri requis".to_owned());
    let save_issue = RwSignal::new(None::<String>);
    let viewport_status = use_context::<ReadSignal<String>>();
    let events = RwSignal::new(vec![ActionEvent {
        kind: "info",
        message: "Journal prêt · les aperçus, validations et refus apparaissent ici.".into(),
    }]);
    let authoring_route = super::authoring_viewport::requested();
    let active_tab = use_context::<RwSignal<AuthoringTab>>()
        .unwrap_or_else(|| RwSignal::new(AuthoringTab::Project));
    let documents = use_context::<super::authoring_documents::DocumentNavigation>()
        .unwrap_or_else(super::authoring_documents::DocumentNavigation::new);
    provide_context(documents);
    if use_context::<super::authoring_gameplay::GameplayNavigation>().is_none() {
        provide_context(super::authoring_gameplay::GameplayNavigation::new());
    }
    let gameplay_navigation = expect_context::<super::authoring_gameplay::GameplayNavigation>();
    let map_npcs = use_context::<super::authoring_gameplay::MapNpcNavigation>();
    if let Some(map_npcs) = map_npcs {
        map_npcs.bind(state, gameplay_navigation, status);
    }
    Effect::new(move |_| {
        state.with(|current| gameplay_navigation.revalidate_instance(current.as_ref()));
    });
    let document_title = Signal::derive(move || {
        state.with(|session| {
            gameplay_navigation.document_title(documents.active.get(), session.as_ref())
        })
    });
    Effect::new(move |_| {
        let document = state.get().and_then(|s| s.document);
        let open = document.is_some();
        if authoring_route
            && let Some(root) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.document_element())
        {
            let _ = root.set_attribute("data-forge-zone-open", if open { "true" } else { "false" });
            if let Some(document) = document {
                let _ = root.set_attribute("data-forge-zone-id", &document.area_id.to_string());
                let _ = root.set_attribute(
                    "data-forge-zone-revision",
                    &document.revision.get().to_string(),
                );
            } else {
                let _ = root.remove_attribute("data-forge-zone-id");
                let _ = root.remove_attribute("data-forge-zone-revision");
            }
        }
    });
    let panel_layout = super::authoring_dock::PanelLayout::new(active_tab);
    let path = RwSignal::new(String::new());
    let river = RwSignal::new(String::new());
    let building = super::authoring_building_projection::selection::bind();
    Effect::new(move |previous: Option<Option<forge_core::EntityId>>| {
        let selected = placement_selection.get();
        if selected.is_some() && previous != Some(selected) {
            active_tab.set(AuthoringTab::Objects);
        }
        selected
    });
    let scroll_positions = StoredValue::new([0_i32; 8]);
    Effect::new(move |_| {
        let tab = active_tab.get();
        panel_layout.reveal();
        if let Some(panel) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector(".authoring-panel-scroll")
                    .ok()
                    .flatten()
            })
        {
            panel.set_scroll_top(scroll_positions.with_value(|positions| positions[tab.index()]));
        }
    });
    Effect::new(move |previous: Option<Option<forge_core::AreaId>>| {
        let area = state
            .get()
            .and_then(|session| session.document.map(|doc| doc.area_id));
        if previous != Some(area) {
            if area.is_some() {
                active_tab.set(AuthoringTab::Terrain);
            }
            if documents.active.get_untracked() != super::authoring_documents::DocumentKind::Map {
                documents.back_to_map();
            }
        }
        area
    });
    let cancel_preview = connect_preview_cancel(
        authoring_route,
        preview_cancelled,
        preview,
        difference,
        status,
        events,
    );
    let send = move |request: Result<AuthoringRequest, String>| {
        if busy.get_untracked() {
            record_event(
                events,
                "warning",
                "Commande en cours · attendez son résultat avant de recommencer.",
            );
            return;
        }
        // A rejected local input must not discard an already reviewed proposal.
        let Some(request) = accepted_request(request, status, state, events) else {
            return;
        };
        if matches!(request, AuthoringRequest::Save) && preview.get_untracked().is_some() {
            let message = "Aperçu non appliqué : appliquer ou abandonner la proposition avant d’enregistrer. Votre aperçu est conservé.";
            status.set(message.into());
            record_event(events, "warning", message);
            return;
        }
        let label = command_label(&request);
        let saving = matches!(request, AuthoringRequest::Save);
        let changes_document = matches!(
            request,
            AuthoringRequest::Create { .. }
                | AuthoringRequest::CreateZone { .. }
                | AuthoringRequest::Open { .. }
                | AuthoringRequest::OpenManaged { .. }
                | AuthoringRequest::BeginZoneMigration { .. }
                | AuthoringRequest::Close
        );
        let applied_id = matches!(
            request,
            AuthoringRequest::Apply { .. }
                | AuthoringRequest::ApplyZone { .. }
                | AuthoringRequest::ApplyModuleCreator { .. }
                | AuthoringRequest::ApplyModuleHistory { .. }
        )
        .then(|| request_command_id(&request))
        .flatten();
        if preview.get_untracked().is_some()
            && matches!(
                request,
                AuthoringRequest::Preview { .. }
                    | AuthoringRequest::PreviewZone { .. }
                    | AuthoringRequest::PreviewModuleCreator { .. }
                    | AuthoringRequest::PreviewModuleHistory { .. }
            )
        {
            let message = "Votre aperçu est conservé. Appliquez-le ou choisissez Abandonner l’aperçu avant d’examiner une autre retouche.";
            status.set(message.into());
            record_event(events, "warning", message);
            return;
        }
        // Only one native request may be in flight. Cancellation remains sticky until
        // the next accepted request, so a late preview cannot restore its Apply button.
        preview_cancelled.set(false);
        preview.set(None);
        difference.set(String::new());
        super::authoring_preview::clear();
        let preview_request = pending_preview(&request);
        // Only a successful native session change may dispose the old viewport.
        // The native session survives navigation, including its unsaved edits.
        let replace_viewport = replaces_projection(&request);
        if matches!(
            request,
            AuthoringRequest::Open { .. } | AuthoringRequest::OpenManaged { .. }
        ) {
            super::authoring_loading::begin(
                "Lecture de la carte et vérification de ses ressources…",
            );
        }
        let refresh_workspace = refreshes_workspace(&request);
        busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match invoke_timed(request, command_timing).await {
                Ok(StudioResponse::Authoring { state: result }) => {
                    if saving || changes_document {
                        save_issue.set(None);
                    }
                    if changes_document {
                        record_event(events, "success", "Changement de carte accepté.");
                    }
                    notify_workspace(refresh_workspace, workspace_refresh);
                    if !observe_or_report(&result, state, status, events, busy, replace_viewport) {
                        return;
                    }
                    if !preview_cancelled.get_untracked()
                        && let Some((apply, label)) =
                            reviewed_preview(&result, preview_request.as_ref())
                    {
                        difference.set(label);
                        preview.set(Some(apply));
                    }
                    super::authoring_brush_pointer::set_preview_ready(
                        preview.get_untracked().is_some(),
                    );
                    let detail = if preview.get_untracked().is_some() {
                        format!(
                            "{label} · {} · Appliquer pour confirmer.",
                            difference.get_untracked()
                        )
                    } else {
                        format!("{label} · {}.", session_status(&result))
                    };
                    record_event(events, "success", &detail);
                    status.set(session_status(&result).into());
                    state.set(Some(*result));
                    if let Some(id) = applied_id {
                        drafts.applied.set(Some(id));
                    }
                }
                Ok(StudioResponse::Rejected { reason }) | Err(reason) => {
                    super::authoring_loading::finish();
                    let message = super::authoring_feedback::rejection(reason);
                    if saving {
                        save_issue.set(Some(save_issue_message(&message)));
                    }
                    record_event(events, "error", &message);
                    status.set(message);
                    super::authoring_brush_pointer::set_preview_ready(false);
                }
                Ok(_) => {
                    super::authoring_loading::finish();
                    let message = "Réponse inattendue du backend".to_owned();
                    if saving {
                        save_issue.set(Some(save_issue_message(&message)));
                    }
                    record_event(events, "error", &message);
                    status.set(message);
                    super::authoring_brush_pointer::set_preview_ready(false);
                }
            }
            busy.set(false);
        });
    };
    if authoring_route {
        super::atelier_ui::bind_main(super::atelier_ui::MainBindings {
            state,
            status,
            active: active_tab,
            preview,
            model_palette_open: use_context::<super::authoring_assets::ModelPaletteOpen>()
                .map(|context| context.0),
            path,
            river,
            building,
            vegetation: vegetation_selection,
            placement: placement_selection,
            busy,
            documents: Some(documents),
            send: Callback::new(send),
        });
    }
    let asset_browser =
        super::authoring_assets::AssetBrowserSession::mount(Signal::derive(move || {
            preview.with(Option::is_some)
        }));
    let model_palette_visible = Signal::derive(move || {
        authoring_route
            && documents.active.get() == super::authoring_documents::DocumentKind::Map
            && state.with(|session| session.as_ref().is_some_and(|s| s.document.is_some()))
    });
    let open_placement = Callback::new(move |focus_coordinates| {
        remember_panel_scroll(scroll_positions, active_tab);
        documents.reveal_panels();
        active_tab.set(AuthoringTab::Objects);
        panel_layout.reveal();
        if focus_coordinates {
            reveal_surface("#forge-placement-x");
        }
    });
    restore_session(authoring_route, Callback::new(send));
    connect_shortcuts(
        authoring_route,
        state,
        busy,
        status,
        events,
        preview,
        Callback::new(send),
        active_tab,
        scroll_positions,
        documents,
        asset_browser,
    );
    view! {
        <super::authoring_close::CloseDialog state=state busy=busy preview=preview/>
        <details class="scene-navigation authoring-editor" open=authoring_route>
            <summary>"Édition de carte"</summary>
            <div aria-label="Édition terrain">
                <div class="authoring-toolbar" aria-busy=move || busy.get().to_string()>
                    <div class="authoring-context" aria-live="polite">{move || state.get().and_then(|session| session.document.map(|doc| doc.name)).unwrap_or_else(|| "Aucune carte ouverte".into())}</div>
                    <CommandBar state=state busy=busy preview=preview difference=difference events=events save_issue=save_issue send=Callback::new(send) cancel_preview=cancel_preview/>
                    <super::authoring_native_game::LaunchGame state=state busy=busy preview=preview/>
                    <ExportMenu active_tab=active_tab scroll_positions=scroll_positions layout=panel_layout documents=documents/>
                    <AuthoringTabs state=state active_tab=active_tab scroll_positions=scroll_positions documents=documents asset_browser=asset_browser/>
                    <super::authoring_documents::DocumentTabs navigation=documents state=state/>

                </div>
                <aside class="authoring-scene-tree" aria-label="Projet">
                    <h2>"Projet"</h2>
                    <super::authoring_gameplay::GameplayProjectDocuments state=state/>
                    <label class="authoring-task-picker">"Créer et raconter"
                        <select aria-label="Accès direct aux outils RPG" on:change=move |event| {
                            let selector = event_target_value(&event);
                            if !selector.is_empty() {
                                remember_panel_scroll(scroll_positions, active_tab);
                                open_task(active_tab, panel_layout, documents, &selector);
                            }
                        }>
                            <option value="">"Choisir une tâche…"</option>
                            <option value=".authoring-gameplay-editor">"Personnages et objets RPG"</option>
                            <option value=".creator-dialogue-graph">"Dialogues"</option>
                            <option value=".creator-quest-flow">"Quêtes et journal"</option>
                            <option value=".creator-script-editor">"Scripts"</option>
                            <option value=".assistant-controls">"Assistant IA"</option>
                        </select>
                    </label>
                    <div class="forge-project-card" hidden=move || state.get().is_none_or(|s| s.document.is_none())>
                        <svg viewBox="0 0 220 82" aria-hidden="true"><path d="M0 82V62L45 15l48 43 36-30 91 54Z"/><path d="m17 82 52-47 46 47M115 82l43-46 62 46"/><circle cx="180" cy="18" r="9"/></svg>
                        <span>"ESPACE DE CRÉATION"</span>
                        <h3>{move || state.get().and_then(|s| s.document.map(|d| d.name)).unwrap_or_else(|| "Votre prochain monde".into())}</h3>
                        <button on:click=move |_| {
                            documents.back_to_map();
                            documents.reveal_panels();
                            active_tab.set(AuthoringTab::Project);
                            panel_layout.reveal();
                            reveal_surface(".module-map-browser select[aria-label=\"Module\"]");
                        }>"Choisir une carte"</button>
                    </div>
                    <h2>"Scène"</h2>
                    <Show when=move || state.get().is_none_or(|s| s.document.is_none())><p class="forge-scene-empty">"Choisissez une carte : ses objets et ses couches apparaîtront ici."</p></Show>
                    <super::authoring_zone::hierarchy::Hierarchy state=state busy=busy active_tab=active_tab path=path river=river building=building placement=placement_selection vegetation=vegetation_selection/>
                </aside>
                <super::authoring_assets::ModelPalette session=asset_browser state=state
                    host_busy=busy inspected=placement_selection on_command=Callback::new(send)
                    open_placement=open_placement visible=model_palette_visible/>
                <div class="forge-topic-window" data-dock=move || panel_layout.current().dock.key()
                    data-collapsed=move || panel_layout.current().collapsed.to_string()
                    style=("--panel-x",move || format!("{}px", panel_layout.current().x))
                    style=("--panel-y",move || format!("{}px", panel_layout.current().y))>
                    <super::authoring_dock::PanelHeader layout=panel_layout/>
                <div class="authoring-panel-scroll" hidden=move || panel_layout.current().collapsed
                    on:scroll=move |_|remember_panel_scroll(scroll_positions, active_tab)>
                    <section class="authoring-panel" data-authoring-tab="project" hidden=move || active_tab.get() != AuthoringTab::Project>
                        <h2>"Modules et cartes"</h2>
                        <super::workspace_controls::ModuleBrowser authoring=state host_busy=busy
                            preview_pending=Signal::derive(move || preview.get().is_some()) refresh=workspace_refresh
                            on_open=Callback::new(move |area_id| {
                                documents.back_to_map();
                                send(Ok(AuthoringRequest::OpenManaged { area_id }));
                            })
                            on_close=Callback::new(move |()| send(Ok(AuthoringRequest::Close)))/>
                        <Show when=move || !authoring_route>
                            <p>"Cette scène de preuve n’est pas la carte éditée."</p>
                            <a href="?authoring=1">"Ouvrir l’espace terrain édité"</a>
                        </Show>
                    </section>
                    <section class="authoring-panel" data-authoring-tab="terrain" hidden=move || active_tab.get() != AuthoringTab::Terrain>
                        <h2>"Terrain"</h2>
                        <p>"Choisir une brosse, dessiner dans la vue, examiner l’aperçu puis appliquer en haut."</p>
                        <TerrainEditControls state=state busy=busy send=Callback::new(send)/>
                    </section>
                    <super::authoring_zone::SourceControls state=state busy=busy active_tab=active_tab path=path river=river building=building vegetation_selection=vegetation_selection on_command=Callback::new(send)/>
                    <section class="authoring-panel" data-authoring-tab="objects" hidden=move || active_tab.get() != AuthoringTab::Objects>
                        <super::authoring_assets::AssetBrowserControls session=asset_browser state=state
                            host_busy=busy inspected=placement_selection on_command=Callback::new(send)/>
                        <button type="button" class="forge-open-gameplay-document"
                            on:click=move |_| documents.open(super::authoring_documents::DocumentKind::Gameplay)>"Personnages, objets et objectifs"</button>
                        <super::assistant_ui::AssistantControls state=state host_busy=busy selected_placement=placement_selection
                            on_applied=Callback::new(move |result: AuthoringState| {
                                if observe_or_report(&result, state, status, events, busy, false) { state.set(Some(result)); }
                                workspace_refresh.update(|epoch| *epoch = epoch.wrapping_add(1));
                                record_event(events, "success", "Proposition IA acceptée dans les sources ; sauvegarder la carte pour la conserver.");
                            })/>
                    </section>
                    <section class="authoring-panel" data-authoring-tab="follow-up" hidden=move || active_tab.get() != AuthoringTab::FollowUp>
                        <super::module_export_ui::ModuleExportControls state=state busy=busy/>
                        <super::authoring_playtest_controls::ZoneStartControls state=state busy=busy send=Callback::new(send)/>
                        <super::authoring_history::HistoryControls state=state/>
                        <details><summary>"Aide et raccourcis"</summary>
                            <p>"Ctrl+Entrée applique l’aperçu · Ctrl+S sauvegarde · Ctrl+Z examine l’annulation · Ctrl+Y ou Ctrl+Maj+Z examine le rétablissement. Dans un module, Appliquer confirme l’historique. Les champs de texte gardent leur annulation habituelle."</p>
                            <output>{move || command_timing.get()}</output>
                        </details>
                    </section>
                </div>
                </div>
                <section class="forge-content-document" id="studio-content-document" tabindex="-1"
                    hidden=move || documents.active.get() == super::authoring_documents::DocumentKind::Map
                    aria-label=move || document_title.get()>
                    <header class="forge-document-heading">
                        <button type="button" title="Retour à la carte · Ctrl+Maj+0" aria-keyshortcuts="Control+Shift+0" on:click=move |_| documents.back_to_map()>"Retour à la carte"</button>
                        <super::authoring_gameplay::GameplayDocumentLinks state=state/>
                        <h2>{move || document_title.get()}</h2>
                    </header>
                    <super::authoring_gameplay::GameplayEditor state=state busy=busy send=Callback::new(send)/>
                </section>
                <super::authoring_projection_diagnostics::ProjectionDiagnosticLedger/>
                <details class="gold-review-status forge-event-console" aria-label="Journal des actions">
                    <summary class="forge-event-console-heading"><strong>"Journal des actions"</strong><span>{move || {
                        let issues = events.get().iter().filter(|event| matches!(event.kind, "error" | "warning")).count();
                        if issues == 0 { "Aucun problème signalé".to_owned() } else { forge_core::localization::text("fr", "issues.count", &[], Some(u64::try_from(issues).unwrap_or(u64::MAX))) }
                    }}</span></summary>
                    <output class="forge-event-viewport" aria-live="polite">{move || viewport_status.map(|source| source.get()).unwrap_or_default()}</output>
                    <ol>{move || events.get().into_iter().rev().take(3).map(|event| view! {
                        <li data-kind=event.kind><strong>{super::authoring_feedback::event_kind_label(event.kind)}</strong>" · "{event.message}</li>
                    }).collect_view()}</ol>
                    <details><summary>"Voir les événements précédents"</summary><ol>{move || events.get().into_iter().rev().skip(3).map(|event| view! {
                        <li data-kind=event.kind><strong>{super::authoring_feedback::event_kind_label(event.kind)}</strong>" · "{event.message}</li>
                    }).collect_view()}</ol></details>
                </details>
            </div>
        </details>
    }
}

#[component]
fn AuthoringTabs(
    state: RwSignal<Option<AuthoringState>>,
    active_tab: RwSignal<AuthoringTab>,
    scroll_positions: StoredValue<[i32; 8]>,
    documents: super::authoring_documents::DocumentNavigation,
    asset_browser: super::authoring_assets::AssetBrowserSession,
) -> impl IntoView {
    view! {
        <nav class="authoring-main-tabs" aria-label="Choisir un outil d’édition">
            {AuthoringTab::ALL.into_iter().map(move |tab| view! {
                <button type="button" data-authoring-tab-button=tab.key()
                    title= format!("{} · Ctrl+Maj+{}", tab.label(), tab.index() + 1)
                    aria-keyshortcuts=format!("Control+Shift+{}", tab.index() + 1)
                    disabled=move || !tab.available(state.with(|s| s.as_ref().is_some_and(|s| s.document.is_some())))
                    aria-current=move || if active_tab.get() == tab { "page" } else { "false" }
                    on:click=move |_| {
                        navigate_tab(tab, active_tab, scroll_positions, documents, asset_browser);
                    }><svg class="authoring-tool-icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d=tab.icon()/></svg><span>{tab.label()}</span></button>
            }).collect_view()}
        </nav>
    }
}

fn navigate_tab(
    tab: AuthoringTab,
    active_tab: RwSignal<AuthoringTab>,
    scroll_positions: StoredValue<[i32; 8]>,
    documents: super::authoring_documents::DocumentNavigation,
    asset_browser: super::authoring_assets::AssetBrowserSession,
) {
    if active_tab.get_untracked() != tab {
        asset_browser.close_compact_palette();
    }
    super::authoring_brush_pointer::cancel();
    remember_panel_scroll(scroll_positions, active_tab);
    active_tab.set(tab);
    documents.back_to_map();
}

#[cfg(test)]
mod tab_profile_tests {
    use super::AuthoringTab;

    #[test]
    fn map_tools_require_a_zone_and_global_tools_remain_available() {
        for tab in AuthoringTab::ALL {
            assert!(tab.available(true));
            assert_eq!(
                tab.available(false),
                matches!(tab, AuthoringTab::Project | AuthoringTab::FollowUp)
            );
        }
    }
}

#[component]
fn ExportMenu(
    active_tab: RwSignal<AuthoringTab>,
    scroll_positions: StoredValue<[i32; 8]>,
    layout: super::authoring_dock::PanelLayout,
    documents: super::authoring_documents::DocumentNavigation,
) -> impl IntoView {
    let menu = NodeRef::<leptos::html::Details>::new();
    let trigger = NodeRef::<leptos::html::Summary>::new();
    let close = move || {
        if let Some(menu) = menu.get() {
            let _ = menu.remove_attribute("open");
        }
    };
    let open = move |tab, selector| {
        remember_panel_scroll(scroll_positions, active_tab);
        close();
        documents.back_to_map();
        documents.reveal_panels();
        active_tab.set(tab);
        layout.reveal();
        reveal_surface(selector);
    };
    view! {
        <details class="forge-export-menu" node_ref=menu on:keydown=move |event| {
            if event.key() == "Escape" {
                event.prevent_default();
                event.stop_propagation();
                close();
                if let Some(trigger) = trigger.get() { let _ = trigger.focus(); }
            }
        }>
            <summary node_ref=trigger>"Exporter"</summary>
            <div class="forge-export-options" aria-label="Choisir un export">
                <button type="button" on:click=move |_| open(AuthoringTab::FollowUp,
                    "[data-authoring-tab=\"follow-up\"] .gameplay-module-export")>"Module réutilisable (.orpmod)"</button>
                <button type="button" on:click=move |_| open(AuthoringTab::Project,
                    ".workspace-game-export")>"Jeu avec son launcher"</button>
            </div>
        </details>
    }
}

#[component]
pub(super) fn WorkspaceWelcome() -> impl IntoView {
    let active_tab = expect_context::<RwSignal<AuthoringTab>>();
    // Visibility is driven by the native-session observation, not a fake scene.
    view! {
        <div class="forge-workspace-welcome">
            <div class="forge-welcome-emblem" aria-hidden="true">"F"</div>
            <h2>"Ouvrir votre atelier"</h2>
            <p>"Choisissez un module et une carte, ou créez votre premier module."</p>
            <button type="button" on:click=move |_| {
                active_tab.set(AuthoringTab::Project);
                leptos::leptos_dom::helpers::request_animation_frame(move || {
                    if let Some(element) = web_sys::window().and_then(|w|w.document())
                        .and_then(|d|d.query_selector(".module-map-browser select[aria-label=\"Module\"]").ok().flatten()) {
                        use wasm_bindgen::JsCast;
                        if let Some(element) = element.dyn_ref::<web_sys::HtmlElement>() { let _ = element.focus(); }
                    }
                });
            }>"Choisir ou créer un module"</button>
        </div>
    }
}

fn open_task(
    active_tab: RwSignal<AuthoringTab>,
    layout: super::authoring_dock::PanelLayout,
    documents: super::authoring_documents::DocumentNavigation,
    selector: &str,
) {
    use super::authoring_documents::DocumentKind;
    let kind = match selector {
        ".authoring-gameplay-editor" => Some(DocumentKind::Gameplay),
        ".creator-dialogue-graph" => Some(DocumentKind::Dialogue),
        ".creator-quest-flow" => Some(DocumentKind::Quest),
        ".creator-script-editor" => Some(DocumentKind::Script),
        _ => None,
    };
    if let Some(kind) = kind {
        documents.open(kind);
        return;
    }
    documents.back_to_map();
    documents.reveal_panels();
    active_tab.set(AuthoringTab::Objects);
    layout.reveal();
    reveal_surface(selector);
}

fn reveal_surface(selector: &str) {
    let selector = selector.to_owned();
    leptos::leptos_dom::helpers::request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let Some(element) = document.query_selector(&selector).ok().flatten() else {
            super::authoring_viewport::report("Ouvrez une carte et activez cette surface dans les règles de son module pour utiliser cet outil.".into());
            return;
        };
        let mut ancestor = Some(element.clone());
        while let Some(current) = ancestor {
            if current.tag_name() == "DETAILS" {
                let _ = current.set_attribute("open", "");
            }
            ancestor = current.parent_element();
        }
        element.scroll_into_view();
        let target = if element
            .matches("input,select,button,textarea,[tabindex]")
            .unwrap_or(false)
        {
            Some(element)
        } else {
            element.query_selector("summary").ok().flatten()
        };
        if let Some(target) = target.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = target.focus();
        }
    });
}

fn remember_panel_scroll(positions: StoredValue<[i32; 8]>, active: RwSignal<AuthoringTab>) {
    if let Some(panel) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector(".authoring-panel-scroll")
                .ok()
                .flatten()
        })
    {
        positions.update_value(|positions| {
            positions[active.get_untracked().index()] = panel.scroll_top();
        });
    }
}

pub(crate) fn request_command_id(request: &AuthoringRequest) -> Option<CommandId> {
    match request {
        AuthoringRequest::Preview { request } | AuthoringRequest::Apply { request } => {
            Some(request.command_id)
        }
        AuthoringRequest::PreviewZone { request } | AuthoringRequest::ApplyZone { request } => {
            Some(request.command_id)
        }
        AuthoringRequest::PreviewModuleCreator { command_id, .. }
        | AuthoringRequest::PreviewModuleHistory { command_id, .. } => Some(*command_id),
        AuthoringRequest::ApplyModuleCreator { review } => Some(review.request.command_id),
        AuthoringRequest::ApplyModuleHistory { request } => Some(request.command_id),
        _ => None,
    }
}

#[component]
fn TerrainEditControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Result<AuthoringRequest, String>>,
) -> impl IntoView {
    let paint = RwSignal::new(false);
    view! {
        <div class="gold-subtools">
            <button aria-pressed=move || (!paint.get()).to_string() on:click=move |_| { super::authoring_brush_pointer::cancel(); paint.set(false); }>"Sculpter"</button>
            <button aria-pressed=move || paint.get().to_string() on:click=move |_| { super::authoring_brush_pointer::cancel(); paint.set(true); }>"Peindre"</button>
        </div>
        <fieldset class="authoring-brush-gate" disabled=move || busy.get() || state.get().is_none_or(|s| s.document.is_none() || s.playtest_hash.is_some())>
            <div hidden=move || paint.get()>
            <super::authoring_brush::BrushControls on_preview=Callback::new(move |brush| send.run(prepare_brush(state.get_untracked(), brush))) />
            <calibrated_relief::CalibratedReliefControls state=state send=send />
            </div><div hidden=move || !paint.get()>
            <super::authoring_materials::MaterialControls state=state on_preview=Callback::new(move |result: Result<TerrainEdit, String>| send.run(result.and_then(|edit| prepare_edit(state.get_untracked(), TerrainAction::Edit(edit)))))/>
            </div>
        </fieldset>
    }
}

#[component]
pub(super) fn VegetationDensityControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    vegetation_selection: RwSignal<String>,
    send: Callback<Result<AuthoringRequest, String>>,
) -> impl IntoView {
    view! {
        <fieldset class="authoring-brush-gate" disabled=move || busy.get() || state.get().is_none_or(|s| s.zone_head.is_none() || s.playtest_hash.is_some())>
            <super::authoring_density::DensityControls state=state selected=vegetation_selection on_command=send/>
        </fieldset>
    }
}

fn bind_vegetation_selection(state: RwSignal<Option<AuthoringState>>) -> RwSignal<String> {
    let selected = RwSignal::new(String::new());
    Effect::new(move |previous: Option<Option<forge_core::AreaId>>| {
        let head = state.get().and_then(|s| s.zone_head);
        let area = head.as_ref().map(|h| h.base.terrain.area_id);
        let key = selected.get_untracked();
        let exists = head
            .as_ref()
            .and_then(|h| h.base.vegetation.as_ref())
            .is_some_and(|v| v.layers.iter().any(|l| l.id.to_string() == key));
        if previous != Some(area) || (!key.is_empty() && !exists) {
            selected.set(String::new());
        }
        area
    });
    selected
}

async fn invoke_authoring(request: AuthoringRequest) -> Result<StudioResponse, String> {
    super::web::invoke_tauri(&StudioCommand::Authoring {
        request: Box::new(request),
    })
    .await
}

async fn invoke_timed(
    request: AuthoringRequest,
    timing: RwSignal<String>,
) -> Result<StudioResponse, String> {
    let started = web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now());
    let result = invoke_authoring(request).await;
    timing.set(command_elapsed(started));
    result
}

fn command_elapsed(started: Option<f64>) -> String {
    let ended = web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now());
    match started.zip(ended) {
        Some((start, end)) if end >= start => format!(
            "Dernier appel natif terminé en {:.1} ms — transport et traitement inclus ; projection 3D exclue, succès non déduit.",
            end - start
        ),
        _ => "Durée de commande indisponible.".into(),
    }
}

fn replace_session_projection(
    result: AuthoringState,
    state: RwSignal<Option<AuthoringState>>,
    status: RwSignal<String>,
    events: RwSignal<Vec<ActionEvent>>,
    busy: RwSignal<bool>,
) {
    // A different session is not the next revision of the existing terrain.
    // Invalidate only after host acceptance; never enqueue its document into
    // the old Bevy world. The fresh mount inspects the retained native session.
    super::authoring_viewport::observe(None);
    super::authoring_viewport::npc_markers::observe(None);
    state.set(Some(result));
    status.set("Changement de session : reconstruction de la projection".into());
    match reload_projection() {
        Ok(()) => record_event(events, "info", &status.get_untracked()),
        Err(error) => {
            record_event(events, "error", &error);
            status.set(error);
        }
    }
    busy.set(false);
}

fn refreshes_workspace(request: &AuthoringRequest) -> bool {
    matches!(
        request,
        AuthoringRequest::Save
            | AuthoringRequest::CompactZoneArchive { .. }
            | AuthoringRequest::ApplyZone { .. }
            | AuthoringRequest::ApplyModuleCreator { .. }
            | AuthoringRequest::ApplyModuleHistory { .. }
            | AuthoringRequest::OpenManaged { .. }
            | AuthoringRequest::Close
    )
}

fn notify_workspace(refresh: bool, generation: RwSignal<u64>) {
    if refresh {
        generation.update(|value| *value = value.wrapping_add(1));
    }
}

fn observe_or_report(
    result: &AuthoringState,
    state: RwSignal<Option<AuthoringState>>,
    status: RwSignal<String>,
    events: RwSignal<Vec<ActionEvent>>,
    busy: RwSignal<bool>,
    replace_viewport: bool,
) -> bool {
    if replace_viewport {
        replace_session_projection(result.clone(), state, status, events, busy);
        return false;
    }
    if let Err(error) = observe_result(result) {
        record_event(events, "warning", &error);
        status.set(error);
        state.set(Some(result.clone()));
        busy.set(false);
        return false;
    }
    true
}

fn pending_preview(request: &AuthoringRequest) -> Option<AuthoringRequest> {
    match request {
        AuthoringRequest::Preview { .. }
        | AuthoringRequest::PreviewZone { .. }
        | AuthoringRequest::PreviewModuleCreator { .. }
        | AuthoringRequest::PreviewModuleHistory { .. } => Some(request.clone()),
        _ => None,
    }
}

fn connect_preview_cancel(
    authoring_route: bool,
    cancelled: RwSignal<bool>,
    preview: RwSignal<Option<AuthoringRequest>>,
    difference: RwSignal<String>,
    status: RwSignal<String>,
    events: RwSignal<Vec<ActionEvent>>,
) -> Callback<()> {
    let callback = Callback::new(move |()| {
        cancelled.set(true);
        if preview.get_untracked().is_some() {
            let message = "Aperçu abandonné ; carte appliquée inchangée.".to_owned();
            status.set(message.clone());
            record_event(events, "info", &message);
        }
        super::authoring_brush_pointer::set_preview_ready(false);
        preview.set(None);
        difference.set(String::new());
        super::authoring_assets::cancel_preview();
        super::authoring_preview::clear();
    });
    if authoring_route {
        super::authoring_shortcuts::install_cancel(callback);
    }
    callback
}

pub(super) fn restore_button_focus(trigger: NodeRef<leptos::html::Button>) {
    leptos::leptos_dom::helpers::request_animation_frame(move || {
        let Some(button) = trigger.try_get_untracked().flatten() else {
            return;
        };
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        if button.is_connected()
            && !button.disabled()
            && document
                .active_element()
                .is_none_or(|active| active.tag_name() == "BODY")
        {
            let _ = button.focus();
        }
    });
}

#[component]
fn CommandBar(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    preview: RwSignal<Option<AuthoringRequest>>,
    difference: RwSignal<String>,
    events: RwSignal<Vec<ActionEvent>>,
    save_issue: RwSignal<Option<String>>,
    send: Callback<Result<AuthoringRequest, String>>,
    cancel_preview: Callback<()>,
) -> impl IntoView {
    let drafts = expect_context::<DraftRegistry>();
    let map_npcs = use_context::<super::authoring_gameplay::MapNpcNavigation>();
    let documents = expect_context::<super::authoring_documents::DocumentNavigation>();
    let issue = Memo::new(move |_| {
        visible_action_issues(
            save_issue.get(),
            events.with(|events| latest_action_issue(events)),
        )
    });
    let save_button = NodeRef::<leptos::html::Button>::new();
    let return_to_save = RwSignal::new(false);
    Effect::new(move |previous: Option<bool>| {
        let waiting = busy.get();
        if previous == Some(true) && !waiting && return_to_save.get_untracked() {
            return_to_save.set(false);
            restore_button_focus(save_button);
        }
        waiting
    });
    let promotion_ready = super::authoring_vegetation::bind_promotion_ready();
    let apply_error = move || {
        let _ = promotion_ready.get();
        preview.get().and_then(|request| {
            super::authoring_vegetation::check_promotion_apply(state.get().as_ref(), &request).err()
        })
    };
    view! {
        <div class="authoring-command-bar" role="group" aria-label="Actions de la carte courante">
            {map_npcs.map(|markers| view! {
                <button type="button" class="forge-map-npc-toggle" aria-pressed=move || markers.visible.get().to_string()
                    hidden=move || documents.active.get() != super::authoring_documents::DocumentKind::Map
                    disabled=move || state.with(|current| current.as_ref().is_none_or(|session| session.document.is_none()))
                    on:click=move |_| markers.visible.update(|visible| *visible = !*visible)>"Repères PNJ"</button>
            })}
            <button class="authoring-apply" title="Appliquer la retouche prévisualisée · Ctrl+Entrée" disabled=move || busy.get() || preview.get().is_none() || apply_error().is_some() on:click=move |_| send.run(preview.get_untracked().ok_or_else(|| "Prévisualiser une retouche d’abord".into()))>"Appliquer"</button>
            <output aria-live="polite" hidden=move || apply_error().is_none()>{move || apply_error().unwrap_or_default()}</output>
            <button title="Ctrl+Z · examiner l’annulation, puis Appliquer pour confirmer dans un module" disabled=move || busy.get() || preview.get().is_some() || state.get().is_none_or(|s| !super::authoring_history_request::available(&s, false)) on:click=move |_| send.run(prepare_edit(state.get_untracked(), TerrainAction::Undo))>{move ||if state.get().is_some_and(|state|state.module_creator_context.is_some()) {"Examiner l’annulation"}else{"Annuler"}}</button>
            <button title="Ctrl+Y · examiner le rétablissement, puis Appliquer pour confirmer dans un module" disabled=move || busy.get() || preview.get().is_some() || state.get().is_none_or(|s| !super::authoring_history_request::available(&s, true)) on:click=move |_| send.run(prepare_edit(state.get_untracked(), TerrainAction::Redo))>{move ||if state.get().is_some_and(|state|state.module_creator_context.is_some()) {"Examiner le rétablissement"}else{"Rétablir"}}</button>
            <button node_ref=save_button title="Enregistrer les retouches appliquées · Ctrl+S" disabled=move || busy.get() || preview.get().is_some() || state.get().is_none_or(|s| s.document.is_none() || s.playtest_hash.is_some()) on:click=move |_| {
                return_to_save.set(save_button.get_untracked().is_some_and(|button| {
                    button.matches(":focus").unwrap_or(false)
                }));
                send.run(Ok(AuthoringRequest::Save));
            }>"Sauvegarder"</button>
            <span class="gold-save-state" aria-live="polite">{move || if preview.get().is_some() { "Aperçu conservé pour la retouche examinée · Appliquer ou Abandonner avant une nouvelle proposition." } else if state.get().is_some_and(|s| s.dirty) { "Retouches appliquées · non sauvegardées ; les brouillons doivent être examinés séparément" } else if !drafts.dirty.get().is_empty() { "Brouillons locaux · non examinés et non sauvegardés" } else if state.get().is_some_and(|s| s.document.is_some()) { "Carte sauvegardée" } else { "Aucune carte ouverte" }}</span>
            <button hidden=move || preview.get().is_none() on:click=move |_| cancel_preview.run(())>"Abandonner l’aperçu"</button>
            <button hidden=move ||!drafts.is_dirty() disabled=move ||busy.get() ||preview.get().is_some()
                title="Restaurer les champs non examinés depuis leurs versions appliquées ; les modifications déjà appliquées sont conservées"
                on:click=move |_|drafts.reset.update(|generation|*generation=generation.wrapping_add(1))>"Abandonner les brouillons"</button>
            <output class="authoring-command-diff" aria-live="polite" hidden=move || difference.get().is_empty()>{move || difference.get()}</output>
            <output class="authoring-command-issue" aria-live="polite">{move || issue.get().unwrap_or_default()}</output>
        </div>
    }
}

fn accepted_request(
    request: Result<AuthoringRequest, String>,
    status: RwSignal<String>,
    state: RwSignal<Option<AuthoringState>>,
    events: RwSignal<Vec<ActionEvent>>,
) -> Option<AuthoringRequest> {
    let request = request.and_then(|request| {
        super::authoring_vegetation::check_promotion_apply(
            state.get_untracked().as_ref(),
            &request,
        )?;
        Ok(request)
    });
    match request {
        Ok(request) => Some(request),
        Err(error) => {
            record_event(events, "error", &error);
            status.set(error);
            None
        }
    }
}

fn restore_session(authoring_route: bool, send: Callback<Result<AuthoringRequest, String>>) {
    // Restore once per mount, without creating or saving. send reads untracked.
    Effect::new(move |_| {
        if authoring_route {
            send.run(Ok(AuthoringRequest::Inspect));
        }
    });
}

fn observe_result(state: &AuthoringState) -> Result<(), String> {
    super::authoring_raster::observe(state);
    super::authoring_viewport::npc_markers::observe(
        state
            .zone_head
            .as_ref()
            .and_then(|head| head.corrections.gameplay.as_deref()),
    );
    let terrain = super::authoring_scene::observe(state)?;
    super::authoring_vegetation::observe(state);
    super::authoring_path_projection::observe(state);
    super::authoring_building_projection::observe(state);
    super::authoring_assets::placements::observe(state);
    super::authoring_viewport::observe(terrain.as_ref());
    Ok(())
}

fn connect_shortcuts(
    authoring_route: bool,
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    status: RwSignal<String>,
    events: RwSignal<Vec<ActionEvent>>,
    preview: RwSignal<Option<AuthoringRequest>>,
    send: Callback<Result<AuthoringRequest, String>>,
    active_tab: RwSignal<AuthoringTab>,
    scroll_positions: StoredValue<[i32; 8]>,
    documents: super::authoring_documents::DocumentNavigation,
    asset_browser: super::authoring_assets::AssetBrowserSession,
) {
    if !authoring_route {
        return;
    }
    super::authoring_shortcuts::install(Callback::new(move |shortcut| {
        if busy.get_untracked() {
            return;
        }
        match shortcut {
            super::editor_shortcut::EditorShortcut::ReturnToMap => {
                documents.back_to_map();
                return;
            }
            super::editor_shortcut::EditorShortcut::Navigate(index) => {
                if let Some(tab) = AuthoringTab::ALL.get(usize::from(index)).copied()
                    && tab.available(
                        state.with_untracked(|s| s.as_ref().is_some_and(|s| s.document.is_some())),
                    )
                {
                    navigate_tab(tab, active_tab, scroll_positions, documents, asset_browser);
                } else {
                    let message = "Ouvrir une carte pour accéder à cet outil.";
                    record_event(events, "warning", message);
                    status.set(message.into());
                }
                return;
            }
            _ => {}
        }
        let apply = if shortcut == super::editor_shortcut::EditorShortcut::Apply {
            preview.get_untracked()
        } else {
            None
        };
        match shortcut_request(state.get_untracked(), shortcut, apply) {
            Ok(request) => {
                super::authoring_brush_pointer::cancel();
                super::authoring_camera::cancel();
                send.run(Ok(request));
            }
            Err(reason) => {
                record_event(events, "warning", &reason);
                status.set(reason);
            }
        }
    }));
}

fn shortcut_request(
    state: Option<AuthoringState>,
    shortcut: super::editor_shortcut::EditorShortcut,
    preview: Option<AuthoringRequest>,
) -> Result<AuthoringRequest, String> {
    use super::editor_shortcut::EditorShortcut;
    let current = state.as_ref().ok_or("Aucune session disponible")?;
    if current.document.is_none() {
        return Err("Ouvrir une zone avant d’utiliser les raccourcis d’édition".into());
    }
    if current.playtest_hash.is_some() {
        return Err("Revenir à l’édition avant de sauvegarder ou modifier la zone".into());
    }
    match shortcut {
        EditorShortcut::Apply => preview
            .filter(|r| {
                matches!(
                    r,
                    AuthoringRequest::Apply { .. }
                        | AuthoringRequest::ApplyZone { .. }
                        | AuthoringRequest::ApplyModuleCreator { .. }
                        | AuthoringRequest::ApplyModuleHistory { .. }
                )
            })
            .ok_or_else(|| "Prévisualiser une retouche avant Ctrl+Entrée".into()),
        EditorShortcut::Save => Ok(AuthoringRequest::Save),
        EditorShortcut::Undo if super::authoring_history_request::available(current, false) => {
            prepare_edit(state, TerrainAction::Undo)
        }
        EditorShortcut::Redo if super::authoring_history_request::available(current, true) => {
            prepare_edit(state, TerrainAction::Redo)
        }
        _ => Err("Aucune retouche à annuler ou rétablir".into()),
    }
}

fn replaces_projection(request: &AuthoringRequest) -> bool {
    super::authoring_viewport::requested()
        && super::authoring_viewport::has_projection()
        && matches!(
            request,
            AuthoringRequest::Create { .. }
                | AuthoringRequest::CreateZone { .. }
                | AuthoringRequest::Open { .. }
                | AuthoringRequest::OpenManaged { .. }
                | AuthoringRequest::BeginZoneMigration { .. }
                | AuthoringRequest::Close
                | AuthoringRequest::StartPlaytest { .. }
                | AuthoringRequest::StartPlaytestAt { .. }
                | AuthoringRequest::StopPlaytest { .. }
        )
}

fn session_status(state: &AuthoringState) -> &'static str {
    if state.playtest_hash.is_some() {
        "Playtest · sources gelées, aucune sauvegarde implicite"
    } else if state.document.is_none() {
        "Aucune carte ouverte"
    } else if state.dirty {
        "Retouches non sauvegardées"
    } else {
        "Carte sauvegardée · brouillons locaux non inclus"
    }
}

fn prepare_brush(
    state: Option<AuthoringState>,
    brush: Result<forge_world::terrain_brush_stroke::TerrainBrushStroke, String>,
) -> Result<AuthoringRequest, String> {
    let brush = brush?;
    let document = state
        .as_ref()
        .and_then(|state| state.document.as_ref())
        .ok_or("Ouvrir une zone avant de peindre son relief")?;
    let head = state.as_ref().and_then(|s| s.zone_head.as_ref());
    let edit = if document.sampled_source.is_some() {
        let visible = head.map_or_else(|| Ok(document.clone()), super::authoring_scene::terrain)?;
        let bytes = super::authoring_raster::source_bytes(&visible)?;
        let plan =
            forge_world::sampled_terrain::SampledTerrainPlan::from_document(&visible, &bytes)
                .map_err(|error| error.to_string())?;
        match head {
            Some(head) => {
                forge_world::river_projection::prepare_sampled_brush(head, &brush, &plan)?
            }
            None => brush.prepare_sampled(&plan)?,
        }
    } else {
        match head {
            Some(head) => forge_world::river_projection::prepare_brush(head, &brush)?,
            None => brush.prepare(document)?,
        }
    };
    prepare_edit(state, TerrainAction::Edit(edit))
}

fn reload_projection() -> Result<(), String> {
    web_sys::window()
        .ok_or_else(|| "Fenêtre navigateur indisponible".to_owned())?
        .location()
        .reload()
        .map_err(|error| format!("Rechargement de la projection refusé : {error:?}"))
}

fn edit_label(edit: &TerrainEdit) -> String {
    match edit {
        TerrainEdit::SetHeightDeltas { samples } => {
            format!("Relief : {} échantillons retouchés", samples.len())
        }
        TerrainEdit::SetSchemaVersion { version } => {
            format!("Migration explicite vers le format terrain v{version}")
        }
        TerrainEdit::SetMaterialOverrides { samples } => {
            format!("Matériaux : {} cases corrigées", samples.len())
        }
        TerrainEdit::Rename { name } => format!("Nom : {name}"),
        TerrainEdit::SetBaseElevation { metres } => format!("Altitude : {metres} m"),
    }
}

fn preview_difference(
    state: &AuthoringState,
    receipt: &forge_project::terrain_edit::TerrainEditReceipt,
) -> String {
    format!(
        "{} → {}{}",
        edit_label(&receipt.inverse),
        edit_label(&receipt.applied),
        super::authoring_preview::prepare(state, receipt)
    )
}

fn prepare_edit(
    state: Option<AuthoringState>,
    action: TerrainAction,
) -> Result<AuthoringRequest, String> {
    let state = state.ok_or("Aucune session disponible")?;
    if matches!(action, TerrainAction::Undo | TerrainAction::Redo) {
        return super::authoring_history_request::prepare(
            &state,
            matches!(action, TerrainAction::Redo),
        );
    }
    if let Some(head) = state.zone_head {
        return super::authoring_zone::prepare_terrain(&head, action);
    }
    let document = state
        .document
        .ok_or("Ouvrir une zone avant de la retoucher")?;
    let hash = document.content_hash().map_err(|error| error.to_string())?;
    let identity = serde_json::to_string(&(hash, &action)).map_err(|error| error.to_string())?;
    let is_edit = matches!(action, TerrainAction::Edit(_));
    let request = TerrainEditRequest {
        command_id: CommandId::deterministic(identity),
        expected_revision: document.revision,
        expected_hash: hash,
        action,
    };
    Ok(if is_edit {
        AuthoringRequest::Preview { request }
    } else {
        AuthoringRequest::Apply { request }
    })
}

fn reviewed_preview(
    state: &AuthoringState,
    request: Option<&AuthoringRequest>,
) -> Option<(AuthoringRequest, String)> {
    match request? {
        AuthoringRequest::Preview { request } => {
            let receipt = state.receipt.as_ref().filter(|r| r.request == *request)?;
            Some((
                AuthoringRequest::Apply {
                    request: request.clone(),
                },
                preview_difference(state, receipt),
            ))
        }
        AuthoringRequest::PreviewZone { request } => {
            let receipt = state
                .zone_receipt
                .as_ref()
                .filter(|r| r.request == *request)?;
            Some((
                AuthoringRequest::ApplyZone {
                    request: request.clone(),
                },
                super::authoring_zone::preview_label(state, receipt),
            ))
        }
        AuthoringRequest::PreviewModuleCreator { command_id, .. } => {
            let review = state
                .module_creator_review
                .as_ref()
                .filter(|review| review.request.command_id == *command_id)?;
            let names = state
                .module_creator_affected
                .iter()
                .map(|zone| zone.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Some((
                AuthoringRequest::ApplyModuleCreator {
                    review: Box::new(review.clone()),
                },
                format!(
                    "Configuration commune du module · {} carte(s) mise(s) à jour : {}. Les contenus masqués sont conservés.",
                    review.changed_areas.len(),
                    names
                ),
            ))
        }
        AuthoringRequest::PreviewModuleHistory {
            command_id, redo, ..
        } => {
            let receipt = state
                .module_history_receipt
                .as_ref()
                .filter(|receipt| receipt.request.command_id == *command_id)?;
            Some((
                AuthoringRequest::ApplyModuleHistory {
                    request: Box::new(receipt.request.clone()),
                },
                format!(
                    "{} de la dernière opération du module, sur toutes ses cartes concernées.",
                    if *redo {
                        "Rétablissement"
                    } else {
                        "Annulation"
                    }
                ),
            ))
        }
        _ => None,
    }
}
