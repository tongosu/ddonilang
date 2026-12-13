use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct StateTransitionFailureJson {
    code: String,
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    state_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guard_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    check_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    param_name: Option<String>,
    message: String,
}

fn collect_state_transition_failure_events(err: &str) -> Vec<StateTransitionFailureJson> {
    err.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if let Some(check_name) = trimmed.strip_prefix("E_STATE_TRANSITION_CHECK_FAILED: ") {
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_CHECK_FAILED".to_string(),
                    kind: "check_failed".to_string(),
                    state_name: None,
                    guard_name: None,
                    check_name: Some(check_name.trim().to_string()),
                    action_name: None,
                    param_name: None,
                    message: trimmed.to_string(),
                });
            }
            if let Some(check_name) = trimmed.strip_prefix("E_STATE_TRANSITION_CHECK_UNRESOLVED: ")
            {
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_CHECK_UNRESOLVED".to_string(),
                    kind: "check_unresolved".to_string(),
                    state_name: None,
                    guard_name: None,
                    check_name: Some(check_name.trim().to_string()),
                    action_name: None,
                    param_name: None,
                    message: trimmed.to_string(),
                });
            }
            if let Some(guard_name) = trimmed.strip_prefix("E_STATE_TRANSITION_GUARD_UNRESOLVED: ")
            {
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_GUARD_UNRESOLVED".to_string(),
                    kind: "guard_unresolved".to_string(),
                    state_name: None,
                    guard_name: Some(guard_name.trim().to_string()),
                    check_name: None,
                    action_name: None,
                    param_name: None,
                    message: trimmed.to_string(),
                });
            }
            if let Some(state_name) = trimmed.strip_prefix("E_STATE_TRANSITION_GUARD_REJECTED: ") {
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_GUARD_REJECTED".to_string(),
                    kind: "guard_rejected".to_string(),
                    state_name: Some(state_name.trim().to_string()),
                    guard_name: None,
                    check_name: None,
                    action_name: None,
                    param_name: None,
                    message: trimmed.to_string(),
                });
            }
            if let Some(action_name) =
                trimmed.strip_prefix("E_STATE_TRANSITION_ACTION_UNRESOLVED: ")
            {
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_ACTION_UNRESOLVED".to_string(),
                    kind: "action_unresolved".to_string(),
                    state_name: None,
                    guard_name: None,
                    check_name: None,
                    action_name: Some(action_name.trim().to_string()),
                    param_name: None,
                    message: trimmed.to_string(),
                });
            }
            if let Some(action_name) = trimmed.strip_prefix("E_STATE_TRANSITION_ACTION_ABORTED: ") {
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_ACTION_ABORTED".to_string(),
                    kind: "action_aborted".to_string(),
                    state_name: None,
                    guard_name: None,
                    check_name: None,
                    action_name: Some(action_name.trim().to_string()),
                    param_name: None,
                    message: trimmed.to_string(),
                });
            }
            if let Some(rest) = trimmed.strip_prefix("E_STATE_TRANSITION_ACTION_ARG_UNRESOLVED: ") {
                let (action_name, param_name) = rest.split_once(':')?;
                return Some(StateTransitionFailureJson {
                    code: "E_STATE_TRANSITION_ACTION_ARG_UNRESOLVED".to_string(),
                    kind: "action_arg_unresolved".to_string(),
                    state_name: None,
                    guard_name: None,
                    check_name: None,
                    action_name: Some(action_name.trim().to_string()),
                    param_name: Some(param_name.trim().to_string()),
                    message: trimmed.to_string(),
                });
            }
            None
        })
        .collect()
}

pub fn write_state_transition_failure_report(err: &str, path: &str) -> Result<(), String> {
    let rows = collect_state_transition_failure_events(err);
    if rows.is_empty() {
        return Ok(());
    }
    let mut report = serde_json::Map::new();
    report.insert(
        "schema".to_string(),
        serde_json::Value::String("ddn.state_transition_failure_report.v1".to_string()),
    );
    report.insert(
        "count".to_string(),
        serde_json::Value::Number(serde_json::Number::from(rows.len() as u64)),
    );
    report.insert(
        "failures".to_string(),
        serde_json::to_value(rows)
            .map_err(|e| format!("state transition failure report 직렬화 실패: {e}"))?,
    );
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(report))
        .map_err(|e| format!("state transition failure report 직렬화 실패: {e}"))?;
    std::fs::write(path, format!("{text}\n"))
        .map_err(|e| format!("state transition failure report 쓰기 실패: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_transition_failure_report_collects_expected_error_rows() {
        let rows = collect_state_transition_failure_events(
            "E_STATE_TRANSITION_CHECK_FAILED: 전이_실패\n\
noise\n\
E_STATE_TRANSITION_CHECK_UNRESOLVED: 전이_안전\n\
E_STATE_TRANSITION_GUARD_UNRESOLVED: 막혀서\n\
E_STATE_TRANSITION_GUARD_REJECTED: 빨강\n\
E_STATE_TRANSITION_ACTION_UNRESOLVED: 기록\n\
E_STATE_TRANSITION_ACTION_ABORTED: 기록\n\
E_STATE_TRANSITION_ACTION_ARG_UNRESOLVED: 기록:다음상태",
        );
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].code, "E_STATE_TRANSITION_CHECK_FAILED");
        assert_eq!(rows[0].kind, "check_failed");
        assert_eq!(rows[0].check_name.as_deref(), Some("전이_실패"));
        assert_eq!(rows[1].code, "E_STATE_TRANSITION_CHECK_UNRESOLVED");
        assert_eq!(rows[1].kind, "check_unresolved");
        assert_eq!(rows[1].check_name.as_deref(), Some("전이_안전"));
        assert_eq!(rows[2].code, "E_STATE_TRANSITION_GUARD_UNRESOLVED");
        assert_eq!(rows[2].kind, "guard_unresolved");
        assert_eq!(rows[2].guard_name.as_deref(), Some("막혀서"));
        assert_eq!(rows[3].code, "E_STATE_TRANSITION_GUARD_REJECTED");
        assert_eq!(rows[3].kind, "guard_rejected");
        assert_eq!(rows[3].state_name.as_deref(), Some("빨강"));
        assert_eq!(rows[4].code, "E_STATE_TRANSITION_ACTION_UNRESOLVED");
        assert_eq!(rows[4].kind, "action_unresolved");
        assert_eq!(rows[4].action_name.as_deref(), Some("기록"));
        assert_eq!(rows[5].code, "E_STATE_TRANSITION_ACTION_ABORTED");
        assert_eq!(rows[5].kind, "action_aborted");
        assert_eq!(rows[5].action_name.as_deref(), Some("기록"));
        assert_eq!(rows[6].code, "E_STATE_TRANSITION_ACTION_ARG_UNRESOLVED");
        assert_eq!(rows[6].kind, "action_arg_unresolved");
        assert_eq!(rows[6].action_name.as_deref(), Some("기록"));
        assert_eq!(rows[6].param_name.as_deref(), Some("다음상태"));
    }
}
