//! 낱말 카드의 자료. 읽기는 원문만 읽고, 확인은 낱말 하나만 버리는 세계에서 돌린다.

use ddonirang_lang::ast::{SeedDef, SeedKind, Span, TopLevelItem, TypeRef};
use ddonirang_lang::normalizer::Normalizer;
use ddonirang_lang::{ast::SourceEpoch, Lexer, TokenKind};
use serde_json::{json, Value};

use crate::help_check::{line_of, Prepared, RejectedOutcome, World};

pub const SCHEMA: &str = "ddn.help_card.v1";

/// 원문의 모든 셈씨와 움직씨. 아무것도 돌리지 않으므로 확인은 모두 `not_checked`다.
pub fn read_cards(source: &str, path: &str) -> Result<Value, String> {
    let prepared = Prepared::read(source, path)?;
    let access = crate::branch_names::word_access(&prepared.program);
    let words = callables(&prepared).map(|seed| card(&prepared, seed, false, access.get(&seed.id))).collect::<Vec<_>>();
    Ok(cards(source, words))
}

/// 낱말 하나의 `예`와 `틀린예`를 돌린다.
pub fn check_card(source: &str, path: &str, word: &str) -> Result<Value, String> {
    let prepared = Prepared::read(source, path)?;
    let seed = callables(&prepared).find(|seed| seed.canonical_name == word)
        .ok_or_else(|| format!("E_HELP_WORD_UNKNOWN: 이 원문에 `{word}`라는 셈씨나 움직씨가 없습니다"))?;
    let access = crate::branch_names::word_access(&prepared.program);
    Ok(cards(source, vec![card(&prepared, seed, true, access.get(&seed.id))]))
}

fn cards(source: &str, words: Vec<Value>) -> Value {
    json!({
        "schema": SCHEMA,
        "source_revision_identity": format!("blake3:{}", blake3::hash(source.as_bytes()).to_hex()),
        "words": words,
    })
}

fn callables(prepared: &Prepared) -> impl Iterator<Item = &SeedDef> {
    prepared.program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
        .filter(|seed| matches!(seed.seed_kind, SeedKind::Semssi | SeedKind::Umjikssi))
        // `매마디` 훅과 `채비`를 담으려고 엔진이 세운 정의는 낱말이 아니다.
        .filter(|seed| prepared.source[seed.span.start..seed.span.end].contains(seed.canonical_name.as_str()))
}

fn type_text(type_ref: &TypeRef) -> Option<String> {
    (*type_ref != TypeRef::Infer).then(|| Normalizer::source_type_description(type_ref, SourceEpoch::V25))
}

/// `E_부호: 글`과 `[E_부호] 글`을 부호와 글로 나눈다.
fn split_code(message: &str) -> (Option<&str>, &str) {
    let code = |text: &str| text.starts_with("E_") && text.bytes()
        .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    let parts = match message.strip_prefix('[') {
        Some(rest) => rest.split_once(']'),
        None => message.split_once(':'),
    };
    match parts {
        Some((found, text)) if code(found) => (Some(found), text.trim_start()),
        _ => (None, message),
    }
}

fn card(prepared: &Prepared, seed: &SeedDef, run: bool, access: Option<&crate::source_analysis::WordAccess>) -> Value {
    let source = prepared.source.as_str();
    let help = prepared.help(seed);
    let world = prepared.world(seed);
    let text = |span: Span| source[span.start..span.end].trim();
    let (examples, example_state) = help.and_then(|help| help.examples)
        .map_or((Vec::new(), None), |span| examples(source, &world, span, run));
    let mut open = false;
    let bad_examples: Vec<Value> = help.iter().filter_map(|help| help.rejected.as_ref()).flatten().map(|span| {
        let outcome = run.then(|| world.rejected(text(*span)));
        open |= matches!(outcome, Some(RejectedOutcome::Ran | RejectedOutcome::Unknown(_)));
        let (blocked, when, message) = match &outcome {
            None => (None, None, None),
            Some(RejectedOutcome::Ran) => (Some(false), None, None),
            Some(RejectedOutcome::Unknown(message)) => (None, None, Some(message)),
            Some(RejectedOutcome::BeforeRun(message)) => (Some(true), Some("before_run"), Some(message)),
            Some(RejectedOutcome::WhileRunning(message)) => (Some(true), Some("while_running"), Some(message)),
        };
        let (code, message) = message.map_or((None, None), |message| {
            let (code, text) = split_code(message);
            (code, Some(text))
        });
        json!({ "line": line_of(source, span.start), "text": text(*span), "blocked": blocked,
            "when": when, "code": code, "message": message })
    }).collect();
    let check = match example_state {
        _ if !run => "not_checked",
        _ if open => "failed",
        Some(state) => state,
        None => "no_example",
    };
    let line_start = source[..seed.span.start].rfind('\n').map_or(0, |at| at + 1);
    json!({
        "name": seed.canonical_name,
        "kind": if seed.seed_kind == SeedKind::Semssi { "셈씨" } else { "움직씨" },
        "line": line_of(source, seed.span.start),
        "column": source[line_start..seed.span.start].chars().count() + 1,
        "inputs": seed.params.iter().map(|param| json!({
            "name": param.pin_name, "type": type_text(&param.type_ref), "particles": param.josa_list,
        })).collect::<Vec<_>>(),
        "output": seed.result_type.as_ref().and_then(type_text),
        "intro": help.map(|help| unquoted(text(help.summary))),
        "check": check,
        "examples": examples,
        "bad_examples": bad_examples,
        "reads": access.map(|word| json!(word.reads)).unwrap_or_else(|| json!({"known": false, "status": "모름", "names": []})),
        "writes": access.map(|word| json!(word.writes)).unwrap_or_else(|| json!({"known": false, "status": "모름", "names": []})),
    })
}

/// 문장마다 한 줄. 비교하는 문장만 참과 거짓을 갖는다.
fn examples(source: &str, world: &World, span: Span, run: bool) -> (Vec<Value>, Option<&'static str>) {
    let authored = &source[span.start..span.end];
    let mut sentences = world.sentences(authored);
    let compared: Vec<Span> = sentences.iter().filter_map(|(span, compares)| compares.then_some(*span)).collect();
    let outcome = run.then(|| world.compare(authored, &compared));
    if sentences.is_empty() && !authored.trim().is_empty() {
        // 읽지 못한 예도 적은 글 그대로 보인다.
        let from = authored.len() - authored.trim_start().len();
        sentences.push((Span::new(from, authored.trim_end().len()), false));
    }
    let failure = outcome.as_ref().and_then(|outcome| outcome.as_ref().err());
    let failed_line = failure.and_then(|failure| failure.0);
    let rows = sentences.iter().enumerate().map(|(row, (sentence, _))| {
        let index = compared.iter().position(|span| span.start == sentence.start);
        let result = match (&outcome, index) {
            (Some(Ok(holds)), Some(index)) => if holds[index] { "true" } else { "false" },
            _ => "not_run",
        };
        let first = line_of(authored, sentence.start);
        let last = line_of(authored, sentence.end);
        let reason = failure.filter(|_| match failed_line {
            Some(line) => (first..=last).contains(&line),
            None => row == 0,
        }).map(|failure| failure.1.clone());
        json!({
            "line": line_of(source, span.start) + first - 1,
            "text": authored[sentence.start..sentence.end].trim(),
            "role": if index.is_some() { "compare" } else { "setup" },
            "result": result,
            "reason": reason,
        })
    }).collect();
    let state = outcome.map(|outcome| match outcome {
        Err(_) => "failed",
        Ok(holds) if holds.contains(&false) => "failed",
        Ok(holds) if holds.is_empty() => "ran_only",
        Ok(_) => "confirmed",
    });
    (rows, state)
}

/// 소개 글의 따옴표와 `\\n` 같은 꼴을 원문과 같은 규칙으로 푼다.
fn unquoted(literal: &str) -> String {
    match Lexer::new(literal).tokenize().ok().and_then(|tokens| tokens.into_iter().next()).map(|token| token.kind) {
        Some(TokenKind::StringLit(text)) => text,
        _ => literal.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "물 <- 1.\n(전체:바른수~에서, 쓴것:바른수~을~를) 남은것:바른수:셈씨 := {\n    남은것 <- 전체 - 쓴것.\n} 도움말 {\n    \"쓴 것을 \\\"뺀\\\" 나머지\".\n    예 {\n        ㄱ := 8.\n        ㄱ에서 3을 남은것 == 5.\n    }.\n    틀린예 {\n        (전체=8) 남은것.\n    }.\n}.\n() 붓기:움직씨 := { 물 <- 물 + 1. }.\n(매마디)마다 { () 붓기. }.\n";

    #[test]
    fn reading_lists_every_word_without_running() {
        let cards = read_cards(SOURCE, "card.ddn").unwrap();
        let words = cards["words"].as_array().unwrap();
        assert_eq!(words.iter().map(|word| word["name"].as_str().unwrap()).collect::<Vec<_>>(), ["남은것", "붓기"]);
        let word = &words[0];
        assert_eq!((word["kind"].as_str(), word["line"].as_u64(), word["column"].as_u64()), (Some("셈씨"), Some(2), Some(1)));
        assert_eq!(word["inputs"][1], json!({"name": "쓴것", "type": "바른수", "particles": ["을", "를"]}));
        assert_eq!(word["output"], "바른수");
        assert_eq!(word["intro"], "쓴 것을 \"뺀\" 나머지");
        assert_eq!(word["check"], "not_checked");
        assert_eq!(word["examples"][0], json!({"line": 7, "text": "ㄱ := 8.", "role": "setup", "result": "not_run", "reason": null}));
        assert_eq!(word["bad_examples"][0]["blocked"], Value::Null);
        assert_eq!(words[1]["kind"], "움직씨");
        assert_eq!(words[1]["output"], Value::Null);
        assert_eq!(words[1]["intro"], Value::Null);
        let water = json!({"known": true, "names": [{"name": "물"}]});
        assert_eq!(words[1]["reads"], water);
        assert_eq!(words[1]["writes"], water);
        assert_eq!(word["reads"], json!({"known": true, "names": []}));
        assert_eq!(word["writes"], json!({"known": true, "names": []}));
    }

    #[test]
    fn access_is_shared_by_the_check_and_both_card_paths() {
        use crate::source_analysis::{analyze_source, SourceAnalysisRequest};
        let source = "채비 { 물 := 1. }.\n() 붓기:움직씨 := { 물 <- 물 + 1. }.\n() 내채우기:움직씨 := { () 붓기. }.\n(매마디)마다 { () 내채우기. }.";
        let snapshot = analyze_source(SourceAnalysisRequest {
            source_text: source.into(), path: "카드.ddn".into(), analysis_generation: 1,
            source_profile_identity: "v1-core-v25".into(),
        });
        let access = snapshot.word_access.unwrap();
        let cards = read_cards(source, "카드.ddn").unwrap();
        let checked = check_card(source, "카드.ddn", "내채우기").unwrap();
        let expected = json!({"known": true, "names": [{"name": "물", "through": "붓기"}]});
        assert_eq!(access.len(), 2);
        assert_eq!(access[1].name, "내채우기");
        for key in ["reads", "writes"] {
            assert_eq!(json!(access[1])[key], expected);
            assert_eq!(cards["words"][1][key], expected);
            assert_eq!(checked["words"][0][key], expected);
        }
    }

    #[test]
    fn access_distinguishes_a_destination_a_parameter_and_an_unknown_call() {
        let source = "채비 { 물 := 1. }.\n() 비우기:움직씨 := { 물 <- 0. }.\n(물:바른수) 남은것:바른수:셈씨 := { 남은것 <- 물 + 1. }.";
        let cards = read_cards(source, "카드.ddn").unwrap();
        let empty = json!({"known": true, "names": []});
        assert_eq!(cards["words"][0]["reads"], empty);
        assert_eq!(cards["words"][0]["writes"], json!({"known": true, "names": [{"name": "물"}]}));
        assert_eq!(cards["words"][1]["reads"], empty);
        assert_eq!(cards["words"][1]["writes"], empty);
        let unknown = read_cards("() 붓기:움직씨 := { () 없는일. }.", "카드.ddn").unwrap();
        assert_eq!(unknown["words"][0]["writes"], json!({"known": false, "status": "모름", "names": []}));
        assert_eq!(unknown["words"][0]["reads"], json!({"known": false, "status": "모름", "names": []}));
    }

    #[test]
    fn checking_runs_one_word() {
        let checked = check_card(SOURCE, "card.ddn", "남은것").unwrap();
        assert_eq!(checked["words"].as_array().unwrap().len(), 1);
        let word = &checked["words"][0];
        assert_eq!(word["check"], "confirmed");
        assert_eq!(word["examples"][1], json!({"line": 8, "text": "ㄱ에서 3을 남은것 == 5.", "role": "compare", "result": "true", "reason": null}));
        assert_eq!(word["bad_examples"][0], json!({"line": 11, "text": "(전체=8) 남은것.", "blocked": true,
            "when": "before_run", "code": "E_CALL_REQUIRED_PIN_MISSING", "message": "필수 인자 '쓴것' 누락"}));
        assert_eq!(check_card(SOURCE, "card.ddn", "붓기").unwrap()["words"][0]["check"], "no_example");
        assert!(check_card(SOURCE, "card.ddn", "없는것").unwrap_err().starts_with("E_HELP_WORD_UNKNOWN"));
    }

    #[test]
    fn a_wrong_or_stopped_example_is_not_confirmed() {
        let word = |from: &str, to: &str| {
            let source = SOURCE.replace(from, to);
            assert_ne!(source, SOURCE);
            check_card(&source, "card.ddn", "남은것").unwrap()["words"][0].clone()
        };
        let wrong = word("== 5.", "== 6.");
        assert_eq!((wrong["check"].as_str(), wrong["examples"][1]["result"].as_str()), (Some("failed"), Some("false")));
        let stopped = word("ㄱ := 8.", "ㄱ := 없는이름.");
        assert_eq!((stopped["check"].as_str(), stopped["examples"][1]["result"].as_str()), (Some("failed"), Some("not_run")));
        assert!(stopped["examples"].as_array().unwrap().iter().any(|row| row["reason"].is_string()));
        assert_eq!(word("ㄱ에서 3을 남은것 == 5.", "(ㄱ에서 3을 남은것) 보여주기.")["check"], "ran_only");
        assert_eq!(word("(전체=8) 남은것.", "8에서 3을 남은것.")["check"], "failed");
    }
}
