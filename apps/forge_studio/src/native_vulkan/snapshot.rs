//! Both directions use the same validated Forge zone revision.
use forge_project::{
    authoring::{AuthoringRequest, host::AuthoringHost},
    zone_authoring::session::{ZoneAction, ZoneRequest},
};
pub(crate) fn capture(
    host: &mut AuthoringHost,
    expected: forge_core::ContentHash,
) -> Result<Vec<u8>, String> {
    let state = host.execute(AuthoringRequest::Inspect)?;
    let head = state.zone_head.ok_or("Ouvrez une carte dans le Studio.")?;
    if head.content_hash()? != expected || state.playtest_hash.is_some() {
        return Err("La révision a changé. Rouvrez la carte avant de passer à Vulkan.".into());
    }
    host.game_archive(expected)
}

/// Reconstruct both histories with the common archive reader. Only the new
/// operations can leave this boundary. The host generates its own IDs, audit,
/// inverses and revisions, including for Undo/Redo.
pub(crate) fn proposals(
    original: &[u8],
    returned: &[u8],
) -> Result<std::collections::VecDeque<ZoneRequest>, String> {
    use forge_project::zone_authoring::session::ZoneEditSession;
    let mut replay = ZoneEditSession::from_archive_bytes(original)?;
    let edited = ZoneEditSession::from_archive_bytes(returned)?;
    let start = replay.audit().len();
    if edited.head().base != replay.head().base || !edited.audit().starts_with(replay.audit()) {
        return Err("Historique incompatible. La carte et le brouillon restent séparés.".into());
    }
    let mut steps = std::collections::VecDeque::new();
    for entry in &edited.audit()[start..] {
        let active = replay.head();
        let hash = active.content_hash()?;
        if entry.request.expected_hash != hash
            || entry.request.expected_revision != active.revision
            || entry.base_change.is_some()
            || !matches!(
                entry.request.action,
                ZoneAction::Edit(_) | ZoneAction::Undo | ZoneAction::Redo
            )
            || (matches!(entry.request.action, ZoneAction::Edit(_))
                && entry.applied.gameplay != active.corrections.gameplay)
        {
            return Err("Cette opération Vulkan modifierait la base ou les données de jeu.".into());
        }
        let request = ZoneRequest {
            command_id: forge_core::CommandId::deterministic(format!(
                "studio-vulkan:{hash}:{}",
                entry.resulting_hash
            )),
            expected_revision: active.revision,
            expected_hash: hash,
            action: entry.request.action.clone(),
        };
        let receipt = replay.execute(&request)?;
        if receipt.resulting_hash != entry.resulting_hash
            || receipt.resulting_revision != entry.resulting_revision
            || receipt.applied != entry.applied
            || receipt.inverse != entry.inverse
        {
            return Err("Le rejeu Vulkan ne reproduit pas la retouche.".into());
        }
        steps.push_back(request);
    }
    if replay.head() != edited.head() {
        return Err("La carte renvoyée diffère des commandes vérifiées.".into());
    }
    Ok(steps)
}

pub(crate) fn verify_active(host: &mut AuthoringHost, request: &ZoneRequest) -> Result<(), String> {
    let state = host.execute(AuthoringRequest::Inspect)?;
    let head = state.zone_head.ok_or("La carte est fermée.")?;
    if head.content_hash()? != request.expected_hash
        || head.revision != request.expected_revision
        || state.playtest_hash.is_some()
    {
        return Err(
            "La carte a changé. La revue est interrompue et le brouillon Vulkan est conservé."
                .into(),
        );
    }
    Ok(())
}
