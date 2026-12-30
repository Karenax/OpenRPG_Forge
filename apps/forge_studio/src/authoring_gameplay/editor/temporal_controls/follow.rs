//! Optional player-following behavior through the normal authoring boundary.
use super::super::draft::{DraftNotice, Field, bind};
use super::{Edit, document, edit, id};
use forge_gameplay::{ActorRole, CompanionRelationRule, PlayerFollowPolicy};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[component]
pub(super) fn FollowControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let selected = RwSignal::new(String::new());
    let enabled = RwSignal::new(false);
    let recruit = RwSignal::new(false);
    let recruit_quest = RwSignal::new(String::new());
    let recruit_affinity = RwSignal::new(String::new());
    let subject = RwSignal::new(String::new());
    let reverse = RwSignal::new(false);
    let relation_enabled = RwSignal::new(false);
    let relation_initial = RwSignal::new(String::new());
    let relation_delta = RwSignal::new("0".to_owned());
    let relation_visible = RwSignal::new(false);
    let distance = RwSignal::new("1.5".to_owned());
    let notice = bind(
        "editor.temporal_controls.follow.1",
        move || {
            let key = selected.get();
            let value = document(state).and_then(|d| d.simulation).and_then(|s| {
                id(&key)
                    .ok()
                    .and_then(|actor| s.player_followers.get(&actor).copied())
            });
            let recruitable = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.party_combat)
                .is_some_and(|rules| {
                    id(&key).is_ok_and(|actor| rules.recruitable.contains(&actor))
                });
            let pair = if reverse.get() {
                (id(&subject.get()).ok(), id(&key).ok())
            } else {
                (id(&key).ok(), id(&subject.get()).ok())
            };
            let relation = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.party_combat)
                .and_then(|rules| {
                    Some(*rules.companion_relations.iter().find(|rule| {
                        Some(rule.observer) == pair.0 && Some(rule.subject) == pair.1
                    })?)
                });
            let conditions = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.party_combat)
                .and_then(|rules| {
                    let actor = id(&key).ok()?;
                    Some((
                        rules.recruitment_quests.get(&actor).copied(),
                        rules.recruitment_affinity.get(&actor).copied(),
                    ))
                });
            (
                format!("{}:{}:{}", key, subject.get(), reverse.get()),
                serde_json::to_value((value, recruitable, conditions, relation))
                    .unwrap_or_default(),
            )
        },
        vec![
            Field::new(enabled),
            Field::new(distance),
            Field::new(recruit),
            Field::new(recruit_quest),
            Field::new(recruit_affinity),
            Field::new(relation_enabled),
            Field::new(relation_initial),
            Field::new(relation_delta),
            Field::new(relation_visible),
        ],
        move || {
            let value = document(state).and_then(|d| d.simulation).and_then(|s| {
                id(&selected.get())
                    .ok()
                    .and_then(|actor| s.player_followers.get(&actor).copied())
            });
            enabled.set(value.is_some());
            let recruitable = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.party_combat)
                .is_some_and(|rules| {
                    id(&selected.get()).is_ok_and(|actor| rules.recruitable.contains(&actor))
                });
            recruit.set(recruitable);
            let rules = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.party_combat);
            let member = id(&selected.get()).ok();
            recruit_quest.set(
                rules
                    .as_ref()
                    .and_then(|r| r.recruitment_quests.get(&member?))
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            );
            recruit_affinity.set(
                rules
                    .as_ref()
                    .and_then(|r| r.recruitment_affinity.get(&member?))
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            );
            let pair = if reverse.get() {
                (id(&subject.get()).ok(), id(&selected.get()).ok())
            } else {
                (id(&selected.get()).ok(), id(&subject.get()).ok())
            };
            let relation = document(state)
                .and_then(|d| d.simulation)
                .and_then(|s| s.party_combat)
                .and_then(|rules| {
                    Some(*rules.companion_relations.iter().find(|rule| {
                        Some(rule.observer) == pair.0 && Some(rule.subject) == pair.1
                    })?)
                });
            relation_enabled.set(relation.is_some());
            relation_initial.set(
                relation
                    .and_then(|rule| rule.initial)
                    .map_or_else(String::new, |value| value.to_string()),
            );
            relation_delta.set(relation.map_or(0, |rule| rule.rescue_delta).to_string());
            relation_visible.set(relation.is_some_and(|rule| rule.visible));
            distance.set(
                value
                    .map_or(1.5, |policy| policy.stop_distance_m)
                    .to_string(),
            );
        },
    );
    let submit = notice.submitter(send);
    view! {
        <DraftNotice notice=notice/>
        <label>"Personnage qui accompagne le joueur"<select prop:value=move ||selected.get() on:change=move |event|selected.set(event_target_value(&event))>
            <option value="">"Choisir un personnage"</option>
            {move ||document(state).map(|d|d.actors.into_iter().filter(|actor|actor.role==ActorRole::Friendly).map(|actor|view!{<option value=actor.id.to_string()>{actor.name}</option>}).collect_view())}
        </select></label>
        <label><input type="checkbox" prop:checked=move ||enabled.get() on:change=move |event|enabled.set(event_target_checked(&event))/>"Accompagner le joueur"</label>
        <Show when=move ||enabled.get()>
            <label><input type="checkbox" prop:checked=move ||recruit.get() on:change=move |event|recruit.set(event_target_checked(&event))/>"Recrutement nécessaire pour rejoindre le groupe"</label>
            <Show when=move ||recruit.get()>
                <label>"Quête à terminer"
                    <select prop:value=move ||recruit_quest.get() on:change=move |e|recruit_quest.set(event_target_value(&e))>
                        <option value="">"Sans condition de quête"</option>
                        {move ||document(state).map(|d|d.quests.into_iter().map(|q|view!{<option value=q.id.to_string()>{q.name}</option>}).collect_view())}
                    </select>
                </label>
                <label>"Opinion minimale du compagnon envers le joueur"
                    <input type="number" min="-100" max="100" placeholder="Sans minimum" prop:value=move ||recruit_affinity.get() on:change=move |e|recruit_affinity.set(event_target_value(&e))/>
                </label>
            </Show>
            <label>"Distance d’arrêt (m)"<input type="number" min="0.5" max="10" step="0.1" prop:value=move ||distance.get() on:input=move |event|distance.set(event_target_value(&event))/></label>
            <label>"Relation avec"<select prop:value=move ||subject.get() on:change=move |event|subject.set(event_target_value(&event))>
                <option value="">"Choisir une personne"</option>
                {move ||document(state).map(|d|d.actors.into_iter().filter(|actor| actor.role != ActorRole::Enemy && actor.id.to_string() != selected.get()).map(|actor|view!{<option value=actor.id.to_string()>{actor.name}</option>}).collect_view())}
            </select></label>
            <label><input type="checkbox" prop:checked=move ||reverse.get() on:change=move |event|reverse.set(event_target_checked(&event))/>"Régler l’avis de cette personne sur le compagnon"</label>
            <label><input type="checkbox" prop:checked=move ||relation_enabled.get() on:change=move |event|relation_enabled.set(event_target_checked(&event))/>"Définir cette relation"</label>
            <Show when=move ||relation_enabled.get()>
                <label>"Opinion initiale (-100 à 100, vide = inconnue)"<input type="number" min="-100" max="100" prop:value=move ||relation_initial.get() on:input=move |event|relation_initial.set(event_target_value(&event))/></label>
                <label>"Réaction au relèvement (-100 à 100)"<input type="number" min="-100" max="100" prop:value=move ||relation_delta.get() on:input=move |event|relation_delta.set(event_target_value(&event))/></label>
                <label><input type="checkbox" prop:checked=move ||relation_visible.get() on:change=move |event|relation_visible.set(event_target_checked(&event))/>"Opinion visible par le joueur"</label>
                <p>"Cette opinion concerne uniquement le sens indiqué ; l’avis réciproque se règle séparément."</p>
            </Show>
        </Show>
        <p>"En solo, le compagnon suit le joueur par défaut. Il peut aussi recevoir l’ordre d’attendre."</p>
        <p>"Une fuite ou une poursuite peut interrompre son ordre. Désactivez le suivi avant un export en coopération."</p>
        <button type="button" on:click=move |_|submit.run(edit(state.get_untracked(), move |_, source| {
            let actor = id(&selected.get_untracked())?;
            if !enabled.get_untracked() && source.simulation.is_none() { return Ok(()); }
            let mut simulation = source.simulation.clone().unwrap_or_default();
            if enabled.get_untracked() {
                let stop_distance_m = distance.get_untracked().trim().replace(',', ".").parse::<f32>()
                    .map_err(|_| "Distance d’arrêt : saisir une valeur entre 0,5 et 10 m.".to_owned())?;
                simulation.player_followers.insert(actor, PlayerFollowPolicy { version: 1, stop_distance_m });
            } else { simulation.player_followers.remove(&actor); }
            if enabled.get_untracked() && recruit.get_untracked() {
                let rules=simulation.party_combat.get_or_insert_with(Default::default);
                rules.recruitable.insert(actor);
                let quest=recruit_quest.get_untracked();
                let minimum=recruit_affinity.get_untracked();
                if quest.is_empty(){rules.recruitment_quests.remove(&actor);}else{rules.recruitment_quests.insert(actor,id(&quest)?);}
                if minimum.trim().is_empty(){rules.recruitment_affinity.remove(&actor);}else{
                    rules.recruitment_affinity.insert(actor,minimum.parse().map_err(|_|"Opinion minimale invalide".to_owned())?);
                }
            } else if let Some(rules) = &mut simulation.party_combat {
                rules.recruitable.remove(&actor);
                rules.recruitment_affinity.remove(&actor);
                rules.recruitment_quests.remove(&actor);
            }
            if let Ok(subject_id) = id(&subject.get_untracked()) {
                let rules = simulation.party_combat.get_or_insert_with(Default::default);
                let (observer, subject_id) = if reverse.get_untracked() { (subject_id, actor) } else { (actor, subject_id) };
                rules.companion_relations.retain(|rule| rule.observer != observer || rule.subject != subject_id);
                if enabled.get_untracked() && relation_enabled.get_untracked() {
                    let initial_text = relation_initial.get_untracked();
                    let initial = if initial_text.trim().is_empty() { None } else { Some(initial_text.trim().parse::<i16>().map_err(|_| "Opinion initiale invalide".to_owned())?) };
                    let rescue_delta = relation_delta.get_untracked().trim().parse::<i16>().map_err(|_| "Réaction au relèvement invalide".to_owned())?;
                    rules.companion_relations.push(CompanionRelationRule { observer, subject: subject_id, initial, rescue_delta, visible: relation_visible.get_untracked() });
                }
            } else if relation_enabled.get_untracked() {
                return Err("Choisir la personne concernée par cette relation.".into());
            }
            *source = source.with_simulation_definition(Some(simulation)).map_err(|error| error.to_string())?;
            Ok(())
        }))>"Examiner le suivi"</button>
    }
}
