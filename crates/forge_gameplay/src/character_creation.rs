//! Configurable character creation and practice progression, independent of presentation.
//! The caller owns persistence and must commit mutations together with the game save.
use crate::GameplayError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

// Tagged editing commands buffer JSON keys as strings before the profile is
// decoded. Read the same decimal keys in direct and buffered documents.
fn thresholds<'de, D, V>(deserializer: D) -> Result<BTreeMap<u32, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    use serde::de::{Error, MapAccess, Visitor};
    struct Thresholds<V>(std::marker::PhantomData<V>);
    impl<'de, V: Deserialize<'de>> Visitor<'de> for Thresholds<V> {
        type Value = BTreeMap<u32, V>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("numeric progression thresholds")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut values = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                let score = key.parse::<u32>().map_err(M::Error::custom)?;
                if key != score.to_string() || values.contains_key(&score) {
                    return Err(M::Error::custom(
                        "invalid or duplicate progression threshold",
                    ));
                }
                values.insert(score, map.next_value()?);
            }
            Ok(values)
        }
    }
    deserializer.deserialize_map(Thresholds(std::marker::PhantomData))
}

fn refused(message: &str) -> GameplayError {
    GameplayError::ActionRefused(message.into())
}

/// Identifiers are author-defined and stable across translations and display order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterCreationProfile {
    pub version: u32,
    pub attributes: BTreeMap<String, AttributeRule>,
    pub attribute_budget: u32,
    #[serde(default = "default_attribute_ceiling")]
    pub attribute_ceiling: u32,
    pub origins: BTreeSet<String>,
    pub skills: BTreeMap<String, SkillRule>,
    pub primary_count: usize,
    pub secondary_count: usize,
    pub primary_value: u32,
    pub secondary_value: u32,
    pub bonus_value: u32,
    #[serde(default)]
    pub movement_penalties: MovementPenaltyProfile,
    pub initial_talent_points: u32,
    pub initial_milestones: u32,
    /// Requirements keyed by the score reached, not by a display label.
    #[serde(deserialize_with = "thresholds")]
    pub practice: BTreeMap<u32, PracticeStep>,
    /// Milestone threshold to rewards, applied once when crossed.
    #[serde(deserialize_with = "thresholds")]
    pub level_rewards: BTreeMap<u32, LevelReward>,
    /// Explicit author-selected, unique situations with a meaningful learning result.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quest_practice: BTreeMap<forge_core::EntityId, QuestPracticeRule>,
    pub talents: BTreeMap<String, TalentRule>,
    pub allow_deferred_talent: bool,
    pub appearances: BTreeMap<String, BTreeSet<String>>,
}
fn default_attribute_ceiling() -> u32 {
    10
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttributeRule {
    pub minimum: u32,
    pub maximum: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PracticeStep {
    pub traces: u32,
    pub minimum_difficulty: Option<u32>,
    pub milestones: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelReward {
    pub talent_points: u32,
    pub attribute_points: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestPracticeRule {
    pub skill: String,
    pub traces: u32,
    /// Only author-verified trials should specify a difficulty.
    pub difficulty: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillRule {
    pub name: String,
    pub family: String,
    pub attributes: BTreeSet<String>,
    /// Threshold to stable automatic-acquisition identifier.
    #[serde(deserialize_with = "thresholds")]
    pub acquisitions: BTreeMap<u32, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalentRule {
    pub name: String,
    pub family: String,
    pub ranks: Vec<TalentRankRule>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalentRankRule {
    pub cost: u32,
    pub skills: BTreeMap<String, u32>,
    pub attributes: BTreeMap<String, u32>,
    pub talents: BTreeMap<String, u32>,
    pub knowledge: BTreeSet<String>,
    pub doctrines: BTreeSet<String>,
    pub description: String,
    /// Requirements awaiting an explicit structured rule cannot be silently ignored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_requirements: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<TalentEffect>,
}

/// Penalties are expressed in basis points; 10000 represents 100%.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementPenaltyProfile {
    pub walking: u32,
    pub lateral: u32,
    pub sprint: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TalentEffect {
    MovementAccuracy {
        walking_reduction_percent: u32,
        lateral_reduction_percent: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimMovement {
    Standing,
    Walking,
    Lateral,
    Sprint,
    Falling,
    Violent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimPenalty {
    pub base: u32,
    pub reduction_percent: u32,
    pub final_penalty: u32,
}

impl CharacterCreationProfile {
    pub fn validate(&self) -> Result<(), GameplayError> {
        if self.version != 1
            || self.attributes.is_empty()
            || self.origins.is_empty()
            || self.appearances.is_empty()
            || self.origins.iter().any(|id| id.trim().is_empty())
            || self.appearances.iter().any(|(id, variants)| {
                id.trim().is_empty() || variants.iter().any(|v| v.trim().is_empty())
            })
        {
            return Err(refused("Profil de création incomplet ou version inconnue."));
        }
        let mut min = 0_u64;
        let mut max = 0_u64;
        for (id, rule) in &self.attributes {
            if id.trim().is_empty()
                || rule.minimum > rule.maximum
                || rule.maximum > self.attribute_ceiling
            {
                return Err(refused("Caractéristique invalide."));
            }
            min += u64::from(rule.minimum);
            max += u64::from(rule.maximum);
        }
        if !(min..=max).contains(&u64::from(self.attribute_budget))
            || self
                .primary_count
                .checked_add(self.secondary_count)
                .is_none_or(|n| n > self.skills.len())
            || (self.primary_count == 0 && self.bonus_value != 0)
        {
            return Err(refused("Budget ou quotas impossibles."));
        }
        if self
            .practice
            .iter()
            .any(|(score, step)| *score == 0 || step.traces == 0)
        {
            return Err(refused("Barème de pratique invalide."));
        }
        if [
            self.movement_penalties.walking,
            self.movement_penalties.lateral,
            self.movement_penalties.sprint,
        ]
        .into_iter()
        .any(|value| value > 10_000)
        {
            return Err(refused("Pénalité de mouvement supérieure à 100 %."));
        }
        if self.quest_practice.values().any(|rule| {
            !self.skills.contains_key(&rule.skill)
                || rule.traces == 0
                || rule.traces > 5
                || rule.difficulty == Some(0)
        }) {
            return Err(refused("Situation d'apprentissage invalide."));
        }
        for (id, skill) in &self.skills {
            if id.trim().is_empty()
                || skill.name.trim().is_empty()
                || skill
                    .attributes
                    .iter()
                    .any(|id| !self.attributes.contains_key(id))
                || skill.acquisitions.values().any(|id| id.trim().is_empty())
            {
                return Err(refused("Compétence ou référence invalide."));
            }
        }
        for (id, talent) in &self.talents {
            if id.trim().is_empty() || talent.name.trim().is_empty() || talent.ranks.is_empty() {
                return Err(refused("Talent invalide."));
            }
            for rank in &talent.ranks {
                if rank.cost == 0
                    || rank.skills.keys().any(|key| !self.skills.contains_key(key))
                    || rank
                        .attributes
                        .keys()
                        .any(|key| !self.attributes.contains_key(key))
                    || rank.talents.iter().any(|(key, value)| {
                        key == id
                            || *value == 0
                            || self.talents.get(key).is_none_or(|t| {
                                usize::try_from(*value).map_or(true, |v| v > t.ranks.len())
                            })
                    })
                {
                    return Err(refused("Prérequis de talent invalide."));
                }
                if matches!(&rank.effect, Some(TalentEffect::MovementAccuracy {walking_reduction_percent,lateral_reduction_percent}) if *walking_reduction_percent>100 || *lateral_reduction_percent>100)
                {
                    return Err(refused("Réduction de pénalité invalide."));
                }
            }
        }
        fn visit<'a>(
            id: &'a str,
            profile: &'a CharacterCreationProfile,
            active: &mut BTreeSet<&'a str>,
            done: &mut BTreeSet<&'a str>,
        ) -> bool {
            if done.contains(id) {
                return true;
            }
            if !active.insert(id) {
                return false;
            }
            for rank in &profile.talents[id].ranks {
                for prerequisite in rank.talents.keys() {
                    if !visit(prerequisite, profile, active, done) {
                        return false;
                    }
                }
            }
            active.remove(id);
            done.insert(id);
            true
        }
        let mut done = BTreeSet::new();
        for id in self.talents.keys() {
            if !visit(id, self, &mut BTreeSet::new(), &mut done) {
                return Err(refused("Cycle dans les prérequis des talents."));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterDraft {
    pub name: String,
    pub origin: String,
    pub attributes: BTreeMap<String, u32>,
    pub primary: BTreeSet<String>,
    pub secondary: BTreeSet<String>,
    pub bonus: Option<String>,
    pub talent: Option<String>,
    pub silhouette: String,
    pub appearance: BTreeMap<String, String>,
    pub history: BTreeMap<String, String>,
}

impl CharacterDraft {
    /// Assigning a choice moves it between groups; a full group requires an
    /// explicit removal first so a hidden selection is never silently lost.
    pub fn select_skill(
        &mut self,
        profile: &CharacterCreationProfile,
        id: &str,
        primary: bool,
    ) -> Result<(), GameplayError> {
        if !profile.skills.contains_key(id) {
            return Err(refused("Compétence inconnue."));
        }
        let already = if primary {
            self.primary.contains(id)
        } else {
            self.secondary.contains(id)
        };
        if already {
            return Ok(());
        }
        let full = if primary {
            self.primary.len() >= profile.primary_count
        } else {
            self.secondary.len() >= profile.secondary_count
        };
        if full {
            return Err(refused("Retirez d'abord un choix de ce groupe."));
        }
        self.remove_skill(id);
        if primary {
            self.primary.insert(id.to_owned());
        } else {
            self.secondary.insert(id.to_owned());
        }
        Ok(())
    }

    pub fn set_bonus(&mut self, id: &str) -> Result<(), GameplayError> {
        if !self.primary.contains(id) {
            return Err(refused("Le bonus exige une compétence principale."));
        }
        self.bonus = Some(id.to_owned());
        Ok(())
    }

    /// Replacing a primary choice also releases the associated bonus.
    pub fn remove_skill(&mut self, id: &str) {
        self.primary.remove(id);
        self.secondary.remove(id);
        if self.bonus.as_deref() == Some(id) {
            self.bonus = None;
        }
    }

    #[must_use]
    pub fn skill_values(&self, profile: &CharacterCreationProfile) -> BTreeMap<String, u32> {
        profile
            .skills
            .keys()
            .map(|id| {
                let base = if self.primary.contains(id) {
                    profile.primary_value
                } else if self.secondary.contains(id) {
                    profile.secondary_value
                } else {
                    0
                };
                let bonus = if self.bonus.as_ref() == Some(id) {
                    profile.bonus_value
                } else {
                    0
                };
                (id.clone(), base.saturating_add(bonus))
            })
            .collect()
    }

    pub fn validate(&self, profile: &CharacterCreationProfile) -> Result<(), GameplayError> {
        profile.validate()?;
        if self.name.trim().is_empty()
            || !profile.origins.contains(&self.origin)
            || self.attributes.len() != profile.attributes.len()
            || self.attributes.iter().any(|(id, value)| {
                profile
                    .attributes
                    .get(id)
                    .is_none_or(|r| *value < r.minimum || *value > r.maximum)
            })
            || self.attributes.values().map(|v| u64::from(*v)).sum::<u64>()
                != u64::from(profile.attribute_budget)
        {
            return Err(refused(
                "Identité, origine ou répartition des caractéristiques invalide.",
            ));
        }
        if self.primary.len() != profile.primary_count
            || self.secondary.len() != profile.secondary_count
            || !self.primary.is_disjoint(&self.secondary)
            || self
                .primary
                .union(&self.secondary)
                .any(|id| !profile.skills.contains_key(id))
            || (profile.bonus_value > 0
                && self
                    .bonus
                    .as_ref()
                    .is_none_or(|id| !self.primary.contains(id)))
            || (profile.bonus_value == 0 && self.bonus.is_some())
        {
            return Err(refused("Sélection des compétences incomplète ou invalide."));
        }
        if !profile.appearances.contains_key(&self.silhouette)
            || self
                .appearance
                .values()
                .any(|id| !profile.appearances[&self.silhouette].contains(id))
        {
            return Err(refused("Une variante est incompatible avec la silhouette."));
        }
        let state = CharacterProgress::from_draft(self, profile);
        if let Some(talent) = &self.talent {
            state.talent_eligibility(profile, talent, true)?;
        } else if !profile.allow_deferred_talent {
            return Err(refused("Choisissez un talent initial."));
        }
        Ok(())
    }
}

impl CharacterCreationProfile {
    /// Filtering only borrows the catalogue and never mutates the draft.
    #[must_use]
    pub fn find_skills(&self, query: &str, family: Option<&str>) -> Vec<(&str, &SkillRule)> {
        let query = query.trim().to_lowercase();
        self.skills
            .iter()
            .filter(|(_, rule)| {
                family.is_none_or(|value| rule.family == value)
                    && (query.is_empty() || rule.name.to_lowercase().contains(&query))
            })
            .map(|(id, rule)| (id.as_str(), rule))
            .collect()
    }

    #[must_use]
    pub fn find_talents(&self, query: &str, family: Option<&str>) -> Vec<(&str, &TalentRule)> {
        let query = query.trim().to_lowercase();
        self.talents
            .iter()
            .filter(|(_, rule)| {
                family.is_none_or(|value| rule.family == value)
                    && (query.is_empty() || rule.name.to_lowercase().contains(&query))
            })
            .map(|(id, rule)| (id.as_str(), rule))
            .collect()
    }
}

/// Persistent state; acquired traits and purchased talents deliberately have separate identities.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterProgress {
    pub attributes: BTreeMap<String, u32>,
    pub skills: BTreeMap<String, u32>,
    pub acquisitions: BTreeSet<String>,
    pub talents: BTreeMap<String, u32>,
    pub knowledge: BTreeSet<String>,
    pub doctrines: BTreeSet<String>,
    pub talent_points: u32,
    pub attribute_points: u32,
    pub milestones: u32,
    pub traces: BTreeMap<String, u32>,
    /// Highest independently verified trial per skill; never supplied by a view.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub proven_difficulties: BTreeMap<String, u32>,
    pub receipts: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatedCharacter {
    pub draft: CharacterDraft,
    pub progress: CharacterProgress,
}

impl crate::GameSession {
    /// Rebuild character state exclusively from the saved authoritative receipts.
    pub(crate) fn validate_character_ledger(&self) -> Result<(), GameplayError> {
        let expected = self.character_at_sequence(self.document.player, None)?;
        let mut characters = BTreeMap::new();
        if let Some(character) = expected {
            characters.insert(self.document.player, character);
        }
        if characters != self.state.characters {
            return Err(GameplayError::IncompatibleSave(
                "Character state differs from its action receipts".into(),
            ));
        }
        Ok(())
    }

    /// State immediately before `sequence`; `None` replays every receipt.
    pub(crate) fn character_at_sequence(
        &self,
        actor: forge_core::EntityId,
        before: Option<u64>,
    ) -> Result<Option<CreatedCharacter>, GameplayError> {
        let mut replay = self.state.clone();
        replay.characters.clear();
        replay.receipts.clear();
        for receipt in &self.state.receipts {
            if before.is_some_and(|sequence| receipt.sequence >= sequence) {
                break;
            }
            match &receipt.request.action {
                crate::GameAction::CreatePlayerCharacter { draft } => {
                    self.apply_create_player_character(&mut replay, receipt.request.actor, draft)
                        .map_err(|e| GameplayError::IncompatibleSave(e.to_string()))?;
                }
                crate::GameAction::ConsolidatePractice { skill } => {
                    self.apply_consolidate_practice(&mut replay, &receipt.request, skill)
                        .map_err(|e| GameplayError::IncompatibleSave(e.to_string()))?;
                }
                crate::GameAction::BuyCharacterTalent { talent } => {
                    self.apply_buy_character_talent(&mut replay, receipt.request.actor, talent)
                        .map_err(|e| GameplayError::IncompatibleSave(e.to_string()))?;
                }
                crate::GameAction::RaiseCharacterAttribute { attribute } => {
                    self.apply_raise_character_attribute(
                        &mut replay,
                        receipt.request.actor,
                        attribute,
                    )
                    .map_err(|e| GameplayError::IncompatibleSave(e.to_string()))?;
                }
                _ => {}
            }
            self.apply_quest_practice(&mut replay, receipt.request.actor, &receipt.events)
                .map_err(|e| GameplayError::IncompatibleSave(e.to_string()))?;
            replay.receipts.push(receipt.clone());
        }
        Ok(replay.characters.remove(&actor))
    }
    pub(crate) fn apply_quest_practice(
        &self,
        state: &mut crate::GameState,
        actor: forge_core::EntityId,
        events: &[crate::GameplayEvent],
    ) -> Result<(), GameplayError> {
        let Some(profile) = self
            .document
            .creator
            .as_ref()
            .and_then(|creator| creator.character_creation.as_ref())
        else {
            return Ok(());
        };
        let Some(character) = state.characters.get_mut(&actor) else {
            return Ok(());
        };
        for event in events {
            let crate::GameplayEvent::QuestChanged {
                quest,
                status: crate::QuestStatus::Completed,
            } = event
            else {
                continue;
            };
            let Some(rule) = profile.quest_practice.get(quest) else {
                continue;
            };
            let key = format!("quest/{quest}");
            if character.progress.receipts.contains(&key) {
                continue;
            }
            let current = character
                .progress
                .traces
                .get(&rule.skill)
                .copied()
                .unwrap_or(0);
            let total = current
                .checked_add(rule.traces)
                .ok_or_else(|| refused("Trop de traces."))?;
            character.progress.traces.insert(rule.skill.clone(), total);
            if let Some(difficulty) = rule.difficulty {
                let proof = character
                    .progress
                    .proven_difficulties
                    .entry(rule.skill.clone())
                    .or_default();
                *proof = (*proof).max(difficulty);
            }
            character.progress.receipts.insert(key);
        }
        Ok(())
    }
    /// Validate against the same candidate state that receives the action receipt.
    pub(crate) fn apply_create_player_character(
        &self,
        state: &mut crate::GameState,
        actor: forge_core::EntityId,
        draft: &CharacterDraft,
    ) -> Result<Vec<crate::GameplayEvent>, GameplayError> {
        let player = self.document.player;
        if actor != player {
            return Err(refused(
                "Ce personnage ne peut pas être créé pour cet acteur.",
            ));
        }
        if state.characters.contains_key(&player) {
            return Err(refused("Ce personnage existe déjà dans cette partie."));
        }
        let profile = self
            .document
            .creator
            .as_ref()
            .and_then(|creator| creator.character_creation.as_ref())
            .ok_or_else(|| refused("La création de personnage n'est pas activée pour ce jeu."))?;
        draft.validate(profile)?;
        let mut progress = CharacterProgress::from_draft(draft, profile);
        if let Some(talent) = &draft.talent {
            progress.buy_talent(profile, talent, true)?;
        }
        state.characters.insert(
            player,
            CreatedCharacter {
                draft: draft.clone(),
                progress,
            },
        );
        Ok(Vec::new())
    }

    pub(crate) fn apply_consolidate_practice(
        &self,
        state: &mut crate::GameState,
        request: &crate::GameRequest,
        skill: &str,
    ) -> Result<Vec<crate::GameplayEvent>, GameplayError> {
        if request.actor != self.document.player {
            return Err(refused("Personnage non autorisé."));
        }
        let profile = self
            .document
            .creator
            .as_ref()
            .and_then(|creator| creator.character_creation.as_ref())
            .ok_or_else(|| refused("Profil de création absent."))?;
        let character = state
            .characters
            .get_mut(&request.actor)
            .ok_or_else(|| refused("Personnage absent."))?;
        character.progress.consolidate(
            profile,
            &PracticeConsolidation {
                receipt: request.command_id.to_string(),
                skill: skill.to_owned(),
            },
        )?;
        Ok(Vec::new())
    }

    pub(crate) fn apply_buy_character_talent(
        &self,
        state: &mut crate::GameState,
        actor: forge_core::EntityId,
        talent: &str,
    ) -> Result<Vec<crate::GameplayEvent>, GameplayError> {
        if actor != self.document.player || !self.long_rest_window_in_state(state, actor) {
            return Err(refused(
                "Choisissez un talent pendant un repos long terminé.",
            ));
        }
        let profile = self
            .document
            .creator
            .as_ref()
            .and_then(|c| c.character_creation.as_ref())
            .ok_or_else(|| refused("Profil de création absent."))?;
        let character = state
            .characters
            .get_mut(&actor)
            .ok_or_else(|| refused("Personnage absent."))?;
        character.progress.buy_talent(profile, talent, true)?;
        Ok(Vec::new())
    }

    pub(crate) fn apply_raise_character_attribute(
        &self,
        state: &mut crate::GameState,
        actor: forge_core::EntityId,
        attribute: &str,
    ) -> Result<Vec<crate::GameplayEvent>, GameplayError> {
        if actor != self.document.player || !self.long_rest_window_in_state(state, actor) {
            return Err(refused(
                "Améliorez une caractéristique pendant un repos long terminé.",
            ));
        }
        let profile = self
            .document
            .creator
            .as_ref()
            .and_then(|c| c.character_creation.as_ref())
            .ok_or_else(|| refused("Profil de création absent."))?;
        let character = state
            .characters
            .get_mut(&actor)
            .ok_or_else(|| refused("Personnage absent."))?;
        let value = character
            .progress
            .attributes
            .get_mut(attribute)
            .ok_or_else(|| refused("Caractéristique inconnue."))?;
        if character.progress.attribute_points == 0 || *value >= profile.attribute_ceiling {
            return Err(refused("Point indisponible ou plafond atteint."));
        }
        *value += 1;
        character.progress.attribute_points -= 1;
        Ok(Vec::new())
    }
}

impl CharacterProgress {
    /// Compute the configured movement penalty; never changes damage or trajectory.
    #[must_use]
    pub fn aim_movement_penalty(
        &self,
        profile: &CharacterCreationProfile,
        movement: AimMovement,
    ) -> Option<AimPenalty> {
        let base = match movement {
            AimMovement::Walking => profile.movement_penalties.walking,
            AimMovement::Lateral => profile.movement_penalties.lateral,
            AimMovement::Sprint => profile.movement_penalties.sprint,
            AimMovement::Standing => 0,
            AimMovement::Falling | AimMovement::Violent => return None,
        };
        Some(self.aim_penalty_for_base(profile, movement, base))
    }

    /// External projectile systems can supply their own base for any motion.
    #[must_use]
    pub fn aim_penalty_for_base(
        &self,
        profile: &CharacterCreationProfile,
        movement: AimMovement,
        base: u32,
    ) -> AimPenalty {
        let reduction_percent = self
            .talents
            .iter()
            .filter_map(|(id, rank)| {
                let index = usize::try_from(*rank).ok()?.checked_sub(1)?;
                let effect = profile.talents.get(id)?.ranks.get(index)?.effect.as_ref()?;
                match (effect, movement) {
                    (
                        TalentEffect::MovementAccuracy {
                            walking_reduction_percent,
                            ..
                        },
                        AimMovement::Walking,
                    ) => Some(*walking_reduction_percent),
                    (
                        TalentEffect::MovementAccuracy {
                            lateral_reduction_percent,
                            ..
                        },
                        AimMovement::Lateral,
                    ) => Some(*lateral_reduction_percent),
                    _ => None,
                }
            })
            .max()
            .unwrap_or(0)
            .min(100);
        let final_penalty =
            u32::try_from((u64::from(base) * u64::from(100 - reduction_percent)) / 100)
                .unwrap_or(u32::MAX);
        AimPenalty {
            base,
            reduction_percent,
            final_penalty,
        }
    }
    #[must_use]
    pub fn from_draft(draft: &CharacterDraft, profile: &CharacterCreationProfile) -> Self {
        let skills = draft.skill_values(profile);
        let acquisitions = skills
            .iter()
            .flat_map(|(id, score)| {
                profile.skills[id]
                    .acquisitions
                    .iter()
                    .filter(move |(threshold, _)| **threshold <= *score)
                    .map(|(_, id)| id.clone())
            })
            .collect();
        Self {
            attributes: draft.attributes.clone(),
            skills,
            acquisitions,
            talent_points: profile.initial_talent_points,
            milestones: profile.initial_milestones,
            ..Self::default()
        }
    }

    pub fn talent_eligibility(
        &self,
        profile: &CharacterCreationProfile,
        id: &str,
        window_open: bool,
    ) -> Result<u32, GameplayError> {
        if !window_open {
            return Err(refused("Le choix est réservé à une fenêtre autorisée."));
        }
        let talent = profile
            .talents
            .get(id)
            .ok_or_else(|| refused("Talent inconnu."))?;
        let current = self.talents.get(id).copied().unwrap_or(0);
        let index = usize::try_from(current).map_err(|_| refused("Rang invalide."))?;
        let rank = talent
            .ranks
            .get(index)
            .ok_or_else(|| refused("Tous les rangs sont acquis."))?;
        if !rank.unresolved_requirements.is_empty()
            || self.talent_points < rank.cost
            || rank
                .skills
                .iter()
                .any(|(key, n)| self.skills.get(key).copied().unwrap_or(0) < *n)
            || rank
                .attributes
                .iter()
                .any(|(key, n)| self.attributes.get(key).copied().unwrap_or(0) < *n)
            || rank
                .talents
                .iter()
                .any(|(key, n)| self.talents.get(key).copied().unwrap_or(0) < *n)
            || !rank.knowledge.is_subset(&self.knowledge)
            || !rank.doctrines.is_subset(&self.doctrines)
        {
            return Err(refused("Points ou prérequis insuffisants."));
        }
        Ok(rank.cost)
    }

    pub fn buy_talent(
        &mut self,
        profile: &CharacterCreationProfile,
        id: &str,
        window_open: bool,
    ) -> Result<(), GameplayError> {
        let cost = self.talent_eligibility(profile, id, window_open)?;
        self.talent_points -= cost;
        *self.talents.entry(id.to_owned()).or_default() += 1;
        Ok(())
    }

    /// Apply a caller-verified practice event once. A failed operation leaves the state untouched.
    pub(crate) fn consolidate(
        &mut self,
        profile: &CharacterCreationProfile,
        event: &PracticeConsolidation,
    ) -> Result<(), GameplayError> {
        if event.receipt.trim().is_empty() {
            return Err(refused("Identifiant de consolidation manquant."));
        }
        if self.receipts.contains(&event.receipt) {
            return Ok(());
        }
        let rule = profile
            .skills
            .get(&event.skill)
            .ok_or_else(|| refused("Compétence inconnue."))?;
        let old = self
            .skills
            .get(&event.skill)
            .copied()
            .ok_or_else(|| refused("Compétence absente."))?;
        let traces = self.traces.get(&event.skill).copied().unwrap_or(0);
        let next = old
            .checked_add(1)
            .ok_or_else(|| refused("Score trop élevé."))?;
        let step = profile
            .practice
            .get(&next)
            .ok_or_else(|| refused("Aucune progression définie à ce score."))?;
        if traces < step.traces
            || step.minimum_difficulty.is_some_and(|minimum| {
                self.proven_difficulties
                    .get(&event.skill)
                    .is_none_or(|value| *value < minimum)
            })
        {
            return Err(refused("Traces ou épreuve insuffisantes."));
        }
        let milestones = self
            .milestones
            .checked_add(step.milestones)
            .ok_or_else(|| refused("Solde trop élevé."))?;
        let mut talent_points = self.talent_points;
        let mut attribute_points = self.attribute_points;
        for (_, reward) in profile.level_rewards.range((
            std::ops::Bound::Excluded(self.milestones),
            std::ops::Bound::Included(milestones),
        )) {
            talent_points = talent_points
                .checked_add(reward.talent_points)
                .ok_or_else(|| refused("Solde trop élevé."))?;
            attribute_points = attribute_points
                .checked_add(reward.attribute_points)
                .ok_or_else(|| refused("Solde trop élevé."))?;
        }
        self.skills.insert(event.skill.clone(), next);
        self.traces
            .insert(event.skill.clone(), traces - step.traces);
        self.milestones = milestones;
        self.talent_points = talent_points;
        self.attribute_points = attribute_points;
        for (_, acquisition) in rule.acquisitions.range(..=next) {
            self.acquisitions.insert(acquisition.clone());
        }
        self.receipts.insert(event.receipt.clone());
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PracticeConsolidation {
    pub receipt: String,
    pub skill: String,
}
