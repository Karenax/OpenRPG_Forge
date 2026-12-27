//! Presentation-only links between the existing authored gameplay documents.
use crate::authoring_documents::{DocumentKind, DocumentNavigation};
use crate::authoring_gameplay_links::DialogueReturnTarget;
use crate::authoring_viewport::npc_markers::marker_id;
use forge_core::EntityId;
use forge_gameplay::{CreatorSurface, GameplayDocument};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
#[path = "../gameplay_instance_selection.rs"]
mod instance_selection;

#[derive(Clone, Copy)]
pub(crate) struct MapNpcNavigation {
    pub(crate) visible: RwSignal<bool>,
    pub(crate) open: Callback<String>,
    handler: StoredValue<Option<Callback<String>>>,
}

impl MapNpcNavigation {
    pub(crate) fn new() -> Self {
        let visible = RwSignal::new(true);
        let handler = StoredValue::new(None::<Callback<String>>);
        let open = Callback::new(move |id| {
            if visible.get_untracked()
                && let Some(handler) = handler.get_value()
            {
                handler.run(id);
            }
        });
        Self {
            visible,
            open,
            handler,
        }
    }

    pub(crate) fn bind(
        self,
        state: RwSignal<Option<AuthoringState>>,
        navigation: GameplayNavigation,
        status: RwSignal<String>,
    ) {
        self.handler
            .set_value(Some(Callback::new(move |key: String| {
                let actor = key.parse::<EntityId>().ok();
                let selected = state.with_untracked(|current| {
                    gameplay_source(current.as_ref()).and_then(|source| {
                        let actor = actor.filter(|id| {
                            *id != source.player
                                && source.surface_visible(CreatorSurface::Actors)
                                && source.actor(*id).is_some()
                        })?;
                        navigation.select_instance(source, actor).then_some(actor)
                    })
                });
                let Some(actor) = selected else {
                    status.set("Ce personnage n’est plus disponible sur la carte.".into());
                    return;
                };
                if let Some(documents) = navigation.documents {
                    documents.open_gameplay_from_map(marker_id(actor));
                }
                focus("gameplay-instance-selection");
            })));
    }
}

#[derive(Clone, Copy)]
pub(crate) struct GameplayNavigation {
    pub(crate) selected: RwSignal<String>,
    selected_area: RwSignal<Option<forge_core::AreaId>>,
    pub(super) character_model: RwSignal<String>,
    pub(crate) dialogue: RwSignal<String>,
    pub(crate) node: RwSignal<String>,
    pub(crate) choice: RwSignal<String>,
    pub(crate) quest: RwSignal<String>,
    pub(crate) script: RwSignal<String>,
    pub(crate) variable: RwSignal<String>,
    pub(super) message: RwSignal<String>,
    documents: Option<DocumentNavigation>,
    previous_nodes: RwSignal<Vec<(String, String)>>,
    return_reply: RwSignal<Option<DialogueReturnTarget>>,
    return_object: RwSignal<Option<EntityId>>,
    return_variable: RwSignal<Option<EntityId>>,
}

impl GameplayNavigation {
    pub(crate) fn actor_labels(source: &GameplayDocument) -> Vec<(EntityId, String)> {
        instance_selection::entries(source, instance_selection::InstanceKind::Actor)
    }

    pub(crate) fn new() -> Self {
        Self {
            selected: RwSignal::new(String::new()),
            selected_area: RwSignal::new(None),
            character_model: RwSignal::new(String::new()),
            dialogue: RwSignal::new(String::new()),
            node: RwSignal::new(String::new()),
            choice: RwSignal::new(String::new()),
            quest: RwSignal::new(String::new()),
            script: RwSignal::new(String::new()),
            variable: RwSignal::new(String::new()),
            message: RwSignal::new(String::new()),
            documents: use_context::<DocumentNavigation>(),
            previous_nodes: RwSignal::new(vec![]),
            return_reply: RwSignal::new(None),
            return_object: RwSignal::new(None),
            return_variable: RwSignal::new(None),
        }
    }

    pub(crate) fn context() -> Self {
        use_context::<Self>().unwrap_or_else(Self::new)
    }

    pub(crate) fn document_title(
        self,
        kind: DocumentKind,
        state: Option<&AuthoringState>,
    ) -> String {
        let Some(document) = state
            .and_then(|state| state.zone_head.as_ref())
            .and_then(|head| head.corrections.gameplay.as_ref())
        else {
            return kind.label().into();
        };
        let key = match kind {
            DocumentKind::Gameplay => self.selected.get(),
            DocumentKind::Dialogue => self.dialogue.get(),
            DocumentKind::Quest => self.quest.get(),
            DocumentKind::Script => self.script.get(),
            DocumentKind::Map => return kind.label().into(),
        };
        let Ok(id) = key.parse::<EntityId>() else {
            return kind.label().into();
        };
        match kind {
            DocumentKind::Gameplay => document
                .actor(id)
                .map(|actor| actor.name.clone())
                .or_else(|| document.object(id).map(|object| object.name.clone())),
            DocumentKind::Dialogue => document.dialogue(id).map(|_| dialogue_name(document, id)),
            DocumentKind::Quest => document.quest(id).map(|quest| quest.name.clone()),
            DocumentKind::Script => document
                .script_definition(id)
                .map(|script| script.name.clone()),
            DocumentKind::Map => None,
        }
        .unwrap_or_else(|| kind.label().into())
    }

    fn open(self, kind: DocumentKind, focus_id: &'static str) {
        if let Some(navigation) = self.documents {
            navigation.open(kind);
        }
        focus(focus_id);
    }

    pub(super) fn reset(self) {
        self.selected.set(String::new());
        self.selected_area.set(None);
        self.character_model.set(String::new());
        self.dialogue.set(String::new());
        self.node.set(String::new());
        self.choice.set(String::new());
        self.quest.set(String::new());
        self.script.set(String::new());
        self.variable.set(String::new());
        self.message.set(String::new());
        self.previous_nodes.set(vec![]);
        self.return_reply.set(None);
        self.return_object.set(None);
        self.return_variable.set(None);
    }

    pub(super) fn open_actor(self, source: &GameplayDocument, actor: EntityId) {
        if !source.surface_visible(CreatorSurface::Actors) {
            self.message
                .set("Les personnages sont masqués par le profil de ce module.".into());
            return;
        }
        if source.actor(actor).is_none() {
            self.message.set(
                "Ce personnage n’est plus dans la carte. Choisir un autre personnage dans Projet."
                    .into(),
            );
            return;
        }
        self.select_instance(source, actor);
        self.open(DocumentKind::Gameplay, "gameplay-instance-selection");
    }

    pub(super) fn select_instance(self, source: &GameplayDocument, id: EntityId) -> bool {
        let Some(target) = instance_selection::resolve(source, id) else {
            return false;
        };
        self.selected_area.set(Some(target.area));
        self.selected.set(id.to_string());
        self.message.set(String::new());
        let p = target.position;
        crate::authoring_camera::focus_object(bevy::prelude::Vec3::new(p.x, p.y, p.z), 6.0);
        true
    }

    pub(super) fn clear_instance(self) {
        self.selected.set(String::new());
        self.selected_area.set(None);
    }

    pub(super) fn open_character_models(self) {
        self.open(DocumentKind::Gameplay, "gameplay-character-models");
    }

    pub(super) fn open_actor_model(self, source: &GameplayDocument, actor: EntityId) {
        if !source.surface_visible(CreatorSurface::Blueprints) {
            return;
        }
        let binding = source.actor_blueprints().and_then(|library| {
            library
                .bindings
                .iter()
                .find(|binding| binding.actor == actor)
        });
        if let Some(binding) = binding {
            self.character_model.set(binding.blueprint.to_string());
            self.open_character_models();
        }
    }

    fn open_object(self, source: &GameplayDocument, id: EntityId) {
        if !source.surface_visible(CreatorSurface::Objects) || source.object(id).is_none() {
            self.message
                .set("Cet objet n’est plus disponible sur la carte.".into());
            return;
        }
        self.select_instance(source, id);
        self.open(DocumentKind::Gameplay, "gameplay-instance-selection");
    }

    fn open_place(self, source: &GameplayDocument, id: EntityId) {
        if !source.surface_visible(CreatorSurface::Places)
            || !source.places.iter().any(|place| place.id == id)
            || !self.select_instance(source, id)
        {
            self.message
                .set("Ce lieu n’est plus disponible sur la carte.".into());
            return;
        }
        self.open(DocumentKind::Gameplay, "gameplay-instance-selection");
    }

    pub(super) fn open_door_from_reply(self, source: &GameplayDocument, door: EntityId) {
        if !source.surface_visible(CreatorSurface::Objects)
            || !source.object(door).is_some_and(|object| {
                matches!(object.kind, forge_gameplay::ObjectKind::Door { .. })
            })
        {
            self.message
                .set("Cette porte n’est plus disponible sur la carte.".into());
            return;
        }
        let target = (|| {
            Some(DialogueReturnTarget::capture(
                source,
                self.dialogue.get_untracked().parse().ok()?,
                self.node.get_untracked().parse().ok()?,
                self.choice.get_untracked().parse().ok(),
                self.selected.get_untracked().parse().ok(),
            ))
        })();
        let Some(target) = target else {
            self.message
                .set("Choisir une réplique avant d’ouvrir la porte.".into());
            return;
        };
        self.return_reply.set(Some(target));
        self.return_object.set(Some(door));
        self.return_variable.set(None);
        self.open_object(source, door);
    }

    pub(super) fn open_variable_from_reply(self, source: &GameplayDocument, variable: EntityId) {
        if !source.surface_visible(CreatorSurface::Dialogues)
            || source
                .narrative
                .as_ref()
                .and_then(|n| n.variable(variable))
                .is_none()
        {
            self.message
                .set("Cette variable n’est plus disponible.".into());
            return;
        }
        let target = (|| {
            Some(DialogueReturnTarget::capture(
                source,
                self.dialogue.get_untracked().parse().ok()?,
                self.node.get_untracked().parse().ok()?,
                self.choice.get_untracked().parse().ok(),
                self.selected.get_untracked().parse().ok(),
            ))
        })();
        let Some(target) = target else {
            self.message
                .set("Choisir une réplique avant d’ouvrir la variable.".into());
            return;
        };
        self.return_reply.set(Some(target));
        self.return_object.set(None);
        self.return_variable.set(Some(variable));
        self.variable.set(variable.to_string());
        self.message.set(String::new());
        self.open(DocumentKind::Gameplay, "gameplay-variable-selection");
    }

    pub(super) fn can_return_variable_reply(self) -> bool {
        self.return_variable.get().is_some_and(|variable| {
            self.variable.get() == variable.to_string() && self.return_reply.get().is_some()
        })
    }

    pub(super) fn can_return_door_reply(self) -> bool {
        self.return_object.get().is_some_and(|door| {
            self.selected.get() == door.to_string() && self.return_reply.get().is_some()
        })
    }

    pub(super) fn open_linked_reply(
        self,
        target: DialogueReturnTarget,
        state: RwSignal<Option<AuthoringState>>,
    ) {
        self.return_reply.set(Some(target));
        self.return_object.set(None);
        self.return_variable.set(None);
        self.back_reply(state);
    }

    pub(crate) fn revalidate_instance(self, state: Option<&AuthoringState>) {
        let selected = self.selected.get_untracked();
        let Ok(id) = selected.parse::<EntityId>() else {
            return;
        };
        let valid = gameplay_source(state).is_some_and(|source| {
            self.selected_area.get_untracked() == Some(source.area_id)
                && instance_selection::resolve(source, id).is_some()
        });
        if !valid {
            self.selected.set(String::new());
            self.selected_area.set(None);
            self.message
                .set("L’élément sélectionné n’est plus disponible sur cette carte.".into());
        }
    }

    pub(super) fn open_actor_dialogue(self, source: &GameplayDocument, actor: EntityId) {
        let Some(actor) = source.actor(actor) else {
            self.message
                .set("Ce personnage n’est plus dans la carte.".into());
            return;
        };
        let Some(dialogue) = actor.dialogue else {
            self.message
                .set("Ce personnage n’a pas de conversation liée.".into());
            return;
        };
        self.select_instance(source, actor.id);
        self.open_dialogue(source, dialogue);
    }

    pub(super) fn open_dialogue(self, source: &GameplayDocument, dialogue: EntityId) {
        if !source.surface_visible(CreatorSurface::Dialogues) {
            self.message.set("Les dialogues sont masqués par le profil de ce module. Les activer dans les règles du module.".into());
            return;
        }
        let Some(graph) = source.dialogue(dialogue) else {
            self.message.set(
                "La conversation liée est absente. Choisir un dialogue existant dans Projet."
                    .into(),
            );
            return;
        };
        // Revisiting a document restores its selected reply and local draft.
        if self.dialogue.get_untracked() != dialogue.to_string() {
            self.dialogue.set(dialogue.to_string());
            self.node.set(graph.start.to_string());
            self.choice.set(String::new());
            self.previous_nodes.set(vec![]);
        }
        self.message
            .set(if graph.nodes.iter().any(|node| node.id == graph.start) {
                String::new()
            } else {
                "La réplique de début est absente. Choisir une réplique dans le plan.".into()
            });
        self.open(DocumentKind::Dialogue, "gameplay-dialogue-heading");
    }

    pub(super) fn follow_node(self, target: EntityId, source: &GameplayDocument) {
        let valid = self
            .dialogue
            .get_untracked()
            .parse()
            .ok()
            .and_then(|id| source.dialogue(id))
            .is_some_and(|dialogue| dialogue.nodes.iter().any(|node| node.id == target));
        if !valid {
            self.message.set(
                "La réplique de destination est absente. Corriger le choix dans ce dialogue."
                    .into(),
            );
            return;
        }
        self.previous_nodes
            .update(|nodes| nodes.push((self.node.get_untracked(), self.choice.get_untracked())));
        self.node.set(target.to_string());
        self.choice.set(String::new());
        self.message.set(String::new());
        focus("gameplay-dialogue-reply");
    }

    pub(super) fn can_back_node(self) -> bool {
        !self.previous_nodes.get().is_empty()
    }

    pub(super) fn back_node(self) {
        let mut previous = None;
        self.previous_nodes.update(|nodes| previous = nodes.pop());
        if let Some((node, choice)) = previous {
            self.node.set(node);
            self.choice.set(choice);
            focus("gameplay-dialogue-reply");
        }
    }

    pub(super) fn open_quest(self, source: &GameplayDocument, quest: EntityId, from_reply: bool) {
        if !source.surface_visible(CreatorSurface::Quests) {
            self.message.set("Les quêtes sont masquées par le profil de ce module. Les activer dans les règles du module.".into());
            return;
        }
        if source.quest(quest).is_none() {
            self.message.set(
                "La quête référencée est absente. Corriger la condition ou l’effet de ce choix."
                    .into(),
            );
            return;
        }
        let return_reply = from_reply
            .then(|| {
                Some(DialogueReturnTarget::capture(
                    source,
                    self.dialogue.get_untracked().parse().ok()?,
                    self.node.get_untracked().parse().ok()?,
                    self.choice.get_untracked().parse().ok(),
                    self.selected.get_untracked().parse().ok(),
                ))
            })
            .flatten();
        self.return_reply.set(return_reply);
        self.return_object.set(None);
        self.return_variable.set(None);
        self.quest.set(quest.to_string());
        self.message.set(String::new());
        self.open(DocumentKind::Quest, "gameplay-quest-heading");
    }

    pub(super) fn can_return_reply(self) -> bool {
        self.return_reply.get().is_some()
    }

    pub(super) fn clear_reply_return(self) {
        self.return_reply.set(None);
        self.return_object.set(None);
    }

    pub(super) fn open_script(self, source: &GameplayDocument, script: EntityId) {
        if !source.surface_visible(CreatorSurface::SandboxedScripts) {
            self.message
                .set("Les scripts sont masqués par le profil de ce module.".into());
            return;
        }
        if source.script_definition(script).is_none() {
            self.message.set(
                "Ce script n’est plus dans la carte. Choisir un autre script dans Projet.".into(),
            );
            return;
        }
        self.script.set(script.to_string());
        self.message.set(String::new());
        self.open(DocumentKind::Script, "gameplay-script-heading");
    }

    pub(super) fn back_reply(self, state: RwSignal<Option<AuthoringState>>) {
        let Some(target) = self.return_reply.get_untracked() else {
            return;
        };
        let resolved = state.with_untracked(|current| gameplay_source(current.as_ref())
            .ok_or_else(||"La carte d’origine n’est plus ouverte. Le brouillon est conservé dans cette session.".to_owned())
            .and_then(|source|target.resolve(source)));
        match resolved {
            Ok((target, notice)) => {
                self.selected_area.set(state.with_untracked(|current| {
                    gameplay_source(current.as_ref())
                        .and_then(|source| target.actor.map(|_| source.area_id))
                }));
                self.selected
                    .set(target.actor.map_or_else(String::new, |id| id.to_string()));
                self.dialogue.set(target.dialogue.to_string());
                self.node.set(target.node.to_string());
                self.choice
                    .set(target.choice.map_or_else(String::new, |id| id.to_string()));
                self.message.set(notice);
                self.open(DocumentKind::Dialogue, "gameplay-dialogue-reply");
            }
            Err(message) => self.message.set(message),
        }
    }
}

pub(super) fn instance_options(source: &GameplayDocument) -> Vec<(EntityId, String)> {
    [
        instance_selection::InstanceKind::Actor,
        instance_selection::InstanceKind::Object,
        instance_selection::InstanceKind::Place,
    ]
    .into_iter()
    .flat_map(|kind| instance_selection::entries(source, kind))
    .collect()
}

pub(super) fn focus(id: &'static str) {
    leptos::leptos_dom::helpers::request_animation_frame(move || {
        use wasm_bindgen::JsCast;
        if let Some(target) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(id))
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let mut parent = target.parent_element();
            while let Some(element) = parent {
                if element.tag_name() == "DETAILS" {
                    let _ = element.set_attribute("open", "");
                }
                parent = element.parent_element();
            }
            let _ = target.focus();
        }
    });
}

pub(super) use crate::authoring_gameplay_links::choice_quests;

pub(super) fn gameplay_source(state: Option<&AuthoringState>) -> Option<&GameplayDocument> {
    state?.zone_head.as_ref()?.corrections.gameplay.as_deref()
}

#[component]
pub(crate) fn CharacterModelsButton(
    state: RwSignal<Option<AuthoringState>>,
    on_open: Callback<()>,
) -> impl IntoView {
    let navigation = GameplayNavigation::context();
    view! {
        <Show when=move || state.with(|current| gameplay_source(current.as_ref())
            .is_some_and(|source| source.surface_visible(CreatorSurface::Blueprints)))>
            <button type="button" on:click=move |_| {
                if let Some(documents) = navigation.documents {
                    documents.open_gameplay_from_map("studio-model-palette-trigger".into());
                }
                focus("gameplay-character-models");
                on_open.run(());
            }>"Modèles de personnage"</button>
        </Show>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProjectCategory {
    Actors,
    Objects,
    Places,
    Dialogues,
    Quests,
    Scripts,
}

impl ProjectCategory {
    const ALL: [Self; 6] = [
        Self::Actors,
        Self::Objects,
        Self::Places,
        Self::Dialogues,
        Self::Quests,
        Self::Scripts,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Actors => "Personnages",
            Self::Objects => "Objets RPG",
            Self::Places => "Lieux",
            Self::Dialogues => "Dialogues",
            Self::Quests => "Quêtes",
            Self::Scripts => "Scripts",
        }
    }

    fn entries(self, source: &GameplayDocument) -> Vec<(EntityId, String)> {
        let surface = match self {
            Self::Actors => CreatorSurface::Actors,
            Self::Objects => CreatorSurface::Objects,
            Self::Places => CreatorSurface::Places,
            Self::Dialogues => CreatorSurface::Dialogues,
            Self::Quests => CreatorSurface::Quests,
            Self::Scripts => CreatorSurface::SandboxedScripts,
        };
        if !source.surface_visible(surface) {
            return Vec::new();
        }
        match self {
            Self::Actors => {
                instance_selection::entries(source, instance_selection::InstanceKind::Actor)
                    .into_iter()
                    .filter(|(id, _)| *id != source.player)
                    .collect()
            }
            Self::Objects => {
                instance_selection::entries(source, instance_selection::InstanceKind::Object)
            }
            Self::Places => {
                instance_selection::entries(source, instance_selection::InstanceKind::Place)
            }
            Self::Dialogues => source
                .dialogues
                .iter()
                .map(|dialogue| (dialogue.id, dialogue_name(source, dialogue.id)))
                .collect(),
            Self::Quests => source
                .quests
                .iter()
                .map(|quest| (quest.id, quest.name.clone()))
                .collect(),
            Self::Scripts => source
                .scripting
                .iter()
                .flat_map(|scripting| &scripting.scripts)
                .map(|script| (script.id, script.name.clone()))
                .collect(),
        }
    }

    fn selected(self, navigation: GameplayNavigation) -> RwSignal<String> {
        match self {
            Self::Actors | Self::Objects | Self::Places => navigation.selected,
            Self::Dialogues => navigation.dialogue,
            Self::Quests => navigation.quest,
            Self::Scripts => navigation.script,
        }
    }

    fn open(self, navigation: GameplayNavigation, source: &GameplayDocument, id: EntityId) {
        match self {
            Self::Actors => navigation.open_actor(source, id),
            Self::Objects => navigation.open_object(source, id),
            Self::Places => navigation.open_place(source, id),
            Self::Dialogues => navigation.open_dialogue(source, id),
            Self::Quests => navigation.open_quest(source, id, false),
            Self::Scripts => navigation.open_script(source, id),
        }
    }
}

#[component]
pub(crate) fn GameplayProjectDocuments(state: RwSignal<Option<AuthoringState>>) -> impl IntoView {
    let navigation = GameplayNavigation::context();
    let query = RwSignal::new(String::new());
    let filter = Memo::new(move |_| query.with(|query| query.trim().to_lowercase()));
    let searching = move || filter.with(|filter| !filter.is_empty());
    let scope = Memo::new(move |_| {
        state.with(|current| current.as_ref()?.document.as_ref().map(|area| area.area_id))
    });
    Effect::new(move |_| {
        scope.track();
        query.set(String::new());
    });
    let results = ProjectCategory::ALL.map(|category| {
        let entries = Memo::new(move |_| {
            state.with(|current| {
                gameplay_source(current.as_ref())
                    .map_or_else(Vec::new, |source| category.entries(source))
            })
        });
        Memo::new(move |_| {
            filter.with(|filter| {
                entries.with(|entries| {
                    entries
                        .iter()
                        .filter(|(_, name)| {
                            filter.is_empty() || name.to_lowercase().contains(filter)
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
            })
        })
    });
    let total = move || {
        results
            .iter()
            .map(|result| result.with(Vec::len))
            .sum::<usize>()
    };
    let clear = move || {
        query.set(String::new());
        focus("forge-project-search");
    };
    view! {
        <div class="gameplay-project-documents" on:keydown=move |event| {
            if event.key() == "Escape" && !event.is_composing()
                && query.with_untracked(|query| !query.is_empty()) {
                event.prevent_default();
                event.stop_propagation();
                clear();
            }
        }>
            <Show when=move || state.with(|state|gameplay_source(state.as_ref()).is_some())>
                <div class="forge-project-search" role="search" aria-label="Ressources de la carte">
                    <label for="forge-project-search">"Chercher dans cette carte"</label>
                    <input type="search" id="forge-project-search" placeholder="Nom"
                        aria-describedby="forge-project-search-scope"
                        prop:value=move || query.get()
                        on:input=move |event| query.set(event_target_value(&event))/>
                    <p id="forge-project-search-scope">"Personnages, objets RPG, lieux, dialogues, quêtes et scripts."</p>
                    <button class="forge-project-search-clear" type="button"
                        hidden=move || query.with(String::is_empty)
                        on:click=move |_| clear()>"Effacer la recherche"</button>
                </div>
                <p class="forge-project-search-status" role="status" hidden=move || !searching()>
                    {move || match total() {
                        0 => "Aucun résultat. Essayez un autre nom.".into(),
                        1 => "1 résultat".into(),
                        count => format!("{count} résultats"),
                    }}
                </p>
                {ProjectCategory::ALL.into_iter().zip(results).map(|(category, entries)| {
                    let selected = category.selected(navigation);
                    view! {
                        <details hidden=move || entries.with(Vec::is_empty)
                            prop:open=move || searching() || category != ProjectCategory::Scripts>
                            <summary>{category.label()}</summary>
                            <ul>
                                <For each=move || entries.get() key=|(id, name)| (*id, name.clone())
                                    children=move |(id, name)| view! {
                                        <li><button type="button" id=format!("forge-project-entry-{id}")
                                            aria-pressed=move || (selected.get() == id.to_string()).to_string()
                                            on:click=move |_| state.with_untracked(|current| {
                                                if let Some(source) = gameplay_source(current.as_ref()) {
                                                    category.open(navigation, source, id);
                                                }
                                            })>{name}</button></li>
                                    }/>
                            </ul>
                        </details>
                    }
                }).collect_view()}
            </Show>
            <p role="status" hidden=move ||navigation.message.get().is_empty()>{move ||navigation.message.get()}</p>
        </div>
    }
}

pub(super) fn dialogue_name(document: &GameplayDocument, id: EntityId) -> String {
    let speakers = document
        .actors
        .iter()
        .filter(|actor| actor.dialogue == Some(id))
        .map(|actor| actor.name.as_str())
        .collect::<Vec<_>>();
    if speakers.is_empty() {
        document
            .dialogue(id)
            .and_then(|dialogue| dialogue.nodes.iter().find(|node| node.id == dialogue.start))
            .map_or_else(
                || "Conversation sans personnage".into(),
                |node| node.text.chars().take(64).collect(),
            )
    } else {
        format!("Conversation de {}", speakers.join(", "))
    }
}
