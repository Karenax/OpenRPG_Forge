use super::super::draft::{DraftNotice, Field, bind};
use super::{Edit, document, edit};
use forge_gameplay::{MAX_EXPERIENCE_THRESHOLD, MAX_RANKS, ProgressionDefinition};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
use serde_json::Value;

#[derive(Clone, Copy)]
struct Fields {
    thresholds: RwSignal<String>,
}

impl Fields {
    fn draft_fields(self) -> Vec<Field> {
        vec![Field::new(self.thresholds)]
    }

    fn preview(self, state: Option<AuthoringState>) -> Edit {
        edit(state, move |_, source| {
            let text = self.thresholds.get_untracked();
            let mut thresholds = Vec::new();
            let mut previous = 0;
            for (index, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let value = line.parse::<u32>().map_err(|_| {
                    "Seuils d’expérience : saisir un total entier par ligne.".to_string()
                })?;
                if value == 0 || value <= previous {
                    return Err(format!(
                        "Seuils d’expérience : le rang {} doit dépasser le précédent.",
                        index + 2
                    ));
                }
                if value > MAX_EXPERIENCE_THRESHOLD {
                    return Err(format!(
                        "Seuils d’expérience : saisir au plus {MAX_EXPERIENCE_THRESHOLD} par rang."
                    ));
                }
                thresholds.push(value);
                previous = value;
            }
            if thresholds.len() + 1 > MAX_RANKS {
                return Err(format!(
                    "Seuils d’expérience : prévoir au plus {} rangs.",
                    MAX_RANKS
                ));
            }
            let progression =
                (!thresholds.is_empty()).then_some(ProgressionDefinition { thresholds });
            *source = source
                .with_progression_definition(progression)
                .map_err(|error| error.to_string())?;
            Ok(())
        })
    }

    fn load(self, current: Option<ProgressionDefinition>) {
        self.thresholds.set(
            current
                .map(|progression| {
                    progression
                        .thresholds
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default(),
        );
    }
}

#[component]
pub(super) fn ProgressionControls(
    state: RwSignal<Option<AuthoringState>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let fields = Fields {
        thresholds: RwSignal::new(String::new()),
    };
    let notice = bind(
        "editor.temporal_controls.progression.1",
        move || {
            let value = document(state)
                .and_then(|source| source.simulation)
                .and_then(|simulation| simulation.progression)
                .map_or(Value::Null, |progression| {
                    serde_json::to_value(progression.thresholds).unwrap_or(Value::Null)
                });
            ("progression".into(), value)
        },
        fields.draft_fields(),
        move || {
            fields.load(
                document(state)
                    .and_then(|source| source.simulation)
                    .and_then(|simulation| simulation.progression),
            );
        },
    );
    let preview_send = notice.submitter(send);

    view! {
        <DraftNotice notice=notice/>
        <p>"Un total cumulé par ligne : rang 2, puis suivants. Laisser vide pour désactiver. Le rang initial est 1 ; il ne modifie pas les dégâts."</p>
        <label>"Seuils d’expérience par rang"<textarea rows="6" maxlength="4096" prop:value=move ||fields.thresholds.get() on:input=move |event|fields.thresholds.set(event_target_value(&event))></textarea></label>
        <button on:click=move |_|preview_send.run(fields.preview(state.get_untracked()))>"Examiner la progression"</button>
    }
}
