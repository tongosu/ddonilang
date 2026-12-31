use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value as JsonValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentlineWorkflowErrorKind {
    Input,
    Runtime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentlineWorkflowError {
    pub kind: CurrentlineWorkflowErrorKind,
    pub message: String,
}

impl CurrentlineWorkflowError {
    fn input(message: impl Into<String>) -> Self {
        Self {
            kind: CurrentlineWorkflowErrorKind::Input,
            message: message.into(),
        }
    }

    fn runtime(message: impl Into<String>) -> Self {
        Self {
            kind: CurrentlineWorkflowErrorKind::Runtime,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CurrentlineWorkflowResult {
    pub summary: JsonValue,
    pub context_json: String,
    pub stdout: String,
    pub(crate) human_output_display: Option<JsonValue>,
}

pub fn execute_currentline_with_supported_profile(
    cell_source: &str,
    source_path: &str,
    context_json: Option<&str>,
    source_profile_identity: &str,
) -> Result<CurrentlineWorkflowResult, CurrentlineWorkflowError> {
    let currentline = ddonirang_lang::apply_currentline_cell_v25(cell_source, context_json)
        .map_err(CurrentlineWorkflowError::input)?;
    let run = |source: &str| {
        crate::runtime_surface::run_summary_from_supported_source_profile(
            source, source_path, None, Some(source_profile_identity),
        ).map_err(CurrentlineWorkflowError::runtime)
    };
    let previous = currentline.previous_source.as_deref().map(run).transpose()?;
    let (mut summary, human_overrides) = crate::runtime_surface::run_summary_for_human_output(
        &currentline.project_source, source_path, None, source_profile_identity,
    ).map_err(|error| {
        let earlier = currentline.project_source.strip_suffix(cell_source).unwrap_or("");
        CurrentlineWorkflowError::runtime(cell_relative_error(&error, earlier, cell_source))
    })?;
    let previous_output = previous.as_ref().map(output_lines).unwrap_or_default();
    let new_output = output_lines(&summary).strip_prefix(previous_output).ok_or_else(|| {
        CurrentlineWorkflowError::input("E_CURRENTLINE_HISTORY_CHANGED: 이전 출력이 달라집니다. 전체 실행을 사용하세요.")
    })?.to_vec();
    let stdout = currentline_stdout(&new_output, previous_output.len(), &human_overrides, &summary["output_display"]);
    let human_output_display = if human_overrides.is_empty() {
        None
    } else {
        let rows: Vec<_> = summary["output_display"]["rows"].as_array().into_iter()
            .flatten()
            .filter_map(|row| {
                let line = row["line_no"].as_i64()?;
                let text = human_overrides.get(&line)?;
                Some(serde_json::json!({"madi":row["madi"], "line_no":line, "text":text}))
            }).collect();
        Some(serde_json::json!({
            "schema": "ddn.human-output-display.v1",
            "state_hash": summary["state_hash"],
            "rows": rows,
        }))
    };
    summary["output_log_texts"] = JsonValue::Array(new_output);
    Ok(CurrentlineWorkflowResult {
        summary,
        context_json: currentline.context_json,
        stdout,
        human_output_display,
    })
}

/// 이어 온 글 뒤에 새 글을 붙여 돌리므로 거부의 자리는 붙인 글에서 센 값이다.
/// 새 글 안의 자리만 새 글에서 센 값으로 옮기고, 앞 글을 가리키는 자리는 그대로 둔다.
fn cell_relative_error(error: &str, earlier: &str, cell: &str) -> String {
    if earlier.is_empty() {
        return error.to_owned();
    }
    let Ok(mut root) = serde_json::from_str::<JsonValue>(error) else {
        return error.to_owned();
    };
    let earlier_lines = earlier.matches('\n').count();
    let mut changed = false;
    let mut item = &mut root;
    loop {
        let span = item.get("source_span").and_then(|span| {
            let start = usize::try_from(span.get("start")?.as_u64()?).ok()?;
            let end = usize::try_from(span.get("end")?.as_u64()?).ok()?;
            Some((start.checked_sub(earlier.len())?, end.checked_sub(earlier.len())?))
        });
        if let Some((start, end)) = span {
            item["source_span"]["start"] = start.into();
            item["source_span"]["end"] = end.into();
            changed = true;
            // 읽다가, 살피다가, 자리 번호를 고르다가 낸 말은 줄 번호를 스스로 적는다.
            // 물림의 말은 사람이 쓴 글이라 건드리지 않는다.
            let field = |name: &str| item.get(name).and_then(JsonValue::as_str).unwrap_or("");
            let numbered = field("phase").ends_with("_parse") || field("code").starts_with("E_CHECK_")
                || field("message").contains("(FATAL:");
            let message = field("message").to_owned();
            if let (true, Some(before)) = (numbered, cell.get(..start)) {
                let line = before.matches('\n').count() + 1;
                let whole = line + earlier_lines;
                item["message"] = message
                    .replace(&format!("({whole}:"), &format!("({line}:"))
                    .replace(&format!("{whole}줄 끝"), &format!("{line}줄 끝"))
                    .into();
            }
        }
        let Some(cause) = item.get_mut("cause").filter(|cause| cause.is_object()) else { break };
        item = cause;
    }
    if changed { root.to_string() } else { error.to_owned() }
}

fn output_lines(summary: &JsonValue) -> &[JsonValue] {
    summary
        .get("output_log_texts")
        .and_then(JsonValue::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn currentline_stdout(
    lines: &[JsonValue], previous_count: usize,
    overrides: &std::collections::BTreeMap<i64, String>,
    display: &JsonValue,
) -> String {
    let display = (display["schema"] == "ddn.output-display.v1").then(|| &display["texts"]);
    let mut output = lines
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let text = value.as_str()?;
            let line = i64::try_from(previous_count + index + 1).ok();
            // Same order as `실행`: spoken exact text, display text, stored text.
            Some(line.and_then(|line| overrides.get(&line)).map(String::as_str)
                .or_else(|| display.and_then(|texts| texts[previous_count + index].as_str()))
                .unwrap_or(text))
        })
        .collect::<Vec<_>>()
        .join("\n");
    if !output.is_empty() {
        output.push('\n');
    }
    output
}

fn output_sidecar_path(
    target: &Path,
    kind: &str,
    index: usize,
) -> Result<PathBuf, CurrentlineWorkflowError> {
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        return Err(CurrentlineWorkflowError::input(format!(
            "E_CURRENTLINE_OUTPUT_PARENT {}",
            parent.display()
        )));
    }
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            CurrentlineWorkflowError::input(format!(
                "E_CURRENTLINE_OUTPUT_PATH {}",
                target.display()
            ))
        })?;
    Ok(parent.join(format!(
        ".{file_name}.ddn-{kind}-{}-{index}",
        std::process::id()
    )))
}

fn check_currentline_output_conflict(summary: &Path, context: &Path) -> Result<(), CurrentlineWorkflowError> {
    let same_target = summary == context;
    #[cfg(not(target_arch = "wasm32"))]
    let same_target = same_target || {
        use crate::artifact_output::resolved_artifact_target_key;
        let summary = resolved_artifact_target_key(summary).map_err(CurrentlineWorkflowError::input)?;
        let context = resolved_artifact_target_key(context).map_err(CurrentlineWorkflowError::input)?;
        summary == context
    };
    if same_target {
        return Err(CurrentlineWorkflowError::input(
            "E_CURRENTLINE_OUTPUT_CONFLICT summary/context targets must differ",
        ));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn preflight_currentline_paths(
    cell: &Path,
    context_input: Option<&Path>,
    summary: Option<&Path>,
    context_output: Option<&Path>,
) -> Result<(), CurrentlineWorkflowError> {
    use crate::artifact_output::existing_input_output_alias;

    if [summary, context_output].into_iter().flatten()
        .any(|output| existing_input_output_alias(cell, output))
        || summary.zip(context_input)
            .is_some_and(|(output, input)| existing_input_output_alias(input, output))
    {
        return Err(CurrentlineWorkflowError::input("E_CLI_OUTPUT_ALIASES_INPUT"));
    }
    if let (Some(summary), Some(context)) = (summary, context_output) {
        check_currentline_output_conflict(summary, context)?;
    }
    Ok(())
}

pub fn write_currentline_outputs_atomic(
    outputs: &[(PathBuf, String)],
) -> Result<(), CurrentlineWorkflowError> {
    if let [(first, _), (second, _)] = outputs {
        check_currentline_output_conflict(first, second)?;
    }
    struct PreparedOutput {
        target: PathBuf,
        temp: PathBuf,
        backup: PathBuf,
        had_existing: bool,
        installed: bool,
    }
    let mut prepared: Vec<PreparedOutput> = Vec::new();
    for (index, (target, _)) in outputs.iter().enumerate() {
        if target.is_dir() {
            return Err(CurrentlineWorkflowError::input(format!(
                "E_CURRENTLINE_OUTPUT_IS_DIRECTORY {}",
                target.display()
            )));
        }
        let temp = output_sidecar_path(target, "tmp", index)?;
        let backup = output_sidecar_path(target, "backup", index)?;
        if temp.exists() || backup.exists() {
            return Err(CurrentlineWorkflowError::input(format!(
                "E_CURRENTLINE_OUTPUT_RESIDUE {}",
                target.display()
            )));
        }
        prepared.push(PreparedOutput {
            target: target.clone(),
            temp,
            backup,
            had_existing: target.exists(),
            installed: false,
        });
    }
    for (index, (_, text)) in outputs.iter().enumerate() {
        if let Err(error) = fs::write(&prepared[index].temp, text.as_bytes()) {
            for item in &prepared {
                let _ = fs::remove_file(&item.temp);
            }
            return Err(CurrentlineWorkflowError::runtime(format!(
                "E_CURRENTLINE_OUTPUT_WRITE {} {error}",
                prepared[index].temp.display()
            )));
        }
    }
    for index in 0..prepared.len() {
        if prepared[index].had_existing {
            if let Err(error) = fs::rename(&prepared[index].target, &prepared[index].backup) {
                for item in prepared[..index].iter().rev() {
                    if item.had_existing && item.backup.exists() {
                        let _ = fs::rename(&item.backup, &item.target);
                    }
                }
                for item in &prepared {
                    let _ = fs::remove_file(&item.temp);
                }
                return Err(CurrentlineWorkflowError::runtime(format!(
                    "E_CURRENTLINE_OUTPUT_BACKUP {} {error}",
                    prepared[index].target.display()
                )));
            }
        }
    }
    for index in 0..prepared.len() {
        if let Err(error) = fs::rename(&prepared[index].temp, &prepared[index].target) {
            for item in prepared[..index].iter_mut().rev() {
                if item.installed {
                    let _ = fs::remove_file(&item.target);
                    item.installed = false;
                }
            }
            for item in prepared.iter().rev() {
                if item.had_existing && item.backup.exists() {
                    let _ = fs::rename(&item.backup, &item.target);
                }
                let _ = fs::remove_file(&item.temp);
            }
            return Err(CurrentlineWorkflowError::runtime(format!(
                "E_CURRENTLINE_OUTPUT_COMMIT {} {error}",
                prepared[index].target.display()
            )));
        }
        prepared[index].installed = true;
    }
    for item in &prepared {
        if item.backup.exists() {
            let _ = fs::remove_file(&item.backup);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejection_after_earlier_cells_points_into_the_new_cell() {
        let profile = crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY;
        let file = "이어서.ddn";
        let previous = execute_currentline_with_supported_profile("점수 := 3.\n점수 보여주기.\n", file, None, profile).unwrap();
        let reject = |cell: &str| {
            let error = execute_currentline_with_supported_profile(cell, file, Some(&previous.context_json), profile).unwrap_err();
            serde_json::from_str::<JsonValue>(&error.message).unwrap()
        };
        let cell = "몫 := 6 / (점수 - 3).\n몫 보여주기.\n";
        let running = reject(cell);
        let at = |field: &str| running["source_span"][field].as_u64().unwrap() as usize;
        assert_eq!(&cell[at("start")..at("end")], "점수 - 3", "{running}");
        let reading = reject("점수 보여주기\n다음 := .\n");
        assert!(reading["message"].as_str().unwrap().starts_with("1줄 끝에"), "{reading}");
        assert!(reading["message"].as_str().unwrap().contains("(1:8)"), "{reading}");
        assert_eq!(reading["cause"]["source_span"], reading["source_span"]);
        let checking = reject("하나 := 1.
없는것 보여주기.
");
        assert!(checking["message"].as_str().unwrap().contains("(2:1)"), "{checking}");
        let choosing = reject("하나 := 1.
판 := 차림[1, 2].
자리 := 5.
판[자리] 보여주기.
");
        assert!(choosing["message"].as_str().unwrap().contains("(4:2)"), "{choosing}");
    }

    #[test]
    fn earlier_spans_and_authored_words_are_not_moved() {
        let earlier = "가 := 1.\n";
        let whole = r#"{"code":"E","message":"(2:1) 그대로","phase":"runtime_execution","source_span":{"end":2,"start":0}}"#;
        assert_eq!(cell_relative_error(whole, earlier, "나 := 2."), whole);
        let later = r#"{"code":"E","message":"(2:1) 그대로","phase":"runtime_execution","source_span":{"end":14,"start":11}}"#;
        let moved: JsonValue = serde_json::from_str(&cell_relative_error(later, earlier, "나 := 2.")).unwrap();
        assert_eq!(moved["source_span"], serde_json::json!({"start":11 - earlier.len(), "end":14 - earlier.len()}));
        assert_eq!(moved["message"], "(2:1) 그대로");
        assert_eq!(cell_relative_error("E_PLAIN", earlier, ""), "E_PLAIN");
    }

    #[test]
    fn numeric_presentation_uses_global_line_owner_without_changing_cell_output() {
        let profile = crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY;
        let file = "currentline-presentation.ddn";
        let previous = execute_currentline_with_supported_profile(
            "(1/2) 보여주기.", file, None, profile,
        ).unwrap();
        assert_eq!(previous.stdout, "1/2\n");
        let next = execute_currentline_with_supported_profile(
            r#"("1/3") 보여주기. (0.1 + 0.2) 보여주기."#,
            file, Some(&previous.context_json), profile,
        ).unwrap();
        assert_eq!(next.stdout, "1/3\n0.3\n");
        assert_eq!(next.summary["output_log_texts"], serde_json::json!(["1/3", "3/10"]));
        assert!(next.summary.get("human_output_display").is_none());
        let presentation = next.human_output_display.unwrap();
        assert_eq!(presentation["state_hash"], next.summary["state_hash"]);
        assert_eq!(presentation["rows"][1]["line_no"], 3);
        assert_eq!(presentation["rows"][1]["text"], "0.3");
    }

    #[test]
    fn supported_currentline_executes_and_unknown_profile_fails_closed() {
        let source = "x := 15.\ny := 8.\n합 := x + y.\n합 보여주기.\n";
        let result = execute_currentline_with_supported_profile(
            source,
            "currentline-shared-workflow.ddn",
            None,
            crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
        )
        .expect("supported currentline");
        assert_eq!(result.stdout, "23\n");
        assert_eq!(result.summary["output_log_texts"][0], "23");

        let error = execute_currentline_with_supported_profile(
            source,
            "currentline-shared-workflow.ddn",
            None,
            "unknown-profile",
        )
        .expect_err("unknown profile must fail closed");
        assert!(error.message.contains("E_SOURCE_PROFILE_UNSUPPORTED"));
    }
}
