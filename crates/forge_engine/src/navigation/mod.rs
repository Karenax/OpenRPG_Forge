//! Derived navigation for the existing gameplay/KCC schedule.
mod cache;
mod curved_obstacles;
mod geometry;
mod reachable;
mod runtime;
#[cfg(target_arch = "wasm32")]
mod worker;
use bevy::prelude::*;
pub use cache::{
    ActorNavigationObservation, NavigationRuntime, NavigationStatus, NavigationTileObservation,
    RouteDiagnostic,
};
pub use forge_navigation::{AgentProfile, AreaVolume, PROVIDER_SOURCE_SHA256, TileKey};
pub(crate) use runtime::{guard, refresh};
use std::collections::BTreeMap;

/// Editor-only host for the ordinary navigation publication pipeline without gameplay actors.
/// Install only in a viewport that does not install `GameplayPlugin`.
pub struct EditorNavigationInspectionPlugin;
impl Plugin for EditorNavigationInspectionPlugin {
    fn build(&self, app: &mut App) {
        use bevy_rapier3d::prelude::PhysicsSet;
        fn refresh_editor(world: &mut World) {
            let navigation = world.resource::<NavigationRuntime>();
            if navigation.inspection.is_some() || !navigation.tiles.is_empty() {
                refresh(world);
            }
        }
        app.init_resource::<NavigationRuntime>()
            .init_resource::<NavigationPolicy>()
            .add_systems(FixedUpdate, refresh_editor.after(PhysicsSet::Writeback));
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, SystemSet)]
pub enum NavigationSet {
    Guard,
    Refresh,
}

/// Derived traversal areas/costs from a canonical document. Mutation requires
/// a new source hash/revision and invalidates affected cached geometry.
#[derive(Resource, Clone, Debug, Default)]
pub struct NavigationPolicy {
    source_hash: String,
    revision: u64,
    areas: Vec<AreaVolume>,
    costs: BTreeMap<u8, f32>,
}
impl NavigationPolicy {
    #[must_use]
    pub fn source_hash(&self) -> &str {
        &self.source_hash
    }
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }
    #[must_use]
    pub fn areas(&self) -> &[AreaVolume] {
        &self.areas
    }
    pub fn replace(
        &mut self,
        source_hash: String,
        areas: Vec<AreaVolume>,
        costs: BTreeMap<u8, f32>,
    ) -> Result<(), String> {
        if source_hash.len() != 64
            || !source_hash.bytes().all(|c| c.is_ascii_hexdigit())
            || areas.len() > 256
            || costs.values().any(|v| !v.is_finite() || *v <= 0.0)
        {
            return Err("invalid canonical navigation policy".into());
        }
        for area in &areas {
            area.validate()?;
        }
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or("navigation policy revision exhausted")?;
        self.source_hash = source_hash;
        self.areas = areas;
        self.costs = costs;
        Ok(())
    }
}
