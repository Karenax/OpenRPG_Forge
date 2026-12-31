//! Actor shortcuts share the current gameplay selection and document history.
use super::*;
use forge_gameplay::CreatorSurface::{self, *};

#[component]
pub(super) fn ActorDesk(state: RwSignal<Option<AuthoringState>>) -> impl IntoView {
    let navigation = GameplayNavigation::context();
    let selected = navigation.selected;
    let available = move |surface: CreatorSurface| {
        state.with(|s| gameplay_source(s.as_ref()).is_some_and(|doc| doc.surface_visible(surface)))
    };
    let shortcuts = [
        ("Fiche", "#gameplay-instance-selection", Actors),
        ("Modèles partagés", ".creator-blueprints", Blueprints),
        ("Apparence", ".authoring-gameplay-visuals", Actors),
        ("Création", "#actor-creation", Actors),
        ("Statistiques", "#actor-stats", Actors),
        ("Patrouille", "#actor-patrol", Actors),
        ("Déplacements", "#actor-movement", Actors),
        (
            "Capacités et effets",
            "#actor-abilities",
            AbilitiesAndEffects,
        ),
        ("Progression", "#actor-progression", Encounters),
        ("Habitants", ".creator-village", Factions),
        ("Factions", ".creator-factions", Factions),
        ("Rencontres", "#actor-encounters", Encounters),
        ("Groupe et combat", "#actor-party", Encounters),
    ];
    let summary = move || {
        state.with(|s| {
            let doc = gameplay_source(s.as_ref())?;
            let actor = id(&selected.get()).ok()?;
            let person = doc.actor(actor)?;
            if !doc.surface_visible(Blueprints) {
                return Some(person.name.clone());
            }
            let Some(library) = doc.actor_blueprints() else {
                return Some(format!("{} · Sans modèle partagé", person.name));
            };
            let Some(binding) = library.bindings.iter().find(|b| b.actor == actor) else {
                return Some(format!("{} · Sans modèle partagé", person.name));
            };
            let model = library
                .definitions
                .iter()
                .find(|m| m.id == binding.blueprint)?;
            Some(format!(
                "{} · {} v{} · {}",
                person.name,
                model.name,
                model.version,
                super::blueprint_controls::override_summary(&binding.overrides)
            ))
        })
    };
    view! {
        <section class="actor-desk gameplay-instance-controls" aria-label="Atelier des personnages">
            <Show when=move ||available(Actors)>
                <label>"Personnage de la carte"
                    <select prop:value=move ||selected.get() on:change=move |event|{
                        let value=event_target_value(&event);
                        if value.is_empty(){navigation.clear_instance();return}
                        state.with_untracked(|current|{
                            if let (Ok(actor),Some(doc))=(id(&value),gameplay_source(current.as_ref())){
                                navigation.select_instance(doc,actor);
                            }
                        });
                    }>
                        <option value="">"Choisir un personnage…"</option>
                        {move ||state.with(|s|gameplay_source(s.as_ref()).map(|doc|GameplayNavigation::actor_labels(doc).into_iter().map(|(actor,label)|{
                            let key=actor.to_string();
                            view!{<option value=key>{label}</option>}
                        }).collect_view()))}
                    </select>
                </label>
                <span role="status">{summary}</span>
            </Show>
            <nav aria-label="Réglages des personnages">
                {shortcuts.into_iter().map(|(label,selector,surface)|view!{
                    <button type="button" hidden=move ||!available(surface)
                        on:click=move |_|crate::authoring_controls::reveal_surface(selector)>{label}</button>
                }).collect_view()}
            </nav>
        </section>
    }
}
