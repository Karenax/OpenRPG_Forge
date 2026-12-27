//! Recent projects are identified before their workspace path changes.
use crate::{
    StudioCommand, StudioResponse,
    recent_projects_protocol::{Reply, Request},
};
use forge_core::ProjectId;
use forge_project::authoring::workspace::WorkspaceHostState;
use leptos::prelude::*;

#[component]
pub(super) fn RecentControls(state: RwSignal<Option<WorkspaceHostState>>) -> impl IntoView {
    let reply = RwSignal::new(None::<Reply>);
    let selected = RwSignal::new(String::new());
    let opened = RwSignal::new(String::new());
    let candidate = RwSignal::new(String::new());
    let path = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let status = RwSignal::new(String::new());
    let send = Callback::new(move |request: Request| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        status.set(String::new());
        wasm_bindgen_futures::spawn_local(async move {
            match crate::web::invoke_tauri(&StudioCommand::RecentProjects {
                request: Box::new(request),
            })
            .await
            {
                Ok(StudioResponse::RecentProjects { reply: value }) => {
                    if value.restart_required {
                        status.set("Enregistrez votre travail puis redémarrez Studio pour ouvrir ce projet.".into());
                    }
                    reply.set(Some(*value));
                }
                Ok(StudioResponse::Rejected { reason }) | Err(reason) => status.set(reason),
                Ok(_) => status.set("La liste des projets n’a pas pu être lue.".into()),
            }
            busy.set(false);
        });
    });
    Effect::new(move |_| send.run(Request::List));
    let revision = move || reply.get_untracked().and_then(|value| value.revision);
    view! {
        <details>
            <summary>"Projets récents"</summary>
            <label>"Projet ouvert"
                <select prop:value=move || opened.get() on:change=move |event| opened.set(event_target_value(&event))>
                    <option value="">"Choisir un projet…"</option>
                    {move || state.get().and_then(|value| value.head).map(|head| head.projects.into_iter().map(|project| view! {
                        <option value=project.id.to_string()>{project.name}</option>
                    }).collect_view())}
                </select>
            </label>
            <button type="button" disabled=move || busy.get() || opened.get().is_empty() on:click=move |_| {
                if let Ok(id) = opened.get_untracked().parse::<ProjectId>() { send.run(Request::RememberCurrent { expected: revision(), id }); }
            }>"Ajouter aux récents"</button>
            <label>"Projet récent"
                <select prop:value=move || selected.get() on:change=move |event| selected.set(event_target_value(&event))>
                    <option value="">"Choisir un projet…"</option>
                    {move || reply.get().map(|value| value.entries.into_iter().map(|project| view! {
                        <option value=project.id.to_string()>{format!("{} — {}", project.name, project.path)}</option>
                    }).collect_view())}
                </select>
            </label>
            <button type="button" disabled=move || busy.get() || selected.get().is_empty() on:click=move |_| {
                if let Ok(id) = selected.get_untracked().parse::<ProjectId>() { send.run(Request::OpenNext { expected: revision(), id }); }
            }>"Ouvrir au prochain démarrage"</button>
            <label>"Nouveau dossier du projet"
                <input type="text" prop:value=move || path.get() on:input=move |event| {
                    path.set(event_target_value(&event));
                    candidate.set(String::new());
                    reply.update(|value| if let Some(value) = value { value.preview = None; });
                }/>
            </label>
            <button type="button" disabled=move || busy.get() || path.get().trim().is_empty() on:click=move |_| {
                send.run(Request::InspectPath { path: path.get_untracked() });
            }>"Examiner ce dossier"</button>
            <Show when=move || reply.get().is_some_and(|value| value.preview.is_some())>
                <label>"Projet trouvé"
                    <select prop:value=move || candidate.get() on:change=move |event| candidate.set(event_target_value(&event))>
                        <option value="">"Choisir un projet…"</option>
                        {move || reply.get().and_then(|value| value.preview).map(|preview| preview.projects.into_iter().map(|project| view! {
                            <option value=project.id.to_string()>{project.name}</option>
                        }).collect_view())}
                    </select>
                </label>
                <Show when=move || reply.get().and_then(|value| value.preview).is_some_and(|preview| preview.projects.is_empty())>
                    <p>"Aucun projet vérifiable dans ce dossier."</p>
                </Show>
                <button type="button" disabled=move || busy.get() || candidate.get().is_empty() on:click=move |_| {
                    if let (Ok(id), Some(preview)) = (candidate.get_untracked().parse::<ProjectId>(), reply.get_untracked().and_then(|value| value.preview)) {
                        send.run(Request::AddPath { expected: revision(), id, path: preview.path, archive_hash: preview.archive_hash });
                    }
                }>"Ajouter le projet examiné"</button>
            </Show>
            <button type="button" disabled=move || busy.get() || selected.get().is_empty() || path.get().trim().is_empty() on:click=move |_| {
                if let Ok(id) = selected.get_untracked().parse::<ProjectId>() {
                    send.run(Request::Relocate { expected: revision(), id, path: path.get_untracked() });
                }
            }>"Associer ce dossier"</button>
            <p role="status">{move || status.get()}</p>
        </details>
    }
}
