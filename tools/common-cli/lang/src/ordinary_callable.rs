use crate::ast::{CanonProgram, SeedDef, SeedKind, TopLevelItem, TypeRef};
use crate::stdlib::{builtin_registry as builtin, canonicalize_type_alias};
use std::collections::BTreeMap;

/// M-A: the closed builtin family is resolved after authored callable owners.
/// This is a compilation-local dispatch identity, not a saved identity/tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarMathBuiltin { Sin, Cos, Sqrt, Atan2 }

impl ScalarMathBuiltin {
    pub fn canonical_name(self) -> &'static str {
        match self { Self::Sin=>builtin::SIN, Self::Cos=>builtin::COS, Self::Sqrt=>builtin::SQRT, Self::Atan2=>builtin::ATAN2 }
    }
    pub fn scalar_pin_type(self) -> Option<TypeRef> {
        // The atan2 successor assigns a conditional result only, no pin.
        (self!=Self::Atan2).then(||TypeRef::Named("셈수".into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarMathCallableOwner {
    Declared(Vec<crate::ast::NodeId>),
    Builtin(ScalarMathBuiltin),
}

pub fn scalar_math_builtin(spelling:&str) -> Option<ScalarMathBuiltin> {
    Some(match crate::stdlib::canonicalize_stdlib_alias(spelling) {
        builtin::SIN=>ScalarMathBuiltin::Sin, builtin::COS=>ScalarMathBuiltin::Cos,
        builtin::SQRT=>ScalarMathBuiltin::Sqrt, builtin::ATAN2=>ScalarMathBuiltin::Atan2, _=>return None,
    })
}

pub fn resolve_scalar_math_callable(program:&CanonProgram, spelling:&str) -> Option<ScalarMathCallableOwner> {
    let builtin=scalar_math_builtin(spelling)?;
    let declarations=program.items.iter().filter_map(|item| {
        let TopLevelItem::SeedDef(seed)=item;
        (is_v1_ordinary_callable(seed) && seed.callable_surface_names().iter().any(|name|name==spelling)).then_some(seed.id)
    }).collect::<Vec<_>>();
    Some(if declarations.is_empty() {ScalarMathCallableOwner::Builtin(builtin)}
        else {ScalarMathCallableOwner::Declared(declarations)})
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OrdinaryCallablePairDisposition {
    ProvenDisjoint,
    KnownOverlap,
    Unknown,
    Unresolved,
}

impl OrdinaryCallablePairDisposition {
    pub fn label(self) -> &'static str {
        match self {
            Self::ProvenDisjoint => "PROVEN_DISJOINT",
            Self::KnownOverlap => "KNOWN_OVERLAP",
            Self::Unknown => "UNKNOWN",
            Self::Unresolved => "UNRESOLVED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrdinaryCallableAdmissionEvidence {
    pub effective_set: String,
    pub left_signature: String,
    pub right_signature: String,
    pub disposition: OrdinaryCallablePairDisposition,
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrdinaryCallableAdmissionFailure {
    pub evidence: OrdinaryCallableAdmissionEvidence,
    pub span_start: usize,
    pub span_end: usize,
    alias_diagnostic: Option<String>,
}

impl OrdinaryCallableAdmissionFailure {
    pub fn diagnostic_message(&self) -> String {
        let reason = match self.evidence.disposition {
            OrdinaryCallablePairDisposition::KnownOverlap => "두 정의가 같은 종류의 값을 받을 수 있습니다.",
            _ => "두 정의가 서로 다른 종류의 값만 받는지 확인할 수 없습니다.",
        };
        let mut message = format!(
            "E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT: {} {reason} 어느 쪽을 부를지 구별할 수 없습니다. 이름을 다르게 지으세요.",
            self.evidence.effective_set,
        );
        if let Some(alias) = &self.alias_diagnostic {
            message.push(' ');
            message.push_str(alias);
        }
        message
    }
}

pub fn is_v1_ordinary_callable(seed: &SeedDef) -> bool {
    matches!(
        seed.seed_kind,
        SeedKind::Semssi | SeedKind::ValueFunc | SeedKind::Umjikssi
    )
}

/// Nominal input domains are local to one resolved program. A spelling alone
/// cannot prove a domain: only one non-generic name-type declaration may own it.
pub struct OrdinaryInputDomains<'a> {
    nominal: BTreeMap<&'a str, Option<crate::ast::NodeId>>,
}

impl<'a> OrdinaryInputDomains<'a> {
    pub fn new(program: &'a CanonProgram) -> Self {
        let mut nominal = BTreeMap::new();
        if program.source_epoch == crate::ast::SourceEpoch::V25 {
            for TopLevelItem::SeedDef(seed) in &program.items {
                if !matches!(seed.seed_kind, SeedKind::Schema(_) | SeedKind::Product) {
                    continue;
                }
                let name = seed.canonical_name.as_str();
                let owner = (seed.seed_kind == SeedKind::Schema(crate::ast::SchemaCategory::NominalValue)
                    && seed.type_params.is_empty() && canonicalize_type_alias(name) == name)
                    .then_some(seed.id);
                nominal.entry(name).and_modify(|entry| *entry = None).or_insert(owner);
            }
        }
        Self { nominal }
    }

    fn owner(&self, kind: &TypeRef) -> Option<crate::ast::NodeId> {
        let TypeRef::Named(name) = kind else { return None; };
        if runtime_shape(kind).is_some() { return None; }
        self.nominal.get(name.as_str()).copied().flatten()
    }

    fn relation(&self, left: &TypeRef, right: &TypeRef) -> Option<TypeRelation> {
        let (left, right) = (self.owner(left)?, self.owner(right)?);
        Some(if left == right { TypeRelation::Overlap } else { TypeRelation::Disjoint })
    }

    pub fn disjoint(&self, left: &TypeRef, right: &TypeRef) -> bool {
        self.relation(left, right).map_or_else(
            || proven_disjoint_input_domain(left, right), |relation| relation == TypeRelation::Disjoint)
    }

    pub fn same(&self, left: &TypeRef, right: &TypeRef) -> bool {
        self.relation(left, right).map_or_else(
            || proven_same_input_domain(left, right), |relation| relation == TypeRelation::Overlap)
    }
}

pub fn validate_ordinary_callable_admission(
    program: &CanonProgram,
) -> Result<Vec<OrdinaryCallableAdmissionEvidence>, OrdinaryCallableAdmissionFailure> {
    let mut families = BTreeMap::<String, Vec<&SeedDef>>::new();
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if is_v1_ordinary_callable(seed) {
            families
                .entry(seed.canonical_name.clone())
                .or_default()
                .push(seed);
        }
    }

    let domains = OrdinaryInputDomains::new(program);
    let mut evidence = Vec::new();
    for (name, seeds) in families {
        for left_index in 0..seeds.len() {
            for right_index in left_index + 1..seeds.len() {
                let left = seeds[left_index];
                let right = seeds[right_index];
                let (disposition, reason) = compare_input_signatures(left, right, &domains);
                let mut left_signature = ordinary_callable_input_signature(left);
                let mut right_signature = ordinary_callable_input_signature(right);
                if right_signature < left_signature {
                    std::mem::swap(&mut left_signature, &mut right_signature);
                }
                let row = OrdinaryCallableAdmissionEvidence {
                    effective_set: name.clone(),
                    left_signature,
                    right_signature,
                    disposition,
                    reason,
                };
                if disposition != OrdinaryCallablePairDisposition::ProvenDisjoint {
                    return Err(OrdinaryCallableAdmissionFailure {
                        evidence: row,
                        span_start: right.span.start,
                        span_end: right.span.end,
                        alias_diagnostic: alias_conflict_diagnostic(program, left, right, disposition),
                    });
                }
                evidence.push(row);
            }
        }
    }
    evidence.sort_by(|left, right| {
        (
            &left.effective_set,
            &left.left_signature,
            &left.right_signature,
        )
            .cmp(&(
                &right.effective_set,
                &right.left_signature,
                &right.right_signature,
            ))
    });
    Ok(evidence)
}

/// Recover spelling from the declaration token without changing callable identity.
fn authored_definition_name<'a>(program: &'a CanonProgram, seed: &SeedDef) -> Option<&'a str> {
    let span = program.origin.authored_definition_name_spans.get(&seed.id)?;
    if span.start < seed.span.start || span.end > seed.span.end {
        return None;
    }
    let spelling = program.origin.source.get(span.start..span.end)?;
    let dialect = crate::dialect::DialectConfig::from_source(&program.origin.source);
    if spelling == seed.canonical_name
        || dialect.canonicalize_keyword(spelling) == Some(seed.canonical_name.as_str())
    {
        Some(spelling)
    } else {
        None
    }
}

fn alias_conflict_diagnostic(
    program: &CanonProgram,
    left: &SeedDef,
    right: &SeedDef,
    disposition: OrdinaryCallablePairDisposition,
) -> Option<String> {
    let left_name = authored_definition_name(program, left)?;
    let right_name = authored_definition_name(program, right)?;
    if left_name == right_name {
        return None;
    }
    let mut clauses = Vec::new();
    for (spelling, seed) in [(left_name, left), (right_name, right)] {
        if spelling != seed.canonical_name {
            clauses.push(format!("'{}' 표기는 '{}'의 별칭입니다.", spelling, seed.canonical_name));
        }
    }
    if clauses.is_empty() {
        return None;
    }
    let reason = match disposition {
        OrdinaryCallablePairDisposition::KnownOverlap => "서로 겹칩니다.",
        _ => "서로 겹치지 않는지 확인할 수 없습니다.",
    };
    clauses.push(format!("두 정의('{}', '{}')의 받는자리가 {}", left_name, right_name, reason));
    Some(clauses.join(" "))
}

fn compare_input_signatures(
    left: &SeedDef,
    right: &SeedDef,
    domains: &OrdinaryInputDomains<'_>,
) -> (OrdinaryCallablePairDisposition, &'static str) {
    if left
        .params
        .iter()
        .any(|pin| pin.optional || pin.default_value.is_some())
        || right
            .params
            .iter()
            .any(|pin| pin.optional || pin.default_value.is_some())
    {
        return (
            OrdinaryCallablePairDisposition::Unresolved,
            "FIXED_EXPLICIT_INPUT_SHAPE_REQUIRED",
        );
    }
    if left.params.len() != right.params.len()
        || !left.params.iter().zip(&right.params).all(|(left, right)| {
            left.pin_name == right.pin_name && left.josa_list == right.josa_list
        })
    {
        return (
            OrdinaryCallablePairDisposition::Unresolved,
            "STABLE_PIN_MAPPING_UNRESOLVED",
        );
    }
    let mut unknown = false;
    let concrete = left.type_params.is_empty() && right.type_params.is_empty();
    for (left, right) in left.params.iter().zip(&right.params) {
        if concrete {
            match domains.relation(&left.type_ref, &right.type_ref) {
                Some(TypeRelation::Disjoint) => return (
                    OrdinaryCallablePairDisposition::ProvenDisjoint, "DISJOINT_NOMINAL_PARAMETER",
                ),
                Some(TypeRelation::Overlap) => continue,
                _ => {}
            }
        }
        match type_relation(&left.type_ref, &right.type_ref) {
            TypeRelation::Disjoint => {
                return (
                    OrdinaryCallablePairDisposition::ProvenDisjoint,
                    "DISJOINT_PARAMETER_TYPE",
                )
            }
            TypeRelation::Overlap => {}
            TypeRelation::Unknown => unknown = true,
        }
    }
    if unknown {
        (
            OrdinaryCallablePairDisposition::Unknown,
            "INPUT_TYPE_DISJOINTNESS_UNKNOWN",
        )
    } else {
        (
            OrdinaryCallablePairDisposition::KnownOverlap,
            "INPUT_DOMAINS_OVERLAP",
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeRelation {
    Disjoint,
    Overlap,
    Unknown,
}

fn type_relation(left: &TypeRef, right: &TypeRef) -> TypeRelation {
    if let (TypeRef::Tuple(a), TypeRef::Tuple(b)) = (left, right) {
        if a.len() != b.len() { return TypeRelation::Disjoint; }
        let mut unknown = false;
        for (a, b) in a.iter().zip(b) {
            match type_relation(a, b) {
                TypeRelation::Disjoint => return TypeRelation::Disjoint,
                TypeRelation::Unknown => unknown = true,
                TypeRelation::Overlap => {}
            }
        }
        return if unknown { TypeRelation::Unknown } else { TypeRelation::Overlap };
    }
    if let (TypeRef::Tensor { element: a, shape: sa }, TypeRef::Tensor { element: b, shape: sb }) = (left, right) {
        return if sa == sb && a == b { TypeRelation::Overlap } else { TypeRelation::Disjoint };
    }
    let left = runtime_shape(left);
    let right = runtime_shape(right);
    match (left, right) {
        (None, _) | (_, None) => TypeRelation::Unknown,
        (Some(left), Some(right)) if left == right => TypeRelation::Overlap,
        (Some("any"), _) | (_, Some("any")) => TypeRelation::Overlap,
        _ => TypeRelation::Disjoint,
    }
}

/// Source overload resolution uses the same disjointness proof as admission.
pub fn proven_disjoint_input_domain(left: &TypeRef, right: &TypeRef) -> bool {
    type_relation(left, right) == TypeRelation::Disjoint
}
pub fn proven_same_input_domain(left: &TypeRef, right: &TypeRef) -> bool {
    matches!(type_relation(left, right), TypeRelation::Overlap)
        && runtime_shape(left) != Some("any")
        && runtime_shape(right) != Some("any")
}

/// Reuse the existing closed runtime-domain classifier; unresolved types and
/// the open `값` domain cannot establish that a lexical value is non-callable.
pub(crate) fn closed_non_callable_type(type_ref:&TypeRef)->bool {
    matches!(runtime_shape(type_ref),Some(shape) if shape!="any")
}
fn runtime_shape(type_ref: &TypeRef) -> Option<&'static str> {
    let name = match type_ref {
        TypeRef::Tuple(_) => return Some("tuple"),
        TypeRef::Tensor { .. } => return Some("tensor"),
        TypeRef::Named(name) => canonicalize_type_alias(name),
        TypeRef::Applied { name, .. } => canonicalize_type_alias(name),
        TypeRef::Function { .. } | TypeRef::Infer | TypeRef::PropositionConjunction(_) | TypeRef::StructureLaw { .. } | TypeRef::AlgebraEquality { .. } | TypeRef::CardCallEquality { .. } | TypeRef::AlgebraNonzero { .. } => return None,
    };
    Some(match name {
        "값" => "any",
        "수" | "셈수" | "바른수" | "큰바른수" | "나눔수" | "정확수" | "곱수" => "number",
        name if name.split_once('@').is_some_and(|(base, _)| matches!(base, "나눔수" | "바른수" | "8셈수" | "정확수")) => "number",
        "글" => "string",
        "바이트열" => "bytes",
        "참거짓" => "boolean",
        "없음" => "none",
        "세움값" => "assertion",
        "상태머신값" => "state-machine",
        "차림" => "list",
        "모음" => "set",
        "짝맞춤" => "map",
        "묶음" => "pack",
        "자원" | "자원핸들" => "resource",
        "수식값" => "formula",
        "글무늬값" => "template",
        "정규식" => "regex",
        _ => return None,
    })
}

pub fn ordinary_callable_input_signature(seed: &SeedDef) -> String {
    let pins = seed
        .params
        .iter()
        .map(|pin| format!("{}:{:?}", pin.pin_name, pin.type_ref))
        .collect::<Vec<_>>()
        .join(",");
    format!("{}({pins})", seed.canonical_name)
}
