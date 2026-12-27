//! Reviewed pin replacement, never an implicit reload of authored placements.
use super::{SendCommand, edit, head};
use forge_assets::asset_browser::AssetBrowser;
use forge_core::{ContentHash, EntityId};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

mod request;

const CHOOSE_MODEL: &str = "Choisir le modèle de remplacement dans Modèles.";

fn selected_target(target: &str) -> Option<&str> {
    (!target.trim().is_empty()).then_some(target)
}

#[derive(Clone, PartialEq, Eq)]
struct ReplacementScope {
    summary: String,
    source_revision: ContentHash,
    target_revision: ContentHash,
}

#[component]
pub(super) fn ReplacementControls(
    state: RwSignal<Option<AuthoringState>>,
    id: EntityId,
    locked: bool,
    catalog: RwSignal<Option<AssetBrowser>>,
    selected: RwSignal<String>,
    busy: RwSignal<bool>,
    on_command: SendCommand,
) -> impl IntoView {
    let matching = RwSignal::new(false);
    let remove_physics = RwSignal::new(false);
    let attested = Memo::new(move |_| {
        state.with(|state| {
            state
                .as_ref()
                .and_then(|state| state.zone_head.as_ref())
                .and_then(|head| super::super::placements::derived_pin(head, id))
                .is_some()
        })
    });
    let physical_source = Memo::new(move |_| {
        state.with(|state| {
            state
                .as_ref()
                .and_then(|state| state.zone_head.as_ref())
                .and_then(|head| super::super::objects::lookup(head, id).ok())
                .is_some_and(|placement| {
                    placement.physics.is_some()
                        || placement.particles.is_some()
                        || placement.local_lights.is_some()
                })
        })
    });
    let scope = Memo::new(move |_| {
        let target = selected.get();
        let include_matching = matching.get();
        state.with(|state| {
            catalog.with(|catalog| {
                replacement_scope(
                    state.as_ref(),
                    catalog.as_ref(),
                    id,
                    &target,
                    include_matching,
                )
            })
        })
    });
    view! {
        <details><summary>"Remplacer le modèle"</summary>
            <output aria-live="polite">{move || match scope.get() {
                Ok(Some(scope)) => scope.summary,
                Ok(None) => CHOOSE_MODEL.into(),
                Err(error) => format!("Remplacement indisponible. {error}"),
            }}</output>
            <p>"Le nouveau modèle reprend le nom, la position, la rotation et l’échelle de l’objet placé. Vérifier son encombrement dans l’aperçu."</p>
            <Show when=move || attested.get()>
                <p class="authoring-hint">"Cet objet conserve des ancres attestées du Vault. Le remplacement est indisponible ; retirez l’objet, puis placez le nouveau modèle."</p>
            </Show>
            <label><input type="checkbox" prop:checked=move || matching.get()
                on:change=move |ev| matching.set(event_target_checked(&ev))/>
                "Inclure les objets de même révision, physique, effets et éclairage (256 maximum)"</label>
            <Show when=move ||physical_source.get()>
                <label><input type="checkbox" prop:checked=move ||remove_physics.get()
                    on:change=move |ev| remove_physics.set(event_target_checked(&ev))/>
                    "Retirer les réglages de physique, d’effets et d’éclairage"</label>
            </Show>
            {move || scope.get().ok().flatten().map(|scope| view! {
                <details><summary>"Révisions des modèles"</summary>
                    <p class="forge-wrap-content">{format!("Modèle actuel · SHA-256 {}", scope.source_revision)}</p>
                    <p class="forge-wrap-content">{format!("Nouveau modèle · SHA-256 {}", scope.target_revision)}</p>
                </details>
            })}
            <button disabled=move || locked || attested.get() || selected.with(|target| selected_target(target).is_none()) on:click=move |_| {
                let setup = (|| {
                    let name = selected.get_untracked();
                    let target = selected_target(&name).ok_or(CHOOSE_MODEL)?;
                    let original = head(state.get_untracked())?;
                    let placements = super::super::objects::matching(&original,id)?;
                    let source = placements.iter().find(|p| p.id == id).ok_or("L’objet a quitté la zone.")?;
                    let browser = super::super::catalog::resolve(catalog.get_untracked().as_ref(), target)?;
                    let reference = browser.reference();
                    let action = request::prepare(&placements, source, reference,
                        matching.get_untracked(), remove_physics.get_untracked())?;
                    let request = edit(state.get_untracked(), action)?;
                    Ok::<_, String>((original.content_hash()?, browser, name, request))
                })();
                let (hash, browser, name, request) = match setup {
                    Ok(value) => value,
                    Err(error) => { on_command.run(Err(error)); return; }
                };
                super::super::cancel_preview();
                let ticket = super::super::preview::ticket();
                busy.set(true);
                wasm_bindgen_futures::spawn_local(async move {
                    let checked = browser.check().await;
                    busy.set(false);
                    if !super::super::preview::is_current(ticket) || selected.get_untracked() != name { return; }
                    let result = checked.and_then(|()| {
                        browser.still_available()?;
                        if head(state.get_untracked())?.content_hash()? != hash {
                            return Err("La zone a changé. Prévisualiser de nouveau le remplacement.".into());
                        }
                        Ok(request)
                    });
                    on_command.run(result);
                });
            }>"Prévisualiser le remplacement"</button>
            <p>"Appliquer pour confirmer. Une annulation restaure les modèles précédents."</p>
        </details>
    }
}

/// Read-only explanation; the domain command remains the validation authority.
fn replacement_scope(
    state: Option<&AuthoringState>,
    catalog: Option<&AssetBrowser>,
    id: EntityId,
    target: &str,
    include_matching: bool,
) -> Result<Option<ReplacementScope>, String> {
    let Some(target) = selected_target(target) else {
        return Ok(None);
    };
    let head = state
        .and_then(|state| state.zone_head.as_ref())
        .ok_or("Ouvrir une zone contenant des objets.")?;
    let placements = super::super::objects::matching(head, id)?;
    let source = placements
        .iter()
        .find(|p| p.id == id)
        .ok_or("L’objet a quitté la zone.")?;
    let model = super::super::catalog::resolve(catalog, target)?;
    let reference = model.reference();
    let entries = super::super::catalog::entries(catalog);
    let source_name = entries
        .iter()
        .find(|entry| entry.reference == (source.asset_id, source.asset_hash))
        .map_or_else(|| source.name.clone(), super::super::catalog::display_label);
    let target_name = entries
        .iter()
        .find(|entry| entry.id == target)
        .map_or_else(|| model.label(target), super::super::catalog::display_label);
    let (count, locked) = placements
        .iter()
        .filter(|p| p.id == id || (include_matching && request::same_reference(p, source)))
        .fold((0, 0), |(count, locked), p| {
            (count + 1, locked + usize::from(p.locked))
        });
    let warning = if reference == (source.asset_id, source.asset_hash) {
        " Cet objet utilise déjà cette révision. Choisir un autre modèle."
    } else if locked > 0 {
        " Déverrouiller les objets concernés avant de les remplacer."
    } else if count > 256 {
        " Plus de 256 objets sont concernés. Limiter le remplacement à cet objet."
    } else {
        ""
    };
    let objects = if count == 1 {
        "objet concerné"
    } else {
        "objets concernés"
    };
    let locked_label = if locked == 1 {
        "verrouillé"
    } else {
        "verrouillés"
    };
    Ok(Some(ReplacementScope {
        summary: format!(
            "« {source_name} » → « {target_name} ». {count} {objects}, {locked} {locked_label}.{warning}"
        ),
        source_revision: source.asset_hash,
        target_revision: reference.1,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_selection_never_performs_a_catalog_lookup() {
        let id = EntityId::deterministic("replacement-target-required");
        for empty in ["", "  "] {
            assert!(selected_target(empty).is_none());
            assert!(matches!(
                replacement_scope(None, None, id, empty, true),
                Ok(None)
            ));
        }
        assert_eq!(selected_target("known-model"), Some("known-model"));
        assert!(
            matches!(replacement_scope(None, None, id, "known-model", false),
            Err(error) if error == "Ouvrir une zone contenant des objets.")
        );
    }
}
