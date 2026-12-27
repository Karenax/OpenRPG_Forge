use forge_core::{AreaId, EntityId, ModuleId, Vec3};
use serde::{Deserialize, Serialize};

pub const GAMEPLAY_SCHEMA: &str = "forge.gameplay";
pub const GAMEPLAY_VERSION: u32 = 1;
pub const MAX_GAMEPLAY_ENTRIES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameplayDocument {
    pub schema: String,
    pub version: u32,
    pub module_id: ModuleId,
    pub area_id: AreaId,
    pub profile: RulesProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<crate::CreatorConfiguration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrative: Option<crate::NarrativeDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factions: Option<crate::FactionsDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<crate::SimulationDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripting: Option<crate::ScriptingDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cinematics: Option<crate::CinematicsDefinition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<crate::ZoneAudio>,
    pub player: EntityId,
    pub actors: Vec<ActorDefinition>,
    pub items: Vec<ItemDefinition>,
    pub objects: Vec<ObjectDefinition>,
    pub places: Vec<PlaceDefinition>,
    pub dialogues: Vec<DialogueDefinition>,
    pub quests: Vec<QuestDefinition>,
}

/// Explicit small Gate 3 profile, not conformance to the entire reference manual.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesProfile {
    pub id: String,
    pub version: u32,
    pub interaction_range_m: f32,
    pub attack_range_m: f32,
    pub attack_damage: u32,
    pub attack_stamina_cost: u32,
    pub max_stamina: u32,
    pub max_action_receipts: usize,
    pub max_events_per_tick: usize,
    /// Absent in older games. The legacy response remains byte-for-byte absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<EnvironmentRules>,
}

/// Overrides common to all areas sharing the same game profile.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentRules {
    pub version: u32,
    pub impact_damage_percent: u16,
    /// Zero follows the historic interaction range, in particular after editing it.
    pub flee_distance_m: f32,
}

impl Default for EnvironmentRules {
    fn default() -> Self {
        Self {
            version: 1,
            impact_damage_percent: 100,
            flee_distance_m: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorRole {
    Player,
    Friendly,
    Enemy,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorDefinition {
    pub id: EntityId,
    pub name: String,
    pub role: ActorRole,
    pub position: Vec3,
    pub max_vitality: u32,
    pub protection: u32,
    pub inventory_capacity: u32,
    pub dialogue: Option<EntityId>,
    pub patrol: Vec<Vec3>,
    pub flees_danger: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDefinition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<crate::ItemRules>,
    pub id: EntityId,
    pub name: String,
    pub max_stack: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectDefinition {
    pub id: EntityId,
    pub name: String,
    pub position: Vec3,
    pub kind: ObjectKind,
    pub physics: ObjectPhysics,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObjectKind {
    Pickup {
        item: EntityId,
        quantity: u32,
    },
    Door {
        initially_open: bool,
    },
    Container {
        definition: crate::ContainerDefinition,
    },
    Prop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectPhysics {
    #[serde(default = "default_half_extents")]
    pub body_half_extents_m: Vec3,
    pub mass_kg: f32,
    pub pushable: bool,
    pub throwable: bool,
    pub break_energy_j: Option<f32>,
    pub supports: Vec<EntityId>,
    pub flammable: bool,
    pub heat_damage_per_tick: u32,
}

fn default_half_extents() -> Vec3 {
    Vec3::new(0.5, 0.5, 0.5)
}

impl Default for ObjectPhysics {
    fn default() -> Self {
        Self {
            body_half_extents_m: default_half_extents(),
            mass_kg: 0.0,
            pushable: false,
            throwable: false,
            break_energy_j: None,
            supports: Vec::new(),
            flammable: false,
            heat_damage_per_tick: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceDefinition {
    pub id: EntityId,
    pub name: String,
    pub position: Vec3,
    pub links: Vec<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestStatus {
    Available,
    Active,
    Completed,
    Failed,
}

impl QuestStatus {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Available => "À découvrir",
            Self::Active => "En cours",
            Self::Completed => "Terminée",
            Self::Failed => "Échec",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    Relation {
        observer: EntityId,
        subject: EntityId,
        comparison: crate::NarrativeComparison,
        threshold: i16,
    },
    Variable {
        variable: EntityId,
        comparison: crate::NarrativeComparison,
        value: crate::NarrativeValue,
    },
    All {
        conditions: Vec<Condition>,
    },
    Any {
        conditions: Vec<Condition>,
    },
    Always,
    Quest {
        quest: EntityId,
        status: QuestStatus,
    },
    HasItem {
        item: EntityId,
        quantity: u32,
    },
    LacksItem {
        item: EntityId,
    },
    ActorDefeated {
        actor: EntityId,
    },
    ObjectDestroyed {
        object: EntityId,
    },
}

impl GameplayDocument {
    /// Whether this document requires the module API that supports item absence.
    /// Script `If` instructions currently compare typed variables, not `Condition`.
    #[must_use]
    pub fn uses_lacks_item_condition(&self) -> bool {
        fn contains(condition: &Condition) -> bool {
            match condition {
                Condition::LacksItem { .. } => true,
                Condition::All { conditions } | Condition::Any { conditions } => {
                    conditions.iter().any(contains)
                }
                _ => false,
            }
        }
        self.dialogues
            .iter()
            .flat_map(|dialogue| &dialogue.nodes)
            .flat_map(|node| &node.choices)
            .any(|choice| contains(&choice.condition))
            || self.narrative.as_ref().is_some_and(|narrative| {
                narrative.quests.iter().any(|flow| {
                    flow.failure_condition.as_ref().is_some_and(contains)
                        || flow
                            .solutions
                            .iter()
                            .any(|solution| contains(&solution.condition))
                })
            })
            || self.simulation.as_ref().is_some_and(|simulation| {
                simulation
                    .abilities
                    .iter()
                    .any(|ability| contains(&ability.condition))
                    || simulation
                        .encounters
                        .iter()
                        .any(|encounter| contains(&encounter.condition))
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DialogueEffect {
    SetVariable {
        variable: EntityId,
        value: crate::NarrativeValue,
    },
    CompleteQuestSolution {
        quest: EntityId,
        solution: EntityId,
    },
    FailQuest {
        quest: EntityId,
    },
    AcceptQuest {
        quest: EntityId,
    },
    CompleteQuest {
        quest: EntityId,
    },
    SetDoor {
        object: EntityId,
        open: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueChoice {
    pub id: EntityId,
    pub text: String,
    pub condition: Condition,
    pub effects: Vec<DialogueEffect>,
    pub next: Option<EntityId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueNode {
    pub id: EntityId,
    pub text: String,
    pub choices: Vec<DialogueChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueDefinition {
    pub id: EntityId,
    pub start: EntityId,
    pub nodes: Vec<DialogueNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestDefinition {
    pub id: EntityId,
    pub name: String,
    pub giver: EntityId,
    pub required_item: EntityId,
    pub required_quantity: u32,
    pub reward_item: Option<EntityId>,
    pub reward_quantity: u32,
}

impl GameplayDocument {
    /// Derived cooperative players inherit the authored player's acquired
    /// abilities unless a player-specific assignment exists. The persisted
    /// document and its functional hash do not need a second assignment.
    #[must_use]
    pub fn ability_ids_for(&self, actor: EntityId) -> &[EntityId] {
        let Some(simulation) = &self.simulation else {
            return &[];
        };
        if let Some(abilities) = simulation.actor_abilities.get(&actor) {
            return abilities;
        }
        if actor != self.player
            && self
                .actor(actor)
                .is_some_and(|definition| definition.role == ActorRole::Player)
        {
            return simulation
                .actor_abilities
                .get(&self.player)
                .map_or(&[], Vec::as_slice);
        }
        &[]
    }
}
