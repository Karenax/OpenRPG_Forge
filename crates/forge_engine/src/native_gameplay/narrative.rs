//! Presentation-only state for a bounded, optional village suggestion.
use bevy::prelude::Resource;
use forge_core::{
    CommandId, EntityId,
    player_preferences::{NarrativeMode, PlayerPreferences},
};
use forge_gameplay::{GameSession, ReplyOrigin, VillageIntent, VillageProposal, VillageSuggestion};

/// A candidate is never a gameplay command and is revalidated before display.
pub struct NarrativeCandidate {
    pub resident: EntityId,
    pub generation: u64,
    pub sequence: u64,
    pub cause: CommandId,
    pub mode: NarrativeMode,
    pub port: u16,
    pub model: String,
    pub language: String,
    pub text: String,
    pub latency_ms: u32,
}

/// Only residents currently visible in the open action panel are exposed.
#[derive(Resource, Default)]
pub struct NarrativeStage {
    pub resident: Option<EntityId>,
    pub generation: u64,
    pub candidate: Option<NarrativeCandidate>,
    pub status: NarrativeStatus,
    /// Incremented only by an explicit action in the open dialogue panel.
    pub request_serial: u64,
    pub requested: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NarrativeStatus {
    #[default]
    Local,
    Pending,
    Fallback,
    Assisted,
}

impl NarrativeStage {
    pub(super) fn project(
        &mut self,
        visible: Option<EntityId>,
        game: &GameSession,
        preferences: &PlayerPreferences,
        dialogues: &mut [(EntityId, String)],
    ) {
        if self.resident != visible {
            self.resident = visible;
            self.generation = self.generation.wrapping_add(1);
            self.candidate = None;
            self.status = NarrativeStatus::Local;
            self.requested = false;
        }
        if visible.is_none() {
            self.status = NarrativeStatus::Local;
            return;
        }
        if preferences.narrative.mode == NarrativeMode::Local {
            self.candidate = None;
            self.status = NarrativeStatus::Local;
            return;
        }
        if preferences.narrative.local_port.is_none() || preferences.narrative.model.is_empty() {
            self.candidate = None;
            self.status = NarrativeStatus::Fallback;
            return;
        }
        if self.candidate.as_ref().is_some_and(|candidate| {
            Some(candidate.resident) != visible
                || candidate.generation != self.generation
                || candidate.sequence != game.state().sequence
                || preferences.narrative.mode != candidate.mode
                || preferences.narrative.local_port != Some(candidate.port)
                || preferences.narrative.model != candidate.model
                || preferences.audio.language != candidate.language
        }) {
            self.candidate = None;
            self.status = NarrativeStatus::Local;
            return;
        }
        let Some(candidate) = self.candidate.as_ref() else {
            return;
        };
        let suggestion = match candidate.mode {
            NarrativeMode::Local => return,
            NarrativeMode::Intent => VillageSuggestion::Intent(match candidate.text.as_str() {
                "report" => VillageIntent::Report,
                "warn" => VillageIntent::Warn,
                "reconcile" => VillageIntent::Reconcile,
                _ => {
                    self.status = NarrativeStatus::Fallback;
                    return;
                }
            }),
            NarrativeMode::Wording => VillageSuggestion::Wording(&candidate.text),
        };
        let Some(accepted) = game.village_reply(
            candidate.resident,
            Some(VillageProposal {
                resident: candidate.resident,
                sequence: candidate.sequence,
                cause: candidate.cause,
                latency_ms: candidate.latency_ms,
                suggestion,
            }),
        ) else {
            self.status = NarrativeStatus::Fallback;
            return;
        };
        if !matches!(
            (candidate.mode, accepted.origin),
            (NarrativeMode::Intent, ReplyOrigin::ApprovedIntent)
                | (NarrativeMode::Wording, ReplyOrigin::ApprovedWording)
        ) {
            self.status = NarrativeStatus::Fallback;
            return;
        }
        let Some(local) = game.village_reply(candidate.resident, None) else {
            self.status = NarrativeStatus::Fallback;
            return;
        };
        let Some(actor) = game.document().actor(candidate.resident) else {
            self.status = NarrativeStatus::Fallback;
            return;
        };
        let (old, new) = if preferences.show_speaker {
            (
                format!("{} : {}\n", actor.name, local.text),
                format!("{} : {}\n", actor.name, accepted.text),
            )
        } else {
            (format!("{}\n", local.text), format!("{}\n", accepted.text))
        };
        if let Some((_, text)) = dialogues
            .iter_mut()
            .find(|(id, _)| *id == candidate.resident)
            && text.starts_with(&old)
        {
            text.replace_range(..old.len(), &new);
            self.status = NarrativeStatus::Assisted;
        } else {
            self.status = NarrativeStatus::Fallback;
        }
    }
}
