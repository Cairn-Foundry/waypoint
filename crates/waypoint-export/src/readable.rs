// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Custom field values as a person or a model reads them: option names and actor handles, not ids.

use serde_json::Value;
use waypoint_api::{Actor, CustomField, FieldType};

/// The readable form of a stored value; unknown ids are kept as they are rather than dropped.
pub fn field_value(field: &CustomField, value: &Value, actors: &[Actor]) -> Value {
    let option = |id: &Value| -> Value {
        id.as_str()
            .and_then(|id| field.options.iter().find(|option| option.id == id))
            .map_or_else(|| id.clone(), |option| Value::String(option.name.clone()))
    };
    match field.field_type {
        FieldType::Select => option(value),
        FieldType::MultiSelect => match value {
            Value::Array(ids) => Value::Array(ids.iter().map(option).collect()),
            other => other.clone(),
        },
        FieldType::Actor => value
            .as_str()
            .and_then(|id| actors.iter().find(|actor| actor.id == id))
            .map_or_else(|| value.clone(), |actor| Value::String(actor.handle.clone())),
        _ => value.clone(),
    }
}

/// Every value of a ticket, keyed by field key, in key order.
pub fn field_values(
    fields: &[CustomField],
    values: &std::collections::BTreeMap<String, Value>,
    actors: &[Actor],
) -> std::collections::BTreeMap<String, Value> {
    values
        .iter()
        .map(|(key, value)| {
            let readable = fields
                .iter()
                .find(|field| field.key == *key)
                .map_or_else(|| value.clone(), |field| field_value(field, value, actors));
            (key.clone(), readable)
        })
        .collect()
}
