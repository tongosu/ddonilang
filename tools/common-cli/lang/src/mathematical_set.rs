use std::{collections::HashMap, sync::Arc};

use ddonirang_symbolic::algebra_term::QTerm;

use crate::{ast::{AlgebraTermSyntax, Expr, ExprKind, Span}, ParseError};

/// Closed mathematical set syntax and resolved arithmetic terms. Ordinary
/// execution values cannot contain this type.
#[derive(Debug, Clone)]
pub struct MathematicalSet(SetForm);

#[derive(Debug, Clone)]
enum SetForm {
    Enumeration(Vec<ResolvedTerm>),
    Comprehension {
        binder: Arc<BinderIdentity>,
        proposition: Proposition,
    },
}

#[derive(Debug)]
struct BinderIdentity {
    name: String,
    sort: MathematicalSort,
}

#[derive(Debug)]
enum MathematicalSort {
    Natural,
    Integer,
    Rational,
}

#[derive(Debug, Clone)]
struct ResolvedTerm {
    syntax: AlgebraTermSyntax,
    value: QTerm,
}

#[derive(Debug, Clone)]
enum Proposition {
    Comparison {
        left: ResolvedTerm,
        relation: Relation,
        right: ResolvedTerm,
    },
    Conjunction(Vec<Proposition>),
    Group(Box<Proposition>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relation { Equal, Less, LessOrEqual, Greater, GreaterOrEqual }

impl Relation {
    fn parse(operator: &str) -> Option<Self> {
        Some(match operator {
            "=:=" => Self::Equal,
            "<" => Self::Less,
            "<=" => Self::LessOrEqual,
            ">" => Self::Greater,
            ">=" => Self::GreaterOrEqual,
            _ => return None,
        })
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Equal => "=:=",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
        }
    }
}

impl MathematicalSet {
    pub(crate) fn enumeration(elements: &[Expr]) -> Result<Self, ParseError> {
        let bindings = HashMap::new();
        let terms = elements.iter()
            .map(|element| ResolvedTerm::resolve(element, &bindings))
            .collect::<Result<_, _>>()?;
        Ok(Self(SetForm::Enumeration(terms)))
    }

    pub(crate) fn comprehension(
        name: String, kind: &str, kind_span: Span, proposition: &Expr,
    ) -> Result<Self, ParseError> {
        let sort = match kind {
            "자연수" => MathematicalSort::Natural,
            "바른수" => MathematicalSort::Integer,
            "나눔수" => MathematicalSort::Rational,
            _ => return Err(ParseError {
                span: kind_span,
                message: "E_MATH_SET_SORT: 이 수학 집합은 자연수·바른수·나눔수 받는자리만 지원합니다".to_owned(),
            }),
        };
        let bindings = HashMap::from([(name.clone(), 0)]);
        let proposition = Proposition::resolve(proposition, &bindings, 0)?;
        Ok(Self(SetForm::Comprehension {
            binder: Arc::new(BinderIdentity { name, sort }),
            proposition,
        }))
    }

    /// This is source presentation only. It does not expose a runtime
    /// equality operation or turn a set into a finite collection.
    pub(crate) fn source_text(&self) -> String {
        match &self.0 {
            SetForm::Enumeration(terms) => {
                let terms: Vec<_> = terms.iter().map(|term| term.syntax.source_text()).collect();
                format!("집합{{{}}}", terms.join(", "))
            }
            SetForm::Comprehension { binder, proposition } => {
                let sort = match binder.sort {
                    MathematicalSort::Natural => "자연수",
                    MathematicalSort::Integer => "바른수",
                    MathematicalSort::Rational => "나눔수",
                };
                format!("{{{}:{} | {}}}집합", binder.name, sort, proposition.source_text())
            }
        }
    }

    /// Binder identity belongs to a single resolved occurrence. Cloning that
    /// occurrence preserves identity. Reparsing even identical text does not.
    pub fn same_binder(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (SetForm::Comprehension { binder: a, .. }, SetForm::Comprehension { binder: b, .. }) =>
                Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// The arithmetic IR of a finite author-written enumeration, before any
    /// explicit evaluation or materialization. Duplicates are retained here.
    pub fn enumeration_terms(&self) -> Option<impl ExactSizeIterator<Item = &QTerm>> {
        match &self.0 {
            SetForm::Enumeration(terms) => Some(terms.iter().map(|term| &term.value)),
            SetForm::Comprehension { .. } => None,
        }
    }

    /// A scoped equality candidate. Slot zero in its terms denotes the
    /// binder of this occurrence, never a global or a captured runtime value.
    pub fn equality_terms(&self) -> Option<(&QTerm, &QTerm)> {
        match &self.0 {
            SetForm::Comprehension {
                proposition: Proposition::Comparison { left, relation: Relation::Equal, right }, ..
            } => Some((&left.value, &right.value)),
            _ => None,
        }
    }
}

impl Proposition {
    fn resolve(expr: &Expr, bindings: &HashMap<String, usize>, depth: usize) -> Result<Self, ParseError> {
        if depth > 64 {
            return Err(ParseError {
                span: expr.span,
                message: "E_MATH_SET_PROPOSITION: 정적 명제 중첩 한도를 넘었습니다".to_owned(),
            });
        }
        let missing = || ParseError {
            span: expr.span,
            message: "E_MATH_SET_PROPOSITION: 정적 같음·순서 관계 또는 이고 결합이 필요합니다".to_owned(),
        };
        let ExprKind::Infix { left, op, right } = &expr.kind else { return Err(missing()); };
        let resolved = if op == "이고" {
            let first = Self::resolve(left, bindings, depth + 1)?;
            let last = Self::resolve(right, bindings, depth + 1)?;
            // Combine only an unparenthesized chain. A Group retains both
            // the authored operand boundary and its position in the product.
            let mut parts = match first {
                Self::Conjunction(parts) => parts,
                proposition => vec![proposition],
            };
            parts.push(last);
            Self::Conjunction(parts)
        } else {
            let relation = Relation::parse(op).ok_or_else(missing)?;
            Self::Comparison {
                left: ResolvedTerm::resolve(left, bindings)?,
                relation,
                right: ResolvedTerm::resolve(right, bindings)?,
            }
        };
        Ok(if expr.source_group_span.is_some() { Self::Group(Box::new(resolved)) } else { resolved })
    }

    fn source_text(&self) -> String {
        match self {
            Self::Comparison { left, relation, right } => format!("{} {} {}",
                left.syntax.source_text(), relation.symbol(), right.syntax.source_text()),
            Self::Conjunction(parts) => parts.iter().map(Self::source_text).collect::<Vec<_>>().join(" 이고 "),
            Self::Group(inner) => format!("({})", inner.source_text()),
        }
    }
}

impl ResolvedTerm {
    fn resolve(expr: &Expr, bindings: &HashMap<String, usize>) -> Result<Self, ParseError> {
        let syntax = crate::algebra_syntax::term(expr)?;
        let value = crate::algebra_authoring::lower(&syntax, bindings).map_err(|error| {
            if error.message.starts_with("E_PROOF_ALGEBRA_BINDER:") {
                ParseError {
                    span: error.span,
                    message: "E_MATH_SET_BINDER: 수학 집합에 결속되지 않은 이름입니다".to_owned(),
                }
            } else {
                error
            }
        })?;
        Ok(Self { syntax, value })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ast::Stmt, parse_v25};

    fn first_set(source: &str) -> MathematicalSet {
        let program = parse_v25(source, "집합.ddn").unwrap();
        let [Stmt::Mutate { value, .. }] = program.root_stmts.as_slice() else {
            panic!("expected one assignment");
        };
        let ExprKind::MathematicalSet(set) = &value.kind else {
            panic!("expected mathematical set");
        };
        set.clone()
    }

    #[test]
    fn mathematical_set_owns_only_its_lexical_binder() {
        let source = "후보 <- {대상:바른수 | 대상 + 1 =:= 2}집합.";
        let first = first_set(source);
        let second = first_set(source);
        assert!(!first.same_binder(&second));
        assert!(first.same_binder(&first.clone()));
        assert_eq!(first.equality_terms(), Some((
            &QTerm::Add(Box::new(QTerm::Parameter(0)), Box::new(QTerm::Integer(1))),
            &QTerm::Integer(2),
        )));
        let err = parse_v25("후보 <- {대상:바른수 | 바깥 =:= 2}집합.", "집합.ddn").unwrap_err();
        assert!(err.message.contains("E_MATH_SET_BINDER"));
    }

    #[test]
    fn mathematical_set_keeps_terms_without_evaluating_them() {
        let set = first_set("후보 <- 집합{1 + 1, 2, 2}.");
        assert_eq!(set.enumeration_terms().unwrap().collect::<Vec<_>>(), vec![
            &QTerm::Add(Box::new(QTerm::Integer(1)), Box::new(QTerm::Integer(1))),
            &QTerm::Integer(2),
            &QTerm::Integer(2),
        ]);
        assert!(set.equality_terms().is_none());
        assert_eq!(first_set("후보 <- 집합{}.").enumeration_terms().unwrap().len(), 0);
    }

    #[test]
    fn mathematical_set_preserves_natural_sort_and_binding() {
        let natural = first_set("후보 <- {n:자연수 | n + 1 =:= 2}집합.");
        let integer = first_set("후보 <- {n:바른수 | n + 1 =:= 2}집합.");
        let SetForm::Comprehension { binder, .. } = &natural.0 else {
            panic!("expected natural-number comprehension");
        };
        assert!(matches!(binder.sort, MathematicalSort::Natural));
        assert_eq!(natural.source_text(), "{n:자연수 | (n + 1) =:= 2}집합");
        assert_eq!(natural.equality_terms(), Some((
            &QTerm::Add(Box::new(QTerm::Parameter(0)), Box::new(QTerm::Integer(1))),
            &QTerm::Integer(2),
        )));
        assert!(!natural.same_binder(&integer));
        assert!(natural.enumeration_terms().is_none());
    }

    #[test]
    fn mathematical_set_keeps_ordered_grouped_propositions() {
        let set = first_set("후보 <- {대상:나눔수 | 0 < 대상 이고 (대상 <= 2 이고 대상 >= 1) 이고 대상 > 0}집합.");
        let SetForm::Comprehension { proposition: Proposition::Conjunction(parts), .. } = &set.0 else {
            panic!("expected ordered conjunction");
        };
        assert!(matches!(parts.as_slice(), [
            Proposition::Comparison { relation: Relation::Less, .. },
            Proposition::Group(group),
            Proposition::Comparison { relation: Relation::Greater, .. },
        ] if matches!(group.as_ref(), Proposition::Conjunction(children)
            if matches!(children.as_slice(), [
                Proposition::Comparison { relation: Relation::LessOrEqual, .. },
                Proposition::Comparison { relation: Relation::GreaterOrEqual, .. },
            ]))));
        assert_eq!(set.source_text(), "{대상:나눔수 | 0 < 대상 이고 (대상 <= 2 이고 대상 >= 1) 이고 대상 > 0}집합");
        assert!(set.equality_terms().is_none());
    }

    #[test]
    fn mathematical_set_conjunction_rejects_runtime_boolean_and_free_names() {
        for (condition, code) in [
            ("대상 < 1 이고 참", "E_MATH_SET_PROPOSITION"),
            ("대상 < 1 그리고 대상 > 0", "E_MATH_SET_PROPOSITION"),
            ("대상 < 1 이고 밖 > 0", "E_MATH_SET_BINDER"),
        ] {
            let source = format!("후보 <- {{대상:바른수 | {condition}}}집합.");
            let error = parse_v25(&source, "집합.ddn").unwrap_err();
            assert!(error.message.contains(code), "{source}: {error}");
        }
    }
}
