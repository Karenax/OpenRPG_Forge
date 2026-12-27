//! Playback mutations. Control and camera state are derived views.
use crate::cinematics::{CinematicEndReason, CinematicPlayback, CinematicPresentation};
use crate::{GameRequest, GameSession, GameState, GameplayError, GameplayEvent};
use forge_core::EntityId;

fn refused(reason: &str) -> GameplayError {
    GameplayError::ActionRefused(format!("cinematic: {reason}"))
}

impl GameSession {
    pub fn cinematic_presentation(&self) -> Result<Option<CinematicPresentation>, GameplayError> {
        let Some(playback) = &self.state.cinematic else {
            return Ok(None);
        };
        let definition = self
            .document
            .cinematic_definition(playback.sequence)
            .ok_or_else(|| refused("sequence definition is absent"))?;
        let now = self
            .state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("simulation clock is absent"))?
            .elapsed_ns;
        definition.presentation_at(playback, now)
    }

    #[must_use]
    pub fn cinematic_controls_player(&self) -> bool {
        self.state.cinematic.is_some()
    }

    pub(crate) fn apply_start_cinematic(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        sequence: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if request.actor != self.document.player {
            return Err(refused("only the player starts a presentation"));
        }
        if state.pending_finale.is_some() {
            return Err(refused(
                "resolve the previous ending before another sequence",
            ));
        }
        if state.cinematic.is_some() {
            return Err(refused("another sequence is already playing"));
        }
        let definition = self
            .document
            .cinematic_definition(sequence)
            .ok_or_else(|| refused("sequence definition is absent"))?;
        let now = state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("simulation clock is absent"))?
            .elapsed_ns;
        let playback = CinematicPlayback {
            sequence,
            cause: request.command_id,
            started_at_ns: now,
        };
        if definition.presentation_at(&playback, now)?.is_none() {
            return Err(refused("sequence has no presentation"));
        }
        state.cinematic = Some(playback.clone());
        Ok(vec![GameplayEvent::CinematicStarted { playback }])
    }

    pub(crate) fn apply_stop_cinematic(
        &self,
        state: &mut GameState,
        actor: EntityId,
        reason: CinematicEndReason,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if actor != self.document.player {
            return Err(refused("only the player stops a presentation"));
        }
        let ended = end_cinematic(&self.document, state, reason)?
            .ok_or_else(|| refused("no sequence is playing"))?;
        Ok(vec![ended])
    }

    pub(crate) fn advance_cinematic(
        &self,
        state: &mut GameState,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        let Some(playback) = &state.cinematic else {
            return Ok(vec![]);
        };
        let now = state
            .simulation
            .as_ref()
            .ok_or_else(|| refused("simulation clock is absent"))?
            .elapsed_ns;
        let alive = state
            .actors
            .get(&self.document.player)
            .is_some_and(|actor| actor.active && actor.vitality > 0);
        let reason = if !alive {
            if self.document.finale_for(playback).is_some() {
                state.interrupted_finales.insert(playback.cause, state.tick);
            }
            Some(CinematicEndReason::Interrupted)
        } else if let Some(definition) = self.document.cinematic_definition(playback.sequence) {
            if definition.presentation_at(playback, now)?.is_none() {
                Some(CinematicEndReason::Finished)
            } else {
                None
            }
        } else {
            Some(CinematicEndReason::Failed)
        };
        if let Some(reason) = reason {
            return Ok(end_cinematic(&self.document, state, reason)?
                .into_iter()
                .collect());
        }
        Ok(vec![])
    }
}

fn end_cinematic(
    document: &crate::GameplayDocument,
    state: &mut GameState,
    reason: CinematicEndReason,
) -> Result<Option<GameplayEvent>, GameplayError> {
    let now = state
        .simulation
        .as_ref()
        .ok_or_else(|| refused("simulation clock is absent"))?
        .elapsed_ns;
    let Some(playback) = state.cinematic.take() else {
        return Ok(None);
    };
    if matches!(
        reason,
        CinematicEndReason::Finished | CinematicEndReason::Skipped
    ) {
        state.pending_finale = document.finale_for(&playback);
    }
    Ok(Some(GameplayEvent::CinematicEnded {
        sequence: playback.sequence,
        cause: playback.cause,
        reason,
        elapsed_ns: now,
    }))
}

impl crate::GameplayDocument {
    #[must_use]
    pub fn is_cinematic_script(&self, script: EntityId) -> bool {
        self.cinematics.as_ref().is_some_and(|definitions| {
            definitions
                .sequences
                .iter()
                .any(|sequence| sequence.finish_script == Some(script))
        })
    }

    pub(crate) fn finale_for(
        &self,
        playback: &CinematicPlayback,
    ) -> Option<crate::CinematicFinale> {
        Some(crate::CinematicFinale {
            sequence: playback.sequence,
            cause: playback.cause,
            script: self
                .cinematic_definition(playback.sequence)?
                .finish_script?,
        })
    }
}

impl crate::CinematicFinale {
    #[must_use]
    pub fn command_id(self) -> forge_core::CommandId {
        forge_core::CommandId::deterministic(format!(
            "cinematic-finale/{}/{}",
            self.sequence, self.cause
        ))
    }
}

impl GameSession {
    /// Finish or skip releases the camera even if a script cannot currently run.
    /// The pending action is saved and can be retried through the ordinary command bus.
    pub(crate) fn commit_with_finale(&mut self, next: GameState) {
        let changed = next.pending_finale != self.state.pending_finale;
        self.state = next;
        let Some(pending) = self.state.pending_finale.filter(|_| changed) else {
            return;
        };
        let request = GameRequest {
            command_id: pending.command_id(),
            expected_sequence: self.state.sequence,
            actor: self.document.player,
            action: crate::GameAction::RunScript {
                script: pending.script,
            },
        };
        // Same actor, permission checks, event budget and receipt ledger as manual scripts.
        // On refusal the pending entry remains the visible retry action. No side effects
        // of a failed script are committed, and no retry is attempted on subsequent ticks.
        self.finale_error = self
            .execute(
                &request,
                crate::ActionObservation {
                    line_of_sight: true,
                    ..crate::ActionObservation::default()
                },
            )
            .err();
    }

    /// The retry action itself is persistent. Low-level diagnostics stay session local.
    #[must_use]
    pub fn pending_finale_error(&self) -> Option<&GameplayError> {
        self.state.pending_finale.and(self.finale_error.as_ref())
    }

    pub(crate) fn apply_script_or_finale(
        &self,
        state: &mut GameState,
        request: &GameRequest,
        script: EntityId,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        if self.document.is_cinematic_script(script) {
            if request.actor != self.document.player
                || state
                    .pending_finale
                    .is_none_or(|pending| pending.script != script)
            {
                return Err(refused("this script requires a pending sequence ending"));
            }
            state.pending_finale = None;
        }
        self.apply_script(state, request, script)
    }

    /// The script is a separate authoritative receipt. Only the adapter that has just
    /// accepted a fresh termination should project its events into the current frame.
    #[must_use]
    pub fn finale_events(&self, events: &[GameplayEvent]) -> &[GameplayEvent] {
        let Some(last) = self.state.receipts.last() else {
            return &[];
        };
        for event in events {
            if let GameplayEvent::CinematicEnded {
                sequence,
                cause,
                reason: CinematicEndReason::Finished | CinematicEndReason::Skipped,
                ..
            } = event
                && let crate::GameAction::RunScript { script } = last.request.action
            {
                let pending = crate::CinematicFinale {
                    sequence: *sequence,
                    cause: *cause,
                    script,
                };
                if last.request.command_id == pending.command_id() {
                    return &last.events;
                }
            }
        }
        &[]
    }
}
