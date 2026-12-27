//! Runtime reuse of the author's river meshes after their terrain is admitted.
use bevy::{app::AppExit, prelude::*};
use forge_core::ContentHash;
use forge_engine::authoring_water::{self, AuthoringWaterPlugin, PreparedAuthoringWater};
use forge_project::{TerrainDocument, zone_authoring::ZoneAuthoringHead};

#[derive(Resource)]
struct PendingRivers {
    head: ContentHash,
    terrain: ContentHash,
    batch: Option<PreparedAuthoringWater>,
}

pub(super) fn install(
    app: &mut App,
    head: &ZoneAuthoringHead,
    terrain: &TerrainDocument,
) -> Result<(), String> {
    if head.corrections.rivers.as_ref().is_none_or(Vec::is_empty) {
        return Ok(());
    }
    let batch = PreparedAuthoringWater::prepare(head)?;
    let terrain_hash = terrain.content_hash().map_err(|error| error.to_string())?;
    if batch.terrain_hash() != terrain_hash {
        return Err("River water and runtime terrain projections differ".into());
    }
    app.add_plugins(AuthoringWaterPlugin)
        .insert_resource(PendingRivers {
            head: batch.source_hash(),
            terrain: terrain_hash,
            batch: Some(batch),
        })
        .add_systems(Update, publish_when_ready);
    Ok(())
}

fn publish_when_ready(world: &mut World) {
    let Some(pending) = world.get_resource::<PendingRivers>() else {
        return;
    };
    if pending.batch.is_none() {
        return;
    }
    if let Some(error) = world
        .get_resource::<forge_engine::cell_streaming::CellStreamingStats>()
        .and_then(|stats| stats.last_error.as_ref())
    {
        bevy::log::error!("River terrain streaming failed: {error}");
        world.write_message(AppExit::error());
        return;
    }
    if !authoring_water::terrain_accepted(world, pending.terrain) {
        return;
    }
    let mut pending = world.resource_mut::<PendingRivers>();
    let head = pending.head;
    let Some(batch) = pending.batch.take() else {
        return;
    };
    if let Err(error) = authoring_water::replace(world, head, batch) {
        bevy::log::error!("River water installation failed: {error}");
        world.write_message(AppExit::error());
    }
}
