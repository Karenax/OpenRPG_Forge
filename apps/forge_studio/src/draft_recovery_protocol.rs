//! Presentation-only draft recovery messages. Paths remain native.
use forge_core::ContentHash;
use forge_project::workspace::draft_recovery::{
    DraftIdentity, DraftVersion, FormDraft, PendingDraftReview,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Inspect {
        identity: DraftIdentity,
    },
    Save {
        expected: Option<ContentHash>,
        draft: Box<FormDraft>,
    },
    ReviewPending {
        identity: DraftIdentity,
    },
    ResolvePending {
        identity: DraftIdentity,
        saved: Option<ContentHash>,
        pending: ContentHash,
        promote: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Inspected { version: Option<Box<DraftVersion>> },
    Saved { hash: ContentHash },
    Pending { review: Box<PendingDraftReview> },
    Resolved,
}

#[cfg(test)]
mod tests {
    use super::Reply;

    #[test]
    fn inspected_reply_keeps_its_existing_json_shape() {
        let empty = serde_json::json!({"status":"inspected","version":null});
        let populated = serde_json::json!({"status":"inspected","version":{
            "hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "draft":null,"error":null
        }});
        for value in [empty, populated] {
            let reply: Reply = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(reply).unwrap(), value);
        }
    }
}
