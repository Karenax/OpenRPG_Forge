//! Shared form draft client; pending text outlives a selected object's form.
use crate::{
    atelier_drafts::{ObjectInspector, StoredDraft, TransformDraft},
    atelier_protocol::{Intent, Reply, Request},
    atelier_ui::{invoke, periodic},
};
use leptos::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone)]
struct Pending {
    expected: u64,
    draft: TransformDraft,
}

#[derive(Clone, Copy)]
pub(super) struct DraftClient {
    pending: RwSignal<BTreeMap<String, Pending>>,
    remote: RwSignal<Vec<StoredDraft>>,
    sending: RwSignal<bool>,
    error: RwSignal<String>,
    closing: RwSignal<bool>,
    recovery: crate::atelier_recovery::Recovery,
}

impl DraftClient {
    pub fn new() -> Self {
        let client = Self {
            pending: RwSignal::new(BTreeMap::new()),
            remote: RwSignal::new(Vec::new()),
            sending: RwSignal::new(false),
            error: RwSignal::new(String::new()),
            closing: RwSignal::new(false),
            recovery: crate::atelier_recovery::Recovery::for_atelier(),
        };
        periodic(move || client.flush());
        client
    }

    pub fn observe(self, drafts: &[StoredDraft]) {
        // An older poll may finish after a save acknowledgement. Never regress.
        self.remote.update(|current| {
            for incoming in drafts {
                if let Some(old) = current
                    .iter_mut()
                    .find(|v| v.draft.scope.key() == incoming.draft.scope.key())
                {
                    if incoming.version > old.version {
                        *old = incoming.clone();
                    }
                } else {
                    current.push(incoming.clone());
                }
            }
        });
    }

    pub fn has_newer(self, drafts: &[StoredDraft]) -> bool {
        self.remote.with_untracked(|known| {
            drafts.iter().any(|incoming| {
                known
                    .iter()
                    .find(|d| d.draft.scope.key() == incoming.draft.scope.key())
                    .is_none_or(|d| incoming.version > d.version)
            })
        })
    }

    fn value(self, inspector: &ObjectInspector) -> TransformDraft {
        let key = inspector.scope.key();
        self.pending
            .with(|p| p.get(&key).map(|p| p.draft.clone()))
            .or_else(|| {
                self.remote.with(|r| {
                    r.iter()
                        .find(|d| d.draft.scope.key() == key)
                        .map(|d| d.draft.clone())
                })
            })
            .unwrap_or_else(|| TransformDraft {
                scope: inspector.scope.clone(),
                fields: inspector.accepted.clone(),
            })
    }

    fn change(self, draft: TransformDraft) {
        // Local edits invalidate immediately. A later save acknowledgement must
        // not cancel a fresh preview submitted after this edit was acknowledged.
        crate::authoring_shortcuts::cancel_preview();
        let key = draft.scope.key();
        let expected = self.remote.with_untracked(|r| {
            r.iter()
                .find(|d| d.draft.scope.key() == key)
                .map_or(0, |d| d.version)
        });
        self.pending.update(|p| {
            p.entry(key)
                .and_modify(|p| p.draft = draft.clone())
                .or_insert(Pending { expected, draft });
        });
        // All queued objects belong to this client, not to a disposable form.
        self.flush();
    }

    pub fn close(self) {
        self.closing.set(true);
        self.flush();
    }

    fn flush(self) {
        if self.sending.get_untracked() || !self.error.with_untracked(String::is_empty) {
            return;
        }
        let next = self
            .pending
            .with_untracked(|p| p.iter().next().map(|(k, v)| (k.clone(), v.clone())));
        if let Some((key, pending)) = next {
            self.sending.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match invoke(Request::SaveDraft {
                    expected: pending.expected,
                    draft: pending.draft.clone(),
                })
                .await
                {
                    Ok(reply) => {
                        self.observe(&reply.drafts);
                        let version = reply
                            .drafts
                            .iter()
                            .find(|d| d.draft.scope.key() == key)
                            .map(|d| d.version);
                        if let Some(version) = version {
                            self.pending.update(|all| {
                                if let Some(newer) = all.get_mut(&key) {
                                    if newer.draft == pending.draft {
                                        all.remove(&key);
                                    } else {
                                        newer.expected = version;
                                    }
                                }
                            });
                        } else {
                            self.error
                                .set("Accusé de conservation absent ; fermeture suspendue.".into());
                        }
                    }
                    Err(error) => self.error.set(error),
                }
                self.sending.set(false);
            });
        } else if self.closing.get_untracked() {
            self.sending.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(error) = invoke(Request::Repatriate).await {
                    self.error.set(error);
                }
                self.sending.set(false);
            });
        }
    }
}

fn describe_draft(version: &forge_project::workspace::draft_recovery::DraftVersion) -> String {
    let Some(draft) = &version.draft else {
        return "Version illisible ou d’une autre identité".into();
    };
    let Ok(fields) =
        serde_json::from_value::<crate::atelier_transform::TransformFields>(draft.fields.clone())
    else {
        return "Valeurs illisibles".into();
    };
    format!(
        "Position : {} · Rotation : {} · Échelle : {}",
        fields.position.join(", "),
        fields.rotation_delta.join(", "),
        fields.scale.join(", ")
    )
}

#[component]
pub(super) fn Inspector(
    #[prop(into)] reply: Signal<Reply>,
    client: DraftClient,
    submit: Callback<Intent>,
) -> impl IntoView {
    let inspector = Memo::new(move |_| reply.get().snapshot.inspector);
    let value = Memo::new(move |_| inspector.get().map(|i| client.value(&i)));
    Effect::new(move |_| {
        let _ = client.recovery.epoch.get();
        let Some(i) = inspector.get() else { return };
        let Some(v) = value.get() else { return };
        let (Ok(project), Ok(area), Ok(base)) = (
            i.scope.project.parse(),
            i.scope.area.parse(),
            i.scope.base_hash.parse(),
        ) else {
            return;
        };
        let (Ok(source), Ok(baseline), Ok(fields)) = (
            serde_json::to_value(&v.scope),
            serde_json::to_value(&i.accepted),
            serde_json::to_value(&v.fields),
        ) else {
            return;
        };
        client.recovery.observe(
            forge_project::workspace::draft_recovery::FormDraft {
                schema_version: 1,
                identity: forge_project::workspace::draft_recovery::DraftIdentity {
                    project,
                    area,
                    form: "atelier.transform".into(),
                    object: i.scope.object,
                },
                base,
                source,
                baseline,
                fields,
            },
            !reply.get().snapshot.dirty,
        );
    });
    let stale = move || match (inspector.get(), value.get()) {
        (Some(i), Some(v)) => i.scope != v.scope,
        _ => false,
    };
    view! {
        <section class="atelier-transform-inspector">
            <Show when=move ||inspector.get().is_some() fallback=||view!{<p>"Sélectionnez un objet placé dans la scène pour modifier ses propriétés."</p>}>
                <header class="atelier-inspected-object"><strong>{move ||inspector.get().map(|i|i.label).unwrap_or_default()}</strong><span>{move ||if inspector.get().is_some_and(|i|i.locked){"Lecture seule"}else{"Transformation précise"}}</span></header>
                <fieldset disabled=move ||inspector.get().is_none_or(|i|i.locked)||stale()||client.closing.get()>
                    {[("Position · m",0),("Rotation relative · °",1),("Échelle",2)].into_iter().map(|(label,group)|view! {
                        <div class="atelier-transform-group"><h3>{label}</h3><div class="atelier-transform-axes">
                            {['X','Y','Z'].into_iter().enumerate().map(move |(axis,name)|view! {
                                <label>{name.to_string()}<input inputmode="decimal" maxlength="64" aria-label=format!("{label} · {name}")
                                    prop:value=move || value.get().map(|v| match group {0=>v.fields.position[axis].clone(),1=>v.fields.rotation_delta[axis].clone(),_=>v.fields.scale[axis].clone()}).unwrap_or_default()
                                    on:input=move |event| { if let Some(mut draft)=value.get_untracked() {
                                        let text=event_target_value(&event);
                                        match group {0=>draft.fields.position[axis]=text,1=>draft.fields.rotation_delta[axis]=text,_=>draft.fields.scale[axis]=text}
                                        client.change(draft);
                                    }}/></label>
                            }).collect_view()}
                        </div></div>
                    }).collect_view()}
                    <button disabled=move ||client.sending.get()||!client.pending.with(BTreeMap::is_empty)
                        on:click=move |_|if let Some(draft)=value.get_untracked(){submit.run(Intent::PreviewTransform{draft:Box::new(draft)});}>
                        "Prévisualiser dans la carte"
                    </button>
                </fieldset>
                <Show when=stale><p role="alert">"Carte modifiée · reprenez ses valeurs ci-dessous."</p></Show>
                <button disabled=move ||client.sending.get() on:click=move |_|if let Some(i)=inspector.get_untracked(){
                    client.change(TransformDraft{scope:i.scope,fields:i.accepted});
                }>"Reprendre les valeurs de la carte"</button>
                <details><summary>"Repères et rotation"</summary><p>"Position en mètres ; rotation relative selon les axes du monde X, Y puis Z. Les deux fenêtres partagent le brouillon jusqu’à votre choix."</p></details>
            </Show>
            <output aria-live="polite">{move ||if client.sending.get()||!client.pending.with(BTreeMap::is_empty){"Conservation du brouillon en cours…"}else if inspector.get().is_some_and(|i|client.remote.with(|r|r.iter().any(|d|d.draft.scope.key()==i.scope.key()))){"Brouillon de session conservé · non appliqué"}else{""}}</output>
            <Show when=move ||client.recovery.choice().is_some()>
                <aside class="draft-conflict" role="status">
                    <p>"Un brouillon enregistré existe pour cet objet. Choisissez la saisie à reprendre."</p>
                    <p>{move ||client.recovery.choice().map(|version|describe_draft(&version))}</p>
                    <button disabled=move || match (inspector.get(), value.get()) { (Some(i), Some(v)) => v.fields != i.accepted, _ => true }
                        on:click=move |_| {
                            let Some(draft) = client.recovery.choice().and_then(|v| v.draft) else { return };
                            let (Ok(scope), Ok(fields)) = (serde_json::from_value::<crate::atelier_drafts::DraftScope>(draft.source), serde_json::from_value::<crate::atelier_transform::TransformFields>(draft.fields)) else { return };
                            let Some(i) = inspector.get_untracked() else { return };
                            if scope.project != i.scope.project || scope.area != i.scope.area || scope.object != i.scope.object || !scope.valid() || !fields.bounded() { return; }
                            client.change(TransformDraft { scope, fields });
                            client.recovery.accept();
                        }>"Reprendre le brouillon enregistré"</button>
                    <button on:click=move |_| client.recovery.accept()>"Garder la saisie actuelle"</button>
                </aside>
            </Show>
            <Show when=move ||client.recovery.error().is_some()>
                <aside class="draft-conflict" role="alert">
                    <p>{move ||client.recovery.error().map(|error|format!("Reprise indisponible : {error}"))}</p>
                    <button on:click=move |_|client.recovery.retry()>"Réessayer la lecture"</button>
                    <button on:click=move |_|client.recovery.review_pending()>"Examiner une écriture interrompue"</button>
                </aside>
            </Show>
            <Show when=move ||client.recovery.pending().is_some()>
                <aside class="draft-conflict" role="status">
                    <p>"Une écriture a été interrompue. Choisissez la version à conserver."</p>
                    <p>{move ||client.recovery.pending().map(|review|format!("Tentative : {}", describe_draft(&review.pending)))}</p>
                    <p>{move ||client.recovery.pending().map(|review|review.saved.as_ref().map_or_else(|| "Aucun brouillon enregistré.".into(), |saved|format!("Enregistré : {}", describe_draft(saved))))}</p>
                    <button disabled=move ||client.recovery.pending().is_none_or(|review|review.pending.draft.is_none() || review.saved.is_some_and(|saved|saved.draft.is_none()))
                        on:click=move |_|client.recovery.resolve_pending(true)>"Récupérer la tentative"</button>
                    <button on:click=move |_|client.recovery.resolve_pending(false)>"Archiver la tentative et conserver l’existant"</button>
                </aside>
            </Show>
            <Show when=move ||!client.error.with(String::is_empty)>
                <p role="alert">{move ||client.error.get()}</p>
                <button on:click=move |_|{client.error.set(String::new());client.flush();}>"Réessayer la conservation"</button>
                <button disabled=move ||client.sending.get() on:click=move |_|{
                    client.pending.update(|pending|for (key,p) in pending {
                        p.expected=client.remote.with_untracked(|r|r.iter().find(|v|v.draft.scope.key()==*key).map_or(0,|v|v.version));
                    });
                    client.error.set(String::new());client.flush();
                }>"Remplacer le brouillon conservé par ma saisie"</button>
                <button disabled=move ||client.sending.get() on:click=move |_|{
                    client.pending.update(BTreeMap::clear);client.error.set(String::new());client.flush();
                }>"Abandonner mes saisies non conservées"</button>
                <button on:click=move |_|{client.closing.set(false);}>"Rester dans l’atelier"</button>
            </Show>
        </section>
    }
}
