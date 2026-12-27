//! Read-only resolution of a selection against the current map and visible authoring surfaces.
use forge_core::{AreaId, EntityId, Vec3};
use forge_gameplay::{CreatorSurface, GameplayDocument};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstanceKind {
    Actor,
    Object,
    Place,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InstanceTarget {
    pub area: AreaId,
    pub id: EntityId,
    pub kind: InstanceKind,
    pub position: Vec3,
}

pub(crate) fn resolve(source: &GameplayDocument, id: EntityId) -> Option<InstanceTarget> {
    let (kind, position) = if source.surface_visible(CreatorSurface::Actors)
        && let Some(actor) = source.actor(id)
    {
        (InstanceKind::Actor, actor.position)
    } else if source.surface_visible(CreatorSurface::Objects)
        && let Some(object) = source.object(id)
    {
        (InstanceKind::Object, object.position)
    } else if source.surface_visible(CreatorSurface::Places) {
        (
            InstanceKind::Place,
            source.places.iter().find(|place| place.id == id)?.position,
        )
    } else {
        return None;
    };
    position.is_finite().then_some(InstanceTarget {
        area: source.area_id,
        id,
        kind,
        position,
    })
}

pub(crate) fn entries(source: &GameplayDocument, kind: InstanceKind) -> Vec<(EntityId, String)> {
    let rows = match kind {
        InstanceKind::Actor if source.surface_visible(CreatorSurface::Actors) => source
            .actors
            .iter()
            .map(|v| (v.id, v.name.clone(), v.position))
            .collect(),
        InstanceKind::Object if source.surface_visible(CreatorSurface::Objects) => source
            .objects
            .iter()
            .map(|v| (v.id, v.name.clone(), v.position))
            .collect(),
        InstanceKind::Place if source.surface_visible(CreatorSurface::Places) => source
            .places
            .iter()
            .map(|v| (v.id, v.name.clone(), v.position))
            .collect(),
        _ => Vec::new(),
    };
    labels(rows)
}

/// Distinguish names within one tree category using locations and stable identity order.
pub(crate) fn labels(entries: Vec<(EntityId, String, Vec3)>) -> Vec<(EntityId, String)> {
    let mut groups = std::collections::BTreeMap::<String, Vec<(EntityId, String)>>::new();
    let mut positions = std::collections::BTreeMap::new();
    for (id, name, position) in &entries {
        let location = format!(
            "X {:.1}, Y {:.1}, Z {:.1} m",
            position.x + 0.0,
            position.y + 0.0,
            position.z + 0.0
        );
        groups
            .entry(name.trim().to_lowercase())
            .or_default()
            .push((*id, location.clone()));
        positions.insert(*id, location);
    }
    entries
        .into_iter()
        .map(|(id, name, _)| {
            let group = &groups[&name.trim().to_lowercase()];
            if group.len() == 1 {
                return (id, name);
            }
            let location = &positions[&id];
            let mut overlaps: Vec<_> = group
                .iter()
                .filter(|(_, pos)| pos == location)
                .map(|(id, _)| *id)
                .collect();
            overlaps.sort();
            let suffix = if overlaps.len() > 1 {
                overlaps
                    .iter()
                    .position(|other| *other == id)
                    .map_or_else(String::new, |n| format!(" · Repère {}", n + 1))
            } else {
                String::new()
            };
            (id, format!("{name} · {location}{suffix}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::ModuleId;

    fn id(name: &str) -> EntityId {
        EntityId::deterministic(name)
    }
    fn source() -> GameplayDocument {
        serde_json::from_value(serde_json::json!({
            "schema":"forge.gameplay", "version":1, "module_id":ModuleId::deterministic("selection"),
            "area_id":AreaId::deterministic("selection"),
            "profile":{"id":"selection","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,
                "attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
            "player":id("player"), "actors":[
                {"id":id("mara-a"),"name":"Mara","role":"friendly","position":{"x":1,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false},
                {"id":id("mara-b"),"name":"Mara","role":"friendly","position":{"x":2,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":null,"patrol":[],"flees_danger":false}],
            "items":[],"objects":[],"places":[],"dialogues":[],"quests":[]
        })).unwrap()
    }

    #[test]
    fn selection_resolves_identity_and_area_after_filter_or_removal() {
        let mut source = source();
        let first = resolve(&source, id("mara-a")).unwrap();
        let second = resolve(&source, id("mara-b")).unwrap();
        assert_ne!(first.id, second.id);
        assert_ne!(first.position, second.position);
        source.actors.retain(|actor| actor.id != first.id);
        assert!(resolve(&source, first.id).is_none());
        assert_eq!(resolve(&source, second.id), Some(second));
        source.area_id = AreaId::deterministic("other-area");
        assert_ne!(resolve(&source, second.id).unwrap().area, second.area);
        let mut creator = source.creator_configuration();
        creator
            .surfaces
            .retain(|surface| *surface != CreatorSurface::Actors);
        source.creator = Some(creator);
        assert!(resolve(&source, second.id).is_none());
    }

    #[test]
    fn homonyms_are_distinguished_without_exposing_identity() {
        let mut source = source();
        let before = entries(&source, InstanceKind::Actor);
        assert_ne!(before[0].1, before[1].1);
        source.actors[1].position = source.actors[0].position;
        let labels = entries(&source, InstanceKind::Actor);
        assert!(labels.iter().all(|(_, label)| label.contains("Repère")));
        assert_ne!(labels[0].1, labels[1].1);
        source.actors.truncate(1);
        assert_eq!(entries(&source, InstanceKind::Actor)[0].1, "Mara");
    }
}
