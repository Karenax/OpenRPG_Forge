//! Cross-document shortcuts and reverse links to the authored choices.
use super::*;
use crate::authoring_gameplay_links::{DialogueReturnTarget, choice_quests};
use forge_gameplay::CreatorSurface;

#[component]
pub(super) fn StoryDesk(state: RwSignal<Option<AuthoringState>>) -> impl IntoView {
    use CreatorSurface::{Calendar, Cinematics, Dialogues, Encounters, Quests, SandboxedScripts};
    use DocumentKind::{Dialogue, Gameplay, Quest, Script};
    let documents = use_context::<DocumentNavigation>();
    let nav = GameplayNavigation::context();
    let tools = [
        (
            "Dialogues et choix",
            Dialogue,
            ".creator-dialogue-graph",
            Some(Dialogues),
        ),
        (
            "Variables",
            Gameplay,
            ".creator-narrative-variables",
            Some(Dialogues),
        ),
        (
            "Objectifs et solutions",
            Quest,
            ".creator-quest-flow",
            Some(Quests),
        ),
        (
            "Réglages et récompense",
            Quest,
            ".creator-quest-definition",
            Some(Quests),
        ),
        (
            "Créer une quête",
            Gameplay,
            "#story-create-quest",
            Some(Quests),
        ),
        (
            "Déclencheurs de rencontre",
            Gameplay,
            "#actor-encounters",
            Some(Encounters),
        ),
        (
            "Scripts",
            Script,
            ".creator-script-editor",
            Some(SandboxedScripts),
        ),
        ("Cinématiques", Gameplay, "#story-scenes", Some(Cinematics)),
        ("Voix et sons", Gameplay, ".creator-audio", None),
        ("Horaires", Gameplay, "#story-time", Some(Calendar)),
    ];
    let available = move |surface: Option<CreatorSurface>, selector: &str| {
        state.with(|current| {
            gameplay_source(current.as_ref()).is_some_and(|doc| {
                surface.map_or_else(
                    || !super::audio_controls::target_options(doc).is_empty(),
                    |s| doc.surface_visible(s),
                ) && (selector != ".creator-quest-definition"
                    || id(&nav.quest.get())
                        .ok()
                        .and_then(|q| doc.quest(q))
                        .is_some())
            })
        })
    };
    view! {
        <section class="story-desk" aria-label="Récit">
            <nav aria-label="Outils du récit">
                <strong>"Récit"</strong>
                {tools.into_iter().map(|(label, kind, selector, surface)|view!{
                    <button type="button" hidden=move || !available(surface,selector)
                        on:click=move |_| {
                            if let Some(docs)=documents && docs.active.get_untracked()!=kind {
                                docs.open(kind);
                            }
                            crate::authoring_controls::reveal_surface(selector);
                        }>{label}</button>
                }).collect_view()}
            </nav>
            <Show when=move || documents.is_some_and(|docs|docs.active.get()==Quest)>
                <QuestSources state=state/>
            </Show>
        </section>
    }
}

#[component]
fn QuestSources(state: RwSignal<Option<AuthoringState>>) -> impl IntoView {
    let nav = GameplayNavigation::context();
    let links = move || {
        state.with(|current| {
        let doc = gameplay_source(current.as_ref())?;
        let quest = doc.quest(id(&nav.quest.get()).ok()?)?;
        if !doc.surface_visible(CreatorSurface::Dialogues) || !doc.surface_visible(CreatorSurface::Quests) {
            return None;
        }
        let mut replies = Vec::new();
        for dialogue in &doc.dialogues {
            for node in &dialogue.nodes {
                for choice in &node.choices {
                    if choice_quests(choice).contains(&quest.id) {
                        let target = DialogueReturnTarget::capture(doc,dialogue.id,node.id,Some(choice.id),Some(quest.giver));
                        let speaker = super::super::navigation::dialogue_name(doc,dialogue.id);
                        let text = format!("{speaker} · {}",choice.text);
                        replies.push(view!{
                            <li><button type="button" on:click=move |_|nav.open_linked_reply(target,state)>{text}</button></li>
                        });
                    }
                }
            }
        }
        let count = replies.len();
        Some(view!{
            <details>
                <summary>{format!("Répliques liées à « {} » ({count})",quest.name)}</summary>
                { (count==0).then(||view!{<p>"Aucun choix de dialogue ne mentionne cette quête. Vérifiez les conditions et les effets du choix concerné."</p>}) }
                <ul>{replies}</ul>
            </details>
        })
    })
    };
    view! { {links} }
}
