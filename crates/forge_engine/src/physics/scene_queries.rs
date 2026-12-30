//! Read-only Rapier queries also work before the first simulation step.
//! A held simulation has synchronized shapes but its simulation BVH may be empty.
use bevy_rapier3d::{
    parry::query::DefaultQueryDispatcher,
    prelude::{QueryFilter, RapierContext, RapierQueryPipeline},
    rapier::geometry::DefaultBroadPhase,
};

/// Reuse the live simulation index, or build a scoped Rapier index from its
/// synchronized colliders while held. Never integrate bodies, consume change
/// flags, or alter the simulation's contact pairs/events. One index serves the
/// whole batch of rays and is dropped at the end of the query scope.
pub(crate) fn with_queries<T>(
    context: &RapierContext<'_>,
    simulation_active: bool,
    filter: QueryFilter<'_>,
    query: impl FnOnce(RapierQueryPipeline<'_>) -> T,
) -> T {
    if simulation_active {
        return context.with_query_pipeline(filter, query);
    }
    let mut broad_phase = DefaultBroadPhase::new();
    for (handle, collider) in context.colliders.colliders.iter() {
        if collider.is_enabled() {
            broad_phase.set_aabb(
                &context.simulation.integration_parameters,
                handle,
                collider.compute_aabb(),
            );
        }
    }
    RapierQueryPipeline::new_scoped(
        &broad_phase,
        context.colliders,
        context.rigidbody_set,
        &filter,
        &DefaultQueryDispatcher,
        query,
    )
}

/// Observe a capsule against the actual synchronized editor colliders, including
/// a held world whose normal simulation BVH may not have been built yet.
/// Only colliders currently present are considered; this does not assert scene completeness.
pub fn cast_player_segment_observation(
    world: &mut bevy::prelude::World,
    feet: [[f32; 3]; 2],
    height: f32,
) -> Result<PlayerSegmentObservation, String> {
    cast_player_segment_inner(world, feet, height, true)
}

fn cast_player_segment_inner(
    world: &mut bevy::prelude::World,
    feet: [[f32; 3]; 2],
    height: f32,
    inspect_ambiguity: bool,
) -> Result<PlayerSegmentObservation, String> {
    use bevy::{
        ecs::system::SystemState,
        prelude::{Quat, Vec3},
    };
    use bevy_rapier3d::prelude::{Collider, ReadRapierContext, ShapeCastOptions};
    let radius = forge_gameplay::PLAYER_CAPSULE_RADIUS_M;
    let start = Vec3::from_array(feet[0]);
    let end = Vec3::from_array(feet[1]);
    let direction = end - start;
    if !height.is_finite()
        || !(radius * 2.0..=20.0).contains(&height)
        || !start.is_finite()
        || !end.is_finite()
        || !direction.is_finite()
        || direction.length_squared() <= f32::EPSILON
    {
        return Err("Trajet ou gabarit invalide.".into());
    }
    let capsule = Collider::capsule_y(height * 0.5 - radius, radius);
    let mut system = SystemState::<ReadRapierContext>::new(world);
    let contexts = system
        .get(world)
        .map_err(|_| "Collisions de l’éditeur indisponibles.")?;
    let context = contexts
        .single()
        .map_err(|_| "Collisions de l’éditeur indisponibles.")?;
    if context.colliders.colliders.len() > 8_192 {
        return Err(
            "Trop de collisions pour cette vérification ; le passage reste à contrôler.".into(),
        );
    }
    let hit = with_queries(
        &context,
        false,
        QueryFilter::default().exclude_sensors(),
        |queries| {
            queries.cast_shape(
                start + Vec3::Y * (height * 0.5),
                Quat::IDENTITY,
                direction,
                capsule.raw.as_ref(),
                ShapeCastOptions::with_max_time_of_impact(1.0),
            )
        },
    );
    let Some((entity, first)) = hit else {
        return Ok(PlayerSegmentObservation::Clear);
    };
    if !inspect_ambiguity {
        return Ok(PlayerSegmentObservation::Blocked(entity));
    }
    if !first.time_of_impact.is_finite() {
        return Err("Contact de passage non vérifiable.".into());
    }
    let next = with_queries(
        &context,
        false,
        QueryFilter::default()
            .exclude_sensors()
            .exclude_collider(entity),
        |queries| {
            queries.cast_shape(
                start + Vec3::Y * (height * 0.5),
                Quat::IDENTITY,
                direction,
                capsule.raw.as_ref(),
                ShapeCastOptions::with_max_time_of_impact(1.0),
            )
        },
    );
    // One millimetre in world distance, regardless of the segment length.
    let tolerance = 0.001 / direction.length();
    if next.is_some_and(|(_, next)| {
        !next.time_of_impact.is_finite() || next.time_of_impact <= first.time_of_impact + tolerance
    }) {
        Ok(PlayerSegmentObservation::Ambiguous)
    } else {
        Ok(PlayerSegmentObservation::Blocked(entity))
    }
}

/// Ephemeral collider observation, never serialized into a project or save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerSegmentObservation {
    Clear,
    Blocked(bevy::prelude::Entity),
    Ambiguous,
}

/// Compatibility wrapper for callers that only need clearance.
pub fn cast_player_segment(
    world: &mut bevy::prelude::World,
    feet: [[f32; 3]; 2],
    height: f32,
) -> Result<bool, String> {
    Ok(matches!(
        cast_player_segment_inner(world, feet, height, false)?,
        PlayerSegmentObservation::Clear
    ))
}

#[cfg(test)]
mod tests;
