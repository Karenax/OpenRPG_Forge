//! Local player settings presented in the game and stored separately from saves.
use bevy::{
    input::mouse::{MouseScrollUnit, MouseWheel},
    prelude::*,
    ui::prelude::Label,
};
use forge_core::{
    ContentHash,
    player_preferences::{
        self as preferences, MovementKey, NarrativeMode, PlayerPreferenceDocument,
        PlayerPreferences, PlayerProfile,
    },
};
use forge_engine::{gameplay::GameplayRuntime, player_controller::LocalPlayerPreferences};
use std::path::{Path, PathBuf};

mod accessibility;

use forge_engine::native_gameplay::nautical::chrome::*;

const SECOND: &str = "Profil 2";
const KEYS: [MovementKey; 10] = [
    MovementKey::W,
    MovementKey::A,
    MovementKey::S,
    MovementKey::D,
    MovementKey::Z,
    MovementKey::Q,
    MovementKey::ArrowUp,
    MovementKey::ArrowDown,
    MovementKey::ArrowLeft,
    MovementKey::ArrowRight,
];
const ROWS: usize = 22;
const LANGUAGES: [&str; 6] = ["fr", "en", "es", "de", "it", "pt"];

fn cycle_index(index: usize, len: usize, direction: i32) -> usize {
    let index = i64::try_from(index).unwrap_or(0);
    let len = i64::try_from(len).unwrap_or(1).max(1);
    usize::try_from((index + i64::from(direction)).rem_euclid(len)).unwrap_or(0)
}

fn key_label(key: MovementKey, language: &str) -> String {
    match key {
        MovementKey::A => "A".into(),
        MovementKey::D => "D".into(),
        MovementKey::Q => "Q".into(),
        MovementKey::S => "S".into(),
        MovementKey::W => "W".into(),
        MovementKey::Z => "Z".into(),
        MovementKey::ArrowDown => {
            forge_core::localization::text(language, "key.arrow_down", &[], None)
        }
        MovementKey::ArrowLeft => {
            forge_core::localization::text(language, "key.arrow_left", &[], None)
        }
        MovementKey::ArrowRight => {
            forge_core::localization::text(language, "key.arrow_right", &[], None)
        }
        MovementKey::ArrowUp => forge_core::localization::text(language, "key.arrow_up", &[], None),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PreferenceStatus {
    Empty,
    Unsaved,
    Saved,
    Restored,
    Cancelled,
    ProfileDirty,
    Invalid(String),
    ReadFailed(String),
    SaveFailed(String),
}

impl PreferenceStatus {
    fn text(&self, language: &str) -> String {
        let plain = |key| forge_core::localization::text(language, key, &[], None);
        let detail = |key, value: &str| {
            forge_core::localization::text(language, key, &[("detail", value)], None)
        };
        let error = |value: &str| match value {
            "Chaque déplacement doit avoir une touche différente." => {
                plain("settings.error.duplicate_key")
            }
            "Le port du service local doit être compris entre 1 et 65 535." => {
                plain("settings.error.local_port")
            }
            "Le nom du modèle local contient des caractères non pris en charge." => {
                plain("settings.error.local_model")
            }
            "Renseignez le port et le modèle ou choisissez le mode sans service." => {
                plain("settings.error.service_incomplete")
            }
            "Langue audio invalide." => plain("settings.error.language"),
            "Les volumes doivent rester compris entre 0 et 100 %." => {
                plain("settings.error.volume")
            }
            "La taille du texte doit être comprise entre 100 et 200 %." => {
                plain("settings.error.text_size")
            }
            "La sensibilité doit être comprise entre 25 et 400 %." => {
                plain("settings.error.sensitivity")
            }
            "Corrigez d’abord le fichier de préférences illisible." => {
                plain("settings.error.unreadable")
            }
            _ => value.to_owned(),
        };
        match self {
            Self::Empty => String::new(),
            Self::Unsaved => plain("settings.status.unsaved"),
            Self::Saved => plain("settings.status.saved"),
            Self::Restored => plain("settings.status.restored"),
            Self::Cancelled => plain("settings.status.cancelled"),
            Self::ProfileDirty => plain("settings.status.profile_dirty"),
            Self::Invalid(value) => error(value),
            Self::ReadFailed(value) => detail("settings.status.read_failed", value),
            Self::SaveFailed(value) => detail("settings.status.save_failed", &error(value)),
        }
    }
}

#[derive(Resource)]
pub(super) struct Settings {
    pub open: bool,
    root: PathBuf,
    document: PlayerPreferenceDocument,
    revision: Option<ContentHash>,
    draft: PlayerPreferences,
    profile: String,
    row: usize,
    // Preserve a mistyped port until corrected or cancelled. Saving its valid
    // prefix would silently address an entirely different local service.
    invalid_port: Option<String>,
    status: PreferenceStatus,
    read_failed: bool,
}

impl Settings {
    /// Open the existing local preferences panel from the cooperative pause menu.
    pub(in crate::module_game) fn open_menu(&mut self) {
        self.open = true;
        self.row = 0;
    }

    fn new(root: PathBuf, initial: PlayerPreferences) -> Self {
        let loaded = forge_delivery::manifest::safe_chain(&root)
            .and_then(|()| preferences::storage::read(&root));
        let (mut document, revision, status, read_failed) = match loaded {
            Ok((document, revision)) => (document, revision, PreferenceStatus::Empty, false),
            Err(error) => (
                PlayerPreferenceDocument::default(),
                None,
                PreferenceStatus::ReadFailed(error),
                true,
            ),
        };
        if revision.is_none() && !read_failed {
            document.initial.clone_from(&initial);
            if let Some(profile) = document.profiles.first_mut() {
                profile.preferences = initial;
            }
        }
        let profile = document.active.clone();
        let draft = document.active_preferences().cloned().unwrap_or_default();
        Self {
            open: read_failed,
            root,
            document,
            revision,
            draft,
            profile,
            row: 0,
            invalid_port: None,
            status,
            read_failed,
        }
    }

    fn dirty(&self) -> bool {
        self.invalid_port.is_some()
            || self.document.active != self.profile
            || self
                .document
                .profiles
                .iter()
                .find(|p| p.name == self.profile)
                .is_none_or(|p| p.preferences != self.draft)
    }

    fn switch_profile(&mut self) {
        self.profile = if self.profile == preferences::INITIAL_PROFILE {
            SECOND.into()
        } else {
            preferences::INITIAL_PROFILE.into()
        };
        self.draft = self
            .document
            .profiles
            .iter()
            .find(|p| p.name == self.profile)
            .map_or_else(|| self.document.initial.clone(), |p| p.preferences.clone());
    }

    fn change(&mut self, row: usize, direction: i32) -> bool {
        match row {
            0 => {
                if self.dirty() {
                    self.status = PreferenceStatus::ProfileDirty;
                    return false;
                }
                self.switch_profile();
            }
            1 => self.draft.subtitles = !self.draft.subtitles,
            2 => self.draft.show_speaker = !self.draft.show_speaker,
            3 => {
                self.draft.text_scale_percent = u16::try_from(
                    (i32::from(self.draft.text_scale_percent) + direction * 25).clamp(100, 200),
                )
                .unwrap_or(100);
            }
            4 => {
                self.draft.sensitivity_percent = u16::try_from(
                    (i32::from(self.draft.sensitivity_percent) + direction * 25).clamp(25, 400),
                )
                .unwrap_or(25);
            }
            5 => self.draft.reduce_motion = !self.draft.reduce_motion,
            6..=9 => {
                let key = match row {
                    6 => &mut self.draft.movement.forward,
                    7 => &mut self.draft.movement.backward,
                    8 => &mut self.draft.movement.left,
                    _ => &mut self.draft.movement.right,
                };
                let index = KEYS
                    .iter()
                    .position(|candidate| candidate == key)
                    .unwrap_or(0);
                *key = KEYS[cycle_index(index, KEYS.len(), direction)];
            }
            10 => {
                let index = LANGUAGES
                    .iter()
                    .position(|language| *language == self.draft.audio.language)
                    .unwrap_or(0);
                self.draft.audio.language =
                    LANGUAGES[cycle_index(index, LANGUAGES.len(), direction)].into();
            }
            11..=14 => {
                let volume = match row {
                    11 => &mut self.draft.audio.master,
                    12 => &mut self.draft.audio.voice,
                    13 => &mut self.draft.audio.music,
                    _ => &mut self.draft.audio.effects,
                };
                *volume =
                    u8::try_from((i32::from(*volume) + direction * 10).clamp(0, 100)).unwrap_or(0);
            }
            15 => {
                let modes = [
                    NarrativeMode::Local,
                    NarrativeMode::Intent,
                    NarrativeMode::Wording,
                ];
                let index = modes
                    .iter()
                    .position(|mode| *mode == self.draft.narrative.mode)
                    .unwrap_or(0);
                self.draft.narrative.mode = modes[cycle_index(index, modes.len(), direction)];
            }
            18 => return self.save(),
            19 => {
                self.invalid_port = None;
                self.draft.clone_from(&self.document.initial);
                self.status = PreferenceStatus::Restored;
                return false;
            }
            20 => {
                self.invalid_port = None;
                self.profile.clone_from(&self.document.active);
                self.draft = self
                    .document
                    .active_preferences()
                    .cloned()
                    .unwrap_or_default();
                self.status = PreferenceStatus::Cancelled;
                return false;
            }
            21 => {
                self.open = false;
                return false;
            }
            _ => return false,
        }
        if row < 18 {
            self.status = self
                .validate_draft()
                .err()
                .map_or(PreferenceStatus::Unsaved, PreferenceStatus::Invalid);
        }
        false
    }

    fn validate_draft(&self) -> Result<(), String> {
        if self.invalid_port.is_some() {
            return Err("Le port du service local doit être compris entre 1 et 65 535.".into());
        }
        self.draft.validate()?;
        let service = &self.draft.narrative;
        if service.mode != NarrativeMode::Local
            && (service.local_port.is_none() || service.model.is_empty())
        {
            return Err(
                "Renseignez le port et le modèle ou choisissez le mode sans service.".into(),
            );
        }
        Ok(())
    }

    fn edit_service(&mut self, input: &str, backspace: bool) {
        let options = &mut self.draft.narrative;
        match self.row {
            16 => {
                let mut raw = self.invalid_port.take().unwrap_or_else(|| {
                    options
                        .local_port
                        .map(|port| port.to_string())
                        .unwrap_or_default()
                });
                if backspace {
                    raw.pop();
                } else {
                    raw.extend(
                        input
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(16usize.saturating_sub(raw.chars().count())),
                    );
                }
                options.local_port = raw.parse::<u16>().ok().filter(|&value| {
                    value != 0 && raw.len() <= 5 && raw.bytes().all(|c| c.is_ascii_digit())
                });
                if options.local_port.is_none() && !raw.is_empty() {
                    self.invalid_port = Some(raw);
                }
            }
            17 => {
                if backspace {
                    options.model.pop();
                } else {
                    options.model.extend(
                        input
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(129usize.saturating_sub(options.model.chars().count())),
                    );
                }
            }
            _ => return,
        }
        self.status = self
            .validate_draft()
            .err()
            .map_or(PreferenceStatus::Unsaved, PreferenceStatus::Invalid);
    }

    fn save(&mut self) -> bool {
        let result = (|| -> Result<(), String> {
            if self.read_failed {
                return Err("Corrigez d’abord le fichier de préférences illisible.".into());
            }
            self.validate_draft()?;
            let mut next = self.document.clone();
            if let Some(profile) = next
                .profiles
                .iter_mut()
                .find(|profile| profile.name == self.profile)
            {
                profile.preferences.clone_from(&self.draft);
            } else {
                next.profiles.push(PlayerProfile {
                    name: self.profile.clone(),
                    preferences: self.draft.clone(),
                });
            }
            next.active.clone_from(&self.profile);
            next.validate()?;
            forge_delivery::manifest::safe_chain(&self.root)?;
            std::fs::create_dir_all(&self.root).map_err(|error| error.to_string())?;
            forge_delivery::manifest::safe_chain(&self.root)?;
            preferences::storage::save(&self.root, self.revision, &next)?;
            let (document, revision) = preferences::storage::read(&self.root)?;
            self.document = document;
            self.revision = revision;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.status = PreferenceStatus::Saved;
                true
            }
            Err(error) => {
                self.status = PreferenceStatus::SaveFailed(error);
                false
            }
        }
    }

    fn label(&self, row: usize) -> String {
        let language = &self.draft.audio.language;
        let text = |key, value: &str| {
            forge_core::localization::text(language, key, &[("value", value)], None)
        };
        let plain = |key| forge_core::localization::text(language, key, &[], None);
        let yes = |value| plain(if value { "settings.yes" } else { "settings.no" });
        match row {
            0 => text("settings.profile", &self.profile),
            1 => text("settings.subtitles", &yes(self.draft.subtitles)),
            2 => text("settings.speaker", &yes(self.draft.show_speaker)),
            3 => text(
                "settings.text_size",
                &self.draft.text_scale_percent.to_string(),
            ),
            4 => text(
                "settings.sensitivity",
                &self.draft.sensitivity_percent.to_string(),
            ),
            5 => text("settings.motion", &yes(self.draft.reduce_motion)),
            6 => text(
                "settings.forward",
                &key_label(self.draft.movement.forward, language),
            ),
            7 => text(
                "settings.backward",
                &key_label(self.draft.movement.backward, language),
            ),
            8 => text(
                "settings.left",
                &key_label(self.draft.movement.left, language),
            ),
            9 => text(
                "settings.right",
                &key_label(self.draft.movement.right, language),
            ),
            10 => text("settings.language", language),
            11 => text("settings.master", &self.draft.audio.master.to_string()),
            12 => text("settings.voice", &self.draft.audio.voice.to_string()),
            13 => text("settings.music", &self.draft.audio.music.to_string()),
            14 => text("settings.effects", &self.draft.audio.effects.to_string()),
            15 => {
                let mode = match self.draft.narrative.mode {
                    NarrativeMode::Local => "settings.narrative.local",
                    NarrativeMode::Intent => "settings.narrative.intent",
                    NarrativeMode::Wording => "settings.narrative.wording",
                };
                let label = text("settings.narrative.mode", &plain(mode));
                if self.draft.narrative.mode == NarrativeMode::Local {
                    label
                } else {
                    format!("{} · {}", label, plain("settings.narrative.info"))
                }
            }
            16 => {
                let port = self.draft.narrative.local_port.map_or_else(
                    || plain("settings.narrative.no_service"),
                    |value| value.to_string(),
                );
                text(
                    "settings.narrative.port",
                    self.invalid_port.as_deref().unwrap_or(&port),
                )
            }
            17 => {
                let missing = plain("settings.narrative.no_service");
                let model = &self.draft.narrative.model;
                text(
                    "settings.narrative.model",
                    if model.is_empty() { &missing } else { model },
                )
            }
            18 => plain("settings.save"),
            19 => plain("settings.reset"),
            20 => plain("settings.cancel"),
            _ => plain("settings.close"),
        }
    }
}

#[derive(Component)]
struct Panel;
#[derive(Component)]
struct Line(usize);
#[derive(Component)]
struct PreferenceValue(usize, bool);
#[derive(Component)]
struct PreferenceLevel(usize);
#[derive(Component)]
struct HeaderHelp;
fn level(d: &PlayerPreferences, row: usize) -> f32 {
    match row {
        1 => f32::from(u8::from(d.subtitles)) * 100.,
        2 => f32::from(u8::from(d.show_speaker)) * 100.,
        3 => f32::from(d.text_scale_percent.saturating_sub(100)),
        4 => f32::from(d.sensitivity_percent.saturating_sub(25)) / 3.75,
        5 => f32::from(u8::from(d.reduce_motion)) * 100.,
        11 => f32::from(d.audio.master),
        12 => f32::from(d.audio.voice),
        13 => f32::from(d.audio.music),
        14 => f32::from(d.audio.effects),
        _ => 0.,
    }
}
#[derive(Component)]
struct Status;
#[derive(Component)]
struct Header;
#[derive(Component)]
struct Ornament;
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SettingsInput;

// Studio preview uses volatile defaults. Do not initialize the preferences
// store or install input, saving or keyboard rebinding systems.
pub(super) fn preview(app: &mut App) {
    let document = PlayerPreferenceDocument::default();
    let settings = Settings {
        open: true,
        root: PathBuf::new(),
        profile: document.active.clone(),
        draft: document.active_preferences().cloned().unwrap_or_default(),
        document,
        revision: None,
        row: 0,
        invalid_port: None,
        status: PreferenceStatus::Empty,
        read_failed: false,
    };
    app.insert_resource(settings)
        .add_systems(Startup, spawn)
        .add_systems(Update, render);
}

pub(super) fn install(app: &mut App, save_root: &Path) -> Result<(), String> {
    let settings = Settings::new(
        save_root.join("player-preferences"),
        super::initial_player_preferences()?,
    );
    let initial = settings
        .document
        .active_preferences()
        .cloned()
        .unwrap_or_default();
    app.insert_resource(LocalPlayerPreferences::new(initial).unwrap_or_default())
        .insert_resource(forge_engine::player_controller::PlayerSettingsOverlay(
            settings.open,
        ))
        .insert_resource(settings)
        .add_systems(Startup, spawn)
        .add_systems(
            PostUpdate,
            accessibility::sync
                .after(bevy::ui::UiSystems::PostLayout)
                .before(bevy::a11y::AccessibilitySystems::Update),
        )
        .add_systems(
            Update,
            (
                input.in_set(SettingsInput),
                scroll.after(SettingsInput),
                render.after(SettingsInput),
            )
                .after(super::graphics::GraphicsUiInput)
                .after(forge_engine::native_gameplay::NativeGameplayUiSet::Input),
        );
    Ok(())
}

fn spawn(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    runtime: Option<Res<GameplayRuntime>>,
) {
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    let theme = screen_theme(runtime.as_deref());
    let panel_width = 50.0 * theme.width_percent / 100.0;
    let panel_left = (100.0 - panel_width) / 2.0;
    commands
        .spawn((
            LayoutPart::new(14, "panel"),
            Panel,
            Visibility::Hidden,
            GlobalZIndex(20),
            ScrollPosition::default(),
            Node {
                position_type: PositionType::Absolute,
                top: percent(5.0),
                left: percent(panel_left),
                width: percent(panel_width),
                max_height: percent(90.0),
                overflow: Overflow::scroll_y(),
                flex_direction: FlexDirection::Column,
                row_gap: px(2.0),
                padding: UiRect::all(px(33.)),
                border: UiRect::all(px(1.0)),
                ..default()
            },
            BackgroundColor(PETROLEUM_DEEP),
            BorderColor::all(theme.accent),
        ))
        .with_children(|panel| {
            surround(panel, theme.show_art).insert(LayoutPart::new(14, "rim"));
            // Header with brass accent and optional ornament divider.
            panel.spawn((
                LayoutPart::new(14, "title"),
                Header,
                Label,
                Text::new(""),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(19.0),
                    ..default()
                },
                TextColor(theme.accent),
                Node {
                    margin: UiRect::bottom(px(2.0)),
                    ..default()
                },
            ));
            panel.spawn((
                HeaderHelp,
                Header,
                Label,
                LayoutPart::new(14, "setting-help"),
                Text::new(""),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(IVORY_DIM),
            ));
            if theme.show_art {
                panel.spawn((
                    Ornament,
                    LayoutPart::new(14, "setting-top"),
                    Node {
                        height: px(1.0),
                        width: percent(100.0),
                        margin: UiRect::bottom(px(8.0)),
                        ..default()
                    },
                    BackgroundColor(BRASS_DIM),
                ));
            }
            for row in 0..ROWS {
                let row_bg = if row % 2 == 0 {
                    PETROLEUM_ROW
                } else {
                    PETROLEUM_ROW_ALT
                };
                panel
                    .spawn((
                        Button,
                        LayoutPart::new(14, format!("setting-{row}")),
                        Line(row),
                        bevy::ui::prelude::AccessibleLabel::new(format!("Réglage {}", row + 1)),
                        Node {
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: px(10.),
                            min_height: px(30.0),
                            padding: UiRect::axes(px(10.0), px(4.0)),
                            border: UiRect::left(px(2.0)),
                            ..default()
                        },
                        BackgroundColor(row_bg),
                        BorderColor::all(Color::NONE),
                    ))
                    .with_children(|entry| {
                        for value in [false, true] {
                            if value && row >= 18 {
                                continue;
                            }
                            let gauge = matches!(row,1..=5|11..=14);
                            if value && gauge {
                                entry
                                    .spawn((
                                        LayoutPart::new(14, format!("setting-{row}-track")),
                                        Node {
                                            align_self: AlignSelf::Center,
                                            width: percent(24.),
                                            height: px(10.),
                                            border: UiRect::all(px(1.)),
                                            border_radius: BorderRadius::MAX,
                                            ..default()
                                        },
                                        BackgroundColor(PETROLEUM_DEEP),
                                        BorderColor::all(BRASS_DIM),
                                    ))
                                    .with_child((
                                        PreferenceLevel(row),
                                        LayoutPart::new(14, format!("setting-{row}-track-fill")),
                                        Node {
                                            height: percent(100.),
                                            width: percent(0.),
                                            border_radius: BorderRadius::MAX,
                                            ..default()
                                        },
                                        BackgroundColor(TURQUOISE_ACCENT),
                                    ));
                            }
                            entry.spawn((
                                PreferenceValue(row, value),
                                LayoutPart::new(
                                    14,
                                    format!(
                                        "setting-{row}-{}",
                                        if value { "value" } else { "caption" }
                                    ),
                                ),
                                Text::new(""),
                                TextFont {
                                    font: font.clone(),
                                    font_size: FontSize::Px(15.0),
                                    ..default()
                                },
                                TextColor(if value { TURQUOISE_ACCENT } else { IVORY }),
                                Node {
                                    width: percent(if row >= 18 {
                                        100.
                                    } else if value && gauge {
                                        14.
                                    } else if value {
                                        40.
                                    } else {
                                        57.
                                    }),
                                    min_height: px(20.),
                                    min_width: px(0.),
                                    ..default()
                                },
                            ));
                        }
                    });
            }
            if theme.show_art {
                panel.spawn((
                    Ornament,
                    LayoutPart::new(14, "setting-bottom"),
                    Node {
                        height: px(1.0),
                        width: percent(100.0),
                        margin: UiRect::vertical(px(6.0)),
                        ..default()
                    },
                    BackgroundColor(BRASS_DIM),
                ));
            }
            panel.spawn((
                LayoutPart::new(14, "status"),
                Status,
                Label,
                Text::new(""),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(IVORY_DIM),
                Node {
                    min_height: px(20.0),
                    ..default()
                },
            ));
        });
}

type OtherPanels<'w> = (
    Option<Res<'w, super::graphics::GraphicsUi>>,
    Option<Res<'w, forge_engine::native_gameplay::NativeGameplayUi>>,
);

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<Settings>,
    (graphics, gameplay): OtherPanels,
    mut active: ResMut<LocalPlayerPreferences>,
    mut overlay: ResMut<forge_engine::player_controller::PlayerSettingsOverlay>,
    clicked: ClickedPreferenceLines,
    mut typed: MessageReader<bevy::input::keyboard::KeyboardInput>,
) {
    if !state.open || !matches!(state.row, 16 | 17) {
        typed.clear();
    }
    if keys.just_pressed(KeyCode::F2)
        || state.open && state.row != 17 && keys.just_pressed(KeyCode::KeyG)
    {
        state.open = false;
        overlay.0 = false;
        return;
    }
    if keys.just_pressed(KeyCode::F3)
        && (state.open
            || !graphics.as_ref().is_some_and(|ui| ui.open)
                && !gameplay.as_ref().is_some_and(|ui| ui.is_open()))
    {
        state.open = !state.open;
        overlay.0 = state.open;
        return;
    }
    if !state.open {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.open = false;
        overlay.0 = false;
        return;
    }
    if keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::Tab)
            && !keys.pressed(KeyCode::ShiftLeft)
            && !keys.pressed(KeyCode::ShiftRight)
    {
        state.row = (state.row + 1) % ROWS;
    }
    if keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::Tab)
            && (keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight))
    {
        state.row = (state.row + ROWS - 1) % ROWS;
    }
    if matches!(state.row, 16 | 17) {
        if keys.just_pressed(KeyCode::Backspace) {
            state.edit_service("", true);
        }
        for event in typed.read() {
            if event.state == bevy::input::ButtonState::Pressed
                && let Some(value) = event.text.as_deref()
                && value.chars().any(|c| !c.is_control())
            {
                state.edit_service(value, false);
            }
        }
    }
    let mut action = if keys.just_pressed(KeyCode::ArrowLeft) {
        Some(-1)
    } else if keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
    {
        Some(1)
    } else {
        None
    };
    for (line, interaction) in &clicked {
        match *interaction {
            Interaction::Hovered => state.row = line.0,
            Interaction::Pressed => {
                state.row = line.0;
                action = Some(1);
            }
            Interaction::None => {}
        }
    }
    if let Some(direction) = action {
        let row = state.row;
        if state.change(row, direction) {
            let _ = active.set(state.draft.clone());
        }
    }
    overlay.0 = state.open;
}

type ClickedPreferenceLines<'w, 's> =
    Query<'w, 's, (&'static Line, &'static Interaction), (With<Button>, Changed<Interaction>)>;

type PreferenceLines<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Line,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
        Option<&'static bevy::ui::prelude::AccessibleLabel>,
    ),
>;

type PreferenceCaptions<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Text,
        &'static mut TextColor,
        Has<Status>,
        Has<HeaderHelp>,
    ),
    Or<(With<Status>, With<Header>)>,
>;

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn render(
    mut commands: Commands,
    state: Res<Settings>,
    runtime: Option<Res<GameplayRuntime>>,
    mut last_row: Local<Option<usize>>,
    mut panels: Query<
        (
            &mut Visibility,
            &mut ScrollPosition,
            &ComputedNode,
            &mut Node,
            &mut BorderColor,
        ),
        (With<Panel>, Without<Line>),
    >,
    mut lines: PreferenceLines,
    mut texts: Query<(&PreferenceValue, &mut Text), (Without<Status>, Without<Header>)>,
    mut captions: PreferenceCaptions,
    mut gauges: Query<(&PreferenceLevel, &mut Node), Without<Panel>>,
) {
    let theme = screen_theme(runtime.as_deref());
    for (mut visibility, mut scroll, layout, mut node, mut border) in &mut panels {
        *visibility = if state.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let panel_width = 50.0 * theme.width_percent / 100.0;
        let panel_left = (100.0 - panel_width) / 2.0;
        let wanted_width = percent(panel_width);
        let wanted_left = percent(panel_left);
        if node.width != wanted_width {
            node.width = wanted_width;
        }
        if node.left != wanted_left {
            node.left = wanted_left;
        }
        if *border != BorderColor::all(theme.accent) {
            *border = BorderColor::all(theme.accent);
        }
        if state.open && *last_row != Some(state.row) {
            let top = 58.0 + f32::from(u16::try_from(state.row).unwrap_or(0)) * 33.0;
            let height = layout.size().y * layout.inverse_scale_factor();
            if top < scroll.y {
                scroll.y = top.max(0.0);
            } else if top + 36.0 > scroll.y + height {
                scroll.y = (top + 36.0 - height).max(0.0);
            }
        }
    }
    *last_row = state.open.then_some(state.row);
    if !state.is_changed() {
        return;
    }
    for (entity, line, mut color, mut border, accessible) in &mut lines {
        let value = state.label(line.0);
        if accessible.is_none_or(|label| label.0 != value) {
            commands
                .entity(entity)
                .insert(bevy::ui::prelude::AccessibleLabel::new(value.clone()));
        }
        let selected = line.0 == state.row;
        let row_bg = if selected {
            TURQUOISE_SELECT
        } else if line.0 == 18 {
            TURQUOISE_SELECTED
        } else if line.0 % 2 == 0 {
            PETROLEUM_ROW
        } else {
            PETROLEUM_ROW_ALT
        };
        if color.0 != row_bg {
            color.0 = row_bg;
        }
        let row_border = if selected { theme.accent } else { Color::NONE };
        if *border != BorderColor::all(row_border) {
            *border = BorderColor::all(row_border);
        }
    }
    for (kind, mut text) in &mut texts {
        let value = state.label(kind.0);
        let (caption, reading) = if kind.0 < 18 {
            value.split_once(": ").unwrap_or((&value, ""))
        } else {
            (value.as_str(), "")
        };
        let target = if kind.1 { reading } else { caption };
        if text.0 != target {
            text.0 = target.to_owned();
        }
    }
    let language = &state.draft.audio.language;
    for (row, mut node) in &mut gauges {
        let width = percent(level(&state.draft, row.0).clamp(0., 100.));
        if node.width != width {
            node.width = width;
        }
    }
    let heading = forge_core::localization::text(language, "settings.header", &[], None);
    let (main, hint) = heading.split_once('\n').unwrap_or((&heading, ""));
    for (mut text, mut text_color, status, help) in &mut captions {
        let value = if status {
            state.status.text(language)
        } else if help {
            hint.to_owned()
        } else {
            theme.title.clone().unwrap_or_else(|| main.to_owned())
        };
        if text.0 != value {
            text.0 = value;
        }
        let wanted_color = if status || help {
            IVORY_DIM
        } else {
            theme.accent
        };
        if text_color.0 != wanted_color {
            text_color.0 = wanted_color;
        }
    }
}

fn scroll(
    mut wheel: MessageReader<MouseWheel>,
    state: Res<Settings>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<Panel>>,
) {
    let delta: f32 = wheel
        .read()
        .map(|event| {
            event.y
                * match event.unit {
                    MouseScrollUnit::Line => 42.0,
                    MouseScrollUnit::Pixel => 1.0,
                }
        })
        .sum();
    if !state.open || delta == 0.0 {
        return;
    }
    for (mut position, layout) in &mut panels {
        let scale = layout.inverse_scale_factor();
        let maximum =
            (layout.content_size().y - layout.size().y + layout.scrollbar_size.y).max(0.0);
        position.y = (layout.scroll_position.y * scale - delta).clamp(0.0, maximum * scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistyped_port_never_saves_a_prefix_and_invalid_model_is_reversible() {
        let path =
            std::env::temp_dir().join(format!("forge-invalid-service-{}", std::process::id()));
        assert!(!path.exists());
        let mut settings = Settings::new(path.clone(), PlayerPreferences::default());
        settings.row = 16;
        settings.change(15, 1);
        assert!(!settings.change(18, 1));
        assert!(settings.status.text("en").contains("port and model"));
        assert!(!path.exists());
        settings.edit_service("00000000000000012", false);
        assert_eq!(settings.draft.narrative.local_port, None);
        assert!(!settings.change(18, 1));
        assert!(!path.exists());
        settings.change(20, 1);
        settings.change(15, 1);
        settings.edit_service("65536", false);
        assert!(settings.label(16).contains("65536"));
        assert!(!settings.change(18, 1));
        assert!(settings.status.text("en").contains("65,535"));
        assert!(!path.exists());
        settings.edit_service("", true);
        assert_eq!(settings.draft.narrative.local_port, Some(6553));
        assert!(!settings.change(18, 1));
        assert!(!path.exists());
        settings.row = 17;
        settings.edit_service("guest/model-1", false);
        assert!(settings.validate_draft().is_ok());
        settings.edit_service("?", false);
        assert!(!settings.change(18, 1));
        assert!(!path.exists());
        settings.change(20, 1);
        assert!(!settings.dirty());
        assert_eq!(
            settings.draft.narrative,
            preferences::NarrativePreferences::default()
        );
    }

    #[test]
    fn profiles_survive_restart_conflicts_are_refused_and_reset_uses_initial_defaults() {
        let root = std::env::temp_dir().join(format!(
            "forge-runtime-prefs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("game-preferences");
        let mut initial = PlayerPreferences::default();
        initial.audio.master = 73;
        initial.audio.music = 42;
        let mut settings = Settings::new(path.clone(), initial.clone());
        assert_eq!(settings.draft, initial);
        settings.change(0, 1);
        assert_eq!(settings.profile, SECOND);
        settings.draft.movement.forward = MovementKey::Z;
        settings.draft.sensitivity_percent = 50;
        settings.draft.reduce_motion = true;
        settings.change(15, 1);
        settings.row = 16;
        settings.edit_service("23456", false);
        settings.row = 17;
        settings.edit_service("studio-test/village", false);
        settings.change(18, 1);
        assert_eq!(settings.status, PreferenceStatus::Saved);
        assert_eq!(settings.status.text("fr"), "Préférences enregistrées.");
        assert_eq!(settings.status.text("en"), "Preferences saved.");
        let mut reopened = Settings::new(path.clone(), PlayerPreferences::default());
        assert_eq!(reopened.profile, SECOND);
        assert_eq!(reopened.draft.movement.forward, MovementKey::Z);
        assert_eq!(reopened.draft.audio.master, 73);
        assert_eq!(reopened.draft.narrative.mode, NarrativeMode::Intent);
        assert_eq!(reopened.draft.narrative.local_port, Some(23456));
        assert_eq!(reopened.draft.narrative.model, "studio-test/village");
        assert!(
            reopened
                .document
                .profiles
                .iter()
                .filter(|p| p.name != SECOND)
                .all(|p| p.preferences.narrative == preferences::NarrativePreferences::default())
        );
        let saved = std::fs::read(path.join("authoring.json")).unwrap();
        reopened.draft.movement.forward = reopened.draft.movement.left;
        reopened.change(18, 1);
        assert!(reopened.status.text("fr").contains("touche différente"));
        assert!(reopened.status.text("en").contains("different key"));
        assert_eq!(std::fs::read(path.join("authoring.json")).unwrap(), saved);
        reopened.change(19, 1);
        assert_eq!(reopened.draft, initial);
        reopened.change(18, 1);
        let restored = Settings::new(path, PlayerPreferences::default());
        assert_eq!(restored.draft, initial);
        assert_eq!(restored.document.profiles.len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn translated_status_does_not_decide_whether_settings_were_saved() {
        let mut settings = Settings::new(
            std::env::temp_dir().join(format!(
                "forge-prefs-i18n-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )),
            PlayerPreferences::default(),
        );
        settings.draft.audio.language = "en".into();
        settings.draft.movement.forward = settings.draft.movement.left;
        assert!(!settings.change(18, 1));
        assert!(matches!(&settings.status, PreferenceStatus::SaveFailed(_)));
        assert!(settings.status.text("en").contains("different key"));
        assert!(settings.status.text("fr").contains("touche différente"));
        assert_eq!(PreferenceStatus::Saved.text("en"), "Preferences saved.");
        assert_eq!(
            PreferenceStatus::Saved.text("es"),
            "Préférences enregistrées."
        );
        assert!(
            PreferenceStatus::SaveFailed("diagnostic spécifique".into())
                .text("en")
                .contains("diagnostic spécifique")
        );
    }
}
