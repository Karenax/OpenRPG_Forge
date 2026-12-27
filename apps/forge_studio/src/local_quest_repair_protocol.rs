//! Local, provider-free preview and explicit approval of one quest-status repair.
use forge_core::ContentHash;
use forge_project::{
    assistant::{SourceChange, quest_repair::QuestStatusTarget, selection::Region},
    authoring::AuthoringState,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    ReadFacts {
        expected_head: ContentHash,
        quest: forge_core::EntityId,
    },
    Diagnose {
        expected_head: ContentHash,
    },
    Preview {
        expected_head: ContentHash,
        region: Region,
        target: QuestStatusTarget,
    },
    Apply {
        expected_review: ContentHash,
    },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub review_hash: Option<ContentHash>,
    pub changes: Vec<SourceChange>,
    pub authoring: Option<Box<AuthoringState>>,
    pub diagnostic: Option<forge_project::assistant::diagnostics::Report>,
    pub facts: Option<forge_project::assistant::quest_facts::FactSnapshot>,
    pub message: String,
}
