//! A witnessed assault can motivate pursuit, never grant sight through an obstacle.
use crate::{ActorRole, GameSession, GameplayEvent};
use forge_core::{CommandId, EntityId, Vec3};
use std::time::Duration;

/// Request for an adapter visibility check. The position is not a movement order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PursuitCandidate {
    pub subject: EntityId,
    pub position: Vec3,
    pub range_m: f32,
    pub memory_ms: u32,
    pub cause: CommandId,
}

impl GameSession {
    /// Prefer the last directly witnessed aggressor still eligible for pursuit.
    /// A shared faction or a negative baseline alone never supplies a target.
    #[must_use]
    pub fn pursuit_candidate(&self, observer: EntityId) -> Option<PursuitCandidate> {
        let groups = self.document.factions.as_ref()?;
        if groups.pursuit.is_empty() {
            return None;
        }
        let group = groups.actor_faction(observer)?;
        let policy = groups.pursuit.get(&group.id)?;
        let witness = self.state.actors.get(&observer)?;
        if !witness.active
            || witness.vitality == 0
            || self.document.actor(observer)?.role == ActorRole::Player
        {
            return None;
        }
        let opinions = self.state.factions.as_ref()?.opinions.get(&observer)?;
        self.state.receipts.iter().rev().find_map(|receipt| {
            let subject = receipt.request.actor;
            if opinions.get(&subject)? > &policy.hostility_at_or_below {
                return None;
            }
            let aggressor = self.state.actors.get(&subject)?;
            if !aggressor.active
                || aggressor.vitality == 0
                || !receipt.events.iter().any(|event| {
                    matches!(event, GameplayEvent::FactionReaction { change }
                    if change.observer == observer && change.subject == subject
                        && change.cause == receipt.request.command_id)
                })
            {
                return None;
            }
            Some(PursuitCandidate {
                subject,
                position: aggressor.position,
                range_m: group.perception_range_m,
                memory_ms: policy.memory_ms,
                cause: receipt.request.command_id,
            })
        })
    }
}

/// Short-lived motion intent. On re-entry to a zone or loading a saved game,
/// the persistent opinion survives, but a fresh sighting is mandatory.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PursuitMemory {
    last_seen: Option<(EntityId, Vec3, Duration)>,
}

impl PursuitMemory {
    /// Time left on the last direct sighting, without refreshing it.
    #[must_use]
    pub fn remaining(&self) -> Option<Duration> {
        self.last_seen.map(|(_, _, remaining)| remaining)
    }

    /// `visible` requires both a positive physical line of sight and in-range distance.
    /// The caller supplies simulation time, never elapsed wall-clock time.
    pub fn update(
        &mut self,
        candidate: Option<PursuitCandidate>,
        visible: bool,
        delta: Duration,
    ) -> Option<Vec3> {
        let Some(candidate) = candidate else {
            self.last_seen = None;
            return None;
        };
        if visible && candidate.position.is_finite() {
            self.last_seen = Some((
                candidate.subject,
                candidate.position,
                Duration::from_millis(u64::from(candidate.memory_ms)),
            ));
            return Some(candidate.position);
        }
        let (subject, position, remaining) = self.last_seen.take()?;
        if subject != candidate.subject || remaining <= delta {
            return None;
        }
        self.last_seen = Some((subject, position, remaining.saturating_sub(delta)));
        Some(position)
    }
}
