//! Local player settings presented in the game and stored separately from saves.
use bevy::{
    input::mouse::{MouseScrollUnit, MouseWheel},
    prelude::*,
};
use forge_core::{
    ContentHash,
    player_preferences::{
        self as preferences, MovementKey, PlayerPreferenceDocument, PlayerPreferences,
        PlayerProfile,
    },
};
use forge_engine::player_controller::LocalPlayerPreferences;
use std::path::{Path, PathBuf};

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
const ROWS: usize = 19;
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

#[derive(Resource)]
pub(super) struct Settings {
    pub open: bool,
    root: PathBuf,
    document: PlayerPreferenceDocument,
    revision: Option<ContentHash>,
    draft: PlayerPreferences,
    profile: String,
    row: usize,
    status: String,
    read_failed: bool,
}

impl Settings {
    fn new(root: PathBuf, initial: PlayerPreferences) -> Self {
        let loaded = forge_delivery::manifest::safe_chain(&root)
            .and_then(|()| preferences::storage::read(&root));
        let (mut document, revision, status, read_failed) = match loaded {
            Ok((document, revision)) => (document, revision, String::new(), false),
            Err(error) => (
                PlayerPreferenceDocument::default(),
                None,
                format!("Préférences illisibles : {error}. Le fichier est conservé."),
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
            status,
            read_failed,
        }
    }

    fn dirty(&self) -> bool {
        self.document.active != self.profile
            || self
                .document
                .profiles
                .iter()
                .find(|p| p.name == self.profile)
                .is_none_or(|p| p.preferences != self.draft)
    }

    fn change(&mut self, row: usize, direction: i32) {
        match row {
            0 => {
                if self.dirty() {
                    self.status =
                        "Enregistrez ou annulez les changements avant de changer de profil.".into();
                    return;
                }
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
            15 => self.save(),
            16 => {
                self.draft.clone_from(&self.document.initial);
                self.status =
                    "Valeurs initiales rétablies ; enregistrez pour les conserver.".into();
                return;
            }
            17 => {
                self.profile.clone_from(&self.document.active);
                self.draft = self
                    .document
                    .active_preferences()
                    .cloned()
                    .unwrap_or_default();
                self.status = "Modifications annulées.".into();
                return;
            }
            18 => {
                self.open = false;
                return;
            }
            _ => return,
        }
        if row < 15 {
            self.status = self
                .draft
                .validate()
                .err()
                .unwrap_or_else(|| "Modifications non enregistrées.".into());
        }
    }

    fn save(&mut self) {
        let result = (|| -> Result<(), String> {
            if self.read_failed {
                return Err("Corrigez d’abord le fichier de préférences illisible.".into());
            }
            self.draft.validate()?;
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
        self.status = match result {
            Ok(()) => "Préférences enregistrées.".into(),
            Err(error) => format!("Enregistrement impossible : {error}"),
        };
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
            15 => plain("settings.save"),
            16 => plain("settings.reset"),
            17 => plain("settings.cancel"),
            _ => plain("settings.close"),
        }
    }
}

#[derive(Component)]
struct Panel;
#[derive(Component)]
struct Line(usize);
#[derive(Component)]
struct Status;
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SettingsInput;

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

fn spawn(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = forge_engine::native_gameplay::native_ui_font(&mut fonts);
    commands.spawn((Panel, Visibility::Hidden, GlobalZIndex(20), ScrollPosition::default(), Node { position_type: PositionType::Absolute, top: percent(5.0), left: percent(25.0), width: percent(50.0), max_height: percent(90.0), overflow: Overflow::scroll_y(), flex_direction: FlexDirection::Column, row_gap: px(3.0), padding: UiRect::all(px(14.0)), ..default() }, BackgroundColor(Color::srgba(0.025, 0.035, 0.043, 0.98))))
        .with_children(|panel| {
            panel.spawn((Text::new("Préférences joueur · F3 pour fermer\nTab ou flèches : choisir · Gauche/Droite : modifier · Entrée : valider"), TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() }, TextColor(Color::WHITE)));
            for row in 0..ROWS {
                panel.spawn((Button, Line(row), bevy::ui::prelude::AccessibleLabel::new(format!("Réglage {}", row + 1)), Node { min_height: px(30.0), padding: UiRect::all(px(4.0)), ..default() }, BackgroundColor(Color::srgb(0.09, 0.17, 0.19))))
                    .with_child((Text::new(""), TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() }, TextColor(Color::WHITE)));
            }
            panel.spawn((Status, Text::new(""), TextFont { font: font.clone(), font_size: FontSize::Px(16.0), ..default() }, TextColor(Color::WHITE)));
        });
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<Settings>,
    graphics: Option<Res<super::graphics::GraphicsUi>>,
    gameplay: Option<Res<forge_engine::native_gameplay::NativeGameplayUi>>,
    mut active: ResMut<LocalPlayerPreferences>,
    mut overlay: ResMut<forge_engine::player_controller::PlayerSettingsOverlay>,
    clicked: ClickedPreferenceLines,
) {
    if keys.just_pressed(KeyCode::F2) || state.open && keys.just_pressed(KeyCode::KeyG) {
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
        if *interaction == Interaction::Pressed {
            state.row = line.0;
            action = Some(1);
        }
    }
    if let Some(direction) = action {
        let row = state.row;
        state.change(row, direction);
        if row == 15 && state.status == "Préférences enregistrées." {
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
        &'static Children,
        &'static mut BackgroundColor,
        Option<&'static bevy::ui::prelude::AccessibleLabel>,
    ),
>;

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn render(
    mut commands: Commands,
    state: Res<Settings>,
    mut last_row: Local<Option<usize>>,
    mut panels: Query<(&mut Visibility, &mut ScrollPosition, &ComputedNode), With<Panel>>,
    mut lines: PreferenceLines,
    mut texts: Query<&mut Text, Without<Status>>,
    mut status: Query<&mut Text, (With<Status>, Without<Line>)>,
) {
    for (mut visibility, mut scroll, layout) in &mut panels {
        *visibility = if state.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if state.open && *last_row != Some(state.row) {
            let top = 54.0 + f32::from(u16::try_from(state.row).unwrap_or(0)) * 33.0;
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
    for (entity, line, children, mut color, accessible) in &mut lines {
        let value = state.label(line.0);
        if accessible.is_none_or(|label| label.0 != value) {
            commands
                .entity(entity)
                .insert(bevy::ui::prelude::AccessibleLabel::new(value.clone()));
        }
        *color = BackgroundColor(if line.0 == state.row {
            Color::srgb(0.20, 0.30, 0.30)
        } else {
            Color::srgb(0.09, 0.17, 0.19)
        });
        for child in children.iter() {
            if let Ok(mut text) = texts.get_mut(child)
                && text.0 != value
            {
                text.0.clone_from(&value);
            }
        }
    }
    for mut text in &mut status {
        text.0.clone_from(&state.status);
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
        assert_eq!(settings.status, "Préférences enregistrées.");
        let mut reopened = Settings::new(path.clone(), PlayerPreferences::default());
        assert_eq!(reopened.profile, SECOND);
        assert_eq!(reopened.draft.movement.forward, MovementKey::Z);
        assert_eq!(reopened.draft.audio.master, 73);
        let saved = std::fs::read(path.join("authoring.json")).unwrap();
        reopened.draft.movement.forward = reopened.draft.movement.left;
        reopened.change(15, 1);
        assert!(reopened.status.contains("touche différente"));
        assert_eq!(std::fs::read(path.join("authoring.json")).unwrap(), saved);
        reopened.change(16, 1);
        assert_eq!(reopened.draft, initial);
        reopened.change(15, 1);
        let restored = Settings::new(path, PlayerPreferences::default());
        assert_eq!(restored.draft, initial);
        assert_eq!(restored.document.profiles.len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }
}
