//! Suggestions can select only existing options. The result is a view, never an action.
use crate::{GameAction, GameSession, QuestStatus, TransferDirection, VillageGoal, VillageSource};
use forge_core::{CommandId, EntityId};

pub const VILLAGE_REPLY_TIMEOUT_MS: u32 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageIntent {
    Report,
    Warn,
    Reconcile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VillageSuggestion<'a> {
    Wording(&'a str),
    Intent(VillageIntent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VillageProposal<'a> {
    pub resident: EntityId,
    pub sequence: u64,
    pub cause: CommandId,
    pub latency_ms: u32,
    pub suggestion: VillageSuggestion<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyOrigin {
    Local,
    Protected,
    ApprovedWording,
    ApprovedIntent,
    Fallback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VillageReply {
    pub intent: VillageIntent,
    pub cause: CommandId,
    pub origin: ReplyOrigin,
    pub text: String,
}

fn approved_lines(
    source: VillageSource,
    direction: TransferDirection,
    goal: VillageGoal,
) -> Vec<(VillageIntent, &'static str)> {
    let report = match (source, direction) {
        (VillageSource::Direct, TransferDirection::Take) => {
            "J’ai vu quelqu’un prendre quelque chose dans le coffre."
        }
        (VillageSource::Direct, TransferDirection::Put) => {
            "J’ai vu quelqu’un déposer quelque chose dans le coffre."
        }
        (VillageSource::Rumour { .. }, TransferDirection::Take) => {
            "On m’a parlé d’un retrait dans le coffre."
        }
        (VillageSource::Rumour { .. }, TransferDirection::Put) => {
            "On m’a parlé d’un dépôt dans le coffre."
        }
    };
    let mut options = vec![(VillageIntent::Report, report)];
    match (goal, direction) {
        (VillageGoal::Guard, TransferDirection::Take) => {
            options.push((
                VillageIntent::Warn,
                "Demandez avant de vous servir dans le coffre.",
            ));
        }
        (VillageGoal::Mediate, TransferDirection::Put) => {
            options.push((
                VillageIntent::Reconcile,
                "Vérifions ensemble ce qu’il reste à rendre.",
            ));
        }
        _ => {}
    }
    options
}

impl crate::Villager {
    /// Author preview. No simulated sight line or inventory transaction is persisted.
    #[must_use]
    pub fn direct_reaction(&self, direction: TransferDirection) -> Option<&str> {
        if matches!(
            self.access(direction),
            crate::FactAccess::Secret | crate::FactAccess::Forbidden
        ) {
            return None;
        }
        if direction == TransferDirection::Take
            && let Some(line) = &self.protected_line
        {
            return Some(line);
        }
        approved_lines(VillageSource::Direct, direction, self.goal)
            .last()
            .map(|(_, line)| *line)
    }
}

impl GameSession {
    /// Disclose only the most recent speakable fact. A later secret does
    /// not change what an outsider can elicit about previous events.
    #[must_use]
    pub fn village_reply(
        &self,
        resident: EntityId,
        proposal: Option<VillageProposal<'_>>,
    ) -> Option<VillageReply> {
        let profile = self.document.village()?.residents.get(&resident)?;
        let fact = self
            .villager_memory(resident)
            .into_iter()
            .filter(|f| !f.secret)
            .max_by_key(|f| f.sequence)?;
        if fact.direction == TransferDirection::Take
            && fact.source == VillageSource::Direct
            && let Some(text) = &profile.protected_line
        {
            return Some(VillageReply {
                intent: VillageIntent::Report,
                cause: fact.cause,
                origin: ReplyOrigin::Protected,
                text: text.clone(),
            });
        }
        let options = approved_lines(fact.source, fact.direction, profile.goal);
        let mut selected = *options.last()?;
        let mut origin = ReplyOrigin::Local;
        if let Some(proposal) = proposal {
            origin = ReplyOrigin::Fallback;
            if proposal.resident == resident
                && proposal.sequence == self.state.sequence
                && proposal.cause == fact.cause
                && proposal.latency_ms <= VILLAGE_REPLY_TIMEOUT_MS
                && let Some(&option) =
                    options
                        .iter()
                        .find(|(intent, line)| match proposal.suggestion {
                            VillageSuggestion::Wording(text) => *line == text,
                            VillageSuggestion::Intent(choice) => *intent == choice,
                        })
            {
                selected = option;
                origin = match proposal.suggestion {
                    VillageSuggestion::Wording(_) => ReplyOrigin::ApprovedWording,
                    VillageSuggestion::Intent(_) => ReplyOrigin::ApprovedIntent,
                };
            }
        }
        Some(VillageReply {
            intent: selected.0,
            text: selected.1.into(),
            cause: fact.cause,
            origin,
        })
    }

    /// Bounded choices derived from the same authorized public fact as the reply.
    /// Protected responses are kept local and are not offered to a provider.
    #[must_use]
    pub fn village_choices(&self, resident: EntityId) -> Vec<VillageReply> {
        let Some(local) = self.village_reply(resident, None) else {
            return Vec::new();
        };
        if local.origin == ReplyOrigin::Protected {
            return Vec::new();
        }
        [
            VillageIntent::Report,
            VillageIntent::Warn,
            VillageIntent::Reconcile,
        ]
        .into_iter()
        .filter_map(|intent| {
            self.village_reply(
                resident,
                Some(VillageProposal {
                    resident,
                    sequence: self.state.sequence,
                    cause: local.cause,
                    latency_ms: 0,
                    suggestion: VillageSuggestion::Intent(intent),
                }),
            )
        })
        .filter(|reply| reply.origin == ReplyOrigin::ApprovedIntent)
        .collect()
    }

    /// Relate a potential prompt to a specific state, without changing progression.
    #[must_use]
    pub fn story_advice(&self, quest: EntityId) -> Option<StoryAdvice> {
        let status = self.quest_status_for(self.document.player, quest)?;
        let kind = match status {
            QuestStatus::Completed | QuestStatus::Failed => StoryAdviceKind::DoNotReopen,
            QuestStatus::Available | QuestStatus::Active => {
                let mut actions = self
                    .state
                    .receipts
                    .iter()
                    .rev()
                    .filter(|receipt| receipt.request.actor == self.document.player);
                let current = &actions.next()?.request.action;
                let previous = &actions.next()?.request.action;
                if let (
                    GameAction::ChooseDialogue {
                        speaker, choice, ..
                    },
                    GameAction::ChooseDialogue {
                        speaker: prior,
                        choice: repeated,
                        ..
                    },
                ) = (current, previous)
                    && speaker == prior
                    && choice == repeated
                {
                    StoryAdviceKind::RepeatedExchange
                } else if status == QuestStatus::Available && actions.next().is_some() {
                    StoryAdviceKind::OptionalHint
                } else {
                    return None;
                }
            }
        };
        Some(StoryAdvice {
            quest,
            sequence: self.state.sequence,
            kind,
        })
    }

    /// Acceptance only reveals editorial advice. Recheck the state even after a UI delay.
    #[must_use]
    pub fn review_story_advice(&self, advice: StoryAdvice, accept: bool) -> Option<&'static str> {
        if !accept || self.story_advice(advice.quest)? != advice {
            return None;
        }
        Some(match advice.kind {
            StoryAdviceKind::DoNotReopen => {
                "Cette quête a déjà une issue. Conserver ses conséquences."
            }
            StoryAdviceKind::RepeatedExchange => {
                "Ce choix vient de se répéter. Proposer une autre piste."
            }
            StoryAdviceKind::OptionalHint => {
                "Laisser un indice facultatif sans interrompre l’exploration."
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoryAdvice {
    pub quest: EntityId,
    pub sequence: u64,
    pub kind: StoryAdviceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoryAdviceKind {
    DoNotReopen,
    RepeatedExchange,
    OptionalHint,
}

impl crate::GameplayDocument {
    /// Isolated authoring rehearsal. Only the player is brought to the watched
    /// container. Resident positions, rights, stock, keys and sight range are
    /// unchanged. The author supplies the hypothetical line of sight.
    pub fn rehearse_village(
        &self,
        resident: EntityId,
        visible: bool,
    ) -> Result<GameSession, crate::GameplayError> {
        use crate::{ActionObservation, FactionWitnessObservation, GameRequest, GameplayError};
        let village = self
            .village()
            .filter(|v| v.residents.contains_key(&resident))
            .ok_or_else(|| GameplayError::MissingReference(resident.to_string()))?;
        let source = forge_core::canonical_json_sha256(self)
            .map_err(|error| GameplayError::InvalidDocument(error.to_string()))?;
        let mut game = GameSession::new(self.clone(), source)?;
        let position = game
            .state()
            .objects
            .get(&village.container)
            .ok_or_else(|| GameplayError::MissingReference(village.container.to_string()))?
            .position;
        game.observe_position(self.player, position)?;
        let observation = [FactionWitnessObservation {
            observer: resident,
            line_of_sight: visible,
        }];
        for direction in [
            TransferDirection::Take,
            TransferDirection::Put,
            TransferDirection::Take,
        ] {
            let sequence = game.state().sequence;
            game.execute_with_witnesses(
                &GameRequest {
                    command_id: CommandId::deterministic(format!(
                        "village/rehearsal/{source}/{sequence}"
                    )),
                    expected_sequence: sequence,
                    actor: self.player,
                    action: GameAction::TransferItem {
                        object: village.container,
                        item: village.resource,
                        quantity: 1,
                        direction,
                    },
                },
                ActionObservation {
                    line_of_sight: true,
                    ..Default::default()
                },
                &observation,
            )?;
        }
        Ok(game)
    }
}
