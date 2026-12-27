//! Read-only, bounded checks. They do not claim collision or path reachability.
use crate::workspace::ModuleEntry;
use forge_core::EntityId;
use forge_gameplay::{DialogueEffect, GameplayDocument, ObjectKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    DuplicateCompletion,
    MissingDestination,
    MissingDoor,
    OutOfRangeAtStart,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub kind: Kind,
    pub label: String,
    pub subject: EntityId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub passages_checked: bool,
    /// A source-level reference/range check never proves a physical passage.
    pub physical_crossing_checked: bool,
    pub truncated: bool,
}

#[must_use]
pub fn inspect(document: &GameplayDocument, module: Option<&ModuleEntry>) -> Report {
    let mut findings = Vec::new();
    let mut truncated = false;
    let mut push = |finding| {
        if findings.len() < 64 {
            findings.push(finding);
        } else {
            truncated = true;
        }
    };
    for dialogue in &document.dialogues {
        for node in &dialogue.nodes {
            for choice in &node.choices {
                let mut completed = BTreeSet::new();
                for effect in &choice.effects {
                    let quest = match effect {
                        DialogueEffect::CompleteQuest { quest }
                        | DialogueEffect::CompleteQuestSolution { quest, .. } => *quest,
                        _ => continue,
                    };
                    if !completed.insert(quest) {
                        let name = document
                            .quests
                            .iter()
                            .find(|item| item.id == quest)
                            .map_or("quête introuvable", |item| item.name.as_str());
                        push(Finding {
                            kind: Kind::DuplicateCompletion,
                            label: format!(
                                "Le choix « {} » termine deux fois la quête « {} ».",
                                choice.text, name
                            ),
                            subject: choice.id,
                        });
                    }
                }
            }
        }
    }
    if let Some(module) = module {
        let areas: BTreeSet<_> = module.zones.iter().map(|zone| zone.area_id).collect();
        let player = document.actor(document.player);
        for passage in module
            .passages
            .iter()
            .filter(|passage| passage.source == document.area_id)
        {
            if !areas.contains(&passage.destination) {
                let door = document
                    .objects
                    .iter()
                    .find(|object| object.id == passage.door)
                    .map_or("porte absente", |object| object.name.as_str());
                push(Finding {
                    kind: Kind::MissingDestination,
                    label: format!(
                        "La destination du passage « {door} » n’est pas dans ce module."
                    ),
                    subject: passage.door,
                });
            }
            match document.objects.iter().find(|object| {
                object.id == passage.door && matches!(object.kind, ObjectKind::Door { .. })
            }) {
                None => push(Finding {
                    kind: Kind::MissingDoor,
                    label: "La porte liée au passage est absente de cette carte.".into(),
                    subject: passage.door,
                }),
                Some(door) => {
                    if let Some(player) = player {
                        let dx = door.position.x - player.position.x;
                        let dy = door.position.y - player.position.y;
                        let dz = door.position.z - player.position.z;
                        let distance2 = dx * dx + dy * dy + dz * dz;
                        if distance2
                            > document.profile.interaction_range_m
                                * document.profile.interaction_range_m
                        {
                            push(Finding {
                                kind: Kind::OutOfRangeAtStart,
                                label: format!(
                                    "La porte « {} » est hors de portée depuis le point de départ. Le joueur peut éventuellement s’en approcher.",
                                    door.name
                                ),
                                subject: door.id,
                            });
                        }
                    }
                }
            }
        }
    }
    Report {
        findings,
        passages_checked: module.is_some(),
        physical_crossing_checked: false,
        truncated,
    }
}
