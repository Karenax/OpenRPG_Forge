//! Preparing a spell changes the actor's loadout without spending its components.
//! The journal is authoritative. A UI bookmark has no bearing on eligibility.
use crate::{GameAction, GameSession, GameplayError};
use forge_core::EntityId;
use std::collections::{BTreeMap, BTreeSet};

impl GameSession {
    #[must_use]
    pub fn prepared_spells(&self, actor: EntityId) -> BTreeSet<EntityId> {
        let mut prepared = BTreeSet::new();
        for receipt in self
            .state()
            .receipts
            .iter()
            .filter(|r| r.request.actor == actor)
        {
            if let GameAction::PrepareSpell {
                ability,
                prepared: enable,
            } = receipt.request.action
            {
                if enable {
                    prepared.insert(ability);
                } else {
                    prepared.remove(&ability);
                }
            }
        }
        prepared
    }

    #[must_use]
    pub fn requires_preparation(&self, actor: EntityId, ability: EntityId) -> bool {
        actor == self.document().player
            && self
                .document()
                .game_interface()
                .is_some_and(|p| p.preparation_slots > 0 && p.spells.contains(&ability))
    }

    pub(crate) fn check_preparation(
        &self,
        actor: EntityId,
        ability: EntityId,
        enable: bool,
        prepared: &BTreeSet<EntityId>,
    ) -> Result<(), GameplayError> {
        let limit = self
            .document()
            .game_interface()
            .map_or(0, |p| usize::from(p.preparation_slots));
        if !self.requires_preparation(actor, ability)
            || !self.document().ability_ids_for(actor).contains(&ability)
            || prepared.contains(&ability) == enable
            || (enable && prepared.len() >= limit)
        {
            return Err(GameplayError::ActionRefused(
                "Vérifiez les sorts connus et les emplacements disponibles.".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_spell_journal(&self) -> Result<(), GameplayError> {
        let mut lists = BTreeMap::<EntityId, BTreeSet<EntityId>>::new();
        for receipt in &self.state().receipts {
            let actor = receipt.request.actor;
            match receipt.request.action {
                GameAction::PrepareSpell {
                    ability,
                    prepared: enable,
                } => {
                    let active = lists.entry(actor).or_default();
                    self.check_preparation(actor, ability, enable, active)
                        .map_err(|e| GameplayError::IncompatibleSave(e.to_string()))?;
                    if enable {
                        active.insert(ability);
                    } else {
                        active.remove(&ability);
                    }
                }
                GameAction::UseAbility { ability, .. }
                    if self.requires_preparation(actor, ability)
                        && !lists.get(&actor).is_some_and(|all| all.contains(&ability)) =>
                {
                    return Err(GameplayError::IncompatibleSave(
                        "Sort utilisé sans préparation.".into(),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}
