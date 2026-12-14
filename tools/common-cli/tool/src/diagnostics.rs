use crate::lsp::{
    byte_range_to_lsp_range, ByteRange, DocumentSnapshot, LspRange, PositionEncoding,
};
use crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY;
use crate::source_analysis::{analyze_source, SourceAnalysisRequest};
use std::fmt;

pub const SOURCE_PROFILE_V25: &str = "v25";
/// The editor checks open DDN text with the same shared analysis and profile
/// as `ddonilang 검사 <파일> --source-profile v1-core-v25`. It reports what that
/// analysis reports; an empty list is not a claim of further verification.
pub const ANALYSIS_PROFILE: &str = V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY;
pub const DIAGNOSTIC_SEVERITY_ERROR: u8 = 1;
pub const DIAGNOSTIC_SEVERITY_WARNING: u8 = 2;
pub const DIAGNOSTIC_SEVERITY_INFORMATION: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub severity: u8,
    pub message: String,
    pub range: LspRange,
}

/// A repair the shared analysis proposed for one diagnostic of this exact
/// document version. The editor only offers it; the user applies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticRepair {
    pub code: String,
    /// Range of the diagnostic this repair belongs to.
    pub diagnostic_range: LspRange,
    pub diagnostic_identity: String,
    pub proposal_identity: String,
    pub fix_id: &'static str,
    pub explanation: &'static str,
    /// The original-source bytes the edit replaces.
    pub byte_range: ByteRange,
    pub range: LspRange,
    pub expected_text: String,
    pub replacement_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticReport {
    pub document_version: i64,
    pub source_profile: &'static str,
    pub diagnostics: Vec<Diagnostic>,
    /// Shared analysis outcome (`ACCEPTED`/`REJECTED`/`UNSUPPORTED`), or
    /// `NOT_ANALYZED` for an opened surface the editor does not check.
    pub outcome: &'static str,
    /// Repairs proposed for `diagnostics`, in the same order.
    pub repairs: Vec<DiagnosticRepair>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticError {
    InvalidUtf8,
    InvalidRange(String),
}

impl fmt::Display for DiagnosticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 => f.write_str("문서 bytes가 UTF-8이 아닙니다"),
            Self::InvalidRange(error) => write!(f, "diagnostic range가 잘못되었습니다: {error}"),
        }
    }
}

impl std::error::Error for DiagnosticError {}

pub fn analyze_snapshot(
    snapshot: &DocumentSnapshot,
    encoding: PositionEncoding,
) -> Result<DiagnosticReport, DiagnosticError> {
    // Standalone documents are analyzed from the open buffer. Their URI is
    // transport identity, while the compiler expects a logical source name.
    let source_name = snapshot.uri.split(['?', '#']).next().unwrap_or_default()
        .rsplit('/').next().unwrap_or_default();
    let path = crate::local_project::normalize_project_path(source_name)
        .ok().filter(|name| !name.contains('/'))
        .unwrap_or_else(|| "document.ddn".to_owned());
    analyze_snapshot_using(snapshot, encoding, &path, ANALYSIS_PROFILE, analyze_source)
}

/// Consume this attempt's shared analysis with an explicitly supplied owner path
/// and supported source profile. The server must supply the checked registration
/// context in `analyze`; headers, URIs and a saved profile string are not authority.
/// This crate-private seam does not add an LSP method or accept serialized facts.
pub(crate) fn analyze_snapshot_using<F>(
    snapshot: &DocumentSnapshot,
    encoding: PositionEncoding,
    source_path: &str,
    source_profile_identity: &str,
    analyze: F,
) -> Result<DiagnosticReport, DiagnosticError>
where
    F: FnOnce(SourceAnalysisRequest) -> crate::source_analysis::SourceAnalysisSnapshot
        + std::panic::UnwindSafe,
{
    let source = snapshot.text().map_err(|_| DiagnosticError::InvalidUtf8)?;
    if snapshot.language_id != "ddn" {
        return Ok(DiagnosticReport {
            document_version: snapshot.version,
            source_profile: SOURCE_PROFILE_V25,
            diagnostics: Vec::new(),
            outcome: "NOT_ANALYZED",
            repairs: Vec::new(),
        });
    }
    let request = SourceAnalysisRequest {
        source_text: source.to_string(),
        path: source_path.to_string(),
        analysis_generation: u64::try_from(snapshot.version).unwrap_or(0),
        source_profile_identity: source_profile_identity.to_string(),
    };
    // A failure inside the shared analysis is reported on this exact version;
    // the previous version's diagnostics must not stay on screen as current.
    let Ok(analysis) = std::panic::catch_unwind(|| analyze(request)) else {
        return Ok(DiagnosticReport {
            document_version: snapshot.version,
            source_profile: SOURCE_PROFILE_V25,
            diagnostics: vec![Diagnostic {
                code: "E_LSP_ANALYSIS_FAILED".to_string(),
                severity: DIAGNOSTIC_SEVERITY_ERROR,
                message: "공통 분석기가 이 판을 분석하지 못했습니다. 오류가 없다는 뜻이 아닙니다."
                    .to_string(),
                range: diagnostic_range(source, 0, 0, encoding)?,
            }],
            outcome: "ANALYSIS_FAILED",
            repairs: Vec::new(),
        });
    };
    let generation = u64::try_from(snapshot.version).unwrap_or(0);
    let mut diagnostics = Vec::with_capacity(analysis.diagnostics.len());
    let mut repairs = Vec::new();
    for diagnostic in analysis.diagnostics {
        // LSP diagnostics require a range; leave source-wide errors unanchored in shared analysis.
        let Some(span) = &diagnostic.span else { continue };
        let range = diagnostic_range(source, span.start, span.end, encoding)?;
        if let (Some(identity), Some(proposal)) =
            (&diagnostic.diagnostic_identity, &diagnostic.repair_proposal)
        {
            // Offer only a proposal bound to this text and version whose
            // expected original bytes are still exactly there.
            let span = &proposal.original_source_span;
            let bound = proposal.diagnostic_identity == *identity
                && proposal.source_revision_identity == analysis.source_revision_identity
                && proposal.analysis_generation == generation
                && span.coordinate_space == "original-source"
                && span.encoding == "utf-8-byte"
                && span.half_open
                && source.get(span.start..span.end) == Some(proposal.expected_text.as_str());
            if bound {
                let byte_range = ByteRange { start: span.start, end: span.end };
                repairs.push(DiagnosticRepair {
                    code: diagnostic.code.clone(),
                    diagnostic_range: range,
                    diagnostic_identity: identity.clone(),
                    proposal_identity: proposal.proposal_identity.clone(),
                    fix_id: proposal.fix_id,
                    explanation: proposal.explanation,
                    byte_range,
                    range: byte_range_to_lsp_range(source, byte_range, encoding)
                        .map_err(|error| DiagnosticError::InvalidRange(error.to_string()))?,
                    expected_text: proposal.expected_text.clone(),
                    replacement_text: proposal.replacement_text.clone(),
                });
            }
        }
        diagnostics.push(Diagnostic {
            code: diagnostic.code,
            severity: match diagnostic.severity {
                "error" => DIAGNOSTIC_SEVERITY_ERROR,
                "warning" => DIAGNOSTIC_SEVERITY_WARNING,
                _ => DIAGNOSTIC_SEVERITY_INFORMATION,
            },
            message: diagnostic.message,
            range,
        });
    }

    sort_diagnostics(&mut diagnostics);
    repairs.sort_by(|left, right| {
        range_key(&left.diagnostic_range)
            .cmp(&range_key(&right.diagnostic_range))
            .then_with(|| left.code.cmp(&right.code))
    });
    Ok(DiagnosticReport {
        document_version: snapshot.version,
        source_profile: SOURCE_PROFILE_V25,
        diagnostics,
        outcome: analysis.outcome,
        repairs,
    })
}

/// An actual selected-document revision guard failed. This is not a parser
/// result and never creates registered authority or an automatic repair.
pub(crate) fn stale_registered_context_report(
    snapshot: &DocumentSnapshot,
    encoding: PositionEncoding,
) -> Result<DiagnosticReport, DiagnosticError> {
    let source = snapshot.text().map_err(|_| DiagnosticError::InvalidUtf8)?;
    Ok(DiagnosticReport {
        document_version: snapshot.version,
        source_profile: SOURCE_PROFILE_V25,
        diagnostics: vec![Diagnostic {
            code: "E_DDL_CONSUMER_STALE".to_string(),
            severity: DIAGNOSTIC_SEVERITY_ERROR,
            message: "선택한 등록 문맥과 열린 원본·소비 문서의 판본이 달라졌습니다. 등록 자료를 명시적으로 다시 선택하세요.".to_string(),
            range: diagnostic_range(source, 0, 0, encoding)?,
        }],
        outcome: "REJECTED",
        repairs: Vec::new(),
    })
}

fn diagnostic_range(
    source: &str,
    start: usize,
    end: usize,
    encoding: PositionEncoding,
) -> Result<LspRange, DiagnosticError> {
    let start = previous_char_boundary(source, start.min(source.len()));
    let end = next_char_boundary(source, end.min(source.len())).max(start);
    byte_range_to_lsp_range(source, ByteRange { start, end }, encoding)
        .map_err(|error| DiagnosticError::InvalidRange(error.to_string()))
}

fn previous_char_boundary(source: &str, mut offset: usize) -> usize {
    while offset > 0 && !source.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn next_char_boundary(source: &str, mut offset: usize) -> usize {
    while offset < source.len() && !source.is_char_boundary(offset) {
        offset += 1;
    }
    offset
}

pub fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|left, right| {
        range_key(&left.range)
            .cmp(&range_key(&right.range))
            .then_with(|| left.code.cmp(&right.code))
    });
}

fn range_key(range: &LspRange) -> (u32, u32, u32, u32) {
    (
        range.start.line,
        range.start.character,
        range.end.line,
        range.end.character,
    )
}
