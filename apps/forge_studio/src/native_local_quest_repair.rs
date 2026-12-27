//! Deterministic local proposal, using the same scope, preview and approval as the assistant.
use forge_core::{ContentHash, EntityId};
use forge_project::assistant::{
    PlanReview,
    planning::{PlanProposal, PlannedOperation},
    quest_repair::QuestStatusTarget,
    selection::{Region, Selection, SelectionScope},
};
use forge_studio_frontend::local_quest_repair_protocol::{Reply, Request};
use std::sync::{Mutex, OnceLock};

struct Review {
    scope: SelectionScope,
    review: PlanReview,
}
fn pending() -> &'static Mutex<Option<Review>> {
    static REVIEW: OnceLock<Mutex<Option<Review>>> = OnceLock::new();
    REVIEW.get_or_init(|| Mutex::new(None))
}

pub fn execute(request: Request) -> Result<Reply, String> {
    match request {
        Request::ReadFacts {
            expected_head,
            quest,
        } => read_facts(expected_head, quest),
        Request::Diagnose { expected_head } => diagnose(expected_head),
        Request::Preview {
            expected_head,
            region,
            target,
        } => preview(expected_head, region, target),
        Request::Apply { expected_review } => apply(expected_review),
        Request::Cancel => {
            *pending().lock().map_err(|_| "Relecture indisponible")? = None;
            Ok(Reply {
                review_hash: None,
                changes: Vec::new(),
                authoring: None,
                diagnostic: None,
                facts: None,
                message: "Correction abandonnée.".into(),
            })
        }
    }
}

fn read_facts(expected_head: ContentHash, quest: EntityId) -> Result<Reply, String> {
    super::with_authoring_host(|host| {
        let state = host.execute(forge_project::authoring::AuthoringRequest::Inspect)?;
        let head = state
            .zone_head
            .as_ref()
            .ok_or("Ouvrez une carte avant de relire la quête")?;
        let facts = forge_project::assistant::quest_facts::inspect(head, expected_head, &[quest])?;
        Ok(Reply {
            review_hash: None,
            changes: Vec::new(),
            authoring: None,
            diagnostic: None,
            facts: Some(facts),
            message: "Faits relus depuis la carte courante, sans modification.".into(),
        })
    })
}

fn diagnose(expected_head: ContentHash) -> Result<Reply, String> {
    super::with_authoring_host(|host| {
        let state = host.execute(forge_project::authoring::AuthoringRequest::Inspect)?;
        let head = state
            .zone_head
            .as_ref()
            .ok_or("Ouvrez une carte avant le contrôle")?;
        if head.content_hash()? != expected_head {
            return Err("La carte a changé ; relancez le contrôle".into());
        }
        let document = head
            .corrections
            .gameplay
            .as_deref()
            .ok_or("Cette carte n’a pas de contenu RPG")?;
        let workspace = host
            .execute_workspace(forge_project::authoring::workspace::WorkspaceHostRequest::Inspect)
            .ok()
            .and_then(|state| state.head);
        let module = workspace.as_ref().and_then(|workspace| {
            workspace
                .projects
                .iter()
                .flat_map(|project| &project.modules)
                .find(|module| {
                    module
                        .zones
                        .iter()
                        .any(|zone| zone.area_id == document.area_id)
                })
        });
        let diagnostic = forge_project::assistant::diagnostics::inspect(document, module);
        Ok(Reply {
            review_hash: None,
            changes: Vec::new(),
            authoring: None,
            diagnostic: Some(diagnostic),
            facts: None,
            message: "Contrôle local terminé, sans modification.".into(),
        })
    })
}

fn preview(
    expected_head: ContentHash,
    region: Region,
    target: QuestStatusTarget,
) -> Result<Reply, String> {
    let mut pending = pending().lock().map_err(|_| "Relecture indisponible")?;
    super::with_authoring_host(|host| {
        let state = host.execute(forge_project::authoring::AuthoringRequest::Inspect)?;
        if state.playtest_hash.is_some() {
            return Err("Quittez le jeu avant de préparer une correction".into());
        }
        let head = state
            .zone_head
            .as_ref()
            .ok_or("Ouvrez une carte avant de préparer une correction")?;
        if head.content_hash()? != expected_head {
            return Err("La carte a changé ; examinez la condition à nouveau".into());
        }
        let scope = SelectionScope::new(
            head,
            &Selection {
                quest_statuses: vec![target.clone()],
                ..Selection::default()
            },
            region,
        )?;
        let plan = PlanProposal {
            context_hash: scope.context().content_hash()?,
            summary: "Rétablir l’état requis de cette solution".into(),
            missing_capabilities: vec![],
            operations: vec![PlannedOperation::RepairQuestStatus { target }],
        };
        let command = forge_core::CommandId::deterministic(format!(
            "forge/local-quest-repair/{}/{}",
            expected_head, plan.context_hash
        ));
        let request = plan.compile(head, &scope, command)?;
        let audit = forge_project::audit::AuditStamp::ai(
            "forge-controle-deterministe-local",
            super::utc_now_rfc3339()?,
        )?;
        let review = host.prepare_assistant(request, scope.policy(), audit)?;
        let hash = review.content_hash()?;
        let changes = review.changes().to_vec();
        *pending = Some(Review { scope, review });
        Ok(Reply {
            review_hash: Some(hash),
            changes,
            authoring: None,
            diagnostic: None,
            facts: None,
            message: "Aperçu prêt. Vérifiez la condition avant d’appliquer.".into(),
        })
    })
}

fn apply(expected_review: ContentHash) -> Result<Reply, String> {
    let mut pending = pending().lock().map_err(|_| "Relecture indisponible")?;
    super::with_authoring_host(|host| {
        let reviewed = pending.as_ref().ok_or("Préparez d’abord la correction")?;
        let approval = reviewed.review.approve(expected_review)?;
        let authoring =
            host.apply_assistant(reviewed.scope.policy(), &reviewed.review, &approval)?;
        *pending = None;
        Ok(Reply {
            review_hash: None,
            changes: Vec::new(),
            authoring: Some(Box::new(authoring)),
            diagnostic: None,
            facts: None,
            message: "Correction appliquée. Enregistrez la carte.".into(),
        })
    })
}
