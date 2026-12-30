//! Explicitly selected reference data. Unmodelled talent effects stay locked.
use crate::{
    AttributeRule, CharacterCreationProfile, LevelReward, PracticeStep, SkillRule, TalentRankRule,
    TalentRule,
};
use std::collections::{BTreeMap, BTreeSet};

const HANDBOOK: &str = include_str!("../../../docs/design/OPENRPG_FORGE_PLAYER_HANDBOOK_FR.md");

/// Prepare the documented reference profile for an author to complete.
/// Origins, silhouettes and the deferred-talent decision are game-specific.
#[must_use]
pub fn standard_character_profile() -> CharacterCreationProfile {
    let attributes = [
        "force",
        "dexterite",
        "constitution",
        "intelligence",
        "volonte",
        "perception",
        "presence",
    ]
    .into_iter()
    .map(|id| {
        (
            id.to_owned(),
            AttributeRule {
                minimum: 3,
                maximum: 8,
            },
        )
    })
    .collect();
    let mut skills = BTreeMap::<String, SkillRule>::new();
    let mut in_reference = false;
    for line in HANDBOOK.lines() {
        if line == "## Référentiel des 42 compétences" {
            in_reference = true;
            continue;
        }
        if in_reference && line.starts_with("## ") {
            break;
        }
        if !in_reference || !line.starts_with('|') {
            continue;
        }
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        if fields.len() < 5 {
            continue;
        }
        let Some(id) = fields[3]
            .strip_prefix('`')
            .and_then(|v| v.strip_suffix('`'))
        else {
            continue;
        };
        skills.insert(
            id.to_owned(),
            SkillRule {
                name: fields[2].to_owned(),
                family: fields[1].to_owned(),
                attributes: BTreeSet::new(),
                acquisitions: BTreeMap::new(),
            },
        );
    }
    let mut skill_id: Option<String> = None;
    for line in HANDBOOK.lines() {
        if line.starts_with("#### ") {
            skill_id = line
                .split_once('`')
                .and_then(|(_, tail)| tail.split_once('`'))
                .map(|(id, _)| id.to_owned())
                .filter(|id| skills.contains_key(id));
        } else if line.starts_with("### ") || line.starts_with("## ") {
            skill_id = None;
        }
        if let Some(id) = &skill_id
            && let Some(text) = line.strip_prefix("- **")
            && let Some((score, tail)) = text.split_once(" — ")
            && let Ok(score) = score.parse::<u32>()
            && let Some((name, _)) = tail.split_once(":**")
        {
            if let Some(skill) = skills.get_mut(id) {
                skill
                    .acquisitions
                    .insert(score, format!("{id}:{}", name.trim()));
            }
        }
        if let Some(id) = &skill_id
            && let Some(text) = line.strip_prefix("**Attributs :**")
            && let Some(skill) = skills.get_mut(id)
        {
            for (name, key) in [
                ("Force", "force"),
                ("Dextérité", "dexterite"),
                ("Constitution", "constitution"),
                ("Intelligence", "intelligence"),
                ("Volonté", "volonte"),
                ("Perception", "perception"),
                ("Présence", "presence"),
            ] {
                if text.contains(name) {
                    skill.attributes.insert(key.into());
                }
            }
        }
    }
    let mut talents = BTreeMap::new();
    let mut family = String::new();
    let mut in_catalogue = false;
    for line in HANDBOOK.lines() {
        if line == "## Mobilité" {
            in_catalogue = true;
        }
        if !in_catalogue {
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            family = heading.to_owned();
        }
        if !line.starts_with('|') {
            continue;
        }
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        if fields.len() < 8 {
            continue;
        }
        let Ok(number) = fields[1].parse::<u32>() else {
            continue;
        };
        if !(1..=100).contains(&number) {
            continue;
        }
        let Some(name) = fields[2]
            .strip_prefix("**")
            .and_then(|v| v.split_once("**"))
            .map(|(name, _)| name)
        else {
            continue;
        };
        let count = if fields[3].starts_with("III") {
            3
        } else if fields[3].starts_with("II") {
            2
        } else {
            1
        };
        let rank = TalentRankRule {
            cost: 1,
            skills: BTreeMap::new(),
            attributes: BTreeMap::new(),
            talents: BTreeMap::new(),
            knowledge: BTreeSet::new(),
            doctrines: BTreeSet::new(),
            description: format!("{} Limites : {}", fields[5], fields[6]),
            unresolved_requirements: vec![format!(
                "Prérequis et effets à intégrer : {}",
                fields[4]
            )],
            effect: None,
        };
        let mut ranks = vec![rank; count];
        // Only parse direct conjunctive references; alternatives and doctrines
        // remain visible and locked until represented explicitly.
        for condition in fields[4].split(';').map(str::trim) {
            let Some((label, values)) = condition.rsplit_once(' ') else {
                continue;
            };
            let values: Option<Vec<u32>> =
                values.split('/').map(|value| value.parse().ok()).collect();
            let Some(values) = values.filter(|values| values.len() == count) else {
                continue;
            };
            let attribute = match label {
                "FOR" => Some("force"),
                "DEX" => Some("dexterite"),
                "CON" => Some("constitution"),
                "INT" => Some("intelligence"),
                "VOL" => Some("volonte"),
                "PER" => Some("perception"),
                "PRE" => Some("presence"),
                _ => None,
            };
            let skill = skills
                .iter()
                .find_map(|(id, skill)| (skill.name == label).then_some(id.clone()));
            for (index, rank) in ranks.iter_mut().enumerate() {
                if let Some(attribute) = attribute {
                    rank.attributes.insert(attribute.into(), values[index]);
                } else if let Some(skill) = &skill {
                    rank.skills.insert(skill.clone(), values[index]);
                }
            }
        }
        talents.insert(
            format!("talent_{number:03}"),
            TalentRule {
                name: name.to_owned(),
                family: family.clone(),
                ranks,
            },
        );
        if number == 100 {
            break;
        }
    }
    for (id, attribute) in [("talent_031", "constitution"), ("talent_032", "dexterite")] {
        if let Some(talent) = talents.get_mut(id) {
            for (index, rank) in talent.ranks.iter_mut().enumerate() {
                rank.skills
                    .insert("marksmanship".into(), [25, 45, 65][index.min(2)]);
                rank.attributes
                    .insert(attribute.into(), [4, 6, 8][index.min(2)]);
                rank.unresolved_requirements = vec!["Effet en jeu à raccorder".into()];
                if id == "talent_032" {
                    let reduction = [25, 50, 75][index.min(2)];
                    rank.effect = Some(crate::TalentEffect::MovementAccuracy {
                        walking_reduction_percent: reduction,
                        lateral_reduction_percent: reduction,
                    });
                    rank.unresolved_requirements.clear();
                }
            }
        }
    }
    let practice = (1..=100)
        .map(|target| {
            let current = target - 1;
            let difficulty = match target {
                25 => Some(18),
                45 => Some(22),
                65 => Some(26),
                85 => Some(30),
                _ => None,
            };
            let milestones = match target {
                10 => 1,
                25 => 2,
                45 => 3,
                65 => 4,
                85 => 5,
                _ => 0,
            };
            (
                target,
                PracticeStep {
                    traces: 5 + current / 5 + current * current / 400,
                    minimum_difficulty: difficulty,
                    milestones,
                },
            )
        })
        .collect();
    let level_rewards = (2..=20_u32)
        .map(|level| {
            let threshold = level * level + 3 * level - 4;
            (
                threshold,
                LevelReward {
                    talent_points: u32::from(level % 2 == 0),
                    attribute_points: u32::from(level % 4 == 0),
                },
            )
        })
        .collect();
    CharacterCreationProfile {
        version: 1,
        attributes,
        attribute_budget: 40,
        attribute_ceiling: 10,
        origins: ["À définir".to_owned()].into_iter().collect(),
        skills,
        primary_count: 6,
        secondary_count: 6,
        primary_value: 10,
        secondary_value: 5,
        bonus_value: 5,
        movement_penalties: Default::default(),
        initial_talent_points: 1,
        initial_milestones: 6,
        practice,
        level_rewards,
        quest_practice: BTreeMap::new(),
        talents,
        allow_deferred_talent: true,
        appearances: [("À définir".to_owned(), BTreeSet::new())]
            .into_iter()
            .collect(),
    }
}
