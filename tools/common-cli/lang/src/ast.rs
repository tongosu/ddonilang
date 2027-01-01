// lang/src/ast.rs
use ddonirang_core::Fixed64;
use std::collections::HashMap;

use crate::delivery::MessageTransfer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}
impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
    pub fn merge(&self, other: &Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

pub type NodeId = u64;

/// Internal call node emitted only for the typed RD-446 suffix expression.
/// Its spelling is outside the source identifier grammar.
pub const SUBJECT_FILTER_FORM: &str = ":rd446-subject-filter";
pub const BINARY64_CONVERSION_FORM: &str = "@binary64-conversion";
pub const RATIONAL_CONVERSION_FORM: &str = "@rational-conversion";
pub const INTEGER_CONVERSION_FORM: &str = "@integer-conversion";
pub const EXACT_SQRT_FORM: &str = "@exact-square-root";
pub const PROGRESSION_RANGE_FORM: &str = ":rd618-progression-range";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceEpoch {
    PreV25,
    V25,
}

#[derive(Debug, Clone)]
pub struct CanonProgram {
    pub id: NodeId,
    pub source_epoch: SourceEpoch,
    pub items: Vec<TopLevelItem>,
    /// Imperative source-program statements. They deliberately remain outside
    /// callable definitions, so root `<-` never manufactures a callable or a
    /// DefinitionIdentity.
    pub root_stmts: Vec<Stmt>,
    pub origin: OriginMap,
}

/// DDL Wave 1 is a non-executable public-surface document.  It deliberately
/// stays separate from `CanonProgram`: a DDL projection has no runtime body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdlDocument {
    pub extension: DdlExtension,
    pub source_span: Span,
    pub sections: Vec<LanguageSection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdlExtension {
    Ddl,
    Olgim,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageSection {
    pub language_profile_identity: String,
    pub header_span: Span,
    pub content_span: Span,
    pub projection: ImmutablePublicValueProjection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImmutablePublicValueProjection {
    /// Stable registry-owned identity; localized spelling is never identity.
    pub definition_identity: String,
    pub type_identity: String,
    pub localized_name: String,
    pub localized_type: String,
    pub declaration_span: Span,
    pub omitted_payload: OmittedPayload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OmittedPayload {
    ValueInitializer,
}

/// Owner-adopted, compilation-local entry. This is not a persisted identity.
/// V1 fixes the R3 provider/profile to version 1, four empty axes, and the
/// unary-identity obligation. It never constitutes evidence for that obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StaticStructureContract { ExplicitUnaryIdentityV1, FixedCoordinateCompositionV1 }
impl StaticStructureContract {
    pub(crate) fn authored_surface(self) -> &'static str {
        match self {
            Self::ExplicitUnaryIdentityV1 => "항등법칙요구짜임",
            Self::FixedCoordinateCompositionV1 => "좌표합성가정짜임",
        }
    }
}
#[derive(Debug, Clone)]
pub(crate) struct StaticStructureBinding {
    pub(crate) contract: StaticStructureContract,
    pub(crate) domain: TypeRef,
    pub(crate) operation: SeedDef,
    pub(crate) domain_origin: Expr,
    pub(crate) operation_origin: Expr,
    pub(crate) coordinate: Option<StaticCoordinateBinding>,
}

#[derive(Debug, Clone)]
pub(crate) struct StaticCoordinateBinding {
    pub(crate) translation: SeedDef,
    pub(crate) composition: SeedDef,
    pub(crate) input: Expr,
}

pub(crate) const COORDINATE_GOAL_MEMBERS: [&str; 8] = [
    "비교회전성공", "비교가로성공", "비교세로성공", "합성회전성공",
    "합성가로성공", "합성세로성공", "합성반환성공", "적용합성법칙",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortPromise {
    Before,
    After,
    Invariant,
}

#[derive(Debug, Clone)]
pub struct OriginMap {
    pub has_work_end_request: bool,
    pub(crate) registered_public_sites: Vec<RegisteredPublicCallSite>,
    pub(crate) authored_call_name_spans: HashMap<NodeId,Span>,
    /// Original definition-name token locations, used only for diagnostics.
    pub(crate) authored_definition_name_spans: HashMap<NodeId, Span>,
    /// Compilation-local ArgBinding identities before canonical pin reordering.
    pub(crate) authored_argument_order: HashMap<NodeId,Vec<NodeId>>,
    /// Exact explicit label token per authored ArgBinding; source location only.
    /// Rebuilt by the common parser, never a saved identity or binding authority.
    pub(crate) authored_pin_label_spans: HashMap<NodeId,Span>,
    pub(crate) authored_particle_spans: HashMap<NodeId,Span>,
    pub(crate) shadowed_recovery_causes: Vec<Span>,
    pub(crate) authored_advice: Vec<(Span, &'static str, String)>,
    pub(crate) short_promises: std::collections::HashMap<NodeId, ShortPromise>,
    pub(crate) simultaneous: std::collections::HashSet<NodeId>,
    pub(crate) promise_old: std::collections::HashMap<NodeId, Vec<Expr>>,
    pub(crate) promise_answers: std::collections::HashSet<NodeId>,
    pub(crate) lexical_names: Option<crate::name_resolution::NameResolutionFacts>,
    /// 원문에 처음 나오는 없는 씨 이름과 안내. 실행 준비가 거부한다.
    /// 씨를 등록하는 길은 자기 검사를 따로 가진다.
    pub(crate) unknown_type_name: Option<(Span, String)>,
    /// RD706 source facts only; no mathematical owner, admission or proof.
    pub piecewise_definitions: HashMap<NodeId, PiecewiseDefinition>,
    pub file_path: String,
    pub source: String,
    /// Parsed top-level opaque Jjaim blocks, retained for consumer admission.
    /// These locations do not resolve mathematical structure or issue identity.
    pub authored_jjaim_blocks: Vec<Span>,
    /// Configuration statements are excluded from execution, but remain source
    /// inputs when the user asks for reparseable canonical text.
    pub authored_metadata_blocks: Vec<Span>,
    /// 정의에 붙은 도움말. 다시 읽을 글에만 남고 실행의 재료에는 들지 않는다.
    pub definition_help: HashMap<NodeId, crate::help_block::HelpBlock>,
    /// Canonical presentation of a checked RD-512 island, separate from
    /// the executable observation statements it lowers to.
    pub(crate) checked_structure_source: Option<String>,
    pub node_spans: HashMap<NodeId, Span>,
    /// Compiler-local cache rebuilt from verified registration rows. NodeId
    /// locates a binder; it never issues the registered ParamPinIdentity.
    pub registered_sum_pin_order:Option<std::collections::BTreeMap<NodeId,[u8;32]>>,
    /// Exact definition candidates admitted by the authored registered
    /// surface. This is private compilation provenance, not a public identity.
    pub registered_call_candidates: HashMap<NodeId, Vec<NodeId>>,
    /// Authored definition candidates after shared call-name resolution. IDs
    /// only locate declarations in this AST; they are not semantic identities
    /// or a successful type/overload judgment. Builtins have no entry.
    pub authored_call_candidates: HashMap<NodeId, Vec<NodeId>>,
    /// Registered J1 alternative for a surface also declared by this source.
    /// This is a candidate, not a decision to bypass authored pins.
    pub j1_basic_overload_targets: HashMap<NodeId, &'static str>,
    pub(crate) static_structure_calls: HashMap<NodeId, StaticStructureBinding>,
    pub(crate) static_algebra_calls: HashMap<NodeId, StaticAlgebraBinding>,
    /// Private compilation provenance rebuilt from the explicit builtin DDL
    /// context. Not a saved wire, Bool proof or execution admission.
    pub(crate) logic_callable_calls:HashMap<NodeId,crate::parser::logic_callable::LogicCallBinding>,
    /// Compilation-local exact RD-656 conversion binding; not a saved wire.
    pub bytes_calls: HashMap<NodeId, crate::bytes::BytesConversion>,
    /// Private source-owned VC17 named-call admission, not a saved identity.
    pub vc17_named_calls: HashMap<NodeId, crate::stdlib::vc17::Definition>,
    /// Source occurrences owned by actual atom-value AST nodes. A lexer hash
    /// token used as a tag/type/profile/selector is not automatically a value.
    /// Compilation provenance only; this is not registration admission.
    pub atom_value_occurrences: HashMap<NodeId, AtomValueOccurrence>,
    /// M02 accepted definition/pin binding. Command-only, with no result type.
    pub retirement_commands: HashMap<NodeId, RetirementCommandBinding>,
    /// R1.1 accepted postfix receiver, compilation-local only.
    pub subject_reference_calls: HashMap<NodeId, SubjectReferenceCallBinding>,
    /// Approved B1 definition/pin admission. Compilation provenance only;
    /// this is not an input event or a persisted authority.
    pub manipulation_phase_calls: HashMap<NodeId, ManipulationPhaseCallBinding>,
}

/// Conditions remain propositions-in-source, never left-associated Bool comparisons.
#[derive(Debug, Clone)]
pub enum PiecewiseCondition {
    ExplicitEmpty(Span),
    Relations { terms: Vec<Expr>, relations: Vec<String> },
    And(Box<PiecewiseCondition>, Box<PiecewiseCondition>),
    Or(Box<PiecewiseCondition>, Box<PiecewiseCondition>),
    Not(Box<PiecewiseCondition>),
}
#[derive(Debug, Clone)]
pub struct PiecewiseRow { pub value: Expr, pub condition: PiecewiseCondition }
#[derive(Debug, Clone)]
pub struct PiecewiseDefinition {
    pub domain: PiecewiseCondition,
    pub rows: Vec<PiecewiseRow>,
    pub span: Span,
    pub(crate) source_declaration: String,
}

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ManipulationPhaseCallBinding {pub definition:&'static str,pub ordinal_pin:&'static str}

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct SubjectReferenceCallBinding {pub definition:&'static str,pub receiver_pin:&'static str}

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct RetirementCommandBinding {pub definition:&'static str,pub target_pin:&'static str}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtomValueOccurrence {
    pub span: Span,
    pub label: String,
    pub role:AtomValueRole,
}
/// Compilation provenance only. Standard policy roles are supplied after
/// resolving the actual standard callable and its owned parameter position.
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum AtomValueRole {LocalValue,StandardBogaeSide{selector:&'static str},StandardSpaceProjectionR1,StandardRoundingModeR1}

#[derive(Debug, Clone)]
pub enum TopLevelItem {
    SeedDef(SeedDef),
}

#[derive(Debug, Clone)]
pub struct SeedDef {
    /// RD-073 static type binders, separate from runtime input pins.
    /// Parsing this syntax does not issue a resolved type application.
    pub type_params: Vec<TypeParamDef>,
    /// Source declarations for the approved conditional proof surface.
    /// These are syntax facts, never issued semantic identities or evidence.
    pub proof_header: Option<ProofHeader>,
    /// RD-439 source contract. The binder ID is local to this definition.
    pub recursion_contract: Option<RecursionContract>,
    pub id: NodeId,
    pub span: Span,
    pub canonical_name: String,
    /// Explicit lexical alternates registered by `name{alternate~...}`.
    ///
    /// These spellings preserve this definition's identity. They are not
    /// separate definitions and are never inferred from natural-language
    /// knowledge.
    pub alternate_forms: Vec<String>,
    pub seed_kind: SeedKind,
    pub params: Vec<ParamPin>,
    /// The explicitly pinned result type for the RD-406 named, single-
    /// expression callable surface. `None` keeps the established seed forms
    /// unchanged.
    pub result_type: Option<TypeRef>,
    pub body: Option<Body>,
    pub modifiers: Vec<Modifier>,
}

#[derive(Debug, Clone)]
pub struct TypeParamDef {
    pub id: NodeId,
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct RecursionContract {
    pub criterion_pin: NodeId,
    pub criterion_name: String,
    pub span: Span,
    pub decrease: RecursionDecrease,
}

#[derive(Debug, Clone)]
pub enum RecursionDecrease {
    StructuralChild,
    WellFounded { relation: Option<String> },
}

#[derive(Debug, Clone)]
pub struct ProofHeader {
    pub propositions: Vec<(String, Span)>,
    pub evidence_bindings: Vec<ProofEvidenceBinding>,
}

#[derive(Debug, Clone)]
pub struct ProofEvidenceBinding {
    pub public_pin: String,
    pub local_name: String,
    pub span: Span,
}

impl SeedDef {
    /// RD714 first Korean convention: a source-owned finite expansion, not
    /// a guessed suffix lookup or a newly issued definition identity.
    /// RD-714: the braces supply stems, never complete call forms.
    pub fn rd714_first_call_forms(&self) -> Vec<String> {
        if !matches!(self.seed_kind, SeedKind::Semssi | SeedKind::Umjikssi | SeedKind::ValueFunc) {
            return Vec::new();
        }
        self.call_forms_ending("기")
    }

    /// 연구82 §3: the registered endings of this edition. The parser reads the same list.
    pub const CALL_TAILS: [&'static str; 4] = ["기", "고", "면", "면서"];

    /// 연구82 §3-1: a name ending in `다` drops it; any other name takes one `하` unless it already ends in it.
    pub(crate) fn rd714_call_base(name: &str) -> String {
        match name.strip_suffix('다').filter(|base| !base.is_empty()) {
            Some(base) => base.to_string(),
            None if name.ends_with('하') || name.ends_with('다') => name.to_string(),
            None => format!("{name}하"),
        }
    }

    pub fn rd714_generated_forms(name: &str) -> Vec<String> {
        vec![format!("{}기", Self::rd714_call_base(name))]
    }

    /// 연구82 §3-1·2: the base of the name and every explicit stem take the ending as written.
    fn call_forms_ending(&self, tail: &str) -> Vec<String> {
        let mut forms = vec![format!("{}{tail}", Self::rd714_call_base(&self.canonical_name))];
        for stem in &self.alternate_forms {
            let form = format!("{stem}{tail}");
            if !forms.contains(&form) { forms.push(form); }
        }
        forms
    }

    /// The registered spelling to offer when `spelling` put an ending straight on the name (`두배고`, `돕다고`).
    pub fn registered_form_for(&self, spelling: &str) -> Option<String> {
        let tail = spelling.strip_prefix(self.canonical_name.as_str())?;
        Self::CALL_TAILS.contains(&tail).then(|| format!("{}{tail}", Self::rd714_call_base(&self.canonical_name)))
    }

    /// Authored top-level setup relocated by the parser into the tick seed.
    /// Ordinary callable-local declarations retain their own scope.
    pub fn is_relocated_top_level_setup(&self, statement: &Stmt) -> bool {
        if !matches!(self.seed_kind, SeedKind::Umjikssi)
            || !matches!(self.canonical_name.as_str(), "매마디" | "매틱") {
            return false;
        }
        let Some(body) = &self.body else { return false; };
        let Stmt::DeclBlock { span, .. } = statement else { return false; };
        let synthetic = self.span == body.span
            && body.stmts.iter().all(|stmt| matches!(stmt, Stmt::DeclBlock { .. }));
        synthetic || span.start < self.span.start || span.end > self.span.end
    }

    /// RD-714의 `하기` 꼴은 등록된 철자 그대로 연결한다.
    /// 바꾸기 전의 원문을 보는 쪽만 쓴다. 부르는 꼴을 스스로 적은 정의에는 없다.
    pub fn hagi_call_form(&self) -> Option<String> {
        if matches!(self.seed_kind, SeedKind::Schema(_)) || !self.alternate_forms.is_empty() {
            return None;
        }
        self.rd714_first_call_forms().into_iter().find(|form| form.ends_with("하기"))
    }

    /// Exact source spellings admitted for calls.
    ///
    /// Only the registered first ending is added to explicit stems.
    pub fn callable_surface_names(&self) -> Vec<String> {
        if matches!(self.seed_kind, SeedKind::Schema(_)) {
            return Vec::new();
        }
        let mut surfaces = vec![self.canonical_name.clone()];
        if !matches!(self.seed_kind, SeedKind::Semssi | SeedKind::Umjikssi | SeedKind::ValueFunc) {
            return surfaces;
        }
        for tail in Self::CALL_TAILS {
            for form in self.call_forms_ending(tail) {
                if !surfaces.contains(&form) { surfaces.push(form); }
            }
        }
        surfaces
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedKind {
    Imeumssi,
    Umjikssi,
    ValueFunc,
    Gallaessi,
    Relationssi,
    Sam,
    Heureumssi,
    Ieumssi,
    Semssi,
    /// RD-346/350: schema-only structural Product definition, not a callable.
    Product,
    /// VC04 exact R4: resolved declaration category, never inferred from a
    /// user-visible TypeRef spelling or from a callable body.
    Schema(SchemaCategory),
    Named(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaCategory {
    Subject,
    NominalValue,
}

impl SeedKind {
    pub fn is_schema(&self) -> bool {
        matches!(self, Self::Product | Self::Schema(_))
    }
}

#[derive(Debug, Clone)]
pub struct ParamPin {
    pub id: NodeId,
    pub span: Span,
    pub pin_name: String,
    /// Authored ordinary public-pin/local-binder pair. Distinct local names
    /// require consumer support and are rejected at the parser boundary.
    pub explicit_local_name: Option<String>,
    pub type_ref: TypeRef,
    pub default_value: Option<Expr>,
    pub optional: bool,
    pub josa_list: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeRef {
    /// Unresolved result goal for the closed two-branch card surface.
    CardCallEquality { left: ExplicitGoalCall, right: ExplicitGoalCall },
    /// Unresolved static Q equality syntax. Not a runtime Bool or evidence.
    AlgebraEquality { left: AlgebraTermSyntax, right: AlgebraTermSyntax },
    /// Explicit source-owned nonzero assumption; never a runtime Bool.
    AlgebraNonzero { term: AlgebraTermSyntax },
    /// Owner-adopted R3 proof goal syntax. These spellings are unresolved;
    /// only the structure resolver can supply the owned law identity.
    StructureLaw { structure: String, member: String },
    /// RD-309 proposition expression, distinct from an ordinary tuple type.
    PropositionConjunction(Vec<TypeRef>),
    /// Approved positional Tuple source type; existing type03 identity.
    Tuple(Vec<TypeRef>),
    /// RD-386·510: 씨 정체에는 원소씨와 정적인 순서 있는 모양이 들어간다.
    Tensor { element: Box<TypeRef>, shape: Vec<u64> },
    Named(String),
    Applied {
        name: String,
        args: Vec<TypeRef>,
    },
    Function {
        params: Vec<TypeRef>,
        result: Box<TypeRef>,
    },
    Infer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplicitGoalCall {
    pub name: String,
    pub pin: String,
    pub argument: String,
    pub span: Span,
    pub pin_span: Span,
    pub argument_span: Span,
}

impl ExplicitGoalCall {
    pub fn source_text(&self) -> String {
        format!("(({}={}) {})", self.pin, self.argument, self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlgebraTermSyntax {
    pub span: Span,
    pub kind: AlgebraTermKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlgebraTermKind {
    Integer(i64),
    Name(String),
    Add(Box<AlgebraTermSyntax>, Box<AlgebraTermSyntax>),
    Subtract(Box<AlgebraTermSyntax>, Box<AlgebraTermSyntax>),
    Multiply(Box<AlgebraTermSyntax>, Box<AlgebraTermSyntax>),
    DivideByInteger(Box<AlgebraTermSyntax>, i64),
    RationalDivide(Box<AlgebraTermSyntax>, Box<AlgebraTermSyntax>),
}

impl AlgebraTermSyntax {
    pub fn source_text(&self) -> String {
        match &self.kind {
            AlgebraTermKind::Integer(n) => n.to_string(),
            AlgebraTermKind::Name(name) => name.clone(),
            AlgebraTermKind::Add(a,b) => format!("({} + {})",a.source_text(),b.source_text()),
            AlgebraTermKind::Subtract(a,b) => format!("({} - {})",a.source_text(),b.source_text()),
            AlgebraTermKind::Multiply(a,b) => format!("({} * {})",a.source_text(),b.source_text()),
            AlgebraTermKind::DivideByInteger(a,b) => format!("({} / {b})",a.source_text()),
            AlgebraTermKind::RationalDivide(a,b) => format!("({} / {})",a.source_text(),b.source_text()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Body {
    pub id: NodeId,
    pub span: Span,
    pub stmts: Vec<Stmt>,
}

/// RD-347/348: a schema branch is not a field or a runtime statement.
#[derive(Debug, Clone)]
pub struct SumBranchDecl {
    pub id: NodeId,
    pub span: Span,
    pub name: String,
    pub payload: Vec<SumBranchPayload>,
}

#[derive(Debug, Clone)]
pub struct SumBranchPayload {
    pub binder: String,
    pub binder_span: Span,
    pub type_ref: TypeRef,
}

/// A pattern selects an owned pin, but creates a separate arm-local binder.
/// The node identity is not the branch's ParamPinIdentity or source ordinal.
#[derive(Debug, Clone)]
pub struct SumPatternBinder {
    pub id: NodeId,
    pub span: Span,
    pub pin: String,
    /// Checked compiler projection only; not a serialized source/value tag.
    pub registered_pin_identity:Option<[u8;32]>,
}

#[derive(Debug, Clone)]
pub struct SumPayloadArgument {
    pub pin: String,
    pub span: Span,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub struct SumMatchArm {
    /// Set only by the parser when it recognizes the local recovery schema.
    pub(crate) recovery_pattern: bool,
    pub id: NodeId,
    pub span: Span,
    pub owner: String,
    pub applied_owner: Option<TypeRef>,
    pub branch: String,
    pub binder: Vec<SumPatternBinder>,
    pub body: Body,
}

impl SumMatchArm {
    pub fn is_recovery_pattern(&self) -> bool { self.recovery_pattern }
}

/// `(<이름>: <식>, ...) 보임.`이 선언한 공개 관찰 필드.
///
/// 순서는 곧 사용자 계약이므로 map으로 바꾸지 않는다. `name_span`은
/// 작성 도구가 순번 기반 ID 없이 DDN 이름 자체를 가리키는 데 사용한다.
#[derive(Debug, Clone)]
pub struct PublicObservationField {
    pub id: NodeId,
    pub span: Span,
    pub name: String,
    pub name_span: Span,
    pub value: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaBlockKind {
    Setting,
    Bogae,
    Seulgi,
    /// view-only 연출 블록 (Manim식 보개마당). state_hash 제외.
    /// entries[0] = { } 안의 원본 텍스트 그대로(opaque).
    BogeaMadang,
    /// AGE5 짜임 블록 최소 수용용 opaque 블록.
    /// entries[0] = { } 안의 원본 텍스트 그대로(opaque).
    Jjaim,
}

#[derive(Debug, Clone)]
pub struct ReactionRegistration {
    pub alert_type: String,
    pub payload: ParamPin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleUnitKind { Pan, Madang }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TryMode {
    Probe,
    Recovery { cause_span: Option<Span> },
}

/// Start of the names that hold the sources of a several-axis loop. `#` cannot
/// be part of a written name, so no source text collides with them.
pub const JOINED_AXIS_SOURCE: &str = "축#";

#[derive(Debug, Clone)]
pub enum Stmt {
    /// Existing compatibility-epoch unit declaration. It is not a callable.
    LifecycleBlock {
        id: NodeId, span: Span, mood: Mood,
        name: Option<String>, kind: LifecycleUnitKind, body: Body,
    },
    /// RD-294 one-way relation, not a direct assignment spelling. Runtime
    /// settles a graph of these declarations atomically with the world.
    DerivedBinding {
        id: NodeId,
        span: Span,
        mood: Mood,
        name: String,
        value: Expr,
    },
    SumDefinition {
        id: NodeId,
        span: Span,
        mood: Mood,
        name: String,
        branches: Vec<SumBranchDecl>,
    },
    SumMatch {
        id: NodeId,
        span: Span,
        mood: Mood,
        subject: Expr,
        arms: Vec<SumMatchArm>,
        default_body: Option<Body>,
    },
    DeclBlock {
        id: NodeId,
        span: Span,
        mood: Mood,
        kind: DeclKind,
        items: Vec<DeclItem>,
    },
    Definition {
        id: NodeId,
        span: Span,
        mood: Mood,
        name: String,
        type_ref: TypeRef,
        value: Expr,
        /// RD-445 owned named provider; never inferred from a thunk's body.
        reaction: Option<ReactionRegistration>,
    },
    Mutate {
        id: NodeId,
        span: Span,
        mood: Mood,
        target: Expr,
        value: Expr,
        deferred: bool,
        deferred_span: Option<Span>,
        keep_on_failure: Option<Span>,
        right_arrow: bool,
    },
    /// A produced value written to an already-addressed writable place.
    /// This is deliberately not a reverse spelling of `Mutate`: `producer ->
    /// destination` preserves the producer/result role through canon and runtime.
    ResultFlow {
        id: NodeId,
        span: Span,
        mood: Mood,
        producer: Expr,
        destination: Expr,
    },
    Expr {
        id: NodeId,
        span: Span,
        mood: Mood,
        expr: Expr,
    },
    Receive {
        id: NodeId,
        span: Span,
        mood: Mood,
        /// Exact W1-C1 sender identity predicate. None means ANY_SENDER.
        sender: Option<Expr>,
        kind: Option<String>,
        binding: Option<String>,
        /// Present only for the exact `(이름:형)를 받으면` surface. This is
        /// a payload type predicate, not a historical alert-kind alias.
        payload_type: Option<String>,
        condition: Option<Expr>,
        body: Body,
    },
    Send {
        id: NodeId,
        span: Span,
        mood: Mood,
        transfer: MessageTransfer,
        sender: Option<Expr>,
        payload: Expr,
        receiver: Expr,
    },
    Show {
        id: NodeId,
        span: Span,
        mood: Mood,
        expr: Expr,
    },
    Inspect {
        id: NodeId,
        span: Span,
        mood: Mood,
        expr: Expr,
    },
    PublicObservation {
        id: NodeId,
        span: Span,
        mood: Mood,
        fields: Vec<PublicObservationField>,
    },
    MetaBlock {
        id: NodeId,
        span: Span,
        mood: Mood,
        kind: MetaBlockKind,
        entries: Vec<String>,
    },
    Pragma {
        id: NodeId,
        span: Span,
        name: String,
        args: String,
    },
    Finish {
        id: NodeId,
        span: Span,
        mood: Mood,
    },
    Return {
        id: NodeId,
        span: Span,
        mood: Mood,
        value: Expr,
    },
    If {
        id: NodeId,
        span: Span,
        mood: Mood,
        condition: Expr,
        then_body: Body,
        else_body: Option<Body>,
        // The else body contains one source-level continuation, without braces.
        else_is_chain: bool,
    },
    Try {
        id: NodeId,
        span: Span,
        mood: Mood,
        action: Expr,
        mode: TryMode,
        body: Body,
    },
    Choose {
        id: NodeId,
        span: Span,
        mood: Mood,
        branches: Vec<ChooseBranch>,
        else_body: Body,
    },
    Repeat {
        id: NodeId,
        span: Span,
        mood: Mood,
        body: Body,
    },
    While {
        id: NodeId,
        span: Span,
        mood: Mood,
        condition: Expr,
        body: Body,
    },
    ForEach {
        id: NodeId,
        span: Span,
        mood: Mood,
        item: String,
        item_type: Option<TypeRef>,
        iterable: Expr,
        body: Body,
    },
    Quantifier {
        id: NodeId,
        span: Span,
        mood: Mood,
        kind: QuantifierKind,
        variable: String,
        domain: TypeRef,
        body: Body,
    },
    Break {
        id: NodeId,
        span: Span,
        mood: Mood,
    },
    ContinueLoop {
        id: NodeId,
        span: Span,
        mood: Mood,
    },
    Contract {
        id: NodeId,
        span: Span,
        mood: Mood,
        kind: ContractKind,
        mode: ContractMode,
        condition: Expr,
        then_body: Option<Body>,
        else_body: Body,
    },
    Guard {
        id: NodeId,
        span: Span,
        mood: Mood,
        condition: Expr,
        body: Body,
    },
    /// RD-713 source scope. Execution uses the surrounding commit boundary.
    RequiredBlock { id: NodeId, span: Span, mood: Mood, body: Body, single: bool, recovery: Option<Body> },
    BeatBlock {
        id: NodeId,
        span: Span,
        mood: Mood,
        body: Body,
    },
    Hook {
        id: NodeId,
        span: Span,
        mood: Mood,
        kind: HookKind,
        body: Body,
    },
    HookWhenBecomes {
        id: NodeId,
        span: Span,
        mood: Mood,
        condition: Expr,
        body: Body,
    },
    HookWhile {
        id: NodeId,
        span: Span,
        mood: Mood,
        condition: Expr,
        body: Body,
    },
}

impl Stmt {
    /// Identifier assigned by the admitted AST, including synthetic statements.
    pub fn id(&self) -> NodeId {
        match self {
            Self::LifecycleBlock { id, .. }
            | Self::DerivedBinding { id, .. }
            | Self::SumDefinition { id, .. }
            | Self::SumMatch { id, .. }
            | Self::DeclBlock { id, .. }
            | Self::Definition { id, .. }
            | Self::Mutate { id, .. }
            | Self::ResultFlow { id, .. }
            | Self::Expr { id, .. }
            | Self::Receive { id, .. }
            | Self::Send { id, .. }
            | Self::Show { id, .. }
            | Self::Inspect { id, .. }
            | Self::PublicObservation { id, .. }
            | Self::MetaBlock { id, .. }
            | Self::Pragma { id, .. }
            | Self::Finish { id, .. }
            | Self::Return { id, .. }
            | Self::If { id, .. }
            | Self::Try { id, .. }
            | Self::Choose { id, .. }
            | Self::Repeat { id, .. }
            | Self::While { id, .. }
            | Self::ForEach { id, .. }
            | Self::Quantifier { id, .. }
            | Self::Break { id, .. }
            | Self::ContinueLoop { id, .. }
            | Self::Contract { id, .. }
            | Self::Guard { id, .. }
            | Self::RequiredBlock { id, .. }
            | Self::BeatBlock { id, .. }
            | Self::Hook { id, .. }
            | Self::HookWhenBecomes { id, .. }
            | Self::HookWhile { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclKind {
    Gureut,
    Butbak,
}

#[derive(Debug, Clone)]
pub struct DeclItem {
    pub id: NodeId,
    pub span: Span,
    pub name: String,
    pub kind: DeclKind,
    pub type_ref: TypeRef,
    pub value: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub id: NodeId,
    pub span: Span,
    pub kind: ExprKind,
    /// Compilation-local source evidence, not a runtime value or saved type.
    /// In particular `1` and `1.0` must not be distinguished by Fixed64 bits.
    pub numeric_literal_source: Option<NumericLiteralSource>,
    pub(crate) source_unary_minus: bool,
    pub required_call: bool,
    /// Original grouping delimiters for source presentation only. Runtime and
    /// diagnostic node spans keep their established bounds. Not serialized.
    pub(crate) source_group_span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericLiteralSource {
    raw: String,
    decimal: bool,
}

impl NumericLiteralSource {
    /// Only the numeric token producer calls this constructor. An evaluated
    /// value must never be converted back into literal source evidence.
    pub(crate) fn from_token(raw: &str, decimal: bool) -> Self {
        Self { raw: raw.to_owned(), decimal }
    }

    pub fn raw(&self) -> &str { &self.raw }
    pub fn is_decimal(&self) -> bool { self.decimal }

    /// Owner-approved expectation-free literal policy. Expected rational
    /// admission and operator resolution are separate compilation steps.
    pub fn default_type(&self) -> TypeRef {
        TypeRef::Named(if self.decimal { "셈수" } else { "바른수" }.into())
    }
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    MathematicalSet(crate::mathematical_set::MathematicalSet),
    /// RD-510: 원소씨와 모양은 실행 값이 아닌 정적 인자다.
    Tensor(TensorProviderExpr),
    /// RD-388: one authored bracket group; never flattened into A[i][j].
    MultiAxisSelection(MultiAxisSelection),
    Literal(Literal),
    Var(String),
    FieldAccess {
        target: Box<Expr>,
        field: String,
        /// `A.B`에서 마지막 `B`의 정확한 UTF-8 byte 범위.
        field_span: Span,
    },
    /// RD-377: only the current anonymous-function RHS produces this node.
    /// The final result expression is distinct from ordinary Body statements.
    FunctionBlock { statements: Body, result: Box<Expr> },
    SeedLiteral {
        param: String,
        body: Box<Expr>,
    },
    Call {
        args: Vec<ArgBinding>,
        func: String,
    },
    /// RD-348/357: exact owned branch, not field access or indexed selection.
    SumBranchValue {
        owner: String,
        applied_owner: Option<TypeRef>,
        branch: String,
        payload: Vec<SumPayloadArgument>,
    },
    /// RD-601 reuses the named-pin shell but preserves construction as a
    /// distinct typed category. The schema owner is resolved before execution.
    ProductConstruction {
        owner: String,
        definition: NodeId,
        /// None is the existing structural Product. VC04's actual parsed
        /// schema category must survive canon; spelling is not authority.
        category: Option<SchemaCategory>,
        fields: Vec<ArgBinding>,
    },
    /// `차림[...]` is a source-level collection constructor, not a call or
    /// postfix selection.  Its elements retain their authored order.
    CollectionConstructor {
        elements: Vec<Expr>,
    },
    /// RD-090: positional pack, distinct from homogeneous collections and records.
    TupleConstructor {
        elements: Vec<Expr>,
    },
    /// An indexed writable place. This is only valid as `Stmt::Mutate`'s
    /// target and is deliberately distinct from postfix selection values.
    SelectionPlace {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Infix {
        left: Box<Expr>,
        op: String,
        right: Box<Expr>,
    },
    Suffix {
        value: Box<Expr>,
        at: AtSuffix,
    },
    Thunk(Body),
    /// 연구92: `(조건)이면 값식1 아니면 값식2`. Only the chosen side is evaluated.
    Choice {
        condition: Box<Expr>,
        then_value: Box<Expr>,
        else_value: Box<Expr>,
    },
    Eval {
        thunk: Box<Expr>,
        mode: ThunkEvalMode,
    },
    Pipe {
        stages: Vec<Expr>,
    },
    FlowValue,
    Pack {
        fields: Vec<(String, Expr)>,
    },
    Assertion(Assertion),
    StateMachine(StateMachine),
    StateMachineSpec(crate::state_machine_spec::StateMachineSpec),
    Formula(Formula),
    Template(Template),
    TemplateRender {
        template: Template,
        inject: Vec<(String, Expr)>,
    },
    FormulaEval {
        formula: Formula,
        inject: Vec<(String, Expr)>,
    },
    Nuance {
        level: String,
        expr: Box<Expr>,
    },
}

#[derive(Debug, Clone)]
pub struct MultiAxisSelection {
    pub target: Box<Expr>,
    pub selectors: Vec<TensorAxisSelector>,
    /// SelectionPlace role, set only by assignment/result-flow parsing.
    pub writable: bool,
}

#[derive(Debug, Clone)]
pub enum TensorAxisSelector {
    Index(Box<Expr>),
    Range { start: u64, end: u64 },
    Full,
}

impl MultiAxisSelection {
    pub fn children(&self) -> impl Iterator<Item = &Expr> {
        std::iter::once(self.target.as_ref()).chain(self.selectors.iter().filter_map(|s| match s {
            TensorAxisSelector::Index(e) => Some(e.as_ref()), _ => None,
        }))
    }
    pub fn children_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        std::iter::once(self.target.as_mut()).chain(self.selectors.iter_mut().filter_map(|s| match s {
            TensorAxisSelector::Index(e) => Some(e.as_mut()), _ => None,
        }))
    }
}

#[derive(Debug, Clone)]
pub enum TensorProviderExpr {
    FromCollection {
        input: Box<Expr>,
        element_type: TypeRef,
        shape: Vec<u64>,
    },
    ToCollection { input: Box<Expr> },
}

impl TensorProviderExpr {
    pub fn input(&self) -> &Expr {
        match self {
            Self::FromCollection { input, .. } | Self::ToCollection { input } => input,
        }
    }
    pub fn input_mut(&mut self) -> &mut Expr {
        match self {
            Self::FromCollection { input, .. } | Self::ToCollection { input } => input,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ArgBinding {
    pub id: NodeId,
    pub span: Span,
    pub expr: Expr,
    pub josa: Option<String>,
    pub resolved_pin: Option<String>,
    pub binding_reason: BindingReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtSuffix {
    Unit(String),
    Asset(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindingReason {
    Dictionary,
    Positional,
    UserFixed,
    FlowInjected,
    ContextItemInjected,
    Ambiguous { candidates: Vec<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThunkEvalMode {
    Value,
    Bool,
    Not,
    Do,
    Pipe,
}

#[derive(Debug, Clone)]
pub struct ChooseBranch {
    pub condition: Expr,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractKind {
    Pre,
    Post,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractMode {
    Abort,
    Alert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantifierKind {
    ForAll,
    Exists,
    ExistsUnique,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKind {
    Start,
    End,
    EveryMadi,
    EveryNMadi(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mood {
    Declarative,
    Imperative,
    Suggestive,
    Interrogative,
    Exclamative,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    Int(i64),
    Binary64 {
        spelling: String,
        value: ddonirang_core::binary64::Binary64Value,
    },
    Fixed64(Fixed64),
    ExactDecimal {
        spelling: String,
        value: std::sync::Arc<ddonirang_core::saved_rational::NormalizedRationalValueV1>,
    },
    ExactInteger {
        spelling: String,
        value: std::sync::Arc<ddonirang_core::saved_rational::NormalizedRationalValueV1>,
    },
    String(String),
    Bytes(ddonirang_core::bytes::ByteSequence),
    Bool(bool),
    Atom(String),
    Regex(RegexLiteral),
    Resource(String),
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexLiteral {
    pub pattern: String,
    pub flags: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub raw: String,
    pub parts: Vec<TemplatePart>,
    pub tag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormulaDialect {
    Ascii,
    Ascii1,
    Latex,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    pub raw: String,
    pub dialect: FormulaDialect,
    pub explicit_tag: bool,
}

impl Formula {
    pub fn is_degree(&self) -> bool {
        !self.explicit_tag && matches!(&self.dialect, FormulaDialect::Other(tag) if tag == "ddn-degree-v1")
    }

    pub fn degree_trig_advice(&self) -> Option<String> {
        if self.explicit_tag || self.dialect != FormulaDialect::Ascii { return None; }
        let (name, tail) = self.raw.split_once("((")?;
        let angle = tail.strip_suffix(") * pi / 180)")?;
        let word = match name { "sin" => "사인", "cos" => "코사인", "tan" => "탄젠트", _ => return None };
        Some(format!("식으로 남은 값입니다. 어림값이 필요하면 `((({angle}) * 3.141592653589793 / 180) 셈수로) {word}`처럼 적으세요"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateMachine {
    pub states: Vec<String>,
    pub initial: String,
    pub transitions: Vec<StateTransition>,
    pub on_transition_checks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    pub body_source: String,
    pub canon: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTransition {
    pub from: String,
    pub to: String,
    pub guard_name: Option<String>,
    pub action_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplatePart {
    Text(String),
    Placeholder(TemplatePlaceholder),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplatePlaceholder {
    pub path: Vec<String>,
    pub format: Option<TemplateFormat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFormat {
    pub raw: String,
    pub width: Option<usize>,
    pub zero_pad: bool,
    pub precision: Option<u8>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Modifier {
    pub id: NodeId,
    pub span: Span,
}

impl Expr {
    /// Only the ungrouped standalone command is routed here by statement owners.
    pub fn is_work_end_request(&self) -> bool {
        self.source_group_span.is_none() && matches!(&self.kind, ExprKind::Var(name) if name == "작품끝내기")
    }
    pub fn new(id: NodeId, span: Span, kind: ExprKind) -> Self {
        Self { id, span, kind, numeric_literal_source: None, source_unary_minus: false, source_group_span: None, required_call: false }
    }

    /// Parser-owned negation evidence; synthetic zero is not a source literal.
    pub fn source_negated_operand(&self) -> Option<&Expr> {
        if !self.source_unary_minus { return None; }
        match &self.kind {
            ExprKind::Infix { op, right, .. } if op == "-" => Some(right),
            _ => None,
        }
    }
}

/// Compilation-local static operation binding, never a builtin definition ID.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum StaticAlgebraOperation { SubtractSame, RewriteSides, DivideSameNonzero }
impl StaticAlgebraOperation {
    pub(crate) fn from_surface(name: &str) -> Option<Self> {
        match name {
            "양변빼기" => Some(Self::SubtractSame),
            "등식정리" => Some(Self::RewriteSides),
            "양변나누기" => Some(Self::DivideSameNonzero),
            _ => None,
        }
    }
}

/// These surfaces are checked by the linked parser's static proof/structure
/// admission. A spelling match is not itself a successful callable binding.
pub fn is_deferred_static_call_surface(name: &str) -> bool {
    [StaticStructureContract::ExplicitUnaryIdentityV1, StaticStructureContract::FixedCoordinateCompositionV1]
        .iter().any(|contract| contract.authored_surface() == name)
        || StaticAlgebraOperation::from_surface(name).is_some()
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct StaticAlgebraBinding { pub definition:NodeId, pub operation:StaticAlgebraOperation }
/// Parser-owned location for a checked DDL callable or explicit pin label.
#[derive(Debug, Clone)]
pub struct RegisteredPublicCallSite {
    pub(crate) span: Span,
    pub(crate) definition: String,
    pub(crate) pin: Option<String>,
}

impl RegisteredPublicCallSite {
    pub fn span(&self) -> Span { self.span }
    pub fn definition(&self) -> &str { &self.definition }
    pub fn pin(&self) -> Option<&str> { self.pin.as_deref() }
}

impl OriginMap {
    /// Follow only sources reaching this result, including local copies and
    /// conditional branches. Merely using a promised call is not forwarding.
    pub fn returns_promised_cause<'a>(&self, seed: &'a SeedDef,
        lookup: impl Fn(&str) -> Option<&'a SeedDef>) -> bool {
        use std::collections::{HashMap, HashSet};
        let mut pending = vec![seed];
        let mut visited = HashSet::new();
        while let Some(current) = pending.pop() {
            if !visited.insert(current.id) { continue; }
            let Some(body) = &current.body else { continue; };
            let mut blocks = vec![(body, HashMap::<&str, &str>::new())];
            while let Some((block, mut locals)) = blocks.pop() {
                for stmt in &block.stmts {
                    if matches!(stmt, Stmt::Contract { id, .. } if self.short_promise(*id).is_some()) {
                        return true;
                    }
                    if let Stmt::If { then_body, else_body, .. } = stmt {
                        blocks.push((then_body, locals.clone()));
                        if let Some(other) = else_body { blocks.push((other, locals.clone())); }
                        continue;
                    }
                    let (name, value) = match stmt {
                        Stmt::Definition { name, value, .. } => (name.as_str(), value),
                        Stmt::Mutate { target, value, .. } | Stmt::ResultFlow { destination: target, producer: value, .. } => {
                            let ExprKind::Var(name) = &target.kind else { continue; };
                            (name.as_str(), value)
                        }
                        _ => continue,
                    };
                    let source = match &value.kind {
                        ExprKind::Call { func, .. } => Some(func.as_str()),
                        ExprKind::Var(name) => locals.get(name.as_str()).copied(),
                        _ => None,
                    };
                    if name == current.canonical_name {
                        if let Some(callee) = source.and_then(&lookup) { pending.push(callee); }
                    } else if let Some(source) = source {
                        locals.insert(name, source);
                    } else {
                        locals.remove(name);
                    }
                }
            }
        }
        false
    }

    pub fn promise_old(&self, id: NodeId) -> &[Expr] {
        self.promise_old.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn promise_reads_answer(&self, id: NodeId) -> bool {
        self.promise_answers.contains(&id)
    }

    pub fn is_simultaneous(&self, id: NodeId) -> bool {
        self.simultaneous.contains(&id)
    }

    pub fn short_promise(&self, id: NodeId) -> Option<ShortPromise> {
        self.short_promises.get(&id).copied()
    }

    /// Exact range of an explicit receiving-place label in the source.
    pub fn authored_pin_label_span(&self, argument: NodeId) -> Option<Span> {
        self.authored_pin_label_spans.get(&argument).copied()
    }

    /// Exact authored name range of a call, before linking.
    pub fn authored_call_name_span(&self, call: NodeId) -> Option<Span> {
        self.authored_call_name_spans.get(&call).copied()
    }

    /// Name ranges of call expressions in the authored source, before linking.
    pub fn authored_call_name_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.authored_call_name_spans.values().copied()
    }

    pub fn registered_public_sites(&self) -> &[RegisteredPublicCallSite] {
        &self.registered_public_sites
    }

    /// Explicit complete arguments keep source evaluation order. Defaults and
    /// injected flow retain their existing elaborated order; no span sorting.
    pub fn argument_evaluation_order(&self,call:NodeId,args:&[ArgBinding])->Result<Vec<usize>,String>{
        Self::argument_order_indices(self.authored_argument_order.get(&call).map(Vec::as_slice),args)
    }
    pub(crate) fn argument_order_indices(order:Option<&[NodeId]>,args:&[ArgBinding])->Result<Vec<usize>,String>{
        let Some(order)=order else{return Ok((0..args.len()).collect())};
        if order.len()!=args.len(){return Ok((0..args.len()).collect());}
        let mut seen=std::collections::HashSet::new();
        order.iter().map(|id|{
            let index=args.iter().position(|arg|arg.id==*id)
                .ok_or_else(||"E_CALL_ARGUMENT_SOURCE: 원문 인자 노드가 일치하지 않습니다".to_string())?;
            if !seen.insert(index){return Err("E_CALL_ARGUMENT_SOURCE: 원문 인자 노드가 중복됩니다".into());}
            Ok(index)
        }).collect()
    }

    pub fn unknown_type_name(&self) -> Option<&(Span, String)> { self.unknown_type_name.as_ref() }
    pub fn name_resolution(&self) -> Option<&crate::name_resolution::NameResolutionFacts> { self.lexical_names.as_ref() }
    pub fn algebra_operation(&self,node:NodeId)->Option<&StaticAlgebraBinding> {self.static_algebra_calls.get(&node)}
}
