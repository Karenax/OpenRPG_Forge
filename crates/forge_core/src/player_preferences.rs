//! Local player preferences, independent of the renderer and authored game data.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_PROFILES: usize = 8;
pub const INITIAL_PROFILE: &str = "Profil initial";

/// Physical keys admitted for movement. Menu and recovery keys are deliberately absent.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementKey {
    A,
    D,
    Q,
    S,
    W,
    Z,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementBindings {
    pub right: MovementKey,
    pub left: MovementKey,
    pub forward: MovementKey,
    pub backward: MovementKey,
}

impl Default for MovementBindings {
    fn default() -> Self {
        Self {
            right: MovementKey::D,
            left: MovementKey::A,
            forward: MovementKey::W,
            backward: MovementKey::S,
        }
    }
}

impl MovementBindings {
    pub fn validate(self) -> Result<(), String> {
        if [self.right, self.left, self.forward, self.backward]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .len()
            != 4
        {
            return Err("Chaque déplacement doit avoir une touche différente.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPreferences {
    pub language: String,
    pub master: u8,
    pub voice: u8,
    pub music: u8,
    pub effects: u8,
}

impl Default for AudioPreferences {
    fn default() -> Self {
        Self {
            language: "fr".into(),
            master: 100,
            voice: 100,
            music: 100,
            effects: 100,
        }
    }
}

impl AudioPreferences {
    pub fn validate(&self) -> Result<(), String> {
        let mut segments = self.language.split('-');
        let first = segments.next().unwrap_or_default();
        if !(2..=3).contains(&first.len())
            || !first.bytes().all(|byte| byte.is_ascii_lowercase())
            || self.language.len() > 24
            || !segments.all(|part| {
                (2..=8).contains(&part.len())
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
        {
            return Err("Langue audio invalide.".into());
        }
        if [self.master, self.voice, self.music, self.effects]
            .into_iter()
            .any(|value| value > 100)
        {
            return Err("Les volumes doivent rester compris entre 0 et 100 %.".into());
        }
        Ok(())
    }
}

/// Explicit local consent. Old profiles have no service and use local replies.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrativeMode {
    #[default]
    Local,
    Intent,
    Wording,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NarrativePreferences {
    pub mode: NarrativeMode,
    /// Port on literal IPv4 loopback; never a Studio credential or destination.
    pub local_port: Option<u16>,
    /// Explicit local model identity. Empty means the service is not configured.
    pub model: String,
}

impl NarrativePreferences {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.local_port == Some(0) {
            return Err("Le port du service local doit être compris entre 1 et 65 535.".into());
        }
        if self.model.len() > 128
            || !self
                .model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b':' | b'.' | b'_' | b'-'))
        {
            return Err(
                "Le nom du modèle local contient des caractères non pris en charge.".into(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerPreferences {
    pub subtitles: bool,
    pub show_speaker: bool,
    /// Percent of the original game text size.
    pub text_scale_percent: u16,
    /// Percent of the original camera look sensitivity.
    pub sensitivity_percent: u16,
    pub reduce_motion: bool,
    pub movement: MovementBindings,
    #[serde(default)]
    pub audio: AudioPreferences,
    #[serde(default, skip_serializing_if = "NarrativePreferences::is_default")]
    pub narrative: NarrativePreferences,
}

impl Default for PlayerPreferences {
    fn default() -> Self {
        Self {
            subtitles: true,
            show_speaker: true,
            text_scale_percent: 100,
            sensitivity_percent: 100,
            reduce_motion: false,
            movement: MovementBindings::default(),
            audio: AudioPreferences::default(),
            narrative: NarrativePreferences::default(),
        }
    }
}

impl PlayerPreferences {
    pub fn validate(&self) -> Result<(), String> {
        if !(100..=200).contains(&self.text_scale_percent) {
            return Err("La taille du texte doit être comprise entre 100 et 200 %.".into());
        }
        if !(25..=400).contains(&self.sensitivity_percent) {
            return Err("La sensibilité doit être comprise entre 25 et 400 %.".into());
        }
        self.movement.validate()?;
        self.audio.validate()?;
        self.narrative.validate()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerProfile {
    pub name: String,
    pub preferences: PlayerPreferences,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerPreferenceDocument {
    pub schema_version: u32,
    pub active: String,
    pub profiles: Vec<PlayerProfile>,
    #[serde(default)]
    pub initial: PlayerPreferences,
}

impl Default for PlayerPreferenceDocument {
    fn default() -> Self {
        Self {
            schema_version: 1,
            active: INITIAL_PROFILE.into(),
            initial: PlayerPreferences::default(),
            profiles: vec![PlayerProfile {
                name: INITIAL_PROFILE.into(),
                preferences: PlayerPreferences::default(),
            }],
        }
    }
}

impl PlayerPreferenceDocument {
    pub fn validate(&self) -> Result<(), String> {
        self.initial.validate()?;
        if self.schema_version != 1
            || self.profiles.is_empty()
            || self.profiles.len() > MAX_PROFILES
        {
            return Err("Version ou nombre de profils joueur invalide.".into());
        }
        let mut names = BTreeSet::new();
        for profile in &self.profiles {
            if profile.name.is_empty()
                || profile.name.len() > 80
                || profile.name.trim() != profile.name
                || profile.name.chars().any(char::is_control)
                || !names.insert(&profile.name)
            {
                return Err("Nom de profil joueur invalide ou déjà utilisé.".into());
            }
            profile.preferences.validate()?;
        }
        if !names.contains(&self.active) {
            return Err("Profil joueur actif introuvable.".into());
        }
        Ok(())
    }

    pub fn active_preferences(&self) -> Result<&PlayerPreferences, String> {
        self.validate()?;
        self.profiles
            .iter()
            .find(|profile| profile.name == self.active)
            .map(|profile| &profile.preferences)
            .ok_or_else(|| "Profil joueur actif introuvable.".into())
    }

    pub fn reset(&mut self, name: &str) -> Result<(), String> {
        self.validate()?;
        let profile = self
            .profiles
            .iter_mut()
            .find(|profile| profile.name == name)
            .ok_or("Profil joueur introuvable.")?;
        profile.preferences = self.initial.clone();
        Ok(())
    }
}

/// The caller supplies the authorized per-game directory and creates it when saving.
#[cfg(not(target_arch = "wasm32"))]
pub mod storage {
    use super::PlayerPreferenceDocument;
    use crate::{ContentHash, document_store::DocumentStore};
    use std::path::Path;

    pub fn read(
        directory: &Path,
    ) -> Result<(PlayerPreferenceDocument, Option<ContentHash>), String> {
        if !directory.exists() {
            return Ok((PlayerPreferenceDocument::default(), None));
        }
        let store = DocumentStore::open(directory).map_err(|e| e.to_string())?;
        let Some(document) = store.load().map_err(|e| e.to_string())? else {
            return Ok((PlayerPreferenceDocument::default(), None));
        };
        if document.bytes.len() > 65_536 {
            return Err("Préférences joueur trop volumineuses.".into());
        }
        let preferences: PlayerPreferenceDocument = serde_json::from_slice(&document.bytes)
            .map_err(|_| "Préférences joueur illisibles.".to_owned())?;
        preferences.validate()?;
        Ok((preferences, Some(document.hash)))
    }

    pub fn save(
        directory: &Path,
        expected: Option<ContentHash>,
        preferences: &PlayerPreferenceDocument,
    ) -> Result<(), String> {
        preferences.validate()?;
        let bytes = serde_json::to_vec_pretty(preferences).map_err(|e| e.to_string())?;
        if bytes.len() > 65_536 {
            return Err("Préférences joueur trop volumineuses.".into());
        }
        let store = DocumentStore::open(directory).map_err(|e| e.to_string())?;
        store.save(expected, &bytes).map_err(|e| e.to_string())?;
        Ok(())
    }
}
