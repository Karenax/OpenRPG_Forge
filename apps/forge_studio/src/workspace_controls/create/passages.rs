//! No path or free-text identifier is accepted from a passage editor.
use super::{
    Creation, WorkspaceAction, WorkspaceHostRequest,
    passage_form::{FieldEdit, PassageForm},
};
use leptos::prelude::*;

#[component]
pub(super) fn PassageControls(
    controls: Creation,
    selected: RwSignal<String>,
    project: RwSignal<String>,
) -> impl IntoView {
    let form = Memo::new(move |_| {
        let module = selected.get();
        let project = project.get();
        let data = controls
            .state
            .with(|state| PassageForm::read(state.as_ref(), &module))?;
        if !project.is_empty() && data.project_id.to_string() != project {
            return Err(
                "Le module sélectionné ne correspond pas au projet choisi dans « Configurer le jeu ».",
            );
        }
        Ok(data)
    });
    // The top-level module selector is outside the proposal fieldset.
    Effect::new(move |_| {
        let selected = selected.get();
        let project = project.get();
        let stale = controls.pending.with(|pending| matches!(
            pending, Some(WorkspaceHostRequest::Apply { request })
                if matches!(&request.action, WorkspaceAction::ConfigurePassages { module_id, project_id, .. }
                    if module_id.to_string() != selected || (!project.is_empty() && project_id.to_string() != project))
        ));
        if stale {
            controls.pending.set(None);
        }
    });
    view! {
        <details>
            <summary>"Passages entre les cartes du module"</summary>
            <p>"Choisissez une porte et sa carte d’arrivée."</p>
            {move || match form.get() {
                Err(reason) => view! { <p role="status">{reason}</p> }.into_any(),
                Ok(form) => view! { <PassageEditor controls=controls form=form/> }.into_any(),
            }}
        </details>
    }
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "One editor keeps the source, door and destination choices consistent"
)]
fn PassageEditor(controls: Creation, form: PassageForm) -> impl IntoView {
    let (source, door, target) = form.selection();
    let source = RwSignal::new(source);
    let door = RwSignal::new(door);
    let target = RwSignal::new(target);
    let data = StoredValue::new(form);
    let use_arrival = RwSignal::new(false);
    let required_quest = RwSignal::new(String::new());
    let x = RwSignal::new(String::new());
    let y = RwSignal::new(String::new());
    let z = RwSignal::new(String::new());
    let facing = RwSignal::new(String::new());
    Effect::new(move |_| {
        let link = data.with_value(|form| form.link(&source.get(), &door.get()));
        let arrival = link.and_then(|link| link.arrival);
        required_quest.set(
            link.and_then(|link| link.required_quest)
                .map_or_else(String::new, |quest| quest.to_string()),
        );
        use_arrival.set(arrival.is_some());
        let values = arrival.map_or([0; 4], |value| {
            [
                value.position_mm[0],
                value.position_mm[1],
                value.position_mm[2],
                value.facing_millidegrees,
            ]
        });
        x.set((f64::from(values[0]) / 1000.0).to_string());
        y.set((f64::from(values[1]) / 1000.0).to_string());
        z.set((f64::from(values[2]) / 1000.0).to_string());
        facing.set((f64::from(values[3]) / 1000.0).to_string());
    });
    let doors = Memo::new(move |_| {
        data.with_value(|form| {
            form.door_choices(&source.get())
                .into_iter()
                .map(|(id, name)| (id.to_string(), name))
                .collect::<Vec<_>>()
        })
    });
    let targets = Memo::new(move |_| {
        data.with_value(|form| {
            form.targets_for(&source.get())
                .map(|(id, name)| (id.to_string(), name.clone()))
                .collect::<Vec<_>>()
        })
    });
    let linked =
        Memo::new(move |_| data.with_value(|form| form.link(&source.get(), &door.get()).is_some()));
    let stale = Memo::new(move |_| {
        let source = source.get();
        let door = door.get();
        data.with_value(|form| {
            form.link(&source, &door).is_some_and(|link| {
                !form.targets.iter().any(|(id, _)| *id == link.destination)
                    || !form.doors(&source).iter().any(|(id, _)| *id == link.door)
                    || link.required_quest.is_some_and(|quest| {
                        !form.quests(&source).iter().any(|(id, _)| *id == quest)
                    })
            })
        })
    });
    let ready = Memo::new(move |_| {
        data.with_value(|form| {
            form.doors(&source.get())
                .iter()
                .any(|(id, _)| id.to_string() == door.get())
        }) && !targets.get().is_empty()
    });
    let review = move |remove: bool| {
        let source = source.get_untracked();
        let door = door.get_untracked();
        let target = target.get_untracked();
        let choice = (!remove).then_some(target.as_str());
        let action = data.with_value(|form| {
            let current = controls.state.with_untracked(|state| {
                PassageForm::read(state.as_ref(), &form.module_id.to_string())
            })?;
            if &current != form {
                return Err("La configuration a changé. Actualisez le passage avant de réessayer.");
            }
            if remove {
                current.review(&source, &door, choice)
            } else {
                let arrival = parse_arrival(
                    use_arrival.get_untracked(),
                    [
                        &x.get_untracked(),
                        &y.get_untracked(),
                        &z.get_untracked(),
                        &facing.get_untracked(),
                    ],
                )?;
                let quest = required_quest.get_untracked();
                current.review_with_requirements(
                    &source,
                    &door,
                    choice,
                    FieldEdit::Replace(arrival),
                    FieldEdit::Replace((!quest.is_empty()).then_some(quest.as_str())),
                )
            }
        });
        match action {
            Ok(action) => controls.review(
                action,
                if remove {
                    "Retirer le passage sélectionné sans supprimer la porte".into()
                } else {
                    "Configurer le passage sélectionné".into()
                },
            ),
            Err(reason) => controls.error.set(reason.to_owned()),
        }
    };
    view! {
        <p>{data.with_value(|form| form.title.clone())}</p>
        {move || stale.get().then(|| view! {<p role="alert">"Le passage enregistré ne correspond plus aux cartes, portes ou quêtes disponibles. Remplacez-le ou retirez-le."</p>})}
        <label>"Carte de départ"
            <select prop:value=move || source.get() on:change=move |event| {
                let value = event_target_value(&event);
                let link = data.with_value(|form| form.first_link(&value));
                source.set(value);
                door.set(link.map_or_else(String::new, |link| link.door.to_string()));
                target.set(link.map_or_else(String::new, |link| link.destination.to_string()));
            }>
                <option value="">"Choisir une carte…"</option>
                {data.with_value(|form| form.sources.iter().map(|item| view! {
                    <option value=item.area_id.to_string() selected={source.get_untracked()==item.area_id.to_string()}>{item.name.clone()}</option>
                }).collect_view())}
            </select>
        </label>
        <label>"Porte de départ"
            <select prop:value=move || door.get() on:change=move |event| {
                let value = event_target_value(&event);
                let destination = data.with_value(|form| form.link(&source.get_untracked(), &value))
                    .map_or_else(String::new, |link| link.destination.to_string());
                door.set(value);
                target.set(destination);
            }>
                <option value="">"Choisir une porte…"</option>
                {move || doors.get().into_iter().map(|(id, name)| view! {
                    <option value=id.clone() selected={door.get_untracked()==id}>{name}</option>
                }).collect_view()}
            </select>
        </label>
        {move || (source.get().is_empty() || doors.get().is_empty()).then(|| view! {<p>"Ajoutez une porte à cette carte, puis enregistrez et fermez la carte."</p>})}
        <label>"Carte d’arrivée et position du joueur"
            <select prop:value=move || target.get() on:change=move |event| target.set(event_target_value(&event))>
                <option value="">"Choisir une carte…"</option>
                {move || targets.get().into_iter().map(|(id, name)| view! {
                    <option value=id.clone() selected={target.get_untracked()==id}>{name}</option>
                }).collect_view()}
            </select>
        </label>
        {move || targets.get().is_empty().then(|| view! {<p>"Incluez une autre carte avec un joueur dans la configuration du jeu."</p>})}
        {move || (linked.get() && !stale.get()).then(|| view! {<p>"Cette porte a déjà un passage : modifiez sa carte d’arrivée puis examinez le changement."</p>})}
        <label>"Quête à terminer avant le passage"
            <select prop:value=move ||required_quest.get() on:change=move |event|required_quest.set(event_target_value(&event))>
                <option value="">"Aucune quête requise"</option>
                {move ||data.with_value(|form| form.quest_choices(&source.get(), &door.get()).into_iter().map(|(id, name)|view!{<option value=id.to_string()>{name}</option>}).collect_view())}
            </select>
        </label>
        <p>"Le passage reste fermé tant que cette quête de la carte de départ n’est pas terminée, même si la porte est ouverte."</p>
        <label><input type="checkbox" prop:checked=move || use_arrival.get() on:change=move |event| use_arrival.set(event_target_checked(&event))/>
            "Définir une arrivée pour cette porte"</label>
        {move || use_arrival.get().then(|| view! {
            <fieldset><legend>"Position et direction à l’arrivée"</legend>
                <label>"X (m)" <input type="number" step="0.001" prop:value=move || x.get() on:input=move |event| x.set(event_target_value(&event))/></label>
                <label>"Hauteur Y du centre du joueur (m)" <input type="number" step="0.001" prop:value=move || y.get() on:input=move |event| y.set(event_target_value(&event))/></label>
                <label>"Z (m)" <input type="number" step="0.001" prop:value=move || z.get() on:input=move |event| z.set(event_target_value(&event))/></label>
                <label>"Direction (degrés)" <input type="number" step="0.001" prop:value=move || facing.get() on:input=move |event| facing.set(event_target_value(&event))/></label>
            </fieldset>
        })}
        <button type="button" disabled=move || !ready.get() || door.get().is_empty() || target.get().is_empty()
            on:click=move |_|review(false)>"Examiner le passage"</button>
        {move || linked.get().then(move || view! {
            <button type="button" on:click=move |_|review(true)>"Examiner le retrait du passage"</button>
        })}
    }
}

fn parse_arrival(
    enabled: bool,
    fields: [&str; 4],
) -> Result<Option<forge_project::module_package::PassageArrival>, &'static str> {
    if !enabled {
        return Ok(None);
    }
    let mut values = [0_i32; 4];
    for (index, field) in fields.into_iter().enumerate() {
        let value: f64 = field
            .parse()
            .map_err(|_| "Renseignez une position et une direction valides.")?;
        let maximum = if index == 3 { 360.0 } else { 1_000_000.0 };
        if !value.is_finite() || value.abs() > maximum {
            return Err("La position ou la direction dépasse les limites permises.");
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            values[index] = (value * 1000.0).round() as i32;
        }
    }
    Ok(Some(forge_project::module_package::PassageArrival {
        version: 1,
        position_mm: [values[0], values[1], values[2]],
        facing_millidegrees: values[3],
    }))
}
