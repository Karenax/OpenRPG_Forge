#![deny(unsafe_code)]
//! Authored definitions and simulation state are separate; no engine or UI handles.

mod ability_runtime;
mod actions;
mod audio;
mod blueprints;
mod campaign_inventory;
mod character_creation;
mod cinematic_ledger;
mod cinematic_runtime;
mod cinematic_validation;
mod cinematics;
mod container_ledger;
mod containers;
mod creator;
mod dialogue_diagnostics;
mod document;
mod environment;
mod equipment;
mod experience;
mod faction_ledger;
mod faction_observation;
mod faction_pursuit;
mod faction_runtime;
mod factions;
mod integrity;
mod item_sources;
mod module_creator;
mod narrative;
mod narrative_conditions;
mod narrative_edit;
mod narrative_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod native_storage;
mod party_combat;
mod presentation_edit;
mod rules;
mod save;
mod script_edit;
mod script_ledger;
mod script_runtime;
mod script_validation;
mod scripts;
mod simulation;
mod standard_character;
mod temporal;
mod temporal_clock;
mod temporal_edit;
mod temporal_integrity;
mod temporal_schedule;
mod temporal_validation;
mod trade_runtime;
mod validation;
mod village;
mod village_memory;
mod village_response;
mod village_stock;
mod workshop;

pub use actions::{DialogueOption, DialogueView};
pub use audio::*;
pub use blueprints::*;
pub use campaign_inventory::CampaignInventoryTransfer;
pub use character_creation::*;
pub use cinematics::*;
pub use containers::{
    ContainerContentItem, ContainerContentView, ContainerDefinition, ContainerState,
    MAX_INVENTORY_UNITS, TransferDirection,
};
pub use creator::*;
pub use dialogue_diagnostics::{
    DialogueDiagnostic, DialogueDiagnosticKind, analyze_dialogue, analyze_dialogue_in,
};
pub use document::*;
pub use environment::{
    ActorObservation, ContactObservation, ContactReceipt, DangerObservation, HeatExposure,
    ObjectObservation, PhysicsFrame, PhysicsFrameReceipt,
};
pub use equipment::{EquipmentDefinition, EquipmentSlot, EquippedItems, ItemRules};
pub use experience::{CampaignProgressionTransfer, EncounterPresence};
pub use faction_pursuit::{PursuitCandidate, PursuitMemory};
pub use factions::*;
pub use module_creator::{
    MAX_MODULE_CREATOR_BYTES, MODULE_CREATOR_SCHEMA, MODULE_CREATOR_VERSION, ModuleCreatorProfile,
};
pub use narrative::*;
pub use narrative_runtime::QuestJournalEntry;
pub use party_combat::*;
pub use rules::{RuleField, RuleKey, RuleUnit};
pub use save::linked_solo;
pub use save::linked_solo_v2;
pub use script_edit::{ScriptBranch, ScriptTreeLocation};
pub use scripts::{
    MAX_SCRIPT_DEPTH, MAX_SCRIPT_ITERATIONS, MAX_SCRIPT_MESSAGE_BYTES, MAX_SCRIPT_NODES,
    MAX_SCRIPT_STEPS, MAX_SCRIPTS, ScriptDefinition, ScriptDiagnostic, ScriptDiagnosticKind,
    ScriptInstruction, ScriptOperation, ScriptPermissions, ScriptingDefinition,
};
pub use simulation::*;
pub use standard_character::standard_character_profile;
pub use temporal::*;
pub use trade_runtime::*;
pub use village::*;
pub use village_memory::*;
pub use village_response::*;
pub use village_stock::*;
pub use workshop::*;

use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum GameplayError {
    #[error("invalid gameplay document: {0}")]
    InvalidDocument(String),
    #[error("gameplay reference missing: {0}")]
    MissingReference(String),
    #[error("action refused: {0}")]
    ActionRefused(String),
    #[error("script refused: {0:?}")]
    ScriptRefused(ScriptDiagnostic),
    #[error("save incompatible: {0}")]
    IncompatibleSave(String),
    #[error("gameplay codec: {0}")]
    Codec(String),
}
