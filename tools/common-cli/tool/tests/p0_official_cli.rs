//! P0 공식 source 명령의 제품 실행 관문. DDN 원문은 기존 pack 그대로 소비한다.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const PROFILE: &str = "v1-core-v25";
const BINS: [&str; 3] = [
    env!("CARGO_BIN_EXE_ddonilang"),
    env!("CARGO_BIN_EXE_또니랑"),
    env!("CARGO_BIN_EXE_ddonirang"),
];
const SOURCE: &str = include_str!(
    "../../pack/v1_core_supported_ingress_w1/fixtures/positive_definition_rebinding.ddn"
);
static SERIAL: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "ddn-p0-cli-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn source(&self) -> PathBuf {
        let path = self.0.join("원문.ddn");
        fs::write(&path, SOURCE).unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn cli(binary: &str, args: &[&str]) -> Output {
    Command::new(binary).args(args).output().unwrap()
}
#[test]
fn recursive_sum_payload_keeps_the_language_depth_limit() {
    let scratch = Scratch::new();
    let source = scratch.0.join("고름재귀.ddn");
    let program = r#"포장씨:고름씨 := { $값(내용:바른수). }.
(남은:바른수) 내려오기:바른수:셈씨 := {
    (남은 == 0)이면 {
        내려오기 <- 0.
    } 아니면 {
        꾸러미 := 포장씨.$값(내용=((남은=(남은 - 1)) 내려오기)).
        꾸러미에 따라 {
            포장씨.$값(내용)이면 { 내려오기 <- (내용 + 1). }.
        }.
    }.
}.
"#;
    let run = |remaining| {
        fs::write(&source, format!("{program}((남은={remaining}) 내려오기) 보여주기.
")).unwrap();
        cli(BINS[0], &["실행", text(&source), "--글판", PROFILE, "--madi", "1", "--json"])
    };
    let accepted = run(511);
    success(&accepted);
    let summary: serde_json::Value = serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(summary["output_log_texts"], serde_json::json!(["511"]));
    assert_eq!(summary["work_cost_receipt"]["counters"]["call_depth_peak"], 512);
    let rejected = run(512);
    failure(&rejected, "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE");
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("resource=call_depth, actual=513, limit=512"));
}

#[test]
fn recursive_aggregate_payloads_keep_the_language_depth_limit() {
    let scratch = Scratch::new();
    let source = scratch.0.join("값꾸러미재귀.ddn");
    for (shape, body) in [
        ("차림", "자료 := 차림[((남은=(남은 - 1)) 내려오기)]. 내려오기 <- (자료[0] + 1)."),
        ("위치형", "자료 := (((남은=(남은 - 1)) 내려오기), 0). 내려오기 <- (자료[0] + 1)."),
        ("이름형", "자료 := (내용:((남은=(남은 - 1)) 내려오기), 다른값:0). 내려오기 <- (자료.내용 + 1)."),
    ] {
        let run = |remaining| {
            let program = format!(
                "(남은:바른수) 내려오기:바른수:셈씨 := {{
    (남은 == 0)이면 {{ 내려오기 <- 0. }} 아니면 {{ {body} }}.
}}.
((남은={remaining}) 내려오기) 보여주기.
",
            );
            fs::write(&source, program).unwrap();
            cli(BINS[0], &["실행", text(&source), "--글판", PROFILE, "--madi", "1", "--json"])
        };
        let accepted = run(511);
        success(&accepted);
        let summary: serde_json::Value = serde_json::from_slice(&accepted.stdout).unwrap();
        assert_eq!(summary["output_log_texts"], serde_json::json!(["511"]), "{shape}");
        assert_eq!(summary["work_cost_receipt"]["counters"]["call_depth_peak"], 512, "{shape}");
        let rejected = run(512);
        failure(&rejected, "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE");
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains("resource=call_depth, actual=513, limit=512"),
            "{shape}",
        );
    }
}

#[test]
fn recursive_selection_uses_the_language_depth_limit() {
    let scratch = Scratch::new();
    let source = scratch.0.join("선택재귀.ddn");
    for (statement, expected) in [
        ("자료 := 차림[0]. 내려오기 <- 자료[((남은=(남은 - 1)) 내려오기)].", "0"),
        ("내려오기 <- (차림[((남은=(남은 - 1)) 내려오기)][0] + 1).", "511"),
    ] {
        let run = |remaining| {
            let program = format!(
                "(남은:바른수) 내려오기:바른수:셈씨 := {{
    (남은 == 0)이면 {{ 내려오기 <- 0. }} 아니면 {{ {statement} }}.
}}.
((남은={remaining}) 내려오기) 보여주기.
",
            );
            fs::write(&source, program).unwrap();
            cli(BINS[0], &["실행", text(&source), "--글판", PROFILE, "--madi", "1", "--json"])
        };
        let accepted = run(511);
        success(&accepted);
        let summary: serde_json::Value = serde_json::from_slice(&accepted.stdout).unwrap();
        assert_eq!(summary["output_log_texts"], serde_json::json!([expected]), "{statement}");
        assert_eq!(summary["work_cost_receipt"]["counters"]["call_depth_peak"], 512);
        let rejected = run(512);
        failure(&rejected, "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE");
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("resource=call_depth, actual=513, limit=512"));
    }
}

#[test]
fn recursive_product_fields_use_the_language_depth_limit() {
    let scratch = Scratch::new();
    let source = scratch.0.join("묶음씨재귀.ddn");
    let program = r#"(내용:바른수) 포장기록:묶음씨 := {}.
(남은:바른수) 내려오기:바른수:셈씨 := {
    (남은 == 0)이면 { 내려오기 <- 0. } 아니면 {
        자료 := (내용=((남은=(남은 - 1)) 내려오기)) 포장기록.
        내려오기 <- (자료.내용 + 1).
    }.
}.
"#;
    let run = |remaining| {
        fs::write(&source, format!("{program}((남은={remaining}) 내려오기) 보여주기.
")).unwrap();
        cli(BINS[0], &["실행", text(&source), "--글판", PROFILE, "--madi", "1", "--json"])
    };
    let accepted = run(511);
    success(&accepted);
    let summary: serde_json::Value = serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(summary["output_log_texts"], serde_json::json!(["511"]));
    assert_eq!(summary["work_cost_receipt"]["counters"]["call_depth_peak"], 512);
    let rejected = run(512);
    failure(&rejected, "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE");
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("resource=call_depth, actual=513, limit=512"));
}

#[test]
fn recursive_thunk_expressions_and_pipe_arguments_use_the_language_depth_limit() {
    let scratch = Scratch::new();
    let source = scratch.0.join("이어실행재귀.ddn");
    let verify = |statement: &str, at_limit: u32| {
        let run = |remaining| {
            let program = format!(
                "포장씨:고름씨 := {{ $값(내용:바른수). }}.
(값:바른수) 그대로:바른수:셈씨 := {{ 그대로 <- 값. }}.
(남은:바른수) 내려오기:바른수:셈씨 := {{
    (남은 == 0)이면 {{ 내려오기 <- 0. }} 아니면 {{ {statement} 내려오기 <- 1. }}.
}}.
((남은={remaining}) 내려오기) 보여주기.
",
            );
            fs::write(&source, program).unwrap();
            cli(BINS[0], &["실행", text(&source), "--글판", PROFILE, "--madi", "1", "--json"])
        };
        let accepted = run(at_limit);
        success(&accepted);
        let summary: serde_json::Value = serde_json::from_slice(&accepted.stdout).unwrap();
        assert_eq!(summary["output_log_texts"], serde_json::json!(["1"]), "{statement}");
        assert_eq!(summary["work_cost_receipt"]["counters"]["call_depth_peak"], 512);
        let rejected = run(at_limit + 1);
        failure(&rejected, "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE");
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("resource=call_depth, actual=513, limit=512"));
    };
    for statement in [
        "자료 := { ((남은=(남은 - 1)) 내려오기). }한것.",
        "자료 := { (남은 > 0)이면 { ((남은=(남은 - 1)) 내려오기). } 아니면 { 0. }. }한것.",
        "자료 := { 안쪽:바른수 := ((남은=(남은 - 1)) 내려오기). 안쪽. }한것.",
        "자료 := (1 해서 (값=((남은=(남은 - 1)) 내려오기)) 그대로).",
        "(참)이면 { ((남은=(남은 - 1)) 내려오기). }.",
        "자료 := (((남은=(남은 - 1)) 내려오기) 셈수로).",
        "자료 := (((남은=(남은 - 1)) 내려오기) 나눔수로).",
        "((시작=((남은=(남은 - 1)) 내려오기), 끝앞=3, 간격=1) 범위짓기).",
        "자료 := (차림=차림[((남은=(남은 - 1)) 내려오기)], 바꿀셈씨=글로) 바꾸기.",
        r#"자료 := (x=((남은=(남은 - 1)) 내려오기)) 글무늬{"값={x}"}."#,
        "자료 := (x=((남은=(남은 - 1)) 내려오기)) 수식{x}.",
        "채비 { 자료:바른수 := ((남은=(남은 - 1)) 내려오기). }.",
        "자료 := { 채비 { 안쪽:바른수 := ((남은=(남은 - 1)) 내려오기). }. 안쪽. }한것.",
        "자료 := 차림[0,0]. 자료[((남은=(남은 - 1)) 내려오기)] <- 7.",
        "자료 := 차림[0,0]. 7 -> 자료[((남은=(남은 - 1)) 내려오기)].",
        "{ (((남은=(남은 - 1)) 내려오기) < 0) }인것 늘지켜보고 { }.",
        "자료 := { { (((남은=(남은 - 1)) 내려오기) < 0) }인것 늘지켜보고 { }. 3. }한것.",
        "((남은=(남은 - 1)) 내려오기) 해보고: { 그것. }.",
        "자료 := { ((남은=(남은 - 1)) 내려오기) 해보고: { 그것. }. 1. }한것.",
        "자료 := { 꼭 { ((남은=(남은 - 1)) 내려오기). }. }한것.",
        "{ 남은 > 0 }인것 전제하에 아니면 { 0. } 맞으면 { ((남은=(남은 - 1)) 내려오기). }.",
        "자료 := { { (((남은=(남은 - 1)) 내려오기) >= 0) }인것 전제하에 아니면 { 0. } 맞으면 { 7. }. 3. }한것.",
        "{ (((남은=(남은 - 1)) 내려오기) >= 0) }인것 보장하고 아니면 { 0. } 맞으면 { 7. }.",
        "자료 := { { 남은 == 0 }인것 전제하에(알림) 아니면 { ((남은=(남은 - 1)) 내려오기). } 맞으면 { 7. }. 3. }한것.",
        "자료 := { { 남은 == 0 }인것 보장하고(알림) 아니면 { ((남은=(남은 - 1)) 내려오기). } 맞으면 { 7. }. 3. }한것.",
        "자료 := { (원소) 차림[1]에 대해 { ((남은=(남은 - 1)) 내려오기). }. }한것.",
        "자료 := { (포장씨.$값(내용=((남은=(남은 - 1)) 내려오기)))에 따라 { 포장씨.$값(내용)이면 { 내용. }. }. 3. }한것.",
        "꾸러미 := 포장씨.$값(내용=남은). 자료 := { 꾸러미에 따라 { 포장씨.$값(내용)이면 { ((남은=(내용 - 1)) 내려오기). }. }. 3. }한것.",
    ] {
        verify(statement, 511);
    }

    // Serialization has its own authored frames in addition to the recursion.
    verify("자료 := (값=((남은=(남은 - 1)) 내려오기)) 제이슨.쓰기.", 507);
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn success(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn failure(output: &Output, code: &str) {
    assert!(!output.status.success(), "성공으로 잘못 처리됨");
    assert!(output.stdout.is_empty(), "실패 뒤 성공 출력 게시");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn diagnostic_identity(output: &Output) -> (String, String, Option<(u64, u64)>) {
    let raw: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    let diagnostic = raw.get("diagnostics").map_or(&raw, |diagnostics| &diagnostics[0]);
    let range = diagnostic.get("source_span").or_else(|| diagnostic.get("span"));
    (
        diagnostic["code"].as_str().unwrap().into(),
        diagnostic["message"].as_str().unwrap().into(),
        range.and_then(|span| Some((span["start"].as_u64()?, span["end"].as_u64()?))),
    )
}

#[test]
fn p0_exact_unit_values_preserve_arbitrary_precision() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("unit_value_boundaries.json")).unwrap();
    let dir = Scratch::new();
    let path = dir.0.join("단위.ddn");
    for case in cases.as_array().unwrap() {
        let source = case["source"].as_str().unwrap();
        fs::write(&path, source).unwrap();
        let result = cli(BINS[0], &["실행", text(&path), "--글판", PROFILE]);
        if let Some(code) = case["code"].as_str() {
            failure(&result, code);
        } else {
            success(&result);
            let actual = String::from_utf8(result.stdout).unwrap();
            assert_eq!(actual.trim_end(), case["expected"].as_str().unwrap(), "{source}");
        }
    }
}

#[test]
fn p0_currentline_and_run_agree_on_integer_arithmetic() {
    let dir = Scratch::new();
    let source = dir.0.join("산식.ddn");
    let setup = dir.0.join("값.ddn");
    let context = dir.0.join("문맥.detjson");
    let binary = BINS[0];
    for (expression, expected) in [("2 * 3 + 1", "7\n"), ("(2 + 3) * -2", "-10\n"), ("20-3-2", "15\n")] {
        fs::write(&source, format!("({expression}) 보여주기.\n")).unwrap();
        let run = cli(binary, &["실행", text(&source), "--글판", PROFILE]);
        let cell = cli(binary, &["한줄실행", "--한줄", text(&source), "--글판", PROFILE]);
        success(&run);
        success(&cell);
        assert_eq!(run.stdout, expected.as_bytes());
        assert_eq!(cell.stdout, run.stdout);
    }
    fs::write(&setup, "가격 := 2.\n").unwrap();
    fs::write(&source, "(가격 * 3 + 1) 보여주기.\n").unwrap();
    success(&cli(binary, &["한줄실행", "--한줄", text(&setup), "--글판", PROFILE, "--문맥출력", text(&context)]));
    let restored = cli(binary, &["한줄실행", "--한줄", text(&source), "--글판", PROFILE, "--문맥입력", text(&context)]);
    success(&restored);
    fs::write(&source, "가격 := 2.\n(가격 * 3 + 1) 보여주기.\n").unwrap();
    let run = cli(binary, &["실행", text(&source), "--글판", PROFILE]);
    success(&run);
    assert_eq!(restored.stdout, run.stdout);
}

#[test]
fn p0_currentline_uses_ordinary_execution_and_does_not_save_failed_cells() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!("currentline_boundaries.json")).unwrap();
    let dir = Scratch::new();
    let source = dir.0.join("경계.ddn");
    let context = dir.0.join("문맥.detjson");
    let next = dir.0.join("다음.detjson");
    let run = |command| match command {
        "실행" => cli(BINS[0], &[command, text(&source), "--글판", PROFILE]),
        _ => cli(BINS[0], &[command, "--한줄", text(&source), "--글판", PROFILE]),
    };
    for (index, case) in fixture["cases"].as_array().unwrap().iter().enumerate() {
        fs::write(&source, case.as_str().unwrap()).unwrap();
        let ordinary = run("실행");
        let line = run("한줄실행");
        let case_number = index + 1;
        if line.status.success() {
            assert!(ordinary.status.success(), "case {case_number} accepted only by currentline");
            assert_eq!(line.stdout, ordinary.stdout, "case {case_number}");
        } else {
            assert!(line.stdout.is_empty(), "case {case_number} published output on failure");
            if !ordinary.status.success() {
                assert_eq!(diagnostic_identity(&line), diagnostic_identity(&ordinary), "case {case_number}");
            } else {
                assert!(String::from_utf8_lossy(&line.stderr).contains("전체 실행을 사용하세요"),
                        "case {case_number} did not direct the user to ordinary execution");
            }
        }
    }
    let scenario = &fixture["context"];
    fs::write(&source, scenario["setup"].as_str().unwrap()).unwrap();
    success(&cli(BINS[0], &["한줄실행", "--한줄", text(&source), "--글판", PROFILE, "--문맥출력", text(&context)]));
    let before = fs::read(&context).unwrap();
    fs::write(&next, &before).unwrap();
    fs::write(&source, scenario["failed"].as_str().unwrap()).unwrap();
    failure(&cli(BINS[0], &["한줄실행", "--한줄", text(&source), "--글판", PROFILE, "--문맥입력", text(&context), "--문맥출력", text(&next)]), "E_RUNTIME_EXECUTION");
    assert_eq!(fs::read(&context).unwrap(), before);
    assert_eq!(fs::read(&next).unwrap(), before);
    fs::write(&source, scenario["read"].as_str().unwrap()).unwrap();
    let reopened = cli(BINS[0], &["한줄실행", "--한줄", text(&source), "--글판", PROFILE, "--문맥입력", text(&next)]);
    success(&reopened);
    assert_eq!(String::from_utf8(reopened.stdout).unwrap().trim(), scenario["expected"].as_str().unwrap());
    let poisoned = serde_json::json!({"schema": "ddn.currentline.session.v1", "cells": [scenario["setup"], scenario["failed"]]});
    fs::write(&context, poisoned.to_string()).unwrap();
    failure(&cli(BINS[0], &["한줄실행", "--한줄", text(&source), "--글판", PROFILE, "--문맥입력", text(&context), "--문맥출력", text(&next)]), "E_RUNTIME_EXECUTION");
    assert_eq!(fs::read(&next).unwrap(), before);
}

#[test]
fn p0_lint_patch_cannot_replace_source_or_path_alias() {
    let dir = Scratch::new();
    let source = dir.source();
    let alias = dir.0.join(".").join("원문.ddn");
    for binary in BINS {
        for target in [&source, &alias] {
            let output = cli(
                binary,
                &[
                    "lint",
                    text(&source),
                    "--source-profile",
                    PROFILE,
                    "--suggest-patch",
                    "--out",
                    text(target),
                ],
            );
            failure(&output, "E_CLI_OUTPUT_ALIASES_INPUT");
            assert_eq!(fs::read(&source).unwrap(), SOURCE.as_bytes());
            assert_eq!(
                fs::read_dir(&dir.0).unwrap().count(),
                1,
                "부분 patch/staging 게시"
            );
        }
        let patch = dir.0.join("제안.json");
        let output = cli(
            binary,
            &[
                "lint",
                text(&source),
                "--source-profile",
                PROFILE,
                "--suggest-patch",
                "--out",
                text(&patch),
            ],
        );
        success(&output);
        let _: serde_json::Value = serde_json::from_slice(&fs::read(&patch).unwrap()).unwrap();
        assert_eq!(fs::read(&source).unwrap(), SOURCE.as_bytes());
        fs::remove_file(&patch).unwrap();
    }
}

#[test]
fn p0_source_commands_share_analysis_canon_and_execution() {
    let dir = Scratch::new();
    let source = dir.source();
    let mut expected = None;
    for binary in BINS {
        let mut check_bytes = None;
        for command in ["검사", "check", "짓기", "build"] {
            let output = cli(
                binary,
                &[command, text(&source), "--source-profile", PROFILE],
            );
            success(&output);
            let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(value["outcome"], "ACCEPTED");
            if let Some(bytes) = &check_bytes {
                assert_eq!(&output.stdout, bytes);
            }
            check_bytes = Some(output.stdout);
        }
        let canon = cli(
            binary,
            &["개발", "정본", text(&source), "--source-profile", PROFILE],
        );
        success(&canon);
        assert!(canon.stdout.ends_with(b"\n"));
        let canonical_file = dir.0.join("정본.ddn");
        fs::write(&canonical_file, &canon.stdout).unwrap();
        let again = cli(
            binary,
            &["canon", text(&canonical_file), "--source-profile", PROFILE],
        );
        success(&again);
        assert_eq!(canon.stdout, again.stdout);
        let mut run_bytes = None;
        for command in ["실행", "run"] {
            let human = cli(
                binary,
                &[
                    command,
                    text(&source),
                    "--source-profile",
                    PROFILE,
                    "--마디수",
                    "1",
                ],
            );
            success(&human);
            assert_eq!(human.stdout, b"2\n");
            let run = cli(
                binary,
                &[
                    command,
                    text(&source),
                    "--source-profile",
                    PROFILE,
                    "--madi",
                    "1",
                    "--json",
                ],
            );
            success(&run);
            let value: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
            assert_eq!(value["source_profile_identity"], PROFILE);
            if let Some(bytes) = &run_bytes {
                assert_eq!(&run.stdout, bytes);
            }
            run_bytes = Some(run.stdout);
        }
        let observed = (check_bytes.unwrap(), canon.stdout, run_bytes.unwrap());
        if let Some(previous) = &expected {
            assert_eq!(&observed, previous);
        }
        expected = Some(observed);
        assert_eq!(fs::read(&source).unwrap(), SOURCE.as_bytes());
    }
}

#[test]
fn p0_invalid_source_profile_and_runtime_never_publish_artifacts() {
    let dir = Scratch::new();
    let source = dir.source();
    let summary = dir.0.join("실행.json");
    let original = b"previous-complete-output\n";
    fs::write(&summary, original).unwrap();
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../pack/v1_core_supported_ingress_w1/fixtures");
    // The historical fixture defines a cycle but has no execution entry.
    let mutual = dir.0.join("상호되부름.ddn");
    let cycle = fs::read_to_string(fixtures.join("mutual_recursion.ddn")).unwrap();
    fs::write(&mutual, format!("{cycle}
(매마디)마다 {{ () 첫계산하기. }}.
")).unwrap();
    for binary in BINS {
        for command in ["run-maze", "train", "evolve", "unknown"] {
            failure(&cli(binary, &[command]), "E_CLI_COMMAND_UNKNOWN");
        }
        for command in ["check", "build", "canon", "lint", "run"] {
            failure(
                &cli(binary, &[command, text(&source)]),
                "E_SOURCE_PROFILE_REQUIRED",
            );
            let unknown = cli(
                binary,
                &[
                    command,
                    text(&source),
                    "--source-profile",
                    "unknown-profile",
                ],
            );
            if matches!(command, "check" | "build") {
                // 검사/짓기의 stdout은 기존 analysis snapshot 채널이며 실행 출력이 아니다.
                assert!(!unknown.status.success());
                let diagnostic: serde_json::Value =
                    serde_json::from_slice(&unknown.stdout).unwrap();
                assert_eq!(diagnostic["outcome"], "UNSUPPORTED");
                assert_eq!(
                    diagnostic["diagnostics"][0]["code"],
                    "E_SOURCE_PROFILE_UNSUPPORTED"
                );
                for field in [
                    "output_log_texts",
                    "output_rows",
                    "state_hash",
                    "trace_hash",
                    "receipt",
                ] {
                    assert!(diagnostic.get(field).is_none());
                }
            } else {
                failure(&unknown, "E_SOURCE_PROFILE_UNSUPPORTED");
            }
        }
        for (fixture, code) in [
            (
                "legacy_definition_equals.ddn",
                "E_V25_DEFINITION_MIGRATION_REQUIRED",
            ),
            ("direct_recursion.ddn", "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE"),
            ("mutual_recursion.ddn", "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE"),
            (
                "strict_selection_out_of_range.ddn",
                "CHARIM_INDEX_OUT_OF_RANGE",
            ),
            ("value_type_mismatch.ddn", "E_RUNTIME_TYPE_MISMATCH"),
        ] {
            let path = if fixture == "mutual_recursion.ddn" {
                mutual.clone()
            } else {
                fixtures.join(fixture)
            };
            failure(
                &cli(
                    binary,
                    &[
                        "run",
                        text(&path),
                        "--source-profile",
                        PROFILE,
                        "--madi",
                        "1",
                        "--json",
                        "--summary-json",
                        text(&summary),
                    ],
                ),
                code,
            );
            assert_eq!(fs::read(&summary).unwrap(), original);
        }
        let rejected = fixtures.join("legacy_definition_equals.ddn");
        failure(
            &cli(
                binary,
                &[
                    "lint",
                    text(&rejected),
                    "--source-profile",
                    PROFILE,
                    "--suggest-patch",
                    "--out",
                    text(&summary),
                ],
            ),
            "E_V25_DEFINITION_MIGRATION_REQUIRED",
        );
        assert_eq!(fs::read(&summary).unwrap(), original);
        failure(
            &cli(
                binary,
                &[
                    "run",
                    text(&source),
                    "--source-profile",
                    PROFILE,
                    "--summary-json",
                    text(&source),
                ],
            ),
            "E_CLI_OUTPUT_ALIASES_INPUT",
        );
        assert_eq!(fs::read(&source).unwrap(), SOURCE.as_bytes());
        for bytes in [&[0xff, 0xfe][..], b"\0"] {
            let bad = dir.0.join("잘못된.ddn");
            fs::write(&bad, bytes).unwrap();
            let output = cli(
                binary,
                &[
                    "run",
                    text(&bad),
                    "--source-profile",
                    PROFILE,
                    "--summary-json",
                    text(&summary),
                ],
            );
            assert!(!output.status.success());
            assert!(output.stdout.is_empty());
            assert_eq!(fs::read(&summary).unwrap(), original);
        }
    }
}

#[test]
fn p0_output_projection_modes_preserve_world_and_raw_numbers() {
    let dir = Scratch::new();
    let source = dir.0.join("표시원문.ddn");
    let observed = "(매마디)마다 { 값 := 20 - 9.8 * 0.1. 값 보여주기. \"19.019999999\" 보여주기. }.";
    fs::write(&source, observed).unwrap();
    let binary = BINS[0];
    let base = ["run", text(&source), "--source-profile", PROFILE, "--madi", "2"];
    let human = cli(binary, &base);
    success(&human);
    let summary = cli(binary, &[base.as_slice(), &["--json"]].concat());
    success(&summary);
    let human_file = dir.0.join("사람요약.json");
    let both_file = dir.0.join("구조요약.json");
    let human_and_file = cli(
        binary,
        &[base.as_slice(), &["--summary-json", text(&human_file)]].concat(),
    );
    success(&human_and_file);
    let json_and_file = cli(
        binary,
        &[base.as_slice(), &["--json", "--summary-json", text(&both_file)]].concat(),
    );
    success(&json_and_file);

    assert_eq!(human.stdout, b"19.02\n19.019999999\n19.02\n19.019999999\n");
    assert_eq!(human.stdout, human_and_file.stdout);
    assert_eq!(summary.stdout, fs::read(human_file).unwrap());
    assert_eq!(summary.stdout, fs::read(both_file).unwrap());
    assert_eq!(summary.stdout, json_and_file.stdout);
    let summary: serde_json::Value = serde_json::from_slice(&summary.stdout).unwrap();
    assert_eq!(summary["output_log_texts"], serde_json::json!(["951/50", "19.019999999", "951/50", "19.019999999"]));
    assert_eq!(
        summary["output_display"]["texts"],
        // Structured summaries retain the exact rational; the CLI above renders 19.02.
        serde_json::json!(["951/50", "19.019999999", "951/50", "19.019999999"]),
    );
    assert_eq!(summary["output_display"]["world_hash_participation"], false);
    assert_eq!(summary["output_display"]["world_state_hash"], summary["state_hash"]);
    assert_eq!(fs::read(&source).unwrap(), observed.as_bytes());

    let no_output = dir.0.join("출력없음.ddn");
    fs::write(&no_output, "값:바른수 := 1.").unwrap();
    let silent = cli(binary, &["run", text(&no_output), "--source-profile", PROFILE]);
    success(&silent);
    assert!(silent.stdout.is_empty());
}

#[test]
fn p0_help_version_collection_and_output_modes_are_name_invariant() {
    let dir = Scratch::new();
    let source = dir.source();
    let summary = dir.0.join("summary.json");
    let collection = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pack/v1_core_supported_ingress_w1/fixtures/language_core_collection.ddn");
    let mut expected = None;
    for binary in BINS {
        let help = cli(binary, &["도움"]);
        success(&help);
        assert_eq!(help.stdout, cli(binary, &["--help"]).stdout);
        let help_text = String::from_utf8(help.stdout.clone()).unwrap();
        for command in ["실행", "검사", "짓기", "정본", "다듬기"] {
            assert!(help_text.contains(command));
        }
        for internal in ["teul-cli", "run-maze", "train", "evolve"] {
            assert!(!help_text.contains(internal));
        }
        let version = cli(binary, &["판본"]);
        success(&version);
        assert_eq!(version.stdout, cli(binary, &["--version"]).stdout);
        let run = cli(
            binary,
            &[
                "run",
                text(&source),
                "--source-profile",
                PROFILE,
                "--마디수",
                "1",
                "--summary-json",
                text(&summary),
            ],
        );
        success(&run);
        assert_eq!(run.stdout, b"2\n");
        let json = cli(
            binary,
            &[
                "run",
                text(&source),
                "--source-profile",
                PROFILE,
                "--madi",
                "1",
                "--json",
            ],
        );
        success(&json);
        assert_eq!(fs::read(&summary).unwrap(), json.stdout);
        let collection_run = cli(
            binary,
            &[
                "run",
                text(&collection),
                "--source-profile",
                PROFILE,
                "--madi",
                "1",
                "--json",
            ],
        );
        success(&collection_run);
        let observations = (
            help.stdout,
            version.stdout,
            json.stdout,
            collection_run.stdout,
        );
        if let Some(previous) = &expected {
            assert_eq!(&observations, previous);
        }
        expected = Some(observations);
    }
}
