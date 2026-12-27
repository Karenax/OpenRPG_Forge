//! What the native audio adapter can currently confirm, independent of user intent.
use bevy::prelude::Resource;
use forge_core::EntityId;
use forge_gameplay::SoundTarget;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpokenLine {
    /// Set from the range- and occlusion-filtered dialogue list.
    pub dialogue_actor: Option<EntityId>,
    /// None while a clip is muted, unavailable, buffering or already ended.
    pub audible: Option<SoundTarget>,
}

/// Ephemeral consequences are drained once per rendered frame. The persisted
/// action receipt and the last HUD notification are never replayed as sounds.
#[derive(bevy::prelude::Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundEffect {
    pub area: forge_core::AreaId,
    pub object: EntityId,
}

impl SoundEffect {
    pub(super) fn from_event(
        area: forge_core::AreaId,
        event: &forge_gameplay::GameplayEvent,
    ) -> Option<Self> {
        use forge_gameplay::GameplayEvent;
        let (GameplayEvent::PickedUp { object, .. }
        | GameplayEvent::DoorChanged { object, .. }
        | GameplayEvent::ItemTransferred { object, .. }
        | GameplayEvent::ContainerLocked { object, .. }
        | GameplayEvent::Destroyed { object }
        | GameplayEvent::Burning { object, .. }
        | GameplayEvent::Released { object }) = *event
        else {
            return None;
        };
        Some(Self { area, object })
    }
}
