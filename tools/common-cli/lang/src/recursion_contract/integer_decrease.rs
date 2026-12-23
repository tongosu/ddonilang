use std::collections::HashMap;
use std::sync::OnceLock;

use crate::ast::{Expr, ExprKind, Literal, NodeId, Stmt, ThunkEvalMode, TypeRef};

const RELATION: &str = include_str!("nonnegative_integer_relation_v1.json");

pub(super) fn default_relation_is_sealed() -> bool {
    static CHECKED: OnceLock<bool> = OnceLock::new();
    *CHECKED.get_or_init(|| {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(RELATION) else {
            return false;
        };
        value["relationId"] == "rd439.nonnegative_integer_strict_decrease"
            && value["relationVersion"] == 1
            && value["domain"]["kind"] == "integer"
            && value["domain"]["minimumInclusive"] == 0
            && value["comparison"]["left"] == "newPinValue"
            && value["comparison"]["operator"] == "<"
            && value["comparison"]["right"] == "previousPinValue"
            && value["omittedRelation"]["binding"] == "thisRelationAndVersion"
            && value["omittedRelation"]["automaticRegistrySearch"] == false
            && value["omittedRelation"]["rejectNonIntegerPin"] == true
    })
}

pub(super) fn integer_pin(ty: &TypeRef) -> bool {
    matches!(ty, TypeRef::Named(name) if matches!(name.as_str(), "바른수" | "큰바른수"))
}

#[derive(Clone, Copy)]
pub(super) enum Decrease {
    Proved,
    Violation,
    Unproved,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Integer {
    Literal(i64),
    Shift { pin: NodeId, delta: i64 },
    Remainder { value: Atom, divisor: Atom },
    DivisibleNumerator { pin: NodeId, divisor: i64 },
    Quotient { pin: NodeId, divisor: i64 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Atom {
    Literal(i64),
    Pin(NodeId),
}

impl Integer {
    fn atom(self) -> Option<Atom> {
        match self {
            Self::Literal(value) => Some(Atom::Literal(value)),
            Self::Shift { pin, delta: 0 } => Some(Atom::Pin(pin)),
            _ => None,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Facts {
    names: HashMap<String, Integer>,
    lower: HashMap<NodeId, i64>,
    upper: HashMap<NodeId, i64>,
}

impl Facts {
    pub(super) fn pin(&mut self, name: String, pin: NodeId) {
        self.names.insert(name, Integer::Shift { pin, delta: 0 });
    }

    pub(super) fn has_name(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub(super) fn define(&mut self, name: String, value: Option<Integer>) {
        if let Some(value) = value {
            self.names.insert(name, value);
        }
    }

    pub(super) fn read(&self, expr: &Expr) -> Option<Integer> {
        match &expr.kind {
            ExprKind::Var(name) => self.names.get(name).copied(),
            ExprKind::Literal(Literal::Int(value)) => Some(Integer::Literal(*value)),
            ExprKind::Literal(Literal::Fixed64(value)) => {
                let source = expr.numeric_literal_source.as_ref()?;
                if source.is_decimal() {
                    return None;
                }
                let integer = source.raw().parse::<i64>().ok()?;
                let raw = value.raw_i64();
                let scale = ddonirang_core::fixed64::Fixed64::ONE_RAW;
                (raw % scale == 0 && raw / scale == integer).then_some(Integer::Literal(integer))
            }
            ExprKind::Infix { op, left, right } => self.infix(op, self.read(left)?, self.read(right)?),
            _ => None,
        }
    }

    fn infix(&self, op: &str, left: Integer, right: Integer) -> Option<Integer> {
        match (op, left, right) {
            ("+", Integer::Shift { pin, delta }, Integer::Literal(n)) =>
                Some(Integer::Shift { pin, delta: delta.checked_add(n)? }),
            ("-", Integer::Shift { pin, delta }, Integer::Literal(n)) =>
                Some(Integer::Shift { pin, delta: delta.checked_sub(n)? }),
            ("%", a, b) => Some(Integer::Remainder { value: a.atom()?, divisor: b.atom()? }),
            ("-", Integer::Shift { pin, delta: 0 },
                Integer::Remainder { value: Atom::Pin(value), divisor: Atom::Literal(divisor) })
                if value == pin && divisor >= 2 => Some(Integer::DivisibleNumerator { pin, divisor }),
            _ => None,
        }
    }

    pub(super) fn exact_quotient(&self, expr: &Expr) -> Option<Integer> {
        let ExprKind::Infix { op, left, right } = &expr.kind else { return None };
        if op != "/" {
            return None;
        }
        let Integer::DivisibleNumerator { pin, divisor } = self.read(left)? else { return None };
        (self.read(right)? == Integer::Literal(divisor)).then_some(Integer::Quotient { pin, divisor })
    }

    pub(super) fn assume(&mut self, condition: &Expr, holds: bool) {
        let condition = match &condition.kind {
            ExprKind::Eval { thunk, mode: ThunkEvalMode::Bool } => {
                let ExprKind::Thunk(body) = &thunk.kind else { return };
                let [Stmt::Expr { expr, .. }] = body.stmts.as_slice() else { return };
                expr
            }
            _ => condition,
        };
        let ExprKind::Infix { op, left, right } = &condition.kind else { return };
        let (Some(left), Some(right)) = (self.read(left).and_then(Integer::atom), self.read(right).and_then(Integer::atom)) else { return };
        let (pin, value, op) = match (left, right, op.as_str()) {
            (Atom::Pin(pin), Atom::Literal(n), op) => (pin, n, op),
            (Atom::Literal(n), Atom::Pin(pin), ">") => (pin, n, "<"),
            (Atom::Literal(n), Atom::Pin(pin), ">=") => (pin, n, "<="),
            (Atom::Literal(n), Atom::Pin(pin), "<") => (pin, n, ">"),
            (Atom::Literal(n), Atom::Pin(pin), "<=") => (pin, n, ">="),
            (Atom::Literal(n), Atom::Pin(pin), "==") => (pin, n, "=="),
            _ => return,
        };
        let (lower, upper) = match (op, holds) {
            (">", true) | ("<=", false) => (value.checked_add(1), None),
            (">=", true) | ("<", false) => (Some(value), None),
            ("<", true) | (">=", false) => (None, value.checked_sub(1)),
            ("<=", true) | (">", false) => (None, Some(value)),
            ("==", true) | ("!=", false) => (Some(value), Some(value)),
            _ => (None, None),
        };
        if let Some(limit) = lower {
            let bound = self.lower.entry(pin).or_insert(limit);
            *bound = (*bound).max(limit);
        }
        if let Some(limit) = upper {
            let bound = self.upper.entry(pin).or_insert(limit);
            *bound = (*bound).min(limit);
        }
    }

    fn at_least(&self, a: Atom, minimum: i64) -> bool {
        match a {
            Atom::Pin(pin) => self.lower.get(&pin).is_some_and(|limit| *limit >= minimum),
            Atom::Literal(value) => value >= minimum,
        }
    }

    pub(super) fn decrease(&self, prior: NodeId, next: Option<Integer>) -> Decrease {
        use Decrease::{Proved, Unproved, Violation};
        let prior_value = Atom::Pin(prior);
        match next {
            Some(Integer::Shift { pin, delta }) if pin == prior && delta >= 0 => Violation,
            Some(Integer::Shift { pin, delta }) if pin == prior
                && delta.checked_neg().is_some_and(|minimum| self.at_least(prior_value, minimum)) => Proved,
            Some(Integer::Remainder { value, divisor }) if divisor == prior_value
                && self.at_least(value, 0) && self.at_least(prior_value, 1) => Proved,
            Some(Integer::Quotient { pin, divisor }) if pin == prior && divisor >= 2
                && self.at_least(prior_value, 1) => Proved,
            Some(Integer::Literal(next)) if next < 0
                || self.upper.get(&prior).is_some_and(|limit| *limit <= next) => Violation,
            Some(Integer::Literal(next)) if self.lower.get(&prior).is_some_and(|limit| *limit > next) => Proved,
            _ => Unproved,
        }
    }
}
