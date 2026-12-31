//! Metadata browser for the deployed governed kit. Does not load a second renderer.
use forge_assets::{
    GovernedAssetKitBuildReport,
    asset_browser::{AssetBrowser, category_label},
};
use leptos::prelude::*;

pub(crate) fn search_text(value: &str) -> String {
    catalog::search_terms(value)
}
use wasm_bindgen::JsCast;

mod catalog;
pub(crate) mod catalog_drop;
pub(crate) mod fish_props_scene;
mod fish_shadow_scene;
pub(crate) mod fish_stand_scene;
pub(crate) mod imported_buildings;
pub(crate) mod imported_environment;
pub(crate) mod imported_scene;
mod map_shelf;
mod model_read_gate;
pub(crate) mod objects;
mod placement_controls;
mod foliage;
pub(crate) mod placements;
pub(crate) mod preview;
mod scene_wind;
mod source_decal_placement;
mod source_decal_preview;
mod source_graph_draw_probe;
mod source_graph_particles;
mod source_graph_physics;
mod source_graph_placement;
mod source_graph_preview;
#[allow(
    dead_code,
    reason = "Shared lifecycle installed before preview/placement routing"
)]
mod source_graph_runtime;
pub(crate) mod vault;
pub(crate) mod verify;

/// Verified user-library GLBs share the current authoring preview world.
pub(crate) fn preview_imported_asset(id: String, bytes: Vec<u8>) -> Result<(), String> {
    if !crate::authoring_viewport::can_preview_asset() {
        return Err("Ouvrir la carte en mode édition pour prévisualiser le modèle.".into());
    }
    let ticket = preview::ticket();
    if preview::submit_scene_with_physics(ticket, id, bytes, None, None, None) {
        Ok(())
    } else {
        Err("Aperçu remplacé ; recommencer.".into())
    }
}

/// The same pointer and Preview/Apply commands own imported model placement.
pub(crate) fn place_imported_asset(
    bindings: crate::atelier_ui::MainBindings,
    name: String,
    id: forge_core::AssetId,
    sha256: forge_core::ContentHash,
) -> Result<(), String> {
    if bindings.preview.get_untracked().is_some() {
        return Err(placement_controls::PREVIEW_PENDING.into());
    }
    if bindings.busy.get_untracked() || !crate::authoring_viewport::can_preview_asset() {
        return Err("Ouvrir la carte en mode édition et terminer la commande en cours.".into());
    }
    let head = placement_controls::head(bindings.state.get_untracked())?;
    let expected = head.content_hash()?;
    cancel_preview();
    crate::authoring_brush_pointer::arm_placement(Callback::new(
        move |points: Result<Vec<[f32; 2]>, String>| {
            let request = (|| {
                let current = placement_controls::head(bindings.state.get_untracked())?;
                if current.content_hash()? != expected {
                    return Err("Zone modifiée ; recommencer le placement.".into());
                }
                let point = *points?.first().ok_or("Cliquer le terrain")?;
                placement_controls::insertion::prepare(
                    &current,
                    &name,
                    (id, sha256),
                    (
                        forge_core::Transform::IDENTITY,
                        forge_world::placement_snap::PlacementSnap {
                            grid_step_m: None,
                            surface_offset_m: Some(0.0),
                        },
                    ),
                    point,
                )
            })();
            bindings.send.run(request);
        },
    ))?;
    if let Some(palette) = bindings.model_palette_open {
        palette.set(false);
    }
    bindings
        .status
        .set("Cliquer le terrain pour proposer le placement ; examiner puis appliquer.".into());
    Ok(())
}

/// Adopt a reviewed library revision for one selected object, keeping its identity.
pub(crate) fn replace_imported_asset(
    bindings: crate::atelier_ui::MainBindings,
    id: forge_core::AssetId,
    sha256: forge_core::ContentHash,
) -> Result<(), String> {
    if bindings.busy.get_untracked() || !crate::authoring_viewport::can_preview_asset() {
        return Err("Terminer la commande en cours et ouvrir la carte en mode édition.".into());
    }
    let selected = bindings
        .placement
        .get_untracked()
        .ok_or("Sélectionner l’objet à remplacer sur la carte.")?;
    let head = placement_controls::head(bindings.state.get_untracked())?;
    let source = objects::lookup(&head, selected)?;
    if source.physics.is_some() || source.particles.is_some() {
        return Err("Cet objet porte un paquet physique ou d’effet. Utiliser un remplacement qui traite explicitement ces données.".into());
    }
    let action = forge_project::zone_authoring::placements::PlacementEdit::ReplaceAsset {
        ids: vec![selected],
        expected_asset_id: source.asset_id,
        expected_asset_hash: source.asset_hash,
        asset_id: id,
        asset_hash: sha256,
    };
    let key = serde_json::to_string(&(head.content_hash()?, &action)).map_err(|e| e.to_string())?;
    let request = objects::edit(
        &head,
        action,
        forge_core::CommandId::deterministic(format!("imported-asset-replacement:{key}")),
    )?;
    cancel_preview();
    bindings.send.run(Ok(
        forge_project::authoring::AuthoringRequest::PreviewZone { request },
    ));
    Ok(())
}

thread_local! {
    static PREVIEW_STATUS: std::cell::RefCell<Option<RwSignal<String>>> = const { std::cell::RefCell::new(None) };
    static COMMAND_STATUS: std::cell::RefCell<Option<RwSignal<String>>> = const { std::cell::RefCell::new(None) };
    static PREVIEW_MODEL: std::cell::RefCell<Option<RwSignal<Option<ModelPreview>>>> = const { std::cell::RefCell::new(None) };
}

#[derive(Clone, PartialEq)]
struct ModelPreview {
    id: String,
    dimensions: Option<[f32; 3]>,
}

fn update_preview_model(f: impl FnOnce(&mut Option<ModelPreview>)) {
    if let Some(model) = PREVIEW_MODEL.with(|slot| *slot.borrow()) {
        model.update(f);
    }
}

fn record_preview_dimensions(id: &str, dimensions: [f32; 3]) {
    update_preview_model(|model| {
        if let Some(model) = model.as_mut().filter(|model| model.id == id) {
            model.dimensions = Some(dimensions);
        }
    });
}

fn dimensions_label([width, height, depth]: [f32; 3]) -> String {
    format!("{width:.2} × {height:.2} × {depth:.2} m").replace('.', ",")
}

/// The Vault library closes its own dialog when a preview starts. Keep the
/// real asynchronous preview state visible in the map editor's command line.
pub(crate) fn bind_command_status(status: RwSignal<String>) {
    COMMAND_STATUS.with(|slot| slot.replace(Some(status)));
}

fn preview_status(message: &str) {
    PREVIEW_STATUS.with(|slot| {
        if let Some(output) = *slot.borrow() {
            output.set(message.into());
        }
    });
    COMMAND_STATUS.with(|slot| {
        if let Some(output) = *slot.borrow() {
            output.set(message.into());
        }
    });
}

pub(crate) fn cancel_preview() {
    catalog_drop::cancel();
    crate::authoring_brush_pointer::cancel();
    preview::cancel();
    crate::authoring_camera::leave_preview();
    update_preview_model(|model| *model = None);
    preview_status("Aucun aperçu actif. La carte n’a pas été modifiée.");
}

#[derive(Clone, Copy)]
pub(super) struct ModelPaletteOpen(pub(super) RwSignal<bool>);

#[derive(Clone, Copy)]
pub(super) struct AssetBrowserSession {
    browser: RwSignal<Option<AssetBrowser>>,
    selected: RwSignal<String>,
    busy: RwSignal<bool>,
    verification: RwSignal<String>,
    preview_output: RwSignal<String>,
    preview_model: RwSignal<Option<ModelPreview>>,
    status: RwSignal<String>,
    workspace: RwSignal<&'static str>,
    load: Callback<()>,
    placement_draft: placement_controls::InsertionDraft,
    palette_open: RwSignal<bool>,
    compact: RwSignal<bool>,
}

impl AssetBrowserSession {
    pub(super) fn close_compact_palette(self) {
        if self.compact.get_untracked() {
            self.palette_open.set(false);
        }
    }

    pub(super) fn mount(preview_pending: Signal<bool>) -> Self {
        catalog::mount(imported_buildings::catalog_entries);
        let browser = RwSignal::new(None::<AssetBrowser>);
        let atelier = use_context::<crate::atelier_ui::Link>();
        let selected = atelier.map_or_else(
            || RwSignal::new(String::new()),
            |link| link.catalog_selected,
        );
        let busy = RwSignal::new(false);
        let verification = RwSignal::new(String::new());
        let preview_output = RwSignal::new(String::new());
        let preview_model = RwSignal::new(None);
        // Keep every form mounted so switching tools preserves its draft.
        let workspace = RwSignal::new("manipulate");
        let placement_draft = placement_controls::InsertionDraft::new(preview_pending);
        let palette_open = use_context::<ModelPaletteOpen>()
            .map_or_else(|| RwSignal::new(false), |context| context.0);
        let compact = RwSignal::new(false);
        Effect::new(move |_| {
            if let Some(link) = atelier {
                link.catalog.set(
                    catalog::entries(browser.get().as_ref())
                        .into_iter()
                        .take(4096)
                        .map(|entry| crate::atelier_protocol::CatalogItem {
                            label: entry
                                .label
                                .trim_start_matches("vv-")
                                .replace(['-', '_'], " "),
                            id: entry.id,
                            category: category_label(&entry.kind).to_owned(),
                        })
                        .collect(),
                );
            }
        });
        Effect::new(move |_| {
            let _ = selected.get();
            verification.set(String::new());
            preview_output.set(String::new());
        });
        PREVIEW_STATUS.with(|slot| slot.replace(Some(preview_output)));
        PREVIEW_MODEL.with(|slot| slot.replace(Some(preview_model)));
        on_cleanup(|| {
            catalog::unmount();
            catalog_drop::cancel();
            preview::cancel();
            PREVIEW_STATUS.with(|slot| slot.replace(None));
            PREVIEW_MODEL.with(|slot| slot.replace(None));
        });
        let status = RwSignal::new("Chargement des modèles…".to_owned());
        let load = Callback::new(move |()| {
            if busy.get_untracked() {
                return;
            }
            busy.set(true);
            cancel_preview();
            browser.set(None);
            selected.set(String::new());
            verification.set(String::new());
            status.set("Chargement des modèles…".into());
            wasm_bindgen_futures::spawn_local(async move {
                let result = load_browser().await;
                match result {
                    Ok(value) => {
                        status.set(format!("{} modèles chargés.", value.report().assets.len()));
                        browser.set(Some(value));
                    }
                    Err(reason) => status.set(format!("Catalogue local indisponible. {reason}")),
                }
                busy.set(false);
            });
        });
        Effect::new(move |_| load.run(()));
        Self {
            browser,
            selected,
            busy,
            verification,
            preview_output,
            preview_model,
            status,
            workspace,
            load,
            placement_draft,
            palette_open,
            compact,
        }
    }
}

#[component]
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "The model drawer shares the active catalog, selection, and placement draft"
)]
pub(super) fn ModelPalette(
    session: AssetBrowserSession,
    state: RwSignal<Option<forge_project::authoring::AuthoringState>>,
    host_busy: RwSignal<bool>,
    inspected: RwSignal<Option<forge_core::EntityId>>,
    on_command: Callback<Result<forge_project::authoring::AuthoringRequest, String>>,
    open_placement: Callback<bool>,
    visible: Signal<bool>,
) -> impl IntoView {
    const PAGE_SIZE: usize = 24;
    let AssetBrowserSession {
        browser,
        selected,
        busy,
        status,
        workspace,
        load,
        placement_draft,
        palette_open: library_open,
        compact,
        ..
    } = session;
    let preview_pending = placement_draft.preview_pending;
    let map_objects = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let category = RwSignal::new(String::new());
    let page = RwSignal::new(0);
    let short_surface = || {
        web_sys::window()
            .and_then(|window| window.inner_height().ok())
            .and_then(|height| height.as_f64())
            .is_some_and(crate::panel_layout::compact_library)
    };
    compact.set(short_surface());
    let resize = window_event_listener(leptos::ev::resize, move |_| compact.set(short_surface()));
    on_cleanup(move || resize.remove());
    let trigger = NodeRef::<leptos::html::Summary>::new();
    let search = NodeRef::<leptos::html::Input>::new();
    let entries = Memo::new(move |_| browser.with(|browser| catalog::entries(browser.as_ref())));
    let categories = Memo::new(move |_| {
        entries.with(|entries| {
            let categories = entries
                .iter()
                .map(|entry| entry.kind.clone())
                .collect::<std::collections::BTreeSet<_>>();
            let mut categories = categories.into_iter().collect::<Vec<_>>();
            categories.sort_by(|a, b| catalog::category(a).cmp(catalog::category(b)));
            categories
        })
    });
    let matches = Memo::new(move |_| {
        let terms = catalog::search_terms(&query.get());
        let category = category.get();
        entries.with(|entries| {
            entries
                .iter()
                .filter(|entry| {
                    let name = catalog::search_terms(&format!(
                        "{} {} {}",
                        entry.id,
                        entry.label,
                        catalog::category(&entry.kind)
                    ));
                    (category.is_empty() || entry.kind == category)
                        && terms.split_whitespace().all(|word| name.contains(word))
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let pages = move || matches.with(|rows| rows.len().div_ceil(PAGE_SIZE).max(1));
    let current_page = move || page.get().min(pages() - 1);
    let page_entries = Memo::new(move |_| {
        let start = current_page() * PAGE_SIZE;
        matches.with(|rows| {
            rows.iter()
                .skip(start)
                .take(PAGE_SIZE)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let selection = Memo::new(move |_| {
        let id = selected.get();
        page_entries.with(|entries| entries.iter().find(|entry| entry.id == id).cloned())
    });
    let has_editable_zone = move || {
        state.with(|state| {
            state
                .as_ref()
                .is_some_and(|s| s.zone_head.is_some() && s.playtest_hash.is_none())
        })
    };
    let cannot_place = move || {
        busy.get()
            || host_busy.get()
            || preview_pending.get()
            || !has_editable_zone()
            || selection.with(Option::is_none)
    };
    let close = move || {
        library_open.set(false);
        if let Some(trigger) = trigger.get_untracked() {
            let _ = trigger.focus();
        }
    };
    Effect::new(move |_| {
        if !visible.get() {
            library_open.set(false);
        }
    });
    view! {
        <details id="studio-model-palette" class="gold-library" hidden=move || !visible.get()
            data-compact=move || compact.get().to_string()
            prop:open=move || library_open.get()
            on:toggle=move |event| {
                if let Some(element) = event.current_target().and_then(|target| target.dyn_into::<web_sys::Element>().ok()) {
                    let open = element.has_attribute("open");
                    if library_open.get_untracked() != open {
                        library_open.set(open);
                        if open {
                            crate::authoring_brush_pointer::suspend();
                            if let Some(search) = search.get_untracked() {
                                let _ = search.focus();
                            }
                        }
                    }
                }
            }
            on:keydown=move |event| {
                if event.key() == "Escape" && library_open.get_untracked() {
                    event.prevent_default();
                    event.stop_propagation();
                    close();
                }
            }>
            <summary id="studio-model-palette-trigger" node_ref=trigger>"Modèles"</summary>
            <div class="gold-library-content">
                <div class="gold-library-tabs" role="group" aria-label="Source des modèles">
                    <button type="button" aria-pressed=move || (!map_objects.get()).to_string()
                        on:click=move |_| { map_objects.set(false); query.set(String::new()); page.set(0); }>"Modèles visuels"</button>
                    <button type="button" aria-pressed=move || map_objects.get().to_string()
                        on:click=move |_| { map_objects.set(true); query.set(String::new()); }>"Déjà dans la zone"</button>
                    <crate::authoring_gameplay::CharacterModelsButton state=state
                        on_open=Callback::new(move |()| library_open.set(false))/>
                </div>
                <div class="gold-library-filters">
                    <input node_ref=search type="search" aria-label="Rechercher un modèle" placeholder="Rechercher un modèle…" maxlength="256"
                        prop:value=move || query.get() on:input=move |event| { query.set(event_target_value(&event)); page.set(0); }/>
                    <select aria-label="Catégorie de modèles" hidden=move || map_objects.get() prop:value=move || category.get()
                        on:change=move |event| { category.set(event_target_value(&event)); page.set(0); }>
                        <option value="">"Toutes les catégories"</option>
                        <For each=move || categories.get() key=String::clone children=|kind| {
                            let label = catalog::category(&kind).to_owned();
                            view! { <option value=kind>{label}</option> }
                        }/>
                    </select>
                    <crate::asset_library_ui::LibraryLauncher label="Ouvrir la bibliothèque"/>
                </div>
                <div class="gold-library-items" hidden=move || !map_objects.get()>
                    <map_shelf::MapShelf state=state inspected=inspected query=query/>
                </div>
                <div class="gold-library-items" hidden=move || map_objects.get()>
                    <div class="atelier-library-results">
                        <div class="gold-asset-cards">
                            <For each=move || page_entries.get() key=|entry| entry.id.clone() children=move |asset| {
                                let key = asset.reference;
                                let id = asset.id.clone();
                                let drag_id = id.clone();
                                let selected_id = id.clone();
                                let label = catalog::display_label(&asset);
                                let kind = catalog::category(&asset.kind).to_owned();
                                let title = format!("{label} · {kind}");
                                let glyph = asset.kind;
                                view! {
                                    <button type="button" draggable="false" data-catalog-asset-id=asset.id
                                        title=title aria-pressed=move || (selected.get() == selected_id).to_string()
                                        on:dragstart=move |event| event.prevent_default()
                                        on:mousedown=move |event| {
                                            if host_busy.get_untracked() || preview_pending.get_untracked() { return; }
                                            catalog_drop::begin(&event, state, browser, selected, busy, drag_id.clone(), placement_draft, on_command);
                                        }
                                        on:click=move |event| {
                                            if !catalog_drop::consume_click(&event) {
                                                cancel_preview();
                                                selected.set(id.clone());
                                            }
                                        }>
                                        <Show when=move || !map_shelf::image(key).is_empty() fallback=move || crate::atelier_ui::asset_glyph(&glyph)>
                                            <img src=move || map_shelf::image(key) alt=""/>
                                        </Show>
                                        <span>{label}</span><small>{kind}</small>
                                    </button>
                                }
                            }/>
                        </div>
                    </div>
                    <Show when=move || matches.with(Vec::is_empty)>
                        <p role="status">{move || {
                            if busy.get() { "Chargement des modèles…".to_owned() }
                            else if browser.with(Option::is_none) { "Catalogue local indisponible.".to_owned() }
                            else { "Aucun modèle ne correspond à la recherche.".to_owned() }
                        }}</p>
                        <button type="button" hidden=move || browser.with(Option::is_some)
                            disabled=move || busy.get() on:click=move |_| load.run(())>"Actualiser"</button>
                        <details hidden=move || busy.get() || browser.with(Option::is_some)>
                            <summary>"Détails du chargement"</summary>
                            <p>{move || status.get()}</p>
                        </details>
                    </Show>
                </div>
                <div class="gold-library-actions" hidden=move || map_objects.get()>
                    <p class="authoring-hint" hidden=move || !preview_pending.get()>{placement_controls::PREVIEW_PENDING}</p>
                    <button type="button" class="authoring-primary" disabled=cannot_place
                        on:click=move |event| {
                            if cannot_place() { return; }
                            close();
                            let keyboard = event.detail() == 0;
                            placement_draft.configure();
                            workspace.set("manipulate");
                            open_placement.run(keyboard);
                            if keyboard {
                                cancel_preview();
                            } else {
                                placement_draft.start(state, browser, selected, busy, on_command);
                            }
                        }>"Placer dans la zone"</button>
                    <button type="button" disabled=move || !has_editable_zone()
                        on:click=move |_| {
                            cancel_preview();
                            placement_draft.configure();
                            workspace.set("manipulate");
                            close();
                            open_placement.run(true);
                        }>"Réglages du placement"</button>
                    <button type="button"
                        hidden=move || selection.with(|entry| entry.as_ref().is_none_or(|entry| entry.id.starts_with("verified-package/")))
                        disabled=move || busy.get() || host_busy.get() || !has_editable_zone()
                        on:click=move |_| show_preview(browser, selected, busy)>"Aperçu 3D"</button>
                    <button type="button" hidden=move || session.preview_model.with(Option::is_none)
                        on:click=move |_| cancel_preview()>"Revenir à la zone"</button>
                    <output class="gold-library-dimensions" title="Largeur × hauteur × profondeur"
                        hidden=move || !session.preview_model.with(|model| model.as_ref().is_some_and(|model| model.dimensions.is_some()))>
                        {move || session.preview_model.with(|model| model.as_ref().and_then(|model| model.dimensions).map(dimensions_label))}
                    </output>
                    <div class="gold-library-pagination" hidden=move || pages() < 2>
                        <button type="button" aria-label="Page précédente" disabled=move || current_page() == 0
                            on:click=move |_| page.set(current_page() - 1)>"‹"</button>
                        <output aria-live="polite" aria-label="Page actuelle">{move || format!("{} / {}", current_page() + 1, pages())}</output>
                        <button type="button" aria-label="Page suivante" disabled=move || current_page() + 1 >= pages()
                            on:click=move |_| page.set(current_page() + 1)>"›"</button>
                    </div>
                </div>
            </div>
        </details>
    }
}

#[component]
pub(super) fn AssetBrowserControls(
    session: AssetBrowserSession,
    state: RwSignal<Option<forge_project::authoring::AuthoringState>>,
    host_busy: RwSignal<bool>,
    inspected: RwSignal<Option<forge_core::EntityId>>,
    on_command: Callback<Result<forge_project::authoring::AuthoringRequest, String>>,
) -> impl IntoView {
    let AssetBrowserSession {
        browser,
        selected,
        busy,
        verification,
        preview_output,
        status,
        workspace,
        load,
        placement_draft,
        ..
    } = session;
    Effect::new(move |_| {
        let _ = inspected.get();
        workspace.set("manipulate");
    });
    view! {
        <div class="gold-assets">
            <nav class="atelier-object-workspaces" aria-label="Travail sur les objets">
                {[("manipulate","Objets de la zone"),("transform","Inspecteur de l’atelier"),("catalog","Fiche")].into_iter().map(|(key,label)|view!{
                    <button aria-pressed=move ||(workspace.get()==key).to_string() on:click=move |_|workspace.set(key)>{label}</button>
                }).collect_view()}
            </nav>
            <section hidden=move ||workspace.get()!="catalog" aria-label="Informations du catalogue">
            <imported_buildings::LibraryControls/>
            <details><summary>"Fiche de l’objet du catalogue"</summary>
            {move || catalog::imported().into_iter().find(|entry| entry.id == selected.get()).map(|entry| view! {
                <section aria-label="Fiche asset" class="forge-wrap-content">
                    <h3>{entry.label}</h3><p>{entry.provenance}</p>
                    <p>{format!("Asset : {} · SHA-256 de la référence : {}", entry.reference.0, entry.reference.1)}</p>
                    <p>"Ressources importées vérifiées en mémoire. Utilisez Modèles pour préparer un placement, puis Appliquer pour le confirmer."</p>
                </section>
            })}
            {move || browser.get().and_then(|catalog| {
                let report = catalog.report();
                report.assets.iter().find(|asset| asset.id == selected.get()).map(|asset| view! {
                    <section aria-label="Fiche asset" class="forge-wrap-content">
                        <h3>{asset.id.clone()}</h3>
                        <p>{format!("{} · kit {} r{}", category_label(&asset.kind), report.asset_kit_id, report.asset_kit_revision)}</p>
                        <p>{format!("Provenance déclarée : {} · licence : {}", report.provenance.source_kind, report.provenance.license)}</p>
                        <p>{format!("GLB relatif : {} · SHA-256 attendu : {}", asset.glb.path, asset.glb.sha256)}</p>
                        <p>"Export technique déclaré valide. Le contrôle de disponibilité est présenté ci-dessous ; dimensions, pivots et collisions ne sont pas qualifiés par ce panneau."</p>
                        <p>{if report.authored_source.is_some() { "Source retouchée : revue humaine toujours en attente." } else { "Source procédurale originale déclarée." }}</p>
                        <button disabled=move || busy.get() on:click=move |_| verify::start(browser, selected, busy, verification)>"Vérifier le fichier GLB sélectionné"</button>
                        <output aria-live="polite">{move || verification.get()}</output>
                        <button disabled=move || busy.get() on:click=move |_| show_preview(browser, selected, busy)>"Aperçu 3D temporaire"</button>
                        <button on:click=move |_| cancel_preview()>"Retirer l’aperçu / revenir à la carte"</button>
                        <source_graph_particles::SourceParticleControls target=source_graph_particles::ControlTarget::Preview/>
                        <output aria-live="polite">{move || preview_output.get()}</output>
                    </section>
                })
            })}
        </details>
            <details><summary>"État du catalogue"</summary><output aria-live="polite">{move ||status.get()}</output><button type="button" disabled=move || busy.get() on:click=move |_| load.run(())>"Actualiser"</button><p>"Les pictogrammes indiquent une catégorie, pas la forme exacte de l’objet. Ouvrez l’aperçu 3D depuis sa fiche pour l’examiner."</p></details>
            </section>
            <section hidden=move ||workspace.get()!="transform" aria-label="Transformation de l’objet">
            <crate::atelier_ui::MainInspector/>
            </section>
            <section hidden=move ||workspace.get()!="manipulate" aria-label="Placement et manipulation">
            <placement_controls::PlacementControls draft=placement_draft state=state catalog=browser selected=selected inspected=inspected busy=busy host_busy=host_busy on_command=on_command/>
            </section>
        </div>
    }
}

fn show_preview(
    browser: RwSignal<Option<AssetBrowser>>,
    selected: RwSignal<String>,
    busy: RwSignal<bool>,
) {
    if busy.get_untracked() {
        return;
    }
    if !crate::authoring_viewport::can_preview_asset() {
        preview_status("Ouvrir une zone en mode édition avant de demander cet aperçu.");
        return;
    }
    let id = selected.get_untracked();
    let Some(catalog) = browser.get_untracked() else {
        return;
    };
    let reference = match catalog.reference(&id) {
        Ok(reference) => reference,
        Err(reason) => {
            preview_status(&reason.to_string());
            return;
        }
    };
    let ticket = preview::ticket();
    update_preview_model(|model| {
        *model = Some(ModelPreview {
            id: id.clone(),
            dimensions: None,
        });
    });
    busy.set(true);
    preview_status("Contrôle du hash et du GLB avant chargement temporaire…");
    wasm_bindgen_futures::spawn_local(async move {
        let result = verify::check_reference(&catalog, reference.0, reference.1).await;
        if preview::is_current(ticket)
            && selected.get_untracked() == id
            && crate::authoring_viewport::can_preview_asset()
        {
            match result {
                Ok((_, bytes)) => {
                    if preview::submit(ticket, id, bytes) {
                        preview_status("GLB vérifié ; chargement dans le moteur existant…");
                    }
                }
                Err(reason) => preview_status(&format!("Aperçu refusé : {reason}")),
            }
        }
        busy.set(false);
    });
}

async fn load_browser() -> Result<AssetBrowser, String> {
    let bytes = super::governed_kit::transport::fetch("build.json", 1024 * 1024).await?;
    let report: GovernedAssetKitBuildReport =
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    AssetBrowser::new(report).map_err(|e| e.to_string())
}
