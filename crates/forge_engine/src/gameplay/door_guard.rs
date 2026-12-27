//! Compare isolated transaction previews without mutating the canonical session.
use forge_core::EntityId;
use forge_gameplay::{GameSession, ObjectKind};

/// Doors changed from open to closed by a complete preview transaction.
#[must_use]
pub fn newly_closed_doors(before: &GameSession, after: &GameSession) -> Vec<EntityId> {
    before
        .document()
        .objects
        .iter()
        .filter(|object| matches!(object.kind, ObjectKind::Door { .. }))
        .filter_map(|object| {
            let old = before.state().objects.get(&object.id)?;
            let new = after.state().objects.get(&object.id)?;
            (old.open && !new.open).then_some(object.id)
        })
        .collect()
}

/// A denied preview never mutates the canonical session or its journal.
pub fn door_closures_are_clear(
    before: &GameSession,
    after: &GameSession,
    mut clear: impl FnMut(EntityId) -> bool,
) -> bool {
    newly_closed_doors(before, after)
        .into_iter()
        .all(&mut clear)
}
