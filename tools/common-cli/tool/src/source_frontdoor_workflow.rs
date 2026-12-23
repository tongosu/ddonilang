use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::artifact_output::{existing_input_output_alias, write_text_artifact_atomic};
use crate::lint::{analyze_lint_source, write_lint_patch_atomic};
use crate::preprocess::{validate_no_legacy_frontdoor_surface, prepare_frontdoor_runtime_source};
use crate::runtime_surface::canonicalize_shared_source_with_supported_profile;
use crate::source_analysis::{analyze_source, SourceAnalysisRequest};
use ddonirang_lang::{Expr, ExprKind, Literal, Stmt};

#[derive(Clone)]
pub struct SourceFrontdoorError {
    message: String,
    exit_code: i32,
    // Display-only data from this exact analysis, not decoded from message.
    analysis: Option<Box<crate::source_analysis::SourceAnalysisSnapshot>>,
}

// Preserve the existing public comparison and Debug contract. A message/equal
// error is never evidence that typed analysis or execution authority exists.
impl PartialEq for SourceFrontdoorError {
    fn eq(&self, other: &Self) -> bool { self.message == other.message && self.exit_code == other.exit_code }
}
impl Eq for SourceFrontdoorError {}
impl fmt::Debug for SourceFrontdoorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SourceFrontdoorError")
            .field("message", &self.message).field("exit_code", &self.exit_code).finish()
    }
}

impl SourceFrontdoorError {
    pub fn runtime(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: 1,
            analysis: None,
        }
    }

    pub fn input(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: 2,
            analysis: None,
        }
    }

    pub fn exit_code(&self) -> i32 {
        self.exit_code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// Candidate analysis from the actual producer. This is display data only,
    /// not a proof, parse bypass, execution admission, or durable permission.
    pub fn analysis(&self) -> Option<&crate::source_analysis::SourceAnalysisSnapshot> {
        self.analysis.as_deref()
    }
}

impl fmt::Display for SourceFrontdoorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for SourceFrontdoorError {}

impl std::ops::Deref for SourceFrontdoorError {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.message
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintWorkflowOutput {
    pub stdout: String,
    pub warnings: Vec<String>,
    pub patch_path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyInternalCheckArgs {
    pub emit_schema: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckTypeKind {
    Str,
    Bytes,
    Num,
    Bool,
    None,
    Unknown,
}

impl CheckTypeKind {
    fn name(self) -> Option<&'static str> {
        match self {
            Self::Str => Some("글"),
            Self::Bytes => Some("바이트열"),
            Self::Num => Some("수"),
            Self::Bool => Some("참거짓"),
            Self::None => Some("없음"),
            Self::Unknown => None,
        }
    }

    fn is_known(self) -> bool {
        self != Self::Unknown
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CheckSchemaEntry {
    name: String,
    type_name: String,
}

/// The same check producer's exact output and typed candidate analysis.
/// No Serialize implementation: this does not add fields to the check wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFrontdoorCheckOutput {
    stdout: String,
    exit_code: i32,
    analysis: crate::source_analysis::SourceAnalysisSnapshot,
}
impl SourceFrontdoorCheckOutput {
    pub fn analysis(&self) -> &crate::source_analysis::SourceAnalysisSnapshot { &self.analysis }
    pub fn into_output(self) -> (String, i32) { (self.stdout, self.exit_code) }
}

pub fn run_check_or_build_supported_profile_output(
    file: &Path,
    source_profile: &str,
) -> Result<SourceFrontdoorCheckOutput, SourceFrontdoorError> {
    let source = read_source(file, "E_CLI_SOURCE_READ", "E_CLI_SOURCE_UTF8", false)?;
    let snapshot = analyze_supported_source(&source, file, source_profile);
    let exit_code = if snapshot.outcome == "ACCEPTED" { 0 } else { 1 };
    let output = serde_json::to_string_pretty(&snapshot)
        .map(|text| format!("{text}\n"))
        .map_err(|error| SourceFrontdoorError::runtime(format!("E_CLI_JSON_SERIALIZE {error}")))?;
    Ok(SourceFrontdoorCheckOutput { stdout: output, exit_code, analysis: snapshot })
}

/// Existing tuple API remains byte/exit compatible and uses the same producer.
pub fn run_check_or_build_supported_profile(
    file: &Path,
    source_profile: &str,
) -> Result<(String, i32), SourceFrontdoorError> {
    run_check_or_build_supported_profile_output(file, source_profile)
        .map(SourceFrontdoorCheckOutput::into_output)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn check_disk_execution_source(file: &Path) -> Result<std::path::PathBuf, String> {
    crate::logical_source_path::check_disk_source(file)
}

pub fn validate_supported_source_for_execution(
    source: &str,
    file: &Path,
    source_profile: &str,
) -> Result<(), SourceFrontdoorError> {
    let snapshot = analyze_supported_source(source, file, source_profile);
    if snapshot.outcome == "ACCEPTED" {
        return Ok(());
    }
    let output = serde_json::to_string_pretty(&snapshot)
        .map_err(|error| SourceFrontdoorError::runtime(format!("E_CLI_JSON_SERIALIZE {error}")))?;
    Err(SourceFrontdoorError { message: output, exit_code: 1, analysis: Some(Box::new(snapshot)) })
}

fn analyze_supported_source(
    source: &str,
    file: &Path,
    source_profile: &str,
) -> crate::source_analysis::SourceAnalysisSnapshot {
    analyze_source(SourceAnalysisRequest {
        source_text: source.to_string(),
        path: file.display().to_string(),
        analysis_generation: 0,
        source_profile_identity: source_profile.to_string(),
    })
}

/// Internal check and build use V25 source with the existing v0 schema projection.
pub fn run_check_or_build_legacy_internal_custody(
    file: &Path,
    args: LegacyInternalCheckArgs,
) -> Result<(), String> {
    let source = fs::read_to_string(file).map_err(|error| error.to_string())?;
    // Static custody uses the real source, never the runtime synthetic-seed wrapper.
    validate_no_legacy_frontdoor_surface(&source)?;
    let prepared = prepare_frontdoor_runtime_source(&source);
    let program =
        ddonirang_lang::parse_v25(&prepared, &file.display().to_string())
            .map_err(|error| {
                format!(
                    "{}: {} ({}#bytes={}:{})",
                    error.code(),
                    error.message,
                    file.display(),
                    error.span.start,
                    error.span.end
                )
            })?;

    let mut symbols = BTreeMap::<String, CheckTypeKind>::new();
    collect_check_symbols(&program.root_stmts, &mut symbols, file)?;
    // Existing custody schema is for root assignments, not callable/hook locals.

    if args.emit_schema {
        let entries = symbols
            .iter()
            .filter_map(|(name, kind)| {
                kind.name().map(|type_name| CheckSchemaEntry {
                    name: name.clone(),
                    type_name: type_name.to_string(),
                })
            })
            .collect::<Vec<_>>();
        write_check_schema(file, &entries)?;
    }
    Ok(())
}

fn collect_check_symbols(
    stmts: &[Stmt],
    symbols: &mut BTreeMap<String, CheckTypeKind>,
    file: &Path,
) -> Result<(), String> {
    for stmt in stmts {
        let Stmt::Mutate { target, value, .. } = stmt else {
            continue;
        };
        if matches!(&target.kind, ExprKind::FieldAccess { .. }) && !check_explicit_resource_root(target) {
            return Err(format!("E_CHECK_SCHEMA_FIELD_BOUNDARY: 기존 v0 schema와 현재 필드 대상의 결속이 달라 이 정적 산출물을 내보내지 않습니다 ({}#bytes={}:{})",file.display(),target.span.start,target.span.end));
        }
        let Some(name) = check_target_name(target) else {
            continue;
        };
        let value_type = check_expr_type(value, symbols);
        if let Some(existing) = symbols.get(&name).copied() {
            if existing.is_known() && value_type.is_known() && existing != value_type {
                return Err(format!(
                    "E_CHECK_TYPE_MISMATCH {} {} -> {}",
                    name,
                    existing.name().unwrap_or("알수없음"),
                    value_type.name().unwrap_or("알수없음")
                ));
            }
            return Err(format!("E_CHECK_DUPLICATE_SYMBOL {name}"));
        }
        symbols.insert(name, value_type);
    }
    Ok(())
}

fn check_explicit_resource_root(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Var(name) => matches!(name.as_str(),"살림"|"바탕"|"샘"|"제"),
        ExprKind::FieldAccess { target, .. } => check_explicit_resource_root(target),
        _ => false,
    }
}

// Preserve the existing check/schema resource namespace. This is not source lowering.
fn check_symbol_key(name: &str) -> String {
    match name.split('.').next() {
        Some("살림" | "바탕" | "샘" | "제") => name.to_string(),
        _ => format!("살림.{name}"),
    }
}

fn check_target_name(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Var(name) => Some(check_symbol_key(name)),
        ExprKind::FieldAccess { target, field, .. } => {
            check_target_name(target).map(|prefix| format!("{prefix}.{field}"))
        }
        _ => None,
    }
}

fn check_expr_type(expr: &Expr, symbols: &BTreeMap<String, CheckTypeKind>) -> CheckTypeKind {
    match &expr.kind {
        ExprKind::Literal(literal) => match literal {
            Literal::String(_) | Literal::Atom(_) => CheckTypeKind::Str,
            Literal::Int(_) | Literal::Fixed64(_) | Literal::ExactDecimal { .. } | Literal::ExactInteger { .. } | Literal::Binary64 { .. } => CheckTypeKind::Num,
            Literal::Bool(_) => CheckTypeKind::Bool,
            Literal::None => CheckTypeKind::None,
            Literal::Bytes(_) => CheckTypeKind::Bytes,
            Literal::Regex(_) | Literal::Resource(_) => CheckTypeKind::Unknown,
        },
        ExprKind::Var(name) if matches!(name.as_str(),"참"|"거짓") => CheckTypeKind::Bool,
        ExprKind::Var(name) => symbols.get(&check_symbol_key(name)).copied().unwrap_or(CheckTypeKind::Unknown),
        ExprKind::FieldAccess { .. } => check_target_name(expr).and_then(|name|symbols.get(&name).copied()).unwrap_or(CheckTypeKind::Unknown),
        ExprKind::Infix { op, .. }
            if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") =>
        {
            CheckTypeKind::Bool
        }
        ExprKind::Infix { .. } | ExprKind::Call { .. } | ExprKind::FormulaEval { .. } => {
            CheckTypeKind::Num
        }
        ExprKind::TemplateRender { .. } => CheckTypeKind::Str,
        ExprKind::Nuance { expr, .. } | ExprKind::Suffix { value: expr, .. } => {
            check_expr_type(expr, symbols)
        }
        _ => CheckTypeKind::Unknown,
    }
}

fn write_check_schema(source_path: &Path, entries: &[CheckSchemaEntry]) -> Result<(), String> {
    let mut output = String::from("{\n  \"version\": 0,\n  \"symbols\": [\n");
    for (index, entry) in entries.iter().enumerate() {
        output.push_str("    { \"name\": \"");
        output.push_str(&crate::state_trace_wire::escape_json_string_contents(
            &entry.name,
        ));
        output.push_str("\", \"type\": \"");
        output.push_str(&crate::state_trace_wire::escape_json_string_contents(
            &entry.type_name,
        ));
        output.push_str("\" }");
        if index + 1 < entries.len() {
            output.push(',');
        }
        output.push('\n');
    }
    output.push_str("  ]\n}\n");
    write_text_artifact_atomic(&check_schema_path(source_path), &output)
}

pub fn check_schema_path(source_path: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    source_path.to_string_lossy().hash(&mut hasher);
    let digest = hasher.finish();
    let stem = source_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("ddn");
    let safe_stem = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    crate::paths::build_dir()
        .join("check_schema")
        .join(format!("{safe_stem}.{digest:016x}.ddn.schema.json"))
}

pub fn run_canon_supported_profile(
    file: &Path,
    source_profile: &str,
    out: Option<&Path>,
    check: bool,
) -> Result<String, SourceFrontdoorError> {
    let source = read_source(file, "E_CLI_SOURCE_READ", "E_CLI_SOURCE_UTF8", false)?;
    let canonical =
        canonicalize_shared_source_with_supported_profile(&source, Some(source_profile))
            .map_err(SourceFrontdoorError::runtime)?;
    let mut ddn = canonical.ddn;
    if !ddn.ends_with('\n') {
        ddn.push('\n');
    }
    if check && !canon_matches(&source, &ddn) {
        return Err(SourceFrontdoorError::runtime(format!(
            "E_CANON_CHECK_MISMATCH 정본 불일치: {}",
            file.display()
        )));
    }
    if let Some(path) = out {
        write_text_artifact_atomic(path, &ddn)
            .map_err(|error| SourceFrontdoorError::runtime(format!("E_CLI_WRITE {error}")))?;
        Ok(String::new())
    } else {
        Ok(ddn)
    }
}

pub fn run_maegim_control_supported_profile(
    file: &Path,
    source_profile: &str,
) -> Result<String, SourceFrontdoorError> {
    let source = read_source(file, "E_CLI_SOURCE_READ", "E_CLI_SOURCE_UTF8", false)?;
    // The control plan is a source-local projection. Imported definitions are
    // resolved later, when the caller prepares or runs its whole project.
    if source_profile != "v1-core-v25" {
        return Err(SourceFrontdoorError::input(
            "E_SOURCE_PROFILE_UNSUPPORTED 맺음 제어 계획은 v1-core-v25 글판을 사용합니다",
        ));
    }
    validate_no_legacy_frontdoor_surface(&source).map_err(SourceFrontdoorError::input)?;
    crate::canon::v25_maegim_control_plan(&source)
        .map_err(|error| SourceFrontdoorError::runtime(error.to_string()))
}

pub fn run_guseong_plan_supported_profile(
    file: &Path,
    source_profile: &str,
) -> Result<String, SourceFrontdoorError> {
    let source = read_source(file, "E_CLI_SOURCE_READ", "E_CLI_SOURCE_UTF8", false)?;
    if source_profile != "v1-core-v25" {
        return Err(SourceFrontdoorError::input(
            "E_SOURCE_PROFILE_UNSUPPORTED 구성 계획은 v1-core-v25 글판을 사용합니다",
        ));
    }
    crate::canon::v25_guseong_plan(&source)
        .map_err(|error| SourceFrontdoorError::runtime(error.to_string()))
}

pub fn run_lint_supported_profile(
    file: &Path,
    source_profile: &str,
    suggest_patch: bool,
    out: Option<&Path>,
) -> Result<LintWorkflowOutput, SourceFrontdoorError> {
    let source = read_source(file, "E_LINT_READ", "E_LINT_READ_UTF8", true)?;
    let analysis = analyze_lint_source(&source, &file.to_string_lossy(), source_profile)
        .map_err(SourceFrontdoorError::input)?;
    let patch_path = suggest_patch.then(|| {
        out.map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("ddn.patch.json"))
    });
    let stdout = if let Some(path) = patch_path.as_ref() {
        // 제안 패치는 원문을 수정하는 apply가 아니다. 쓰기 전 경로 별칭도 거부한다.
        if existing_input_output_alias(file, path) {
            return Err(SourceFrontdoorError::input(
                "E_CLI_OUTPUT_ALIASES_INPUT 패치 저장 경로가 입력 원문과 같습니다. --out에 다른 파일을 지정하세요.",
            ));
        }
        write_lint_patch_atomic(path, &analysis.patch_json)
            .map_err(SourceFrontdoorError::runtime)?;
        format!("patch_written={}\n", path.display())
    } else {
        String::new()
    };
    Ok(LintWorkflowOutput {
        stdout,
        warnings: analysis.warnings,
        patch_path,
    })
}

fn read_source(
    file: &Path,
    read_code: &str,
    utf8_code: &str,
    input_error: bool,
) -> Result<String, SourceFrontdoorError> {
    let build_error = |message: String| {
        if input_error {
            SourceFrontdoorError::input(message)
        } else {
            SourceFrontdoorError::runtime(message)
        }
    };
    let bytes = fs::read(file)
        .map_err(|error| build_error(format!("{read_code} {} {error}", file.display())))?;
    String::from_utf8(bytes)
        .map_err(|error| build_error(format!("{utf8_code} {} {error}", file.display())))
}

fn canon_matches(source: &str, canonical: &str) -> bool {
    canonical.trim_end() == source.trim_end()
}

#[cfg(test)]
mod tests {
    use super::{
        check_schema_path, run_check_or_build_legacy_internal_custody, LegacyInternalCheckArgs,
    };
    use std::fs;
    use std::path::Path;

    struct TemporarySource(std::path::PathBuf);

    impl Drop for TemporarySource {
        fn drop(&mut self) {
            if let Some(directory) = self.0.parent() {
                let _ = fs::remove_dir_all(directory);
            }
        }
    }

    fn temporary_source(name: &str, source: &str) -> TemporarySource {
        let directory =
            std::env::temp_dir().join(format!("ddn-shared-check-{}-{}", std::process::id(), name));
        fs::create_dir_all(&directory).expect("create test directory");
        let path = directory.join("main.ddn");
        fs::write(&path, source).expect("write test source");
        TemporarySource(path)
    }

    #[test]
    fn legacy_internal_check_uses_shared_parser_and_rejects_duplicates() {
        let path = temporary_source("duplicate", "나이 <- 10.\n나이 <- 11.\n");
        let error = run_check_or_build_legacy_internal_custody(
            &path.0,
            LegacyInternalCheckArgs { emit_schema: false },
        )
        .expect_err("duplicate must fail closed");
        assert!(error.contains("E_CHECK_DUPLICATE_SYMBOL 나이"));
    }

    #[test]
    fn legacy_internal_check_rejects_type_flip() {
        let path = temporary_source("type-flip", "x <- 1.\nx <- \"글\".\n");
        let error = run_check_or_build_legacy_internal_custody(
            &path.0,
            LegacyInternalCheckArgs { emit_schema: false },
        )
        .expect_err("type flip must fail closed");
        assert!(error.contains("E_CHECK_TYPE_MISMATCH x 수 -> 글"));
    }

    #[test]
    fn schema_path_is_redirected_to_build_cache_zone() {
        let source = Path::new("solutions/seamgrim_ui_mvp/lessons/foo/lesson.ddn");
        let output = check_schema_path(source);
        let output = output.to_string_lossy().replace('\\', "/");
        assert!(output.contains("/check_schema/"));
        assert!(output.ends_with(".ddn.schema.json"));
        assert!(!output.contains("/lessons/foo/ddn.schema.json"));
    }
}


#[cfg(test)]
mod display_diagnostic_tests {
    use super::*;

    #[test]
    fn display_analysis_is_exact_producer_data_and_preserves_old_error_contract() {
        let source = "합 := (2 + ).\n";
        let error = validate_supported_source_for_execution(source, Path::new("한글.ddn"), "v1-core-v25").unwrap_err();
        let snapshot = error.analysis().unwrap();
        assert_eq!(snapshot.outcome, "REJECTED");
        assert_eq!(snapshot.diagnostics[0].code, "E_PARSE");
        assert_eq!(snapshot.source_revision_identity, format!("blake3:{}", blake3::hash(source.as_bytes()).to_hex()));
        assert_eq!(error.message(), serde_json::to_string_pretty(snapshot).unwrap());
        assert_eq!(error.exit_code(), 1);
        let opaque = SourceFrontdoorError::runtime(error.message());
        assert!(opaque.analysis().is_none()); // A JSON-looking message never supplies typed facts.
        assert_eq!(error, opaque); // Old equality is intentionally not admission evidence.
        assert_eq!(format!("{error:?}"), format!("{opaque:?}"));
        assert_eq!(error.to_string(), error.message());
        assert_eq!(&*error, error.message());
    }

    #[test]
    fn display_check_output_matches_old_wire_and_keeps_source_revisions_separate() {
        let directory = std::env::temp_dir().join(format!("ddn-display-analysis-{}-check", std::process::id()));
        fs::create_dir(&directory).unwrap(); // Own fixture only; preserve it for evidence.
        let file = directory.join("한글.ddn");
        fs::write(&file, "합 := (2 + ).\n").unwrap();
        let rejected = run_check_or_build_supported_profile_output(&file, "v1-core-v25").unwrap();
        let before = rejected.analysis().clone();
        let old_api = run_check_or_build_supported_profile(&file, "v1-core-v25").unwrap();
        assert_eq!(rejected.clone().into_output(), old_api);
        let wire: serde_json::Value = serde_json::from_str(&old_api.0).unwrap();
        assert_eq!(wire.as_object().unwrap().len(), 6);
        assert_eq!(wire, serde_json::to_value(&before).unwrap());
        assert_eq!(old_api.1, 1);
        fs::write(&file, "합 := 2 + 3.\n합 보여주기.\n").unwrap();
        let accepted = run_check_or_build_supported_profile_output(&file, "v1-core-v25").unwrap();
        assert_eq!(accepted.analysis().outcome, "ACCEPTED");
        assert_ne!(accepted.analysis().source_revision_identity, before.source_revision_identity);
        assert_eq!(rejected.analysis(), &before);
        assert_eq!(accepted.into_output().1, 0);
    }

    #[test]
    fn display_input_and_runtime_strings_never_acquire_analysis_by_content() {
        for error in [SourceFrontdoorError::input("{\"diagnostics\":[{\"code\":\"E_PARSE\"}]}"),
                      SourceFrontdoorError::runtime("E_PARSE: user content")] {
            assert!(error.analysis().is_none());
        }
        assert!(validate_supported_source_for_execution("합 := 2 + 3.", Path::new("정상.ddn"), "v1-core-v25").is_ok());
    }
}
