//! Provider-free inspection and explicit approval of the selected quest condition.
use crate::{
    StudioCommand, StudioResponse,
    local_quest_repair_protocol::{Reply, Request},
};
use forge_core::Vec3;
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

#[component]
pub(super) fn LocalQuestRepair(
    state: RwSignal<Option<AuthoringState>>,
    host_busy: RwSignal<bool>,
    selected: RwSignal<String>,
    bounds: RwSignal<[String; 6]>,
    on_applied: Callback<AuthoringState>,
) -> impl IntoView {
    let fact_quest = RwSignal::new(String::new());
    let guide_step = RwSignal::new(1u8);
    let busy = RwSignal::new(false);
    let reply = RwSignal::new(None::<Reply>);
    let status = RwSignal::new(String::new());
    let epoch = RwSignal::new(0u64);
    Effect::new(move |_| {
        let _ = (
            selected.get(),
            fact_quest.get(),
            guide_step.get(),
            bounds.get(),
            state
                .get()
                .and_then(|state| state.zone_head)
                .and_then(|head| head.content_hash().ok()),
        );
        reply.set(None);
        epoch.update(|value| *value = value.wrapping_add(1));
    });
    let send = Callback::new(move |request: Request| {
        if busy.get_untracked() || host_busy.get_untracked() {
            return;
        }
        let generation = epoch.get_untracked();
        if matches!(
            request,
            Request::Preview { .. }
                | Request::Diagnose { .. }
                | Request::ReadFacts { .. }
                | Request::Cancel
        ) {
            reply.set(None);
        }
        busy.set(true);
        status.set(String::new());
        wasm_bindgen_futures::spawn_local(async move {
            match crate::web::invoke_tauri(&StudioCommand::LocalQuestRepair {
                request: Box::new(request),
            })
            .await
            {
                Ok(StudioResponse::LocalQuestRepair { reply: value }) => {
                    let applied = value.authoring.is_some();
                    if let Some(authoring) = value.authoring.as_ref() {
                        on_applied.run((**authoring).clone());
                    }
                    if applied || epoch.get_untracked() == generation {
                        status.set(value.message.clone());
                        reply.set(Some(*value));
                    } else {
                        status
                            .set("La sélection a changé ; examinez à nouveau la condition.".into());
                    }
                }
                Ok(StudioResponse::Rejected { reason }) | Err(reason) => status.set(reason),
                Ok(_) => status.set("La correction n’a pas pu être examinée.".into()),
            }
            busy.set(false);
        });
    });
    view! {
        <section aria-label="Correction locale de quête">
            <details>
                <summary>"Construire trois quêtes sur deux cartes"</summary>
                <label>"Étape à préparer"
                    <select prop:value=move ||guide_step.get().to_string() on:change=move |event| {
                        if let Ok(step) = event_target_value(&event).parse::<u8>() { if (1..=3).contains(&step) { guide_step.set(step); } }
                    }>
                        <option value="1">"1 · Choisir la première issue"</option>
                        <option value="2">"2 · Préparer la suite"</option>
                        <option value="3">"3 · Adapter la dernière quête"</option>
                    </select>
                </label>
                <p>{move ||match guide_step.get() {
                    1 => "Sur la première carte, prévoyez deux preuves. Chaque solution consomme l’une d’elles ; l’autre révèle le choix.",
                    2 => "Sur la première carte, préparez la deuxième quête avec la première en préalable. Dans Passages, exigez la deuxième quête terminée. Examinez, appliquez, sauvegardez et rouvrez.",
                    _ => "Sur la deuxième carte, choisissez « Posséder une preuve sans l’autre » pour chaque issue. Prévisualisez puis testez les deux choix et la possession des deux preuves.",
                }}</p>
                <p>"Après chaque modification, relisez la quête. Testez en jeu le passage, l’origine des preuves et le cas où les deux sont présentes."</p>
            </details>
            <label>"Quête à relire"
                <select prop:value=move || fact_quest.get() on:change=move |event| fact_quest.set(event_target_value(&event))>
                    <option value="">"Choisir une quête…"</option>
                    {move || state.get().and_then(|state| state.zone_head).and_then(|head| head.corrections.gameplay)
                        .map(|document| document.quests.into_iter().map(|quest| view! { <option value=quest.id.to_string()>{quest.name}</option> }).collect_view())}
                </select>
            </label>
            <button type="button" disabled=move || busy.get() || host_busy.get() || fact_quest.get().is_empty() on:click=move |_| {
                if let (Ok(quest), Some(head)) = (fact_quest.get_untracked().parse(), state.get_untracked().and_then(|state| state.zone_head))
                    && let Ok(expected_head) = head.content_hash() {
                    send.run(Request::ReadFacts { expected_head, quest });
                }
            }>"Relire les faits de la quête"</button>
            <Show when=move || reply.get().is_some_and(|value| value.facts.is_some())>
                <p>"Définitions de la carte courante ; la progression de partie n’est pas incluse."</p>
                {move || reply.get().and_then(|value| value.facts).map(|facts| facts.quests.into_iter().map(|quest| view! {
                    <section><strong>{quest.name.clone()}</strong>
                        <p>{guide_message(guide_step.get(), &quest)}</p>
                        <p>{format!("{} quête(s) préalables", quest.prerequisites.len())}</p>
                        <ul>{quest.solutions.into_iter().map(|solution| view! {
                            <li><span>{format!("{} · {}", solution.name, condition_label(&solution.condition))}</span>
                                <details><summary>"Détails de la condition"</summary><pre>{serde_json::to_string_pretty(&solution.condition).unwrap_or_default()}</pre></details>
                            </li>
                        }).collect_view()}</ul>
                    </section>
                }).collect_view())}
            </Show>
            <button type="button" disabled=move || busy.get() || host_busy.get() || state.get().and_then(|state| state.zone_head).is_none() on:click=move |_| {
                if let Some(head) = state.get_untracked().and_then(|state| state.zone_head)
                    && let Ok(expected_head) = head.content_hash() {
                    send.run(Request::Diagnose { expected_head });
                }
            }>"Contrôler la carte sans modifier"</button>
            <Show when=move || reply.get().is_some_and(|value| value.diagnostic.is_some())>
                <ul>{move || reply.get().and_then(|value| value.diagnostic).map(|report| report.findings.into_iter().map(|finding| view! { <li><span>{finding.label}</span><details><summary>"Repère de la source"</summary><code>{finding.subject.to_string()}</code></details></li> }).collect_view())}</ul>
                <Show when=move || reply.get().and_then(|value| value.diagnostic).is_some_and(|report| report.findings.is_empty())>
                    <p>"Aucun défaut trouvé parmi les contrôles effectués."</p>
                </Show>
                <Show when=move || reply.get().and_then(|value| value.diagnostic).is_some_and(|report| !report.passages_checked)>
                    <p>"Les passages du module n’ont pas pu être contrôlés."</p>
                </Show>
                <Show when=move || reply.get().and_then(|value| value.diagnostic).is_some_and(|report| report.truncated)>
                    <p>"Seuls les 64 premiers résultats sont affichés."</p>
                </Show>
                <p>"Le franchissement physique n’a pas été vérifié ; essayez le passage en jeu."</p>
            </Show>
            <button type="button" disabled=move || busy.get() || host_busy.get() || selected.get().is_empty() on:click=move |_| {
                let result = (|| {
                    let target = serde_json::from_str(&selected.get_untracked()).map_err(|_| "Choisissez une condition de quête.".to_owned())?;
                    let head = state.get_untracked().and_then(|state| state.zone_head).ok_or("Ouvrez une carte.")?;
                    let values = bounds.get_untracked();
                    let number = |index: usize| values[index].parse::<f32>().map_err(|_| "Vérifiez les limites de la région.".to_owned());
                    Ok::<_, String>(Request::Preview { expected_head: head.content_hash()?, target, region: forge_project::assistant::selection::Region {
                        minimum: Vec3::new(number(0)?,number(2)?,number(4)?), maximum: Vec3::new(number(1)?,number(3)?,number(5)?),
                    } })
                })();
                match result { Ok(request) => send.run(request), Err(error) => status.set(error) }
            }>"Examiner une correction locale"</button>
            <Show when=move || reply.get().is_some_and(|value| value.review_hash.is_some())>
                <p>"Seul l’état requis par cette condition sera modifié."</p>
                {move || reply.get().map(|value| value.changes.into_iter().map(|change| view! {
                    <p>{format!("Avant : {} · Après : {}", display_status(change.before.as_ref()), display_status(change.after.as_ref()))}</p>
                }).collect_view())}
                <button type="button" disabled=move || busy.get() || host_busy.get() on:click=move |_| {
                    if let Some(hash) = reply.get_untracked().and_then(|value| value.review_hash) { send.run(Request::Apply { expected_review: hash }); }
                }>"Appliquer cette correction"</button>
                <button type="button" disabled=move || busy.get() on:click=move |_| send.run(Request::Cancel)>"Abandonner"</button>
            </Show>
            <p role="status">{move || status.get()}</p>
        </section>
    }
}

fn display_status(value: Option<&serde_json::Value>) -> &'static str {
    match value.and_then(serde_json::Value::as_str) {
        Some("available") => "À découvrir",
        Some("active") => "En cours",
        Some("completed") => "Terminée",
        Some("failed") => "Échec",
        _ => "Indisponible",
    }
}

fn condition_label(condition: &forge_gameplay::Condition) -> String {
    use forge_gameplay::Condition;
    match condition {
        Condition::Always => "Toujours".into(),
        Condition::Quest { status, .. } => format!("État de quête : {}", status.label()),
        Condition::HasItem { quantity, .. } => format!("Objet requis : {quantity}"),
        Condition::LacksItem { .. } => "Objet absent de l’inventaire".into(),
        Condition::ActorDefeated { .. } => "Personnage vaincu".into(),
        Condition::ObjectDestroyed { .. } => "Objet détruit".into(),
        Condition::Variable { .. } => "Variable de récit".into(),
        Condition::Relation { .. } => "Relation".into(),
        Condition::All { conditions } => format!(
            "Toutes les conditions : {}",
            conditions
                .iter()
                .map(condition_label)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Condition::Any { conditions } => format!(
            "Une condition parmi : {}",
            conditions
                .iter()
                .map(condition_label)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn guide_message(
    stage: u8,
    fact: &forge_project::assistant::quest_facts::QuestFact,
) -> &'static str {
    use forge_project::assistant::quest_facts::{GuideObservation, guide_observation};
    match guide_observation(stage, fact) {
        Some(GuideObservation::DistinctCosts) => {
            "Deux coûts distincts sont définis. Vérifiez leurs sources et leur disponibilité avant l’aperçu."
        }
        Some(GuideObservation::MissingDistinctCosts) => {
            "Prochaine retouche : définir deux solutions consommant chacune une preuve différente."
        }
        Some(GuideObservation::MiddleQuest) => {
            "Prochaine retouche : liez la deuxième quête à la première et exigez sa fin pour le passage, puis examinez les aperçus."
        }
        Some(GuideObservation::ItemCondition) => {
            "Une condition d’objet existe. Vérifiez les deux issues ; cette condition ne garantit pas l’exclusivité des preuves."
        }
        Some(GuideObservation::ExclusiveItemConditions) => {
            "Les deux conditions excluent la possession simultanée. Vérifiez le passage et l’origine des preuves."
        }
        Some(GuideObservation::MissingItemCondition) => {
            "Prochaine retouche : conditionner les issues à la preuve conservée."
        }
        None => "Choisissez une étape.",
    }
}
