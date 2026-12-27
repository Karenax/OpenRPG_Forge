//! Revision-bound read-only quest facts, derived from the current source document.
use crate::zone_authoring::ZoneAuthoringHead;
use forge_core::{AreaId, ContentHash, EntityId};
use forge_gameplay::{Condition, QuestConsumption};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolutionFact {
    pub id: EntityId,
    pub name: String,
    pub condition: Condition,
    pub consume: Vec<QuestConsumption>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestFact {
    pub id: EntityId,
    pub name: String,
    pub prerequisites: Vec<EntityId>,
    pub solutions: Vec<SolutionFact>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactSnapshot {
    pub area: AreaId,
    pub head_hash: ContentHash,
    pub quests: Vec<QuestFact>,
}

/// The supplied hash is a review precondition, not an authority from a model.
pub fn inspect(
    head: &ZoneAuthoringHead,
    expected: ContentHash,
    quests: &[EntityId],
) -> Result<FactSnapshot, String> {
    if head.content_hash()? != expected {
        return Err("La carte a changé ; relisez les faits".into());
    }
    if quests.is_empty()
        || quests.len() > 16
        || quests.iter().collect::<BTreeSet<_>>().len() != quests.len()
    {
        return Err("Choisissez entre une et seize quêtes distinctes".into());
    }
    let document = head
        .corrections
        .gameplay
        .as_deref()
        .ok_or("Contenu RPG absent")?;
    let narrative = document
        .narrative
        .as_ref()
        .ok_or("Solutions de quête absentes")?;
    let mut facts = Vec::new();
    for id in quests {
        let quest = document
            .quests
            .iter()
            .find(|quest| quest.id == *id)
            .ok_or("Quête sélectionnée absente")?;
        let flow = narrative
            .quests
            .iter()
            .find(|flow| flow.quest == *id)
            .ok_or("Solutions de la quête absentes")?;
        facts.push(QuestFact {
            id: *id,
            name: quest.name.clone(),
            prerequisites: flow.prerequisites.clone(),
            solutions: flow
                .solutions
                .iter()
                .map(|solution| SolutionFact {
                    id: solution.id,
                    name: solution.name.clone(),
                    condition: solution.condition.clone(),
                    consume: solution.consume.clone(),
                })
                .collect(),
        });
    }
    let snapshot = FactSnapshot {
        area: head.base.terrain.area_id,
        head_hash: expected,
        quests: facts,
    };
    if forge_core::canonical_json_bytes(&snapshot)
        .map_err(|error| error.to_string())?
        .len()
        > 64 * 1024
    {
        return Err("Faits trop volumineux ; choisissez moins de quêtes".into());
    }
    Ok(snapshot)
}

/// Source-only observations for a human-guided three-stage quest design.
/// They never attest that the objects are unique, transferred or available in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideObservation {
    DistinctCosts,
    MissingDistinctCosts,
    MiddleQuest,
    ItemCondition,
    ExclusiveItemConditions,
    MissingItemCondition,
}

#[must_use]
pub fn guide_observation(stage: u8, fact: &QuestFact) -> Option<GuideObservation> {
    match stage {
        1 => {
            let distinct = fact.solutions.len() == 2
                && fact.solutions.iter().all(|solution| {
                    solution.consume.len() == 1 && solution.consume[0].quantity == 1
                })
                && fact.solutions[0].consume[0].item != fact.solutions[1].consume[0].item;
            Some(if distinct {
                GuideObservation::DistinctCosts
            } else {
                GuideObservation::MissingDistinctCosts
            })
        }
        2 => Some(GuideObservation::MiddleQuest),
        3 => {
            fn contains_item(condition: &Condition) -> bool {
                match condition {
                    Condition::HasItem { .. } => true,
                    Condition::All { conditions } | Condition::Any { conditions } => {
                        conditions.iter().any(contains_item)
                    }
                    _ => false,
                }
            }
            fn exclusive(condition: &Condition) -> Option<(EntityId, EntityId)> {
                let Condition::All { conditions } = condition else {
                    return None;
                };
                if conditions.len() != 2 {
                    return None;
                }
                match (&conditions[0], &conditions[1]) {
                    (
                        Condition::HasItem {
                            item: present,
                            quantity: 1,
                        },
                        Condition::LacksItem { item: absent },
                    )
                    | (
                        Condition::LacksItem { item: absent },
                        Condition::HasItem {
                            item: present,
                            quantity: 1,
                        },
                    ) if present != absent => Some((*present, *absent)),
                    _ => None,
                }
            }
            let pairs: Vec<_> = fact
                .solutions
                .iter()
                .filter_map(|solution| exclusive(&solution.condition))
                .collect();
            if fact.solutions.len() == 2 && pairs.len() == 2 && pairs[0] == (pairs[1].1, pairs[1].0)
            {
                Some(GuideObservation::ExclusiveItemConditions)
            } else if fact
                .solutions
                .iter()
                .any(|solution| contains_item(&solution.condition))
            {
                Some(GuideObservation::ItemCondition)
            } else {
                Some(GuideObservation::MissingItemCondition)
            }
        }
        _ => None,
    }
}

/// A stored or model-supplied summary is never trusted over the current source.
pub fn verify(
    head: &ZoneAuthoringHead,
    snapshot: &FactSnapshot,
    expected_quests: &[EntityId],
) -> Result<(), String> {
    if inspect(head, snapshot.head_hash, expected_quests)? != *snapshot {
        return Err("Les faits ne correspondent plus à la carte ; relisez-les".into());
    }
    Ok(())
}
