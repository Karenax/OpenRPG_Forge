//! Isolated authoring viewport: never labels the proof valley as the edited zone.
pub(crate) mod npc_markers;

use bevy::prelude::*;
use forge_core::ContentHash;
use forge_project::TerrainDocument;
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::VecDeque;

thread_local! {
    static SOURCE: RefCell<Option<ContentHash>> = const { RefCell::new(None) };
    static STATUS: RefCell<Option<WriteSignal<String>>> = const { RefCell::new(None) };
    static UPDATES: RefCell<VecDeque<TerrainDocument>> = const { RefCell::new(VecDeque::new()) };
    static INVALIDATED: RefCell<bool> = const { RefCell::new(false) };
    static DOCUMENT: RefCell<Option<TerrainDocument>> = const { RefCell::new(None) };
    static SAMPLED_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub(crate) fn imported_document() -> Option<TerrainDocument> {
    DOCUMENT.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|d| d.sampled_source.is_some())
            .cloned()
    })
}

pub(super) fn can_preview_asset() -> bool {
    can_project_sources()
        && SAMPLED_READY.with(std::cell::Cell::get)
        && !super::authoring_native_game::paused()
}

pub(crate) fn sampled_ready(ready: bool) {
    SAMPLED_READY.with(|value| value.set(ready));
}

/// Source reconstruction continues while collisions and editing tools are unavailable.
pub(super) fn can_project_sources() -> bool {
    has_projection() && !INVALIDATED.with(|slot| *slot.borrow())
}

pub(super) fn requested() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| {
            query
                .trim_start_matches('?')
                .split('&')
                .any(|part| part == "authoring=1")
        })
}

/// A session replacement must dispose the old WebGPU app, not run a second one.
pub(super) fn has_projection() -> bool {
    SOURCE.with(|slot| slot.borrow().is_some())
}

pub(crate) fn report(message: String) {
    if INVALIDATED.with(|slot| *slot.borrow()) {
        super::authoring_loading::finish();
    }
    STATUS.with(|slot| {
        if let Some(status) = *slot.borrow() {
            let _ = status.try_set(message);
        }
    });
}

#[component]
pub fn AuthoringWorkspace() -> impl IntoView {
    super::authoring_native_game::initialize();
    let active_tool = RwSignal::new(super::authoring_controls::AuthoringTab::Project);
    provide_context(active_tool);
    let atelier = super::atelier_ui::Link::new();
    provide_context(atelier);
    let documents = super::authoring_documents::DocumentNavigation::new();
    provide_context(documents);
    provide_context(super::authoring_gameplay::GameplayNavigation::new());
    let map_npcs = super::authoring_gameplay::MapNpcNavigation::new();
    provide_context(map_npcs);
    super::authoring_shortcuts::listen_workspace();
    let (status, set_status) =
        signal("Créer, ouvrir ou relire une session pour afficher son terrain.".to_owned());
    provide_context(status);
    provide_context(super::authoring_assets::ModelPaletteOpen(RwSignal::new(
        false,
    )));
    STATUS.with(|slot| slot.replace(Some(set_status)));
    on_cleanup(move || {
        STATUS.with(|slot| {
            if *slot.borrow() == Some(set_status) {
                slot.replace(None);
            }
        });
    });
    view! {
        <main class="authoring-shell" data-game-paused=move || super::authoring_native_game::paused().to_string()
            data-authoring-document=move || documents.active.get().key()
            data-dual-screen=move || atelier.open.get().to_string()
            data-map-only=move || atelier.map_only.get().to_string()
            on:mousemove=move |event| super::authoring_assets::catalog_drop::motion(&event)
            on:mouseup=move |event| super::authoring_assets::catalog_drop::receive(&event)
            on:mouseleave=move |_| super::authoring_assets::catalog_drop::cancel()
            on:dragover=move |event| event.prevent_default()
            on:drop=move |event| event.prevent_default()>
            <a class="studio-skip-link" href="#studio-authoring-view">"Aller à la carte"</a>
            <header class="topbar">
                <h1>"OpenRPG Forge"</h1><span class="authoring-brand-caption">"Atelier de création"</span>
                <div inert=super::authoring_native_game::paused class="forge-asset-actions">
                    <super::asset_library_ui::LibraryLauncher/>
                    <crate::asset_import_ui::AssetImportLauncher/>
                </div>
                <super::atelier_ui::WindowControls link=atelier/>
                <details class="forge-technical-menu"><summary>"Aide & diagnostics"</summary>
                    <div><p>"Ces pages rechargent l’atelier. Examinez vos brouillons, appliquez puis sauvegardez avant de naviguer ; les champs locaux ne seront pas conservés."</p>
                    <a href="?authoring=1">"Recharger la projection"</a>
                    <a href="?scene=gate0">"Scènes de preuve"</a></div>
                </details>
            </header>
            <div class="authoring-body">
                <aside class="authoring-tools" aria-label="Outils de carte"
                    inert=super::authoring_native_game::paused>
                    <super::authoring_controls::AuthoringControls/>
                </aside>
                <section class="authoring-view" id="studio-authoring-view" tabindex="-1" aria-label="Terrain édité"
                    hidden=move || documents.active.get() != super::authoring_documents::DocumentKind::Map>
                    <super::authoring_camera::CameraControls/>
                    <details class="gold-view-settings"><summary>"Affichage et diagnostics"</summary>
                    <super::authoring_render_metrics::ViewportMetrics/>
                    <super::authoring_lighting::LightingControls/>
                    <details class="authoring-viewport-info"><summary>"État technique de l’eau"</summary>
                        <super::authoring_scene::WaterStatus/>
                    </details>
                    <output class="authoring-status" aria-live="polite">{move || status.get()}</output>
                    </details>
                    <div class="authoring-canvas-wrap">
                    <super::authoring_controls::WorkspaceWelcome/>
                    <super::authoring_loading::MapLoading/>
                    <super::authoring_native_game::PausedView/>
                    <super::authoring_brush_pointer::ToolMode/>
                    <super::authoring_compass::CompassHud/>
                    <super::authoring_compass::AxisHud/>
                    <super::authoring_assets::placements::gizmo::HandlesHud/>
                    <MapCanvas/>
                    <npc_markers::MapNpcMarkers visible=map_npcs.visible on_open=map_npcs.open documents/>
                    </div>
                </section>
            </div>
        </main>
    }
}

#[component]
fn MapCanvas() -> impl IntoView {
    use super::authoring_assets::placements::gizmo::{Phase, pointer};
    use super::{authoring_brush_pointer, authoring_camera, authoring_path_guides};

    let palette_open = expect_context::<super::authoring_assets::ModelPaletteOpen>().0;
    view! {
        <canvas id="forge-authoring-canvas" tabindex="0" aria-label="Vue 3D de la carte" aria-describedby="forge-camera-help"
            on:mousemove=move |event| {
                authoring_camera::motion(&event);
                if palette_open.get_untracked() {
                    return;
                }
                npc_markers::hover(&event);
                pointer(&event, Phase::Move);
                authoring_brush_pointer::observe(&event, false);
            }
            on:mousedown=move |event| {
                if event.button() == 0 && palette_open.get_untracked() {
                    event.prevent_default();
                    return;
                }
                if authoring_brush_pointer::ready_for_tool()
                    && !authoring_brush_pointer::placement_owns_primary_click() {
                    authoring_path_guides::press(&event);
                    pointer(&event, Phase::Down);
                }
                authoring_camera::press(&event);
                authoring_brush_pointer::press(&event);
                npc_markers::begin_click(&event);
            }
            on:mouseup=move |event| {
                if palette_open.get_untracked() {
                    return;
                }
                pointer(&event, Phase::Up);
                authoring_brush_pointer::release(&event);
            }
            on:mouseleave=move |event| {
                npc_markers::leave(&event);
                suspend_tools();
            }
            on:blur=move |_| suspend_tools()
            on:wheel=move |event| authoring_camera::wheel(&event)
            on:contextmenu=move |event| event.prevent_default()
            on:click=move |event| {
                if !palette_open.get_untracked() && !npc_markers::open_at(&event) {
                    authoring_brush_pointer::observe(&event, true);
                }
            }
            on:keydown=move |event| canvas_key(&event, palette_open.get_untracked())></canvas>
    }
}

fn canvas_key(event: &web_sys::KeyboardEvent, palette_open: bool) {
    if super::authoring_camera::key(event) {
        return;
    }
    if !palette_open
        && !super::authoring_brush_pointer::placement_owns_primary_click()
        && !event.ctrl_key()
        && !event.alt_key()
        && !event.meta_key()
        && super::authoring_paths::drawing_key(&event.key())
    {
        event.prevent_default();
        event.stop_propagation();
        return;
    }
    if event.key() == "Escape" {
        cancel_tools();
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "Map observation keeps invalidation, source readiness and loading errors ordered"
)]
pub(super) fn observe(document: Option<&TerrainDocument>) {
    use crate::authoring_assets::imported_buildings::{ProjectionResources, ensure_for_projection};

    if !requested() {
        return;
    }
    DOCUMENT.with(|slot| slot.replace(document.cloned()));
    let Some(document) = document else {
        super::authoring_loading::finish();
        super::authoring_assets::cancel_preview();
        if SOURCE.with(|slot| slot.borrow().is_some()) {
            INVALIDATED.with(|slot| slot.replace(true));
        }
        UPDATES.with(|slot| slot.borrow_mut().clear());
        report("Aucune session ouverte. Toute projection précédente est périmée.".into());
        return;
    };
    if INVALIDATED.with(|slot| *slot.borrow()) {
        report("Projection invalidée : recharger cet espace puis relire la session native.".into());
        return;
    }
    let hash = match document.content_hash() {
        Ok(hash) => hash,
        Err(error) => {
            report(error.to_string());
            return;
        }
    };
    if let Some(previous) = SOURCE.with(|slot| *slot.borrow()) {
        if previous != hash {
            super::authoring_assets::cancel_preview();
            super::authoring_brush_pointer::suspend();
            let accepted = UPDATES.with(|slot| {
                let mut queue = slot.borrow_mut();
                if queue.len() >= 64 {
                    return false;
                }
                queue.push_back(document.clone());
                true
            });
            if accepted {
                SOURCE.with(|slot| slot.replace(Some(hash)));
                report(
                    "Retouche en attente de projection et de vérification des collisions.".into(),
                );
            } else {
                INVALIDATED.with(|slot| slot.replace(true));
                UPDATES.with(|slot| slot.borrow_mut().clear());
                report("File de projection saturée : recharger puis relire la session.".into());
            }
        }
        return;
    }
    if super::web::browser_gpu().is_err() {
        super::authoring_loading::finish();
        report("Vue 3D indisponible. Ouvrez le Studio dans un environnement compatible WebGPU pour afficher la carte.".into());
        return;
    }
    if document.sampled_source.is_some() {
        super::authoring_loading::begin("Préparation du terrain, des modèles et des textures…");
        let resources = match ensure_for_projection(document) {
            Ok(resources) => resources,
            Err(error) => {
                super::authoring_loading::finish();
                report(error);
                return;
            }
        };
        let result = match resources {
            ProjectionResources::Canonical => crate::authoring_sampled_viewport::launch(document),
            ProjectionResources::Library => {
                crate::authoring_imported_terrain::launch(document.clone())
            }
            ProjectionResources::Loading => return,
        };
        if let Err(error) = result {
            super::authoring_loading::finish();
            report(error);
            return;
        }
        SOURCE.with(|slot| slot.replace(Some(hash)));
        return;
    }
    if let Err(error) = forge_world::TerrainGenerationPlan::from_document(document) {
        super::authoring_loading::finish();
        report(format!("Terrain non projetable : {error}"));
        return;
    }
    SOURCE.with(|slot| slot.replace(Some(hash)));
    report("Préparation de l’affichage de la carte…".into());
    launch_viewport(document.clone());
}

pub(crate) fn retry_imported() {
    if has_projection() {
        return;
    }
    let document = DOCUMENT.with(|slot| slot.borrow().clone());
    if document
        .as_ref()
        .is_some_and(|d| d.sampled_source.is_some())
    {
        observe(document.as_ref());
    }
}

pub(crate) fn latest_imported_update() -> Option<TerrainDocument> {
    UPDATES.with(|slot| {
        let mut queue = slot.borrow_mut();
        let latest = queue.pop_back();
        queue.clear();
        latest
    })
}

pub(crate) fn imported_failure(error: &str) {
    super::authoring_loading::finish();
    INVALIDATED.with(|slot| slot.replace(true));
    UPDATES.with(|slot| slot.borrow_mut().clear());
    super::authoring_brush_pointer::suspend();
    report(format!(
        "Projection importée refusée : {error}. Recharger la projection."
    ));
}

fn launch_viewport(terrain: TerrainDocument) {
    let plugin = forge_engine::VisualValleyPlugin::new(terrain.clone())
        .with_automation(forge_engine::RuntimeAutomation::default());
    wasm_bindgen_futures::spawn_local(async move {
        let mut app = App::new();
        super::authoring_geometry_diagnostics::install(&mut app);
        super::authoring_camera_diagnostic::install(&mut app);
        super::authoring_assets::preview::register(&mut app);
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Forge · terrain édité".into(),
                canvas: Some("#forge-authoring-canvas".into()),
                fit_canvas_to_parent: true,
                prevent_default_event_handling: false,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(forge_engine::source_fragment::SourceFragmentPlugin)
        .add_plugins(forge_engine::source_graph::SourceGraphPlugin)
        .add_plugins(plugin)
        .insert_resource(forge_engine::DiagnosticsOverlaySettings { visible: false })
        .insert_resource(forge_engine::DiagnosticsOverlayTitle(
            "OpenRPG Forge · Terrain auteur / Gate 2".into(),
        ))
        .init_resource::<forge_engine::TerrainBrushCursor>()
        .add_systems(
            PostUpdate,
            (
                super::authoring_brush_pointer::input,
                forge_engine::update_terrain_brush_cursor,
                super::authoring_brush_pointer::picked,
            )
                .chain()
                .after(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(Update, project_edits)
        .add_systems(Update, super::authoring_preview::draw)
        .add_systems(Update, super::authoring_camera::navigate);
        super::authoring_assets::preview::register_rendering(&mut app);
        super::authoring_render::install(&mut app);
        if let Err(error) = super::authoring_vegetation::install(&mut app, terrain) {
            INVALIDATED.with(|slot| slot.replace(true));
            report(format!("Initialisation végétation refusée : {error}"));
            return;
        }
        if let Err(error) = super::authoring_assets::imported_environment::install(
            &mut app,
            &forge_engine::source_wind::AcquiredFrame::neutral(),
        ) {
            INVALIDATED.with(|slot| slot.replace(true));
            report(format!("Initialisation environnement refusée : {error}"));
            return;
        }
        super::authoring_lighting::install(&mut app);
        super::authoring_path_projection::install(&mut app);
        super::authoring_building_projection::install(&mut app);
        super::authoring_path_guides::install(&mut app);
        super::authoring_scene::install(&mut app);
        app.run();
    });
}

fn cancel_tools() {
    super::authoring_assets::placements::selection::cancel();
    super::authoring_camera::cancel();
    super::authoring_brush_pointer::cancel();
}

fn suspend_tools() {
    super::authoring_camera::cancel();
    super::authoring_brush_pointer::suspend();
}

fn project_edits(
    mut pending: ResMut<forge_engine::PendingTerrainPartialUpdate>,
    state: Res<forge_engine::TerrainRuntimeState>,
    outcome: Res<forge_engine::TerrainRuntimeUpdateOutcome>,
    mut awaiting: Local<Option<u64>>,
    mut initial_reported: Local<bool>,
) {
    let state = state.into_inner();
    let outcome = outcome.into_inner();
    if INVALIDATED.with(|slot| *slot.borrow()) {
        return;
    }
    if !*initial_reported {
        super::authoring_loading::finish();
        *initial_reported = true;
        // Runtime state exists; this does not claim a presented GPU frame.
        report("Terrain chargé · préparation de l’affichage.".into());
    }
    if let Some(sequence) = *awaiting {
        if outcome.sequence() != Some(sequence) {
            return;
        }
        if let Some(error) = outcome.error() {
            INVALIDATED.with(|slot| slot.replace(true));
            UPDATES.with(|slot| slot.borrow_mut().clear());
            report(format!(
                "Projection refusée : {error}. Recharger la session."
            ));
            return;
        } else if outcome.report().is_some() {
            report("Retouche chargée dans la vue · préparation de l’affichage.".into());
        } else {
            return;
        }
        *awaiting = None;
    }
    if pending.is_pending() {
        return;
    }
    let Some(document) = UPDATES.with(|slot| slot.borrow_mut().pop_front()) else {
        return;
    };
    let request = forge_world::TerrainPartialUpdateRequest {
        base_revision: state.document().revision,
        base_document_hash: state.cache().source_document_hash,
        target_document: document,
    };
    // The native authority has already accepted this complete source document.
    // Module history can restore an older revision or skip intermediate ones.
    match pending.submit_authoring_snapshot(request) {
        Ok(sequence) => *awaiting = Some(sequence),
        Err(error) => {
            INVALIDATED.with(|slot| slot.replace(true));
            UPDATES.with(|slot| slot.borrow_mut().clear());
            report(format!(
                "Projection non soumise : {error}. Recharger la session."
            ));
        }
    }
}
