//! Authored candidates are promoted only by the caller's normal command bus.
use crate::{
    Condition, DialogueDefinition, GameplayDocument, GameplayError, NarrativeDefinition,
    ObjectKind, QuestFlow,
};

impl GameplayDocument {
    /// Retarget quest conditions in this area only. Other references and both doors remain intact.
    pub fn with_quest_door_retargeted(
        &self,
        from: forge_core::EntityId,
        to: forge_core::EntityId,
    ) -> Result<Self, GameplayError> {
        fn retarget(
            condition: &mut Condition,
            from: forge_core::EntityId,
            to: forge_core::EntityId,
        ) -> usize {
            match condition {
                Condition::ObjectDestroyed { object } if *object == from => {
                    *object = to;
                    1
                }
                Condition::All { conditions } | Condition::Any { conditions } => conditions
                    .iter_mut()
                    .map(|condition| retarget(condition, from, to))
                    .sum(),
                _ => 0,
            }
        }
        self.validate()?;
        if from == to {
            return Err(GameplayError::InvalidDocument(
                "Choose a different door".into(),
            ));
        }
        let is_door = |id| {
            self.objects
                .iter()
                .any(|object| object.id == id && matches!(object.kind, ObjectKind::Door { .. }))
        };
        if !is_door(from) || !is_door(to) {
            return Err(GameplayError::MissingReference(
                "Both objects must be doors".into(),
            ));
        }
        if !self
            .objects
            .iter()
            .any(|object| object.id == to && object.physics.break_energy_j.is_some())
        {
            return Err(GameplayError::InvalidDocument(
                "The destination door must be destructible".into(),
            ));
        }
        let mut candidate = self.clone();
        let mut count = 0;
        if let Some(narrative) = candidate.narrative.as_mut() {
            for quest in &mut narrative.quests {
                for solution in &mut quest.solutions {
                    count += retarget(&mut solution.condition, from, to);
                }
                if let Some(condition) = &mut quest.failure_condition {
                    count += retarget(condition, from, to);
                }
            }
        }
        if count == 0 {
            return Err(GameplayError::MissingReference(
                "No quest condition refers to this door".into(),
            ));
        }
        candidate.validate()?;
        Ok(candidate)
    }

    pub fn with_narrative_definition(
        &self,
        narrative: Option<NarrativeDefinition>,
    ) -> Result<Self, GameplayError> {
        self.validate()?;
        let mut candidate = self.clone();
        candidate.narrative = narrative;
        if candidate.narrative.is_some() && candidate.creator.is_none() {
            let configuration = candidate.creator_configuration();
            candidate.creator = Some(configuration);
            candidate.version = crate::GAMEPLAY_CREATOR_VERSION;
        }
        candidate.validate()?;
        Ok(candidate)
    }

    pub fn with_dialogue_definition(
        &self,
        dialogue: DialogueDefinition,
    ) -> Result<Self, GameplayError> {
        self.validate()?;
        let mut candidate = self.clone();
        if let Some(previous) = candidate
            .dialogues
            .iter_mut()
            .find(|entry| entry.id == dialogue.id)
        {
            *previous = dialogue;
        } else {
            candidate.dialogues.push(dialogue);
        }
        candidate.validate()?;
        Ok(candidate)
    }

    pub fn with_quest_flow(&self, flow: QuestFlow) -> Result<Self, GameplayError> {
        let mut narrative = self.narrative.clone().unwrap_or(NarrativeDefinition {
            version: 1,
            variables: vec![],
            quests: vec![],
        });
        if let Some(previous) = narrative
            .quests
            .iter_mut()
            .find(|entry| entry.quest == flow.quest)
        {
            *previous = flow;
        } else {
            narrative.quests.push(flow);
        }
        self.with_narrative_definition(Some(narrative))
    }

    /// Explicit previewable adoption: pin existing turn-ins to one chosen solution.
    pub fn with_quest_flow_and_legacy_solution(
        &self,
        flow: QuestFlow,
        legacy_solution: forge_core::EntityId,
    ) -> Result<Self, GameplayError> {
        self.validate()?;
        if !flow
            .solutions
            .iter()
            .any(|solution| solution.id == legacy_solution)
        {
            return Err(GameplayError::MissingReference(format!(
                "legacy solution {legacy_solution}"
            )));
        }
        let quest = flow.quest;
        let mut candidate = self.clone();
        let mut narrative = candidate.narrative.take().unwrap_or(NarrativeDefinition {
            version: 1,
            variables: vec![],
            quests: vec![],
        });
        if let Some(previous) = narrative
            .quests
            .iter_mut()
            .find(|entry| entry.quest == quest)
        {
            *previous = flow;
        } else {
            narrative.quests.push(flow);
        }
        candidate.narrative = Some(narrative);
        for effect in candidate
            .dialogues
            .iter_mut()
            .flat_map(|dialogue| &mut dialogue.nodes)
            .flat_map(|node| &mut node.choices)
            .flat_map(|choice| &mut choice.effects)
        {
            if matches!(effect,crate::DialogueEffect::CompleteQuest {quest:id} if *id==quest) {
                *effect = crate::DialogueEffect::CompleteQuestSolution {
                    quest,
                    solution: legacy_solution,
                };
            }
        }
        if candidate.creator.is_none() {
            candidate.creator = Some(candidate.creator_configuration());
            candidate.version = crate::GAMEPLAY_CREATOR_VERSION;
        }
        candidate.validate()?;
        Ok(candidate)
    }
}
