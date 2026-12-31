//! A saved independent map can only join a module of its original project.
use super::{WorkspaceHostRequest, WorkspaceHostState};
use forge_project::authoring::SavedZone;
use leptos::prelude::*;

#[component]
pub(crate) fn AdoptionControls(
    state: RwSignal<Option<WorkspaceHostState>>,
    candidate: Memo<Option<SavedZone>>,
    on_review: Callback<(WorkspaceHostRequest, String)>,
) -> impl IntoView {
    let selected = RwSignal::new(String::new());
    let modules = Memo::new(move |_| {
        let Some(zone) = candidate.get() else {
            return Vec::new();
        };
        state.with(|workspace| {
            workspace
                .as_ref()
                .and_then(|s| s.head.as_ref())
                .and_then(|head| head.projects.iter().find(|p| p.id == zone.project_id))
                .map(|p| {
                    p.modules
                        .iter()
                        .map(|m| (m.id, m.name.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    Effect::new(move |_| {
        candidate.track();
        modules.track();
        selected.set(String::new());
    });
    view! {
        <Show when=move ||candidate.get().is_some()>
            <p>"Rattacher la carte conserve sa sauvegarde indépendante. Seuls les modules du même projet sont proposés."</p>
            <label>"Module de destination"
                <select disabled=move ||modules.with(Vec::is_empty) prop:value=move ||selected.get()
                    on:change=move |e|selected.set(event_target_value(&e))>
                    <option value="">{move ||if modules.with(Vec::is_empty){"Aucun module compatible"}else{"Choisir un module…"}}</option>
                    {move ||modules.get().into_iter().map(|(id,name)|view!{<option value=id.to_string()>{name}</option>}).collect_view()}
                </select>
            </label>
            <button type="button" disabled=move ||selected.get().is_empty() on:click=move |_|{
                let Some(zone)=candidate.get_untracked() else{return};
                let Some((module_id,name))=modules.get_untracked().into_iter().find(|(id,_)|id.to_string()==selected.get_untracked()) else{return};
                on_review.run((WorkspaceHostRequest::ReviewAdoption{
                    area_id:zone.area_id,project_id:zone.project_id,module_id,expected_archive_hash:zone.saved_hash
                },format!("Rattacher « {} » au module « {name} » en conservant la carte indépendante.",zone.name)));
            }>"Examiner le rattachement"</button>
        </Show>
    }
}
