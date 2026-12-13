use serde_json::{json, Value as JsonValue};

const EMPTY_PROGRAM: &str = "매마디:움직씨 := {}.";

#[derive(Debug, Clone)]
pub struct CurrentLineResult {
    pub previous_source: Option<String>,
    pub project_source: String,
    pub context_json: String,
}

/// Assemble authored cells. The execution frontdoor must validate the entire
/// candidate before publishing this context.
pub fn apply_currentline_cell_v25(
    cell_source: &str,
    context_json: Option<&str>,
) -> Result<CurrentLineResult, String> {
    let mut cells = cells_from_context(context_json)?;
    let previous_source = (!cells.is_empty()).then(|| cells.join("\n"));
    if !cell_source.trim().is_empty() {
        cells.push(cell_source.to_owned());
    }
    let project_source = if cells.is_empty() {
        EMPTY_PROGRAM.to_owned()
    } else {
        cells.join("\n")
    };
    let context_json = json!({
        "schema": "ddn.currentline.session.v1",
        "cells": cells,
    })
    .to_string();
    Ok(CurrentLineResult { previous_source, project_source, context_json })
}

fn cells_from_context(context_json: Option<&str>) -> Result<Vec<String>, String> {
    let Some(raw) = context_json.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(Vec::new());
    };
    let value: JsonValue =
        serde_json::from_str(raw).map_err(|err| format!("E_CURRENTLINE_CONTEXT_JSON {err}"))?;
    let mut cells = Vec::new();
    if let Some(prelude) = value.get("prelude_source").and_then(JsonValue::as_str) {
        if !prelude.trim().is_empty() {
            cells.push(prelude.to_string());
        }
    }
    if let Some(items) = value.get("cells").and_then(JsonValue::as_array) {
        for item in items {
            if let Some(cell) = item.as_str() {
                if !cell.trim().is_empty() {
                    cells.push(cell.to_string());
                }
            }
        }
    }
    Ok(cells)
}
