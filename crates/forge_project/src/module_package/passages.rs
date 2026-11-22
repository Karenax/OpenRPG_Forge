//! Authored, directed links between areas of one module.
use forge_core::{AreaId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Link from an authored door to the destination's authored player start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModulePassage {
    pub source: AreaId,
    pub door: EntityId,
    pub destination: AreaId,
}

pub(crate) fn validate(
    passages: &[ModulePassage],
    areas: impl Iterator<Item = AreaId>,
) -> Result<(), &'static str> {
    if passages.is_empty() {
        return Ok(());
    }
    let areas: BTreeSet<_> = areas.collect();
    let mut doors = BTreeSet::new();
    for passage in passages {
        if passage.source == passage.destination
            || !areas.contains(&passage.source)
            || !areas.contains(&passage.destination)
        {
            return Err("a passage must connect two different areas of its module");
        }
        if !doors.insert((passage.source, passage.door)) {
            return Err("a door has more than one passage");
        }
    }
    Ok(())
}

pub(crate) fn validate_area(
    passages: &[ModulePassage],
    area: AreaId,
    gameplay: Option<&forge_gameplay::GameplayDocument>,
) -> Result<(), &'static str> {
    for passage in passages
        .iter()
        .filter(|passage| passage.source == area || passage.destination == area)
    {
        let document = gameplay.ok_or("passage area has no gameplay document")?;
        if passage.source == area
            && !document.objects.iter().any(|object| {
                object.id == passage.door
                    && matches!(object.kind, forge_gameplay::ObjectKind::Door { .. })
            })
        {
            return Err("passage source is not an authored door");
        }
    }
    Ok(())
}
