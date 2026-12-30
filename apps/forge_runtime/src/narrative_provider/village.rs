//! Prepare only public choices; revalidate each response against the live session.
use super::{Capability, Context, Request};
use forge_core::{CommandId, EntityId};
use forge_gameplay::{
    GameSession, ReplyOrigin, VILLAGE_REPLY_TIMEOUT_MS, VillageIntent, VillageProposal,
    VillageReply, VillageSuggestion,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Intent,
    Wording,
}

/// Bound to the current resident, fact, sequence and still-visible dialogue.
pub struct Pending {
    resident: EntityId,
    cause: CommandId,
    sequence: u64,
    mode: Mode,
    started: Instant,
    deadline: Instant,
}

/// No I/O. Return nothing for protected or unknown facts, stale context, or no choices.
#[must_use]
pub fn prepare(
    game: &GameSession,
    context: Context,
    id: CommandId,
    mode: Mode,
    language: &str,
    now: Instant,
) -> Option<(Pending, Request)> {
    if context.player != game.document().player || context.revision != game.state().sequence {
        return None;
    }
    let choices = game.village_choices(context.speaker);
    let first = choices.first()?;
    if choices.iter().any(|choice| choice.cause != first.cause) {
        return None;
    }
    let strings: Vec<_> = choices
        .iter()
        .map(|choice| match mode {
            Mode::Intent => match choice.intent {
                VillageIntent::Report => "report".to_owned(),
                VillageIntent::Warn => "warn".to_owned(),
                VillageIntent::Reconcile => "reconcile".to_owned(),
            },
            Mode::Wording => choice.text.clone(),
        })
        .collect();
    let authored_hint = serde_json::json!({"choices": strings}).to_string();
    let deadline = now.checked_add(Duration::from_millis(u64::from(VILLAGE_REPLY_TIMEOUT_MS)))?;
    let request = Request {
        id,
        context,
        capability: match mode {
            Mode::Intent => Capability::VillageIntent,
            Mode::Wording => Capability::VillageWording,
        },
        language: language.to_owned(),
        authored_hint,
        deadline,
    };
    Some((
        Pending {
            resident: context.speaker,
            cause: first.cause,
            sequence: game.state().sequence,
            mode,
            started: now,
            deadline,
        },
        request,
    ))
}

impl Pending {
    /// Call only after `Broker::poll` confirms the dialogue and presence still match.
    /// Failure means showing the local reply; no part of the save is mutated.
    #[must_use]
    pub fn accept(
        self,
        game: &GameSession,
        reply: &str,
        now: Instant,
    ) -> Option<(VillageReply, u32)> {
        if game.state().sequence != self.sequence || now >= self.deadline {
            return None;
        }
        let millis = u32::try_from(now.checked_duration_since(self.started)?.as_millis()).ok()?;
        let suggestion = match self.mode {
            Mode::Intent => VillageSuggestion::Intent(match reply {
                "report" => VillageIntent::Report,
                "warn" => VillageIntent::Warn,
                "reconcile" => VillageIntent::Reconcile,
                _ => return None,
            }),
            Mode::Wording => VillageSuggestion::Wording(reply),
        };
        let accepted = game.village_reply(
            self.resident,
            Some(VillageProposal {
                resident: self.resident,
                sequence: self.sequence,
                cause: self.cause,
                latency_ms: millis,
                suggestion,
            }),
        )?;
        match (self.mode, accepted.origin) {
            (Mode::Intent, ReplyOrigin::ApprovedIntent)
            | (Mode::Wording, ReplyOrigin::ApprovedWording) => Some((accepted, millis)),
            _ => None,
        }
    }
}
