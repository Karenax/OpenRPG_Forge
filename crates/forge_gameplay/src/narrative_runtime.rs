//! Narrative transitions share the action transaction; no reward can commit alone.
use crate::{
    DialogueEffect, GameSession, GameState, GameplayDocument, GameplayError, GameplayEvent,
    NarrativeState, QuestFlow, QuestScope, QuestSolution, QuestStatus,
};
use forge_core::EntityId;

fn refused(message: &str) -> GameplayError {
    GameplayError::ActionRefused(message.into())
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestJournalEntry {
    pub quest: EntityId,
    pub name: String,
    pub status: QuestStatus,
    pub text: String,
    pub solution: Option<EntityId>,
}

impl GameplayDocument {
    #[must_use]
    pub fn quest_flow(&self, quest: EntityId) -> Option<&QuestFlow> {
        self.narrative.as_ref()?.quest(quest)
    }

    #[must_use]
    pub fn quest_solution(&self, quest: EntityId, solution: EntityId) -> Option<&QuestSolution> {
        self.quest_flow(quest)?
            .solutions
            .iter()
            .find(|entry| entry.id == solution)
    }

    /// Group is the historical default for documents or quests without a flow.
    #[must_use]
    pub fn quest_scope(&self, quest: EntityId) -> QuestScope {
        self.narrative
            .as_ref()
            .map_or(QuestScope::Group, |narrative| narrative.quest_scope(quest))
    }
}

impl GameSession {
    /// Party-wide quests keep using `GameState::quests`. Personal quests live in
    /// `NarrativeState`, so an absent entry means the player has not started it.
    #[must_use]
    pub fn quest_status_for(&self, actor: EntityId, quest: EntityId) -> Option<QuestStatus> {
        self.quest_status_for_state(&self.state, actor, quest)
    }

    #[must_use]
    pub fn quest_solution_for(&self, actor: EntityId, quest: EntityId) -> Option<EntityId> {
        self.quest_solution_for_state(&self.state, actor, quest)
    }

    pub(crate) fn quest_status_for_state(
        &self,
        state: &GameState,
        actor: EntityId,
        quest: EntityId,
    ) -> Option<QuestStatus> {
        if self.document.quest_scope(quest) == QuestScope::Group {
            return state.quests.get(&quest).copied();
        }
        if !state.actors.contains_key(&actor) {
            return None;
        }
        let narrative = state.narrative.as_ref()?;
        Some(
            narrative
                .personal_quest(actor, quest)
                .map_or(QuestStatus::Available, |entry| entry.status),
        )
    }

    #[must_use]
    pub(crate) fn quest_status_matches_for_state(
        &self,
        state: &GameState,
        actor: EntityId,
        quest: EntityId,
        status: QuestStatus,
    ) -> bool {
        self.quest_status_for_state(state, actor, quest) == Some(status)
    }

    pub(crate) fn quest_solution_for_state(
        &self,
        state: &GameState,
        actor: EntityId,
        quest: EntityId,
    ) -> Option<EntityId> {
        let narrative = state.narrative.as_ref()?;
        if self.document.quest_scope(quest) == QuestScope::Group {
            return narrative.quest_solutions.get(&quest).copied();
        }
        narrative.personal_quest(actor, quest)?.solution
    }

    /// The single write path for accept, fail and complete transitions.
    pub(crate) fn set_quest_status_for_state(
        &self,
        state: &mut GameState,
        actor: EntityId,
        quest: EntityId,
        status: QuestStatus,
    ) -> Result<(), GameplayError> {
        if self.document.quest_scope(quest) == QuestScope::Group {
            state.quests.insert(quest, status);
            return Ok(());
        }
        if !state.actors.contains_key(&actor) {
            return Err(refused("quest actor is absent"));
        }
        state
            .narrative
            .as_mut()
            .ok_or_else(|| refused("narrative state is absent"))?
            .personal_quest_or_insert(actor, quest)
            .status = status;
        Ok(())
    }

    pub(crate) fn apply_narrative_effect(
        &self,
        state: &mut GameState,
        actor: EntityId,
        speaker: EntityId,
        effect: &DialogueEffect,
    ) -> Result<Vec<GameplayEvent>, GameplayError> {
        match effect {
            DialogueEffect::SetVariable { variable, value } => {
                let current = state
                    .narrative
                    .as_mut()
                    .and_then(|narrative| narrative.variables.get_mut(variable))
                    .ok_or_else(|| refused("narrative variable is absent"))?;
                if !current.same_type(value) {
                    return Err(refused("narrative variable type cannot change"));
                }
                current.clone_from(value);
                Ok(vec![GameplayEvent::VariableChanged {
                    variable: *variable,
                    value: value.clone(),
                }])
            }
            DialogueEffect::CompleteQuestSolution { quest, solution } => {
                self.complete_quest_solution(state, actor, speaker, *quest, *solution)?;
                Ok(vec![GameplayEvent::QuestChanged {
                    quest: *quest,
                    status: QuestStatus::Completed,
                }])
            }
            DialogueEffect::FailQuest { quest } => {
                let flow = self
                    .document
                    .quest_flow(*quest)
                    .ok_or_else(|| refused("quest has no authored failure"))?;
                self.require_active_quest(state, actor, speaker, *quest)?;
                if !flow
                    .failure_condition
                    .as_ref()
                    .is_some_and(|condition| self.condition_for_state(state, actor, condition))
                {
                    return Err(refused("quest failure condition is not satisfied"));
                }
                self.set_quest_status_for_state(state, actor, *quest, QuestStatus::Failed)?;
                Ok(vec![GameplayEvent::QuestChanged {
                    quest: *quest,
                    status: QuestStatus::Failed,
                }])
            }
            _ => Err(refused("effect is not a narrative transition")),
        }
    }

    fn require_active_quest(
        &self,
        state: &GameState,
        actor: EntityId,
        speaker: EntityId,
        quest: EntityId,
    ) -> Result<(), GameplayError> {
        if self
            .document
            .quest(quest)
            .is_none_or(|definition| definition.giver != speaker)
            || !self.quest_status_matches_for_state(state, actor, quest, QuestStatus::Active)
        {
            return Err(refused("quest is not active for this speaker"));
        }
        Ok(())
    }

    fn complete_quest_solution(
        &self,
        state: &mut GameState,
        actor: EntityId,
        speaker: EntityId,
        quest: EntityId,
        solution: EntityId,
    ) -> Result<(), GameplayError> {
        self.require_active_quest(state, actor, speaker, quest)?;
        let selected = self
            .document
            .quest_solution(quest, solution)
            .ok_or_else(|| refused("quest solution is absent"))?;
        if !self.condition_for_state(state, actor, &selected.condition) {
            return Err(refused("quest solution condition is not satisfied"));
        }
        if self.quest_solution_for_state(state, actor, quest).is_some() {
            return Err(refused("quest solution is already recorded"));
        }
        let inventory = &mut state
            .actors
            .get_mut(&actor)
            .ok_or_else(|| refused("quest actor is absent"))?
            .inventory;
        for cost in &selected.consume {
            let remaining = inventory
                .get(&cost.item)
                .copied()
                .unwrap_or_default()
                .checked_sub(cost.quantity)
                .ok_or_else(|| refused("quest solution item missing"))?;
            if remaining == 0 {
                inventory.remove(&cost.item);
            } else {
                inventory.insert(cost.item, remaining);
            }
        }
        let definition = self
            .document
            .quest(quest)
            .ok_or_else(|| refused("quest is absent"))?;
        if let Some(item) = definition.reward_item {
            self.add_item(state, actor, item, definition.reward_quantity)?;
        }
        self.record_quest_solution_for_state(state, actor, quest, solution)
    }

    /// The reward already belongs to the choosing actor; this method only records
    /// progress in the ledger of the authored scope.
    fn record_quest_solution_for_state(
        &self,
        state: &mut GameState,
        actor: EntityId,
        quest: EntityId,
        solution: EntityId,
    ) -> Result<(), GameplayError> {
        if self.document.quest_scope(quest) == QuestScope::Group {
            let duplicate = state
                .narrative
                .as_mut()
                .ok_or_else(|| refused("narrative state is absent"))?
                .quest_solutions
                .insert(quest, solution)
                .is_some();
            if duplicate {
                return Err(refused("quest solution is already recorded"));
            }
            state.quests.insert(quest, QuestStatus::Completed);
            return Ok(());
        }
        let entry = state
            .narrative
            .as_mut()
            .ok_or_else(|| refused("narrative state is absent"))?
            .personal_quest_or_insert(actor, quest);
        if entry.solution.replace(solution).is_some() {
            return Err(refused("quest solution is already recorded"));
        }
        entry.status = QuestStatus::Completed;
        Ok(())
    }

    /// Solo and party view: personal quests fall back to the document's player.
    #[must_use]
    pub fn quest_journal(&self) -> Vec<QuestJournalEntry> {
        self.quest_journal_for(self.document.player)
    }

    /// Personal quests project only this actor's status and solution; group
    /// quests keep the shared party ledger.
    #[must_use]
    pub fn quest_journal_for(&self, actor: EntityId) -> Vec<QuestJournalEntry> {
        self.document
            .quests
            .iter()
            .filter_map(|quest| {
                let status = self.quest_status_for_state(&self.state, actor, quest.id)?;
                let text = self.document.quest_flow(quest.id).map_or_else(
                    || quest.name.clone(),
                    |flow| {
                        match status {
                            QuestStatus::Available => &flow.journal_available,
                            QuestStatus::Active => &flow.journal_active,
                            QuestStatus::Completed => &flow.journal_completed,
                            QuestStatus::Failed => &flow.journal_failed,
                        }
                        .clone()
                    },
                );
                Some(QuestJournalEntry {
                    quest: quest.id,
                    name: quest.name.clone(),
                    status,
                    text,
                    solution: self.quest_solution_for_state(&self.state, actor, quest.id),
                })
            })
            .collect()
    }

    pub(crate) fn validate_narrative_state(&self) -> Result<(), GameplayError> {
        let invalid = |message: &str| GameplayError::IncompatibleSave(message.into());
        if self
            .state
            .contacts
            .values()
            .flat_map(|contact| &contact.events)
            .chain(self.state.last_frame.iter().flat_map(|frame| &frame.events))
            .any(|event| matches!(event, GameplayEvent::VariableChanged { .. }))
        {
            return Err(invalid(
                "variable event outside an authoritative action receipt",
            ));
        }
        let mut expected = self
            .document
            .narrative
            .as_ref()
            .map(crate::NarrativeDefinition::initial_state);
        for receipt in &self.state.receipts {
            self.replay_narrative_receipt(receipt, &mut expected)?;
        }
        if self.state.narrative != expected {
            return Err(invalid("narrative values differ from retained actions"));
        }
        for (quest, status) in &self.state.quests {
            if *status == QuestStatus::Completed
                && self.document.quest_flow(*quest).is_some()
                && expected
                    .as_ref()
                    .is_none_or(|state| !state.quest_solutions.contains_key(quest))
            {
                return Err(invalid("completed narrative quest has no solution"));
            }
        }
        self.validate_personal_quest_ledger()
    }

    /// Replays one retained receipt, keyed by its acting player for personal
    /// quests so a receipt can never credit another actor's progress.
    fn replay_narrative_receipt(
        &self,
        receipt: &crate::GameReceipt,
        expected: &mut Option<NarrativeState>,
    ) -> Result<(), GameplayError> {
        let invalid = |message: &str| GameplayError::IncompatibleSave(message.into());
        if matches!(receipt.request.action, crate::GameAction::RunScript { .. }) {
            self.replay_script_receipt(expected, receipt)?;
            return Ok(());
        }
        let crate::GameAction::ChooseDialogue {
            speaker,
            node,
            choice,
        } = receipt.request.action
        else {
            if receipt
                .events
                .iter()
                .any(|event| matches!(event, GameplayEvent::VariableChanged { .. }))
            {
                return Err(invalid("variable event outside dialogue receipt"));
            }
            return Ok(());
        };
        let selected = self
            .document
            .actor(speaker)
            .and_then(|actor| actor.dialogue)
            .and_then(|id| self.document.dialogue(id))
            .and_then(|dialogue| dialogue.nodes.iter().find(|entry| entry.id == node))
            .and_then(|node| node.choices.iter().find(|entry| entry.id == choice))
            .ok_or_else(|| invalid("narrative receipt source is absent"))?;
        let mut variable_events = Vec::new();
        let mut quest_events = Vec::new();
        for effect in &selected.effects {
            replay_narrative_effect(
                &self.document,
                receipt.request.actor,
                expected,
                effect,
                &mut variable_events,
            )?;
            quest_events.extend(personal_quest_event(&self.document, effect));
        }
        let actual: Vec<_> = receipt
            .events
            .iter()
            .filter(|event| matches!(event, GameplayEvent::VariableChanged { .. }))
            .cloned()
            .collect();
        if actual != variable_events {
            return Err(invalid("variable events differ from authored effects"));
        }
        let actual_quests: Vec<_> = receipt
            .events
            .iter()
            .filter(|event| is_personal_quest_event(&self.document, event))
            .cloned()
            .collect();
        if actual_quests != quest_events {
            return Err(invalid(
                "personal quest events differ from the receipt actor's effects",
            ));
        }
        if self.uses_personal_dialogue_cursors()
            && let Some(expected) = expected.as_mut()
        {
            expected.set_dialogue_cursor(receipt.request.actor, speaker, selected.next);
        }
        Ok(())
    }

    /// A personal quest must never book progress in the party map, and every
    /// completed personal entry keeps the solution chosen by its actor.
    fn validate_personal_quest_ledger(&self) -> Result<(), GameplayError> {
        let invalid = |message: &str| GameplayError::IncompatibleSave(message.into());
        let Some(definition) = &self.document.narrative else {
            return Ok(());
        };
        if let Some(narrative) = &self.state.narrative {
            for (actor, quests) in &narrative.personal_quests {
                if !self.state.actors.contains_key(actor) {
                    return Err(invalid("personal quest progress names an absent actor"));
                }
                for (quest, entry) in quests {
                    if definition.quest_scope(*quest) != QuestScope::Personal {
                        return Err(invalid("personal progress on a group quest"));
                    }
                    if entry.status == QuestStatus::Completed && entry.solution.is_none() {
                        return Err(invalid("completed personal quest has no solution"));
                    }
                }
            }
        }
        for flow in &definition.quests {
            if flow.scope == QuestScope::Personal
                && self.state.quests.get(&flow.quest) != Some(&QuestStatus::Available)
            {
                return Err(invalid(
                    "personal quest progress leaked into the party ledger",
                ));
            }
        }
        Ok(())
    }
}

fn personal_quest_event(
    document: &GameplayDocument,
    effect: &DialogueEffect,
) -> Option<GameplayEvent> {
    let (quest, status) = match effect {
        DialogueEffect::AcceptQuest { quest } => (*quest, QuestStatus::Active),
        DialogueEffect::CompleteQuestSolution { quest, .. } => (*quest, QuestStatus::Completed),
        DialogueEffect::FailQuest { quest } => (*quest, QuestStatus::Failed),
        _ => return None,
    };
    (document.quest_scope(quest) == QuestScope::Personal)
        .then_some(GameplayEvent::QuestChanged { quest, status })
}

fn is_personal_quest_event(document: &GameplayDocument, event: &GameplayEvent) -> bool {
    matches!(event, GameplayEvent::QuestChanged { quest, .. }
        if document.quest_scope(*quest) == QuestScope::Personal)
}

fn replay_narrative_effect(
    document: &GameplayDocument,
    actor: EntityId,
    expected: &mut Option<NarrativeState>,
    effect: &DialogueEffect,
    events: &mut Vec<GameplayEvent>,
) -> Result<(), GameplayError> {
    let invalid = || GameplayError::IncompatibleSave("invalid narrative action journal".into());
    match effect {
        DialogueEffect::SetVariable { variable, value } => {
            let current = expected
                .as_mut()
                .and_then(|state| state.variables.get_mut(variable))
                .ok_or_else(invalid)?;
            if !current.same_type(value) {
                return Err(invalid());
            }
            current.clone_from(value);
            events.push(GameplayEvent::VariableChanged {
                variable: *variable,
                value: value.clone(),
            });
        }
        DialogueEffect::CompleteQuestSolution { quest, solution } => {
            let state = expected.as_mut().ok_or_else(invalid)?;
            if document.quest_scope(*quest) == QuestScope::Group {
                let None = state.quest_solutions.insert(*quest, *solution) else {
                    return Err(invalid());
                };
                return Ok(());
            }
            let entry = state.personal_quest_or_insert(actor, *quest);
            if entry.solution.replace(*solution).is_some() {
                return Err(invalid());
            }
            entry.status = QuestStatus::Completed;
        }
        DialogueEffect::AcceptQuest { quest } | DialogueEffect::FailQuest { quest } => {
            if document.quest_scope(*quest) != QuestScope::Personal {
                return Ok(());
            }
            let state = expected.as_mut().ok_or_else(invalid)?;
            let entry = state.personal_quest_or_insert(actor, *quest);
            if entry.solution.is_some() {
                return Err(invalid());
            }
            entry.status = if matches!(effect, DialogueEffect::AcceptQuest { .. }) {
                QuestStatus::Active
            } else {
                QuestStatus::Failed
            };
        }
        _ => (),
    }
    Ok(())
}

#[cfg(test)]
mod scope_tests {
    use super::*;
    use crate::{Condition, NarrativeDefinition};
    use forge_core::{AreaId, ContentHash, ModuleId};
    use serde_json::json;

    fn id(name: &str) -> EntityId {
        EntityId::deterministic(format!("scope/{name}"))
    }

    fn document(scope: QuestScope) -> GameplayDocument {
        let base: GameplayDocument = serde_json::from_value(json!({
            "schema":"forge.gameplay","version":1,
            "module_id":ModuleId::deterministic("scope"),"area_id":AreaId::deterministic("scope"),
            "profile":{"id":"scope.minimal","version":1,"interaction_range_m":3.0,
                "attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,
                "max_action_receipts":512,"max_events_per_tick":128},
            "player":id("player"),"actors":[
                {"id":id("player"),"name":"Player","role":"player","position":{"x":0.0,"y":0.0,"z":0.0},
                 "max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,
                 "patrol":[],"flees_danger":false},
                {"id":id("giver"),"name":"Giver","role":"friendly","position":{"x":1.0,"y":0.0,"z":0.0},
                 "max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,
                 "patrol":[],"flees_danger":false}],
            "items":[{"id":id("proof"),"name":"Proof","max_stack":10},
                     {"id":id("badge"),"name":"Badge","max_stack":10}],
            "objects":[],"places":[],"dialogues":[],
            "quests":[{"id":id("quest"),"name":"Inquiry","giver":id("giver"),
                "required_item":id("proof"),"required_quantity":1,
                "reward_item":id("badge"),"reward_quantity":1}]
        }))
        .unwrap();
        base.with_narrative_definition(Some(NarrativeDefinition {
            version: 1,
            variables: vec![],
            quests: vec![QuestFlow {
                quest: id("quest"),
                scope,
                prerequisites: vec![],
                solutions: vec![QuestSolution {
                    id: id("solution"),
                    name: "Resolve".into(),
                    condition: Condition::Always,
                    consume: vec![],
                }],
                failure_condition: None,
                journal_available: "Available".into(),
                journal_active: "Active".into(),
                journal_completed: "Completed".into(),
                journal_failed: "Failed".into(),
            }],
        }))
        .unwrap()
    }

    fn session(scope: QuestScope) -> GameSession {
        GameSession::new(document(scope), ContentHash::from_bytes([41; 32])).unwrap()
    }

    #[test]
    fn personal_progress_stays_with_its_actor_and_out_of_the_party_ledger() {
        let mut game = session(QuestScope::Personal);
        let mut state = game.state.clone();
        assert_eq!(
            game.quest_status_for(id("player"), id("quest")),
            Some(QuestStatus::Available)
        );
        game.set_quest_status_for_state(&mut state, id("player"), id("quest"), QuestStatus::Active)
            .unwrap();
        game.record_quest_solution_for_state(&mut state, id("player"), id("quest"), id("solution"))
            .unwrap();
        game.state = state;
        let player = game.quest_journal_for(id("player"));
        assert_eq!(player[0].status, QuestStatus::Completed);
        assert_eq!(player[0].solution, Some(id("solution")));
        let late = game.quest_journal_for(id("giver"));
        assert_eq!(late[0].status, QuestStatus::Available);
        assert!(late[0].solution.is_none());
        assert_eq!(game.quest_journal(), player);
        assert_eq!(game.state.quests[&id("quest")], QuestStatus::Available);
    }

    #[test]
    fn recorded_personal_solution_cannot_be_replaced_and_group_stays_shared() {
        let game = session(QuestScope::Personal);
        let mut state = game.state.clone();
        game.record_quest_solution_for_state(&mut state, id("player"), id("quest"), id("solution"))
            .unwrap();
        assert!(
            game.record_quest_solution_for_state(
                &mut state,
                id("player"),
                id("quest"),
                id("solution"),
            )
            .is_err()
        );
        let group = session(QuestScope::Group);
        let mut state = group.state.clone();
        group
            .set_quest_status_for_state(&mut state, id("player"), id("quest"), QuestStatus::Active)
            .unwrap();
        assert_eq!(state.quests[&id("quest")], QuestStatus::Active);
        assert!(state.narrative.as_ref().unwrap().personal_quests.is_empty());
    }
}
