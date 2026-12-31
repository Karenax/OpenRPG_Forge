//! Navigation only. Reuse mounted documents, tool state and the map history.
use super::super::{
    authoring_assets::AssetBrowserSession,
    authoring_dock::PanelLayout,
    authoring_documents::{DocumentKind, DocumentNavigation},
};
use super::{AuthoringState, AuthoringTab};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Entry {
    label: &'static str,
    terms: &'static str,
    path: &'static str,
    target: &'static str,
}

/// Shared by the project search and the existing interface layout board.
#[derive(Clone, Copy)]
pub(crate) struct InterfaceScreen(pub(crate) RwSignal<u8>);

pub(crate) const SCREENS: [&str; 34] = [
    "Exploration",
    "Inventaire et équipement",
    "Personnage",
    "Techniques",
    "Grimoire",
    "Journal",
    "Carte locale",
    "Dialogue",
    "Commerce",
    "Artisanat",
    "Alchimie",
    "Pause",
    "Sauvegardes",
    "Préférences",
    "Menu principal",
    "Identité et caractéristiques",
    "Compétences initiales",
    "Catalogue des compétences",
    "Talent initial",
    "Apparence",
    "Finalisation",
    "Catalogue des talents",
    "Progression",
    "Groupe",
    "Ordres",
    "Relations",
    "Combat",
    "Fouille",
    "Coffre",
    "Proposer un échange",
    "Recevoir une offre",
    "Campement",
    "Secours",
    "Factions",
];

fn screen_number(entry: Entry) -> Option<u8> {
    (entry.target == "#forge-interface-screen")
        .then(|| SCREENS.iter().position(|name| *name == entry.label))
        .flatten()
        .and_then(|index| u8::try_from(index + 1).ok())
}

const TOOLS: [Entry; 7] = [
    Entry {
        label: "Personnages",
        terms: "pnj objets rpg jeu acteurs règles capacités apparence groupe combat faction progression rencontre patrouille modèles partagés",
        path: "M15 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM3 21v-2a7 5 0 0 1 14 0v2m1-12 3 3-3 3",
        target: ".authoring-gameplay-editor",
    },
    Entry {
        label: "Économie",
        terms: "inventaire équipement butin dépouilles coffre conteneur sac prix marchand commerce artisanat alchimie recette échange stock monnaie achat vente",
        path: "M4 8h16l1 13H3L4 8Zm4 1V6a4 4 0 0 1 8 0v3M9 14h6",
        target: "#economy-heading",
    },
    Entry {
        label: "Interfaces",
        terms: "écrans menu hud sac interface en jeu portrait",
        path: "M3 4h18v16H3zM3 9h18M10 9v11",
        target: ".game-interface-editor",
    },
    Entry {
        label: "Dialogues",
        terms: "récit répliques choix voix variables embranchements cinématiques sons",
        path: "M3 4h14v11H9l-5 4v-4H3zM8 9h4m9-1v12l-4-2h-4",
        target: ".creator-dialogue-graph",
    },
    Entry {
        label: "Quêtes",
        terms: "quête journal objectifs solutions récompense",
        path: "M5 21V3m0 1c6-4 9 4 15 0v10c-6 4-9-4-15 0",
        target: ".creator-quest-flow",
    },
    Entry {
        label: "Scripts",
        terms: "événements conditions actions déclencheurs horaires",
        path: "m8 6-6 6 6 6m8-12 6 6-6 6m-3-15-2 18",
        target: ".creator-script-editor",
    },
    Entry {
        label: "Assistant IA",
        terms: "ia mcp génération",
        path: "m12 4 2.5 6L21 13l-6.5 2.5L12 22l-2.5-6.5L3 13l6.5-3ZM4 2v5M1.5 4.5h5",
        target: ".assistant-controls",
    },
];

// Every shortcut goes to the existing owner of the command. Navigation
// never submits a proposal, switches the current map or closes a draft.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Destination {
    Project,
    Map,
    History,
    Assistant,
    Gameplay,
}
#[derive(Clone, Copy)]
struct ProjectAction {
    label: &'static str,
    words: &'static str,
    selector: &'static str,
    destination: Destination,
}
impl ProjectAction {
    const fn new(
        label: &'static str,
        words: &'static str,
        selector: &'static str,
        destination: Destination,
    ) -> Self {
        Self {
            label,
            words,
            selector,
            destination,
        }
    }
    fn enabled(self, open: bool) -> bool {
        open || self.destination == Destination::Project
    }
}
const PROJECT_ACTIONS: &[ProjectAction] = &[
    ProjectAction::new(
        "Cartes indépendantes",
        "adoption rattacher sauvegarde récupérer zone historique",
        ".workspace-independent",
        Destination::Project,
    ),
    ProjectAction::new(
        "Créer un projet ou une carte",
        "nouveau module initialiser",
        ".workspace-new",
        Destination::Project,
    ),
    ProjectAction::new(
        "Ouvrir une carte",
        "choisir module carte",
        "select[aria-label=Module]",
        Destination::Project,
    ),
    ProjectAction::new(
        "Projets récents",
        "retrouver déplacer rattacher dossier associer démarrage",
        ".workspace-recent",
        Destination::Project,
    ),
    ProjectAction::new(
        "Importer un module",
        "orpmod ressources import",
        ".workspace-import",
        Destination::Project,
    ),
    ProjectAction::new(
        "Configurer le jeu",
        "projet identité ressources présentation",
        ".workspace-game",
        Destination::Project,
    ),
    ProjectAction::new(
        "Passages entre cartes",
        "liens portes arrivée",
        ".workspace-passages",
        Destination::Project,
    ),
    ProjectAction::new(
        "Historique du projet",
        "annuler rétablir espace de travail",
        ".workspace-history",
        Destination::Project,
    ),
    ProjectAction::new(
        "Récupérer une sauvegarde",
        "interrompue version conflit restauration",
        ".workspace-recovery",
        Destination::Project,
    ),
    ProjectAction::new(
        "Capacités du module",
        "surfaces historique annuler rétablir module",
        ".creator-configuration",
        Destination::Gameplay,
    ),
    ProjectAction::new(
        "Profil de règles",
        "aide règles jeu",
        ".creator-rules",
        Destination::Gameplay,
    ),
    ProjectAction::new(
        "Fournisseur et profils IA",
        "assistant connexion serveur modèle paramètres",
        ".assistant-setup",
        Destination::Assistant,
    ),
    ProjectAction::new(
        "Recherche pour l’assistant",
        "ia références bibliothèque ressources substitution",
        ".assistant-asset-references",
        Destination::Assistant,
    ),
    ProjectAction::new(
        "Permissions MCP",
        "assistant client périmètre propositions refus autorisations",
        ".assistant-mcp-controls",
        Destination::Assistant,
    ),
    ProjectAction::new(
        "Départ et essai",
        "jeu position point carte cap zone choisir lancement",
        ".authoring-playtest-settings details",
        Destination::History,
    ),
    ProjectAction::new(
        "Exporter le module",
        "orpmod lancement paquet livraison",
        "[data-authoring-tab=follow-up] .gameplay-module-export",
        Destination::History,
    ),
    ProjectAction::new(
        "Exporter le jeu",
        "lanceur launcher livraison publication privée",
        ".workspace-game-export",
        Destination::Project,
    ),
    ProjectAction::new(
        "Migrer la carte",
        "migration source retouches zone",
        ".zone-migration",
        Destination::Map,
    ),
    ProjectAction::new(
        "Historique des retouches",
        "journal carte commandes",
        ".zone-history",
        Destination::History,
    ),
    ProjectAction::new(
        "Réduire le journal",
        "compacter compactage archive",
        ".zone-compaction",
        Destination::History,
    ),
];

fn fold(text: &str) -> String {
    text.to_lowercase()
        .replace(['é', 'è', 'ê', 'ë'], "e")
        .replace(['à', 'â'], "a")
        .replace(['ô', 'ö'], "o")
        .replace(['î', 'ï'], "i")
        .replace('ç', "c")
}

#[component]
pub(super) fn Compass(
    state: RwSignal<Option<AuthoringState>>,
    active: RwSignal<AuthoringTab>,
    layout: PanelLayout,
    documents: DocumentNavigation,
    positions: StoredValue<[i32; 8]>,
    assets: AssetBrowserSession,
) -> impl IntoView {
    let screen = expect_context::<InterfaceScreen>().0;
    let drafts = expect_context::<super::DraftRegistry>();
    let classic = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let ready = move || state.with(|s| s.as_ref().is_some_and(|s| s.document.is_some()));
    let terms = [
        "projets cartes récents import",
        "relief peindre brosse matière sculpter",
        "végétation arbres plantes forêt",
        "route tracé",
        "rivière lac",
        "modèles catalogue assets placer",
        "bâtiments maison porte",
        "suivi historique export départ",
    ];
    let results = Memo::new(move |_| {
        let text = fold(&query.get());
        let search = text.trim();
        let mut entries = TOOLS.to_vec();
        if !search.is_empty() {
            entries.extend(SCREENS.into_iter().map(|name| Entry {
                label: name,
                terms: "interface écran hud",
                path: "M3 4h18v16H3zM3 9h18M10 9v11",
                target: "#forge-interface-screen",
            }));
            entries.extend(PROJECT_ACTIONS.iter().map(|action| Entry {
                label: action.label,
                terms: action.words,
                path: AuthoringTab::Project.icon(),
                target: action.selector,
            }));
            entries.extend(
                AuthoringTab::ALL
                    .into_iter()
                    .zip(terms)
                    .map(|(tab, terms)| Entry {
                        label: tab.label(),
                        terms,
                        path: tab.icon(),
                        target: tab.key(),
                    }),
            );
            entries.retain(|entry| {
                let mut words = fold(&format!("{} {}", entry.label, entry.terms));
                if let Some(number) = screen_number(*entry) {
                    words.push_str(&format!(" {number:02}"));
                }
                search.split_whitespace().all(|word| words.contains(word))
            });
            entries.sort_by_key(|entry| !fold(entry.label).starts_with(search));
        }
        entries
    });
    let action_for = |target: &str| {
        PROJECT_ACTIONS
            .iter()
            .copied()
            .find(|action| action.selector == target)
    };
    let allowed = move |entry: Entry| {
        if let Some(action) = action_for(entry.target) {
            return action.enabled(ready());
        }
        AuthoringTab::ALL
            .into_iter()
            .find(|t| t.key() == entry.target)
            .map_or_else(ready, |t| t.available(ready()))
    };
    let jump = move |entry: Entry| {
        if !allowed(entry) {
            return;
        }
        if let Some(number) = screen_number(entry) {
            query.set(String::new());
            documents.open(DocumentKind::Gameplay);
            screen.set(number);
            super::reveal_surface(entry.target);
            return;
        }
        if entry.target == "#economy-heading" {
            query.set(String::new());
            documents.open(DocumentKind::Gameplay);
            super::reveal_surface(entry.target);
            return;
        }
        if let Some(action) = action_for(entry.target) {
            query.set(String::new());
            documents.reveal_panels();
            let selector = action.selector;
            if action.destination == Destination::Gameplay {
                documents.open(DocumentKind::Gameplay);
            } else {
                let tab = match action.destination {
                    Destination::History => AuthoringTab::FollowUp,
                    Destination::Assistant => AuthoringTab::Objects,
                    _ => AuthoringTab::Project,
                };
                layout.reveal();
                super::navigate_tab(tab, active, positions, documents, assets);
            }
            // Let the existing tab restore its scroll position first.
            leptos::leptos_dom::helpers::request_animation_frame(move || {
                if action.destination == Destination::Project
                    && !matches!(selector, ".workspace-recovery" | ".workspace-game-export")
                    && web_sys::window()
                        .and_then(|w| w.document())
                        .and_then(|d| d.query_selector(selector).ok().flatten())
                        .is_none()
                {
                    super::reveal_surface(".workspace-create");
                } else {
                    super::reveal_surface(selector);
                }
            });
            return;
        }
        if let Some(tab) = AuthoringTab::ALL
            .into_iter()
            .find(|t| t.key() == entry.target)
        {
            if tab.available(ready()) {
                layout.reveal();
                documents.reveal_panels();
                super::navigate_tab(tab, active, positions, documents, assets);
            }
        } else if ready() {
            super::remember_panel_scroll(positions, active);
            super::open_task(active, layout, documents, entry.target);
        } else {
            return;
        }
        query.set(String::new());
    };
    view! {
        <button type="button" class="forge-switch-presentation"
            aria-pressed=move ||classic.get().to_string()
            on:click=move |_| {
                query.set(String::new());
                classic.update(|mode|*mode=!*mode);
            }>{move ||if classic.get(){"Revenir à l’atelier"}else{"Présentation classique"}}</button>
        <Show when=move ||classic.get()>
            <label class="authoring-task-picker">"Créer et raconter"
                <select aria-label="Accès direct aux outils RPG" on:change=move |event|{
                    let target=event_target_value(&event);
                    if let Some(entry)=TOOLS.into_iter().find(|e|e.target==target){
                        use wasm_bindgen::JsCast;
                        if let Some(select)=event.target().and_then(|t|t.dyn_into::<web_sys::HtmlSelectElement>().ok()){
                            select.set_value("");
                        }
                        jump(entry);
                    }
                }>
                    <option value="">"Choisir une tâche…"</option>
                    {TOOLS.into_iter().map(|entry|view!{<option value=entry.target disabled=move ||!ready()>{entry.label}</option>}).collect_view()}
                </select>
            </label>
        </Show>
        <nav class="forge-creation-tools" aria-label="Créer et raconter" hidden=move ||classic.get()>
            <label>
                <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="10" cy="10" r="6"/><path d="m15 15 6 6"/></svg>
                <input type="search" aria-label="Rechercher un outil" placeholder="Rechercher un outil" prop:value=move ||query.get()
                    on:input=move |e|query.set(event_target_value(&e))
                    on:keydown=move |e|{
                        if e.is_composing(){return;}
                        if e.key()=="Escape" && !query.get_untracked().is_empty(){
                            e.prevent_default(); e.stop_propagation(); query.set(String::new());
                        }else if e.key()=="Enter" && !query.get_untracked().trim().is_empty(){
                            e.prevent_default(); e.stop_propagation();
                            if let Some(first)=results.get_untracked().into_iter().find(|entry|allowed(*entry)){jump(first);}
                        }
                    }/>
            </label>
            <select aria-label="Actions du projet" on:change=move |e|{
                let selector=event_target_value(&e);
                if let Some(action)=action_for(&selector){
                    use wasm_bindgen::JsCast;
                    if let Some(select)=e.target().and_then(|t|t.dyn_into::<web_sys::HtmlSelectElement>().ok()){
                        select.set_value("");
                    }
                    jump(Entry{label:action.label,terms:action.words,path:AuthoringTab::Project.icon(),target:action.selector});
                }
            }>
                <option value="">"Actions du projet…"</option>
                {PROJECT_ACTIONS.iter().copied().map(|action|view!{
                    <option value=action.selector disabled=move || !action.enabled(ready())>{action.label}</option>
                }).collect_view()}
            </select>
            <details class="forge-delivery">
                <summary>"Essai et livraison"</summary>
                <p role="status">{move ||state.with(|current|{
                    let Some(session)=current.as_ref() else {return "Ouvrez une carte pour préparer un essai."};
                    if session.zone_head.is_none(){return "Choisissez une carte de module."}
                    if drafts.is_dirty(){return "Des brouillons restent à examiner. Le jeu utilise les valeurs appliquées."}
                    if session.dirty{return "Carte modifiée. Sauvegardez avant de préparer la livraison."}
                    "Carte sauvegardée"
                })}</p>
                <p>{move ||state.with(|current|current.as_ref()?.zone_head.as_ref()?.corrections.start.as_ref()
                    .map(|s|format!("Départ · {}",crate::authoring_start_label::describe(Some(s)))))
                    .unwrap_or_else(||"Départ du jeu par défaut".to_owned())}</p>
                <button type="button" disabled=move ||!ready() on:click=move |_|{
                    documents.back_to_map();
                    super::reveal_surface(".authoring-launch-game");
                }>"Aller à Lancer le jeu"</button>
                {PROJECT_ACTIONS.iter().copied().filter(|a|matches!(a.selector,
                    ".authoring-playtest-settings details" | ".workspace-game-export" | "[data-authoring-tab=follow-up] .gameplay-module-export"
                )).map(|action|view!{
                    <button type="button" disabled=move ||!ready() on:click=move |_|jump(Entry{
                        label:action.label,terms:action.words,path:AuthoringTab::FollowUp.icon(),target:action.selector,
                    })>{action.label}</button>
                }).collect_view()}
            </details>
            <div class="forge-destinations">
                {move ||results.get().into_iter().map(|entry|{
                    view!{<button type="button" disabled=move || !allowed(entry)
                        title=move || if !allowed(entry) {"Ouvrez une carte pour utiliser cet outil"}else{entry.label}
                        on:click=move |_|jump(entry)>
                        <svg viewBox="0 0 24 24" aria-hidden="true"><path d=entry.path/></svg>
                        {screen_number(entry).map_or_else(||entry.label.to_owned(),|n|format!("Écran {n:02} · {}",entry.label))}
                    </button>}
                }).collect_view()}
            </div>
            <span role="status">{move ||if results.get().is_empty(){"Aucun outil trouvé"}else{""}}</span>
        </nav>
    }
}

#[component]
pub(super) fn FocusMap(
    documents: DocumentNavigation,
    active: RwSignal<AuthoringTab>,
    state: RwSignal<Option<AuthoringState>>,
) -> impl IntoView {
    let focus = RwSignal::new(false);
    let loaded =
        Memo::new(move |_| state.with(|s| s.as_ref().is_some_and(|s| s.document.is_some())));
    Effect::new(move |_| {
        active.track();
        documents.active.track();
        loaded.track();
        focus.set(false);
    });
    view! {
        <button type="button" class="forge-focus-map" aria-pressed=move ||focus.get().to_string()
            hidden=move ||documents.active.get()!=DocumentKind::Map || !loaded.get()
            on:click=move |_|focus.update(|on|*on=!*on)>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6"/></svg>
            {move ||if focus.get(){"Afficher les outils"}else{"Pleine carte"}}
        </button>
    }
}
