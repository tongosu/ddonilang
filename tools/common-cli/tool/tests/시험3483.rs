use ddonirang_tool::canon::{apply_maegim_source_edit, maegim_control_plan_with_source};
use ddonirang_tool::runtime_surface::run_summary_from_supported_source_profile_diagnostic;
use serde_json::Value;

#[test]
fn one_line_control_roundtrip() {
    let root = std::path::PathBuf::from(std::env::var_os("DDN_3483_INPUT").unwrap());
    for (name, control, value, ticks) in [
        ("84a6ae22", "개수", "4", 1),
        ("165e1ec6", "처음높이", "2", 7),
        ("0c24ba72", "주문", "9", 1),
        ("소수", "높이", "1.5", 1),
    ] {
        let source = std::fs::read_to_string(root.join(format!("{name}.ddn"))).unwrap();
        let run = |text: &str| run_summary_from_supported_source_profile_diagnostic(
            text, "lesson.ddn", Some(ticks), Some("v1-core-v25"),
        ).unwrap_or_else(|error| panic!("{name}: {} {}", error.code, error.message));
        let original = run(&source);
        let before = maegim_control_plan_with_source(&source, "lesson.ddn").unwrap();
        assert!(before.contains(control));
        let edit = apply_maegim_source_edit(&source, "lesson.ddn", control, value).unwrap();
        let data: Value = serde_json::from_str(&edit).unwrap();
        let updated = data["source_text"].as_str().unwrap();
        assert_eq!(data["value_canon"], value);
        let before_plan: Value = serde_json::from_str(&before).unwrap();
        let span = &before_plan["controls"][0]["source_edit"];
        let start = span["byte_start"].as_u64().unwrap() as usize;
        let end = span["byte_end"].as_u64().unwrap() as usize;
        assert_eq!(updated, format!("{}{}{}", &source[..start], value, &source[end..]));
        let path = root.join(format!("{name}_저장.ddn"));
        std::fs::write(&path, updated).unwrap();
        let reopened = std::fs::read_to_string(path).unwrap();
        assert_eq!(updated, reopened);
        let plan = maegim_control_plan_with_source(&reopened, "lesson.ddn").unwrap();
        assert!(plan.contains(control));
        let after = run(&reopened);
        assert_eq!(run(updated)["state_hash"], after["state_hash"]);
        println!("{name}: {} -> {}", original["output_log_texts"], after["output_log_texts"]);
    }
}

#[test]
fn numeric_comparisons() {
    let root = std::path::PathBuf::from(std::env::var_os("DDN_3483_INPUT").unwrap());
    let data = std::fs::read_to_string(root.join("비교.json")).unwrap();
    let rows: Vec<Value> = serde_json::from_str(&data).unwrap();
    let mut failures = 0;
    for row in rows {
        let id = row["이름"].as_str().unwrap();
        match run_summary_from_supported_source_profile_diagnostic(
            row["글"].as_str().unwrap(), "글.ddn", Some(1), Some("v1-core-v25"),
        ) {
            Ok(value) => println!("{id}: {}", value["output_log_texts"]),
            Err(error) => {
                failures += 1;
                println!("{id}: {} {}", error.code, error.message);
            }
        }
    }
    assert_eq!(failures, 0);
}
