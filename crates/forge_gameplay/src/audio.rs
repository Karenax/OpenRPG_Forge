//! Versioned, language-aware bindings. Only pinned catalogue identities can be resolved.
use crate::{GameplayDocument, GameplayError};
use forge_core::{AssetId, ContentHash, EntityId, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_SOUND_BINDINGS: usize = 256;
pub const MAX_ACTIVE_SOUND_LAYERS: usize = 8;
pub const MAX_SOUND_CLIP_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ZONE_SOUND_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundPin {
    pub asset_id: AssetId,
    pub sha256: ContentHash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SoundTarget {
    Cue { cue: EntityId },
    Dialogue { node: EntityId },
    Ambience { place: EntityId },
    Music { place: EntityId },
    Effect { object: EntityId },
}

impl SoundTarget {
    #[must_use]
    pub const fn is_voice(self) -> bool {
        matches!(self, Self::Cue { .. } | Self::Dialogue { .. })
    }

    #[must_use]
    pub const fn loops(self) -> bool {
        matches!(self, Self::Music { .. } | Self::Ambience { .. })
    }

    fn validate(self, doc: &GameplayDocument) -> bool {
        match self {
            Self::Cue { cue } => {
                doc.cinematics.as_ref().is_some_and(|library| {
                    library.sequences.iter().flat_map(|s| &s.cues).any(|c| {
                        c.id == cue && c.text.as_ref().is_some_and(|t| !t.trim().is_empty())
                    })
                })
            }
            Self::Dialogue { node } => doc
                .dialogues
                .iter()
                .flat_map(|d| &d.nodes)
                .any(|n| n.id == node && !n.text.trim().is_empty()),
            Self::Ambience { place } | Self::Music { place } => {
                doc.places.iter().any(|entry| entry.id == place)
            }
            Self::Effect { object } => doc.object(object).is_some(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundBinding {
    pub target: SoundTarget,
    /// Lowercase language tag. Non-verbal tracks use "und".
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<SoundPin>,
    /// Optional translation of a cue or dialogue. The original source always remains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub gain_percent: u8,
    pub range_m: f32,
    pub fade_ms: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneAudio {
    pub version: u32,
    pub fallback_language: String,
    pub bindings: Vec<SoundBinding>,
}

fn invalid(reason: &str) -> GameplayError {
    GameplayError::InvalidDocument(format!("audio: {reason}"))
}

#[must_use]
pub fn valid_sound_language(tag: &str) -> bool {
    let mut segments = tag.split('-');
    let language = segments.next().unwrap_or_default();
    (2..=3).contains(&language.len())
        && language.bytes().all(|c| c.is_ascii_lowercase())
        && tag.len() <= 24
        && segments.all(|part| {
            (2..=8).contains(&part.len())
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

impl ZoneAudio {
    pub(crate) fn validate(&self, doc: &GameplayDocument) -> Result<(), GameplayError> {
        if self.version != 1
            || self.bindings.is_empty()
            || self.bindings.len() > MAX_SOUND_BINDINGS
            || !valid_sound_language(&self.fallback_language)
            || self.fallback_language == "und"
        {
            return Err(invalid("version, language or binding count"));
        }
        let mut keys = BTreeSet::new();
        let mut pins = BTreeMap::new();
        for entry in &self.bindings {
            if !entry.target.validate(doc) || !keys.insert((entry.target, &entry.language)) {
                return Err(invalid("unresolved or repeated target and language"));
            }
            if entry.gain_percent > 100
                || !entry.range_m.is_finite()
                || !(0.1..=1000.0).contains(&entry.range_m)
                || entry.fade_ms > 15_000
            {
                return Err(invalid("gain, range or fade duration"));
            }
            if entry.target.is_voice() {
                if !valid_sound_language(&entry.language)
                    || entry.language == "und"
                    || entry.subtitle.as_ref().is_some_and(|text| {
                        text.trim().is_empty()
                            || text.len() > crate::MAX_CINEMATIC_TEXT_BYTES
                            || text.chars().any(|ch| ch.is_control() && ch != '\n')
                    })
                    || (entry.clip.is_none() && entry.subtitle.is_none())
                {
                    return Err(invalid(
                        "voice needs a language and a clip or translated subtitle",
                    ));
                }
            } else if entry.language != "und" || entry.clip.is_none() || entry.subtitle.is_some() {
                return Err(invalid("non-verbal tracks require an unlocalized clip"));
            }
            if let Some(pin) = entry.clip
                && (pin.asset_id.as_uuid().is_nil()
                    || pin.sha256 == ContentHash::from_bytes([0; 32])
                    || pins
                        .insert(pin.asset_id, pin.sha256)
                        .is_some_and(|prior| prior != pin.sha256))
            {
                return Err(invalid("invalid or conflicting audio revision"));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn binding(&self, target: SoundTarget, language: &str) -> Option<&SoundBinding> {
        let find = |tag: &str| {
            self.bindings
                .iter()
                .find(|entry| entry.target == target && entry.language.eq_ignore_ascii_case(tag))
        };
        if !target.is_voice() {
            return find("und");
        }
        find(language)
            .or_else(|| language.split_once('-').and_then(|(base, _)| find(base)))
            .or_else(|| find(&self.fallback_language))
    }
}

impl GameplayDocument {
    pub fn sound_pins(&self) -> impl Iterator<Item = SoundPin> + '_ {
        self.audio
            .iter()
            .flat_map(|library| &library.bindings)
            .filter_map(|entry| entry.clip)
    }

    pub fn with_audio(&self, audio: Option<ZoneAudio>) -> Result<Self, GameplayError> {
        self.validate()?;
        let mut candidate = self.clone();
        candidate.audio = audio;
        candidate.validate()?;
        Ok(candidate)
    }
}

/// Direction is the projection onto the listener's horizontal right axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoundLevel {
    pub gain: f32,
    pub pan: f32,
}

impl SoundBinding {
    #[must_use]
    pub fn spatial_level(&self, listener: Vec3, right: Vec3, source: Vec3) -> SoundLevel {
        let x = source.x - listener.x;
        let y = source.y - listener.y;
        let z = source.z - listener.z;
        let distance = (x * x + y * y + z * z).sqrt();
        if !distance.is_finite()
            || !self.range_m.is_finite()
            || self.range_m <= 0.0
            || distance >= self.range_m
        {
            return SoundLevel::default();
        }
        let norm = (x * x + z * z).sqrt() * (right.x * right.x + right.z * right.z).sqrt();
        let pan = if norm > f32::EPSILON
            && norm.is_finite()
            && !matches!(self.target, SoundTarget::Music { .. })
        {
            ((x * right.x + z * right.z) / norm).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        SoundLevel {
            gain: (1.0 - distance / self.range_m) * f32::from(self.gain_percent) / 100.0,
            pan,
        }
    }
}
