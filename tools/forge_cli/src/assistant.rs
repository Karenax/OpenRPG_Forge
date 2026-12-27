//! Local authoring through the same scoped review and host as Studio.
use crate::CliError;
use forge_core::{AreaId, CommandId, ContentHash};
use forge_project::{
    assistant::{
        PlanReview,
        planning::PlanProposal,
        selection::{Region, Selection, SelectionScope},
    },
    audit::AuditStamp,
    authoring::{
        AuthoringRequest, AuthoringState, host::AuthoringHost, workspace::WorkspaceHostRequest,
    },
    zone_authoring::session::{ZoneAction, ZoneRequest},
};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

/// Explicit local selection. This file is reviewed by the CLI operator.
#[derive(Clone, Debug)]
pub struct AssistantScope {
    pub selection: Selection,
    pub region: Region,
}

fn failure(error: &(impl ToString + ?Sized)) -> CliError {
    CliError::Assistant(error.to_string())
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, CliError> {
    let file = File::open(path).map_err(|source| CliError::Read {
        path: path.into(),
        source,
    })?;
    let mut bytes = Vec::new();
    file.take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| CliError::Read {
            path: path.into(),
            source,
        })?;
    if bytes.len() > 256 * 1024 {
        return Err(failure("input exceeds 256 KiB"));
    }
    Ok(bytes)
}

pub fn read_scope(path: &Path) -> Result<AssistantScope, CliError> {
    let value: Value =
        serde_json::from_slice(&read_bounded(path)?).map_err(|error| failure(&error))?;
    let object = value
        .as_object()
        .ok_or_else(|| failure("scope must be an object"))?;
    if object.len() != 2 || !object.contains_key("selection") || !object.contains_key("region") {
        return Err(failure("scope requires only selection and region"));
    }
    Ok(AssistantScope {
        selection: serde_json::from_value(object["selection"].clone())
            .map_err(|error| failure(&error))?,
        region: serde_json::from_value(object["region"].clone())
            .map_err(|error| failure(&error))?,
    })
}

pub fn read_proposal(path: &Path) -> Result<PlanProposal, CliError> {
    PlanProposal::from_bytes(&read_bounded(path)?).map_err(|error| failure(&error))
}

/// Open only a pre-existing zone beneath the selected authoring root.
pub fn open(root: &Path, area: AreaId, managed: bool) -> Result<AuthoringHost, CliError> {
    let mut host = AuthoringHost::new(root).map_err(|error| failure(&error))?;
    if managed {
        host.execute_workspace(WorkspaceHostRequest::Open)
            .map_err(|error| failure(&error))?;
        host.execute(AuthoringRequest::OpenManaged { area_id: area })
            .map_err(|error| failure(&error))?;
    } else {
        host.execute(AuthoringRequest::Open { area_id: area })
            .map_err(|error| failure(&error))?;
    }
    Ok(host)
}

pub fn context(
    host: &mut AuthoringHost,
    scope: &AssistantScope,
) -> Result<SelectionScope, CliError> {
    let head = host
        .execute(AuthoringRequest::Inspect)
        .map_err(|error| failure(&error))?
        .zone_head
        .ok_or_else(|| failure("no active zone"))?;
    SelectionScope::new(&head, &scope.selection, scope.region).map_err(|error| failure(&error))
}

pub fn context_output(scope: &SelectionScope) -> Result<Value, CliError> {
    Ok(json!({
        "context": scope.context(),
        "context_hash": scope.context().content_hash().map_err(|error| failure(&error))?,
    }))
}

/// Preview has no source mutation. The exact audit and command ID are part of the review hash.
pub fn preview(
    host: &mut AuthoringHost,
    selection: &AssistantScope,
    proposal: &PlanProposal,
    command: CommandId,
    audit: AuditStamp,
) -> Result<(SelectionScope, PlanReview), CliError> {
    let scope = context(host, selection)?;
    let head = host
        .execute(AuthoringRequest::Inspect)
        .map_err(|error| failure(&error))?
        .zone_head
        .ok_or_else(|| failure("no active zone"))?;
    let request = proposal
        .compile(&head, &scope, command)
        .map_err(|error| failure(&error))?;
    let review = host
        .prepare_assistant(request, scope.policy(), audit)
        .map_err(|error| failure(&error))?;
    Ok((scope, review))
}

pub fn review_output(review: &PlanReview) -> Result<Value, CliError> {
    Ok(json!({
        "review_hash": review.content_hash().map_err(|error| failure(&error))?,
        "changes": review.changes(),
        "command_id": review.receipt().request.command_id,
        "base_revision": review.receipt().request.expected_revision,
        "audit": review.receipt().audit,
    }))
}

pub fn state_summary(state: &AuthoringState) -> Result<Value, CliError> {
    let head = state
        .zone_head
        .as_ref()
        .ok_or_else(|| failure("no active zone"))?;
    Ok(json!({
        "head_hash": head.content_hash().map_err(|error| failure(&error))?,
        "revision": head.revision,
        "receipt": state.zone_receipt.as_ref().map(|receipt| &receipt.request.command_id),
    }))
}

/// Approval is explicit and bound to the freshly recomputed native review.
pub fn apply(
    host: &mut AuthoringHost,
    scope: &SelectionScope,
    review: &PlanReview,
    approved_hash: ContentHash,
) -> Result<AuthoringState, CliError> {
    let approval = review
        .approve(approved_hash)
        .map_err(|error| failure(&error))?;
    let state = host
        .apply_assistant(scope.policy(), review, &approval)
        .map_err(|error| failure(&error))?;
    host.execute(AuthoringRequest::Save)
        .map_err(|error| failure(&error))?;
    Ok(state)
}

/// History uses the same zone command and host checks as the Studio.
pub fn history(
    host: &mut AuthoringHost,
    expected_head: ContentHash,
    command: CommandId,
    audit: AuditStamp,
    redo: bool,
) -> Result<AuthoringState, CliError> {
    let head = host
        .execute(AuthoringRequest::Inspect)
        .map_err(|error| failure(&error))?
        .zone_head
        .ok_or_else(|| failure("no active zone"))?;
    if head.content_hash().map_err(|error| failure(&error))? != expected_head {
        return Err(failure("zone changed; inspect the current revision"));
    }
    let request = ZoneRequest {
        command_id: command,
        expected_hash: expected_head,
        expected_revision: head.revision,
        action: if redo {
            ZoneAction::Redo
        } else {
            ZoneAction::Undo
        },
    };
    host.execute_with_audit(
        AuthoringRequest::PreviewZone {
            request: request.clone(),
        },
        audit.clone(),
    )
    .map_err(|error| failure(&error))?;
    let state = host
        .execute_with_audit(AuthoringRequest::ApplyZone { request }, audit)
        .map_err(|error| failure(&error))?;
    host.execute(AuthoringRequest::Save)
        .map_err(|error| failure(&error))?;
    Ok(state)
}
