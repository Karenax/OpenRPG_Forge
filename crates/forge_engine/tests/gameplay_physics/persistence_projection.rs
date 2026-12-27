use super::{app, app_with_save, fixture};
use bevy::prelude::{App, Entity, Mesh3d, Transform};
use bevy_rapier3d::prelude::Collider;
use forge_core::{EntityId, bytes_sha256};
use forge_engine::{DomainEntityId, gameplay::GameplayRuntime};
use forge_gameplay::GameplayDocument;
use std::collections::BTreeMap;

fn projected(app: &mut App) -> BTreeMap<EntityId, (Entity, Transform)> {
    let world = app.world_mut();
    let mut query = world.query::<(Entity, &DomainEntityId, &Transform, &Mesh3d, &Collider)>();
    query
        .iter(world)
        .map(|(entity, id, transform, _, _)| (id.0, (entity, *transform)))
        .collect()
}

#[test]
fn source_reopens_with_same_domain_ids_in_a_different_ecs_allocation() {
    let (document, ids) = fixture();
    document.validate().unwrap();
    let source = serde_json::to_vec(&document).unwrap();
    let source_hash = bytes_sha256(&source);
    let mut first = app(document, source_hash);
    first.update();
    let first_projection = projected(&mut first);
    assert_eq!(first_projection.len(), 4);
    for id in [ids.enemy, ids.falling, ids.support, ids.held] {
        assert!(first_projection.contains_key(&id));
    }
    let first_source = serde_json::to_vec(
        first
            .world()
            .resource::<GameplayRuntime>()
            .session()
            .document(),
    )
    .unwrap();
    assert_eq!(bytes_sha256(&first_source), source_hash);

    // Deserialize only the source and allocate unrelated entities before startup.
    let reopened: GameplayDocument = serde_json::from_slice(&source).unwrap();
    let mut second = app_with_save(reopened, source_hash, None);
    for _ in 0..64 {
        second.world_mut().spawn_empty();
    }
    second.update();
    let second_projection = projected(&mut second);
    assert_eq!(
        first_projection.keys().collect::<Vec<_>>(),
        second_projection.keys().collect::<Vec<_>>()
    );
    for id in [ids.enemy, ids.falling, ids.support, ids.held] {
        assert_ne!(first_projection[&id].0, second_projection[&id].0);
    }
    // The support and its neighboring supported object remain unchanged.
    for id in [ids.support, ids.held] {
        assert_eq!(first_projection[&id].1, second_projection[&id].1);
    }
    let second_source = serde_json::to_vec(
        second
            .world()
            .resource::<GameplayRuntime>()
            .session()
            .document(),
    )
    .unwrap();
    assert_eq!(second_source, source);
    assert_eq!(bytes_sha256(&second_source), source_hash);
}
