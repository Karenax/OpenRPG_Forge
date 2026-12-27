//! Only the model-facing addition uses aliases. Never rewrite prose, narrative
//! values or existing project documents. Forward references are allowed.
use forge_core::{ContentHash, EntityId};
use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) fn resolve(
    content: &mut Value,
    scope_hash: ContentHash,
    player: EntityId,
) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    visit(content, &mut |value, declaration| {
        if declaration {
            let key = value.as_str().ok_or("Missing content key")?;
            if !super::valid_key(key)
                || key.parse::<EntityId>().is_ok()
                || !keys.insert(key.to_owned())
            {
                return Err("Invalid or duplicate content key".into());
            }
        }
        Ok(())
    })?;
    visit(content, &mut |value, _| {
        let key = value.as_str().ok_or("Invalid content reference")?;
        let id = if key == "@player" {
            player
        } else if keys.contains(key) {
            EntityId::deterministic(format!("forge/assistant/{scope_hash}/content/{key}"))
        } else {
            return Err("Unknown content key".into());
        };
        *value = Value::String(id.to_string());
        Ok(())
    })
}

fn visit(
    value: &mut Value,
    field: &mut impl FnMut(&mut Value, bool) -> Result<(), String>,
) -> Result<(), String> {
    match value {
        Value::Array(values) => {
            for child in values {
                visit(child, field)?;
            }
        }
        Value::Object(object) => {
            for (name, child) in object {
                match name.as_str() {
                    "observer" | "subject" | "definition" | "scope" => {
                        return Err("Field outside the model addition schema".into());
                    }
                    "id" => field(child, true)?,
                    "quest" | "item" | "actor" | "object" | "variable" | "solution"
                    | "dialogue" | "start" | "next" | "giver" | "required_item" | "reward_item"
                        if !child.is_null() =>
                    {
                        field(child, false)?;
                    }
                    "links" | "supports" | "prerequisites" => {
                        for reference in
                            child.as_array_mut().ok_or("Expected content references")?
                        {
                            field(reference, false)?;
                        }
                    }
                    _ => visit(child, field)?,
                }
            }
        }
        _ => {}
    }
    Ok(())
}
