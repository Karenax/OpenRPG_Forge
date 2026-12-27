//! Authored, directed links between areas of one module.
use forge_core::{AreaId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Versioned arrival, encoded in millimetres and thousandths of a degree.
/// Fixed units keep identity and replay independent of floating-point JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassageArrival {
    pub version: u8,
    pub position_mm: [i32; 3],
    pub facing_millidegrees: i32,
}

impl PassageArrival {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.version != 1
            || self
                .position_mm
                .iter()
                .any(|v| v.unsigned_abs() > 1_000_000_000)
            || self.facing_millidegrees.unsigned_abs() > 360_000
        {
            return Err("invalid passage arrival");
        }
        Ok(())
    }
}

/// Link from an authored door to the destination's authored player start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModulePassage {
    pub source: AreaId,
    pub door: EntityId,
    pub destination: AreaId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_quest: Option<EntityId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival: Option<PassageArrival>,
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
        if let Some(arrival) = passage.arrival {
            arrival.validate()?;
        }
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
            && passage
                .required_quest
                .is_some_and(|quest| document.quest(quest).is_none())
        {
            return Err("passage prerequisite quest is absent from the source area");
        }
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
