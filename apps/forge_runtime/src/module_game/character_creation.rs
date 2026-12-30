//! Initial character draft for games that explicitly provide creation rules.
use std::fmt::Write as _;
type ProgressClicks<'w, 's> = Query<
    'w,
    's,
    (&'static Interaction, &'static ProgressButton),
    (Changed<Interaction>, With<Button>),
>;
type CreationAvatarQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut forge_engine::native_gameplay::AvatarPreview,
        &'static mut forge_engine::native_gameplay::AvatarStyle,
        &'static mut Visibility,
    ),
    (With<CreationAvatar>, Without<CreationPanel>),
>;
type CreationClicks<'w, 's> = Query<
    'w,
    's,
    (&'static Interaction, &'static CreationButton),
    (Changed<Interaction>, With<Button>),
>;
use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    prelude::*,
};
use forge_engine::{
    gameplay::GameplayRuntime,
    native_gameplay::nautical::{self, chrome::*},
};
use forge_gameplay::{CharacterCreationProfile, CharacterDraft, GameAction, GameRequest};

#[derive(Resource, Default)]
pub(super) struct Creation {
    profile: Option<CharacterCreationProfile>,
    draft: CharacterDraft,
    step: usize,
    cursor: usize,
    message: String,
    pending: bool,
    search: String,
    searching: bool,
    family: String,
}
#[derive(Resource)]
struct DraftStorage {
    root: std::path::PathBuf,
    revision: Option<forge_core::ContentHash>,
    functional_hash: Option<forge_core::ContentHash>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftEnvelope {
    version: u32,
    functional_hash: forge_core::ContentHash,
    draft: CharacterDraft,
    step: usize,
    complete: bool,
}

fn draft_directory(
    root: &std::path::Path,
    document: &forge_gameplay::GameplayDocument,
) -> std::path::PathBuf {
    root.join(document.module_id.to_string())
        .join(document.area_id.to_string())
        .join("character-draft")
}

fn open_draft(
    root: &std::path::Path,
    document: &forge_gameplay::GameplayDocument,
) -> Result<forge_core::document_store::DocumentStore, String> {
    let path = draft_directory(root, document);
    forge_delivery::manifest::safe_chain(root)?;
    forge_delivery::manifest::safe_chain(&path)?;
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    forge_delivery::manifest::safe_chain(&path)?;
    forge_core::document_store::DocumentStore::open(&path).map_err(|e| e.to_string())
}

fn save_draft(
    storage: &mut DraftStorage,
    document: &forge_gameplay::GameplayDocument,
    creation: &Creation,
    complete: bool,
) -> Result<(), String> {
    let hash = storage
        .functional_hash
        .ok_or("Profil de création indisponible.")?;
    let data = serde_json::to_vec(&DraftEnvelope {
        version: 1,
        functional_hash: hash,
        draft: creation.draft.clone(),
        step: creation.step,
        complete,
    })
    .map_err(|e| e.to_string())?;
    let store = open_draft(&storage.root, document)?;
    storage.revision = Some(
        store
            .save(storage.revision, &data)
            .map_err(|e| e.to_string())?,
    );
    Ok(())
}

#[derive(Component)]
struct CreationPanel;
#[derive(Component)]
struct CreationText;
#[derive(Component)]
struct CreationAvatar;
#[derive(Resource, Default)]
pub(super) struct ProgressPanelState {
    open: bool,
    cursor: usize,
    tab: u8,
    previous_focus: bool,
    pending: bool,
    message: String,
}
impl Creation {
    pub(super) fn is_open(&self) -> bool {
        self.profile.is_some()
    }
}
impl ProgressPanelState {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CharacterUiInput;
#[derive(Component)]
struct ProgressPanel;
#[derive(Component)]
struct ProgressText;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum ProgressButton {
    Skills,
    Talents,
    Attributes,
    Up,
    Down,
    Apply,
    Close,
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum CreationButton {
    Previous,
    Next,
    Up,
    Down,
    Left,
    Right,
    Primary,
    Secondary,
    Bonus,
    Remove,
    Confirm,
    Search,
    Filter,
    Save,
    Restart,
    ResetAppearance,
    TurnLeft,
    TurnRight,
}

pub(super) fn install(app: &mut App, root: &std::path::Path) {
    app.init_resource::<Creation>()
        .insert_resource(DraftStorage {
            root: root.to_path_buf(),
            revision: None,
            functional_hash: None,
        })
        .add_systems(PostUpdate, fit_avatar.before(bevy::ui::UiSystems::Layout))
        .add_systems(Update, spawn.before(own_overlay))
        .add_systems(Update, input.in_set(CharacterUiInput));
}

pub(super) fn install_progress(app: &mut App) {
    app.init_resource::<ProgressPanelState>()
        .add_systems(PostStartup, spawn_progress)
        .add_systems(Update, sync_folio_text.after(CharacterUiInput))
        .add_systems(PostUpdate, paint_folios)
        .add_systems(Update, own_overlay.before(CharacterUiInput))
        .configure_sets(
            Update,
            CharacterUiInput.before(forge_engine::native_gameplay::NativeGameplayUiSet::Input),
        )
        .add_systems(Update, progress.in_set(CharacterUiInput));
}

fn own_overlay(
    creation: Option<Res<Creation>>,
    progress: Res<ProgressPanelState>,
    mut overlay: Option<ResMut<forge_engine::native_gameplay::NativeOverlayFocus>>,
) {
    if let Some(overlay) = overlay.as_mut() {
        overlay.0 =
            creation.as_ref().is_some_and(|creation| creation.is_open()) || progress.is_open();
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "The nested folio layers are spawned in paint order"
)]
fn spawn_progress(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    commands
        .spawn((
            ProgressPanel,
            PartGroup(false),
            LayoutPart::new(0, "panel"),
            Visibility::Hidden,
            GlobalZIndex(29),
            Node {
                position_type: PositionType::Absolute,
                left: percent(20.0),
                top: percent(10.0),
                width: percent(60.0),
                max_height: percent(80.0),
                overflow: Overflow::scroll_y(),
                padding: UiRect::all(px(33.0)),
                border: UiRect::all(px(1.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8.0),
                ..default()
            },
            BackgroundColor(PETROLEUM_DEEP),
            BorderColor::all(BRASS),
        ))
        .with_children(|panel| {
            heading(panel, &font, false);
            panel.spawn((
                ProgressText,
                PartGroup(false),
                LayoutPart::new(0, "body"),
                FolioText {
                    font: font.clone(),
                    ..default()
                },
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            panel
                .spawn((
                    PartGroup(false),
                    LayoutPart::new(0, "folio-actions"),
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(5.0),
                        row_gap: px(5.0),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    for (n, (button, label)) in [
                        (ProgressButton::Skills, "Compétences"),
                        (ProgressButton::Talents, "Talents"),
                        (ProgressButton::Attributes, "Caractéristiques"),
                        (ProgressButton::Up, "Haut"),
                        (ProgressButton::Down, "Bas"),
                        (ProgressButton::Apply, "Valider"),
                        (ProgressButton::Close, "Fermer"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        row.spawn((
                            PartGroup(false),
                            LayoutPart::new(0, format!("option-{n}")),
                            Button,
                            button,
                            bevy::ui::prelude::AccessibleLabel::new(match label {
                                "+" => "Augmenter",
                                "-" => "Diminuer",
                                "Haut" => "Sélection précédente",
                                "Bas" => "Sélection suivante",
                                _ => label,
                            }),
                            Node {
                                padding: UiRect::axes(px(14.), px(7.)),
                                border_radius: BorderRadius::all(px(7.)),
                                border: UiRect::all(px(1.)),
                                ..default()
                            },
                            BackgroundColor(if n == 5 {
                                TURQUOISE_SELECT
                            } else {
                                PETROLEUM_ROW
                            }),
                            BorderColor::all(BRASS_DIM),
                        ))
                        .with_child((
                            PartGroup(false),
                            LayoutPart::new(0, format!("option-{n}-caption")),
                            Text::new(label),
                            TextFont {
                                font: font.clone(),
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(IVORY),
                        ));
                    }
                });
        });
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects independent system parameters"
)]
fn progress(
    keys: Res<ButtonInput<KeyCode>>,
    runtime: Option<ResMut<GameplayRuntime>>,
    creation: Option<Res<Creation>>,
    mut state: ResMut<ProgressPanelState>,
    mut focus: Option<ResMut<forge_engine::PlayerInputFocus>>,
    mut panels: Query<&mut Visibility, With<ProgressPanel>>,
    mut texts: Query<&mut FolioText, With<ProgressText>>,
    clicked: ProgressClicks,
) {
    let Some(mut runtime) = runtime else { return };
    if state.pending && !runtime.has_queued_actions() {
        state.pending = false;
        runtime.feedback().clone_into(&mut state.message);
    }
    let session = runtime.session();
    let Some(character) = session.state().characters.get(&session.document().player) else {
        return;
    };
    let Some(profile) = session
        .document()
        .creator
        .as_ref()
        .and_then(|c| c.character_creation.as_ref())
    else {
        return;
    };
    if creation.as_ref().is_some_and(|c| c.profile.is_some()) {
        return;
    }
    let clicked = |button| {
        clicked
            .iter()
            .any(|(interaction, item)| *interaction == Interaction::Pressed && *item == button)
    };
    if keys.just_pressed(KeyCode::F6)
        || (state.open && (keys.just_pressed(KeyCode::Escape) || clicked(ProgressButton::Close)))
    {
        state.open = !state.open;
        if let Some(focus) = focus.as_mut() {
            if state.open {
                state.previous_focus = focus.0;
                focus.0 = false;
            } else {
                focus.0 = state.previous_focus;
            }
        }
    }
    if let Ok(mut panel) = panels.single_mut() {
        *panel = if state.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if !state.open {
        return;
    }
    choose_tab(&mut state, &keys, &clicked);
    let progress = &character.progress;
    let mut body = progression_heading(profile, progress, &character.draft.name);
    let count = match state.tab {
        0 => profile.skills.len(),
        1 => profile.talents.len(),
        _ => profile.attributes.len(),
    };
    if count > 0 {
        if keys.just_pressed(KeyCode::ArrowDown) || clicked(ProgressButton::Down) {
            state.cursor = (state.cursor + 1) % count;
        }
        if keys.just_pressed(KeyCode::ArrowUp) || clicked(ProgressButton::Up) {
            state.cursor = (state.cursor + count - 1) % count;
        }
    }
    let selected = match state.tab {
        0 => progress_skills(&mut body, state.cursor, profile, progress),
        1 => progress_talents(&mut body, state.cursor, profile, progress, session),
        _ => progress_attributes(&mut body, state.cursor, profile, progress, session),
    };
    if let Ok(mut text) = texts.single_mut() {
        text.set(
            body,
            &state.message,
            "Tab : rubrique · Haut / Bas : parcourir · Entrée : valider · F6 ou Échap : fermer",
        );
    }
    if (keys.just_pressed(KeyCode::Enter) || clicked(ProgressButton::Apply))
        && !state.pending
        && let Some(action) = selected
    {
        let sequence = runtime.session().state().sequence;
        let actor = runtime.session().document().player;
        let request = GameRequest {
            command_id: forge_core::CommandId::deterministic(format!(
                "character/{actor}/{sequence}"
            )),
            expected_sequence: sequence,
            actor,
            action,
        };
        match runtime.queue(request) {
            Ok(()) => {
                state.pending = true;
                state.message = "Consolidation en cours…".into();
            }
            Err(error) => state.message = error,
        }
    }
}

fn append_filter(body: &mut String, creation: &Creation, instructions: &str) {
    let _ = write!(
        body,
        "{instructions}\nDomaine : {} (F pour changer)\nRecherche : {}{}",
        if creation.family.is_empty() {
            "Tous"
        } else {
            &creation.family
        },
        creation.search,
        if creation.searching {
            " (saisie active ; / pour terminer)"
        } else {
            " (/ pour saisir)"
        }
    );
}

fn navigate_draft(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
) -> bool {
    if (input.clicked)(CreationButton::Restart) {
        creation.draft = CharacterDraft::default();
        creation.draft.origin = profile.origins.iter().next().cloned().unwrap_or_default();
        creation.draft.silhouette = profile
            .appearances
            .keys()
            .next()
            .cloned()
            .unwrap_or_default();
        creation.draft.attributes = profile
            .attributes
            .iter()
            .map(|(id, rule)| (id.clone(), rule.minimum))
            .collect();
        creation.step = 0;
        creation.cursor = 0;
        creation.search.clear();
        creation.family.clear();
        creation.searching = false;
        creation.message =
            "Nouveau brouillon ; l’ancien reste enregistré jusqu’au prochain enregistrement."
                .into();
    }
    let previous_step = creation.step;
    if (input.keys.just_pressed(KeyCode::PageUp) || (input.clicked)(CreationButton::Previous))
        && creation.step > 0
    {
        creation.step -= 1;
        creation.cursor = 0;
        creation.search.clear();
        creation.family.clear();
        creation.searching = false;
    }
    if (input.keys.just_pressed(KeyCode::PageDown) || (input.clicked)(CreationButton::Next))
        && creation.step < 6
    {
        creation.step += 1;
        creation.cursor = 0;
        creation.search.clear();
        creation.family.clear();
        creation.searching = false;
    }
    previous_step != creation.step
}

fn filter_draft(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
    typed: &mut MessageReader<KeyboardInput>,
) {
    if matches!(creation.step, 2 | 3)
        && (input.keys.just_pressed(KeyCode::Slash) || (input.clicked)(CreationButton::Search))
    {
        creation.searching = !creation.searching;
    }
    if creation.searching {
        if input.keys.just_pressed(KeyCode::Backspace) {
            creation.search.pop();
            creation.cursor = 0;
        }
        for event in typed.read() {
            if event.state == ButtonState::Pressed
                && let Some(value) = event.text.as_deref()
            {
                for ch in value.chars().filter(|ch| !ch.is_control() && *ch != '/') {
                    if creation.search.len() < 100 {
                        creation.search.push(ch);
                        creation.cursor = 0;
                    }
                }
            }
        }
    }
    if matches!(creation.step, 2 | 3)
        && ((!creation.searching && input.keys.just_pressed(KeyCode::KeyF))
            || (input.clicked)(CreationButton::Filter))
    {
        let families: std::collections::BTreeSet<_> = if creation.step == 2 {
            profile
                .skills
                .values()
                .map(|item| item.family.clone())
                .filter(|v| !v.is_empty())
                .collect()
        } else {
            profile
                .talents
                .values()
                .map(|item| item.family.clone())
                .filter(|v| !v.is_empty())
                .collect()
        };
        let mut options = vec![String::new()];
        options.extend(families);
        let index = options
            .iter()
            .position(|v| v == &creation.family)
            .unwrap_or(0);
        creation
            .family
            .clone_from(&options[(index + 1) % options.len()]);
        creation.cursor = 0;
    }
}

fn progression_heading(
    profile: &CharacterCreationProfile,
    progress: &forge_gameplay::CharacterProgress,
    name: &str,
) -> String {
    let next = profile
        .level_rewards
        .range((
            std::ops::Bound::Excluded(progress.milestones),
            std::ops::Bound::Unbounded,
        ))
        .next()
        .map_or_else(|| "aucun".into(), |(threshold, _)| threshold.to_string());
    let level = 1 + profile
        .level_rewards
        .keys()
        .filter(|threshold| **threshold <= progress.milestones)
        .count();
    format!(
        "Progression · {}\nNiveau : {} · jalons : {} · prochain seuil : {}\nPoints de talent : {} · points d’attribut : {}\n\n",
        name, level, progress.milestones, next, progress.talent_points, progress.attribute_points
    )
}

fn choose_tab(
    state: &mut ProgressPanelState,
    keys: &ButtonInput<KeyCode>,
    clicked: &impl Fn(ProgressButton) -> bool,
) {
    if keys.just_pressed(KeyCode::Tab) {
        state.tab = (state.tab + 1) % 3;
        state.cursor = 0;
    }
    for (button, tab) in [
        (ProgressButton::Skills, 0),
        (ProgressButton::Talents, 1),
        (ProgressButton::Attributes, 2),
    ] {
        if clicked(button) {
            state.tab = tab;
            state.cursor = 0;
        }
    }
}

struct PageInput<'a> {
    keys: &'a ButtonInput<KeyCode>,
    clicked: &'a dyn Fn(CreationButton) -> bool,
}
impl PageInput<'_> {
    fn cycle(&self, cursor: &mut usize, count: usize) {
        if count == 0 {
            return;
        }
        if self.down() {
            *cursor = (*cursor + 1) % count;
        }
        if self.up() {
            *cursor = (*cursor + count - 1) % count;
        }
    }

    fn down(&self) -> bool {
        self.keys.just_pressed(KeyCode::ArrowDown) || (self.clicked)(CreationButton::Down)
    }
    fn up(&self) -> bool {
        self.keys.just_pressed(KeyCode::ArrowUp) || (self.clicked)(CreationButton::Up)
    }
    fn left(&self) -> bool {
        self.keys.just_pressed(KeyCode::ArrowLeft) || (self.clicked)(CreationButton::Left)
    }
    fn right(&self) -> bool {
        self.keys.just_pressed(KeyCode::ArrowRight) || (self.clicked)(CreationButton::Right)
    }
    fn confirm(&self) -> bool {
        self.keys.just_pressed(KeyCode::Enter) || (self.clicked)(CreationButton::Confirm)
    }
}

fn progress_skills(
    body: &mut String,
    cursor: usize,
    profile: &CharacterCreationProfile,
    progress: &forge_gameplay::CharacterProgress,
) -> Option<GameAction> {
    let skills: Vec<_> = profile.skills.iter().collect();
    body.push_str("Compétences\n");
    for (i, (id, skill)) in skills
        .iter()
        .enumerate()
        .skip(cursor.saturating_sub(5))
        .take(11)
    {
        let score = progress.skills.get(*id).copied().unwrap_or(0);
        let traces = progress.traces.get(*id).copied().unwrap_or(0);
        let _ = writeln!(
            body,
            "{} {} : {} · {} traces",
            if i == cursor { "›" } else { " " },
            skill.name,
            score,
            traces
        );
    }
    if let Some((id, skill)) = skills.get(cursor) {
        let score = progress.skills.get(*id).copied().unwrap_or(0);
        if let Some(step) = score
            .checked_add(1)
            .and_then(|next| profile.practice.get(&next))
        {
            let _ = write!(body, "\nProchain point : {} traces", step.traces);
            if let Some(difficulty) = step.minimum_difficulty {
                let _ = write!(body, " · épreuve de difficulté {difficulty}");
            }
        } else {
            body.push_str("\nAucun point suivant défini.");
        }
        if let Some((threshold, acquisition)) = skill
            .acquisitions
            .range((std::ops::Bound::Excluded(score), std::ops::Bound::Unbounded))
            .next()
        {
            let _ = write!(
                body,
                "\nProchain acquis : {acquisition} au score {threshold}"
            );
        }
    }
    skills
        .get(cursor)
        .map(|(id, _)| GameAction::ConsolidatePractice {
            skill: (*id).to_owned(),
        })
}

fn progress_talents(
    body: &mut String,
    cursor: usize,
    profile: &CharacterCreationProfile,
    progress: &forge_gameplay::CharacterProgress,
    session: &forge_gameplay::GameSession,
) -> Option<GameAction> {
    let talents: Vec<_> = profile.talents.iter().collect();
    body.push_str("Talents\n");
    for (i, (id, talent)) in talents
        .iter()
        .enumerate()
        .skip(cursor.saturating_sub(5))
        .take(11)
    {
        let rank = progress.talents.get(*id).copied().unwrap_or(0);
        let _ = writeln!(
            body,
            "{} {} · rang {}",
            if i == cursor { "›" } else { " " },
            talent.name,
            rank
        );
    }
    if let Some((id, talent)) = talents.get(cursor) {
        let rank = progress.talents.get(*id).copied().unwrap_or(0) as usize;
        if let Some(rule) = talent.ranks.get(rank) {
            let _ = write!(
                body,
                "\nCoût : {} · {}\n{}",
                rule.cost,
                rule.description,
                rule.unresolved_requirements.join(", ")
            );
        }
        if let Err(reason) = progress.talent_eligibility(
            profile,
            id,
            session.long_rest_window(session.document().player),
        ) {
            let _ = write!(body, "\n{reason}");
        }
        if talent.ranks.iter().any(|rank| {
            matches!(
                &rank.effect,
                Some(forge_gameplay::TalentEffect::MovementAccuracy { .. })
            )
        }) {
            body.push_str(
                "\nPénalité de précision configurée (calcul, trajectoire non raccordée) :",
            );
            for (label, movement) in [
                ("Marche", forge_gameplay::AimMovement::Walking),
                ("Latéral", forge_gameplay::AimMovement::Lateral),
                ("Sprint", forge_gameplay::AimMovement::Sprint),
            ] {
                if let Some(result) = progress.aim_movement_penalty(profile, movement) {
                    let _ = write!(
                        body,
                        "\n{} : {}.{:02} % → {}.{:02} % (réduction {} %)",
                        label,
                        result.base / 100,
                        result.base % 100,
                        result.final_penalty / 100,
                        result.final_penalty % 100,
                        result.reduction_percent
                    );
                }
            }
        }
    }
    talents
        .get(cursor)
        .map(|(id, _)| GameAction::BuyCharacterTalent {
            talent: (*id).to_owned(),
        })
}

fn progress_attributes(
    body: &mut String,
    cursor: usize,
    profile: &CharacterCreationProfile,
    progress: &forge_gameplay::CharacterProgress,
    session: &forge_gameplay::GameSession,
) -> Option<GameAction> {
    let attributes: Vec<_> = profile.attributes.keys().collect();
    body.push_str("Caractéristiques\n");
    for (i, id) in attributes.iter().enumerate() {
        let _ = writeln!(
            body,
            "{} {} : {}",
            if i == cursor { "›" } else { " " },
            id,
            progress.attributes.get(*id).copied().unwrap_or(0)
        );
    }
    if !session.long_rest_window(session.document().player) {
        body.push_str("\nLe choix est réservé à un repos long terminé.");
    }
    attributes
        .get(cursor)
        .map(|id| GameAction::RaiseCharacterAttribute {
            attribute: (*id).clone(),
        })
}

fn creation_identity(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    typed: &mut MessageReader<KeyboardInput>,
    input: &PageInput,
) -> String {
    if input.keys.just_pressed(KeyCode::Backspace) {
        creation.draft.name.pop();
    }
    for event in typed.read() {
        if event.state == ButtonState::Pressed
            && let Some(value) = event.text.as_deref()
        {
            for ch in value.chars().filter(|ch| !ch.is_control()) {
                if creation.draft.name.chars().count() < 80 {
                    creation.draft.name.push(ch);
                }
            }
        }
    }
    let origins: Vec<_> = profile.origins.iter().collect();
    if !origins.is_empty() && (input.left() || input.right()) {
        let i = origins
            .iter()
            .position(|id| **id == creation.draft.origin)
            .unwrap_or(0);
        let i = if input.right() {
            (i + 1) % origins.len()
        } else {
            (i + origins.len() - 1) % origins.len()
        };
        creation.draft.origin.clone_from(origins[i]);
    }
    format!(
        "Identité\nNom : {}\nOrigine : {}\nSaisissez votre nom ; changez l’origine avec les flèches.",
        creation.draft.name, creation.draft.origin
    )
}

fn creation_attributes(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
) -> String {
    let mut body = String::new();
    let attrs: Vec<_> = profile.attributes.iter().collect();
    if !attrs.is_empty() {
        input.cycle(&mut creation.cursor, attrs.len());
        let (id, rule) = attrs[creation.cursor.min(attrs.len() - 1)];
        let value = creation
            .draft
            .attributes
            .entry(id.clone())
            .or_insert(rule.minimum);
        if input.left() && *value > rule.minimum {
            *value -= 1;
        }
        if input.right() && *value < rule.maximum {
            *value += 1;
        }
    }
    let _ = writeln!(
        body,
        "Caractéristiques · budget {}",
        profile.attribute_budget
    );
    for (i, (id, _)) in attrs.iter().enumerate() {
        let _ = writeln!(
            body,
            "{} {} : {}",
            if i == creation.cursor { "›" } else { " " },
            id,
            creation.draft.attributes.get(*id).copied().unwrap_or(0)
        );
    }
    body.push_str("Flèches haut/bas : choisir · gauche/droite : modifier");
    body
}

fn apply_skill_choice(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
    id: &str,
) {
    let result = if (!creation.searching && input.keys.just_pressed(KeyCode::KeyP))
        || (input.clicked)(CreationButton::Primary)
    {
        Some(creation.draft.select_skill(profile, id, true))
    } else if (!creation.searching && input.keys.just_pressed(KeyCode::KeyS))
        || (input.clicked)(CreationButton::Secondary)
    {
        Some(creation.draft.select_skill(profile, id, false))
    } else if (!creation.searching && input.keys.just_pressed(KeyCode::KeyB))
        || (input.clicked)(CreationButton::Bonus)
    {
        Some(creation.draft.set_bonus(id))
    } else {
        if (!creation.searching && input.keys.just_pressed(KeyCode::Delete))
            || (input.clicked)(CreationButton::Remove)
        {
            creation.draft.remove_skill(id);
        }
        None
    };
    if let Some(result) = result {
        creation.message = result.err().map(|e| e.to_string()).unwrap_or_default();
    }
}

fn creation_skills(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
) -> String {
    let mut body = String::new();
    let skills = profile.find_skills(
        &creation.search,
        (!creation.family.is_empty()).then_some(creation.family.as_str()),
    );
    if !skills.is_empty() {
        input.cycle(&mut creation.cursor, skills.len());
        let id = skills[creation.cursor.min(skills.len() - 1)].0;
        apply_skill_choice(creation, profile, input, id);
    }
    let _ = writeln!(
        body,
        "Compétences · principales {}/{} · secondaires {}/{}",
        creation.draft.primary.len(),
        profile.primary_count,
        creation.draft.secondary.len(),
        profile.secondary_count
    );
    for (i, (id, skill)) in skills
        .iter()
        .enumerate()
        .skip(creation.cursor.saturating_sub(5))
        .take(11)
    {
        let _ = writeln!(
            body,
            "{} {} [{}{}{}]",
            if i == creation.cursor { "›" } else { " " },
            skill.name,
            if creation.draft.primary.contains(*id) {
                "P"
            } else {
                ""
            },
            if creation.draft.secondary.contains(*id) {
                "S"
            } else {
                ""
            },
            if creation.draft.bonus.as_deref() == Some(*id) {
                " +"
            } else {
                ""
            }
        );
    }
    if let Some((id, skill)) = skills.get(creation.cursor) {
        let score = creation
            .draft
            .skill_values(profile)
            .get(*id)
            .copied()
            .unwrap_or(0);
        let gained: Vec<_> = skill
            .acquisitions
            .range(..=score)
            .map(|(_, name)| name.as_str())
            .collect();
        let _ = write!(
            body,
            "\nScore : {} · attributs : {} · acquis : {}\n",
            score,
            skill
                .attributes
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            gained.join(", ")
        );
    }
    append_filter(
        &mut body,
        creation,
        "P principale · S secondaire · B bonus · Suppr retirer",
    );
    body
}

fn creation_talents(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
) -> String {
    let mut body = String::new();
    let talents = profile.find_talents(
        &creation.search,
        (!creation.family.is_empty()).then_some(creation.family.as_str()),
    );
    if !talents.is_empty() {
        input.cycle(&mut creation.cursor, talents.len());
        if input.confirm() && !creation.searching {
            creation.draft.talent =
                Some(talents[creation.cursor.min(talents.len() - 1)].0.to_owned());
        }
    }
    if ((!creation.searching && input.keys.just_pressed(KeyCode::Delete))
        || (input.clicked)(CreationButton::Remove))
        && profile.allow_deferred_talent
    {
        creation.draft.talent = None;
    }
    body.push_str("Talent initial\n");
    for (i, (id, talent)) in talents
        .iter()
        .enumerate()
        .skip(creation.cursor.saturating_sub(5))
        .take(11)
    {
        let eligible = forge_gameplay::CharacterProgress::from_draft(&creation.draft, profile)
            .talent_eligibility(profile, id, true)
            .is_ok();
        let _ = writeln!(
            body,
            "{} {}{}{}",
            if i == creation.cursor { "›" } else { " " },
            talent.name,
            if eligible {
                ""
            } else {
                " · prérequis manquants"
            },
            if creation.draft.talent.as_deref() == Some(*id) {
                " · choisi"
            } else {
                ""
            }
        );
    }
    if let Some((_, talent)) = talents.get(creation.cursor) {
        let values = forge_gameplay::CharacterProgress::from_draft(&creation.draft, profile);
        for (index, rank) in talent.ranks.iter().enumerate() {
            let skills = rank
                .skills
                .iter()
                .map(|(id, required)| {
                    format!(
                        "{} {}/{}",
                        id,
                        values.skills.get(id).copied().unwrap_or(0),
                        required
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let attributes = rank
                .attributes
                .iter()
                .map(|(id, required)| {
                    format!(
                        "{} {}/{}",
                        id,
                        values.attributes.get(id).copied().unwrap_or(0),
                        required
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let _ = write!(
                body,
                "\nRang {} · coût {} · compétences {} · attributs {}\n{}\n{}\n",
                index + 1,
                rank.cost,
                skills,
                attributes,
                rank.description,
                rank.unresolved_requirements.join(", ")
            );
        }
    }
    append_filter(
        &mut body,
        creation,
        "Entrée : choisir · Suppr : choisir plus tard si autorisé",
    );
    body
}

fn creation_appearance(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    input: &PageInput,
) -> String {
    if (input.clicked)(CreationButton::ResetAppearance) {
        creation.draft.appearance.clear();
        creation.draft.silhouette = profile
            .appearances
            .keys()
            .next()
            .cloned()
            .unwrap_or_default();
        creation.message = "Apparence réinitialisée ; les autres choix sont conservés.".into();
    }
    let silhouettes: Vec<_> = profile.appearances.keys().collect();
    if !silhouettes.is_empty() && (input.left() || input.right()) {
        let i = silhouettes
            .iter()
            .position(|id| **id == creation.draft.silhouette)
            .unwrap_or(0);
        let i = if input.right() {
            (i + 1) % silhouettes.len()
        } else {
            (i + silhouettes.len() - 1) % silhouettes.len()
        };
        creation.draft.silhouette.clone_from(silhouettes[i]);
    }
    let variants: Vec<_> = profile
        .appearances
        .get(&creation.draft.silhouette)
        .into_iter()
        .flatten()
        .collect();
    if !variants.is_empty() {
        input.cycle(&mut creation.cursor, variants.len());
        creation.cursor = creation.cursor.min(variants.len() - 1);
        if input.confirm() {
            let selected = variants[creation.cursor].clone();
            creation
                .draft
                .appearance
                .insert("variante".into(), selected);
        }
    }
    format!(
        "Apparence\nSilhouette : {}\nVariante : {}\n{}\nQ / E : tourner l’aperçu. Les variantes incompatibles sont signalées à la finalisation.",
        creation.draft.silhouette,
        creation
            .draft
            .appearance
            .get("variante")
            .map_or("aucune", String::as_str),
        variants.get(creation.cursor).map_or("", |v| v.as_str())
    )
}

fn update_avatar(avatar: &mut CreationAvatarQuery, creation: &Creation, input: &PageInput) {
    if let Ok((mut preview, mut style, mut visibility)) = avatar.single_mut() {
        *visibility = Visibility::Visible;
        if style.0 != creation.draft.silhouette {
            style.0.clone_from(&creation.draft.silhouette);
        }
        let variant = creation.draft.appearance.get("variante").cloned();
        if style.1 != variant {
            style.1 = variant;
        }
        if creation.step == 4 {
            if input.keys.just_pressed(KeyCode::KeyQ) || (input.clicked)(CreationButton::TurnLeft) {
                preview.0 -= 0.25;
            }
            if input.keys.just_pressed(KeyCode::KeyE) || (input.clicked)(CreationButton::TurnRight)
            {
                preview.0 += 0.25;
            }
        }
    }
}

fn creation_summary(
    creation: &mut Creation,
    profile: &CharacterCreationProfile,
    runtime: &mut GameplayRuntime,
    input: &PageInput,
) -> String {
    let player = runtime.session().document().player;

    let body = format!(
        "Récapitulatif\n{} · {}\n{} caractéristiques · {} compétences principales · {} secondaires\nTalent : {}\nSilhouette : {}\nEntrée : commencer l’aventure",
        creation.draft.name,
        creation.draft.origin,
        creation.draft.attributes.len(),
        creation.draft.primary.len(),
        creation.draft.secondary.len(),
        creation
            .draft
            .talent
            .as_deref()
            .unwrap_or("à choisir plus tard"),
        creation.draft.silhouette
    );
    if input.confirm() {
        if let Err(error) = creation.draft.validate(profile) {
            creation.message = error.to_string();
        } else {
            let sequence = runtime.session().state().sequence;
            let request = GameRequest {
                command_id: forge_core::CommandId::deterministic(format!(
                    "creation/{player}/{sequence}"
                )),
                expected_sequence: sequence,
                actor: player,
                action: GameAction::CreatePlayerCharacter {
                    draft: creation.draft.clone(),
                },
            };
            match runtime.queue(request) {
                Ok(()) => {
                    creation.pending = true;
                    creation.message = "Création en cours…".into();
                }
                Err(error) => creation.message = error,
            }
        }
    }
    body
}

fn creation_story(
    creation: &mut Creation,
    typed: &mut MessageReader<KeyboardInput>,
    input: &PageInput,
) -> String {
    const FIELDS: [&str; 5] = ["objectif", "relation", "limite", "reputation", "groupe"];
    const LABELS: [&str; 5] = [
        "Objectif immédiat",
        "Relation importante",
        "Peur ou limite",
        "Réputation initiale",
        "Raison de rejoindre le groupe",
    ];
    let mut body = String::new();
    input.cycle(&mut creation.cursor, FIELDS.len());
    let field = FIELDS[creation.cursor.min(FIELDS.len() - 1)];
    let value = creation.draft.history.entry(field.into()).or_default();
    if input.keys.just_pressed(KeyCode::Backspace) {
        value.pop();
    }
    for event in typed.read() {
        if event.state == ButtonState::Pressed
            && let Some(text) = event.text.as_deref()
        {
            for ch in text.chars().filter(|ch| !ch.is_control()) {
                if value.chars().count() < 240 {
                    value.push(ch);
                }
            }
        }
    }
    body.push_str("Histoire · sélectionnez un champ puis saisissez son texte\n");
    for (i, (field, label)) in FIELDS.iter().zip(LABELS).enumerate() {
        let _ = writeln!(
            body,
            "{} {} : {}",
            if i == creation.cursor { "›" } else { " " },
            label,
            creation
                .draft
                .history
                .get(*field)
                .map_or("", String::as_str)
        );
    }
    body
}

fn spawn(
    mut initialized: Local<bool>,
    ui: Option<Res<forge_engine::native_gameplay::NativeGameplayUi>>,
    mut commands: Commands,
    runtime: Option<Res<GameplayRuntime>>,
    mut creation: ResMut<Creation>,
    mut storage: ResMut<DraftStorage>,
    mut fonts: ResMut<Assets<Font>>,
) {
    if *initialized || ui.as_ref().is_some_and(|panel| panel.is_recovering()) {
        return;
    }
    let Some(runtime) = runtime else { return };
    *initialized = true;
    let session = runtime.session();
    if session
        .state()
        .characters
        .contains_key(&session.document().player)
    {
        return;
    }
    let Some(profile) = session
        .document()
        .creator
        .as_ref()
        .and_then(|c| c.character_creation.clone())
    else {
        return;
    };
    creation.draft.origin = profile.origins.iter().next().cloned().unwrap_or_default();
    creation.draft.silhouette = profile
        .appearances
        .keys()
        .next()
        .cloned()
        .unwrap_or_default();
    creation.draft.attributes = profile
        .attributes
        .iter()
        .map(|(id, rule)| (id.clone(), rule.minimum))
        .collect();
    match session.document().functional_hash() {
        Ok(hash) => {
            storage.functional_hash = Some(hash);
            match open_draft(&storage.root, session.document())
                .and_then(|store| store.load().map_err(|e| e.to_string()))
            {
                Ok(Some(saved)) => {
                    storage.revision = Some(saved.hash);
                    match serde_json::from_slice::<DraftEnvelope>(&saved.bytes) {
                        Ok(saved)
                            if saved.version == 1
                                && saved.functional_hash == hash
                                && !saved.complete =>
                        {
                            creation.draft = saved.draft;
                            creation.step = saved.step.min(6);
                            creation.message = "Brouillon retrouvé.".into();
                        }
                        Ok(saved)
                            if saved.version == 1
                                && saved.functional_hash == hash
                                && saved.complete => {}
                        _ => {
                            storage.functional_hash = None;
                            creation.message =
                                "Brouillon incompatible conservé ; enregistrement indisponible."
                                    .into();
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    storage.functional_hash = None;
                    creation.message = format!("Brouillon indisponible : {error}");
                }
            }
        }
        Err(error) => creation.message = error.to_string(),
    }
    creation.profile = Some(profile);
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    spawn_creation_panel(&mut commands, &creation, font);
}

// The portrait renderer watches Visibility to request a model. Keep that
// request alive, but let the text use the entire row until a texture exists.
fn fit_avatar(
    mut portraits: Query<(&Visibility, Has<ImageNode>, &mut Node), With<CreationAvatar>>,
) {
    for (visibility, ready, mut node) in &mut portraits {
        let display = if ready && *visibility != Visibility::Hidden {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "The nested panel uses parent-relative layout and paint order"
)]
fn spawn_creation_panel(commands: &mut Commands, creation: &Creation, font: FontSource) {
    commands
        .spawn((
            CreationPanel,
            PartGroup(true),
            LayoutPart::new(0, "panel"),
            GlobalZIndex(30),
            Node {
                position_type: PositionType::Absolute,
                left: percent(15.0),
                top: percent(8.0),
                width: percent(70.0),
                max_height: percent(84.0),
                overflow: Overflow::scroll_y(),
                padding: UiRect::all(px(33.0)),
                border: UiRect::all(px(1.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8.0),
                ..default()
            },
            BackgroundColor(PETROLEUM_DEEP),
            BorderColor::all(BRASS),
        ))
        .with_children(|panel| {
            heading(panel, &font, true);
            panel
                .spawn((
                    PartGroup(true),
                    LayoutPart::new(0, "folio-content"),
                    Node {
                        width: percent(100.),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Start,
                        column_gap: px(20.),
                        flex_shrink: 0.,
                        ..default()
                    },
                ))
                .with_children(|row| {
                    row.spawn((
                        CreationText,
                        PartGroup(true),
                        LayoutPart::new(0, "body"),
                        FolioText {
                            font: font.clone(),
                            ..default()
                        },
                        Node {
                            flex_direction: FlexDirection::Column,
                            min_width: px(0.),
                            flex_basis: px(0.),
                            flex_grow: 1.,
                            ..default()
                        },
                    ));
                    row.spawn((
                        CreationAvatar,
                        PartGroup(true),
                        LayoutPart::new(0, "avatar"),
                        forge_engine::native_gameplay::AvatarPreview(0.0),
                        forge_engine::native_gameplay::AvatarStyle(
                            creation.draft.silhouette.clone(),
                            creation.draft.appearance.get("variante").cloned(),
                        ),
                        Visibility::Visible,
                        Node {
                            display: Display::None,
                            flex_shrink: 0.,
                            width: px(230.0),
                            height: px(330.0),
                            ..default()
                        },
                    ));
                });
            panel
                .spawn((
                    PartGroup(true),
                    LayoutPart::new(0, "folio-actions"),
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(5.0),
                        row_gap: px(5.0),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    for (n, (button, label)) in [
                        (CreationButton::Previous, "Précédent"),
                        (CreationButton::Next, "Suivant"),
                        (CreationButton::Up, "Haut"),
                        (CreationButton::Down, "Bas"),
                        (CreationButton::Left, "-"),
                        (CreationButton::Right, "+"),
                        (CreationButton::Primary, "Principal"),
                        (CreationButton::Secondary, "Secondaire"),
                        (CreationButton::Bonus, "Bonus"),
                        (CreationButton::Remove, "Retirer"),
                        (CreationButton::Confirm, "Valider"),
                        (CreationButton::Search, "Rechercher"),
                        (CreationButton::Filter, "Domaine"),
                        (CreationButton::Save, "Garder le brouillon"),
                        (CreationButton::Restart, "Nouveau brouillon"),
                        (CreationButton::ResetAppearance, "Réinitialiser l’apparence"),
                        (CreationButton::TurnLeft, "Tourner à gauche"),
                        (CreationButton::TurnRight, "Tourner à droite"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        row.spawn((
                            PartGroup(true),
                            LayoutPart::new(0, format!("option-{n}")),
                            Button,
                            button,
                            bevy::ui::prelude::AccessibleLabel::new(match label {
                                "+" => "Augmenter",
                                "-" => "Diminuer",
                                "Haut" => "Sélection précédente",
                                "Bas" => "Sélection suivante",
                                _ => label,
                            }),
                            Node {
                                padding: UiRect::axes(px(14.), px(7.)),
                                border_radius: BorderRadius::all(px(7.)),
                                border: UiRect::all(px(1.)),
                                ..default()
                            },
                            BackgroundColor(if matches!(n, 1 | 10) {
                                TURQUOISE_SELECT
                            } else {
                                PETROLEUM_ROW
                            }),
                            BorderColor::all(BRASS_DIM),
                        ))
                        .with_child((
                            PartGroup(true),
                            LayoutPart::new(0, format!("option-{n}-caption")),
                            Text::new(label),
                            TextFont {
                                font: font.clone(),
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(IVORY),
                        ));
                    }
                });
        });
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects independent system parameters"
)]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mut typed: MessageReader<KeyboardInput>,
    mut creation: ResMut<Creation>,
    mut runtime: Option<ResMut<GameplayRuntime>>,
    mut panels: Query<&mut Visibility, (With<CreationPanel>, Without<CreationAvatar>)>,
    mut avatar: CreationAvatarQuery,
    mut texts: Query<&mut FolioText, With<CreationText>>,
    mut focus: Option<ResMut<forge_engine::PlayerInputFocus>>,
    clicked: CreationClicks,
    mut storage: ResMut<DraftStorage>,
) {
    let Some(profile) = creation.profile.clone() else {
        return;
    };
    let Some(runtime) = runtime.as_mut() else {
        return;
    };
    let player = runtime.session().document().player;
    if runtime.session().state().characters.contains_key(&player) {
        if let Err(error) = save_draft(&mut storage, runtime.session().document(), &creation, false)
        {
            creation.message = format!("Brouillon : {error}");
        }
        if let Ok(mut panel) = panels.single_mut() {
            *panel = Visibility::Hidden;
        }
        if let Ok((_, _, mut visible)) = avatar.single_mut() {
            *visible = Visibility::Hidden;
        }
        creation.profile = None;
        if let Some(focus) = focus.as_mut() {
            focus.0 = true;
        }
        return;
    }
    if let Some(focus) = focus.as_mut() {
        focus.0 = false;
    }
    if creation.pending && !runtime.has_queued_actions() {
        creation.pending = false;
        runtime
            .error()
            .unwrap_or("La création n’a pas été acceptée. Vérifiez le récapitulatif.")
            .clone_into(&mut creation.message);
    }
    if creation.pending {
        return;
    }
    let clicked = |button| {
        clicked
            .iter()
            .any(|(interaction, item)| *interaction == Interaction::Pressed && *item == button)
    };
    let page_input = PageInput {
        keys: &keys,
        clicked: &clicked,
    };
    if navigate_draft(&mut creation, &profile, &page_input)
        && let Err(error) = save_draft(&mut storage, runtime.session().document(), &creation, false)
    {
        creation.message = format!("Brouillon non enregistré : {error}");
    }
    filter_draft(&mut creation, &profile, &page_input, &mut typed);
    update_avatar(&mut avatar, &creation, &page_input);
    let body = match creation.step {
        0 => creation_identity(&mut creation, &profile, &mut typed, &page_input),
        1 => creation_attributes(&mut creation, &profile, &page_input),
        2 => creation_skills(&mut creation, &profile, &page_input),
        3 => creation_talents(&mut creation, &profile, &page_input),
        4 => creation_appearance(&mut creation, &profile, &page_input),
        5 => creation_story(&mut creation, &mut typed, &page_input),
        _ => creation_summary(&mut creation, &profile, runtime, &page_input),
    };
    if keys.just_pressed(KeyCode::F7) || clicked(CreationButton::Save) {
        creation.message =
            match save_draft(&mut storage, runtime.session().document(), &creation, false) {
                Ok(()) => "Brouillon enregistré.".into(),
                Err(error) => format!("Brouillon non enregistré : {error}"),
            };
    }
    if let Ok(mut text) = texts.single_mut() {
        text.set(
            body,
            &creation.message,
            "Page préc. / suiv. : étape · F7 : garder le brouillon",
        );
    }
}

// Keep the full generated text and its view rows separate. A page may grow
// when the player unlocks more skills. Reuse its existing text nodes while
// the selection changes. Feedback and hints keep stable identities.
#[derive(Component, Default)]
struct FolioText {
    body: String,
    message: String,
    help: &'static str,
    font: FontSource,
}
impl FolioText {
    fn set(&mut self, body: String, message: &str, help: &'static str) {
        self.body = body;
        self.message.clear();
        self.message.push_str(message);
        self.help = help;
    }
}

#[allow(
    clippy::type_complexity,
    reason = "Bevy view query for the two character sheets"
)]
#[expect(
    clippy::too_many_lines,
    reason = "Text replacement preserves the order and identity of existing child nodes"
)]
fn sync_folio_text(
    mut commands: Commands,
    blocks: Query<(Entity, &PartGroup, &FolioText, Option<&Children>), Changed<FolioText>>,
    mut rows: Query<&mut Text>,
    entries: Query<&Children, Without<FolioText>>,
) {
    for (parent, group, content, children) in &blocks {
        let count = content.body.lines().count();
        let same_length = children.is_some_and(|c| c.len() == count + 2);
        let mut existing = children.into_iter().flat_map(Children::iter);
        if !same_length {
            for entity in existing.by_ref() {
                commands.entity(entity).despawn();
            }
        }
        let lines = content
            .body
            .lines()
            .chain([content.message.as_str(), content.help]);
        for (i, line) in lines.enumerate() {
            let (label, value) = line
                .split_once(" : ")
                .or_else(|| line.split_once("     "))
                .unwrap_or((line, ""));
            if let Some(entity) = existing.next() {
                if i > 0 && i < count {
                    if let Ok(children) = entries.get(entity) {
                        for (child, target) in children.iter().zip([label, value]) {
                            if let Ok(mut text) = rows.get_mut(child)
                                && text.0 != target
                            {
                                target.clone_into(&mut text.0);
                            }
                        }
                    }
                    continue;
                }
                if let Ok(mut text) = rows.get_mut(entity)
                    && text.0 != line
                {
                    line.clone_into(&mut text.0);
                }
                continue;
            }
            if i > 0 && i < count {
                commands.entity(parent).with_child((
                    PartGroup(group.0),
                    LayoutPart::new(0, format!("row-{i}")),
                    Node {
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: px(12.),
                        flex_shrink: 0.,
                        padding: UiRect::axes(px(14.), px(if count <= 7 { 7. } else { 2. })),
                        border: UiRect::bottom(px(1.)),
                        ..default()
                    },
                    BackgroundColor(if i % 2 == 1 {
                        PETROLEUM_ROW
                    } else {
                        PETROLEUM_ROW_ALT
                    }),
                    BorderColor::all(Color::srgba(0.65, 0.54, 0.29, 0.30)),
                    children![
                        (
                            PartGroup(group.0),
                            LayoutPart::new(0, format!("field-{i}")),
                            Text::new(label),
                            TextFont {
                                font: content.font.clone(),
                                font_size: FontSize::Px(18.),
                                ..default()
                            },
                            TextColor(IVORY),
                            Node {
                                width: percent(48.),
                                ..default()
                            }
                        ),
                        (
                            PartGroup(group.0),
                            LayoutPart::new(0, format!("reading-{i}")),
                            Text::new(value),
                            TextLayout::justify(Justify::Right),
                            TextFont {
                                font: content.font.clone(),
                                font_size: FontSize::Px(18.),
                                ..default()
                            },
                            TextColor(TURQUOISE_ACCENT),
                            Node {
                                width: percent(50.),
                                ..default()
                            }
                        )
                    ],
                ));
                continue;
            }
            let key = match i.cmp(&count) {
                std::cmp::Ordering::Less => format!("field-{i}"),
                std::cmp::Ordering::Equal => "message".to_owned(),
                std::cmp::Ordering::Greater => "help".to_owned(),
            };
            commands.entity(parent).with_child((
                PartGroup(group.0),
                LayoutPart::new(0, key),
                Text::new(line),
                TextFont {
                    font: content.font.clone(),
                    font_size: FontSize::Px(if i == count + 1 {
                        16.
                    } else if i == 0 {
                        23.
                    } else {
                        19.
                    }),
                    ..default()
                },
                TextColor(if i == count + 1 {
                    IVORY_DIM
                } else if i == 0 {
                    BRASS
                } else {
                    IVORY
                }),
                BackgroundColor(Color::NONE),
                Node {
                    padding: UiRect::axes(px(14.), px(if count <= 7 { 7. } else { 2. })),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
        }
    }
}

// The character draft and the progression ledger keep their own controls.
// Only presentation is projected from the selected step.
#[derive(Component)]
struct FolioHeading(bool, bool);
#[derive(Component)]
struct FolioPhase(usize);
#[derive(Component)]
struct PartGroup(bool);
#[derive(Component)]
struct FolioBorder(bool);
#[derive(Component)]
struct FolioEmblem(bool);
#[expect(
    clippy::too_many_lines,
    reason = "The header and its controls form one ordered hierarchy"
)]
fn heading(
    panel: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
    font: &FontSource,
    creation: bool,
) {
    surround(panel, false).insert((
        FolioBorder(creation),
        PartGroup(creation),
        LayoutPart::new(0, "rim"),
    ));
    panel
        .spawn((
            PartGroup(creation),
            LayoutPart::new(0, "heading"),
            Node {
                width: percent(100.),
                align_items: AlignItems::Center,
                column_gap: px(18.),
                padding: UiRect::all(px(10.)),
                border: UiRect::bottom(px(1.)),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(PETROLEUM_ROW),
            BorderColor::all(BRASS_DIM),
        ))
        .with_children(|row| {
            row.spawn((
                FolioEmblem(creation),
                PartGroup(creation),
                LayoutPart::new(0, "emblem"),
                ImageNode::default(),
                Node {
                    width: px(61.),
                    height: px(61.),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            row.spawn((
                FolioHeading(creation, false),
                PartGroup(creation),
                LayoutPart::new(0, "title"),
                Text::new(""),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(24.),
                    ..default()
                },
                TextColor(BRASS),
                Node {
                    min_width: px(0.),
                    flex_grow: 1.,
                    ..default()
                },
            ));
            if creation {
                row.spawn((
                    FolioHeading(true, true),
                    PartGroup(true),
                    LayoutPart::new(0, "step"),
                    Text::new(""),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(20.),
                        ..default()
                    },
                    TextColor(BRASS),
                ));
            }
        });
    if creation {
        panel
            .spawn((
                PartGroup(true),
                LayoutPart::new(0, "phases"),
                Node {
                    column_gap: px(7.),
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .with_children(|row| {
                for (i, label) in ["Personnage", "Compétences", "Talent", "Finalisation"]
                    .into_iter()
                    .enumerate()
                {
                    row.spawn((
                        PartGroup(true),
                        LayoutPart::new(0, format!("phase-{i}")),
                        FolioPhase(i),
                        Node {
                            flex_grow: 1.,
                            flex_basis: px(0.),
                            min_width: px(0.),
                            padding: UiRect::axes(px(4.), px(7.)),
                            justify_content: JustifyContent::Center,
                            border: UiRect::bottom(px(1.)),
                            ..default()
                        },
                        BackgroundColor(PETROLEUM_ROW_ALT),
                        BorderColor::all(BRASS_DIM),
                    ))
                    .with_child((
                        PartGroup(true),
                        LayoutPart::new(0, format!("phase-{i}-caption")),
                        Text::new(label),
                        TextFont {
                            font: font.clone(),
                            font_size: FontSize::Px(16.),
                            ..default()
                        },
                        TextColor(IVORY),
                    ));
                }
            });
    }
}
#[allow(
    clippy::needless_pass_by_value,
    clippy::type_complexity,
    clippy::too_many_arguments,
    reason = "Disjoint Bevy presentation queries"
)]
fn paint_folios(
    runtime: Option<Res<GameplayRuntime>>,
    creation: Option<Res<Creation>>,
    progress: Res<ProgressPanelState>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut art: Local<Option<Handle<Image>>>,
    mut parts: Query<(&PartGroup, &mut LayoutPart)>,
    mut frames: Query<(&FolioBorder, &mut MarineFrame)>,
    mut headings: Query<(&FolioHeading, &mut Text, &mut TextColor)>,
    mut phases: Query<(&FolioPhase, &mut BackgroundColor)>,
    mut emblems: Query<(&FolioEmblem, &mut ImageNode, &mut Node)>,
    mut panels: Query<
        (Has<CreationPanel>, &mut Node, &mut BorderColor),
        (
            Or<(With<CreationPanel>, With<ProgressPanel>)>,
            Without<FolioEmblem>,
        ),
    >,
    mut previous: Local<Option<(usize, usize, usize, forge_core::ContentHash)>>,
) {
    let Some(game) = runtime else { return };
    let step = creation.as_deref().map_or(0, |c| c.step.min(6));
    let stamp = (
        step,
        usize::from(progress.tab),
        parts.iter().count(),
        game.session().source_hash(),
    );
    if *previous == Some(stamp) && !parts.iter().any(|(_, part)| part.screen == 0) {
        return;
    }
    *previous = Some(stamp);
    let resolve = |editing: bool| {
        let (id, caption) = if editing {
            [
                (16, "Identité"),
                (16, "Caractéristiques"),
                (17, "Compétences initiales"),
                (19, "Talent initial"),
                (20, "Apparence"),
                (21, "Histoire"),
                (21, "Portrait final"),
            ][step]
        } else {
            match progress.tab {
                0 => (18, "Compétences"),
                1 => (22, "Talents"),
                _ => (23, "Progression"),
            }
        };
        let design = game
            .session()
            .document()
            .game_interface()
            .and_then(|i| i.screen(id))
            .cloned()
            .unwrap_or_default();
        (id, caption, design)
    };
    for (group, mut part) in &mut parts {
        part.screen = resolve(group.0).0;
    }
    for (border, mut frame) in &mut frames {
        frame.0 = resolve(border.0).2.show_art;
    }
    let selected_phase = [0, 0, 1, 2, 3, 3, 3][step];
    for (phase, mut fill) in &mut phases {
        fill.0 = if phase.0 == selected_phase {
            TURQUOISE_SELECT
        } else {
            PETROLEUM_ROW_ALT
        };
    }
    for (heading, mut text, mut color) in &mut headings {
        let (_, caption, design) = resolve(heading.0);
        let title = if design.title.trim().is_empty() {
            caption
        } else {
            design.title.trim()
        };
        text.0 = if heading.1 {
            format!("{} / 7", step + 1)
        } else {
            title.to_owned()
        };
        color.0 = nautical::accent(&design);
    }
    for (emblem, mut image, mut node) in &mut emblems {
        let (id, _, design) = resolve(emblem.0);
        if art.is_none()
            && let Some(images) = images.as_deref_mut()
        {
            *art = nautical::load(images);
        }
        node.display = Display::None;
        if design.show_art
            && let Some(texture) = art.as_ref()
        {
            *image = nautical::tile(texture, nautical::icon(id));
            node.display = Display::Flex;
        }
    }
    for (editing, mut node, mut border) in &mut panels {
        let (_, _, design) = resolve(editing);
        let width = (if editing { 0.65 } else { 0.55 }) * f32::from(design.width_percent);
        node.width = percent(width);
        node.left = percent((100. - width) * 0.5);
        *border = BorderColor::all(nautical::accent(&design));
    }
}

// Studio shares the actual player panels, but never opens DraftStorage and
// never schedules game input. Only the changing data is an illustrative sample.
pub(super) fn preview(app: &mut App, screen: u8, band: usize) {
    if screen == 14 {
        if band == 0 {
            super::player_preferences::preview(app);
        } else {
            super::graphics::preview(app, band.min(6));
        }
        return;
    }
    let creation = matches!(screen, 16 | 17 | 19..=21);
    app.insert_resource(ProgressPanelState {
        tab: match screen {
            22 => 1,
            23 => 2,
            _ => 0,
        },
        open: !creation,
        ..default()
    });
    if creation {
        let step = match screen {
            17 => 2,
            19 => 3,
            20 => 4,
            21 => 5,
            _ => 0,
        };
        app.insert_resource(Creation { step, ..default() })
            .add_systems(PostUpdate, fit_avatar.before(bevy::ui::UiSystems::Layout))
            .add_systems(
                Startup,
                |mut commands: Commands,
                 creation: Res<Creation>,
                 mut fonts: ResMut<Assets<Font>>| {
                    spawn_creation_panel(
                        &mut commands,
                        &creation,
                        forge_engine::native_gameplay::native_ui_font(&mut fonts),
                    );
                },
            );
    } else {
        app.add_systems(Startup, spawn_progress);
    }
    app.add_systems(
        PostStartup,
        move |mut texts: Query<&mut FolioText>,
              mut panels: Query<&mut Visibility, With<ProgressPanel>>| {
            for mut visible in &mut panels {
                *visible = Visibility::Visible;
            }
            let (body, help) = match screen {
                16 => (
                    "Identité\nNom : Maëlys\nOrigine : Le port\nSilhouette : Voyageuse",
                    "Page préc. / suiv. pour changer d’étape",
                ),
                17 => (
                    "Compétences principales\n› Navigation\n   Observation\n   Artisanat",
                    "Principal ou Secondaire pour choisir",
                ),
                18 => (
                    "Compétences\n› Navigation     3\n   Observation     2\n   Artisanat     1",
                    "Tab pour changer de rubrique",
                ),
                19 => (
                    "Talent initial\n› Pied marin\n   Regard perçant",
                    "Entrée pour choisir",
                ),
                20 => (
                    "Apparence\nSilhouette : Aventurier\nVariante : Première tenue\nTeinte : Bleu marine",
                    "Flèches pour modifier l’apparence",
                ),
                21 => (
                    "Histoire\n› Origine\n   Famille\n   Motivation",
                    "Sélectionnez un champ puis saisissez son texte",
                ),
                22 => (
                    "Talents\n› Pied marin\n   Regard perçant",
                    "Entrée pour valider",
                ),
                _ => (
                    "Caractéristiques\n› Force     12\n   Agilité     14\n   Endurance     10",
                    "Tab pour changer de rubrique",
                ),
            };
            for mut block in &mut texts {
                block.set(body.to_owned(), "", help);
            }
        },
    )
    .add_systems(Update, sync_folio_text)
    .add_systems(PostUpdate, paint_folios);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_and_buttons_cycle_the_same_filtered_choices() {
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::ArrowUp);
        let empty_keys = ButtonInput::default();
        let keyboard = PageInput {
            keys: &keys,
            clicked: &|_| false,
        };
        let pointer = PageInput {
            keys: &empty_keys,
            clicked: &|button| button == CreationButton::Up,
        };
        for input in [keyboard, pointer] {
            let mut cursor = 0;
            input.cycle(&mut cursor, 0);
            assert_eq!(cursor, 0);
            input.cycle(&mut cursor, 3);
            assert_eq!(cursor, 2);
            input.cycle(&mut cursor, 3);
            assert_eq!(cursor, 1);
        }
    }

    #[test]
    fn changing_progression_tab_resets_the_selected_row() {
        let mut state = ProgressPanelState {
            cursor: 9,
            ..default()
        };
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::Tab);
        choose_tab(&mut state, &keys, &|_| false);
        assert_eq!((state.tab, state.cursor), (1, 0));
        state.cursor = 3;
        choose_tab(&mut state, &ButtonInput::default(), &|button| {
            button == ProgressButton::Attributes
        });
        assert_eq!((state.tab, state.cursor), (2, 0));
    }
}
