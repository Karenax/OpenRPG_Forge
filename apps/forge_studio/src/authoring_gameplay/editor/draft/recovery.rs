//! Serializes draft writes per form identity and never overwrites an unreviewed draft.
use crate::draft_recovery_protocol::{Reply, Request};
use forge_core::ContentHash;
use forge_project::workspace::draft_recovery::{DraftVersion, FormDraft, PendingDraftReview};
use leptos::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone)]
enum Stage {
    Checking,
    Ready(Option<ContentHash>),
    Choice(DraftVersion),
    Pending(PendingDraftReview),
    Failed(String),
}

#[derive(Clone)]
struct Row {
    stage: Stage,
    busy: bool,
    latest: FormDraft,
    last: Option<FormDraft>,
    may_write_clean: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Recovery {
    atelier: bool,
    rows: StoredValue<BTreeMap<String, Row>>,
    selected: RwSignal<Option<String>>,
    pub(super) epoch: RwSignal<u64>,
}

impl Recovery {
    pub(super) fn new() -> Self {
        Self {
            atelier: false,
            rows: StoredValue::new(BTreeMap::new()),
            selected: RwSignal::new(None),
            epoch: RwSignal::new(0),
        }
    }

    pub(super) fn for_atelier() -> Self {
        let mut recovery = Self::new();
        recovery.atelier = true;
        recovery
    }

    pub(super) fn observe(self, draft: FormDraft, durable: bool) {
        let Ok(key) = serde_json::to_string(&draft.identity) else {
            return;
        };
        if self.selected.get_untracked().as_ref() != Some(&key) {
            self.selected.set(Some(key.clone()));
        }
        let mut inspect = false;
        self.rows.update_value(|rows| {
            let row = rows.entry(key.clone()).or_insert_with(|| {
                inspect = true;
                Row {
                    stage: Stage::Checking,
                    busy: false,
                    latest: draft.clone(),
                    last: None,
                    may_write_clean: false,
                }
            });
            row.latest = draft;
            row.may_write_clean = durable;
        });
        if inspect {
            let identity = self
                .rows
                .with_value(|rows| rows[&key].latest.identity.clone());
            let inspect_key = key.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let key = inspect_key;
                let result = invoke(self.atelier, Request::Inspect { identity }).await;
                self.rows.update_value(|rows| {
                    if let Some(row) = rows.get_mut(&key) {
                        apply_inspection(row, result);
                    }
                });
                self.epoch.update(|n| *n = n.wrapping_add(1));
                self.flush(key);
            });
        }
        self.flush(key);
    }

    fn flush(self, key: String) {
        let mut save = None;
        self.rows.update_value(|rows| {
            if let Some(row) = rows.get_mut(&key) {
                if let Stage::Ready(expected) = &row.stage
                    && !row.busy
                    && row.last.as_ref() != Some(&row.latest)
                    && (row.latest.fields != row.latest.baseline
                        || row.may_write_clean && row.last.is_some())
                {
                    row.busy = true;
                    save = Some((*expected, row.latest.clone()));
                }
            }
        });
        if let Some((expected, sent)) = save {
            wasm_bindgen_futures::spawn_local(async move {
                let result = invoke(
                    self.atelier,
                    Request::Save {
                        expected,
                        draft: Box::new(sent.clone()),
                    },
                )
                .await;
                self.rows.update_value(|rows| {
                    if let Some(row) = rows.get_mut(&key) {
                        row.busy = false;
                        match result {
                            Ok(Reply::Saved { hash }) => {
                                row.stage = Stage::Ready(Some(hash));
                                row.last = Some(sent);
                            }
                            Ok(_) => {
                                row.stage =
                                    Stage::Failed("Réponse de sauvegarde inattendue.".into())
                            }
                            Err(error) => row.stage = Stage::Failed(error),
                        }
                    }
                });
                self.epoch.update(|n| *n = n.wrapping_add(1));
                self.flush(key);
            });
        }
    }

    pub(super) fn choice(self) -> Option<DraftVersion> {
        let _ = self.epoch.get();
        let key = self.selected.get()?;
        self.rows.with_value(|rows| match &rows.get(&key)?.stage {
            Stage::Choice(version) => Some(version.clone()),
            _ => None,
        })
    }

    pub(super) fn error(self) -> Option<String> {
        let _ = self.epoch.get();
        let key = self.selected.get()?;
        self.rows.with_value(|rows| match &rows.get(&key)?.stage {
            Stage::Failed(error) => Some(error.clone()),
            _ => None,
        })
    }

    pub(super) fn pending(self) -> Option<PendingDraftReview> {
        let _ = self.epoch.get();
        let key = self.selected.get()?;
        self.rows.with_value(|rows| match &rows.get(&key)?.stage {
            Stage::Pending(review) => Some(review.clone()),
            _ => None,
        })
    }

    pub(super) fn retry(self) {
        let Some(key) = self.selected.get_untracked() else {
            return;
        };
        self.rows.update_value(|rows| {
            if rows
                .get(&key)
                .is_some_and(|row| matches!(row.stage, Stage::Failed(_)))
            {
                rows.remove(&key);
            }
        });
        self.selected.set(None);
        self.epoch.update(|n| *n = n.wrapping_add(1));
    }

    pub(super) fn review_pending(self) {
        let Some(key) = self.selected.get_untracked() else {
            return;
        };
        let identity = self
            .rows
            .with_value(|rows| rows.get(&key).map(|row| row.latest.identity.clone()));
        let Some(identity) = identity else { return };
        self.rows.update_value(|rows| {
            if let Some(row) = rows.get_mut(&key) {
                row.stage = Stage::Checking;
            }
        });
        self.epoch.update(|n| *n = n.wrapping_add(1));
        wasm_bindgen_futures::spawn_local(async move {
            let result = invoke(self.atelier, Request::ReviewPending { identity }).await;
            self.rows.update_value(|rows| {
                if let Some(row) = rows.get_mut(&key) {
                    row.stage = match result {
                        Ok(Reply::Pending { review }) => Stage::Pending(*review),
                        Ok(_) => Stage::Failed("Réponse de reprise inattendue.".into()),
                        Err(error) => Stage::Failed(error),
                    };
                }
            });
            self.epoch.update(|n| *n = n.wrapping_add(1));
        });
    }

    pub(super) fn resolve_pending(self, promote: bool) {
        let Some(key) = self.selected.get_untracked() else {
            return;
        };
        let request = self.rows.with_value(|rows| {
            let row = rows.get(&key)?;
            let Stage::Pending(review) = &row.stage else {
                return None;
            };
            Some(Request::ResolvePending {
                identity: row.latest.identity.clone(),
                saved: review.saved.as_ref().map(|version| version.hash),
                pending: review.pending.hash,
                promote,
            })
        });
        let Some(request) = request else { return };
        let identity = self
            .rows
            .with_value(|rows| rows[&key].latest.identity.clone());
        self.rows.update_value(|rows| {
            if let Some(row) = rows.get_mut(&key) {
                row.stage = Stage::Checking;
            }
        });
        self.epoch.update(|n| *n = n.wrapping_add(1));
        wasm_bindgen_futures::spawn_local(async move {
            let result = match invoke(self.atelier, request).await {
                Ok(Reply::Resolved) => invoke(self.atelier, Request::Inspect { identity }).await,
                Ok(_) => Err("Réponse de reprise inattendue.".into()),
                Err(error) => Err(error),
            };
            self.rows.update_value(|rows| {
                if let Some(row) = rows.get_mut(&key) {
                    apply_inspection(row, result);
                }
            });
            self.epoch.update(|n| *n = n.wrapping_add(1));
            self.flush(key);
        });
    }

    /// The caller has either restored the offered fields or explicitly kept the current fields.
    pub(super) fn accept(self) {
        let Some(key) = self.selected.get_untracked() else {
            return;
        };
        self.rows.update_value(|rows| {
            if let Some(row) = rows.get_mut(&key) {
                if let Stage::Choice(version) = row.stage.clone() {
                    row.stage = Stage::Ready(Some(version.hash));
                    // The next observation stores the user's explicit choice, including a clean form.
                    row.last = version.draft;
                    row.may_write_clean = true;
                }
            }
        });
        self.epoch.update(|n| *n = n.wrapping_add(1));
    }
}

fn apply_inspection(row: &mut Row, result: Result<Reply, String>) {
    row.stage = match result {
        Ok(Reply::Inspected {
            version: Some(version),
        }) if version
            .draft
            .as_ref()
            .is_some_and(|draft| draft.fields != draft.baseline) =>
        {
            Stage::Choice(*version)
        }
        Ok(Reply::Inspected {
            version: Some(version),
        }) => {
            let version = *version;
            row.last = version.draft;
            Stage::Ready(Some(version.hash))
        }
        Ok(Reply::Inspected { version: None }) => Stage::Ready(None),
        Ok(_) => Stage::Failed("Réponse de reprise inattendue.".into()),
        Err(error) => Stage::Failed(error),
    };
}

async fn invoke(atelier: bool, request: Request) -> Result<Reply, String> {
    let command = if atelier {
        crate::StudioCommand::Atelier {
            request: Box::new(crate::atelier_protocol::Request::Recovery {
                request: Box::new(request),
            }),
        }
    } else {
        crate::StudioCommand::DraftRecovery {
            request: Box::new(request),
        }
    };
    match crate::web::invoke_tauri(&command).await? {
        crate::StudioResponse::DraftRecovery { reply } => Ok(*reply),
        crate::StudioResponse::Rejected { reason } => Err(reason),
        _ => Err("Réponse de reprise inattendue.".into()),
    }
}
