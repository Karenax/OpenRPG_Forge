//! Requests for the local recent-project index; never mutate project documents.
use forge_core::{ContentHash, ProjectId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    List,
    InspectPath {
        path: String,
    },
    AddPath {
        expected: Option<ContentHash>,
        id: ProjectId,
        path: String,
        archive_hash: ContentHash,
    },
    RememberCurrent {
        expected: Option<ContentHash>,
        id: ProjectId,
    },
    Relocate {
        expected: Option<ContentHash>,
        id: ProjectId,
        path: String,
    },
    OpenNext {
        expected: Option<ContentHash>,
        id: ProjectId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: ProjectId,
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    pub path: String,
    pub archive_hash: ContentHash,
    pub projects: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub revision: Option<ContentHash>,
    pub entries: Vec<Entry>,
    pub active: Option<ProjectId>,
    pub restart_required: bool,
    pub preview: Option<Preview>,
}
