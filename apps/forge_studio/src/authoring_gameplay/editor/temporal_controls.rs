//! Temporal authoring through the common preview/apply/history boundary.
use super::{Edit, edit, id};
use forge_core::{EntityId, canonical_json_sha256};
use forge_gameplay::{CreatorSurface, GameplayCapability, GameplayDocument};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

mod abilities;
mod calendar;
mod condition;
mod door_gestures;
mod effects;
mod encounters;
mod follow;
mod navigation;
mod party_combat;
mod player_body;
mod progression;
mod workshop;

fn document(state: RwSignal<Option<AuthoringState>>) -> Option<GameplayDocument> {
    state
        .get()?
        .zone_head?
        .corrections
        .gameplay
        .map(|document| *document)
}

fn identity(
    source: &GameplayDocument,
    prefix: &str,
    selected: &str,
    create: bool,
) -> Result<EntityId, String> {
    if !create {
        return id(selected);
    }
    let hash = canonical_json_sha256(source).map_err(|error| error.to_string())?;
    Ok(EntityId::deterministic(format!(
        "{prefix}/{}/{hash}",
        source.area_id
    )))
}

fn integer<T: std::str::FromStr>(value: &str, label: &str) -> Result<T, String> {
    value
        .trim()
        .parse()
        .map_err(|_| format!("{label} : saisir un entier dans les bornes affichées."))
}

#[component]
pub(super) fn TemporalControls(
    state: RwSignal<Option<AuthoringState>>,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    let disabled = move || {
        busy.get()
            || state
                .get()
                .is_none_or(|state| state.zone_head.is_none() || state.playtest_hash.is_some())
    };
    let needs_clock = Memo::new(move |_| {
        document(state).is_some_and(|source| {
            source.creator.as_ref().is_some_and(|config| {
                !config
                    .required_capabilities
                    .contains(&GameplayCapability::Calendar)
            })
        })
    });
    let temporal_disabled = move || disabled() || needs_clock.get();
    view! {
        <Show when=move || needs_clock.get()>
            <p>"Le calendrier du jeu est nécessaire pour les déplacements, les contacts et les effets temporaires. Vérifiez les cartes concernées avant d’appliquer."</p>
            <button type="button" disabled=disabled on:click=move |_| {
                send.run(super::creator_controls::preview_clock(state.get_untracked()));
            }>"Examiner l’activation du calendrier"</button>
        </Show>
        <details><summary>"Contact des portes"</summary><fieldset disabled=temporal_disabled>
            <door_gestures::DoorGestureControls state=state send=send/>
        </fieldset></details>
        <details><summary>"Commerce et artisanat"</summary><fieldset disabled=temporal_disabled>
            <workshop::WorkshopControls state=state send=send/>
        </fieldset></details>
        <details id="actor-movement"><summary>"Déplacement des personnages"</summary><fieldset disabled=temporal_disabled>
            <navigation::NavigationControls state=state send=send/>
            <player_body::PlayerBodyControls state=state send=send/>
            <follow::FollowControls state=state send=send/>
        </fieldset></details>
        <Show when=move || document(state).is_some_and(|source|source.surface_visible(CreatorSurface::Calendar))>
            <details id="story-time"><summary>"Horloge et calendrier"</summary><fieldset disabled=temporal_disabled>
                <calendar::CalendarControls state=state send=send/>
            </fieldset></details>
        </Show>
        <Show when=move || document(state).is_some_and(|source|source.surface_visible(CreatorSurface::AbilitiesAndEffects))>
            <details id="actor-abilities"><summary>"Effets temporaires"</summary><fieldset disabled=temporal_disabled>
                <effects::EffectControls state=state send=send/>
                <abilities::AbilityControls state=state send=send/>
            </fieldset></details>
        </Show>
        <Show when=move || document(state).is_some_and(|source|source.surface_visible(CreatorSurface::Encounters))>
            <details id="actor-encounters"><summary>"Rencontres planifiées"</summary><fieldset disabled=temporal_disabled>
                <encounters::EncounterControls state=state send=send/>
            </fieldset></details>
            <details id="actor-progression"><summary>"Progression et expérience"</summary><fieldset disabled=temporal_disabled>
                <progression::ProgressionControls state=state send=send/>
            </fieldset></details>
            <details id="actor-party"><summary>"Combat d’équipe"</summary><fieldset disabled=temporal_disabled>
                <party_combat::PartyCombatControls state=state send=send/>
            </fieldset></details>
        </Show>
    }
}
