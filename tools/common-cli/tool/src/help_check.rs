//! `검사 <원문> --도움말`: 도움말의 `예`와 `틀린예`를 버리는 세계에서 돌려 본다.
//!
//! 세계마다 그 낱말이 쓰는 정의와 `채비`만 두고, 그 뒤에 `예` 하나나 `틀린예` 한
//! 줄을 붙인다. 원래 작품의 문장과 훅은 돌지 않는다. 보통 실행은 이 길을 지나지 않는다.

use ddonirang_lang::algebra_authoring::stmt_span;
use ddonirang_lang::ast::{ExprKind, SeedDef, SeedKind, Span, Stmt, TopLevelItem};
use ddonirang_lang::help_block::HelpBlock;
use ddonirang_lang::CanonProgram;
use std::cell::OnceCell;

use crate::source_analysis::{analyze_source, SourceAnalysisRequest};

const PROFILE: &str = "v1-core-v25";
/// 원문에 쓰일 까닭이 없는 글자로 비교의 답을 가려낸다.
const MARK: char = '\u{e0d0}';

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExampleOutcome {
    /// 비교한 수. 0이면 돌기만 확인했다.
    Holds(usize),
    /// 거짓인 비교의 줄과 글.
    False(Vec<(usize, String)>),
    Fails(Failure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub line: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectedOutcome {
    BeforeRun(String),
    WhileRunning(String),
    /// 틀린 예인데 돌았다.
    Ran,
    /// 낱말의 정의만으로도 서지 않아, 막혀도 그 줄 탓인지 알 수 없다.
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionHelp {
    pub name: String,
    pub line: usize,
    pub example: Option<ExampleOutcome>,
    pub rejected: Vec<(usize, String, RejectedOutcome)>,
}

impl DefinitionHelp {
    pub fn passed(&self) -> bool {
        matches!(self.example, None | Some(ExampleOutcome::Holds(_)))
            && self.rejected.iter().all(|(_, _, outcome)| matches!(outcome, RejectedOutcome::BeforeRun(_) | RejectedOutcome::WhileRunning(_)))
    }
}

pub(crate) fn line_of(source: &str, pos: usize) -> usize {
    source[..pos].matches('\n').count() + 1
}

/// 첫 줄만 남기고, 만든 세계 안의 자리 `(29:1)`를 뗀다. 원문의 줄은 따로 알린다.
fn plain(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default().trim();
    let line = line.strip_prefix("파싱 실패: ").unwrap_or(line);
    let place = |text: &str| text.split_once(':').is_some_and(|(row, column)| [row, column].iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())));
    match line.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (")) {
        Some((text, inside)) if place(inside) => text.to_owned(),
        _ => line.to_owned(),
    }
}

/// 다른 정의에서 이름으로 부르는 정의. 씨의 정의는 부르지 않아도 늘 남긴다.
fn is_called(seed: &SeedDef) -> bool {
    !matches!(seed.seed_kind, SeedKind::Product | SeedKind::Schema(_) | SeedKind::Named(_))
}

/// `text`가 낱말의 첫머리로 `name`을 적었는가. 뒤에는 조사나 꼴이 붙을 수 있다.
fn mentions(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| !text[..at].ends_with(|ch: char| ch.is_alphanumeric() || ch == '_'))
}

/// `word`와, 그 도움말과 본문이 거듭 부르는 정의와 `채비`만 남기고 나머지는 줄을 지킨 채
/// 비운다. 다른 낱말이 맨 바깥 문장의 이름을 쓰더라도 이 낱말의 확인을 막지 않는다.
fn definitions_for(source: &str, program: &CanonProgram, word: &SeedDef) -> String {
    let mut keep: Vec<Span> = Vec::new();
    let mut waiting: Vec<&SeedDef> = Vec::new();
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        let setup: Vec<Span> = seed.body.iter().flat_map(|body| &body.stmts)
            .filter(|statement| seed.is_relocated_top_level_setup(statement))
            .filter_map(|statement| match statement { Stmt::DeclBlock { span, .. } => Some(*span), _ => None })
            .collect();
        let synthetic = !setup.is_empty() && seed.body.as_ref().is_some_and(|body| body.span == seed.span);
        keep.extend(setup);
        if synthetic { continue; }
        if seed.id == word.id || !is_called(seed) { keep.push(seed.span); } else { waiting.push(seed); }
    }
    keep.extend(program.root_stmts.iter().filter_map(|statement| match statement {
        Stmt::SumDefinition { span, .. } | Stmt::DeclBlock { span, .. } => Some(*span),
        _ => None,
    }));
    let help = program.origin.definition_help.get(&word.id).map(|help| help.span);
    let mut texts: Vec<Span> = keep.iter().copied().chain(help).collect();
    while let Some(text) = texts.pop() {
        let text = &source[text.start..text.end];
        waiting.retain(|seed| {
            let called = std::iter::once(&seed.canonical_name).chain(&seed.alternate_forms).any(|name| mentions(text, name));
            if called { keep.push(seed.span); texts.push(seed.span); }
            !called
        });
    }
    if source.starts_with("#!") { keep.push(Span::new(0, source.find('\n').unwrap_or(source.len()))); }
    let mut kept = vec![false; source.len()];
    for span in keep {
        let tail = &source[span.end..];
        let gap = tail.len() - tail.trim_start().len();
        let dot = tail[gap..].starts_with('.') && !source[..span.end].ends_with('.');
        let end = if dot { span.end + gap + 1 } else { span.end };
        kept[span.start..end].fill(true);
    }
    source.char_indices().map(|(at, ch)|
        if kept[at] || matches!(ch, '\r' | '\n') { ch } else { ' ' }).collect()
}

/// 읽은 원문.
pub(crate) struct Prepared {
    pub(crate) source: String,
    pub(crate) program: CanonProgram,
    path: String,
}

/// 낱말 하나와 그것이 쓰는 정의만 있는 세계.
pub(crate) struct World {
    definitions: String,
    path: String,
    /// 붙인 글이 없어도 서는가. 처음 물을 때 한 번만 돌려 본다.
    stands: OnceCell<Result<(), String>>,
}

/// 줄을 아는 만큼과 까닭. 줄은 예의 첫 줄을 1로 센다.
type Stopped = (Option<usize>, String);

enum Refusal {
    BeforeRun(Option<usize>, String),
    WhileRunning(String),
}

impl Prepared {
    /// 원문 전체가 먼저 읽혀야 한다. 못 읽으면 그 까닭을 돌려준다.
    pub(crate) fn read(source: &str, path: &str) -> Result<Self, String> {
        // 흐름 꼴처럼 먼저 풀어 써야 읽히는 원문도 있다. 줄은 그대로다.
        let prepared = ddonirang_lang::preprocess_frontdoor_source(source);
        let (source, program) = match ddonirang_lang::parse_v25(source, path) {
            Ok(program) => (source.to_owned(), program),
            Err(error) => match ddonirang_lang::parse_v25(&prepared, path) {
                Ok(program) => (prepared, program),
                Err(_) => return Err(format!("{}번째 줄: {}",
                    line_of(source, error.span.start.min(source.len())), error.message)),
            },
        };
        Ok(Self { source, program, path: path.to_owned() })
    }

    pub(crate) fn help(&self, seed: &SeedDef) -> Option<&HelpBlock> {
        self.program.origin.definition_help.get(&seed.id)
    }

    pub(crate) fn world(&self, word: &SeedDef) -> World {
        // 정의만으로는 돌 문장이 없다. 빈 글을 보이는 문장 하나가 세계를 세운다.
        let definitions = format!("{}\n\"\" 보여주기.", definitions_for(&self.source, &self.program, word));
        World { definitions, path: self.path.clone(), stands: OnceCell::new() }
    }
}

impl World {
    fn stands(&self) -> &Result<(), String> {
        self.stands.get_or_init(|| self.run("").map(|_| ()).map_err(|refusal| match refusal {
            Refusal::BeforeRun(_, message) | Refusal::WhileRunning(message) => format!(
                "이 낱말의 정의만으로는 돌지 않아, 막혀도 이 줄 탓인지 알 수 없습니다. 맨 바깥 문장이 만든 이름을 쓰면 `채비`에서 만드세요. {message}"),
        }))
    }

    /// 붙인 글의 자리는 붙인 글의 첫 글자를 0으로 센다.
    fn run(&self, snippet: &str) -> Result<Vec<String>, Refusal> {
        let source = format!("{}\n{snippet}\n", self.definitions);
        let start = self.definitions.len() + 1;
        let analysis = analyze_source(SourceAnalysisRequest {
            source_text: source.clone(),
            path: self.path.clone(),
            analysis_generation: 0,
            source_profile_identity: PROFILE.to_owned(),
        });
        if analysis.outcome != "ACCEPTED" {
            let first = analysis.diagnostics.iter().find(|diagnostic| diagnostic.severity == "error")
                .or_else(|| analysis.diagnostics.first());
            return Err(first.map_or_else(
                || Refusal::BeforeRun(None, analysis.outcome.to_owned()),
                |diagnostic| Refusal::BeforeRun(
                    diagnostic.span.as_ref().and_then(|span| span.start.checked_sub(start)),
                    plain(&diagnostic.message))));
        }
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
            &source, &self.path, Some(1), Some(PROFILE),
        ).map_err(|error| Refusal::WhileRunning(plain(&error.message)))?;
        Ok(summary["output_display"]["texts"].as_array().into_iter().flatten()
            .filter_map(|text| text.as_str().map(str::to_owned)).collect())
    }

    /// 맨 바깥 문장의 자리와, 홀로 적은 비교인지. 자리는 붙인 글 안에서 센다.
    pub(crate) fn sentences(&self, snippet: &str) -> Vec<(Span, bool)> {
        let source = format!("{}\n{snippet}\n", self.definitions);
        let start = self.definitions.len() + 1;
        let Ok(program) = ddonirang_lang::parse_v25_help_example(&source, &self.path, start) else { return Vec::new(); };
        program.root_stmts.iter().map(|statement| (stmt_span(statement), matches!(statement,
            Stmt::Expr { expr, .. } if matches!(&expr.kind, ExprKind::Infix { op, .. }
                if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=" | "=:=")))))
            .filter(|(span, _)| span.start >= start)
            .map(|(span, compares)| (Span::new(span.start - start, span.end - start), compares)).collect()
    }

    /// `checks`의 비교마다 참인지 돌려준다.
    pub(crate) fn compare(&self, authored: &str, checks: &[Span]) -> Result<Vec<bool>, Stopped> {
        let mut snippet = authored.to_owned();
        // 뒤에서부터 바꿔 앞의 자리를 지킨다. 줄 수는 그대로다.
        for (index, span) in checks.iter().enumerate().rev() {
            let text = authored[span.start..span.end].trim_end().trim_end_matches('.');
            snippet.replace_range(span.start..span.end, &format!(
                "({text})이면 {{ \"{MARK}참{index}\" 보여주기. }} 아니면 {{ \"{MARK}거짓{index}\" 보여주기. }}."));
        }
        let texts = self.run(&snippet).map_err(|refusal| match refusal {
            Refusal::BeforeRun(at, message) => (at.filter(|at| snippet.is_char_boundary(*at))
                .map(|at| line_of(&snippet, at)), message),
            Refusal::WhileRunning(message) => (None, message),
        })?;
        Ok((0..checks.len()).map(|index| texts.iter().any(|text| *text == format!("{MARK}참{index}"))).collect())
    }

    fn example(&self, authored: &str, first_line: usize) -> ExampleOutcome {
        let checks: Vec<Span> = self.sentences(authored).into_iter()
            .filter_map(|(span, compares)| compares.then_some(span)).collect();
        let holds = match self.compare(authored, &checks) {
            Ok(holds) => holds,
            Err((line, message)) => return ExampleOutcome::Fails(Failure {
                line: line.map(|line| first_line + line - 1), message }),
        };
        let wrong: Vec<_> = checks.iter().zip(holds).filter(|(_, holds)| !holds).map(|(span, _)| (
            first_line + line_of(authored, span.start) - 1,
            authored[span.start..span.end].trim().to_owned())).collect();
        if wrong.is_empty() { ExampleOutcome::Holds(checks.len()) } else { ExampleOutcome::False(wrong) }
    }

    pub(crate) fn rejected(&self, line: &str) -> RejectedOutcome {
        match self.run(line) {
            Ok(_) => RejectedOutcome::Ran,
            Err(_) if self.stands().is_err() => RejectedOutcome::Unknown(self.stands().clone().unwrap_err()),
            Err(Refusal::BeforeRun(_, message)) => RejectedOutcome::BeforeRun(message),
            Err(Refusal::WhileRunning(message)) => RejectedOutcome::WhileRunning(message),
        }
    }
}

/// 원문 전체가 먼저 읽혀야 한다. 못 읽으면 그 까닭을 돌려준다.
pub fn check_help(source: &str, path: &str) -> Result<Vec<DefinitionHelp>, String> {
    let prepared = Prepared::read(source, path)?;
    let source = prepared.source.as_str();
    let mut helps: Vec<(&SeedDef, &HelpBlock)> = prepared.program.items.iter()
        .filter_map(|TopLevelItem::SeedDef(seed)| prepared.help(seed).map(|help| (seed, help))).collect();
    helps.sort_by_key(|(_, help)| help.span.start);
    Ok(helps.into_iter().map(|(seed, help)| (seed, help, prepared.world(seed))).map(|(seed, help, world)| DefinitionHelp {
        name: seed.canonical_name.clone(),
        line: line_of(source, help.span.start),
        example: help.examples.map(|span|
            world.example(&source[span.start..span.end], line_of(source, span.start))),
        rejected: help.rejected.iter().flatten().map(|span| {
            let text = &source[span.start..span.end];
            (line_of(source, span.start), text.to_owned(), world.rejected(text))
        }).collect(),
    }).collect())
}

/// 사람이 읽는 글과 종료 부호. 하나라도 어긋나면 1이다.
pub fn report(checked: &[DefinitionHelp]) -> (String, i32) {
    if checked.is_empty() { return ("도움말이 붙은 정의가 없습니다.\n".into(), 0); }
    let mut out = String::new();
    for help in checked {
        let state = if !help.passed() { "확인 안 됨" }
            else if matches!(help.example, Some(ExampleOutcome::Holds(count)) if count > 0) { "확인됨" }
            else if help.example.is_some() { "돌기만 확인함" }
            else if !help.rejected.is_empty() { "틀린예만 확인됨" }
            else { "소개 글만 있음" };
        out.push_str(&format!("{} ({}번째 줄): {state}\n", help.name, help.line));
        match &help.example {
            Some(ExampleOutcome::Holds(count)) if *count > 0 => out.push_str(&format!("  예: 비교 {count}개가 모두 참\n")),
            Some(ExampleOutcome::Holds(_)) => out.push_str("  예: 끝까지 돎. 비교하는 문장은 없음\n"),
            Some(ExampleOutcome::False(wrong)) => for (line, text) in wrong {
                out.push_str(&format!("  예 {line}번째 줄: 참이 아님 — {text}\n"));
            },
            Some(ExampleOutcome::Fails(failure)) => {
                let place = failure.line.map(|line| format!(" {line}번째 줄")).unwrap_or_default();
                out.push_str(&format!("  예{place}: 돌지 않음 — {}\n", failure.message));
            }
            None => {}
        }
        for (line, text, outcome) in &help.rejected {
            out.push_str(&match outcome {
                RejectedOutcome::BeforeRun(message) => format!("  틀린예 {line}번째 줄: 실행 전 거부 — {text}\n    {message}\n"),
                RejectedOutcome::WhileRunning(message) => format!("  틀린예 {line}번째 줄: 돌다가 멈춤 — {text}\n    {message}\n"),
                RejectedOutcome::Unknown(message) => format!("  틀린예 {line}번째 줄: 알 수 없음 — {text}\n    {message}\n"),
                RejectedOutcome::Ran => format!("  틀린예 {line}번째 줄: 틀린 예인데 돌았음 — {text}\n"),
            });
        }
    }
    let failed = checked.iter().filter(|help| !help.passed()).count();
    out.push_str(&format!("도움말 {}개 가운데 확인 안 됨 {failed}개\n", checked.len()));
    (out, i32::from(failed > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "물 <- 1.\n채비 { 통:바른수 := 4. }.\n(전체:바른수~에서, 쓴것:바른수~을~를) 남은것:바른수:셈씨 := {\n    남은것 <- 전체 - 쓴것.\n}";
    const TAIL: &str = "\n(매마디)마다 { \"작품의 문장\" 보여주기. }.\n";

    fn check(help: &str) -> DefinitionHelp {
        let source = format!("{HEAD} 도움말 {{ {help} }}.{TAIL}");
        let mut checked = check_help(&source, "help.ddn").unwrap_or_else(|error| panic!("{source}\n{error}"));
        assert_eq!(checked.len(), 1);
        checked.remove(0)
    }

    #[test]
    fn help_comparisons_do_not_allow_discarded_values_in_ordinary_source() {
        assert!(ddonirang_lang::parse_v25("3 == 3.", "ordinary.ddn").is_err());
        assert!(matches!(check("예 { 3 == 3. 4. }.").example, Some(ExampleOutcome::Fails(_))));
    }

    #[test]
    fn examples_hold_only_when_every_comparison_is_true() {
        assert_eq!(check("\"글\". 예 { 8에서 3을 남은것 == 5. }.").example, Some(ExampleOutcome::Holds(1)));
        assert_eq!(check("\"글\". 예 { ㄱ := 9. (ㄱ에서 3을 남은것) > 5. 통 == 4. }.").example, Some(ExampleOutcome::Holds(2)));
        assert_eq!(check("\"글\". 예 { (8에서 3을 남은것) 보여주기. }.").example, Some(ExampleOutcome::Holds(0)));
        let wrong = check("\"글\".\n예 {\n 8에서 3을 남은것 == 5.\n 8에서 3을 남은것 == 6.\n}.");
        assert_eq!(wrong.example, Some(ExampleOutcome::False(vec![(8, "8에서 3을 남은것 == 6.".into())])));
        assert!(!wrong.passed());
    }

    #[test]
    fn a_broken_example_names_its_line() {
        let broken = check("\"글\".\n예 {\n 8에서 3을 남은것 == 5.\n (없는이름) 보여주기.\n}.");
        let Some(ExampleOutcome::Fails(failure)) = &broken.example else { panic!("{broken:?}") };
        assert_eq!(failure.line, Some(8), "{failure:?}");
    }

    #[test]
    fn rejected_lines_run_alone_and_must_stop() {
        let help = check("\"글\".\n틀린예 {\n (전체=8) 남은것.\n ㄱ := 1. ㄴ := 0. (ㄱ / ㄴ) 보여주기.\n 1 +* 2 ===.\n 8에서 3을 남은것.\n}.");
        assert!(matches!(help.rejected[0].2, RejectedOutcome::BeforeRun(_)), "{help:?}");
        assert!(matches!(help.rejected[1].2, RejectedOutcome::WhileRunning(_)), "{help:?}");
        assert!(matches!(help.rejected[2].2, RejectedOutcome::BeforeRun(_)), "{help:?}");
        assert_eq!(help.rejected[3].2, RejectedOutcome::Ran);
        assert!(!help.passed());
        assert_eq!(report(&[help]).1, 1);
    }

    #[test]
    fn definitions_without_other_statements_can_be_checked() {
        let source = "() 하나:바른수:셈씨 := { 하나 <- 1. } 도움말 { \"하나\". 예 { (() 하나) == 1. }. 틀린예 { 1 +* 2. }. }.";
        let checked = check_help(source, "help.ddn").unwrap();
        assert_eq!(checked[0].example, Some(ExampleOutcome::Holds(1)));
        assert!(checked[0].passed(), "{checked:?}");
        assert_eq!(plain("파싱 실패: 표현식 (29:6)\n1 +* 2.\n ^"), "표현식");
        assert_eq!(plain("0으로 나눌 수 없습니다"), "0으로 나눌 수 없습니다");
    }

    #[test]
    fn a_word_is_checked_with_only_the_definitions_it_uses() {
        let source = "물 := 1.\n() 붓기:움직씨 := { 물 <- 물 + 1. } 도움말 { \"물을 하나 늘립니다.\". 예 { 채비 { 물 := 3. }. () 붓기. 물 == 4. }. 틀린예 { (1) 붓기. }. }.\n\
            (ㄱ:바른수) 두배:바른수:셈씨 := { 두배 <- ㄱ * 2. }.\n\
            (ㄱ:바른수) 네배:바른수:셈씨 := { 네배 <- (((ㄱ) 두배하기)) 두배. } 도움말 { \"네 배\". 예 { ((3) 네배) == 12. }. 틀린예 { () 네배. }. }.\n() 붓기.";
        let checked = check_help(source, "help.ddn").unwrap();
        assert_eq!(checked[1].name, "네배");
        assert!(checked[1].passed(), "{checked:?}");
        // 맨 바깥에서 만든 이름을 쓰는 움직씨는 예에서 그 이름을 만들면 확인된다.
        assert_eq!(checked[0].example, Some(ExampleOutcome::Holds(1)), "{checked:?}");
        // 틀린예는 줄마다 새 세계라 `물`이 없어서 막힌 것과 가릴 수 없다.
        assert!(matches!(checked[0].rejected[0].2, RejectedOutcome::Unknown(_)), "{checked:?}");
        assert!(!checked[0].passed());
        let declared = source.replacen("물 := 1.", "채비 { 물:바른수 := 1. }.", 1).replacen("채비 { 물 := 3. }.", "물 <- 3.", 1);
        let declared = check_help(&declared, "help.ddn").unwrap();
        assert!(declared[0].passed(), "{declared:?}");
    }

    #[test]
    fn a_mention_starts_a_word() {
        assert!(mentions("(3을 두배한) 보여주기.", "두배"));
        assert!(!mentions("(3을 네두배) 보여주기.", "두배"));
    }

    #[test]
    fn a_source_without_help_has_nothing_to_check() {
        let checked = check_help("1 보여주기.", "help.ddn").unwrap();
        assert_eq!(report(&checked), ("도움말이 붙은 정의가 없습니다.\n".into(), 0));
    }
}
