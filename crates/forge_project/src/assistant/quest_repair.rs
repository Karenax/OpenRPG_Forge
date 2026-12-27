//! Bounded repair of one selected contradictory quest-status predicate.
use super::selection::Region;
use forge_core::{CommandId, EntityId};
use forge_gameplay::{Condition, GameplayDocument, QuestStatus};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestStatusTarget {
    pub quest: EntityId,
    pub solution: EntityId,
    pub path: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SelectedQuestStatus {
    pub target: QuestStatusTarget,
    pub quest_name: String,
    pub solution_name: String,
    pub before: QuestStatus,
}

fn at<'a>(mut condition: &'a Condition, path: &[usize]) -> Option<&'a Condition> {
    for &index in path {
        condition = match condition {
            Condition::All { conditions } | Condition::Any { conditions } => {
                conditions.get(index)?
            }
            _ => return None,
        };
    }
    Some(condition)
}

fn at_mut<'a>(mut condition: &'a mut Condition, path: &[usize]) -> Option<&'a mut Condition> {
    for &index in path {
        condition = match condition {
            Condition::All { conditions } | Condition::Any { conditions } => {
                conditions.get_mut(index)?
            }
            _ => return None,
        };
    }
    Some(condition)
}

/// Lists only contradictory status leaves in the explicitly bounded region.
#[must_use]
pub fn candidates(document: &GameplayDocument, region: Region) -> Vec<SelectedQuestStatus> {
    fn walk(condition: &Condition, path: &mut Vec<usize>, output: &mut Vec<Vec<usize>>) {
        if output.len() >= 64 || path.len() > 16 {
            return;
        }
        match condition {
            Condition::Quest { .. } => output.push(path.clone()),
            Condition::All { conditions } | Condition::Any { conditions } => {
                for (index, child) in conditions.iter().enumerate() {
                    path.push(index);
                    walk(child, path, output);
                    path.pop();
                    if output.len() >= 64 {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    if let Some(narrative) = &document.narrative {
        for flow in &narrative.quests {
            for solution in &flow.solutions {
                if super::content::allows_quest_status(
                    &solution.condition,
                    flow.quest,
                    QuestStatus::Active,
                ) {
                    continue;
                }
                let mut paths = Vec::new();
                walk(&solution.condition, &mut Vec::new(), &mut paths);
                for path in paths {
                    let target = QuestStatusTarget {
                        quest: flow.quest,
                        solution: solution.id,
                        path,
                    };
                    if let Ok((selected, _)) = resolve(document, region, &target) {
                        found.push(selected);
                    }
                    if found.len() >= 64 {
                        return found;
                    }
                }
            }
        }
    }
    found
}

pub(crate) fn resolve(
    document: &GameplayDocument,
    region: Region,
    target: &QuestStatusTarget,
) -> Result<(SelectedQuestStatus, String), String> {
    if target.path.len() > 16 {
        return Err("Condition trop profonde à examiner".into());
    }
    let quest = document
        .quests
        .iter()
        .find(|q| q.id == target.quest)
        .ok_or("Quête absente")?;
    let giver = document
        .actor(quest.giver)
        .ok_or("Personnage de quête absent")?;
    if !region.contains(giver.position) {
        return Err("Quête hors de la région autorisée".into());
    }
    let narrative = document
        .narrative
        .as_ref()
        .ok_or("Solutions de quête absentes")?;
    let qi = narrative
        .quests
        .iter()
        .position(|flow| flow.quest == target.quest)
        .ok_or("Quête absente")?;
    let flow = &narrative.quests[qi];
    let si = flow
        .solutions
        .iter()
        .position(|solution| solution.id == target.solution)
        .ok_or("Solution absente")?;
    let solution = &flow.solutions[si];
    if super::content::allows_quest_status(&solution.condition, target.quest, QuestStatus::Active) {
        return Err("Cette condition ne bloque pas une quête active".into());
    }
    let Some(Condition::Quest {
        quest: found,
        status,
    }) = at(&solution.condition, &target.path)
    else {
        return Err("La propriété sélectionnée n’est pas un état de quête".into());
    };
    if *found != target.quest || *status == QuestStatus::Active {
        return Err("La propriété sélectionnée ne bloque pas cette quête".into());
    }
    let mut pointer =
        format!("/corrections/gameplay/narrative/quests/{qi}/solutions/{si}/condition");
    for index in &target.path {
        use std::fmt::Write as _;
        write!(&mut pointer, "/conditions/{index}").map_err(|_| "Condition illisible")?;
    }
    pointer.push_str("/status");
    Ok((
        SelectedQuestStatus {
            target: target.clone(),
            quest_name: quest.name.clone(),
            solution_name: solution.name.clone(),
            before: *status,
        },
        pointer,
    ))
}

pub(crate) fn repair(
    document: &GameplayDocument,
    target: &QuestStatusTarget,
    command: CommandId,
    head: &crate::zone_authoring::ZoneAuthoringHead,
) -> Result<crate::zone_authoring::session::ZoneRequest, String> {
    let mut updated = document.clone();
    let solution = updated
        .narrative
        .as_mut()
        .and_then(|n| n.quests.iter_mut().find(|flow| flow.quest == target.quest))
        .and_then(|flow| {
            flow.solutions
                .iter_mut()
                .find(|solution| solution.id == target.solution)
        })
        .ok_or("Solution absente")?;
    let Some(Condition::Quest { quest, status }) = at_mut(&mut solution.condition, &target.path)
    else {
        return Err("Condition absente".into());
    };
    if *quest != target.quest || *status == QuestStatus::Active {
        return Err("Condition différente de la sélection".into());
    }
    *status = QuestStatus::Active;
    if !super::content::allows_quest_status(&solution.condition, target.quest, QuestStatus::Active)
    {
        return Err(
            "Une autre condition bloque encore cette solution ; aucune modification proposée"
                .into(),
        );
    }
    head.prepare_gameplay(Some(updated), command)
}
