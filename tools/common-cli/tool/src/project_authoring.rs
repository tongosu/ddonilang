use std::collections::{BTreeMap, BTreeSet};

use ddonirang_lang::{
    has_model_surface, utf16_position, AtSuffix, Body, CanonProgram, DeclKind, Expr, ExprKind,
    Initialization, Lexer, Literal, ModelExpr, ModelProgram, ModelSpan, ParseMode, PrimaryRole,
    SeedKind, Span, Stmt, Token, TokenKind, TopLevelItem, TypeRef,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::local_project::{self, LocalProjectError, VirtualProjectSource};

mod locations;

use self::locations::{definition_location, reference_location};

pub const PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA: &str =
    "ddn.project_authoring_snapshot_request.v1";
pub const PROJECT_AUTHORING_SNAPSHOT_SCHEMA: &str = "ddn.project_authoring_snapshot.v1";
pub const PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA: &str = "ddn.project_authoring_cursor_request.v1";
pub const PROJECT_AUTHORING_NAVIGATION_SCHEMA: &str = "ddn.project_authoring_navigation.v1";
pub const PROJECT_AUTHORING_HOVER_SCHEMA: &str = "ddn.project_authoring_hover.v1";
pub const PROJECT_AUTHORING_COMPLETION_SCHEMA: &str = "ddn.project_authoring_completion.v1";
pub const PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA: &str = "ddn.project_authoring_rename_request.v1";
pub const PROJECT_AUTHORING_RENAME_PLAN_SCHEMA: &str = "ddn.project_authoring_rename_plan.v1";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectAuthoringSnapshotRequest {
    pub schema: String,
    pub source: VirtualProjectSource,
    pub source_version: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectAuthoringCursorRequest {
    pub schema: String,
    pub source: VirtualProjectSource,
    pub source_version: String,
    pub expected_project_source_sha256: String,
    pub expected_snapshot_sha256: String,
    pub path: String,
    pub byte_offset: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectAuthoringRenameRequest {
    pub schema: String,
    pub source: VirtualProjectSource,
    pub source_version: String,
    pub expected_project_source_sha256: String,
    pub expected_snapshot_sha256: String,
    pub path: String,
    pub byte_offset: usize,
    pub new_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectAuthoringSnapshot {
    pub schema: &'static str,
    pub source_version: String,
    pub project_source_sha256: String,
    pub project_graph_sha256: Option<String>,
    pub root_path: String,
    pub entry_path: String,
    pub files: Vec<AuthoringFileSnapshot>,
    pub imports: Vec<AuthoringImport>,
    pub exports: Vec<AuthoringExport>,
    pub scopes: Vec<AuthoringScope>,
    pub definitions: Vec<AuthoringDefinition>,
    pub references: Vec<AuthoringReference>,
    pub diagnostics: Vec<AuthoringDiagnostic>,
    pub snapshot_sha256: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringFileSnapshot {
    pub path: String,
    pub role: String,
    pub source_sha256: String,
    pub utf8_bytes: usize,
    pub parse_status: &'static str,
    pub parse_span_mode: &'static str,
    pub wrapper_prefix_bytes: usize,
    pub definition_count: usize,
    pub scope_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringSourceRange {
    pub start: usize,
    pub end: usize,
    pub start_line: usize,
    pub start_column_utf16: usize,
    pub end_line: usize,
    pub end_column_utf16: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringImport {
    pub id: String,
    pub importer_path: String,
    pub alias: String,
    pub source: String,
    pub resolved_path: String,
    pub alias_range: Option<AuthoringSourceRange>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringExport {
    pub module_path: String,
    pub external_name: String,
    pub internal_name: String,
    pub name_range: Option<AuthoringSourceRange>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringScope {
    pub id: String,
    pub path: String,
    pub parent_id: Option<String>,
    pub kind: &'static str,
    pub range: AuthoringSourceRange,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringDefinition {
    pub id: String,
    pub name: String,
    pub normalized_name: String,
    pub kind: &'static str,
    pub path: String,
    pub scope_id: String,
    pub range: AuthoringSourceRange,
    pub type_label: Option<String>,
    pub unit: Option<String>,
    pub value_label: Option<String>,
    pub constant: bool,
    pub explicit: bool,
    pub export_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringReference {
    pub name: String,
    pub normalized_name: String,
    pub path: String,
    pub scope_id: String,
    pub range: AuthoringSourceRange,
    pub definition_id: Option<String>,
    pub import_id: Option<String>,
    pub resolution: &'static str,
    pub write: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringDiagnostic {
    pub code: String,
    pub message: String,
    pub severity: &'static str,
    pub source_ref: Option<String>,
    pub source_range: Option<AuthoringSourceRange>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectAuthoringNavigationResult {
    pub schema: &'static str,
    pub operation: &'static str,
    pub status: &'static str,
    pub source_version: String,
    pub project_source_sha256: String,
    pub snapshot_sha256: String,
    pub symbol_id: Option<String>,
    pub symbol_name: Option<String>,
    pub declaration: Option<AuthoringNavigationLocation>,
    pub references: Vec<AuthoringNavigationLocation>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringNavigationLocation {
    pub path: String,
    pub range: AuthoringSourceRange,
    pub name: String,
    pub kind: String,
    pub declaration: bool,
    pub write: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectAuthoringHoverResult {
    pub schema: &'static str,
    pub status: &'static str,
    pub source_version: String,
    pub project_source_sha256: String,
    pub snapshot_sha256: String,
    pub symbol_id: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub type_label: Option<String>,
    pub unit: Option<String>,
    pub value_label: Option<String>,
    pub declaration: Option<AuthoringNavigationLocation>,
    pub import_source: Option<String>,
    pub evidence: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringCompletionItem {
    pub label: String,
    pub kind: String,
    pub origin: String,
    pub detail: String,
    pub insert_text: String,
    pub definition_id: Option<String>,
    pub conflict: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectAuthoringCompletionResult {
    pub schema: &'static str,
    pub status: &'static str,
    pub source_version: String,
    pub project_source_sha256: String,
    pub snapshot_sha256: String,
    pub path: String,
    pub replace_range: AuthoringSourceRange,
    pub prefix: String,
    pub items: Vec<AuthoringCompletionItem>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringRenameEdit {
    pub path: String,
    pub range: AuthoringSourceRange,
    pub old_text: String,
    pub new_text: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthoringRenameFilePatch {
    pub path: String,
    pub expected_source_sha256: String,
    pub edits: Vec<AuthoringRenameEdit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectAuthoringRenamePlan {
    pub schema: &'static str,
    pub status: &'static str,
    pub source_version: String,
    pub project_source_sha256: String,
    pub snapshot_sha256: String,
    pub symbol_id: Option<String>,
    pub old_name: Option<String>,
    pub new_name: String,
    pub files: Vec<AuthoringRenameFilePatch>,
    pub affected_reference_count: usize,
    pub plan_sha256: String,
    pub message: String,
}

struct ParsedAuthoringFile {
    program: Option<CanonProgram>,
    tokens: Vec<Token>,
    parse_status: &'static str,
    parse_span_mode: &'static str,
    shift: usize,
    diagnostic: Option<AuthoringDiagnostic>,
}

#[derive(Debug, Clone)]
struct RawOccurrence {
    name: String,
    path: String,
    scope_id: String,
    start: usize,
    end: usize,
    write: bool,
}

pub fn build_project_authoring_snapshot_json(
    request_json: &str,
) -> Result<String, LocalProjectError> {
    let request: ProjectAuthoringSnapshotRequest =
        serde_json::from_str(request_json).map_err(|err| {
            LocalProjectError::new(
                "E_PROJECT_AUTHORING_REQUEST_JSON",
                format!("authoring snapshot 요청 JSON을 읽을 수 없습니다: {err}"),
            )
        })?;
    let snapshot = build_project_authoring_snapshot(request)?;
    serde_json::to_string(&snapshot)
        .map(|mut text| {
            text.push('\n');
            text
        })
        .map_err(|err| {
            LocalProjectError::new(
                "E_PROJECT_AUTHORING_SERIALIZE",
                format!("authoring snapshot을 직렬화할 수 없습니다: {err}"),
            )
        })
}

pub fn build_project_authoring_definition_json(
    request_json: &str,
) -> Result<String, LocalProjectError> {
    build_project_authoring_navigation_json(request_json, "definition")
}

pub fn build_project_authoring_references_json(
    request_json: &str,
) -> Result<String, LocalProjectError> {
    build_project_authoring_navigation_json(request_json, "references")
}

pub fn build_project_authoring_hover_json(request_json: &str) -> Result<String, LocalProjectError> {
    let request = parse_cursor_request(request_json)?;
    serialize_authoring_result(&build_project_authoring_hover(request)?, "hover")
}

pub fn build_project_authoring_completion_json(
    request_json: &str,
) -> Result<String, LocalProjectError> {
    let request = parse_cursor_request(request_json)?;
    serialize_authoring_result(&build_project_authoring_completion(request)?, "completion")
}

pub fn build_project_authoring_rename_preview_json(
    request_json: &str,
) -> Result<String, LocalProjectError> {
    let request: ProjectAuthoringRenameRequest =
        serde_json::from_str(request_json).map_err(|err| {
            LocalProjectError::new(
                "E_PROJECT_AUTHORING_RENAME_JSON",
                format!("authoring rename 요청 JSON을 읽을 수 없습니다: {err}"),
            )
        })?;
    serialize_authoring_result(
        &build_project_authoring_rename_preview(request)?,
        "rename plan",
    )
}

fn parse_cursor_request(
    request_json: &str,
) -> Result<ProjectAuthoringCursorRequest, LocalProjectError> {
    serde_json::from_str(request_json).map_err(|err| {
        LocalProjectError::new(
            "E_PROJECT_AUTHORING_CURSOR_JSON",
            format!("authoring cursor 요청 JSON을 읽을 수 없습니다: {err}"),
        )
    })
}

fn serialize_authoring_result<T: Serialize>(
    value: &T,
    label: &str,
) -> Result<String, LocalProjectError> {
    serde_json::to_string(value)
        .map(|mut text| {
            text.push('\n');
            text
        })
        .map_err(|err| {
            LocalProjectError::new(
                "E_PROJECT_AUTHORING_SERIALIZE",
                format!("authoring {label}{particle} 직렬화할 수 없습니다: {err}", particle = ddonirang_lang::name_particle(&label, "을")),
            )
        })
}

fn build_project_authoring_navigation_json(
    request_json: &str,
    operation: &'static str,
) -> Result<String, LocalProjectError> {
    let request = parse_cursor_request(request_json)?;
    let result = build_project_authoring_navigation(request, operation)?;
    serde_json::to_string(&result)
        .map(|mut text| {
            text.push('\n');
            text
        })
        .map_err(|err| {
            LocalProjectError::new(
                "E_PROJECT_AUTHORING_SERIALIZE",
                format!("authoring navigation을 직렬화할 수 없습니다: {err}"),
            )
        })
}

fn build_project_authoring_navigation(
    request: ProjectAuthoringCursorRequest,
    operation: &'static str,
) -> Result<ProjectAuthoringNavigationResult, LocalProjectError> {
    if request.schema != PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_CURSOR_SCHEMA",
            format!("schema는 {PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA} 이어야 합니다"),
        ));
    }
    let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
        schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
        source: request.source,
        source_version: request.source_version,
    })?;
    if snapshot.project_source_sha256 != request.expected_project_source_sha256
        || snapshot.snapshot_sha256 != request.expected_snapshot_sha256
    {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_STALE",
            "cursor 요청의 project source/snapshot identity가 현재 Rust snapshot과 다릅니다",
        ));
    }
    let base = |status, message: String| ProjectAuthoringNavigationResult {
        schema: PROJECT_AUTHORING_NAVIGATION_SCHEMA,
        operation,
        status,
        source_version: snapshot.source_version.clone(),
        project_source_sha256: snapshot.project_source_sha256.clone(),
        snapshot_sha256: snapshot.snapshot_sha256.clone(),
        symbol_id: None,
        symbol_name: None,
        declaration: None,
        references: Vec::new(),
        message,
    };
    let definition_at_cursor = snapshot.definitions.iter().find(|definition| {
        definition.path == request.path
            && range_contains_offset(&definition.range, request.byte_offset)
    });
    let import_at_cursor = snapshot.imports.iter().find(|import| {
        import.importer_path == request.path
            && import
                .alias_range
                .as_ref()
                .is_some_and(|range| range_contains_offset(range, request.byte_offset))
    });
    let reference_at_cursor = snapshot
        .references
        .iter()
        .filter(|reference| {
            reference.path == request.path
                && range_contains_offset(&reference.range, request.byte_offset)
        })
        .min_by_key(|reference| reference.range.end - reference.range.start);

    if let Some(import) = import_at_cursor {
        let Some(range) = import.alias_range.clone() else {
            return Ok(base(
                "not_found",
                "쓰임 별칭의 정확한 선언 위치가 없습니다".to_string(),
            ));
        };
        let declaration = AuthoringNavigationLocation {
            path: import.importer_path.clone(),
            range,
            name: import.alias.clone(),
            kind: "import_alias".to_string(),
            declaration: true,
            write: false,
        };
        let references = if operation == "references" {
            snapshot
                .references
                .iter()
                .filter(|reference| reference.import_id.as_deref() == Some(import.id.as_str()))
                .map(reference_location)
                .collect()
        } else {
            Vec::new()
        };
        return Ok(ProjectAuthoringNavigationResult {
            symbol_id: Some(import.id.clone()),
            symbol_name: Some(import.alias.clone()),
            declaration: Some(declaration),
            references,
            status: "found",
            message: "Rust linker의 쓰임 별칭 선언을 찾았습니다".to_string(),
            ..base("found", String::new())
        });
    }

    let definition = if let Some(definition) = definition_at_cursor {
        Some(definition)
    } else if let Some(reference) = reference_at_cursor {
        if reference.resolution == "ambiguous" {
            return Ok(base(
                "ambiguous",
                "여러 lexical/export 후보가 있어 첫 정의를 임의 선택하지 않았습니다".to_string(),
            ));
        }
        reference.definition_id.as_ref().and_then(|id| {
            snapshot
                .definitions
                .iter()
                .find(|definition| &definition.id == id)
        })
    } else {
        None
    };
    let Some(definition) = definition else {
        return Ok(base(
            "not_found",
            "cursor에 AST로 결속된 DDN 정의가 없습니다".to_string(),
        ));
    };
    let declaration = definition_location(definition);
    let references = if operation == "references" {
        snapshot
            .references
            .iter()
            .filter(|reference| reference.definition_id.as_deref() == Some(definition.id.as_str()))
            .map(reference_location)
            .collect()
    } else {
        Vec::new()
    };
    Ok(ProjectAuthoringNavigationResult {
        symbol_id: Some(definition.id.clone()),
        symbol_name: Some(definition.name.clone()),
        declaration: Some(declaration),
        references,
        status: "found",
        message: "Rust AST lexical binding으로 정의를 찾았습니다".to_string(),
        ..base("found", String::new())
    })
}

fn range_contains_offset(range: &AuthoringSourceRange, offset: usize) -> bool {
    range.start <= offset
        && (offset < range.end || (range.start == range.end && offset == range.end))
}

fn checked_cursor_snapshot(
    request: &ProjectAuthoringCursorRequest,
) -> Result<ProjectAuthoringSnapshot, LocalProjectError> {
    if request.schema != PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_CURSOR_SCHEMA",
            format!("schema는 {PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA} 이어야 합니다"),
        ));
    }
    let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
        schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
        source: request.source.clone(),
        source_version: request.source_version.clone(),
    })?;
    if snapshot.project_source_sha256 != request.expected_project_source_sha256
        || snapshot.snapshot_sha256 != request.expected_snapshot_sha256
    {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_STALE",
            "cursor 요청의 project source/snapshot identity가 현재 Rust snapshot과 다릅니다",
        ));
    }
    Ok(snapshot)
}

fn definition_for_cursor<'a>(
    snapshot: &'a ProjectAuthoringSnapshot,
    path: &str,
    byte_offset: usize,
) -> Option<&'a AuthoringDefinition> {
    if let Some(definition) = snapshot.definitions.iter().find(|definition| {
        definition.path == path && range_contains_offset(&definition.range, byte_offset)
    }) {
        return Some(definition);
    }
    snapshot
        .references
        .iter()
        .filter(|reference| {
            reference.path == path && range_contains_offset(&reference.range, byte_offset)
        })
        .min_by_key(|reference| reference.range.end - reference.range.start)
        .and_then(|reference| reference.definition_id.as_deref())
        .and_then(|id| {
            snapshot
                .definitions
                .iter()
                .find(|definition| definition.id == id)
        })
}

fn import_for_cursor<'a>(
    snapshot: &'a ProjectAuthoringSnapshot,
    path: &str,
    byte_offset: usize,
) -> Option<&'a AuthoringImport> {
    snapshot.imports.iter().find(|import| {
        import.importer_path == path
            && import
                .alias_range
                .as_ref()
                .is_some_and(|range| range_contains_offset(range, byte_offset))
    })
}

fn precise_method_atom_at_cursor(source: &str, byte_offset: usize) -> Option<ModelSpan> {
    // F5-GA[PREVIOUS-TOKENS]: index<2 검사가 먼저 끝나므로 뒤의 index-1/index-2는 같은 Vec 안이다.
    let tokens = Lexer::new(source).tokenize().ok()?;
    let (index, token) = tokens.iter().enumerate().find(|(_, token)| {
        matches!(&token.kind, TokenKind::Atom(name) if name == "정밀")
            && token.span.start <= byte_offset
            && byte_offset <= token.span.end
    })?;
    if index < 2
        || !matches!(tokens[index - 1].kind, TokenKind::Colon)
        || !matches!(&tokens[index - 2].kind, TokenKind::Ident(name) if name == "방식")
    {
        return None;
    }
    Some(ModelSpan {
        start: token.span.start,
        end: token.span.end,
    })
}

fn build_project_authoring_hover(
    request: ProjectAuthoringCursorRequest,
) -> Result<ProjectAuthoringHoverResult, LocalProjectError> {
    let snapshot = checked_cursor_snapshot(&request)?;
    let base = |status, message: String| ProjectAuthoringHoverResult {
        schema: PROJECT_AUTHORING_HOVER_SCHEMA,
        status,
        source_version: snapshot.source_version.clone(),
        project_source_sha256: snapshot.project_source_sha256.clone(),
        snapshot_sha256: snapshot.snapshot_sha256.clone(),
        symbol_id: None,
        name: None,
        kind: None,
        type_label: None,
        unit: None,
        value_label: None,
        declaration: None,
        import_source: None,
        evidence: Vec::new(),
        message,
    };
    let source = project_source_text(&request.source, &request.path).ok_or_else(|| {
        LocalProjectError::with_path(
            "E_PROJECT_AUTHORING_SOURCE_REF",
            &request.path,
            "cursor 파일을 project source에서 찾지 못했습니다",
        )
    })?;
    if let Some(span) = precise_method_atom_at_cursor(source, request.byte_offset) {
        return Ok(ProjectAuthoringHoverResult {
            status: "found",
            symbol_id: Some(format!("solve-method:{}:{}", request.path, span.start)),
            name: Some("#정밀".to_string()),
            kind: Some("solve_method".to_string()),
            value_label: Some("#정밀".to_string()),
            evidence: vec!["Rust typed 풀이방법".to_string()],
            message: "정확한 비순환 관계를 엄밀한 수로 계산합니다".to_string(),
            ..base("found", String::new())
        });
    }
    if let Some(import) = import_for_cursor(&snapshot, &request.path, request.byte_offset) {
        let Some(range) = import.alias_range.clone() else {
            return Ok(base(
                "unavailable",
                "쓰임 별칭 위치 근거가 없습니다".to_string(),
            ));
        };
        return Ok(ProjectAuthoringHoverResult {
            status: "found",
            symbol_id: Some(import.id.clone()),
            name: Some(import.alias.clone()),
            kind: Some("import_alias".to_string()),
            declaration: Some(AuthoringNavigationLocation {
                path: import.importer_path.clone(),
                range,
                name: import.alias.clone(),
                kind: "import_alias".to_string(),
                declaration: true,
                write: false,
            }),
            import_source: Some(import.source.clone()),
            evidence: vec!["Rust project graph import".to_string()],
            message: "프로젝트 쓰임 선언에 기록된 정보입니다".to_string(),
            ..base("found", String::new())
        });
    }
    let Some(definition) = definition_for_cursor(&snapshot, &request.path, request.byte_offset)
    else {
        return Ok(base(
            "unavailable",
            "cursor에 AST로 결속된 선언 근거가 없습니다".to_string(),
        ));
    };
    let reference_import = snapshot.references.iter().find(|reference| {
        reference.path == request.path
            && range_contains_offset(&reference.range, request.byte_offset)
            && reference.definition_id.as_deref() == Some(definition.id.as_str())
    });
    let import_source = reference_import
        .and_then(|reference| reference.import_id.as_deref())
        .and_then(|id| snapshot.imports.iter().find(|import| import.id == id))
        .map(|import| import.source.clone());
    let mut evidence = vec!["Rust AST declaration".to_string()];
    if definition.type_label.is_some() {
        evidence.push("explicit type annotation".to_string());
    }
    if definition.unit.is_some() {
        evidence.push("explicit literal unit".to_string());
    }
    if definition.value_label.is_some() {
        evidence.push("direct AST initializer".to_string());
    }
    Ok(ProjectAuthoringHoverResult {
        status: "found",
        symbol_id: Some(definition.id.clone()),
        name: Some(definition.name.clone()),
        kind: Some(definition.kind.to_string()),
        type_label: definition.type_label.clone(),
        unit: definition.unit.clone(),
        value_label: definition.value_label.clone(),
        declaration: Some(definition_location(definition)),
        import_source,
        evidence,
        message: "Rust AST에 직접 기록된 정보만 표시합니다".to_string(),
        ..base("found", String::new())
    })
}

fn project_source_text<'a>(source: &'a VirtualProjectSource, path: &str) -> Option<&'a str> {
    source
        .files
        .iter()
        .find(|file| file.path.nfc().collect::<String>().replace('\\', "/") == path)
        .map(|file| file.utf8_text.as_str())
}

fn cursor_is_non_code(source: &str, byte_offset: usize) -> bool {
    if byte_offset > source.len() || !source.is_char_boundary(byte_offset) {
        return true;
    }
    if let Ok(tokens) = Lexer::new(source).tokenize() {
        if tokens.iter().any(|token| {
            token.span.start <= byte_offset
                && byte_offset < token.span.end
                && matches!(
                    token.kind,
                    TokenKind::StringLit(_)
                        | TokenKind::TemplateBlock(_)
                        | TokenKind::FormulaBlock(_)
                        | TokenKind::AssertionBlock(_)
                        | TokenKind::StateMachineBlock(_)
                        | TokenKind::BogeaMadangBlock(_)
                        | TokenKind::BogeaJangmyeonBlock(_)
                        | TokenKind::JjaimBlock(_)
                )
        }) {
            return true;
        }
    }
    let line_start = source[..byte_offset]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    source[line_start..byte_offset].find("//").is_some()
}

fn completion_prefix(source: &str, byte_offset: usize) -> (usize, String) {
    // F5-GA[CURSOR-RANGE]: 호출자가 UTF-8 끝 경계를 확인하고, 시작은 char_indices에서만 고른다.
    let mut start = byte_offset;
    for (index, ch) in source[..byte_offset].char_indices().rev() {
        if ch.is_alphanumeric()
            || matches!(ch, '_' | '.' | '?' | '!' | '\'' | 'ㄱ'..='ㅎ' | 'ㅏ'..='ㅣ')
        {
            start = index;
        } else {
            break;
        }
    }
    (start, source[start..byte_offset].to_string())
}

fn scope_chain_at_cursor(
    snapshot: &ProjectAuthoringSnapshot,
    path: &str,
    byte_offset: usize,
) -> Vec<String> {
    let Some(mut scope) = snapshot
        .scopes
        .iter()
        .filter(|scope| scope.path == path && range_contains_offset(&scope.range, byte_offset))
        .min_by_key(|scope| scope.range.end.saturating_sub(scope.range.start))
    else {
        return Vec::new();
    };
    let mut chain = vec![scope.id.clone()];
    while let Some(parent) = scope.parent_id.as_deref() {
        chain.push(parent.to_string());
        let Some(next) = snapshot
            .scopes
            .iter()
            .find(|candidate| candidate.id == parent)
        else {
            break;
        };
        scope = next;
    }
    chain
}

fn model_double_colon_completion(source: &str, byte_offset: usize) -> bool {
    if !has_model_surface(source) {
        return false;
    }
    let before = &source[..byte_offset];
    let line_start = before.rfind(['\n', '\r']).map_or(0, |index| index + 1);
    let line = &before[line_start..];
    let Some(colon) = line.rfind("::") else {
        return false;
    };
    !line[colon + 2..].contains(['(', ')', '=', '.', ','])
}

fn model_output_completion(source: &str, byte_offset: usize) -> bool {
    if !has_model_surface(source) {
        return false;
    }
    let before = &source[..byte_offset];
    let Some(marker) = before.rfind("내줌") else {
        return false;
    };
    let tail = &before[marker + "내줌".len()..];
    let Some(open) = tail.find('(') else {
        return false;
    };
    let after_open = &tail[open + 1..];
    after_open.chars().filter(|ch| *ch == '(').count()
        == after_open.chars().filter(|ch| *ch == ')').count()
}

fn model_method_completion(source: &str, byte_offset: usize) -> Option<(usize, String)> {
    // F5-GA[METHOD-RANGE]: 시작은 같은 prefix의 find/trim 경계를 합한 위치로 byte_offset 이하이다.
    if !has_model_surface(source) {
        return None;
    }
    let before = &source[..byte_offset];
    let line_start = before.rfind(['\n', '\r']).map_or(0, |index| index + 1);
    let line = &before[line_start..];
    let marker = line.rfind("방식")?;
    let after_name = &line[marker + "방식".len()..];
    let colon = after_name.find(':')?;
    if !after_name[..colon].trim().is_empty() {
        return None;
    }
    let after_colon = &after_name[colon + 1..];
    let leading_space = after_colon.len() - after_colon.trim_start().len();
    let value = &after_colon[leading_space..];
    if value.chars().any(char::is_whitespace) {
        return None;
    }
    let partial = value.strip_prefix('#').unwrap_or(value);
    if !"정밀".starts_with(partial) {
        return None;
    }
    let value_start = line_start + marker + "방식".len() + colon + 1 + leading_space;
    Some((value_start, value.to_string()))
}

fn bounded_model_completion(
    snapshot: &ProjectAuthoringSnapshot,
    path: &str,
    source: &str,
    byte_offset: usize,
    filter_prefix: &str,
) -> Option<Vec<AuthoringCompletionItem>> {
    if model_double_colon_completion(source, byte_offset) {
        const PROPERTIES: &[(&str, &str)] = &[
            ("구함", "관계 한쪽의 계산 대상"),
            ("들임", "실행 때 받는 정확한 입력"),
            ("그자리", "acyclic 관계로 계산하는 값"),
            ("처음::고정", "원문에 고정한 정확한 초기값"),
            ("처음받음", "실행 때 초기값 변경 허용"),
            ("내줌", "실행별 출력 선택 허용"),
        ];
        return Some(
            PROPERTIES
                .iter()
                .filter(|(label, _)| label.starts_with(filter_prefix))
                .map(|(label, detail)| AuthoringCompletionItem {
                    label: (*label).to_string(),
                    kind: "model_property".to_string(),
                    origin: "Rust typed Model IR 제한 backend".to_string(),
                    detail: (*detail).to_string(),
                    insert_text: (*label).to_string(),
                    definition_id: None,
                    conflict: false,
                })
                .collect(),
        );
    }
    if model_output_completion(source, byte_offset) {
        return Some(
            snapshot
                .definitions
                .iter()
                .filter(|definition| {
                    definition.path == path
                        && matches!(
                            definition.kind,
                            "model_input" | "model_unknown" | "model_value"
                        )
                        && definition
                            .value_label
                            .as_deref()
                            .is_some_and(|label| label.split(" · ").any(|part| part == "내줌"))
                        && definition.name.starts_with(filter_prefix)
                })
                .map(|definition| AuthoringCompletionItem {
                    label: definition.name.clone(),
                    kind: "model_output".to_string(),
                    origin: definition.path.clone(),
                    detail: "::내줌 권한이 선언된 결과 이름".to_string(),
                    insert_text: definition.name.clone(),
                    definition_id: Some(definition.id.clone()),
                    conflict: false,
                })
                .collect(),
        );
    }
    None
}

fn build_project_authoring_completion(
    request: ProjectAuthoringCursorRequest,
) -> Result<ProjectAuthoringCompletionResult, LocalProjectError> {
    let snapshot = checked_cursor_snapshot(&request)?;
    let source = project_source_text(&request.source, &request.path).ok_or_else(|| {
        LocalProjectError::with_path(
            "E_PROJECT_AUTHORING_SOURCE_REF",
            &request.path,
            "cursor 파일을 project source에서 찾지 못했습니다",
        )
    })?;
    if request.byte_offset > source.len() || !source.is_char_boundary(request.byte_offset) {
        return Err(LocalProjectError::with_path(
            "E_PROJECT_AUTHORING_CURSOR_RANGE",
            &request.path,
            "cursor byte offset이 UTF-8 source 경계가 아닙니다",
        ));
    }
    let (prefix_start, prefix) = completion_prefix(source, request.byte_offset);
    let mut replace_start = prefix_start;
    let mut filter_prefix = prefix.as_str();
    let non_code = cursor_is_non_code(source, request.byte_offset);
    let replace_range = source_range(source, replace_start, request.byte_offset).unwrap();
    if non_code {
        return Ok(ProjectAuthoringCompletionResult {
            schema: PROJECT_AUTHORING_COMPLETION_SCHEMA,
            status: "unavailable",
            source_version: snapshot.source_version,
            project_source_sha256: snapshot.project_source_sha256,
            snapshot_sha256: snapshot.snapshot_sha256,
            path: request.path,
            replace_range,
            prefix,
            items: Vec::new(),
            message: "문자열·주석·opaque block에서는 코드 완성을 제안하지 않습니다".to_string(),
        });
    }

    if let Some((method_start, method_prefix)) =
        model_method_completion(source, request.byte_offset)
    {
        return Ok(ProjectAuthoringCompletionResult {
            schema: PROJECT_AUTHORING_COMPLETION_SCHEMA,
            status: "found",
            source_version: snapshot.source_version,
            project_source_sha256: snapshot.project_source_sha256,
            snapshot_sha256: snapshot.snapshot_sha256,
            path: request.path,
            replace_range: source_range(source, method_start, request.byte_offset).unwrap(),
            prefix: method_prefix,
            items: vec![AuthoringCompletionItem {
                label: "#정밀".to_string(),
                kind: "solve_method".to_string(),
                origin: "Rust typed 풀이방법".to_string(),
                detail: "정확한 비순환 관계를 엄밀한 수로 계산".to_string(),
                insert_text: "#정밀".to_string(),
                definition_id: None,
                conflict: false,
            }],
            message: "Rust typed 풀이방법 후보 1개를 찾았습니다".to_string(),
        });
    }

    if let Some(mut model_items) = bounded_model_completion(
        &snapshot,
        &request.path,
        source,
        request.byte_offset,
        filter_prefix,
    ) {
        model_items.sort_by(|left, right| left.label.cmp(&right.label));
        return Ok(ProjectAuthoringCompletionResult {
            schema: PROJECT_AUTHORING_COMPLETION_SCHEMA,
            status: "found",
            source_version: snapshot.source_version,
            project_source_sha256: snapshot.project_source_sha256,
            snapshot_sha256: snapshot.snapshot_sha256,
            path: request.path,
            replace_range,
            prefix,
            message: format!(
                "Rust typed Model IR 제한 범위에서 {}개 후보를 찾았습니다",
                model_items.len()
            ),
            items: model_items,
        });
    }

    let mut items = Vec::new();
    if let Some((field_parent, field_suffix)) = prefix.rsplit_once('.') {
        replace_start += field_parent.len() + 1;
        filter_prefix = field_suffix;
        let local_prefix = format!("{field_parent}.");
        let chain = scope_chain_at_cursor(&snapshot, &request.path, request.byte_offset);
        for definition in snapshot.definitions.iter().filter(|definition| {
            definition.path == request.path
                && definition.kind == "record_field"
                && chain.iter().any(|scope| scope == &definition.scope_id)
                && definition.name.starts_with(&local_prefix)
                && !definition.name[local_prefix.len()..].contains('.')
                && definition.name[local_prefix.len()..].starts_with(filter_prefix)
        }) {
            let field = &definition.name[local_prefix.len()..];
            items.push(AuthoringCompletionItem {
                label: field.to_string(),
                kind: "record_field".to_string(),
                origin: definition.path.clone(),
                detail: definition
                    .type_label
                    .clone()
                    .unwrap_or_else(|| "값꾸러미 필드".to_string()),
                insert_text: field.to_string(),
                definition_id: Some(definition.id.clone()),
                conflict: false,
            });
        }
        if items.is_empty() {
            if let Some(import) = (!field_parent.contains('.'))
                .then(|| {
                    snapshot.imports.iter().find(|import| {
                        import.importer_path == request.path && import.alias == field_parent
                    })
                })
                .flatten()
            {
                for export in snapshot.exports.iter().filter(|export| {
                    export.module_path == import.resolved_path
                        && export.external_name.starts_with(filter_prefix)
                }) {
                    items.push(AuthoringCompletionItem {
                        label: export.external_name.clone(),
                        kind: "imported_public_symbol".to_string(),
                        origin: import.source.clone(),
                        detail: format!("{}의 공개 심볼", import.alias),
                        insert_text: export.external_name.clone(),
                        definition_id: snapshot
                            .definitions
                            .iter()
                            .find(|definition| {
                                definition.path == export.module_path
                                    && definition.name == export.internal_name
                            })
                            .map(|definition| definition.id.clone()),
                        conflict: false,
                    });
                }
            }
        }
    } else {
        let chain = scope_chain_at_cursor(&snapshot, &request.path, request.byte_offset);
        let mut seen = BTreeSet::new();
        for scope_id in &chain {
            for definition in snapshot.definitions.iter().filter(|definition| {
                definition.path == request.path
                    && definition.scope_id == *scope_id
                    && (definition.range.start <= request.byte_offset
                        || matches!(
                            definition.kind,
                            "seed" | "function" | "value_function" | "relation"
                        ))
            }) {
                if definition.name.starts_with(filter_prefix)
                    && seen.insert(definition.normalized_name.clone())
                {
                    items.push(AuthoringCompletionItem {
                        label: definition.name.clone(),
                        kind: definition.kind.to_string(),
                        origin: definition.path.clone(),
                        detail: definition
                            .type_label
                            .clone()
                            .unwrap_or_else(|| "현재 lexical scope".to_string()),
                        insert_text: definition.name.clone(),
                        definition_id: Some(definition.id.clone()),
                        conflict: false,
                    });
                }
            }
        }
        for import in snapshot.imports.iter().filter(|import| {
            import.importer_path == request.path && import.alias.starts_with(filter_prefix)
        }) {
            items.push(AuthoringCompletionItem {
                label: import.alias.clone(),
                kind: "import_alias".to_string(),
                origin: import.source.clone(),
                detail: "프로젝트 쓰임 별칭".to_string(),
                insert_text: import.alias.clone(),
                definition_id: Some(import.id.clone()),
                conflict: seen.contains(&import.alias.nfc().collect::<String>()),
            });
        }
        const KEYWORDS: &[&str] = &[
            "이면",
            "아니면",
            "되풀이",
            "동안",
            "멈추기",
            "건너뛰기",
            "마침",
            "톺아보기",
            "해보고",
            "고르기",
            "보여주기",
            "덩이",
            "미루기",
        ];
        for keyword in KEYWORDS
            .iter()
            .filter(|keyword| keyword.starts_with(filter_prefix))
        {
            items.push(AuthoringCompletionItem {
                label: (*keyword).to_string(),
                kind: "keyword".to_string(),
                origin: "현행 Rust lexer".to_string(),
                detail: "현행 parser canonical keyword".to_string(),
                insert_text: (*keyword).to_string(),
                definition_id: None,
                conflict: false,
            });
        }
    }
    items.sort_by(|left, right| {
        left.label
            .cmp(&right.label)
            .then(left.kind.cmp(&right.kind))
            .then(left.origin.cmp(&right.origin))
    });
    let replace_range = source_range(source, replace_start, request.byte_offset).unwrap();
    Ok(ProjectAuthoringCompletionResult {
        schema: PROJECT_AUTHORING_COMPLETION_SCHEMA,
        status: "found",
        source_version: snapshot.source_version,
        project_source_sha256: snapshot.project_source_sha256,
        snapshot_sha256: snapshot.snapshot_sha256,
        path: request.path,
        replace_range,
        prefix,
        message: format!(
            "Rust scope/project graph에서 {}개 후보를 찾았습니다",
            items.len()
        ),
        items,
    })
}

fn valid_rename_name(name: &str) -> bool {
    // F5-GA[NAME-TOKENS]: 마지막 && 사슬은 len==2 뒤에만 tokens[0]을 읽는다. rename 의미 증명은 아니다.
    if name.trim() != name || name.is_empty() {
        return false;
    }
    let Ok(tokens) = Lexer::new(name).tokenize() else {
        return false;
    };
    tokens.len() == 2
        && tokens[0].span.start == 0
        && tokens[0].span.end == name.len()
        && matches!(tokens[0].kind, TokenKind::Ident(_))
}

fn rename_plan_base(
    snapshot: &ProjectAuthoringSnapshot,
    status: &'static str,
    new_name: String,
    message: String,
) -> ProjectAuthoringRenamePlan {
    ProjectAuthoringRenamePlan {
        schema: PROJECT_AUTHORING_RENAME_PLAN_SCHEMA,
        status,
        source_version: snapshot.source_version.clone(),
        project_source_sha256: snapshot.project_source_sha256.clone(),
        snapshot_sha256: snapshot.snapshot_sha256.clone(),
        symbol_id: None,
        old_name: None,
        new_name,
        files: Vec::new(),
        affected_reference_count: 0,
        plan_sha256: String::new(),
        message,
    }
}

fn rename_edit(
    source: &VirtualProjectSource,
    path: &str,
    range: AuthoringSourceRange,
    new_text: &str,
    kind: &str,
) -> Option<AuthoringRenameEdit> {
    let text = project_source_text(source, path)?;
    let old_text = text.get(range.start..range.end)?.to_string();
    Some(AuthoringRenameEdit {
        path: path.to_string(),
        range,
        old_text,
        new_text: new_text.to_string(),
        kind: kind.to_string(),
    })
}

/// 바꾸기를 얹은 원문을 다시 묶어, 모든 이름이 바꾸기 앞과 같은 정의를 가리키는지 본다.
/// 하나라도 다르거나 확인할 수 없으면 `ready`를 주지 않는다.
fn rename_binding_problem(
    request: &ProjectAuthoringRenameRequest,
    before: &ProjectAuthoringSnapshot,
    renamed: Option<&AuthoringDefinition>,
    files: &[AuthoringRenameFilePatch],
) -> Option<(&'static str, String)> {
    if let Some(definition) = renamed {
        if let Some(path) = unbound_rename_use(request, before, definition, files) {
            return Some(("unavailable", format!(
                "{path}에 같은 이름을 쓰는 곳이 더 있으나 어느 정의인지 확정하지 못해 어떤 파일도 바꾸지 않았습니다"
            )));
        }
    }
    let mut source = request.source.clone();
    for patch in files {
        let file = source.files.iter_mut().find(|file| file.path == patch.path)?;
        for edit in patch.edits.iter().rev() {
            file.utf8_text.replace_range(edit.range.start..edit.range.end, &edit.new_text);
        }
    }
    let conflict = || ("conflict", "새 이름이 다른 이름의 뜻을 바꾸므로 어떤 파일도 바꾸지 않았습니다".to_string());
    // 잠금은 원문의 지문을 담는다. 바꾼 원문의 뜻만 보려고 같은 가지로 다시 만든다.
    if source.files.iter().any(|file| file.path == "ddn.lock") {
        let lock = serde_json::to_string(&source).ok()
            .and_then(|json| local_project::build_project_gaji_lock_json(&json).ok());
        let Some(lock) = lock else { return Some(conflict()) };
        source.files.iter_mut().filter(|file| file.path == "ddn.lock")
            .for_each(|file| file.utf8_text = lock.clone());
    }
    let Ok(after) = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
        schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
        source,
        source_version: request.source_version.clone(),
    }) else { return Some(conflict()) };
    let moved = |path: &str, at: usize| {
        files.iter().filter(|patch| patch.path == path).flat_map(|patch| &patch.edits)
            .filter(|edit| edit.range.end <= at)
            .fold(at, |at, edit| at + edit.new_text.len() - edit.old_text.len())
    };
    let same = |_: &str, at: usize| at;
    let errors = |snapshot: &ProjectAuthoringSnapshot| snapshot.diagnostics.iter()
        .filter(|row| row.severity == "error").map(|row| row.code.clone()).collect::<BTreeSet<_>>();
    if rename_bindings(before, &moved) != rename_bindings(&after, &same)
        || !errors(&after).is_subset(&errors(before)) {
        return Some(conflict());
    }
    None
}

type RenameBindings = BTreeSet<(String, usize, bool, Option<(bool, String, usize)>)>;

/// 이름을 쓴 자리마다 가리키는 정의의 자리. 정의도 자기 자리를 가리키는 줄로 넣는다.
fn rename_bindings(
    snapshot: &ProjectAuthoringSnapshot,
    at: &dyn Fn(&str, usize) -> usize,
) -> RenameBindings {
    let definitions = snapshot.definitions.iter()
        .map(|row| (row.id.as_str(), (false, row.path.clone(), at(&row.path, row.range.start))))
        .collect::<BTreeMap<_, _>>();
    let imports = snapshot.imports.iter()
        .filter_map(|row| row.alias_range.as_ref().map(|range|
            (row.id.as_str(), (true, row.importer_path.clone(), at(&row.importer_path, range.start)))))
        .collect::<BTreeMap<_, _>>();
    let mut rows = snapshot.references.iter().map(|row| {
        let target = row.definition_id.as_deref().and_then(|id| definitions.get(id))
            .or_else(|| row.import_id.as_deref().and_then(|id| imports.get(id))).cloned();
        (row.path.clone(), at(&row.path, row.range.start), row.write, target)
    }).collect::<BTreeSet<_>>();
    rows.extend(definitions.values().map(|target| (target.1.clone(), target.2, true, Some(target.clone()))));
    rows
}

/// 바꿀 이름과 철자가 같은데 고칠 목록에도, 다른 정의의 참조에도 없는 자리를 찾는다.
fn unbound_rename_use(
    request: &ProjectAuthoringRenameRequest,
    snapshot: &ProjectAuthoringSnapshot,
    definition: &AuthoringDefinition,
    files: &[AuthoringRenameFilePatch],
) -> Option<String> {
    // 채비의 상태와 그 상태를 바꾸는 움직씨의 이름이 다른 정의로 잡히면, 한쪽만 바꾸게 된다.
    let in_seed = |scope: &str| snapshot.scopes.iter().any(|row| row.id == scope && row.kind == "seed");
    if definition.kind == "variable" && snapshot.definitions.iter().any(|row| row.kind == "variable"
        && row.path == definition.path && row.normalized_name == definition.normalized_name
        && row.scope_id != definition.scope_id
        && (in_seed(&row.scope_id) || in_seed(&definition.scope_id))) {
        return Some(definition.path.clone());
    }
    let owns_label = matches!(definition.kind, "record_field" | "parameter");
    let owner = project_source_text(&request.source, &definition.path)
        .and_then(|text| Lexer::new(text).tokenize().ok())
        .and_then(|tokens| {
            let index = tokens.iter().position(|token| token.span.start == definition.range.start)?;
            name_after_enclosing_parenthesis(&tokens, index)
        });
    for file in &request.source.files {
        let own_file = file.path == definition.path;
        let importer = snapshot.imports.iter().any(|row| row.importer_path == file.path);
        if !local_project::is_ddn_source_path(&file.path) || file.path.starts_with("vendor/") || !(own_file || importer) {
            continue;
        }
        let Ok(tokens) = Lexer::new(&file.utf8_text).tokenize() else { return Some(file.path.clone()) };
        for (index, token) in tokens.iter().enumerate() {
            if token_name(token).is_none_or(|name| name.nfc().collect::<String>() != definition.normalized_name) {
                continue;
            }
            let inside = |start: usize, end: usize| start <= token.span.start && token.span.end <= end;
            let edited = files.iter().filter(|patch| patch.path == file.path).flat_map(|patch| &patch.edits)
                .any(|edit| inside(edit.range.start, edit.range.end));
            let other = snapshot.references.iter().any(|row| row.path == file.path
                    && row.definition_id.is_some() && inside(row.range.start, row.range.end))
                || snapshot.definitions.iter().any(|row| row.path == file.path
                    && inside(row.range.start, row.range.end));
            if edited || other {
                continue;
            }
            let previous = index.checked_sub(1).map(|at| &tokens[at]);
            let after_dot = previous.is_some_and(|dot| matches!(dot.kind, TokenKind::Dot)
                && dot.span.end == token.span.start && index >= 2 && tokens[index - 2].span.end == dot.span.start
                && (token_name(&tokens[index - 2]).is_some()
                    || matches!(tokens[index - 2].kind, TokenKind::RParen | TokenKind::RBracket)));
            let label = previous.is_some_and(|row| matches!(row.kind, TokenKind::LParen | TokenKind::Comma))
                && tokens.get(index + 1).is_some_and(|row| matches!(row.kind, TokenKind::Equals | TokenKind::Colon));
            let relevant = if after_dot {
                let qualifier = token_name(&tokens[index - 2]);
                definition.kind == "record_field"
                    || !own_file && !definition.export_names.is_empty() && snapshot.imports.iter().any(|row|
                        row.importer_path == file.path && Some(row.alias.as_str()) == qualifier)
            } else if label {
                owns_label && owner.is_some() && owner == name_after_enclosing_parenthesis(&tokens, index)
            } else {
                own_file && !owns_label
            };
            if relevant {
                return Some(file.path.clone());
            }
        }
    }
    None
}

/// `(핀, …) 이름`에서 괄호 안의 자리로 괄호 뒤의 이름을 찾는다. `별칭.이름`이면 이름이다.
fn name_after_enclosing_parenthesis(tokens: &[Token], index: usize) -> Option<String> {
    let mut depth = 0usize;
    let close = tokens.iter().enumerate().skip(index).find_map(|(at, token)| match token.kind {
        TokenKind::LParen => { depth += 1; None }
        TokenKind::RParen if depth == 0 => Some(at),
        TokenKind::RParen => { depth -= 1; None }
        _ => None,
    })?;
    let mut name = tokens.get(close + 1)?;
    if matches!(tokens.get(close + 2)?.kind, TokenKind::Dot)
        && tokens.get(close + 3).is_some_and(|row| row.span.start == tokens[close + 2].span.end && token_name(row).is_some()) {
        name = &tokens[close + 3];
    }
    token_name(name).map(|name| name.nfc().collect())
}

fn build_project_authoring_rename_preview(
    request: ProjectAuthoringRenameRequest,
) -> Result<ProjectAuthoringRenamePlan, LocalProjectError> {
    if request.schema != PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_RENAME_SCHEMA",
            format!("schema는 {PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA} 이어야 합니다"),
        ));
    }
    let cursor_request = ProjectAuthoringCursorRequest {
        schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
        source: request.source.clone(),
        source_version: request.source_version.clone(),
        expected_project_source_sha256: request.expected_project_source_sha256.clone(),
        expected_snapshot_sha256: request.expected_snapshot_sha256.clone(),
        path: request.path.clone(),
        byte_offset: request.byte_offset,
    };
    let snapshot = checked_cursor_snapshot(&cursor_request)?;
    if !valid_rename_name(&request.new_name) {
        return Ok(rename_plan_base(
            &snapshot,
            "unavailable",
            request.new_name,
            "새 이름은 현행 Rust lexer가 하나의 식별자로 읽어야 합니다".to_string(),
        ));
    }

    let mut edits = Vec::new();
    let symbol_id;
    let old_name;
    let mut affected_reference_count = 0;
    if let Some(import) = import_for_cursor(&snapshot, &request.path, request.byte_offset) {
        if import.alias == request.new_name {
            return Ok(rename_plan_base(
                &snapshot,
                "unavailable",
                request.new_name,
                "새 이름이 현재 쓰임 별칭과 같습니다".to_string(),
            ));
        }
        let normalized = request.new_name.nfc().collect::<String>();
        if snapshot.imports.iter().any(|candidate| {
            candidate.id != import.id
                && candidate.importer_path == import.importer_path
                && candidate.alias.nfc().collect::<String>() == normalized
        }) {
            return Ok(rename_plan_base(
                &snapshot,
                "conflict",
                request.new_name,
                "같은 파일의 쓰임 별칭과 충돌하여 어떤 파일도 바꾸지 않았습니다".to_string(),
            ));
        }
        let Some(range) = import.alias_range.clone() else {
            return Ok(rename_plan_base(
                &snapshot,
                "unavailable",
                request.new_name,
                "쓰임 별칭의 정확한 source range가 없습니다".to_string(),
            ));
        };
        if let Some(edit) = rename_edit(
            &request.source,
            &import.importer_path,
            range,
            &request.new_name,
            "declaration",
        ) {
            edits.push(edit);
        }
        for reference in snapshot
            .references
            .iter()
            .filter(|reference| reference.import_id.as_deref() == Some(import.id.as_str()))
        {
            let text = project_source_text(&request.source, &reference.path).unwrap_or("");
            let end = reference.range.start.saturating_add(import.alias.len());
            let Some(range) = source_range(text, reference.range.start, end) else {
                continue;
            };
            if let Some(edit) = rename_edit(
                &request.source,
                &reference.path,
                range,
                &request.new_name,
                "reference",
            ) {
                edits.push(edit);
                affected_reference_count += 1;
            }
        }
        symbol_id = Some(import.id.clone());
        old_name = Some(import.alias.clone());
    } else {
        let Some(definition) = definition_for_cursor(&snapshot, &request.path, request.byte_offset)
        else {
            return Ok(rename_plan_base(
                &snapshot,
                "unavailable",
                request.new_name,
                "cursor에 AST로 결속된 이름 바꾸기 대상이 없습니다".to_string(),
            ));
        };
        if definition.name == request.new_name {
            return Ok(rename_plan_base(
                &snapshot,
                "unavailable",
                request.new_name,
                "새 이름이 현재 이름과 같습니다".to_string(),
            ));
        }
        let normalized = request.new_name.nfc().collect::<String>();
        if snapshot.definitions.iter().any(|candidate| {
            candidate.id != definition.id
                && candidate.path == definition.path
                && candidate.scope_id == definition.scope_id
                && candidate.normalized_name == normalized
        }) {
            return Ok(rename_plan_base(
                &snapshot,
                "conflict",
                request.new_name,
                "같은 lexical scope의 정의와 충돌하여 어떤 파일도 바꾸지 않았습니다".to_string(),
            ));
        }
        let export_rows = snapshot
            .exports
            .iter()
            .filter(|export| {
                export.module_path == definition.path && export.internal_name == definition.name
            })
            .collect::<Vec<_>>();
        if export_rows
            .iter()
            .any(|export| export.external_name != definition.name || export.name_range.is_none())
        {
            return Ok(rename_plan_base(
                &snapshot,
                "unavailable",
                request.new_name,
                "외부명과 내부명이 다른 공개 mapping은 이번 bounded rename에서 바꾸지 않습니다"
                    .to_string(),
            ));
        }
        if !export_rows.is_empty()
            && snapshot.exports.iter().any(|export| {
                export.module_path == definition.path
                    && export.external_name.nfc().collect::<String>() == normalized
                    && export.internal_name != definition.name
            })
        {
            return Ok(rename_plan_base(
                &snapshot,
                "conflict",
                request.new_name,
                "같은 module의 공개 이름과 충돌하여 어떤 파일도 바꾸지 않았습니다".to_string(),
            ));
        }
        if let Some(edit) = rename_edit(
            &request.source,
            &definition.path,
            definition.range.clone(),
            &request.new_name,
            "declaration",
        ) {
            edits.push(edit);
        }
        for export in export_rows {
            if let Some(edit) = export.name_range.clone().and_then(|range| {
                rename_edit(
                    &request.source,
                    &export.module_path,
                    range,
                    &request.new_name,
                    "export",
                )
            }) {
                edits.push(edit);
            }
            let text = project_source_text(&request.source, &export.module_path).unwrap_or("");
            if let Some((_, internal)) = typed_directive_pin_spans(text, "드러냄", &export.external_name).into_iter().next() {
                if let Some(edit) = source_range(text, internal.0, internal.1).and_then(|range| {
                    rename_edit(&request.source, &export.module_path, range, &request.new_name, "export")
                }) { edits.push(edit); }
            }
        }
        for reference in snapshot
            .references
            .iter()
            .filter(|reference| reference.definition_id.as_deref() == Some(definition.id.as_str()))
        {
            let text = project_source_text(&request.source, &reference.path).unwrap_or("");
            let range = if reference.name.contains('.') {
                let start = reference.range.end.saturating_sub(definition.name.len());
                source_range(text, start, reference.range.end)
            } else {
                Some(reference.range.clone())
            };
            if let Some(edit) = range.and_then(|range| {
                rename_edit(
                    &request.source,
                    &reference.path,
                    range,
                    &request.new_name,
                    "reference",
                )
            }) {
                edits.push(edit);
                affected_reference_count += 1;
            }
        }
        symbol_id = Some(definition.id.clone());
        old_name = Some(definition.name.clone());
    }

    edits.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then(left.range.start.cmp(&right.range.start))
            .then(left.range.end.cmp(&right.range.end))
    });
    edits.dedup_by(|left, right| {
        left.path == right.path
            && left.range.start == right.range.start
            && left.range.end == right.range.end
    });
    let mut grouped: BTreeMap<String, Vec<AuthoringRenameEdit>> = BTreeMap::new();
    for edit in edits {
        grouped.entry(edit.path.clone()).or_default().push(edit);
    }
    let mut files = Vec::new();
    for (path, edits) in grouped {
        let source_text = project_source_text(&request.source, &path).unwrap_or("");
        files.push(AuthoringRenameFilePatch {
            path,
            expected_source_sha256: sha256_hex(source_text.as_bytes()),
            edits,
        });
    }
    let renamed = symbol_id.as_deref()
        .and_then(|id| snapshot.definitions.iter().find(|definition| definition.id == id));
    if let Some((status, message)) = rename_binding_problem(&request, &snapshot, renamed, &files) {
        return Ok(rename_plan_base(&snapshot, status, request.new_name, message));
    }
    let plan_material = serde_json::to_vec(&(
        &snapshot.project_source_sha256,
        &snapshot.snapshot_sha256,
        &symbol_id,
        &old_name,
        &request.new_name,
        &files,
    ))
    .map_err(|err| {
        LocalProjectError::new(
            "E_PROJECT_AUTHORING_SERIALIZE",
            format!("rename plan hash 입력을 직렬화할 수 없습니다: {err}"),
        )
    })?;
    Ok(ProjectAuthoringRenamePlan {
        schema: PROJECT_AUTHORING_RENAME_PLAN_SCHEMA,
        status: "ready",
        source_version: snapshot.source_version,
        project_source_sha256: snapshot.project_source_sha256,
        snapshot_sha256: snapshot.snapshot_sha256,
        symbol_id,
        old_name,
        new_name: request.new_name,
        files,
        affected_reference_count,
        plan_sha256: sha256_hex(&plan_material),
        message: "Rust AST binding으로 만든 원자 적용용 이름 바꾸기 계획입니다".to_string(),
    })
}

pub fn build_project_authoring_snapshot(
    request: ProjectAuthoringSnapshotRequest,
) -> Result<ProjectAuthoringSnapshot, LocalProjectError> {
    if request.schema != PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_SCHEMA",
            format!("schema는 {PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA} 이어야 합니다"),
        ));
    }
    if request.source_version.trim().is_empty() {
        return Err(LocalProjectError::new(
            "E_PROJECT_AUTHORING_SOURCE_VERSION",
            "source_version은 비어 있을 수 없습니다",
        ));
    }

    // The authored root, not a token in an edited file, owns SourceEpoch.
    local_project::project_source_profile(&request.source, None)?;
    let normalized = local_project::normalize_virtual_project_source(request.source.clone())?;
    let project_source_sha256 = local_project::virtual_project_source_sha256(&request.source)?;
    let mut diagnostics = Vec::new();
    let graph = match local_project::build_project_graph(request.source.clone()) {
        Ok(graph) => Some(graph),
        Err(err) => {
            diagnostics.push(diagnostic_from_local_error(&err, &request.source));
            None
        }
    };
    if graph.is_some() {
        if let Err(err) =
            local_project::validate_project_module_boundary_for_authoring(request.source.clone())
        {
            diagnostics.push(diagnostic_from_local_error(&err, &request.source));
        }
    }

    let mut source_by_path = BTreeMap::new();
    let mut role_by_path = BTreeMap::new();
    for file in &request.source.files {
        let path = file.path.nfc().collect::<String>().replace('\\', "/");
        source_by_path.insert(path.clone(), file.utf8_text.clone());
        role_by_path.insert(path, file.role.clone());
    }

    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for (path, source) in &source_by_path {
        if !is_ddn_source(
            path,
            role_by_path.get(path).map(String::as_str).unwrap_or(""),
        ) {
            continue;
        }
        if path == &normalized.root_path { continue; }
        match local_project::resolve_work_project_module_directives(&request.source, path) {
            Ok(directives) => {
                let typed_current = directives.typed_current;
                for row in directives.imports {
                    let range = if typed_current {
                        typed_directive_pin_spans(source, "쓰임", &row.alias).into_iter().next()
                            .and_then(|(span, _)| source_range(source, span.0, span.1))
                    } else {
                        local_project::find_named_block_key_spans(source, "쓰임", &row.alias)
                            .into_iter().next().and_then(|span| source_range(source, span.0, span.1))
                    };
                    match local_project::resolve_work_import_source_path(&request.source, &row.source) {
                        Ok(resolved_path) => {
                            let start = range.as_ref().map(|range| range.start).unwrap_or(0);
                            imports.push(AuthoringImport {
                                id: format!(
                                    "import:{}:{}:{}",
                                    path,
                                    start,
                                    sha256_hex(row.alias.as_bytes())
                                ),
                                importer_path: path.clone(),
                                alias: row.alias,
                                source: row.source,
                                resolved_path,
                                alias_range: range,
                            })
                        }
                        Err(err) => {
                            diagnostics.push(diagnostic_from_local_error(&err, &request.source))
                        }
                    }
                }
                for row in directives.exports {
                    let span = local_project::find_named_block_key_spans(
                        source,
                        "드러냄",
                        &row.external_name,
                    )
                    .into_iter()
                    .next()
                    .or_else(|| {
                        local_project::find_named_block_key_spans(
                            source,
                            "공개",
                            &row.external_name,
                        )
                        .into_iter()
                        .next()
                    });
                    exports.push(AuthoringExport {
                        module_path: path.clone(),
                        external_name: row.external_name.clone(),
                        internal_name: row.internal_name,
                        name_range: if typed_current {
                            typed_directive_pin_spans(source, "드러냄", &row.external_name).into_iter().next()
                                .and_then(|(span, _)| source_range(source, span.0, span.1))
                        } else {
                            span.and_then(|span| source_range(source, span.0, span.1))
                        },
                    });
                }
            }
            Err(err) => diagnostics.push(diagnostic_from_local_error(&err, &request.source)),
        }
    }
    imports.sort_by(|a, b| {
        a.importer_path
            .cmp(&b.importer_path)
            .then(a.alias.cmp(&b.alias))
            .then(a.resolved_path.cmp(&b.resolved_path))
    });
    exports.sort_by(|a, b| {
        a.module_path
            .cmp(&b.module_path)
            .then(a.external_name.cmp(&b.external_name))
            .then(a.internal_name.cmp(&b.internal_name))
    });

    let mut files = Vec::new();
    let mut scopes = Vec::new();
    let mut definitions = Vec::new();
    let mut raw_occurrences = Vec::new();
    for normalized_file in &normalized.files {
        let path = &normalized_file.path;
        let source = source_by_path.get(path).map(String::as_str).unwrap_or("");
        let role = role_by_path
            .get(path)
            .map(String::as_str)
            .unwrap_or("metadata");
        let before_scope_count = scopes.len();
        let before_definition_count = definitions.len();
        if !is_ddn_source(path, role) || path == &normalized.root_path {
            files.push(AuthoringFileSnapshot {
                path: path.clone(),
                role: role.to_string(),
                source_sha256: normalized_file.sha256.clone(),
                utf8_bytes: normalized_file.byte_length,
                parse_status: "metadata_only",
                parse_span_mode: "original_utf8_bytes",
                wrapper_prefix_bytes: 0,
                definition_count: 0,
                scope_count: 0,
            });
            continue;
        }

        if has_model_surface(source) {
            // Module metadata belongs to the project graph/linker boundary, not
            // the linked model frontdoor.  The shared mask preserves every
            // original byte offset, so typed-model diagnostics and authoring
            // navigation remain file/source exact after project validation.
            let model_source = local_project::mask_module_metadata_blocks(source)?;
            match ddonirang_lang::parse_model_program_with_source_file(&model_source, path) {
                Ok(program) => collect_model_authoring_file(
                    path,
                    source,
                    &program,
                    &mut scopes,
                    &mut definitions,
                    &mut raw_occurrences,
                    &mut diagnostics,
                ),
                Err(err) => diagnostics.push(AuthoringDiagnostic {
                    code: err.candidate_code.to_string(),
                    message: err.message,
                    severity: "error",
                    source_ref: Some(path.clone()),
                    source_range: model_source_range(source, err.span),
                }),
            }
            files.push(AuthoringFileSnapshot {
                path: path.clone(),
                role: role.to_string(),
                source_sha256: normalized_file.sha256.clone(),
                utf8_bytes: normalized_file.byte_length,
                parse_status: "model_typed_ir",
                parse_span_mode: "original_utf8_bytes",
                wrapper_prefix_bytes: 0,
                definition_count: definitions.len() - before_definition_count,
                scope_count: scopes.len() - before_scope_count,
            });
            continue;
        }

        let parsed = parse_authoring_file(source, path)?;
        if let Some(diagnostic) = parsed.diagnostic.clone() {
            diagnostics.push(diagnostic);
        }
        if let Some(program) = &parsed.program {
            let mut collector = DefinitionCollector::new(
                path,
                source,
                &parsed.tokens,
                parsed.shift,
                &exports,
                &mut scopes,
                &mut definitions,
                &mut raw_occurrences,
            );
            collector.collect(program, parsed.parse_status == "wrapped");
        }
        files.push(AuthoringFileSnapshot {
            path: path.clone(),
            role: role.to_string(),
            source_sha256: normalized_file.sha256.clone(),
            utf8_bytes: normalized_file.byte_length,
            parse_status: parsed.parse_status,
            parse_span_mode: parsed.parse_span_mode,
            wrapper_prefix_bytes: parsed.shift,
            definition_count: definitions.len() - before_definition_count,
            scope_count: scopes.len() - before_scope_count,
        });
    }

    definitions.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.range.start.cmp(&b.range.start))
            .then(a.name.cmp(&b.name))
    });
    scopes.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.range.start.cmp(&b.range.start))
            .then(a.id.cmp(&b.id))
    });
    let mut references = resolve_references(
        &raw_occurrences,
        &source_by_path,
        &scopes,
        &definitions,
        &imports,
        &exports,
    );
    references.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.range.start.cmp(&b.range.start))
            .then(a.name.cmp(&b.name))
    });
    diagnostics.sort_by(|a, b| {
        a.source_ref
            .cmp(&b.source_ref)
            .then(
                a.source_range
                    .as_ref()
                    .map(|range| range.start)
                    .cmp(&b.source_range.as_ref().map(|range| range.start)),
            )
            .then(a.code.cmp(&b.code))
    });

    let mut snapshot = ProjectAuthoringSnapshot {
        schema: PROJECT_AUTHORING_SNAPSHOT_SCHEMA,
        source_version: request.source_version,
        project_source_sha256,
        project_graph_sha256: graph.map(|row| row.project_graph_sha256),
        root_path: normalized.root_path,
        entry_path: normalized.entry_path,
        files,
        imports,
        exports,
        scopes,
        definitions,
        references,
        diagnostics,
        snapshot_sha256: String::new(),
    };
    snapshot.snapshot_sha256 = stable_snapshot_sha256(&snapshot)?;
    Ok(snapshot)
}

fn model_source_range(source: &str, span: ModelSpan) -> Option<AuthoringSourceRange> {
    source_range(source, span.start, span.end.min(source.len()))
}

fn model_role_label(role: PrimaryRole) -> &'static str {
    match role {
        PrimaryRole::Axis => "축",
        PrimaryRole::Continuous => "이어감",
        PrimaryRole::Discrete => "띄엄",
        PrimaryRole::Algebraic => "그자리",
        PrimaryRole::Input => "들임",
    }
}

fn model_initialization_label(initialization: &Initialization) -> &'static str {
    match initialization {
        Initialization::None => "초기값 없음",
        Initialization::Fixed(_) => "처음 고정",
        Initialization::Guess(_) => "처음 추정",
        Initialization::Computed => "관계로 계산",
    }
}

fn is_model_name_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '?' | '!' | '\'')
}

fn model_name_spans(source: &str, within: ModelSpan, name: &str) -> Vec<(usize, usize)> {
    if name.is_empty() || within.start > within.end || within.end > source.len() {
        return Vec::new();
    }
    if name.contains('.') {
        let parts = name.split('.').collect::<Vec<_>>();
        let width = parts.len().saturating_mul(2).saturating_sub(1);
        let Ok(tokens) = Lexer::new(&source[within.start..within.end]).tokenize() else {
            return Vec::new();
        };
        if width == 0 || tokens.len() < width {
            return Vec::new();
        }
        // F5-GA[NAME-WINDOW]: index<=len-width, width=2*parts.len()-1. window와 짝수 offset/2는 범위 안이다.
        let mut spans = Vec::new();
        for index in 0..=tokens.len() - width {
            let window = &tokens[index..index + width];
            let matches = window.iter().enumerate().all(|(offset, token)| {
                if offset % 2 == 0 {
                    token_name(token) == Some(parts[offset / 2])
                } else {
                    matches!(token.kind, TokenKind::Dot)
                }
            });
            if !matches
                || index
                    .checked_sub(1)
                    .is_some_and(|before| matches!(tokens[before].kind, TokenKind::Dot))
                || tokens
                    .get(index + width)
                    .is_some_and(|after| matches!(after.kind, TokenKind::Dot))
            {
                continue;
            }
            spans.push((
                within.start + window[0].span.start,
                within.start + window[width - 1].span.end,
            ));
        }
        return spans;
    }
    source[within.start..within.end]
        .match_indices(name)
        .filter_map(|(relative, _)| {
            let start = within.start + relative;
            let end = start + name.len();
            if !source.is_char_boundary(start) || !source.is_char_boundary(end) {
                return None;
            }
            let before = source[..start].chars().next_back();
            let after = source[end..].chars().next();
            if before.is_some_and(is_model_name_char) || after.is_some_and(is_model_name_char) {
                return None;
            }
            Some((start, end))
        })
        .collect()
}

fn push_model_definition(
    definitions: &mut Vec<AuthoringDefinition>,
    path: &str,
    source: &str,
    scope_id: &str,
    name: &str,
    kind: &'static str,
    span: ModelSpan,
    type_label: Option<String>,
    unit: Option<String>,
    value_label: Option<String>,
) {
    let Some((start, end)) = model_name_spans(source, span, name).into_iter().next() else {
        return;
    };
    let Some(range) = source_range(source, start, end) else {
        return;
    };
    let normalized_name = name.nfc().collect::<String>();
    definitions.push(AuthoringDefinition {
        id: format!(
            "def:{path}:{start}:{kind}:{}",
            sha256_hex(normalized_name.as_bytes())
        ),
        name: name.to_string(),
        normalized_name,
        kind,
        path: path.to_string(),
        scope_id: scope_id.to_string(),
        range,
        type_label,
        unit,
        value_label,
        constant: false,
        explicit: true,
        export_names: Vec::new(),
    });
}

fn push_model_expr_references(
    occurrences: &mut Vec<RawOccurrence>,
    path: &str,
    source: &str,
    scope_id: &str,
    expr: &ModelExpr,
) {
    for name in &expr.references {
        for (start, end) in model_name_spans(source, expr.span, name) {
            occurrences.push(RawOccurrence {
                name: name.clone(),
                path: path.to_string(),
                scope_id: scope_id.to_string(),
                start,
                end,
                write: false,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_model_authoring_file(
    path: &str,
    source: &str,
    program: &ModelProgram,
    scopes: &mut Vec<AuthoringScope>,
    definitions: &mut Vec<AuthoringDefinition>,
    occurrences: &mut Vec<RawOccurrence>,
    diagnostics: &mut Vec<AuthoringDiagnostic>,
) {
    let file_scope_id = format!("scope:{path}:model-file");
    if let Some(range) = source_range(source, 0, source.len()) {
        scopes.push(AuthoringScope {
            id: file_scope_id.clone(),
            path: path.to_string(),
            parent_id: None,
            kind: "model_file",
            range,
        });
    }

    for definition in &program.ir.definitions {
        let model_scope_id = format!("scope:{path}:model:{}", definition.span.start);
        if let Some(range) = model_source_range(source, definition.body_span) {
            scopes.push(AuthoringScope {
                id: model_scope_id.clone(),
                path: path.to_string(),
                parent_id: Some(file_scope_id.clone()),
                kind: "model_definition",
                range,
            });
        }
        push_model_definition(
            definitions,
            path,
            source,
            &file_scope_id,
            &definition.name,
            "model_definition",
            definition.header_span,
            Some("모형값".to_string()),
            None,
            None,
        );
        for declaration in &definition.declarations {
            let kind = if declaration.unknown {
                "model_unknown"
            } else if declaration.role == PrimaryRole::Input {
                "model_input"
            } else {
                "model_value"
            };
            let mut roles = vec![model_role_label(declaration.role).to_string()];
            if declaration.unknown {
                roles.push("구함".to_string());
            }
            if declaration.exported {
                roles.push("내줌".to_string());
            }
            if declaration.accepts_initial_override {
                roles.push("처음받음".to_string());
            }
            roles.push(model_initialization_label(&declaration.initialization).to_string());
            push_model_definition(
                definitions,
                path,
                source,
                &model_scope_id,
                &declaration.name,
                kind,
                declaration.identity.span,
                Some(declaration.model_type.name.clone()),
                declaration.model_type.unit.clone(),
                Some(roles.join(" · ")),
            );
            match &declaration.initialization {
                Initialization::Fixed(expr) | Initialization::Guess(expr) => {
                    push_model_expr_references(occurrences, path, source, &model_scope_id, expr);
                }
                Initialization::None | Initialization::Computed => {}
            }
        }
        for relation in &definition.relations {
            push_model_expr_references(occurrences, path, source, &model_scope_id, &relation.left);
            push_model_expr_references(occurrences, path, source, &model_scope_id, &relation.right);
        }
    }

    for request in &program.ir.requests {
        let model_scope_id = program
            .ir
            .definitions
            .iter()
            .find(|definition| definition.name == request.binding_name)
            .map(|definition| format!("scope:{path}:model:{}", definition.span.start))
            .or_else(|| {
                program
                    .ir
                    .definitions
                    .first()
                    .map(|definition| format!("scope:{path}:model:{}", definition.span.start))
            })
            .unwrap_or_else(|| file_scope_id.clone());
        for pin in &request.pins {
            push_model_expr_references(occurrences, path, source, &model_scope_id, &pin.value);
        }
        for field in request
            .input_bindings
            .iter()
            .chain(request.initial_overrides.iter())
        {
            push_model_expr_references(occurrences, path, source, &model_scope_id, &field.value);
        }
        if let Some(end) = &request.end {
            push_model_expr_references(occurrences, path, source, &model_scope_id, end);
        }
        for name in &request.output_selection {
            for (start, end) in model_name_spans(source, request.span, name) {
                occurrences.push(RawOccurrence {
                    name: name.clone(),
                    path: path.to_string(),
                    scope_id: model_scope_id.clone(),
                    start,
                    end,
                    write: false,
                });
            }
        }
    }

    for view in &program.ir.views {
        for field in &view.fields {
            let scope_id = program
                .ir
                .definitions
                .first()
                .map(|definition| format!("scope:{path}:model:{}", definition.span.start))
                .unwrap_or_else(|| file_scope_id.clone());
            push_model_expr_references(occurrences, path, source, &scope_id, &field.value);
        }
    }

    diagnostics.extend(
        program
            .ir
            .diagnostics
            .iter()
            .map(|diagnostic| AuthoringDiagnostic {
                code: diagnostic.candidate_code.to_string(),
                message: diagnostic.message.clone(),
                severity: diagnostic.severity,
                source_ref: Some(path.to_string()),
                source_range: model_source_range(source, diagnostic.provenance),
            }),
    );
}

fn parse_authoring_file(
    source: &str,
    path: &str,
) -> Result<ParsedAuthoringFile, LocalProjectError> {
    let masked = local_project::mask_module_metadata_blocks(source)?;
    let original_tokens = Lexer::new(&masked).tokenize();
    if masked.trim().is_empty() {
        return Ok(ParsedAuthoringFile {
            program: None,
            tokens: original_tokens.unwrap_or_default(),
            parse_status: "metadata_only",
            parse_span_mode: "original_utf8_bytes",
            shift: 0,
            diagnostic: None,
        });
    }

    // The snapshot entry has already validated the explicit supported profile.
    // A parse error must not retry the file under a different grammar or wrapper.
    let direct = ddonirang_lang::parse_v25_with_mode(&masked, path, ParseMode::Strict);
    match direct {
        Ok(program) => Ok(ParsedAuthoringFile {
            program: Some(program),
            tokens: original_tokens.unwrap_or_default(),
            parse_status: "direct",
            parse_span_mode: "original_utf8_bytes",
            shift: 0,
            diagnostic: None,
        }),
        Err(error) => Ok(ParsedAuthoringFile {
            program: None,
            tokens: original_tokens.unwrap_or_default(),
            parse_status: "unavailable",
            parse_span_mode: "original_utf8_bytes",
            shift: 0,
            diagnostic: Some(AuthoringDiagnostic {
                code: "E_PROJECT_AUTHORING_PARSE_UNAVAILABLE".to_string(),
                message: format!("문법 판 v25로 원문을 읽을 수 없습니다: {}", error.message),
                severity: "error",
                source_ref: Some(path.to_string()),
                source_range: source_range(source, error.span.start, error.span.end.min(source.len())),
            }),
        }),
    }
}


// Compilation-local binding facts from the same parsed AST/scopes. These are
// not public DefinitionIdentity issuance or a UI name-lookup authority.
pub(crate) struct ModuleLinkOccurrence {
    pub name:String, pub start:usize, pub end:usize, pub surface:String, pub label:Option<String>,
}
pub(crate) struct ModuleLinkFacts {
    pub local_bindings: BTreeSet<String>,
    /// 이 파일의 문장에서 읽히는 안쪽 이름. 묶음씨의 칸은 이름표일 뿐이라 들지 않는다.
    pub readable_locals: BTreeSet<String>,
    pub globals:BTreeSet<String>, pub occurrences:Vec<ModuleLinkOccurrence>, pub unsupported:bool,
    pub free_calls: Vec<(String, Span)>,
    pub type_names:BTreeSet<String>,
    pub type_occurrences:Vec<(String,Span)>,
    pub unmapped_type_names:BTreeSet<String>,
}
pub(crate) fn module_link_facts(program:&CanonProgram,source:&str,path:&str,forms:&BTreeMap<String,String>,j1:Option<ddonirang_lang::ddl::CheckedJ1Profile>)->Result<ModuleLinkFacts,LocalProjectError>{
    let mut lexer=match j1 {
        Some(profile)=>Lexer::with_j1_profile(source,profile),
        None=>Lexer::with_korean_source_header(source).map(|(lexer,_)|lexer),
    }.map_err(|e|LocalProjectError::with_path("E_PROJECT_NAMESPACE_LEX",path,e.message))?;
    let tokens=lexer.tokenize().map_err(|e|LocalProjectError::with_path("E_PROJECT_NAMESPACE_LEX",path,e.message))?;
    let(mut scopes,mut definitions,mut occurrences)=(Vec::new(),Vec::new(),Vec::new());
    let(mut labels,mut unsupported,type_names,type_occurrences,unmapped_type_names,call_names)={
        let mut c=DefinitionCollector::new(path,source,&tokens,0,&[],&mut scopes,&mut definitions,&mut occurrences);
        c.link_mode=true;c.link_call_forms=forms.clone();c.link_origin=Some(&program.origin);c.collect(program,false);
        (c.link_labels,c.link_unsupported,c.link_type_names,c.link_type_occurrences,c.link_unmapped_type_names,c.link_call_names)
    };
    let file_scope=scopes.iter().find(|s|s.parent_id.is_none()).map(|s|s.id.as_str());
    let local_bindings = definitions.iter()
        .filter(|definition| Some(definition.scope_id.as_str()) != file_scope
            && definition.kind != "record_field")
        .map(|definition| definition.normalized_name.clone())
        .collect();
    let schema_ranges = program.items.iter().filter_map(|item| {
        let TopLevelItem::SeedDef(seed) = item;
        (matches!(seed.seed_kind, SeedKind::Product)
            && seed.params.iter().all(|param| param.default_value.is_none())
            && seed.body.as_ref().is_none_or(|body| body.stmts.is_empty()))
            .then_some((seed.span.start, seed.span.end))
    }).collect::<Vec<_>>();
    let readable_locals = definitions.iter()
        .filter(|definition| Some(definition.scope_id.as_str()) != file_scope
            && definition.kind != "record_field"
            && !(definition.kind == "parameter" && schema_ranges.iter().any(|(start, end)|
                *start <= definition.range.start && definition.range.end <= *end)))
        .map(|definition| definition.normalized_name.clone())
        .collect();
    let mut globals=definitions.iter().filter(|d|Some(d.scope_id.as_str())==file_scope).map(|d|d.normalized_name.clone()).collect::<BTreeSet<_>>();
    // Root derived targets are actual world destinations in this AST. They
    // supply a compiler binding, never a callable/physical DefinitionIdentity.
    for stmt in &program.root_stmts {if let Stmt::DerivedBinding{name,..}=stmt {
        globals.insert(name.clone());
    }}
    let mut result=Vec::new();
    let mut free_calls = Vec::new();
    for d in definitions.iter().filter(|d|Some(d.scope_id.as_str())==file_scope){
        result.push(ModuleLinkOccurrence{name:d.normalized_name.clone(),start:d.range.start,end:d.range.end,surface:d.normalized_name.clone(),label:None});
    }
    for o in occurrences {
        // A local parameter/binder/definition wins before module globals.
        let(found,resolution)=resolve_simple_reference(&o,&o.name,&scopes,&definitions);
        if resolution == "ambiguous" {
            // Disjoint overloads share an executable spelling, not a result place.
            // Only the exact direct write in its owning seed may use that spelling.
            let own_result = o.write && program.items.iter().filter(|item| {
                let TopLevelItem::SeedDef(seed) = item;
                seed.canonical_name == o.name && seed.result_type.is_some()
                    && ddonirang_lang::is_v1_ordinary_callable(seed)
                    && seed.body.as_ref().is_some_and(|body| body.stmts.iter().any(|stmt| {
                        matches!(stmt, Stmt::Mutate { target, .. }
                            if target.span.start == o.start && target.span.end == o.end
                                && matches!(&target.kind, ExprKind::Var(name) if name == &o.name))
                    }))
            }).count() == 1;
            let admitted = own_result && ddonirang_lang::validate_ordinary_callable_admission(program)
                .is_ok_and(|rows| {
                    let mut family = rows.iter().filter(|row| row.effective_set == o.name).peekable();
                    family.peek().is_some()
                        && family.all(|row| row.reason == "DISJOINT_NOMINAL_PARAMETER")
                });
            if !admitted {
                unsupported = true;
                continue;
            }
        }
        if let Some(ref found)=found {if definitions.iter().any(|d|d.id==*found&&Some(d.scope_id.as_str())!=file_scope){continue;}}
        if found.is_none() && call_names.contains(&(o.start, o.end)) {
            let locally_bound_qualifier = o.name.split_once('.').is_some_and(|(qualifier, _)|
                resolve_simple_reference(&o, qualifier, &scopes, &definitions).0.is_some());
            if !locally_bound_qualifier {
                free_calls.push((o.name.clone(), Span::new(o.start, o.end)));
            }
        }
        if o.name.contains('.') {continue;}
        let surface=source.get(o.start..o.end).ok_or_else(||LocalProjectError::new("E_PROJECT_NAMESPACE_SPAN","참조 원문 범위가 다릅니다"))?;
        result.push(ModuleLinkOccurrence{name:o.name,start:o.start,end:o.end,surface:ddonirang_lang::dialect::DialectConfig::from_source(source).canonicalize_keyword(surface).unwrap_or(surface).into(),label:labels.remove(&(o.start,o.end))});
    }
    // Explicit owned lexical alternates belong to their seed, not a new global.
    for item in &program.items {let TopLevelItem::SeedDef(seed)=item;
        if seed.alternate_forms.is_empty(){continue;}
        let Some(name)=result.iter().find(|r|r.name==seed.canonical_name&&r.start>=seed.span.start&&r.end<=seed.span.end)else{continue};
        let Some(index)=tokens.iter().position(|t|t.span.start==name.start)else{continue};
        if !tokens.get(index+1).is_some_and(|t|matches!(t.kind,TokenKind::LBrace)){continue;}
        for t in tokens.iter().skip(index+2).take_while(|t|!matches!(t.kind,TokenKind::RBrace)){
            if token_name(t).is_some_and(|n|seed.alternate_forms.iter().any(|a|a==n)) {result.push(ModuleLinkOccurrence{name:seed.canonical_name.clone(),start:t.span.start,end:t.span.end,surface:token_name(t).unwrap().into(),label:None});}
        }
    }
    Ok(ModuleLinkFacts{local_bindings,readable_locals,globals,occurrences:result,unsupported,free_calls,type_names,type_occurrences,unmapped_type_names})
}

struct DefinitionCollector<'a> {
    path: &'a str,
    source: &'a str,
    tokens: &'a [Token],
    shift: usize,
    exports: &'a [AuthoringExport],
    scopes: &'a mut Vec<AuthoringScope>,
    definitions: &'a mut Vec<AuthoringDefinition>,
    occurrences: &'a mut Vec<RawOccurrence>,
    implicit_globals: BTreeSet<String>,
    scope_serial: usize,
    link_mode: bool,
    link_call_forms: BTreeMap<String,String>,
    link_origin: Option<&'a ddonirang_lang::ast::OriginMap>,
    link_call_names: BTreeSet<(usize, usize)>,
    link_labels: BTreeMap<(usize,usize),String>,
    link_unsupported: bool,
    link_type_names:BTreeSet<String>,
    link_type_occurrences:Vec<(String,Span)>,
    link_unmapped_type_names:BTreeSet<String>,
    link_type_parameters:BTreeSet<String>,
}

impl<'a> DefinitionCollector<'a> {
    fn new(
        path: &'a str,
        source: &'a str,
        tokens: &'a [Token],
        shift: usize,
        exports: &'a [AuthoringExport],
        scopes: &'a mut Vec<AuthoringScope>,
        definitions: &'a mut Vec<AuthoringDefinition>,
        occurrences: &'a mut Vec<RawOccurrence>,
    ) -> Self {
        Self {
            path,
            source,
            tokens,
            shift,
            exports,
            scopes,
            definitions,
            occurrences,
            implicit_globals: BTreeSet::new(),
            scope_serial: 0,
            link_mode:false, link_call_forms:BTreeMap::new(), link_origin:None, link_call_names:BTreeSet::new(), link_labels:BTreeMap::new(), link_unsupported:false, link_type_names:BTreeSet::new(),link_type_occurrences:Vec::new(),link_unmapped_type_names:BTreeSet::new(),link_type_parameters:BTreeSet::new(),
        }
    }

    fn type_name_counts(ty:&TypeRef,out:&mut BTreeMap<String,usize>) {
        match ty {
            TypeRef::Named(name)=>{*out.entry(name.clone()).or_default()+=1;}
            TypeRef::Applied{args,..}=>{for arg in args{Self::type_name_counts(arg,out);}}
            TypeRef::Tuple(items)|TypeRef::PropositionConjunction(items)=>for item in items{Self::type_name_counts(item,out);},
            TypeRef::Tensor{element,..}=>Self::type_name_counts(element,out),
            TypeRef::Function{params,result}=>{for param in params{Self::type_name_counts(param,out);}Self::type_name_counts(result,out);}
            TypeRef::StructureLaw{..}=>{}
            TypeRef::AlgebraEquality{..}|TypeRef::CardCallEquality { .. } | TypeRef::AlgebraNonzero{..}|TypeRef::Infer=>{}
        }
    }
    fn type_names_for(&self,ty:&TypeRef)->BTreeMap<String,usize>{
        let mut names=BTreeMap::new();Self::type_name_counts(ty,&mut names);
        names.retain(|name,_|!self.link_type_parameters.contains(name));names
    }
    fn collect_type(&mut self, ty:&TypeRef) {
        if !self.link_mode{return;}
        let names=self.type_names_for(ty);
        self.link_type_names.extend(names.keys().cloned());
        self.link_unmapped_type_names.extend(names.into_keys());
    }
    fn collect_type_at(&mut self,ty:&TypeRef,owner:Span) {
        if !self.link_mode{return;}
        let names=self.type_names_for(ty);if names.is_empty(){return;}
        self.link_type_names.extend(names.keys().cloned());
        let found=(||{
            let (start,end)=self.map(owner)?;
            // Only an AST-owned declaration header is eligible. The first
            // top-level colon follows its binder/name; nested pin colons and
            // values/defaults do not supply another declaration's type.
            let mut depth=0usize;let mut type_start=None;
            for (index,t) in self.tokens.iter().enumerate().filter(|(_,t)|t.span.start>=start&&t.span.end<=end){
                match t.kind {
                    TokenKind::LParen|TokenKind::LBracket|TokenKind::LBrace=>depth+=1,
                    TokenKind::RParen|TokenKind::RBracket|TokenKind::RBrace=>depth=depth.checked_sub(1)?,
                    TokenKind::Colon if depth==0=>{type_start=Some(index+1);break;}
                    TokenKind::Arrow|TokenKind::Equals if depth==0=>break,
                    _=>{}
                }
            }
            let index=type_start?;
            let mut tokens=self.tokens[index..].iter().take_while(|t|t.span.end<=end&&!matches!(t.kind,TokenKind::Eof)).cloned().collect::<Vec<_>>();
            tokens.push(Token{kind:TokenKind::Eof,span:ddonirang_lang::lexer::Span::new(end,end),raw:String::new()});
            let(parsed,sites)=ddonirang_lang::Parser::parse_type_reference_prefix(self.source,tokens).ok()?;
            if parsed!=*ty{return None;}
            Some(sites)
        })();
        let Some(sites)=found else{self.link_unmapped_type_names.extend(names.into_keys());return;};
        for(name,count)in names{
            let matching=sites.iter().filter(|(candidate,span,named)|*named&&candidate==&name&&self.source.get(span.start..span.end)==Some(candidate.as_str())).collect::<Vec<_>>();
            if matching.len()!=count{self.link_unmapped_type_names.insert(name);continue;}
            self.link_type_occurrences.extend(matching.into_iter().map(|(name,span,_)|(name.clone(),*span)));
        }
    }
    fn collect(&mut self, program: &CanonProgram, wrapped: bool) {
        let file_scope = self.add_scope(None, "file", 0, self.source.len());
        if wrapped {
            for item in &program.items {
                let TopLevelItem::SeedDef(seed) = item;
                if let Some(body) = &seed.body {
                    self.collect_body(body, &file_scope, false);
                }
            }
            return;
        }
        if self.link_mode {
            // These are existing explicit AST declarations, not runtime
            // initialization. Body writes must not mint competing implicit
            // world bindings merely because setup was visited later.
            self.collect_stmts(&program.root_stmts,&file_scope);
            for item in &program.items {let TopLevelItem::SeedDef(seed)=item;
                if let Some(body)=&seed.body {
                    let synthetic=seed.span==body.span&&body.stmts.iter().all(|s|matches!(s,Stmt::DeclBlock{..}));
                    for stmt in &body.stmts {
                        if matches!(stmt,Stmt::DeclBlock{span,..} if synthetic||span.start<seed.span.start||span.end>seed.span.end){
                            self.collect_stmts(std::slice::from_ref(stmt),&file_scope);
                        }
                    }
                }
            }
        }
        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            let Some(seed_span) = self.map(seed.span) else {
                continue;
            };
            if self.link_mode && seed.body.as_ref().is_some_and(|body|
                seed.span==body.span && body.stmts.iter().all(|s|matches!(s,Stmt::DeclBlock{..}))) {
                continue;
            }
            if let Some(name_span) = self.name_span(&seed.canonical_name, seed.span, false) {
                self.add_definition(
                    &seed.canonical_name,
                    seed_kind_label(&seed.seed_kind),
                    &file_scope,
                    name_span,
                    None,
                    None,
                    false,
                    true,
                );
            }
            if self.link_mode&&seed.proof_header.is_some(){self.link_unsupported=true;}
            let seed_scope =
                self.add_scope(Some(file_scope.clone()), "seed", seed_span.0, seed_span.1);
            let saved_type_parameters=self.link_type_parameters.clone();
            self.link_type_parameters.extend(seed.type_params.iter().map(|p|p.name.clone()));
            if let Some(ty)=&seed.result_type {self.collect_type_at(ty,seed.span);}
            for param in &seed.params {
                self.collect_type_at(&param.type_ref,param.span);
                if let Some(default_value) = &param.default_value {
                    self.collect_expr(default_value, &seed_scope, false);
                }
                if let Some(span) = self.name_span(&param.pin_name, param.span, false) {
                    self.add_definition(
                        &param.pin_name,
                        "parameter",
                        &seed_scope,
                        span,
                        Some(type_ref_label(&param.type_ref)),
                        param.default_value.as_ref().and_then(explicit_unit),
                        false,
                        true,
                    );
                    if let Some(value) = &param.default_value {
                        self.set_last_value_label(value);
                    }
                }
            }
            if let Some(body) = &seed.body {
                if self.link_mode {
                    for stmt in &body.stmts {
                        let world=matches!(stmt,Stmt::DeclBlock{span,..} if span.start<seed.span.start||span.end>seed.span.end);
                        if !world {self.collect_stmts(std::slice::from_ref(stmt),&seed_scope);}
                    }
                }else{self.collect_body(body, &seed_scope, false);}
            }
            self.link_type_parameters=saved_type_parameters;
        }
        // Root statements became first-class in dae9389628f8. Navigation must
        // collect that AST too, without manufacturing a wrapper callable.
        if !self.link_mode {self.collect_stmts(&program.root_stmts, &file_scope);}
    }

    fn collect_body(&mut self, body: &Body, parent_scope: &str, nested: bool) {
        let scope_id = if nested {
            self.map(body.span)
                .map(|span| self.add_scope(Some(parent_scope.to_string()), "body", span.0, span.1))
                .unwrap_or_else(|| parent_scope.to_string())
        } else {
            parent_scope.to_string()
        };
        self.collect_stmts(&body.stmts, &scope_id);
    }

    fn collect_stmts(&mut self, stmts: &[Stmt], scope_id: &str) {
        let scope_id = scope_id.to_string();
        for stmt in stmts {
            match stmt {
                Stmt::SumDefinition { .. } => {}
                Stmt::SumMatch { subject, arms, default_body, .. } => {
                    self.collect_expr(subject, &scope_id, false);
                    for arm in arms {
                        if !self.link_mode {
                            self.collect_body(&arm.body, &scope_id, true);
                            continue;
                        }
                        // Applied Result has a built-in owner. Keep named owners
                        // closed until their exact pattern rewrite is supported.
                        let Some(owner) = &arm.applied_owner else {
                            self.link_unsupported = true;
                            continue;
                        };
                        self.collect_type(owner);
                        let child = self.child_scope_for_body(&scope_id, &arm.body, "sum_match_arm");
                        for binder in &arm.binder {
                            if let Some(span) = self.map(binder.span).filter(|(start, end)| {
                                self.source.get(*start..*end) == Some(binder.pin.as_str())
                            }) {
                                self.add_definition(
                                    &binder.pin, "parameter", &child, span, None, None, false, true,
                                );
                            } else {
                                self.link_unsupported = true;
                            }
                        }
                        self.collect_stmts(&arm.body.stmts, &child);
                    }
                    if let Some(body) = default_body {
                        self.collect_body(body, &scope_id, true);
                    }
                }
                Stmt::DeclBlock { items, .. } => {
                    for item in items {
                        self.collect_type_at(&item.type_ref,item.span);
                        if let Some(value) = &item.value {
                            self.collect_expr(value, &scope_id, false);
                        }
                        if let Some(span) = self.name_span(&item.name, item.span, false) {
                            self.add_definition(
                                &item.name,
                                match item.kind {
                                    DeclKind::Gureut => "variable",
                                    DeclKind::Butbak => "constant",
                                },
                                &scope_id,
                                span,
                                Some(type_ref_label(&item.type_ref)),
                                item.value.as_ref().and_then(explicit_unit),
                                matches!(item.kind, DeclKind::Butbak),
                                true,
                            );
                            if let Some(value) = &item.value {
                                self.set_last_value_label(value);
                            }
                        }
                    }
                }
                Stmt::Definition {
                    span,
                    name,
                    type_ref,
                    value,
                    ..
                } => {
                    self.collect_type_at(type_ref,*span);
                    if self.link_mode&&matches!(stmt,Stmt::Definition{reaction:Some(_),..}){self.link_unsupported=true;}
                    self.collect_expr(value, &scope_id, false);
                    if let Some(name_span) = self.name_span(name, *span, false) {
                        self.add_definition(
                            name,
                            "definition",
                            &scope_id,
                            name_span,
                            Some(type_ref_label(type_ref)),
                            explicit_unit(value),
                            true,
                            true,
                        );
                        self.set_last_value_label(value);
                    }
                }
                Stmt::DerivedBinding {name,value,span,..} => {
                    if self.link_mode {
                        // The AST owns a root world destination, not a callable
                        // or a new DefinitionIdentity. Record its exact target
                        // token through the same source/scopes as other writes.
                        if let Some(target)=self.name_span(name,*span,false) {
                            self.record_occurrence(name,&scope_id,target,true);
                        } else {self.link_unsupported=true;}
                    }
                    self.collect_expr(value,&scope_id,false);
                }
                Stmt::Mutate { target, value, .. } => {
                    let mut created = false;
                    if let ExprKind::Var(name) = &target.kind {
                        let normalized = name.nfc().collect::<String>();
                        if !self.definition_visible(&normalized, &scope_id)
                            && self.implicit_globals.insert(normalized)
                        {
                            created = true;
                            if let Some(span) = self.map(target.span) {
                                let file_scope_id = self.file_scope_id().to_string();
                                self.add_definition(
                                    name,
                                    "variable",
                                    &file_scope_id,
                                    span,
                                    None,
                                    explicit_unit(value),
                                    false,
                                    false,
                                );
                                self.set_last_value_label(value);
                            }
                        }
                    }
                    if !created {
                        self.collect_expr(target, &scope_id, true);
                    }
                    self.collect_expr(value, &scope_id, false);
                    if let ExprKind::Var(name) = &target.kind {
                        self.collect_record_field_definitions(name, value, &scope_id);
                    }
                }
                Stmt::ResultFlow {
                    producer,
                    destination,
                    ..
                } => {
                    self.collect_expr(producer, &scope_id, false);
                    self.collect_expr(destination, &scope_id, true);
                }
                Stmt::Receive {
                    span,
                    binding,
                    condition,
                    body,
                    ..
                } => {
                    if !self.link_mode {if let Some(condition) = condition {
                        self.collect_expr(condition, &scope_id, false);
                    }}
                    let child = self.child_scope_for_body(&scope_id, body, "receive");
                    if let Some(name) = binding {
                        if let Some(span) = self.name_span(name, *span, false) {
                            self.add_definition(
                                name, "binding", &child, span, None, None, false, true,
                            );
                        }
                    }
                    if self.link_mode {if let Some(condition)=condition{self.collect_expr(condition,&child,false);}}
                    self.collect_body(body, &child, false);
                }
                Stmt::ForEach {
                    span,
                    item,
                    item_type,
                    iterable,
                    body,
                    ..
                } => {
                    if let Some(ty)=item_type{self.collect_type(ty);}
                    self.collect_expr(iterable, &scope_id, false);
                    let child = self.child_scope_for_body(&scope_id, body, "foreach");
                    if let Some(span) = self.name_span(item, *span, false) {
                        self.add_definition(
                            item,
                            "iteration_variable",
                            &child,
                            span,
                            item_type.as_ref().map(type_ref_label),
                            None,
                            false,
                            true,
                        );
                    }
                    self.collect_body(body, &child, false);
                }
                Stmt::Quantifier {
                    span,
                    variable,
                    domain,
                    body,
                    ..
                } => {
                    self.collect_type(domain);
                    let child = self.child_scope_for_body(&scope_id, body, "quantifier");
                    if let Some(span) = self.name_span(variable, *span, false) {
                        self.add_definition(
                            variable,
                            "quantifier_variable",
                            &child,
                            span,
                            Some(type_ref_label(domain)),
                            None,
                            false,
                            true,
                        );
                    }
                    self.collect_body(body, &child, false);
                }
                Stmt::Try { action, body, .. } => {
                    self.collect_expr(action, &scope_id, false);
                    self.collect_body(body, &scope_id, true);
                }
                Stmt::While {
                    condition, body, ..
                }
                | Stmt::Guard {
                    condition, body, ..
                }
                | Stmt::HookWhenBecomes {
                    condition, body, ..
                }
                | Stmt::HookWhile {
                    condition, body, ..
                } => {
                    self.collect_expr(condition, &scope_id, false);
                    self.collect_body(body, &scope_id, true);
                }
                Stmt::Repeat { body, .. }
                | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. }
                | Stmt::Hook { body, .. } => self.collect_body(body, &scope_id, true),
                Stmt::If {
                    condition,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.collect_expr(condition, &scope_id, false);
                    self.collect_body(then_body, &scope_id, true);
                    if let Some(body) = else_body {
                        self.collect_body(body, &scope_id, true);
                    }
                }
                Stmt::Choose {
                    branches,
                    else_body,
                    ..
                } => {
                    for branch in branches {
                        self.collect_expr(&branch.condition, &scope_id, false);
                        self.collect_body(&branch.body, &scope_id, true);
                    }
                    self.collect_body(else_body, &scope_id, true);
                }
                Stmt::Contract {
                    condition,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.collect_expr(condition, &scope_id, false);
                    if let Some(body) = then_body {
                        self.collect_body(body, &scope_id, true);
                    }
                    self.collect_body(else_body, &scope_id, true);
                }
                Stmt::Expr { expr, .. } => self.collect_expr(expr, &scope_id, false),
                Stmt::Show { expr, .. }
                | Stmt::Inspect { expr, .. }
                | Stmt::Return { value: expr, .. } => self.collect_expr(expr, &scope_id, false),
                Stmt::PublicObservation { span, fields, .. } => {
                    let observation_scope = self
                        .map(*span)
                        .map(|span| {
                            self.add_scope(
                                Some(scope_id.clone()),
                                "public_observation",
                                span.0,
                                span.1,
                            )
                        })
                        .unwrap_or_else(|| scope_id.clone());
                    for field in fields {
                        let shorthand = field.name_span == field.value.span
                            && matches!(
                                &field.value.kind,
                                ExprKind::Var(name) if name == &field.name
                            );
                        if !shorthand {
                            if let Some(field_span) = self.map(field.name_span) {
                                self.add_definition(
                                    &field.name,
                                    "public_observation_field",
                                    &observation_scope,
                                    field_span,
                                    None,
                                    explicit_unit(&field.value),
                                    false,
                                    true,
                                );
                                self.set_last_value_label(&field.value);
                            }
                        }
                        if self.link_mode&&shorthand {if let Some(span)=self.map(field.value.span){self.link_labels.insert(span,field.name.clone());}}
                        self.collect_expr(&field.value, &scope_id, false);
                    }
                }
                Stmt::Send {
                    sender,
                    payload,
                    receiver,
                    ..
                } => {
                    if let Some(sender) = sender {
                        self.collect_expr(sender, &scope_id, false);
                    }
                    self.collect_expr(payload, &scope_id, false);
                    self.collect_expr(receiver, &scope_id, false);
                }
                Stmt::Finish { .. } | Stmt::Break { .. }
                | Stmt::ContinueLoop { .. }
                | Stmt::MetaBlock { .. }
                | Stmt::Pragma { .. } => {}
            }
        }
    }

    fn collect_expr(&mut self, expr: &Expr, scope_id: &str, write: bool) {
        match &expr.kind {
            ExprKind::MathematicalSet(_) => {},
            ExprKind::SumBranchValue { payload, .. } => {
                for payload in payload {
                    self.collect_expr(&payload.value, scope_id, false);
                }
            }
            ExprKind::ProductConstruction { owner, fields, .. } => {
                for field in fields {
                    self.collect_expr(&field.expr, scope_id, false);
                }
                if let Some(span) = self.qualified_name_span(owner, expr.span) {
                    self.record_occurrence(owner, scope_id, span, false);
                }
            }
            ExprKind::Tensor(value) => self.collect_expr(value.input(), scope_id, false),
            ExprKind::MultiAxisSelection(value) => {
                self.collect_expr(&value.target, scope_id, write && value.writable);
                for selector in &value.selectors {
                    if let ddonirang_lang::ast::TensorAxisSelector::Index(index) = selector {
                        self.collect_expr(index, scope_id, false);
                    }
                }
            }
            ExprKind::FunctionBlock{statements,result}=>{
                let child=self.child_scope_for_body(scope_id,statements,"function_body");
                self.collect_stmts(&statements.stmts,&child);self.collect_expr(result,&child,write);
            }
            ExprKind::Thunk(body) => self.collect_body(body, scope_id, true),
            ExprKind::SeedLiteral { param,body,.. } if self.link_mode => {
                let range=self.map(expr.span).unwrap_or((0,self.source.len()));
                let child=self.add_scope(Some(scope_id.into()),"link_lambda",range.0,range.1);
                for name in param.split(',').map(str::trim).filter(|name|!name.is_empty()) {
                    if let Some(span)=self.name_span(name,expr.span,false){self.add_definition(name,"parameter",&child,span,None,None,false,true);}
                }
                self.collect_expr(body,&child,write);
            }
            ExprKind::SeedLiteral { body, .. }
            | ExprKind::Nuance { expr: body, .. }
            | ExprKind::Suffix { value: body, .. } => self.collect_expr(body, scope_id, write),
            ExprKind::Var(name) => {
                if let Some(span) = self.map(expr.span) {
                    self.record_occurrence(name, scope_id, span, write);
                }
            }
            ExprKind::FieldAccess { target,.. } if self.link_mode => self.collect_expr(target,scope_id,write),
            ExprKind::FieldAccess { .. } => {
                if let Some(path) = field_access_path(expr) {
                    if let Some(span) = self.map(expr.span) {
                        self.record_occurrence(&path, scope_id, span, write);
                    }
                } else if let ExprKind::FieldAccess { target, .. } = &expr.kind {
                    self.collect_expr(target, scope_id, write);
                }
            }
            ExprKind::Call { args, func } => {
                for arg in args {
                    self.collect_expr(&arg.expr, scope_id, false);
                }
                let canonical=if self.link_mode {self.link_call_forms.get(func).cloned().unwrap_or_else(||func.clone())}else{func.clone()};
                let authored_span = self.link_origin.and_then(|origin| origin.authored_call_name_span(expr.id))
                    .and_then(|span| self.map(span));
                if let Some(span) = authored_span {
                    // A retirement command already owns this authored call site.
                    // Keep its occurrence for source navigation, but do not ask
                    // the module to supply a free callable for the same node.
                    if self.link_origin.is_some_and(|origin|
                        !origin.registered_call_candidates.contains_key(&expr.id)
                        && !origin.retirement_commands.contains_key(&expr.id)) {
                        self.link_call_names.insert(span);
                    }
                }
                let span = if let Some(span) = authored_span {
                    Some(span)
                } else if func.contains('.') {
                    self.qualified_name_span(func, expr.span)
                } else if self.link_mode {
                    self.map(expr.span).and_then(|range|self.tokens.iter().filter(|t|t.span.start>=range.0&&t.span.end<=range.1)
                        .filter(|t|token_name(t).is_some_and(|name|name==canonical||self.link_call_forms.get(name)==Some(&canonical)))
                        .last().map(|t|(t.span.start,t.span.end)))
                }else {self.name_span(func, expr.span, true)};
                if let Some(span) = span {self.record_occurrence(&canonical, scope_id, span, false);}
                else if self.link_mode&&!func.contains('.')&&self.link_call_forms.contains_key(func){self.link_unsupported=true;}
            }
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
                for element in elements {
                    self.collect_expr(element, scope_id, false);
                }
            }
            ExprKind::SelectionPlace { target, index } => {
                self.collect_expr(target, scope_id, write);
                self.collect_expr(index, scope_id, false);
            }
            ExprKind::Choice { condition, then_value, else_value } => { self.collect_expr(condition, scope_id, false); self.collect_expr(then_value, scope_id, false); self.collect_expr(else_value, scope_id, false); }
            ExprKind::Infix { left, right, .. } => {
                self.collect_expr(left, scope_id, false);
                self.collect_expr(right, scope_id, false);
            }
            ExprKind::Eval { thunk, .. } => self.collect_expr(thunk, scope_id, false),
            ExprKind::Pipe { stages } => {
                for stage in stages {
                    self.collect_expr(stage, scope_id, false);
                }
            }
            ExprKind::Pack { fields } => {
                for (label, value) in fields {
                    if self.link_mode&&matches!(&value.kind,ExprKind::Var(name) if name==label) {
                        if let Some(span)=self.map(value.span){
                            let explicit=self.tokens.iter().rev().find(|t|t.span.end<=span.0).is_some_and(|t|matches!(t.kind,TokenKind::Colon));
                            if !explicit {self.link_labels.insert(span,label.clone());}
                        }
                    }
                    self.collect_expr(value, scope_id, false);
                }
            }
            ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } => {
                for (_, value) in inject {
                    self.collect_expr(value, scope_id, false);
                }
            }
            ExprKind::Literal(_)
            | ExprKind::FlowValue
            | ExprKind::Assertion(_)
            | ExprKind::StateMachineSpec(_) | ExprKind::StateMachine(_)
            | ExprKind::Formula(_)
            | ExprKind::Template(_) => {if self.link_mode&&!matches!(expr.kind,ExprKind::Literal(_)|ExprKind::FlowValue){self.link_unsupported=true;}}
        }
    }

    fn add_scope(
        &mut self,
        parent_id: Option<String>,
        kind: &'static str,
        start: usize,
        end: usize,
    ) -> String {
        self.scope_serial += 1;
        let id = format!("scope:{}:{}:{}", self.path, start, self.scope_serial);
        if let Some(range) = source_range(self.source, start, end) {
            self.scopes.push(AuthoringScope {
                id: id.clone(),
                path: self.path.to_string(),
                parent_id,
                kind,
                range,
            });
        }
        id
    }

    fn collect_record_field_definitions(&mut self, root: &str, value: &Expr, scope_id: &str) {
        let ExprKind::Pack { fields } = &value.kind else {
            return;
        };
        for (field, field_value) in fields {
            let Some(span) = self.record_field_name_span(field, value.span, field_value.span) else {
                continue;
            };
            let path = format!("{root}.{field}");
            self.add_definition(
                &path,
                "record_field",
                scope_id,
                span,
                Some(record_field_type_label(field_value)),
                explicit_unit(field_value),
                false,
                true,
            );
            self.set_last_value_label(field_value);
            self.collect_record_field_definitions(&path, field_value, scope_id);
        }
    }

    fn record_field_name_span(
        &self,
        name: &str,
        pack_span: Span,
        value_span: Span,
    ) -> Option<(usize, usize)> {
        let pack = self.map(pack_span)?;
        let value = self.map(value_span)?;
        self.tokens
            .iter()
            .filter(|token| {
                token.span.start >= pack.0
                    && token.span.end <= value.0
                    && token_name(token).is_some_and(|candidate| candidate == name)
            })
            .last()
            .map(|token| (token.span.start, token.span.end))
    }

    fn child_scope_for_body(&mut self, parent: &str, body: &Body, kind: &'static str) -> String {
        self.map(body.span)
            .map(|span| self.add_scope(Some(parent.to_string()), kind, span.0, span.1))
            .unwrap_or_else(|| parent.to_string())
    }

    fn file_scope_id(&self) -> &str {
        self.scopes
            .iter()
            .find(|scope| scope.path == self.path && scope.kind == "file")
            .map(|scope| scope.id.as_str())
            .unwrap_or("")
    }

    fn definition_visible(&self, normalized_name: &str, scope_id: &str) -> bool {
        let mut current = Some(scope_id);
        while let Some(id) = current {
            if self.definitions.iter().any(|definition| {
                definition.path == self.path
                    && definition.scope_id == id
                    && definition.normalized_name == normalized_name
            }) {
                return true;
            }
            current = self
                .scopes
                .iter()
                .find(|scope| scope.id == id)
                .and_then(|scope| scope.parent_id.as_deref());
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn add_definition(
        &mut self,
        name: &str,
        kind: &'static str,
        scope_id: &str,
        span: (usize, usize),
        type_label: Option<String>,
        unit: Option<String>,
        constant: bool,
        explicit: bool,
    ) {
        let Some(range) = source_range(self.source, span.0, span.1) else {
            return;
        };
        let normalized_name = name.nfc().collect::<String>();
        let export_names = self
            .exports
            .iter()
            .filter(|row| row.module_path == self.path && row.internal_name == name)
            .map(|row| row.external_name.clone())
            .collect::<Vec<_>>();
        let id = format!(
            "def:{}:{}:{}:{}",
            self.path,
            span.0,
            kind,
            sha256_hex(normalized_name.as_bytes())
        );
        self.definitions.push(AuthoringDefinition {
            id,
            name: name.to_string(),
            normalized_name,
            kind,
            path: self.path.to_string(),
            scope_id: scope_id.to_string(),
            range,
            type_label,
            unit,
            value_label: None,
            constant,
            explicit,
            export_names,
        });
    }

    fn set_last_value_label(&mut self, expr: &Expr) {
        let Some((start, end)) = self.map(expr.span) else {
            return;
        };
        let Some(raw) = self.source.get(start..end) else {
            return;
        };
        let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if compact.is_empty() || compact.chars().count() > 120 {
            return;
        }
        if let Some(definition) = self.definitions.last_mut() {
            definition.value_label = Some(compact);
        }
    }

    fn map(&self, span: Span) -> Option<(usize, usize)> {
        map_span(span, self.shift, self.source.len()).map(|span| (span.start, span.end))
    }

    fn name_span(&self, name: &str, node_span: Span, last: bool) -> Option<(usize, usize)> {
        let node = self.map(node_span)?;
        let mut matches = self.tokens.iter().filter(|token| {
            token.span.start >= node.0
                && token.span.end <= node.1
                && token_name(token).is_some_and(|candidate| candidate == name)
        });
        let token = if last { matches.last() } else { matches.next() }?;
        Some((token.span.start, token.span.end))
    }

    fn qualified_name_span(&self, name: &str, node_span: Span) -> Option<(usize, usize)> {
        let (alias, symbol) = name.split_once('.')?;
        if symbol.contains('.') {
            return None;
        }
        let node = self.map(node_span)?;
        self.tokens.windows(3).rev().find_map(|window| {
            let [left, dot, right] = window else {
                return None;
            };
            if left.span.start < node.0
                || right.span.end > node.1
                || token_name(left) != Some(alias)
                || !matches!(dot.kind, TokenKind::Dot)
                || token_name(right) != Some(symbol)
            {
                return None;
            }
            Some((left.span.start, right.span.end))
        })
    }

    fn record_occurrence(&mut self, name: &str, scope_id: &str, span: (usize, usize), write: bool) {
        self.occurrences.push(RawOccurrence {
            name: name.to_string(),
            path: self.path.to_string(),
            scope_id: scope_id.to_string(),
            start: span.0,
            end: span.1,
            write,
        });
    }
}

fn token_name(token: &Token) -> Option<&str> {
    match &token.kind {
        TokenKind::Ident(name) | TokenKind::Josa(name) => Some(name),
        _ => None,
    }
}

fn map_span(span: Span, shift: usize, source_len: usize) -> Option<Span> {
    if span.start < shift || span.end < shift {
        return None;
    }
    let start = span.start - shift;
    let end = span.end - shift;
    if start > end || end > source_len {
        return None;
    }
    Some(Span { start, end })
}

fn typed_directive_pin_spans(
    source: &str,
    directive: &str,
    local: &str,
) -> Vec<((usize, usize), (usize, usize))> {
    // F5-GA[DIRECTIVE-TOKENS]: 두 loop가 pos<len을 확인한다. 닫힌 괄호 뒤는 pos>=begin+2이며 windows(3)는 길이3이다.
    let Ok(tokens) = Lexer::new(source).tokenize() else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut pos = 0;
    while pos < tokens.len() {
        if !matches!(tokens[pos].kind, TokenKind::LParen) {
            pos += 1;
            continue;
        }
        let begin = pos;
        let mut depth = 1usize;
        pos += 1;
        while pos < tokens.len() && depth > 0 {
            match tokens[pos].kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => depth -= 1,
                _ => {}
            }
            pos += 1;
        }
        if depth != 0 || pos >= tokens.len() {
            break;
        }
        let verb = &tokens[pos];
        if source.get(verb.span.start..verb.span.end) != Some(directive) {
            continue;
        }
        for triple in tokens[begin + 1..pos - 1].windows(3) {
            if matches!(triple[1].kind, TokenKind::Equals)
                && source.get(triple[0].span.start..triple[0].span.end) == Some(local)
            {
                result.push((
                    (triple[0].span.start, triple[0].span.end),
                    (triple[2].span.start, triple[2].span.end),
                ));
            }
        }
    }
    result
}

fn source_range(source: &str, start: usize, end: usize) -> Option<AuthoringSourceRange> {
    // F5-GA[CURSOR-RANGE]: 완성 호출의 start/end는 같은 source의 확인된 UTF-8 경계다. utf16_position도 그 조건만 검사한다.
    if start > end
        || end > source.len()
        || !source.is_char_boundary(start)
        || !source.is_char_boundary(end)
    {
        return None;
    }
    let (start_line, start_column_utf16) = line_column_utf16(source, start)?;
    let (end_line, end_column_utf16) = line_column_utf16(source, end)?;
    Some(AuthoringSourceRange {
        start,
        end,
        start_line,
        start_column_utf16,
        end_line,
        end_column_utf16,
    })
}

fn line_column_utf16(source: &str, byte_offset: usize) -> Option<(usize, usize)> {
    let position = utf16_position(source, byte_offset)?;
    Some((position.line as usize + 1, position.character as usize + 1))
}

fn type_ref_label(type_ref: &TypeRef) -> String {
    match type_ref {
        TypeRef::CardCallEquality {left,right} => format!("{} =:= {}",left.source_text(),right.source_text()),
        TypeRef::AlgebraNonzero {term} => format!("{} != 0",term.source_text()),
        TypeRef::AlgebraEquality {left,right} => format!("{} =:= {}",left.source_text(),right.source_text()),
        TypeRef::StructureLaw { structure, member } => format!("{structure}.{member}"),
        TypeRef::PropositionConjunction(items) => format!("({})", items.iter().map(type_ref_label).collect::<Vec<_>>().join(" 이고 ")),
        TypeRef::Tuple(items) => format!("({})", items.iter().map(type_ref_label).collect::<Vec<_>>().join(", ")),
        TypeRef::Tensor { element, shape } => {
            let mut axes = shape.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
            if shape.len() == 1 { axes.push(','); }
            format!("(원소씨={}, 모양=({axes})) 텐서씨", type_ref_label(element))
        }
        TypeRef::Named(name) => name.clone(),
        TypeRef::Applied { name, args } => format!(
            "({}){}",
            args.iter()
                .map(type_ref_label)
                .collect::<Vec<_>>()
                .join(", "),
            name
        ),
        TypeRef::Function { params, result } => format!(
            "({}) --> {}",
            params
                .iter()
                .map(type_ref_label)
                .collect::<Vec<_>>()
                .join(", "),
            type_ref_label(result)
        ),
        TypeRef::Infer => "_".to_string(),
    }
}

fn explicit_unit(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Suffix {
            at: AtSuffix::Unit(unit),
            ..
        } => Some(unit.clone()),
        _ => None,
    }
}

fn record_field_type_label(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Pack { .. } => "값꾸러미".to_string(),
        ExprKind::Literal(Literal::Int(_) | Literal::Fixed64(_)) => "수".to_string(),
        ExprKind::Literal(Literal::String(_)) => "글".to_string(),
        ExprKind::Literal(Literal::Bool(_)) => "참거짓".to_string(),
        _ => "필드값".to_string(),
    }
}

fn field_access_path(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Var(name) => Some(name.clone()),
        ExprKind::FieldAccess { target, field, .. } => {
            Some(format!("{}.{}", field_access_path(target)?, field))
        }
        _ => None,
    }
}

fn seed_kind_label(kind: &SeedKind) -> &'static str {
    match kind {
        SeedKind::Imeumssi => "name_seed",
        SeedKind::Umjikssi => "action_seed",
        SeedKind::ValueFunc | SeedKind::Semssi => "value_seed",
        SeedKind::Gallaessi => "branch_seed",
        SeedKind::Relationssi => "relation_seed",
        SeedKind::Sam => "sample_seed",
        SeedKind::Heureumssi => "flow_seed",
        SeedKind::Ieumssi => "link_seed",
        SeedKind::Named(_) | SeedKind::Product | SeedKind::Schema(_) => "named_seed",
    }
}

fn is_ddn_source(path: &str, role: &str) -> bool {
    local_project::is_ddn_source_path(path) && matches!(role, "ddn_source" | "entry" | "root")
}

fn diagnostic_from_local_error(
    err: &LocalProjectError,
    source: &VirtualProjectSource,
) -> AuthoringDiagnostic {
    let source_text = err.path.as_ref().and_then(|path| {
        source
            .files
            .iter()
            .find(|file| &file.path == path)
            .map(|file| file.utf8_text.as_str())
    });
    AuthoringDiagnostic {
        code: err.code.to_string(),
        message: err.message.clone(),
        severity: "error",
        source_ref: err.path.clone(),
        source_range: err
            .source_span
            .and_then(|span| source_text.and_then(|text| source_range(text, span.0, span.1))),
    }
}

fn resolve_references(
    occurrences: &[RawOccurrence],
    source_by_path: &BTreeMap<String, String>,
    scopes: &[AuthoringScope],
    definitions: &[AuthoringDefinition],
    imports: &[AuthoringImport],
    exports: &[AuthoringExport],
) -> Vec<AuthoringReference> {
    occurrences
        .iter()
        .filter_map(|occurrence| {
            let source = source_by_path.get(&occurrence.path)?;
            let range = source_range(source, occurrence.start, occurrence.end)?;
            let normalized_name = occurrence.name.nfc().collect::<String>();
            let (local_definition, local_resolution) =
                resolve_simple_reference(occurrence, &normalized_name, scopes, definitions);
            let (definition_id, import_id, resolution) = if local_definition.is_some()
                || !occurrence.name.contains('.')
            {
                (local_definition, None, local_resolution)
            } else if let Some((alias, symbol)) = occurrence.name.split_once('.') {
                resolve_qualified_reference(
                    &occurrence.path,
                    alias,
                    symbol,
                    imports,
                    exports,
                    scopes,
                    definitions,
                )
            } else {
                (None, None, "unresolved")
            };
            Some(AuthoringReference {
                name: occurrence.name.clone(),
                normalized_name,
                path: occurrence.path.clone(),
                scope_id: occurrence.scope_id.clone(),
                range,
                definition_id,
                import_id,
                resolution,
                write: occurrence.write,
            })
        })
        .collect()
}

fn resolve_simple_reference(
    occurrence: &RawOccurrence,
    normalized_name: &str,
    scopes: &[AuthoringScope],
    definitions: &[AuthoringDefinition],
) -> (Option<String>, &'static str) {
    let ancestors = scope_ancestors(&occurrence.scope_id, scopes);
    let mut candidates = definitions
        .iter()
        .filter(|definition| {
            definition.path == occurrence.path
                && definition.normalized_name == normalized_name
                && ancestors.iter().any(|scope| scope == &definition.scope_id)
                && (definition.range.start <= occurrence.start
                    || definition.kind.ends_with("_seed"))
        })
        .map(|definition| (scope_depth(&definition.scope_id, scopes), definition))
        .collect::<Vec<_>>();
    let Some(max_depth) = candidates.iter().map(|(depth, _)| *depth).max() else {
        return (None, "unresolved");
    };
    candidates.retain(|(depth, _)| *depth == max_depth);
    candidates.sort_by(|(_, a), (_, b)| a.id.cmp(&b.id));
    if candidates.len() != 1 {
        return (None, "ambiguous");
    }
    // F5-GA[UNIQUE-CANDIDATE]: 같은 지역 Vec의 len==1 직후이며 사이에 변경하지 않는다.
    (Some(candidates[0].1.id.clone()), "local")
}

fn resolve_qualified_reference(
    importer_path: &str,
    alias: &str,
    symbol: &str,
    imports: &[AuthoringImport],
    exports: &[AuthoringExport],
    scopes: &[AuthoringScope],
    definitions: &[AuthoringDefinition],
) -> (Option<String>, Option<String>, &'static str) {
    let matching_imports = imports
        .iter()
        .filter(|row| row.importer_path == importer_path && row.alias == alias)
        .collect::<Vec<_>>();
    if matching_imports.len() != 1 {
        return (
            None,
            None,
            if matching_imports.is_empty() {
                "unresolved"
            } else {
                "ambiguous"
            },
        );
    }
    // F5-GA[UNIQUE-CANDIDATE]: 바로 위 len==1 검사 뒤 같은 불변 Vec의 첫 항목만 읽는다.
    let import = matching_imports[0];
    let mut visited = BTreeSet::new();
    match resolve_export_definition(
        &import.resolved_path,
        symbol,
        imports,
        exports,
        scopes,
        definitions,
        &mut visited,
    ) {
        ExportResolution::One(id) => (Some(id), Some(import.id.clone()), "imported_qualified"),
        ExportResolution::Missing => (None, Some(import.id.clone()), "unresolved"),
        ExportResolution::Ambiguous => (None, Some(import.id.clone()), "ambiguous"),
    }
}

enum ExportResolution {
    One(String),
    Missing,
    Ambiguous,
}

#[allow(clippy::too_many_arguments)]
fn resolve_export_definition(
    module_path: &str,
    external_name: &str,
    imports: &[AuthoringImport],
    exports: &[AuthoringExport],
    _scopes: &[AuthoringScope],
    definitions: &[AuthoringDefinition],
    visited: &mut BTreeSet<String>,
) -> ExportResolution {
    let visit_key = format!("{module_path}::{external_name}");
    if !visited.insert(visit_key) {
        return ExportResolution::Ambiguous;
    }
    let matching_exports = exports
        .iter()
        .filter(|row| row.module_path == module_path && row.external_name == external_name)
        .collect::<Vec<_>>();
    if matching_exports.len() != 1 {
        return if matching_exports.is_empty() {
            ExportResolution::Missing
        } else {
            ExportResolution::Ambiguous
        };
    }
    // F5-GA[UNIQUE-CANDIDATE]: export Vec도 len==1을 확인한 뒤이며 이 사이에 변경하지 않는다.
    let internal_name = &matching_exports[0].internal_name;
    if let Some((alias, symbol)) = internal_name.split_once('.') {
        let matching_imports = imports
            .iter()
            .filter(|row| row.importer_path == module_path && row.alias == alias)
            .collect::<Vec<_>>();
        if matching_imports.len() != 1 {
            return if matching_imports.is_empty() {
                ExportResolution::Missing
            } else {
                ExportResolution::Ambiguous
            };
        }
        return resolve_export_definition(
            // F5-GA[UNIQUE-CANDIDATE]: 이 재귀 입력의 import Vec도 위에서 len==1을 확인했다.
            &matching_imports[0].resolved_path,
            symbol,
            imports,
            exports,
            _scopes,
            definitions,
            visited,
        );
    }
    let matches = definitions
        .iter()
        .filter(|definition| definition.path == module_path && definition.name == *internal_name)
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [definition] => ExportResolution::One(definition.id.clone()),
        [] => ExportResolution::Missing,
        _ => ExportResolution::Ambiguous,
    }
}

fn scope_ancestors(scope_id: &str, scopes: &[AuthoringScope]) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = Some(scope_id);
    let mut seen = BTreeSet::new();
    while let Some(id) = current {
        if !seen.insert(id.to_string()) {
            break;
        }
        result.push(id.to_string());
        current = scopes
            .iter()
            .find(|scope| scope.id == id)
            .and_then(|scope| scope.parent_id.as_deref());
    }
    result
}

fn scope_depth(scope_id: &str, scopes: &[AuthoringScope]) -> usize {
    scope_ancestors(scope_id, scopes).len()
}

fn stable_snapshot_sha256(
    snapshot: &ProjectAuthoringSnapshot,
) -> Result<String, LocalProjectError> {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema": snapshot.schema,
        "source_version": snapshot.source_version,
        "project_source_sha256": snapshot.project_source_sha256,
        "project_graph_sha256": snapshot.project_graph_sha256,
        "root_path": snapshot.root_path,
        "entry_path": snapshot.entry_path,
        "files": snapshot.files,
        "imports": snapshot.imports,
        "exports": snapshot.exports,
        "scopes": snapshot.scopes,
        "definitions": snapshot.definitions,
        "references": snapshot.references,
        "diagnostics": snapshot.diagnostics,
    }))
    .map_err(|err| {
        LocalProjectError::new(
            "E_PROJECT_AUTHORING_HASH",
            format!("authoring snapshot hash 입력을 만들 수 없습니다: {err}"),
        )
    })?;
    Ok(sha256_hex(&bytes))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    #[test]
    fn wo03_typed_directive_ranges_preserve_both_rename_sides() {
        let source = "// (가짜=가짜) 드러냄.\n(값 = 값) 드러냄.\n글 := \"(가짜=가짜) 드러냄.\".";
        let spans = super::typed_directive_pin_spans(source, "드러냄", "값");
        assert_eq!(spans.len(), 1);
        let (external, internal) = spans[0];
        assert_eq!(&source[external.0..external.1], "값");
        assert_eq!(&source[internal.0..internal.1], "값");
        assert!(external.1 < internal.0);
        assert!(super::typed_directive_pin_spans(source, "드러냄", "가짜").is_empty());
    }

    #[test]
    fn wo03_authoring_uses_explicit_v25_without_legacy_retry() {
        for source in ["값 <- 1. 값 보여주기.", "값 := 1. 값 보여주기."] {
            let parsed = super::parse_authoring_file(source, "app/main.ddn").unwrap();
            assert!(parsed.program.is_some(), "{source}");
            assert_eq!(parsed.parse_status, "direct");
            assert_eq!(parsed.shift, 0);
        }
        let rejected = super::parse_authoring_file("매틱:움직씨 = { 1 보여주기. }", "app/main.ddn").unwrap();
        assert!(rejected.program.is_none());
        assert_eq!(rejected.parse_status, "unavailable");
        assert_eq!(rejected.shift, 0);
    }

    use super::*;
    use crate::local_project::{
        VirtualProjectFileSource, LOCAL_PROJECT_TREE_KIND, VIRTUAL_PROJECT_SOURCE_SCHEMA,
    };

    fn project(files: Vec<(&str, &str, &str)>, entry: &str) -> VirtualProjectSource {
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: entry.to_string(),
            files: files
                .into_iter()
                .map(|(path, role, utf8_text)| VirtualProjectFileSource {
                    path: path.to_string(),
                    role: role.to_string(),
                    utf8_text: utf8_text.to_string(),
                })
                .collect(),
        }
    }

    fn root(entry: &str) -> String {
        // D9: authoring-only library work has an explicit epoch and no start.
        format!("(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"{entry}\", 원문=\"{entry}\")]) 얽음.\n")
    }

    fn root_with_module(entry: &str, module_name: &str, module_path: &str) -> String {
        // D9 declared ownership is explicit; import spelling is a module name,
        // never a guessed path alias. This fixture remains a library work.
        format!("(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"{entry}\", 원문=\"{entry}\"), (이름={module_name}, 머리=\"{module_path}\", 원문=\"{module_path}\")]) 얽음.\n")
    }

    fn model_source() -> &'static str {
        r#"정밀한방법 := (방식: #정밀).

비례계산 := 모형 {
  입력:나눔수 :: (들임, 내줌).
  배수:나눔수 :: (들임).
  결과:나눔수 :: (그자리, 내줌).
  결과::구함.
  결과 =:= 입력 * 배수.
}.

계산 := (
  대상=비례계산,
  들임=(입력: 3, 배수: 2),
  푸는법=정밀한방법,
  내줌=(결과, 입력)
) 풀기.

(결과: 계산.결과, 입력: 계산.입력) 내보임.
"#
    }

    fn exact_method_module() -> &'static str {
        r#"(정밀한방법=정밀한방법) 드러냄.

정밀한방법 := (방식: #정밀).
"#
    }

    fn multifile_model_entry(import_block: &str, method_path: &str, prefix: &str) -> String {
        format!(
            r#"{import_block}
{prefix}다중파일비례 := 모형 {{
  입력:나눔수 :: (들임, 내줌).
  배수:나눔수 :: (들임, 내줌).
  결과:나눔수 :: (그자리, 내줌).
  결과::구함.
  결과 =:= 입력 * 배수.
}}.

계산 := (
  대상=다중파일비례,
  들임=(입력: 5, 배수: 2),
  방법={method_path},
  내줌=(결과, 입력, 배수)
) 풀기.

(결과: 계산.결과, 입력: 계산.입력, 배수: 계산.배수) 내보임.
"#
        )
    }

    fn multifile_model_project(entry: &str, module: &str) -> VirtualProjectSource {
        project(
            vec![
                ("뿌리.ddn", "root", &root_with_module("app/main.ddn", "방법", "lib/method.ddn")),
                ("app/main.ddn", "ddn_source", entry),
                ("lib/method.ddn", "ddn_source", module),
            ],
            "app/main.ddn",
        )
    }

    fn authoring_snapshot(
        source: VirtualProjectSource,
        source_version: &str,
    ) -> ProjectAuthoringSnapshot {
        build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: source_version.to_string(),
        })
        .expect("project authoring snapshot")
    }

    fn diagnostic<'a>(
        snapshot: &'a ProjectAuthoringSnapshot,
        code: &str,
    ) -> &'a AuthoringDiagnostic {
        snapshot
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == code)
            .unwrap_or_else(|| panic!("missing diagnostic {code}: {:?}", snapshot.diagnostics))
    }

    #[test]
    fn model_typed_ir_authoring_links_definitions_references_and_bounded_completions() {
        let text = model_source();
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("lesson.ddn")),
                ("lesson.ddn", "ddn_source", text),
            ],
            "lesson.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "model-edit-1".to_string(),
        })
        .expect("model snapshot");
        assert_eq!(
            snapshot
                .files
                .iter()
                .find(|file| file.path == "lesson.ddn")
                .expect("model file")
                .parse_status,
            "model_typed_ir"
        );
        assert!(snapshot.definitions.iter().any(|definition| {
            definition.name == "비례계산" && definition.kind == "model_definition"
        }));
        let result_definition = snapshot
            .definitions
            .iter()
            .find(|definition| definition.name == "결과")
            .expect("result definition");
        assert_eq!(result_definition.kind, "model_unknown");
        assert_eq!(result_definition.type_label.as_deref(), Some("나눔수"));
        assert!(result_definition
            .value_label
            .as_deref()
            .is_some_and(|label| label.contains("구함") && label.contains("내줌")));
        assert!(snapshot.references.iter().any(|reference| {
            reference.name == "결과"
                && reference.resolution == "local"
                && reference.definition_id.as_deref() == Some(result_definition.id.as_str())
        }));

        let property_offset = text.find("결과::구함").expect("property") + "결과::구".len();
        let property = build_project_authoring_completion(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "model-edit-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "lesson.ddn".to_string(),
            byte_offset: property_offset,
        })
        .expect("property completion");
        assert_eq!(
            property
                .items
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            ["구함"]
        );

        let output_offset = text.find("내줌=(결과").expect("output") + "내줌=(결".len();
        let output = build_project_authoring_completion(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "model-edit-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "lesson.ddn".to_string(),
            byte_offset: output_offset,
        })
        .expect("output completion");
        assert_eq!(
            output
                .items
                .iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            ["결과"]
        );
        assert!(!output.items.iter().any(|item| item.label == "배수"));

        let method_offset = text.find("#정밀").expect("method") + "#정".len();
        let method_completion = build_project_authoring_completion(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "model-edit-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "lesson.ddn".to_string(),
            byte_offset: method_offset,
        })
        .expect("method completion");
        assert_eq!(method_completion.items.len(), 1);
        assert_eq!(method_completion.items[0].insert_text, "#정밀");
        assert!(!serde_json::to_string(&method_completion)
            .unwrap()
            .contains("ddn.exact_acyclic_relation.v1"));

        let method_hover = build_project_authoring_hover(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "model-edit-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256,
            expected_snapshot_sha256: snapshot.snapshot_sha256,
            path: "lesson.ddn".to_string(),
            byte_offset: method_offset,
        })
        .expect("method hover");
        assert_eq!(method_hover.kind.as_deref(), Some("solve_method"));
        assert_eq!(method_hover.value_label.as_deref(), Some("#정밀"));
        assert!(!serde_json::to_string(&method_hover)
            .unwrap()
            .contains("ddn.exact_acyclic_relation.v1"));
    }

    #[test]
    fn model_cycle_diagnostic_keeps_exact_source_range() {
        let text = crate::self_contained_test_sources::MODEL_RELATION_CYCLE;
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: project(
                vec![
                    ("뿌리.ddn", "root", &root("cycle.ddn")),
                    ("cycle.ddn", "ddn_source", text),
                ],
                "cycle.ddn",
            ),
            source_version: "cycle-edit-1".to_string(),
        })
        .expect("cycle snapshot");
        let diagnostic = snapshot
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == "E_MODEL_RELATION_CYCLE_CANDIDATE")
            .expect("cycle diagnostic");
        assert_eq!(diagnostic.source_ref.as_deref(), Some("cycle.ddn"));
        let range = diagnostic
            .source_range
            .as_ref()
            .expect("exact source range");
        assert!(range.start < range.end);
        assert!(range.end <= text.len());
    }

    #[test]
    fn snapshot_is_stable_and_collects_flat_ast_definitions_without_runtime() {
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                ("main.ddn", "ddn_source", "값 <- 1.\n값 보여주기.\n"),
            ],
            "main.ddn",
        );
        let request = ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "edit-1".to_string(),
        };
        let first = build_project_authoring_snapshot(request).expect("snapshot");
        let second = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "edit-1".to_string(),
        })
        .expect("same snapshot");
        assert_eq!(first.snapshot_sha256, second.snapshot_sha256);
        assert_eq!(
            first
                .files
                .iter()
                .find(|file| file.path == "main.ddn")
                .expect("main")
                .parse_status,
            "direct"
        );
        assert_eq!(first.definitions.len(), 1);
        assert_eq!(first.definitions[0].name, "값");
        assert!(!first.definitions[0].explicit);
        assert!(first.definitions[0].range.start < first.definitions[0].range.end);
        assert!(first.references.iter().any(|reference| {
            reference.name == "값"
                && reference.resolution == "local"
                && reference.definition_id.as_deref() == Some(first.definitions[0].id.as_str())
        }));
        let json = serde_json::to_string(&first).unwrap();
        let decoded: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded["snapshot_sha256"], first.snapshot_sha256);
    }

    #[test]
    fn direct_root_definition_and_first_binding_keep_distinct_authoring_identity() {
        let text = "정의값 := 1.\n결속값 <- 2.\n결속값 <- 3.\n정의값 보여주기.\n결속값 보여주기.\n";
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: project(
                vec![
                    ("뿌리.ddn", "root", &root("main.ddn")),
                    ("main.ddn", "ddn_source", text),
                ],
                "main.ddn",
            ),
            source_version: "direct-root-identities".to_string(),
        }).expect("direct root snapshot");
        assert_eq!(snapshot.definitions.len(), 2);
        let definition = snapshot.definitions.iter().find(|row| row.name == "정의값").unwrap();
        let binding = snapshot.definitions.iter().find(|row| row.name == "결속값").unwrap();
        assert_eq!(definition.kind, "definition");
        assert!(definition.explicit);
        assert_eq!(binding.kind, "variable");
        assert!(!binding.explicit);
        assert!(snapshot.references.iter().filter(|row| row.name == "결속값")
            .all(|row| row.definition_id.as_deref() == Some(binding.id.as_str())));
    }

    #[test]
    fn snapshot_masks_metadata_with_offsets_and_links_import_export_rows() {
        let root_text = root_with_module("main.ddn", "lib", "lib.ddn");
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root_text),
                (
                    "main.ddn",
                    "ddn_source",
                    "(도구=lib) 쓰임.\n결과 <- 도구.값.\n",
                ),
                (
                    "lib.ddn",
                    "ddn_source",
                    "(값=값) 드러냄.\n채비 {\n  값: 바른수 := 3.\n}.\n",
                ),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "edit-2".to_string(),
        })
        .expect("snapshot");
        assert_eq!(snapshot.imports.len(), 1, "{:?}", snapshot.diagnostics);
        assert_eq!(snapshot.imports[0].resolved_path, "lib.ddn");
        assert_eq!(snapshot.exports.len(), 1, "{:?}", snapshot.diagnostics);
        assert!(snapshot
            .definitions
            .iter()
            .any(|row| row.path == "lib.ddn" && row.export_names == ["값"]));
        let imported = snapshot
            .references
            .iter()
            .find(|row| row.name == "도구.값")
            .expect("qualified reference");
        assert_eq!(imported.resolution, "imported_qualified");
        assert!(imported.definition_id.is_some());
        assert_eq!(
            imported.import_id.as_deref(),
            Some(snapshot.imports[0].id.as_str())
        );
    }

    #[test]
    fn rd203_record_fields_share_definition_hover_and_completion_binding() {
        let text = "사람 <- (이름: \"또니\", 주소: (도시: \"서울\")).\n선택 <- 사람.주소.도시.\n";
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                ("main.ddn", "ddn_source", text),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "rd203-authoring-1".to_string(),
        })
        .expect("snapshot");
        let city_definition = snapshot
            .definitions
            .iter()
            .find(|definition| definition.name == "사람.주소.도시")
            .expect("nested record field definition");
        assert_eq!(
            &text[city_definition.range.start..city_definition.range.end],
            "도시"
        );
        let city_reference = snapshot
            .references
            .iter()
            .find(|reference| reference.name == "사람.주소.도시")
            .expect("nested field reference");
        assert_eq!(city_reference.resolution, "local");
        assert_eq!(
            city_reference.definition_id.as_deref(),
            Some(city_definition.id.as_str())
        );

        let cursor = city_reference.range.end;
        let hover = build_project_authoring_hover(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "rd203-authoring-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "main.ddn".to_string(),
            byte_offset: city_reference.range.end - 1,
        })
        .expect("field hover");
        assert_eq!(hover.status, "found");
        assert_eq!(hover.kind.as_deref(), Some("record_field"));

        let completion = build_project_authoring_completion(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "rd203-authoring-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256,
            expected_snapshot_sha256: snapshot.snapshot_sha256,
            path: "main.ddn".to_string(),
            byte_offset: cursor,
        })
        .expect("field completion");
        assert!(completion.items.iter().any(|item| {
            item.kind == "record_field" && item.label == "도시" && item.insert_text == "도시"
        }));
    }

    #[test]
    fn byte_and_utf16_positions_cover_korean_combining_emoji_crlf_and_bom() {
        let cases = [
            ("앞줄\n값", 7, 10, 2, 1),
            ("e\u{301}", 0, 3, 1, 1),
            ("글🙂", 3, 7, 1, 2),
            ("앞줄\r\n값", 8, 11, 2, 1),
            ("\u{feff}값", 3, 6, 1, 2),
        ];
        for (source, start, end, line, column) in cases {
            let range = source_range(source, start, end).expect("valid range");
            assert_eq!((range.start_line, range.start_column_utf16), (line, column));
        }
        assert!(source_range("🙂", 1, 4).is_none());
    }

    #[test]
    fn strings_and_comments_do_not_create_definitions() {
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                (
                    "main.ddn",
                    "ddn_source",
                    "실제 <- 1.\n글 <- \"가짜\".\n// 주석가짜 <- 2.\n",
                ),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "edit-3".to_string(),
        })
        .expect("snapshot");
        let names = snapshot
            .definitions
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["실제", "글"]);
    }

    #[test]
    fn parse_failure_is_a_file_diagnostic_and_other_project_state_never_leaks() {
        let invalid = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                ("main.ddn", "ddn_source", "망가짐 <- .\n"),
            ],
            "main.ddn",
        );
        let failed = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: invalid,
            source_version: "invalid-1".to_string(),
        })
        .expect("bounded snapshot with diagnostic");
        assert_eq!(
            failed
                .files
                .iter()
                .find(|file| file.path == "main.ddn")
                .expect("main")
                .parse_status,
            "unavailable"
        );
        assert!(failed
            .diagnostics
            .iter()
            .any(|row| row.code == "E_PROJECT_AUTHORING_PARSE_UNAVAILABLE"));

        let clean = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                ("main.ddn", "ddn_source", "새값 <- 2@m.\n"),
            ],
            "main.ddn",
        );
        let clean = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: clean,
            source_version: "clean-1".to_string(),
        })
        .expect("clean snapshot");
        assert_eq!(clean.definitions.len(), 1);
        assert_eq!(clean.definitions[0].name, "새값");
        assert_eq!(clean.definitions[0].unit.as_deref(), Some("m"));
        assert!(!clean
            .definitions
            .iter()
            .any(|definition| definition.name == "망가짐"));
    }

    #[test]
    fn wo03_bom_is_rejected_without_masking_original_bytes() {
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                ("main.ddn", "ddn_source", "\u{feff}값 <- 1.\r\n"),
            ],
            "main.ddn",
        );
        let error = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "bom-1".to_string(),
        })
        .expect_err("RD-534 forbids BOM stripping");
        assert_eq!(error.code, "E_SOURCE_UTF8_BOM_FORBIDDEN");
    }

    #[test]
    fn same_name_references_bind_to_their_own_lexical_scope() {
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                (
                    "main.ddn",
                    "ddn_source",
                    "(값:수) 첫째:수:셈씨 := { 첫째 <- 값. }.\n(값:수) 둘째:수:셈씨 := { 둘째 <- 값. }.\n",
                ),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "scope-1".to_string(),
        })
        .expect("snapshot");
        let definitions = snapshot
            .definitions
            .iter()
            .filter(|definition| definition.name == "값")
            .collect::<Vec<_>>();
        let references = snapshot
            .references
            .iter()
            .filter(|reference| reference.name == "값")
            .collect::<Vec<_>>();
        assert_eq!(definitions.len(), 2);
        assert_eq!(references.len(), 2);
        assert_ne!(references[0].definition_id, references[1].definition_id);
        assert!(references
            .iter()
            .all(|reference| reference.resolution == "local"));
    }

    #[test]
    fn definition_and_references_use_bound_ast_and_reject_stale_identity() {
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root_with_module("main.ddn", "lib", "lib.ddn")),
                (
                    "main.ddn",
                    "ddn_source",
                    "(도구=lib) 쓰임.\n결과 <- 도구.값.\n도구.값 보여주기.\n글 <- \"도구.값\".\n// 도구.값\n",
                ),
                (
                    "lib.ddn",
                    "ddn_source",
                    "(값=값) 드러냄.\n값 := 3.\n값 보여주기.\n",
                ),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "query-1".to_string(),
        })
        .expect("snapshot");
        let qualified = snapshot
            .references
            .iter()
            .find(|reference| reference.name == "도구.값")
            .expect("qualified reference");
        assert_eq!(
            snapshot
                .references
                .iter()
                .filter(|reference| reference.name == "도구.값")
                .count(),
            2,
            "string/comment text must not become references"
        );
        let definition = build_project_authoring_navigation(
            ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source: source.clone(),
                source_version: "query-1".to_string(),
                expected_project_source_sha256: snapshot.project_source_sha256.clone(),
                expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
                path: "main.ddn".to_string(),
                byte_offset: qualified.range.start,
            },
            "definition",
        )
        .expect("definition");
        assert_eq!(definition.status, "found");
        assert_eq!(definition.declaration.as_ref().unwrap().path, "lib.ddn");
        assert_eq!(definition.declaration.as_ref().unwrap().name, "값");

        let declaration = snapshot
            .definitions
            .iter()
            .find(|definition| definition.path == "lib.ddn" && definition.name == "값")
            .expect("lib definition");
        let references = build_project_authoring_navigation(
            ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source: source.clone(),
                source_version: "query-1".to_string(),
                expected_project_source_sha256: snapshot.project_source_sha256.clone(),
                expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
                path: "lib.ddn".to_string(),
                byte_offset: declaration.range.start,
            },
            "references",
        )
        .expect("references");
        assert_eq!(references.status, "found");
        assert!(references
            .references
            .iter()
            .any(|location| location.path == "main.ddn" && location.name == "도구.값"));
        assert!(references
            .references
            .iter()
            .any(|location| location.path == "lib.ddn" && location.name == "값"));

        let stale = build_project_authoring_navigation(
            ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source,
                source_version: "query-1".to_string(),
                expected_project_source_sha256: "0".repeat(64),
                expected_snapshot_sha256: snapshot.snapshot_sha256,
                path: "main.ddn".to_string(),
                byte_offset: qualified.range.start,
            },
            "definition",
        )
        .expect_err("stale identity must fail");
        assert_eq!(stale.code, "E_PROJECT_AUTHORING_STALE");
    }

    #[test]
    fn a_ttoni_source_has_the_same_definitions_and_renames_as_a_ddn_source() {
        let text = "실행:움직씨 := { ㄱ값:수 := 5. (ㄱ값 + 1) 보여주기. }.\n";
        let mut counts = Vec::new();
        for ext in ["ddn", "또니"] {
            let (root, app) = (format!("뿌리.{ext}"), format!("앱.{ext}"));
            let root_text = format!("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"{app}\",원문=\"{app}\")], 시작=(모듈=앱,정의=실행)) 얽음.");
            let mut source = project(vec![(&root, "root", &root_text), (&app, "ddn_source", text)], &app);
            source.root_path = root.clone();
            let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
                schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
                source: source.clone(),
                source_version: "1".to_string(),
            }).expect("snapshot");
            let plan = build_project_authoring_rename_preview(ProjectAuthoringRenameRequest {
                schema: PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA.to_string(),
                source,
                source_version: "1".to_string(),
                expected_project_source_sha256: snapshot.project_source_sha256.clone(),
                expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
                path: app,
                byte_offset: text.find("ㄱ값").unwrap(),
                new_name: "ㄷ값".to_string(),
            }).expect("rename plan");
            assert_eq!(plan.status, "ready", "{ext}: {}", plan.message);
            counts.push((snapshot.definitions.len(), snapshot.references.len(), plan.affected_reference_count));
        }
        assert_eq!(counts[0], counts[1]);
    }

    #[test]
    fn hover_completion_and_rename_share_snapshot_binding_and_fail_closed() {
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root_with_module("main.ddn", "lib", "lib.ddn")),
                (
                    "main.ddn",
                    "ddn_source",
                    "(도구=lib) 쓰임.\n결과 <- 도구.값.\n글 <- \"도구.값\".\n// 도구.값\n",
                ),
                (
                    "lib.ddn",
                    "ddn_source",
                    "(값=값) 드러냄.\n값 := 3@m.\n값 보여주기.\n새값 <- 4.\n",
                ),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "assist-1".to_string(),
        })
        .expect("snapshot");
        let definition = snapshot
            .definitions
            .iter()
            .find(|row| row.path == "lib.ddn" && row.name == "값")
            .expect("definition");
        let hover = build_project_authoring_hover(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "assist-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "lib.ddn".to_string(),
            byte_offset: definition.range.start,
        })
        .expect("hover");
        assert_eq!(hover.status, "found");
        assert_eq!(hover.unit.as_deref(), Some("m"));
        assert_eq!(hover.value_label.as_deref(), Some("3@m"));
        assert!(hover
            .evidence
            .iter()
            .any(|row| row == "direct AST initializer"));

        let qualified = snapshot
            .references
            .iter()
            .find(|row| row.path == "main.ddn" && row.name == "도구.값")
            .expect("qualified reference");
        let completion = build_project_authoring_completion(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "assist-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "main.ddn".to_string(),
            byte_offset: qualified.range.start + "도구.".len(),
        })
        .expect("completion");
        assert_eq!(completion.status, "found");
        assert!(completion.items.iter().any(|row| {
            row.label == "값" && row.kind == "imported_public_symbol" && row.origin == "lib"
        }));
        assert!(!completion.items.iter().any(|row| {
            matches!(row.label.as_str(), "보임" | "겹보기" | "곁보기" | "돋보기")
        }));

        let comment_offset = project_source_text(&source, "main.ddn")
            .unwrap()
            .rfind("도구.값")
            .unwrap();
        let comment_completion =
            build_project_authoring_completion(ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source: source.clone(),
                source_version: "assist-1".to_string(),
                expected_project_source_sha256: snapshot.project_source_sha256.clone(),
                expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
                path: "main.ddn".to_string(),
                byte_offset: comment_offset + "도구".len(),
            })
            .expect("comment completion");
        assert_eq!(comment_completion.status, "unavailable");
        assert!(comment_completion.items.is_empty());

        let plan = build_project_authoring_rename_preview(ProjectAuthoringRenameRequest {
            schema: PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "assist-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "lib.ddn".to_string(),
            byte_offset: definition.range.start,
            new_name: "바뀐값".to_string(),
        })
        .expect("rename plan");
        assert_eq!(plan.status, "ready");
        assert_eq!(plan.affected_reference_count, 2);
        assert_eq!(plan.files.len(), 2);
        assert!(plan.files.iter().flat_map(|file| &file.edits).all(|edit| {
            !edit.old_text.contains("도구.값") && !edit.old_text.contains("//")
        }));
        assert!(plan
            .files
            .iter()
            .flat_map(|file| &file.edits)
            .any(|edit| edit.kind == "export"));
        assert_eq!(
            plan.files.iter().flat_map(|file| &file.edits)
                .filter(|edit| edit.kind == "export").count(),
            2,
            "typed public mapping must rename both the external and internal names"
        );

        let conflict = build_project_authoring_rename_preview(ProjectAuthoringRenameRequest {
            schema: PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "assist-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256,
            expected_snapshot_sha256: snapshot.snapshot_sha256,
            path: "lib.ddn".to_string(),
            byte_offset: definition.range.start,
            new_name: "새값".to_string(),
        })
        .expect("conflict plan");
        assert_eq!(conflict.status, "conflict");
        assert!(conflict.files.is_empty(), "conflict must be no-change");
    }

    #[test]
    fn public_observation_fields_use_exact_names_for_hover_references_and_atomic_rename() {
        let main = r#"채비 {
  시간: 수 := 1.
  각도: 수 := 15.
}.
(표시시간: 시간, 표시각도: 각도) 내보임.
(각도) 내보임.
"#;
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root("main.ddn")),
                ("main.ddn", "ddn_source", main),
            ],
            "main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "boim-authoring-1".to_string(),
        })
        .expect("public observation authoring snapshot");
        let field = snapshot
            .definitions
            .iter()
            .find(|row| row.name == "표시각도")
            .expect("public observation field definition");
        assert_eq!(field.kind, "public_observation_field");
        assert_eq!(&main[field.range.start..field.range.end], "표시각도");
        assert!(!field.id.contains("project.obs."));
        assert!(!field.id.contains("output_"));

        let hover = build_project_authoring_hover(ProjectAuthoringCursorRequest {
            schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "boim-authoring-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "main.ddn".to_string(),
            byte_offset: field.range.start,
        })
        .expect("public observation hover");
        assert_eq!(hover.status, "found");
        assert_eq!(hover.name.as_deref(), Some("표시각도"));
        assert_eq!(hover.kind.as_deref(), Some("public_observation_field"));
        assert_eq!(hover.value_label.as_deref(), Some("각도"));

        let references = build_project_authoring_navigation(
            ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source: source.clone(),
                source_version: "boim-authoring-1".to_string(),
                expected_project_source_sha256: snapshot.project_source_sha256.clone(),
                expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
                path: "main.ddn".to_string(),
                byte_offset: field.range.start,
            },
            "references",
        )
        .expect("public observation references");
        assert_eq!(references.status, "found");
        assert!(references.references.is_empty());

        let plan = build_project_authoring_rename_preview(ProjectAuthoringRenameRequest {
            schema: PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "boim-authoring-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "main.ddn".to_string(),
            byte_offset: field.range.start,
            new_name: "방향".to_string(),
        })
        .expect("public observation rename");
        assert_eq!(plan.status, "ready");
        assert_eq!(plan.old_name.as_deref(), Some("표시각도"));
        assert_eq!(plan.affected_reference_count, 0);
        let edits = plan
            .files
            .iter()
            .flat_map(|file| &file.edits)
            .collect::<Vec<_>>();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].old_text, "표시각도");
        assert_eq!(edits[0].new_text, "방향");

        let conflict = build_project_authoring_rename_preview(ProjectAuthoringRenameRequest {
            schema: PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "boim-authoring-1".to_string(),
            expected_project_source_sha256: snapshot.project_source_sha256.clone(),
            expected_snapshot_sha256: snapshot.snapshot_sha256.clone(),
            path: "main.ddn".to_string(),
            byte_offset: field.range.start,
            new_name: "표시시간".to_string(),
        })
        .expect("same observation conflict");
        assert_eq!(conflict.status, "conflict");
        assert!(conflict.files.is_empty());

        let stale = build_project_authoring_rename_preview(ProjectAuthoringRenameRequest {
            schema: PROJECT_AUTHORING_RENAME_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "boim-authoring-1".to_string(),
            expected_project_source_sha256: "0".repeat(64),
            expected_snapshot_sha256: snapshot.snapshot_sha256,
            path: "main.ddn".to_string(),
            byte_offset: field.range.start,
            new_name: "방향".to_string(),
        })
        .expect_err("stale rename must fail closed");
        assert_eq!(stale.code, "E_PROJECT_AUTHORING_STALE");
    }

    #[test]
    fn multifile_public_observation_value_resolves_imported_alias_definition() {
        let main = r#"(운동=운동) 쓰임.

채비 {
  시간 := 0.
  각도 := 운동.시작각.
}.

(매마디)마다 {
  시간 <- 시간 + 1.
  각도 <- 각도 + 운동.증가량.
  (경과: 시간 * 1@s, 각도: 각도 * 1@rad, 증가량: 운동.증가량) 내보임.
}.
"#;
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root_with_module("app/main.ddn", "운동", "lib/운동.ddn")),
                ("app/main.ddn", "ddn_source", main),
                (
                    "lib/운동.ddn",
                    "ddn_source",
                    "(시작각=시작각, 증가량=증가량) 드러냄.\n\n시작각 := 15.\n증가량 := 2.\n",
                ),
            ],
            "app/main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: source.clone(),
            source_version: "boim-multifile-authoring-1".to_string(),
        })
        .expect("multifile public observation authoring snapshot");
        let occurrence_start = main.rfind("운동.증가량").expect("qualified value");
        let reference = snapshot
            .references
            .iter()
            .find(|row| {
                row.path == "app/main.ddn"
                    && row.name == "운동.증가량"
                    && row.range.start == occurrence_start
            })
            .expect("public observation imported reference");
        assert_eq!(
            reference.resolution, "imported_qualified",
            "imports={:?} exports={:?}",
            snapshot.imports, snapshot.exports
        );

        let definition = build_project_authoring_navigation(
            ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source,
                source_version: "boim-multifile-authoring-1".to_string(),
                expected_project_source_sha256: snapshot.project_source_sha256,
                expected_snapshot_sha256: snapshot.snapshot_sha256,
                path: "app/main.ddn".to_string(),
                byte_offset: occurrence_start + "운동".len(),
            },
            "definition",
        )
        .expect("definition");
        assert_eq!(definition.status, "found");
        assert_eq!(
            definition.declaration.expect("imported declaration").path,
            "lib/운동.ddn"
        );
    }

    #[test]
    fn current_typed_directives_reach_the_authoring_symbol_frontdoor() {
        // This is the exact current physics-project source emitted by the
        // tracked Workbench generator.  It must cross the same typed resolver
        // as an AddModule project; no test-only source lowering is involved.
        let main = "(힘=힘) 쓰임.\n\n위치초기:수 := 0.\n속도초기:수 := 20.\n시간간격:수 := 0.1.\n중력가속도:수 := 힘.중력.\n속도:수 := 속도초기 - 중력가속도 * 시간간격.\n위치:수 := 위치초기 + 속도 * 시간간격.\n위치 보여주기.\n속도 보여주기.\n힘.중력 보여주기.\n";
        let source = project(
            vec![
                ("뿌리.ddn", "root", &root_with_module("app/main.ddn", "힘", "lib/힘.ddn")),
                ("app/main.ddn", "ddn_source", main),
                (
                    "lib/힘.ddn",
                    "ddn_source",
                    "(중력=중력) 드러냄.\n\n중력:수 := 9.8.\n",
                ),
            ],
            "app/main.ddn",
        );
        let snapshot = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source,
            source_version: "rd457-current-directive-1".to_string(),
        })
        .expect("typed authoring snapshot");

        assert!(snapshot.diagnostics.iter().all(|row| {
            row.code != "E_PROJECT_BLOCK_UNSUPPORTED" && row.code != "E_SYMBOL_NOT_EXPORTED"
        }));
        assert!(snapshot.imports.iter().any(|row| {
            row.importer_path == "app/main.ddn"
                && row.alias == "힘"
                && row.source == "힘"
                && row.resolved_path == "lib/힘.ddn"
        }));
        assert!(snapshot.exports.iter().any(|row| {
            row.module_path == "lib/힘.ddn"
                && row.external_name == "중력"
                && row.internal_name == "중력"
        }));
    }

    #[cfg(not(feature = "beta-project-features"))]
    fn assert_alpha_model_authoring_refusal(source: local_project::VirtualProjectSource)
        -> ProjectAuthoringSnapshot {
        let before = local_project::virtual_project_source_sha256(&source).unwrap();
        let snapshot = authoring_snapshot(source.clone(), "d10-alpha-refusal");
        let error = diagnostic(&snapshot, "E_ALPHA_MODEL_PROJECT_UNSUPPORTED");
        assert_eq!(error.severity, "error");
        assert_eq!(local_project::virtual_project_source_sha256(&source).unwrap(), before);
        snapshot
    }

    #[test]
    fn w3_correction_valid_single_direct_and_alias_models_have_zero_diagnostics() {
        #[cfg(not(feature = "beta-project-features"))]
        {
            // D10: formal model linkage is beta-only. Keep the original
            // positive oracle below for beta and check explicit alpha refusal.
            assert_alpha_model_authoring_refusal(project(vec![
                ("뿌리.ddn", "root", &root("lesson.ddn")),
                ("lesson.ddn", "ddn_source", model_source()),
            ], "lesson.ddn"));
            for alias in ["방법", "비율"] {
                let entry = multifile_model_entry(&format!("({alias}=방법) 쓰임.\n"),
                    &format!("{alias}.정밀한방법"), "");
                assert_alpha_model_authoring_refusal(multifile_model_project(&entry, exact_method_module()));
            }
            return;
        }
        let single = authoring_snapshot(
            project(
                vec![
                    ("뿌리.ddn", "root", &root("lesson.ddn")),
                    ("lesson.ddn", "ddn_source", model_source()),
                ],
                "lesson.ddn",
            ),
            "w3-r1-valid-single",
        );
        assert!(single.diagnostics.is_empty(), "{:?}", single.diagnostics);

        for (case, alias) in [("direct", "방법"), ("alias", "비율")] {
            let entry = multifile_model_entry(
                &format!("({alias}=방법) 쓰임.\n"),
                &format!("{alias}.정밀한방법"),
                "",
            );
            let snapshot = authoring_snapshot(
                multifile_model_project(&entry, exact_method_module()),
                &format!("w3-r1-valid-{case}"),
            );
            assert!(
                snapshot.diagnostics.is_empty(),
                "{case}: {:?}",
                snapshot.diagnostics
            );
            let reference = snapshot
                .references
                .iter()
                .find(|reference| reference.name == format!("{alias}.정밀한방법"))
                .unwrap_or_else(|| panic!("{case}: imported recipe reference missing"));
            assert_eq!(reference.path, "app/main.ddn");
            assert_eq!(reference.resolution, "imported_qualified");
            assert!(reference.definition_id.is_some());
            assert!(reference.import_id.is_some());
        }
    }

    #[test]
    fn w3_correction_alias_whitespace_preserves_meaning_and_original_span() {
        #[cfg(not(feature = "beta-project-features"))]
        {
            for reference in ["비율.정밀한방법", "비율 \n    . \n    정밀한방법"] {
                let entry = multifile_model_entry("(비율=방법) 쓰임.\n", reference, "");
                assert_alpha_model_authoring_refusal(multifile_model_project(&entry, exact_method_module()));
            }
            return;
        }
        let compact_entry = multifile_model_entry(
            "(비율=방법) 쓰임.\n",
            "비율.정밀한방법",
            "",
        );
        let spaced_entry = multifile_model_entry(
            "(비율=방법) 쓰임.\n",
            "비율 \n    . \n    정밀한방법",
            "",
        );
        let compact = authoring_snapshot(
            multifile_model_project(&compact_entry, exact_method_module()),
            "w3-r1-alias-compact",
        );
        let spaced = authoring_snapshot(
            multifile_model_project(&spaced_entry, exact_method_module()),
            "w3-r1-alias-spaced",
        );
        assert!(compact.diagnostics.is_empty());
        assert!(spaced.diagnostics.is_empty(), "{:?}", spaced.diagnostics);
        let compact_ref = compact
            .references
            .iter()
            .find(|reference| reference.name == "비율.정밀한방법")
            .expect("compact imported reference");
        let spaced_ref = spaced
            .references
            .iter()
            .find(|reference| reference.name == "비율.정밀한방법")
            .expect("spaced imported reference");
        assert_eq!(spaced_ref.resolution, "imported_qualified");
        assert_eq!(spaced_ref.definition_id, compact_ref.definition_id);
        assert_eq!(
            &spaced_entry[spaced_ref.range.start..spaced_ref.range.end],
            "비율 \n    . \n    정밀한방법"
        );
    }

    #[test]
    fn w3_correction_real_top_level_violation_remains_file_qualified() {
        let entry = multifile_model_entry(
            "(비율=방법) 쓰임.\n",
            "비율.정밀한방법",
            "실제위반.\n",
        );
        let snapshot = authoring_snapshot(
            multifile_model_project(&entry, exact_method_module()),
            "w3-r1-real-top-level-error",
        );
        let error = diagnostic(&snapshot, "E_MODEL_TOP_LEVEL_CANDIDATE");
        assert_eq!(error.source_ref.as_deref(), Some("app/main.ddn"));
        let range = error.source_range.as_ref().expect("original source range");
        assert_eq!(&entry[range.start..range.end], "실제위반");
    }

    #[test]
    fn w3_correction_import_failures_keep_exact_codes_and_source_locations() {
        #[cfg(not(feature = "beta-project-features"))]
        {
            for (imports, reference) in [
                ("(비율=없는방법) 쓰임.\n", "비율.정밀한방법"),
                ("(비율=방법, 비율=방법) 쓰임.\n", "비율.정밀한방법"),
                ("(비율=방법) 쓰임.\n", "비율.없는방법"),
            ] {
                let entry = multifile_model_entry(imports, reference, "");
                assert_alpha_model_authoring_refusal(multifile_model_project(&entry, exact_method_module()));
            }
            return;
        }
        let missing_entry = multifile_model_entry(
            "(비율=없는방법) 쓰임.\n",
            "비율.정밀한방법",
            "",
        );
        let missing = authoring_snapshot(
            multifile_model_project(&missing_entry, exact_method_module()),
            "w3-r1-import-missing",
        );
        let missing_error = diagnostic(&missing, "E_MODULE_MISSING");
        assert_eq!(missing_error.source_ref.as_deref(), Some("app/main.ddn"));
        let missing_range = missing_error
            .source_range
            .as_ref()
            .expect("missing import source range");
        assert_eq!(
            &missing_entry[missing_range.start..missing_range.end],
            "비율"
        );

        let duplicate_entry = multifile_model_entry(
            "(비율=방법, 비율=방법) 쓰임.\n",
            "비율.정밀한방법",
            "",
        );
        let duplicate = authoring_snapshot(
            multifile_model_project(&duplicate_entry, exact_method_module()),
            "w3-r1-import-duplicate",
        );
        let duplicate_error = diagnostic(&duplicate, "E_IMPORT_ALIAS_DUPLICATE");
        assert_eq!(duplicate_error.source_ref.as_deref(), Some("app/main.ddn"));
        let duplicate_range = duplicate_error
            .source_range
            .as_ref()
            .expect("duplicate alias source range");
        assert_eq!(
            &duplicate_entry[duplicate_range.start..duplicate_range.end],
            "비율"
        );

        let missing_symbol_entry = multifile_model_entry(
            "(비율=방법) 쓰임.\n",
            "비율.없는방법",
            "",
        );
        let missing_symbol = authoring_snapshot(
            multifile_model_project(&missing_symbol_entry, exact_method_module()),
            "w3-r1-symbol-missing",
        );
        let symbol_error = diagnostic(&missing_symbol, "E_SYMBOL_NOT_EXPORTED");
        assert_eq!(symbol_error.source_ref.as_deref(), Some("app/main.ddn"));
        let symbol_range = symbol_error
            .source_range
            .as_ref()
            .expect("missing symbol source range");
        assert_eq!(
            &missing_symbol_entry[symbol_range.start..symbol_range.end],
            "비율.없는방법"
        );
    }

    #[test]
    fn w3_correction_stale_bad_entry_unrelated_error_and_failed_snapshot_fail_closed() {
        #[cfg(not(feature = "beta-project-features"))]
        {
            let entry = multifile_model_entry("(비율=방법) 쓰임.\n", "비율.정밀한방법", "");
            let source = multifile_model_project(&entry, exact_method_module());
            let snapshot = assert_alpha_model_authoring_refusal(source.clone());
            let stale = build_project_authoring_navigation(ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.into(), source,
                source_version: "d10-alpha-refusal".into(), expected_project_source_sha256: "0".repeat(64),
                expected_snapshot_sha256: snapshot.snapshot_sha256, path: "app/main.ddn".into(), byte_offset: 0,
            }, "definition").expect_err("stale request must still fail before navigation");
            assert_eq!(stale.code, "E_PROJECT_AUTHORING_STALE");
            return;
        }
        let entry = multifile_model_entry(
            "(비율=방법) 쓰임.\n",
            "비율.정밀한방법",
            "",
        );
        let clean_source = multifile_model_project(&entry, exact_method_module());
        let clean = authoring_snapshot(clean_source.clone(), "w3-r1-clean-before-failure");
        assert!(clean.diagnostics.is_empty());

        let reference = clean
            .references
            .iter()
            .find(|reference| reference.name == "비율.정밀한방법")
            .expect("qualified reference");
        let stale = build_project_authoring_navigation(
            ProjectAuthoringCursorRequest {
                schema: PROJECT_AUTHORING_CURSOR_REQUEST_SCHEMA.to_string(),
                source: clean_source.clone(),
                source_version: "w3-r1-clean-before-failure".to_string(),
                expected_project_source_sha256: "0".repeat(64),
                expected_snapshot_sha256: clean.snapshot_sha256.clone(),
                path: "app/main.ddn".to_string(),
                byte_offset: reference.range.start,
            },
            "definition",
        )
        .expect_err("stale authoring identity must fail closed");
        assert_eq!(stale.code, "E_PROJECT_AUTHORING_STALE");

        let mut bad_entry = clean_source.clone();
        bad_entry.entry_path = "app/missing.ddn".to_string();
        let bad_entry_error = build_project_authoring_snapshot(ProjectAuthoringSnapshotRequest {
            schema: PROJECT_AUTHORING_SNAPSHOT_REQUEST_SCHEMA.to_string(),
            source: bad_entry,
            source_version: "w3-r1-bad-entry".to_string(),
        })
        .expect_err("missing entry must fail closed");
        assert_eq!(bad_entry_error.code, "E_PROJECT_ENTRY_MISSING");
        assert_eq!(bad_entry_error.path.as_deref(), Some("app/missing.ddn"));

        let mut unrelated = clean_source.clone();
        unrelated.files.iter_mut().find(|file| file.role == "root").unwrap().utf8_text =
            "(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\"), (이름=방법, 머리=\"lib/method.ddn\", 원문=\"lib/method.ddn\"), (이름=무관, 머리=\"unused/bad.ddn\", 원문=\"unused/bad.ddn\")]) 얽음.\n".into();
        unrelated
            .files
            .push(local_project::VirtualProjectFileSource {
                path: "unused/bad.ddn".to_string(),
                role: "ddn_source".to_string(),
                utf8_text: "실제위반.\n나쁜모형 := 모형 {}.\n".to_string(),
            });
        let unrelated = authoring_snapshot(unrelated, "w3-r1-unrelated-error");
        let unrelated_error = diagnostic(&unrelated, "E_MODEL_TOP_LEVEL_CANDIDATE");
        assert_eq!(
            unrelated_error.source_ref.as_deref(),
            Some("unused/bad.ddn")
        );
        let unrelated_range = unrelated_error
            .source_range
            .as_ref()
            .expect("unrelated source range");
        assert_eq!(unrelated_range.start, 0);

        let failed_entry = multifile_model_entry(
            "(비율=방법) 쓰임.\n",
            "비율.정밀한방법",
            "실제위반.\n",
        );
        let failed = authoring_snapshot(
            multifile_model_project(&failed_entry, exact_method_module()),
            "w3-r1-failed-after-clean",
        );
        assert_ne!(failed.snapshot_sha256, clean.snapshot_sha256);
        assert!(failed
            .definitions
            .iter()
            .all(|definition| definition.name != "다중파일비례"));
        assert!(diagnostic(&failed, "E_MODEL_TOP_LEVEL_CANDIDATE")
            .source_range
            .is_some());
    }
}
