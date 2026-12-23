//! Common source-level value types and infix rules.
use crate::{Literal, TypeRef};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StaticType {
    Number,
    Text,
    Bytes,
    Bool,
    Function,
    Collection(Box<StaticType>),
    Tuple(Vec<StaticType>),
    None,
    Unknown,
}

impl StaticType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Number => "수",
            Self::Text => "글",
            Self::Bytes => "바이트열",
            Self::Bool => "참거짓",
            Self::Function => "함수값",
            Self::Collection(_) => "차림",
            Self::Tuple(_) => "위치형 값꾸러미",
            Self::None => "없음",
            Self::Unknown => "알수없음",
        }
    }
}

// Unknown is an unresolved static component, not permission to erase an
// already known element type. Compare each known component without requiring
// an empty or dynamically produced collection to invent an element type.
pub fn static_types_compatible(left: &StaticType, right: &StaticType) -> bool {
    if let (StaticType::Tuple(a),StaticType::Tuple(b))=(left,right) {
        return a.len()==b.len() && a.iter().zip(b).all(|(a,b)|static_types_compatible(a,b));
    }
    let mut pair = (left, right);
    loop {
        match pair {
            (StaticType::Unknown, _) | (_, StaticType::Unknown) => return true,
            (StaticType::Collection(a), StaticType::Collection(b)) => pair = (a, b),
            (a, b) => return a == b,
        }
    }
}

pub fn type_ref_kind(type_ref: &TypeRef) -> StaticType {
    match type_ref {
        TypeRef::Named(name) => match name.as_str() {
            "수" | "셈수" | "8셈수" | "바른수" | "큰바른수" | "나눔수" => StaticType::Number,
            "글" | "이름씨" => StaticType::Text,
            "바이트열" => StaticType::Bytes,
            "참거짓" | "논" => StaticType::Bool,
            "없음" => StaticType::None,
            _ => StaticType::Unknown,
        },
        TypeRef::Function {..} => StaticType::Function,
        TypeRef::Applied { name, args } if name == "차림" => StaticType::Collection(Box::new(
            args.first().map(type_ref_kind).unwrap_or(StaticType::Unknown))),
        _ => StaticType::Unknown,
    }
}

pub fn literal_kind(value: &Literal) -> StaticType {
    match value {
        Literal::Int(_) | Literal::Fixed64(_) | Literal::ExactDecimal { .. } | Literal::ExactInteger { .. } | Literal::Binary64 { .. } => StaticType::Number,
        Literal::String(_) | Literal::Atom(_) => StaticType::Text,
        Literal::Bool(_) => StaticType::Bool,
        Literal::None => StaticType::None,
        Literal::Bytes(_) => StaticType::Bytes,
        Literal::Regex(_) | Literal::Resource(_) => StaticType::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfixTypeMismatch {
    LogicalLeft,
    LogicalRight,
    Arithmetic,
}

/// Shared scalar rules for source diagnostics and lexical argument candidates.
pub fn infix_result(left: &StaticType, op: &str, right: &StaticType) -> Result<StaticType, InfixTypeMismatch> {
    use InfixTypeMismatch::*;
    use StaticType::*;
    match op {
        "그리고" | "또는" | "&&" | "||" => {
            if !matches!(left, Bool | Unknown) { return Err(LogicalLeft); }
            if !matches!(right, Bool | Unknown) { return Err(LogicalRight); }
            Ok(Bool)
        }
        "==" | "!=" | "<" | "<=" | ">" | ">=" => Ok(Bool),
        "+" if left == &Text && right == &Text => Ok(Text),
        "+" | "-" | "*" | "/" | "^" if left == &Number && right == &Number => Ok(Number),
        "+" | "-" | "*" | "/" | "^" if left != &Unknown && right != &Unknown => Err(Arithmetic),
        _ => Ok(Unknown),
    }
}
