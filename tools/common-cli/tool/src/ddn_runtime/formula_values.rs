//! Formula parsing, symbolic transforms and value evaluation; pure moved implementation.
// 패닉 감사 F5(가): 아래 직접 인덱스/expect의 경계는 입력과 같은 불변 자료에서 검증한다.
// - parse_formula_value/parse_formula_with_vars: find_top_level_eq는 같은 tokens의
//   enumerate 인덱스를 반환한다. 양끝 거부 뒤 분할하며 lhs.len()==1 뒤에만 lhs[0]을 읽는다.
// - expect_* 인자 변환: 비어 있음/정확한 길이를 먼저 검사한다. transform의 두 번째
//   값은 길이 1 조기 반환 뒤 길이 2인 분기에서만 읽는다.
// - 관계/묶음 추출: values.len()==1 또는 relations.len()==1 검사를 통과한 뒤
//   같은 불변 slice/소유 vector의 첫 원소를 읽으며 그 사이 길이 변경은 없다.
// - 변수 선택의 iter().next().expect는 불변 BTreeSet의 len()==1 분기에만 있다.
// - eval_formula_func: 단항은 private expect_args(1)의 길이 검사를 소비한다.
//   이항/삼항은 각각 길이 2/3 거부 검사 뒤 같은 소유 args의 인덱스를 읽는다.
// 이 설명은 인덱스/expect 경계만 다룬다. 산술 넘침과 재귀/자원 상한의 안전성은
// 별도 검사 대상이며 이 주석이나 길이 검사를 그 보장으로 사용하지 않는다.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::cell::RefCell;
use ddonirang_core::{Fixed64, UnitValue, UnitDim, UnitError};
use num_rational::BigRational;
use num_traits::{One, ToPrimitive, Zero};
use ddonirang_lang::{Formula, FormulaDialect};
use ddonirang_lang::runtime::Value;
use crate::work_cost::WorkCostMeter;
use super::{EvalError, checked_unit_mul, checked_unit_add, checked_unit_sub, unit_value_from_value, unit_error, fixed64_floor, fixed64_to_f64, fixed64_from_host_f64_checked, fixed64_ceil, fixed64_abs, fixed64_sqrt, unit_powi, exact_numeric_from_value, expect_single_equation_relation, relation_formula_text, RELATION_LEFT_FIELD, RELATION_RIGHT_FIELD};

#[derive(Debug, Clone)]
pub(super) struct ParsedFormula {
    pub(super) expr: FormulaExpr,
    pub(super) vars: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct FormulaTransformOptions {
    pub(super) var_name: Option<String>,
    pub(super) order: Option<i64>,
    pub(super) include_const: Option<bool>,
}

pub(super) struct FormulaAnalysis {
    pub(super) assign_name: Option<String>,
    pub(super) expr: FormulaExpr,
    pub(super) vars: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub(super) enum FormulaExpr {
    Number(UnitValue),
    ExactNumber { text: String, value: BigRational },
    Var(String),
    Func {
        name: String,
        args: Vec<FormulaExpr>,
    },
    Unary {
        op: FormulaOp,
        expr: Box<FormulaExpr>,
    },
    Binary {
        op: FormulaOp,
        left: Box<FormulaExpr>,
        right: Box<FormulaExpr>,
    },
}

#[derive(Debug, Clone, Copy)]
pub(super) enum FormulaOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
}

#[derive(Debug, Clone)]
enum FormulaToken {
    Number(String, BigRational),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Eq,
    Comma,
}

struct FormulaParser {
    tokens: Vec<FormulaToken>,
    pos: usize,
    dialect: FormulaDialect,
    vars: BTreeSet<String>,
}

impl FormulaParser {
    fn new(tokens: Vec<FormulaToken>, dialect: FormulaDialect) -> Self {
        Self {
            tokens,
            pos: 0,
            dialect,
            vars: BTreeSet::new(),
        }
    }

    fn parse_expr(&mut self) -> Result<FormulaExpr, EvalError> {
        self.parse_add_sub()
    }

    fn parse_add_sub(&mut self) -> Result<FormulaExpr, EvalError> {
        let mut expr = self.parse_mul_div()?;
        loop {
            if self.consume(&FormulaToken::Plus) {
                let rhs = self.parse_mul_div()?;
                expr = FormulaExpr::Binary {
                    op: FormulaOp::Add,
                    left: Box::new(expr),
                    right: Box::new(rhs),
                };
                continue;
            }
            if self.consume(&FormulaToken::Minus) {
                let rhs = self.parse_mul_div()?;
                expr = FormulaExpr::Binary {
                    op: FormulaOp::Sub,
                    left: Box::new(expr),
                    right: Box::new(rhs),
                };
                continue;
            }
            break;
        }
        Ok(expr)
    }

    fn parse_mul_div(&mut self) -> Result<FormulaExpr, EvalError> {
        let mut expr = self.parse_unary()?;
        loop {
            if self.consume(&FormulaToken::Star) {
                let rhs = self.parse_unary()?;
                expr = FormulaExpr::Binary {
                    op: FormulaOp::Mul,
                    left: Box::new(expr),
                    right: Box::new(rhs),
                };
                continue;
            }
            if self.consume(&FormulaToken::Slash) {
                let rhs = self.parse_unary()?;
                expr = FormulaExpr::Binary {
                    op: FormulaOp::Div,
                    left: Box::new(expr),
                    right: Box::new(rhs),
                };
                continue;
            }
            if self.consume(&FormulaToken::Percent) {
                let rhs = self.parse_unary()?;
                expr = FormulaExpr::Binary {
                    op: FormulaOp::Mod,
                    left: Box::new(expr),
                    right: Box::new(rhs),
                };
                continue;
            }
            if matches!(self.dialect, FormulaDialect::Ascii1) && self.next_starts_factor() {
                let rhs = self.parse_unary()?;
                expr = FormulaExpr::Binary {
                    op: FormulaOp::Mul,
                    left: Box::new(expr),
                    right: Box::new(rhs),
                };
                continue;
            }
            break;
        }
        Ok(expr)
    }

    fn parse_pow(&mut self) -> Result<FormulaExpr, EvalError> {
        let mut expr = self.parse_primary()?;
        if self.consume(&FormulaToken::Caret) {
            let rhs = self.parse_unary()?;
            expr = FormulaExpr::Binary {
                op: FormulaOp::Pow,
                left: Box::new(expr),
                right: Box::new(rhs),
            };
        }
        Ok(expr)
    }

    /// `-x^2` is `-(x^2)`, as in ordinary source expressions.
    fn parse_unary(&mut self) -> Result<FormulaExpr, EvalError> {
        if self.consume(&FormulaToken::Plus) {
            return self.parse_unary();
        }
        if self.consume(&FormulaToken::Minus) {
            let expr = self.parse_unary()?;
            return Ok(FormulaExpr::Unary {
                op: FormulaOp::Sub,
                expr: Box::new(expr),
            });
        }
        self.parse_pow()
    }

    fn parse_primary(&mut self) -> Result<FormulaExpr, EvalError> {
        let Some(token) = self.next() else {
            return Err(EvalError::Message("FATAL:FORMULA_SYNTAX".to_string()));
        };
        match token {
            FormulaToken::Number(text, value) => Ok(FormulaExpr::ExactNumber { text, value }),
            FormulaToken::Ident(name) => {
                if self.consume(&FormulaToken::LParen) {
                    if self.consume(&FormulaToken::RParen) {
                        return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
                    }
                    let mut args = Vec::new();
                    loop {
                        args.push(self.parse_expr()?);
                        if self.consume(&FormulaToken::Comma) {
                            continue;
                        }
                        if self.consume(&FormulaToken::RParen) {
                            break;
                        }
                        return Err(EvalError::Message("FATAL:FORMULA_SYNTAX".to_string()));
                    }
                    Ok(FormulaExpr::Func { name, args })
                } else {
                    self.vars.insert(name.clone());
                    Ok(FormulaExpr::Var(name))
                }
            }
            FormulaToken::LParen => {
                let expr = self.parse_expr()?;
                if !self.consume(&FormulaToken::RParen) {
                    return Err(EvalError::Message("FATAL:FORMULA_SYNTAX".to_string()));
                }
                Ok(expr)
            }
            _ => Err(EvalError::Message("FATAL:FORMULA_SYNTAX".to_string())),
        }
    }

    fn consume(&mut self, expected: &FormulaToken) -> bool {
        if let Some(token) = self.peek() {
            if std::mem::discriminant(token) == std::mem::discriminant(expected) {
                self.pos += 1;
                return true;
            }
        }
        false
    }

    fn next(&mut self) -> Option<FormulaToken> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn peek(&self) -> Option<&FormulaToken> {
        self.tokens.get(self.pos)
    }

    fn next_starts_factor(&self) -> bool {
        matches!(
            self.peek(),
            Some(FormulaToken::Number(..))
                | Some(FormulaToken::Ident(_))
                | Some(FormulaToken::LParen)
        )
    }
}

pub(super) fn parse_formula_value(formula: &Formula) -> Result<ParsedFormula, EvalError> {
    let tokens = tokenize_formula(&formula.raw, &formula.dialect)?;
    let eq_index = find_top_level_eq(&tokens)?;
    let (expr_tokens, vars) = if let Some(eq_index) = eq_index {
        if eq_index == 0 || eq_index + 1 >= tokens.len() {
            return Err(EvalError::Message(
                "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
            ));
        }
        let lhs = &tokens[..eq_index];
        let rhs = tokens[eq_index + 1..].to_vec();
        if lhs.len() != 1 {
            return Err(EvalError::Message(
                "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
            ));
        }
        match &lhs[0] {
            FormulaToken::Ident(_) => {}
            _ => {
                return Err(EvalError::Message(
                    "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
                ))
            }
        }
        (rhs, BTreeSet::new())
    } else {
        (tokens, BTreeSet::new())
    };
    let mut parser = FormulaParser::new(expr_tokens, formula.dialect.clone());
    parser.vars = vars;
    let expr = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() {
        return Err(EvalError::Message("FATAL:FORMULA_SYNTAX".to_string()));
    }
    Ok(ParsedFormula {
        expr,
        vars: parser.vars,
    })
}

fn parse_formula_with_vars(
    body: &str,
    dialect: &FormulaDialect,
) -> Result<(Option<String>, FormulaExpr, BTreeSet<String>), EvalError> {
    let tokens = tokenize_formula(body, dialect)?;
    let eq_index = find_top_level_eq(&tokens)?;
    let (expr_tokens, assign_name) = if let Some(eq_index) = eq_index {
        if eq_index == 0 || eq_index + 1 >= tokens.len() {
            return Err(EvalError::Message(
                "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
            ));
        }
        let lhs = &tokens[..eq_index];
        if lhs.len() != 1 {
            return Err(EvalError::Message(
                "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
            ));
        }
        let FormulaToken::Ident(name) = &lhs[0] else {
            return Err(EvalError::Message(
                "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
            ));
        };
        (tokens[eq_index + 1..].to_vec(), Some(name.clone()))
    } else {
        (tokens, None)
    };
    let mut parser = FormulaParser::new(expr_tokens, dialect.clone());
    let expr = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() {
        return Err(EvalError::Message("FATAL:FORMULA_SYNTAX".to_string()));
    }
    Ok((assign_name, expr, parser.vars))
}

/// Check the same formula grammar used at execution before admitting a registered
/// public body. The caller separately proves and seals each supplied 8셈수 value.
pub(crate) fn closed_public_binary64_formula(
    formula: &Formula,
    bindings: &BTreeSet<String>,
) -> bool {
    if !formula.explicit_tag || !matches!(formula.dialect, FormulaDialect::Ascii)
        || formula.raw.len() > 256 || bindings.is_empty()
    {
        return false;
    }
    let Ok((None, expr, variables)) = parse_formula_with_vars(&formula.raw, &formula.dialect) else {
        return false;
    };
    variables == *bindings && is_public_binary64_formula_expr(&expr, 0)
}

fn is_public_binary64_formula_expr(expr: &FormulaExpr, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    match expr {
        FormulaExpr::Number(_) | FormulaExpr::ExactNumber { .. } | FormulaExpr::Var(_) => true,
        FormulaExpr::Unary { op, expr } => matches!(op, FormulaOp::Add | FormulaOp::Sub)
            && is_public_binary64_formula_expr(expr, depth + 1),
        FormulaExpr::Binary { op, left, right } =>
            matches!(op, FormulaOp::Add | FormulaOp::Sub | FormulaOp::Mul | FormulaOp::Div)
                && is_public_binary64_formula_expr(left, depth + 1)
                && is_public_binary64_formula_expr(right, depth + 1),
        FormulaExpr::Func { name, args } => matches!(name.as_str(), "sqrt" | "ln" | "sin" | "cos")
            && matches!(args.as_slice(), [arg] if is_public_binary64_formula_expr(arg, depth + 1)),
    }
}

pub(super) fn analyze_formula_for_transform(formula: &Formula) -> Result<FormulaAnalysis, EvalError> {
    let (assign_name, expr, mut vars) = parse_formula_with_vars(&formula.raw, &formula.dialect)?;
    if let Some(name) = &assign_name {
        vars.remove(name);
    }
    Ok(FormulaAnalysis {
        assign_name,
        expr,
        vars,
    })
}

pub(super) fn format_formula_body(body: &str, dialect: &FormulaDialect) -> Result<String, EvalError> {
    let (assign_name, expr, _) = parse_formula_with_vars(body, dialect)?;
    let expr_text = format_formula_expr(&expr, 0);
    if let Some(assign) = assign_name {
        Ok(format!("{} = {}", assign, expr_text))
    } else {
        Ok(expr_text)
    }
}

pub(super) fn format_formula_expr(expr: &FormulaExpr, parent_prec: u8) -> String {
    render_formula_expr(expr, parent_prec, false)
}

/// The symbolic kernel accepts integers and rational division. Lower a
/// decimal leaf to a parenthesized exact fraction before crossing that boundary.
pub(super) fn format_symbolic_formula_expr(expr: &FormulaExpr) -> String {
    render_formula_expr(expr, 0, true)
}

fn render_formula_expr(expr: &FormulaExpr, parent_prec: u8, symbolic: bool) -> String {
    match expr {
        FormulaExpr::Number(value) => value.value.canonical_decimal_text(),
        FormulaExpr::ExactNumber { text, value } => {
            if !symbolic {
                text.clone()
            } else if value.is_integer() {
                value.numer().to_string()
            } else {
                format!("({}/{})", value.numer(), value.denom())
            }
        }
        FormulaExpr::Var(name) => name.clone(),
        FormulaExpr::Func { name, args } => {
            let rendered = args
                .iter()
                .map(|arg| render_formula_expr(arg, 0, symbolic))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{}({})", name, rendered)
        }
        FormulaExpr::Unary {
            op: FormulaOp::Sub,
            expr,
        } => {
            let inner = render_formula_expr(expr, 3, symbolic);
            // Only the base of a power asks for more than 3: `(-x)^2` is not `-x^2`.
            if parent_prec > 3 { format!("(-{})", inner) } else { format!("-{}", inner) }
        }
        FormulaExpr::Unary { expr, .. } => render_formula_expr(expr, parent_prec, symbolic),
        FormulaExpr::Binary { op, left, right } => {
            let (prec, op_str, spaced, right_assoc) = match op {
                FormulaOp::Add => (1, "+", true, false),
                FormulaOp::Sub => (1, "-", true, false),
                FormulaOp::Mul => (2, "*", false, false),
                FormulaOp::Div => (2, "/", false, false),
                FormulaOp::Mod => (2, "%", false, false),
                FormulaOp::Pow => (3, "^", false, true),
            };
            let (left_prec, right_prec) = if right_assoc {
                (prec + 1, prec)
            } else {
                (prec, prec + 1)
            };
            let left_str = render_formula_expr(left, left_prec, symbolic);
            let right_str = render_formula_expr(right, right_prec, symbolic);
            let joined = if spaced {
                format!("{} {} {}", left_str, op_str, right_str)
            } else {
                format!("{}{}{}", left_str, op_str, right_str)
            };
            if prec < parent_prec {
                format!("({})", joined)
            } else {
                joined
            }
        }
    }
}

pub(super) fn expect_formula_transform(
    values: &[Value],
    label: &'static str,
) -> Result<(Formula, FormulaTransformOptions), EvalError> {
    if values.is_empty() || values.len() > 2 {
        return Err(EvalError::Message(
            "formula[, variable|options]".to_string(),
        ));
    }
    let formula = match &values[0] {
        Value::Formula(value) => value.clone(),
        _ => {
            return Err(EvalError::Message(format!(
                "{}{particle} 수식값 인자가 필요합니다",
                label,
                particle = ddonirang_lang::name_particle(&label, "는")
            )))
        }
    };
    if values.len() == 1 {
        return Ok((formula, FormulaTransformOptions::default()));
    }
    let options = parse_formula_transform_arg(&values[1], label)?;
    Ok((formula, options))
}

pub(super) fn expect_single_formula(values: &[Value], label: &'static str) -> Result<Formula, EvalError> {
    if values.len() != 1 {
        return Err(EvalError::Message(format!(
            "{label}{particle} 수식값 인자 1개를 받습니다",
            particle = ddonirang_lang::name_particle(&label, "는")
        )));
    }
    match &values[0] {
        Value::Formula(value) => Ok(value.clone()),
        _ => Err(EvalError::Message(format!(
            "{label}{particle} 수식값 인자가 필요합니다",
            particle = ddonirang_lang::name_particle(&label, "는")
        ))),
    }
}

pub(super) fn expect_two_formulas(
    values: &[Value],
    label: &'static str,
) -> Result<(Formula, Formula), EvalError> {
    if values.len() != 2 {
        return Err(EvalError::Message(format!(
            "{label}{particle} 수식값 인자 2개를 받습니다",
            particle = ddonirang_lang::name_particle(&label, "는")
        )));
    }
    let left = match &values[0] {
        Value::Formula(value) => value.clone(),
        _ => {
            return Err(EvalError::Message(format!(
                "{label} 왼쪽은 수식값이어야 합니다"
            )))
        }
    };
    let right = match &values[1] {
        Value::Formula(value) => value.clone(),
        _ => {
            return Err(EvalError::Message(format!(
                "{label} 오른쪽은 수식값이어야 합니다"
            )))
        }
    };
    Ok((left, right))
}

fn parse_formula_transform_arg(
    value: &Value,
    label: &'static str,
) -> Result<FormulaTransformOptions, EvalError> {
    match value {
        Value::String(_) => Ok(FormulaTransformOptions {
            var_name: Some(parse_formula_var_name(value, label)?),
            ..FormulaTransformOptions::default()
        }),
        Value::Pack(pack) => parse_formula_transform_pack(pack, label),
        _ => Err(EvalError::Message(
            "string variable or pack options".to_string(),
        )),
    }
}

fn parse_formula_transform_pack(
    pack: &BTreeMap<String, Value>,
    label: &'static str,
) -> Result<FormulaTransformOptions, EvalError> {
    let mut options = FormulaTransformOptions::default();
    for key in pack.keys() {
        match key.as_str() {
            "변수" | "차수" | "상수포함" => {}
            _ => {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_UNSUPPORTED_OPTION: {} 옵션을 지원하지 않습니다",
                    key
                )))
            }
        }
    }

    if let Some(value) = pack.get("변수") {
        if !matches!(value, Value::None) {
            options.var_name = Some(parse_formula_var_name(value, label)?);
        }
    }
    if let Some(value) = pack.get("차수") {
        if !matches!(value, Value::None) {
            let order = expect_int_strict(value)?;
            if order < 1 {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_BAD_ORDER: {} 차수는 1 이상이어야 합니다",
                    label
                )));
            }
            options.order = Some(order);
        }
    }
    if let Some(value) = pack.get("상수포함") {
        if !matches!(value, Value::None) {
            let include = match value {
                Value::Bool(flag) => *flag,
                _ => {
                    return Err(EvalError::Message(
                        "상수포함은 참/거짓이어야 합니다".to_string(),
                    ))
                }
            };
            options.include_const = Some(include);
        }
    }
    Ok(options)
}

fn parse_formula_var_name(value: &Value, label: &'static str) -> Result<String, EvalError> {
    let raw = match value {
        Value::String(text) => text.clone(),
        _ => {
            return Err(EvalError::Message(format!(
                "{} 변수 이름이 글이어야 합니다",
                label
            )))
        }
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(EvalError::Message(format!(
            "{} 변수 이름이 비어 있습니다",
            label
        )));
    }
    Ok(trimmed.trim_start_matches('#').to_string())
}

pub(super) fn expect_int_strict(value: &Value) -> Result<i64, EvalError> {
    match value {
        Value::Fixed64(n) => {
            if n.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(n.int_part())
        }
        Value::Unit(unit) if unit.is_dimensionless() => {
            if unit.value.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(unit.value.int_part())
        }
        _ => Err("정수 값이 필요합니다".to_string().into()),
    }
}

pub(super) fn transform_formula_value(
    formula: Formula,
    options: FormulaTransformOptions,
    call_name: &'static str,
    label: &'static str,
) -> Result<Formula, EvalError> {
    transform_formula_with_status(formula, options, call_name, label).map(|(value, _)| value)
}

pub(super) fn transform_formula_with_status(
    formula: Formula,
    options: FormulaTransformOptions,
    call_name: &'static str,
    label: &'static str,
) -> Result<(Formula, bool), EvalError> {
    let dialect = formula.dialect.clone();
    if !matches!(dialect, FormulaDialect::Ascii) {
        return Err(EvalError::Message(format!(
            "{}{particle} #ascii 수식만 지원합니다",
            label,
            particle = ddonirang_lang::name_particle(&label, "는")
        )));
    }

    let analysis = analyze_formula_for_transform(&formula)?;
    let vars = analysis.vars.clone();
    let needs_var = matches!(call_name, "diff" | "int");
    let var_name = if needs_var {
        let var_name = match options.var_name {
            Some(name) => {
                if !vars.contains(&name) {
                    return Err(EvalError::Message(format!(
                        "E_CALC_FREEVAR_NOT_FOUND: {} 변수 '{}'{particle} 수식에 없습니다",
                        label, name,
                        particle = ddonirang_lang::name_particle(&name, "가")
                    )));
                }
                name
            }
            None => infer_single_var(&vars, label)?,
        };
        ensure_formula_ident(&var_name, &dialect, label)?;
        var_name
    } else {
        String::new()
    };

    if call_name == "diff" && options.include_const.is_some() {
        return Err(EvalError::Message(
            "E_CALC_TRANSFORM_UNSUPPORTED_OPTION: 미분하기는 상수포함을 지원하지 않습니다"
                .to_string(),
        ));
    }
    if call_name == "int" && options.order.is_some() {
        return Err(EvalError::Message(
            "E_CALC_TRANSFORM_UNSUPPORTED_OPTION: 적분하기는 차수를 지원하지 않습니다".to_string(),
        ));
    }

    let expr_text = format_symbolic_formula_expr(&analysis.expr);
    let mut applied = true;
    let expr_text = match call_name {
        "simplify" => ddonirang_symbolic::simplify(&expr_text),
        "expand" => ddonirang_symbolic::expand(&expr_text),
        "factor" => ddonirang_symbolic::factor_with_status(&expr_text).map(|(text, matched)| {
            applied = matched;
            text
        }),
        "diff" => {
            let mut out = expr_text;
            let order = options.order.unwrap_or(1);
            for _ in 0..order {
                out = ddonirang_symbolic::diff(&out, &var_name)
                    .map_err(|err| symbolic_formula_error(call_name, err))?;
            }
            Ok(out)
        }
        "int" => ddonirang_symbolic::integrate(&expr_text, &var_name),
        _ => Err(format!("E_SYMBOLIC_UNKNOWN_TRANSFORM {call_name}")),
    };
    let mut expr_text = expr_text.map_err(|err| symbolic_formula_error(call_name, err))?;
    if call_name == "int" && options.include_const.unwrap_or(false) {
        expr_text = format!("{} + C", expr_text);
    }

    let body = if let Some(assign) = analysis.assign_name {
        format!("{} = {}", assign, expr_text)
    } else {
        expr_text
    };
    let formatted = format_formula_body(&body, &dialect)?;
    Ok((Formula {
        raw: formatted,
        dialect,
        explicit_tag: formula.explicit_tag,
    }, applied))
}

pub(super) fn symbolic_formula_error(call_name: &str, message: String) -> EvalError {
    let label = match call_name {
        "simplify" => "정리하기",
        "expand" => "전개하기",
        "factor" => "인수분해하기",
        "diff" => "미분하기",
        "int" => "적분하기",
        "equiv" => "동치인가",
        _ => "수식변환",
    };
    EvalError::Message(format!(
        "E_SYMBOLIC_FORMULA_UNSUPPORTED: {label} ({message})"
    ))
}

/// The symbolic kernel compares right-hand sides only, so `y = x + 1` and
/// `z = x + 1` must be stopped before their names are dropped.
fn require_same_formula_name(
    left: &FormulaAnalysis,
    right: &FormulaAnalysis,
    label: &str,
) -> Result<(), EvalError> {
    if left.assign_name == right.assign_name {
        return Ok(());
    }
    let shown = |name: &Option<String>| match name {
        Some(name) => format!("`{name} =`"),
        None => "이름 없음".to_string(),
    };
    Err(EvalError::Message(format!(
        "E_SYMBOLIC_FORMULA_UNSUPPORTED: {label} (두 수식의 이름이 다릅니다: 왼쪽 {}, 오른쪽 {}. 식만 견주려면 두 수식에서 `이름 =`을 빼고 오른쪽 식만 적으세요)",
        shown(&left.assign_name),
        shown(&right.assign_name)
    )))
}

pub(super) fn symbolic_formulas_equivalent(left: &Formula, right: &Formula) -> Result<bool, EvalError> {
    if !matches!(left.dialect, FormulaDialect::Ascii)
        || !matches!(right.dialect, FormulaDialect::Ascii)
    {
        return Err(EvalError::Message(
            "동치인가는 #ascii 수식만 지원합니다".to_string(),
        ));
    }
    let left_analysis = analyze_formula_for_transform(left)?;
    let right_analysis = analyze_formula_for_transform(right)?;
    require_same_formula_name(&left_analysis, &right_analysis, "동치인가")?;
    let left_text = format_symbolic_formula_expr(&left_analysis.expr);
    let right_text = format_symbolic_formula_expr(&right_analysis.expr);
    ddonirang_symbolic::equivalent(&left_text, &right_text)
        .map_err(|err| symbolic_formula_error("equiv", err))
}

pub(super) fn verify_symbolic_assertion(left: &Formula, right: &Formula) -> Result<bool, String> {
    if !matches!(left.dialect, FormulaDialect::Ascii)
        || !matches!(right.dialect, FormulaDialect::Ascii)
    {
        return Err("세움 symbolic bridge는 #ascii 수식만 지원합니다".to_string());
    }
    let left_analysis = analyze_formula_for_transform(left).map_err(|err| err.message())?;
    let right_analysis = analyze_formula_for_transform(right).map_err(|err| err.message())?;
    require_same_formula_name(&left_analysis, &right_analysis, "세움")
        .map_err(|err| err.message())?;
    let left_text = format_symbolic_formula_expr(&left_analysis.expr);
    let right_text = format_symbolic_formula_expr(&right_analysis.expr);
    let cert = ddonirang_symbolic::prove_equivalent(&left_text, &right_text)
        .map_err(|err| symbolic_formula_error("equiv", err).message())?;
    let cert_value = serde_json::to_value(&cert)
        .map_err(|err| format!("proof certificate serialize failed: {err}"))?;
    let report = ddonirang_proof::verify_value(&cert_value)
        .map_err(|err| format!("proof verify failed: {err}"))?;
    Ok(report.valid && cert.equivalent)
}

pub(super) fn parse_symbolic_equivalence_assertion(raw: &str) -> Option<(Formula, Formula)> {
    let body = trim_seum_wrapper(raw.trim());
    let eq_idx = find_top_level_equivalence_eq(body)?;
    let left = parse_formula_literal_text(body[..eq_idx].trim())?;
    let right = parse_formula_literal_text(body[eq_idx + 1..].trim())?;
    Some((left, right))
}

pub(super) fn parse_symbolic_relation_assertion(raw: &str) -> Option<(Formula, Formula)> {
    let body = trim_seum_wrapper(raw.trim());
    let eq_idx = body.find("=:=")?;
    let left = parse_formula_literal_text(body[..eq_idx].trim())?;
    let right = parse_formula_literal_text(body[eq_idx + 3..].trim())?;
    Some((left, right))
}

fn trim_seum_wrapper(raw: &str) -> &str {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("세움") else {
        return trimmed;
    };
    let rest = rest.trim_start();
    if !rest.starts_with('{') || !rest.ends_with('}') {
        return trimmed;
    }
    rest[1..rest.len().saturating_sub(1)].trim()
}

fn find_top_level_equivalence_eq(raw: &str) -> Option<usize> {
    let mut brace_depth = 0i32;
    let mut paren_depth = 0i32;
    for (idx, ch) in raw.char_indices() {
        match ch {
            '{' => brace_depth += 1,
            '}' => brace_depth -= 1,
            '(' => paren_depth += 1,
            ')' => paren_depth -= 1,
            '=' if brace_depth == 0 && paren_depth == 0 => {
                // Both equals signs in =:= belong to the relation assertion.
                if !raw[idx..].starts_with("=:=") && !raw[..idx].ends_with("=:") {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_formula_literal_text(raw: &str) -> Option<Formula> {
    let text = raw.trim().trim_end_matches('.').trim();
    let dialect = if text.contains("#ascii1") {
        FormulaDialect::Ascii1
    } else if text.contains("#ascii") {
        FormulaDialect::Ascii
    } else if text.contains("#latex") {
        FormulaDialect::Latex
    } else {
        return None;
    };
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(Formula {
        raw: text[start + 1..end].trim().to_string(),
        dialect,
        explicit_tag: true,
    })
}

fn solve_binding_from_value(value: &Value) -> Result<ddonirang_symbolic::SolveBinding, EvalError> {
    let Some(exact) = exact_numeric_from_value(value)? else {
        return Err("세움 relation binding은 exact numeric이어야 합니다"
            .to_string()
            .into());
    };
    Ok(ddonirang_symbolic::SolveBinding {
        numerator: exact.value.numer().to_string(),
        denominator: exact.value.denom().to_string(),
    })
}

pub(super) fn solve_bindings_from_hashmap(
    bindings: &HashMap<String, Value>,
) -> Result<BTreeMap<String, ddonirang_symbolic::SolveBinding>, EvalError> {
    let mut out = BTreeMap::new();
    for (name, value) in bindings {
        out.insert(name.clone(), solve_binding_from_value(value)?);
    }
    Ok(out)
}

pub(super) fn eval_symbolic_proof_tactic_with_meter(
    values: &[Value],
    work_cost: Option<&Rc<RefCell<WorkCostMeter>>>,
) -> Result<BTreeMap<String, Value>, EvalError> {
    if values.len() == 1 {
        let Value::Pack(pack) = &values[0] else {
            return Err(EvalError::Message(
                "증명하기는 묶음 인자가 필요합니다".to_string(),
            ));
        };
        if let Some(relation_value) = find_pack_value(pack, &["관계", "relation", "식", "equation"])
        {
            let relations = extract_relation_texts_from_value(relation_value)?;
            if let Some(bindings_value) = find_pack_value(pack, &["해", "bindings", "값들"]) {
                let Value::Pack(bindings_pack) = bindings_value else {
                    return Err("증명하기 해는 묶음이어야 합니다".to_string().into());
                };
                let bindings = solve_bindings_from_pack(bindings_pack)?;
                if let Some(work_cost) = work_cost {
                    work_cost
                        .borrow_mut()
                        .charge_solver_evaluations(relations.len() as u64)?;
                }
                let verified = ddonirang_symbolic::relation_system_holds(&relations, &bindings)
                    .map_err(|err| symbolic_formula_error("equiv", err))?;
                let mut fields = BTreeMap::new();
                fields.insert("검증".to_string(), Value::Bool(verified));
                fields.insert(
                    "종류".to_string(),
                    Value::String("relation_solve_consistency".to_string()),
                );
                fields.insert(
                    "관계수".to_string(),
                    Value::Fixed64(Fixed64::from_i64(relations.len() as i64)),
                );
                return Ok(fields);
            }
            if relations.len() != 1 {
                return Err("증명하기 relation proof는 단일 관계만 지원합니다"
                    .to_string()
                    .into());
            }
            if let Some(work_cost) = work_cost {
                work_cost.borrow_mut().charge_solver_evaluations(1)?;
            }
            let cert = ddonirang_symbolic::prove_equivalent(&relations[0].0, &relations[0].1)
                .map_err(|err| symbolic_formula_error("equiv", err))?;
            let cert_value = serde_json::to_value(&cert).map_err(|err| {
                EvalError::Message(format!("proof certificate serialize failed: {err}"))
            })?;
            let report = ddonirang_proof::verify_value(&cert_value)
                .map_err(|err| EvalError::Message(format!("proof verify failed: {err}")))?;
            let mut fields = BTreeMap::new();
            fields.insert(
                "검증".to_string(),
                Value::Bool(report.valid && cert.equivalent),
            );
            fields.insert(
                "종류".to_string(),
                Value::String("relation_equivalence".to_string()),
            );
            fields.insert("증거".to_string(), Value::String(cert.certificate_hash));
            fields.insert("왼쪽정본".to_string(), Value::String(cert.lhs_canonical));
            fields.insert("오른쪽정본".to_string(), Value::String(cert.rhs_canonical));
            return Ok(fields);
        }
    }

    let (left, right) = if values.len() == 2 {
        expect_two_formulas(values, "증명하기")?
    } else {
        if values.len() != 1 {
            return Err(EvalError::Message(
                "증명하기는 증명요청 묶음 1개를 받습니다".to_string(),
            ));
        }
        let Value::Pack(pack) = &values[0] else {
            return Err(EvalError::Message(
                "증명하기는 묶음 인자가 필요합니다".to_string(),
            ));
        };
        let left = find_pack_formula(pack, &["왼쪽", "left", "lhs"])
            .ok_or_else(|| EvalError::Message("증명하기 왼쪽 수식이 없습니다".to_string()))?;
        let right = find_pack_formula(pack, &["오른쪽", "right", "rhs"])
            .ok_or_else(|| EvalError::Message("증명하기 오른쪽 수식이 없습니다".to_string()))?;
        (left, right)
    };
    if !matches!(left.dialect, FormulaDialect::Ascii)
        || !matches!(right.dialect, FormulaDialect::Ascii)
    {
        return Err(EvalError::Message(
            "증명하기는 #ascii 수식만 지원합니다".to_string(),
        ));
    }
    let left_analysis = analyze_formula_for_transform(&left)?;
    let right_analysis = analyze_formula_for_transform(&right)?;
    require_same_formula_name(&left_analysis, &right_analysis, "증명하기")?;
    let left_text = format_symbolic_formula_expr(&left_analysis.expr);
    let right_text = format_symbolic_formula_expr(&right_analysis.expr);
    if let Some(work_cost) = work_cost {
        work_cost.borrow_mut().charge_solver_evaluations(1)?;
    }
    let cert = ddonirang_symbolic::prove_equivalent(&left_text, &right_text)
        .map_err(|err| symbolic_formula_error("equiv", err))?;
    let cert_value = serde_json::to_value(&cert)
        .map_err(|err| EvalError::Message(format!("proof certificate serialize failed: {err}")))?;
    let report = ddonirang_proof::verify_value(&cert_value)
        .map_err(|err| EvalError::Message(format!("proof verify failed: {err}")))?;
    let mut fields = BTreeMap::new();
    fields.insert(
        "검증".to_string(),
        Value::Bool(report.valid && cert.equivalent),
    );
    fields.insert(
        "종류".to_string(),
        Value::String("symbolic_equivalence".to_string()),
    );
    fields.insert("증거".to_string(), Value::String(cert.certificate_hash));
    fields.insert("왼쪽정본".to_string(), Value::String(cert.lhs_canonical));
    fields.insert("오른쪽정본".to_string(), Value::String(cert.rhs_canonical));
    Ok(fields)
}

#[cfg(test)]
fn eval_symbolic_proof_tactic(values: &[Value]) -> Result<BTreeMap<String, Value>, EvalError> {
    eval_symbolic_proof_tactic_with_meter(values, None)
}

fn find_pack_value<'a>(pack: &'a BTreeMap<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    for key in keys {
        if let Some(value) = pack.get(*key) {
            return Some(value);
        }
    }
    None
}

fn find_pack_formula(pack: &BTreeMap<String, Value>, keys: &[&str]) -> Option<Formula> {
    keys.iter().find_map(|key| match pack.get(*key) {
        Some(Value::Formula(formula)) => Some(formula.clone()),
        _ => None,
    })
}

fn solve_bindings_from_pack(
    pack: &BTreeMap<String, Value>,
) -> Result<BTreeMap<String, ddonirang_symbolic::SolveBinding>, EvalError> {
    let mut out = BTreeMap::new();
    for (name, value) in pack {
        out.insert(name.clone(), solve_binding_from_value(value)?);
    }
    Ok(out)
}

fn extract_relation_texts_from_value(value: &Value) -> Result<Vec<(String, String)>, EvalError> {
    match value {
        Value::Pack(_) => {
            let relation = expect_single_equation_relation(value)?;
            let left = match relation.get(RELATION_LEFT_FIELD) {
                Some(Value::Formula(formula)) => relation_formula_text(formula)?,
                _ => return Err("equation relation이 필요합니다".to_string().into()),
            };
            let right = match relation.get(RELATION_RIGHT_FIELD) {
                Some(Value::Formula(formula)) => relation_formula_text(formula)?,
                _ => return Err("equation relation이 필요합니다".to_string().into()),
            };
            Ok(vec![(left, right)])
        }
        Value::List(list) => {
            let mut out = Vec::new();
            for item in list {
                out.extend(extract_relation_texts_from_value(item)?);
            }
            Ok(out)
        }
        _ => Err("equation relation이 필요합니다".to_string().into()),
    }
}

fn diff_formula_expr(
    expr: &FormulaExpr,
    var: &str,
    label: &'static str,
) -> Result<FormulaExpr, EvalError> {
    use FormulaExpr::*;
    use FormulaOp::*;

    let d = match expr {
        Number(_) | ExactNumber { .. } => num_zero(),
        Var(name) => {
            if name == var {
                num_one()
            } else {
                num_zero()
            }
        }
        Unary { op: Sub, expr } => unary_sub(diff_formula_expr(expr, var, label)?),
        Unary { expr, .. } => diff_formula_expr(expr, var, label)?,
        Binary {
            op: Add,
            left,
            right,
        } => add(
            diff_formula_expr(left, var, label)?,
            diff_formula_expr(right, var, label)?,
        ),
        Binary {
            op: Sub,
            left,
            right,
        } => sub(
            diff_formula_expr(left, var, label)?,
            diff_formula_expr(right, var, label)?,
        ),
        Binary {
            op: Mul,
            left,
            right,
        } => {
            let dl = diff_formula_expr(left, var, label)?;
            let dr = diff_formula_expr(right, var, label)?;
            add(
                mul(dl, right.as_ref().clone()),
                mul(left.as_ref().clone(), dr),
            )
        }
        Binary {
            op: Div,
            left,
            right,
        } => {
            let dl = diff_formula_expr(left, var, label)?;
            let dr = diff_formula_expr(right, var, label)?;
            let num = sub(
                mul(dl, right.as_ref().clone()),
                mul(left.as_ref().clone(), dr),
            );
            let denom = pow(right.as_ref().clone(), num_i(2));
            div(num, denom)
        }
        Binary {
            op: Pow,
            left,
            right,
        } => {
            if let Some(exp) = number_as_int(right) {
                if exp == 0 {
                    num_zero()
                } else {
                    let coeff = num_i(exp);
                    let pow_expr = pow(left.as_ref().clone(), num_i(exp - 1));
                    let dl = diff_formula_expr(left, var, label)?;
                    mul(coeff, mul(pow_expr, dl))
                }
            } else {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 거듭제곱 미분을 지원하지 않습니다",
                    label,
                    particle = ddonirang_lang::name_particle(&label, "는")
                )));
            }
        }
        Binary { op: Mod, .. } => {
            return Err(EvalError::Message(format!(
                "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 나머지 미분을 지원하지 않습니다",
                label,
                particle = ddonirang_lang::name_particle(&label, "는")
            )));
        }
        Func { name, args } => {
            let Some(first) = args.first() else {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 빈 함수 미분을 지원하지 않습니다",
                    label,
                    particle = ddonirang_lang::name_particle(&label, "는")
                )));
            };
            let du = diff_formula_expr(first, var, label)?;
            match name.as_str() {
                "sin" => mul(func("cos", vec![first.clone()]), du),
                "cos" => mul(unary_sub(func("sin", vec![first.clone()])), du),
                "tan" => {
                    let cos_u = func("cos", vec![first.clone()]);
                    let denom = pow(cos_u, num_i(2));
                    div(du, denom)
                }
                "exp" => mul(func("exp", vec![first.clone()]), du),
                "ln" => div(du, first.clone()),
                "log10" => {
                    let denom = mul(first.clone(), num_ln10()?);
                    div(du, denom)
                }
                "log2" => {
                    let denom = mul(first.clone(), num_ln2()?);
                    div(du, denom)
                }
                "sqrt" => {
                    let denom = mul(num_i(2), func("sqrt", vec![first.clone()]));
                    div(du, denom)
                }
                _ => {
                    return Err(EvalError::Message(format!(
                        "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 함수 '{}' 미분을 지원하지 않습니다",
                        label, name,
                        particle = ddonirang_lang::name_particle(&label, "는")
                    )))
                }
            }
        }
    };
    Ok(d)
}

fn integrate_formula_expr(
    expr: &FormulaExpr,
    var: &str,
    label: &'static str,
) -> Result<FormulaExpr, EvalError> {
    use FormulaExpr::*;
    use FormulaOp::*;

    if !expr_contains_var(expr, var) {
        return Ok(mul(expr.clone(), Var(var.to_string())));
    }

    let out = match expr {
        Number(_) | ExactNumber { .. } => mul(expr.clone(), Var(var.to_string())),
        Var(name) => {
            if name == var {
                div(pow(Var(var.to_string()), num_i(2)), num_i(2))
            } else {
                mul(expr.clone(), Var(var.to_string()))
            }
        }
        Unary { op: Sub, expr } => unary_sub(integrate_formula_expr(expr, var, label)?),
        Unary { expr, .. } => integrate_formula_expr(expr, var, label)?,
        Binary {
            op: Add,
            left,
            right,
        } => add(
            integrate_formula_expr(left, var, label)?,
            integrate_formula_expr(right, var, label)?,
        ),
        Binary {
            op: Sub,
            left,
            right,
        } => sub(
            integrate_formula_expr(left, var, label)?,
            integrate_formula_expr(right, var, label)?,
        ),
        Binary {
            op: Mul,
            left,
            right,
        } => {
            if !expr_contains_var(left, var) {
                mul(
                    left.as_ref().clone(),
                    integrate_formula_expr(right, var, label)?,
                )
            } else if !expr_contains_var(right, var) {
                mul(
                    right.as_ref().clone(),
                    integrate_formula_expr(left, var, label)?,
                )
            } else if let Some(exp) = detect_var_power(expr, var) {
                let next = exp + 1;
                let num = pow(Var(var.to_string()), num_i(next));
                div(num, num_i(next))
            } else {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 곱셈 적분을 지원하지 않습니다",
                    label,
                    particle = ddonirang_lang::name_particle(&label, "는")
                )));
            }
        }
        Binary {
            op: Pow,
            left,
            right,
        } => {
            if let (FormulaExpr::Var(name), Some(exp)) = (&**left, number_as_int(right)) {
                if name == var && exp != -1 {
                    let next = exp + 1;
                    let num = pow(Var(var.to_string()), num_i(next));
                    div(num, num_i(next))
                } else {
                    return Err(EvalError::Message(format!(
                        "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 거듭제곱 적분을 지원하지 않습니다",
                        label,
                        particle = ddonirang_lang::name_particle(&label, "는")
                    )));
                }
            } else {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 거듭제곱 적분을 지원하지 않습니다",
                    label,
                    particle = ddonirang_lang::name_particle(&label, "는")
                )));
            }
        }
        Binary { op: Div, .. } | Binary { op: Mod, .. } => {
            return Err(EvalError::Message(format!(
                "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 나눗셈 적분을 지원하지 않습니다",
                label,
                particle = ddonirang_lang::name_particle(&label, "는")
            )));
        }
        Func { name, args } => {
            let Some(first) = args.first() else {
                return Err(EvalError::Message(format!(
                    "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 빈 함수 적분을 지원하지 않습니다",
                    label,
                    particle = ddonirang_lang::name_particle(&label, "는")
                )));
            };
            match name.as_str() {
                "sin" => unary_sub(func("cos", vec![first.clone()])),
                "cos" => func("sin", vec![first.clone()]),
                "exp" => func("exp", vec![first.clone()]),
                _ => {
                    return Err(EvalError::Message(format!(
                        "E_CALC_TRANSFORM_UNSUPPORTED: {}{particle} 함수 '{}' 적분을 지원하지 않습니다",
                        label, name,
                        particle = ddonirang_lang::name_particle(&label, "는")
                    )))
                }
            }
        }
    };
    Ok(out)
}

fn expr_contains_var(expr: &FormulaExpr, var: &str) -> bool {
    match expr {
        FormulaExpr::Var(name) => name == var,
        FormulaExpr::Number(_) | FormulaExpr::ExactNumber { .. } => false,
        FormulaExpr::Func { args, .. } => args.iter().any(|arg| expr_contains_var(arg, var)),
        FormulaExpr::Unary { expr, .. } => expr_contains_var(expr, var),
        FormulaExpr::Binary { left, right, .. } => {
            expr_contains_var(left, var) || expr_contains_var(right, var)
        }
    }
}

fn detect_var_power(expr: &FormulaExpr, var: &str) -> Option<i64> {
    match expr {
        FormulaExpr::Var(name) if name == var => Some(1),
        FormulaExpr::Binary {
            op: FormulaOp::Pow,
            left,
            right,
        } => {
            if let FormulaExpr::Var(name) = &**left {
                if name == var {
                    return number_as_int(right);
                }
            }
            None
        }
        FormulaExpr::Binary {
            op: FormulaOp::Mul,
            left,
            right,
        } => {
            if let (Some(a), Some(b)) = (detect_var_power(left, var), detect_var_power(right, var))
            {
                return Some(a + b);
            }
            if let (Some(a), FormulaExpr::Var(name)) = (detect_var_power(left, var), &**right) {
                if name == var {
                    return Some(a + 1);
                }
            }
            if let (FormulaExpr::Var(name), Some(b)) = (&**left, detect_var_power(right, var)) {
                if name == var {
                    return Some(b + 1);
                }
            }
            None
        }
        _ => None,
    }
}

fn number_as_int(expr: &FormulaExpr) -> Option<i64> {
    match expr {
        FormulaExpr::ExactNumber { value, .. } if value.is_integer() => value.numer().to_i64(),
        FormulaExpr::Number(value) if value.dim == UnitDim::NONE => {
            if value.value.frac_part() == 0 {
                Some(value.value.int_part())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn num_zero() -> FormulaExpr {
    FormulaExpr::Number(UnitValue {
        value: Fixed64::from_i64(0),
        dim: UnitDim::NONE,
    })
}

fn num_one() -> FormulaExpr {
    FormulaExpr::Number(UnitValue {
        value: Fixed64::from_i64(1),
        dim: UnitDim::NONE,
    })
}

fn num_i(value: i64) -> FormulaExpr {
    FormulaExpr::Number(UnitValue {
        value: Fixed64::from_i64(value),
        dim: UnitDim::NONE,
    })
}

pub(super) fn num_ln10() -> Result<FormulaExpr, EvalError> {
    Ok(FormulaExpr::Number(UnitValue {
        value: fixed64_from_host_f64_checked(libm::log(10.0))?,
        dim: UnitDim::NONE,
    }))
}

pub(super) fn num_ln2() -> Result<FormulaExpr, EvalError> {
    Ok(FormulaExpr::Number(UnitValue {
        value: fixed64_from_host_f64_checked(libm::log(2.0))?,
        dim: UnitDim::NONE,
    }))
}

pub(super) fn func(name: &str, args: Vec<FormulaExpr>) -> FormulaExpr {
    FormulaExpr::Func {
        name: name.to_string(),
        args,
    }
}

fn unary_sub(expr: FormulaExpr) -> FormulaExpr {
    FormulaExpr::Unary {
        op: FormulaOp::Sub,
        expr: Box::new(expr),
    }
}

pub(super) fn add(left: FormulaExpr, right: FormulaExpr) -> FormulaExpr {
    if is_zero(&left) {
        return right;
    }
    if is_zero(&right) {
        return left;
    }
    if let (Some(l), Some(r)) = (as_number(&left), as_number(&right)) {
        if let Ok(out) = l.add(r) {
            return FormulaExpr::Number(out);
        }
    }
    FormulaExpr::Binary {
        op: FormulaOp::Add,
        left: Box::new(left),
        right: Box::new(right),
    }
}

pub(super) fn sub(left: FormulaExpr, right: FormulaExpr) -> FormulaExpr {
    if is_zero(&right) {
        return left;
    }
    if let (Some(l), Some(r)) = (as_number(&left), as_number(&right)) {
        if let Ok(out) = l.sub(r) {
            return FormulaExpr::Number(out);
        }
    }
    FormulaExpr::Binary {
        op: FormulaOp::Sub,
        left: Box::new(left),
        right: Box::new(right),
    }
}

pub(super) fn mul(left: FormulaExpr, right: FormulaExpr) -> FormulaExpr {
    if is_zero(&left) || is_zero(&right) {
        return num_zero();
    }
    if is_one(&left) {
        return right;
    }
    if is_one(&right) {
        return left;
    }
    if let (Some(l), Some(r)) = (as_number(&left), as_number(&right)) {
        return FormulaExpr::Number(l.mul(r));
    }
    FormulaExpr::Binary {
        op: FormulaOp::Mul,
        left: Box::new(left),
        right: Box::new(right),
    }
}

pub(super) fn div(left: FormulaExpr, right: FormulaExpr) -> FormulaExpr {
    if is_zero(&left) {
        return num_zero();
    }
    if is_one(&right) {
        return left;
    }
    if let (Some(l), Some(r)) = (as_number(&left), as_number(&right)) {
        if let Ok(out) = l.div(r) {
            return FormulaExpr::Number(out);
        }
    }
    FormulaExpr::Binary {
        op: FormulaOp::Div,
        left: Box::new(left),
        right: Box::new(right),
    }
}

pub(super) fn pow(base: FormulaExpr, exp: FormulaExpr) -> FormulaExpr {
    if let Some(e) = number_as_int(&exp) {
        if e == 0 {
            return num_one();
        }
        if e == 1 {
            return base;
        }
    }
    FormulaExpr::Binary {
        op: FormulaOp::Pow,
        left: Box::new(base),
        right: Box::new(exp),
    }
}

fn as_number(expr: &FormulaExpr) -> Option<UnitValue> {
    if let FormulaExpr::Number(value) = expr {
        Some(*value)
    } else {
        None
    }
}

pub(super) fn is_zero(expr: &FormulaExpr) -> bool {
    matches!(expr, FormulaExpr::Number(value) if value.value.raw_i64() == 0)
        || matches!(expr, FormulaExpr::ExactNumber { value, .. } if value.is_zero())
}

fn is_one(expr: &FormulaExpr) -> bool {
    matches!(expr, FormulaExpr::Number(value) if value.dim == UnitDim::NONE && value.value.raw_i64() == Fixed64::from_i64(1).raw_i64())
        || matches!(expr, FormulaExpr::ExactNumber { value, .. } if value.is_one())
}

fn infer_single_var(vars: &BTreeSet<String>, label: &'static str) -> Result<String, EvalError> {
    match vars.len() {
        1 => Ok(vars.iter().next().unwrap().to_string()),
        0 => Err(EvalError::Message(format!(
            "E_CALC_FREEVAR_AMBIGUOUS: {}{particle} 변수 이름을 지정해야 합니다",
            label,
            particle = ddonirang_lang::name_particle(&label, "는")
        ))),
        _ => Err(EvalError::Message(format!(
            "E_CALC_FREEVAR_AMBIGUOUS: {} 변수 이름이 여러 개입니다",
            label
        ))),
    }
}

pub(super) fn ensure_formula_ident(
    name: &str,
    dialect: &FormulaDialect,
    label: &'static str,
) -> Result<(), EvalError> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(EvalError::Message(format!(
            "{} 변수 이름이 비어 있습니다",
            label
        )));
    };
    if !first.is_ascii_alphabetic() {
        return Err(EvalError::Message(format!(
            "{} 변수 이름이 올바르지 않습니다: {}",
            label, name
        )));
    }
    let valid = match dialect {
        FormulaDialect::Ascii => chars.all(|ch| ch.is_ascii_alphanumeric()),
        FormulaDialect::Ascii1 => chars.all(|ch| ch.is_ascii_digit()),
        _ => false,
    };
    if !valid {
        return Err(EvalError::Message(format!(
            "{} 변수 이름이 올바르지 않습니다: {}",
            label, name
        )));
    }
    Ok(())
}

fn tokenize_formula(body: &str, dialect: &FormulaDialect) -> Result<Vec<FormulaToken>, EvalError> {
    let mut tokens = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        match ch {
            '0'..='9' => {
                let mut raw = String::new();
                let mut seen_dot = false;
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_digit() {
                        raw.push(next);
                        chars.next();
                        continue;
                    }
                    if next == '.' && !seen_dot {
                        seen_dot = true;
                        raw.push(next);
                        chars.next();
                        continue;
                    }
                    break;
                }
                let (whole, fraction) = raw.split_once('.').unwrap_or((raw.as_str(), ""));
                let whole = whole.trim_start_matches('0');
                let whole = if whole.is_empty() { "0" } else { whole };
                let fraction = fraction.trim_end_matches('0');
                let text = if fraction.is_empty() {
                    whole.to_string()
                } else {
                    format!("{whole}.{fraction}")
                };
                use ddonirang_numeric::exact_decimal::{parse_exact_decimal, ExactDecimalLimits};
                let value = parse_exact_decimal(&text, ExactDecimalLimits::arbitrary_precision())
                    .map_err(|error| EvalError::Message(match error {
                        ddonirang_numeric::exact_decimal::ExactDecimalError::Syntax => "FATAL:FORMULA_TOKEN_INVALID",
                        ddonirang_numeric::exact_decimal::ExactDecimalError::ResourceLimit => "E_EXACT_DECIMAL_RESOURCE_LIMIT: 수식의 정확한 계수 입력 분석·전개 작업 한도를 넘었습니다",
                    }.to_string()))?;
                tokens.push(FormulaToken::Number(text, value));
            }
            'a'..='z' | 'A'..='Z' => {
                let ident = read_formula_ident(&mut chars, dialect)?;
                if matches!(dialect, FormulaDialect::Ascii1) {
                    tokens.extend(
                        split_ascii1_formula_ident(&ident)
                            .into_iter()
                            .map(FormulaToken::Ident),
                    );
                } else {
                    tokens.push(FormulaToken::Ident(ident));
                }
            }
            '+' => {
                chars.next();
                tokens.push(FormulaToken::Plus);
            }
            '-' => {
                chars.next();
                tokens.push(FormulaToken::Minus);
            }
            '*' => {
                chars.next();
                tokens.push(FormulaToken::Star);
            }
            '/' => {
                chars.next();
                tokens.push(FormulaToken::Slash);
            }
            '%' => {
                chars.next();
                tokens.push(FormulaToken::Percent);
            }
            ',' => {
                chars.next();
                tokens.push(FormulaToken::Comma);
            }
            '^' => {
                chars.next();
                tokens.push(FormulaToken::Caret);
            }
            '(' => {
                chars.next();
                tokens.push(FormulaToken::LParen);
            }
            ')' => {
                chars.next();
                tokens.push(FormulaToken::RParen);
            }
            '=' => {
                chars.next();
                tokens.push(FormulaToken::Eq);
            }
            _ => {
                return Err(EvalError::Message(
                    "FATAL:FORMULA_TOKEN_INVALID".to_string(),
                ))
            }
        }
    }
    Ok(tokens)
}

fn read_formula_ident<I>(
    chars: &mut std::iter::Peekable<I>,
    dialect: &FormulaDialect,
) -> Result<String, EvalError>
where
    I: Iterator<Item = char>,
{
    let Some(first) = chars.next() else {
        return Err(EvalError::Message(
            "FATAL:FORMULA_TOKEN_INVALID".to_string(),
        ));
    };
    let mut ident = String::new();
    ident.push(first);
    if matches!(dialect, FormulaDialect::Ascii1) {
        while let Some(&next) = chars.peek() {
            if next.is_ascii_alphanumeric() {
                ident.push(next);
                chars.next();
                continue;
            }
            if next == '_' {
                return Err(EvalError::Message("FATAL:FORMULA_ASCII1_VAR".to_string()));
            }
            break;
        }
        return Ok(ident);
    }
    while let Some(&next) = chars.peek() {
        if next.is_ascii_alphanumeric() || next == '_' {
            ident.push(next);
            chars.next();
        } else {
            break;
        }
    }
    Ok(ident)
}

fn split_ascii1_formula_ident(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(first) = chars.next() {
        let mut ident = String::new();
        ident.push(first);
        while matches!(chars.peek(), Some(ch) if ch.is_ascii_digit()) {
            if let Some(ch) = chars.next() {
                ident.push(ch);
            }
        }
        out.push(ident);
    }
    out
}

fn find_top_level_eq(tokens: &[FormulaToken]) -> Result<Option<usize>, EvalError> {
    let mut depth = 0i32;
    let mut eq_index = None;
    for (idx, token) in tokens.iter().enumerate() {
        match token {
            FormulaToken::LParen => depth += 1,
            FormulaToken::RParen => depth -= 1,
            FormulaToken::Eq if depth == 0 => {
                if eq_index.is_some() {
                    return Err(EvalError::Message(
                        "FATAL:FORMULA_EQUATION_UNSUPPORTED".to_string(),
                    ));
                }
                eq_index = Some(idx);
            }
            _ => {}
        }
    }
    Ok(eq_index)
}

pub(super) fn eval_formula_expr(
    expr: &FormulaExpr,
    env: &BTreeMap<String, Value>,
) -> Result<UnitValue, EvalError> {
    eval_formula_expr_with_range(expr, env, false)
}

// Only bounded scalar arithmetic with a root has a proof here. Other
// formula families retain their existing carriers and range checks.
pub(super) fn publish_formula_root(
    parsed: &ParsedFormula, env: &BTreeMap<String, Value>,
) -> Result<Option<Value>, EvalError> {
    let mut pending = vec![&parsed.expr];
    let mut root = false;
    let mut binary_root = true;
    for _ in 0..64 {
        let Some(expr) = pending.pop() else { break };
        match expr {
            FormulaExpr::ExactNumber { text, value } if text.len() <= 32 => {
                if !value.is_zero() && Fixed64::parse_decimal(text) == Some(Fixed64::ZERO) {
                    return Err(EvalError::FormulaValueTooSmall);
                }
            }
            FormulaExpr::Var(_) => {}
            FormulaExpr::Unary { op: FormulaOp::Add | FormulaOp::Sub, expr } => pending.push(expr),
            FormulaExpr::Binary { op: FormulaOp::Mod, left, right } => {
                binary_root = false;
                pending.extend([&**left, &**right]);
            }
            FormulaExpr::Binary { op: FormulaOp::Add | FormulaOp::Sub | FormulaOp::Mul | FormulaOp::Div, left, right } =>
                pending.extend([&**left, &**right]),
            FormulaExpr::Func { name, args } if name == "sqrt" && args.len() == 1 => {
                root = true;
                pending.push(&args[0]);
            }
            FormulaExpr::Func { name, args } if name == "mod" && args.len() == 2 =>
                pending.extend(args.iter()),
            _ => { root = false; break; }
        }
    }
    let eligible = root && pending.is_empty() && env.values().all(|v|
        matches!(v, Value::Fixed64(n) if n.frac_part()==0) || matches!(v, Value::Integer(_) | Value::Rational(_)));
    if eligible {
        if let Some(exact) = exact_formula_proof(parsed, env, true)? {
            if let Some(raw) = ddonirang_numeric::round_scaled_ratio_to_i64(&exact, Fixed64::ONE_RAW as u64) {
                let fixed = Fixed64::from_raw_i64(raw);
                if super::numeric_values::ExactNumeric::from_fixed64(fixed).value == exact {
                    return Ok(Some(Value::Fixed64(fixed)));
                }
            }
            return Ok(Some(super::make_rational_pack_from_big_rational(&exact)));
        }
    }
    if eligible && binary_root {
        let mut inputs = BTreeMap::new();
        for (name, value) in env {
            let exact = exact_numeric_from_value(value)?
                .ok_or_else(|| EvalError::from("수식의 정확한 입력값이 필요합니다".to_string()))?;
            let carrier = ddonirang_core::binary64::Binary64Value::from_exact(&exact.value, UnitDim::NONE)
                .map_err(EvalError::Binary64Conversion)?;
            inputs.insert(name.clone(), Value::Binary64(carrier));
        }
        return eval_formula_binary64(parsed, &inputs).map(Some);
    }
    Ok(None)
}

pub(super) fn publish_formula_result(
    parsed: &ParsedFormula, env: &BTreeMap<String, Value>,
) -> Result<Value, EvalError> {
    if let Some(value) = publish_formula_root(parsed, env)? {
        return Ok(value);
    }
    let result = eval_formula_fixed64_call(parsed, env)?;
    Ok(super::numeric_analysis::unit_value_to_value(result))
}

pub(super) fn eval_formula_fixed64_call(
    parsed: &ParsedFormula,
    env: &BTreeMap<String, Value>,
) -> Result<UnitValue, EvalError> {
    let result = match eval_formula_expr_with_range(&parsed.expr, env, true) {
        Ok(result) => result,
        Err(error) => {
            // A symbolic transform can render a tiny decimal as a fraction
            // whose denominator is outside Fixed64. Prove the exact magnitude
            // before selecting the same underflow diagnostic as the decimal.
            if !matches!(error, EvalError::FormulaValueTooSmall) {
                if let Some(exact) = bounded_formula_division_result(parsed, env) {
                    use num_bigint::BigInt;
                    use num_traits::Signed;
                    let half_ulp = BigRational::new(BigInt::from(1), BigInt::from(1u64 << (Fixed64::FRAC_BITS + 1)));
                    if !exact.is_zero() && exact.abs() <= half_ulp {
                        return Err(EvalError::FormulaValueTooSmall);
                    }
                }
            }
            return Err(error);
        }
    };
    if result.dim == UnitDim::NONE && formula_division_loses_precision(parsed, env, result.value) {
        return Err(EvalError::FormulaPrecisionLoss);
    }
    Ok(result)
}

fn formula_division_loses_precision(
    parsed: &ParsedFormula,
    env: &BTreeMap<String, Value>,
    result: Fixed64,
) -> bool {
    use ddonirang_numeric::exact_decimal::{parse_exact_decimal, ExactDecimalLimits};
    use num_bigint::BigInt;

    let Some(exact) = bounded_formula_division_result(parsed, env) else { return false };
    let scale = 1i64 << Fixed64::FRAC_BITS;
    let raw = BigRational::new(BigInt::from(result.raw_i64()), BigInt::from(scale));
    if exact == raw {
        return false;
    }
    if exact.is_integer() || raw.is_zero() {
        return true;
    }
    let display = parse_exact_decimal(
        &result.display_rounded_six(),
        ExactDecimalLimits { token_bytes: 32, decimal_power: 6, materialization_work: None },
    );
    !display.is_ok_and(|display| display == exact)
}

fn bounded_formula_division_result(parsed: &ParsedFormula, env: &BTreeMap<String, Value>) -> Option<BigRational> {
    use num_bigint::BigInt;

    // Limit the extra proof to short expressions in rational arithmetic.
    // If it cannot establish the exact result, keep the existing execution path.
    let mut pending = vec![&parsed.expr];
    let mut has_division = false;
    for _ in 0..64 {
        let Some(expr) = pending.pop() else { break };
        match expr {
            FormulaExpr::ExactNumber { text, .. } if text.len() > 32 => return None,
            FormulaExpr::Number(_) | FormulaExpr::ExactNumber { .. } | FormulaExpr::Var(_) => {}
            FormulaExpr::Unary { op: FormulaOp::Add | FormulaOp::Sub, expr } => {
                pending.push(expr);
            }
            FormulaExpr::Binary { op, left, right }
                if matches!(op, FormulaOp::Add | FormulaOp::Sub | FormulaOp::Mul | FormulaOp::Div | FormulaOp::Pow) =>
            {
                has_division |= matches!(op, FormulaOp::Div);
                pending.extend([&**right, &**left]);
            }
            FormulaExpr::Func { name, args } if name == "abs" && args.len() == 1 => pending.push(&args[0]),
            _ => return None,
        }
    }
    if !has_division || !pending.is_empty() {
        return None;
    }

    exact_formula_proof(parsed, env, false).ok().flatten()
}

fn exact_formula_proof(parsed: &ParsedFormula, env: &BTreeMap<String, Value>, check_fixed_range: bool)
    -> Result<Option<BigRational>, EvalError> {
    use num_bigint::BigInt;
    let mut exact_env = env.clone();
    let scale = 1i64 << Fixed64::FRAC_BITS;
    for value in exact_env.values_mut() {
        if let Value::Fixed64(number) = value {
            if number.raw_i64() % scale != 0 {
                return Ok(None);
            }
            let integer = BigRational::from_integer(BigInt::from(number.raw_i64() / scale));
            *value = super::make_rational_pack_from_big_rational(&integer);
        }
    }

    let proof = match eval_formula_exact_inner(parsed, &exact_env, check_fixed_range) {
        Ok(value) => value,
        Err(EvalError::FormulaValueTooSmall) => return Err(EvalError::FormulaValueTooSmall),
        Err(_) => return Ok(None),
    };
    Ok(exact_numeric_from_value(&proof).ok().flatten().map(|exact| exact.value))
}

fn eval_formula_expr_with_range(
    expr: &FormulaExpr,
    env: &BTreeMap<String, Value>,
    reject_zero_loss: bool,
) -> Result<UnitValue, EvalError> {
    match expr {
        FormulaExpr::Number(value) => Ok(*value),
        FormulaExpr::ExactNumber { text, value } => {
            let fixed = Fixed64::parse_decimal(text)
                .ok_or_else(|| EvalError::Message("수식의 수가 고정소수점 범위를 벗어났습니다".to_string()))?;
            if fixed == Fixed64::ZERO && !value.is_zero() {
                return Err(EvalError::FormulaValueTooSmall);
            }
            Ok(UnitValue { value: fixed, dim: UnitDim::NONE })
        }
        FormulaExpr::Var(name) => {
            if let Some(value) = env.get(name) {
                return unit_value_from_value(value);
            }
            if name == "pi" {
                return Ok(UnitValue {
                    value: fixed64_from_host_f64_checked(std::f64::consts::PI)?,
                    dim: UnitDim::NONE,
                });
            }
            if name == "e" {
                return Ok(UnitValue {
                    value: fixed64_from_host_f64_checked(std::f64::consts::E)?,
                    dim: UnitDim::NONE,
                });
            }
            Err(EvalError::Message(format!(
                "풀기: 키 '{}'{particle} 없습니다",
                name,
                particle = ddonirang_lang::name_particle(&name, "가")
            )))
        }
        FormulaExpr::Func { name, args } => {
            let mut evaluated = Vec::with_capacity(args.len());
            for arg in args {
                evaluated.push(eval_formula_expr_with_range(arg, env, reject_zero_loss)?);
            }
            let nonzero_result = reject_zero_loss && match name.as_str() {
                "exp" => true,
                "pow" | "powi" => evaluated.first().is_some_and(|base| base.value != Fixed64::ZERO),
                _ => false,
            };
            let result = eval_formula_func(name, evaluated)?;
            check_formula_zero_loss(result, nonzero_result)
        }
        FormulaExpr::Unary { op, expr } => {
            let value = eval_formula_expr_with_range(expr, env, reject_zero_loss)?;
            match op {
                FormulaOp::Sub => checked_unit_sub(
                    UnitValue { value: Fixed64::ZERO, dim: value.dim },
                    value,
                ),
                _ => Ok(value),
            }
        }
        FormulaExpr::Binary { op, left, right } => {
            let l = eval_formula_expr_with_range(left, env, reject_zero_loss)?;
            let r = eval_formula_expr_with_range(right, env, reject_zero_loss)?;
            let result = match op {
                FormulaOp::Add => checked_unit_add(l, r),
                FormulaOp::Sub => checked_unit_sub(l, r),
                FormulaOp::Mul => checked_unit_mul(l, r),
                FormulaOp::Div => super::checked_unit_div(l, r),
                FormulaOp::Mod => {
                    if l.dim != r.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: l.dim,
                            right: r.dim,
                        }));
                    }
                    let raw_r = r.value.raw_i64();
                    if raw_r == 0 {
                        return Err(EvalError::Message("FATAL:FORMULA_MOD_ZERO".to_string()));
                    }
                    Ok(UnitValue {
                        value: Fixed64::from_raw_i64(l.value.raw_i64().checked_rem(raw_r)
                            .ok_or(ddonirang_core::ArithmeticFaultKind::Overflow)?),
                        dim: l.dim,
                    })
                }
                FormulaOp::Pow => eval_formula_pow(l, r),
            }?;
            let nonzero_result = reject_zero_loss && l.value != Fixed64::ZERO && match op {
                FormulaOp::Mul | FormulaOp::Div => r.value != Fixed64::ZERO,
                FormulaOp::Pow => true,
                _ => false,
            };
            check_formula_zero_loss(result, nonzero_result)
        }
    }
}

fn check_formula_zero_loss(result: UnitValue, nonzero_result: bool) -> Result<UnitValue, EvalError> {
    if nonzero_result && result.value == Fixed64::ZERO {
        return Err(EvalError::FormulaValueTooSmall);
    }
    Ok(result)
}

/// Half goes away from zero, as in 반올림.
fn fixed64_round_half_away(value: Fixed64) -> Result<Fixed64, ddonirang_core::ArithmeticFaultKind> {
    let raw = i128::from(value.raw_i64());
    let half = 1_i128 << (Fixed64::FRAC_BITS - 1);
    let whole = ((raw.abs() + half) >> Fixed64::FRAC_BITS) << Fixed64::FRAC_BITS;
    i64::try_from(if raw < 0 { -whole } else { whole })
        .map(Fixed64::from_raw_i64)
        .map_err(|_| ddonirang_core::ArithmeticFaultKind::Overflow)
}

pub(super) fn eval_formula_func(name: &str, args: Vec<UnitValue>) -> Result<UnitValue, EvalError> {
    let expect_args = |expected: usize| -> Result<Vec<UnitValue>, EvalError> {
        if args.len() != expected {
            return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
        }
        Ok(args.clone())
    };

    match name {
        "sin" | "cos" | "tan" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !(arg.is_dimensionless() || arg.dim == UnitDim::ANGLE) {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::ANGLE,
                }));
            }
            let angle = fixed64_to_f64(arg.value);
            let out = match name {
                "sin" => libm::sin(angle),
                "cos" => libm::cos(angle),
                _ => libm::tan(angle),
            };
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "asin" | "acos" | "atan" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !arg.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::NONE,
                }));
            }
            let value = fixed64_to_f64(arg.value);
            let out = match name {
                "asin" => libm::asin(value),
                "acos" => libm::acos(value),
                _ => libm::atan(value),
            };
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "atan2" => {
            if args.len() != 2 {
                return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
            }
            let y = args[0];
            let x = args[1];
            if !y.is_dimensionless() || !x.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: y.dim,
                    right: UnitDim::NONE,
                }));
            }
            let out = libm::atan2(fixed64_to_f64(y.value), fixed64_to_f64(x.value));
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "sinh" | "cosh" | "tanh" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !arg.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::NONE,
                }));
            }
            let value = fixed64_to_f64(arg.value);
            let out = match name {
                "sinh" => libm::sinh(value),
                "cosh" => libm::cosh(value),
                _ => libm::tanh(value),
            };
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "asinh" | "acosh" | "atanh" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !arg.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::NONE,
                }));
            }
            let value = fixed64_to_f64(arg.value);
            let out = match name {
                "asinh" => libm::asinh(value),
                // There is no answer below 1, but libm gives a number for some inputs.
                "acosh" if value < 1.0 => f64::NAN,
                "acosh" => libm::acosh(value),
                _ => libm::atanh(value),
            };
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "abs" => {
            let args = expect_args(1)?;
            let arg = args[0];
            return Ok(UnitValue {
                value: fixed64_abs(arg.value)?,
                dim: arg.dim,
            });
        }
        "sign" => {
            let args = expect_args(1)?;
            let arg = args[0];
            let raw = arg.value.raw_i64();
            let sign = if raw > 0 {
                1
            } else if raw < 0 {
                -1
            } else {
                0
            };
            return Ok(UnitValue {
                value: Fixed64::from_i64(sign),
                dim: UnitDim::NONE,
            });
        }
        "floor" => {
            let args = expect_args(1)?;
            let arg = args[0];
            return Ok(UnitValue {
                value: fixed64_floor(arg.value),
                dim: arg.dim,
            });
        }
        "ceil" => {
            let args = expect_args(1)?;
            let arg = args[0];
            return Ok(UnitValue {
                value: fixed64_ceil(arg.value)?,
                dim: arg.dim,
            });
        }
        "round" => {
            let args = expect_args(1)?;
            let arg = args[0];
            return Ok(UnitValue {
                value: fixed64_round_half_away(arg.value)?,
                dim: arg.dim,
            });
        }
        "trunc" => {
            let args = expect_args(1)?;
            let arg = args[0];
            return Ok(UnitValue {
                // `int_part` rounds down, so a negative fraction needs one more.
                value: Fixed64::from_i64(arg.value.int_part()
                    + i64::from(arg.value.raw_i64() < 0 && arg.value.frac_part() != 0)),
                dim: arg.dim,
            });
        }
        "fract" => {
            let args = expect_args(1)?;
            let arg = args[0];
            let floor = fixed64_floor(arg.value);
            let frac = arg.value - floor;
            return Ok(UnitValue {
                value: frac,
                dim: arg.dim,
            });
        }
        "sqrt" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !arg.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::NONE,
                }));
            }
            let Some(value) = fixed64_sqrt(arg.value) else {
                return Err(EvalError::Message("FATAL:FORMULA_SQRT_INVALID".to_string()));
            };
            return Ok(UnitValue {
                value,
                dim: UnitDim::NONE,
            });
        }
        "cbrt" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !arg.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::NONE,
                }));
            }
            let value = fixed64_to_f64(arg.value);
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(libm::cbrt(value))?,
                dim: UnitDim::NONE,
            });
        }
        "powi" => {
            if args.len() != 2 {
                return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
            }
            let base = args[0];
            let exp = args[1];
            if !exp.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: exp.dim,
                    right: UnitDim::NONE,
                }));
            }
            if exp.value.frac_part() != 0 {
                return Err("거듭제곱은 정수 지수만 지원합니다".to_string().into());
            }
            let exp_i = exp.value.int_part();
            return unit_powi(base, exp_i);
        }
        "pow" => {
            if args.len() != 2 {
                return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
            }
            let base = args[0];
            let exp = args[1];
            if !exp.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: exp.dim,
                    right: UnitDim::NONE,
                }));
            }
            if exp.value.frac_part() == 0 {
                return unit_powi(base, exp.value.int_part());
            }
            if !base.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: base.dim,
                    right: UnitDim::NONE,
                }));
            }
            let out = libm::pow(fixed64_to_f64(base.value), fixed64_to_f64(exp.value));
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "exp" | "ln" | "log10" | "log2" => {
            let args = expect_args(1)?;
            let arg = args[0];
            if !arg.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: arg.dim,
                    right: UnitDim::NONE,
                }));
            }
            let value = fixed64_to_f64(arg.value);
            let out = match name {
                "exp" => libm::exp(value),
                "ln" => libm::log(value),
                "log10" => libm::log10(value),
                _ => libm::log2(value),
            };
            return Ok(UnitValue {
                value: fixed64_from_host_f64_checked(out)?,
                dim: UnitDim::NONE,
            });
        }
        "min" | "max" => {
            if args.len() != 2 {
                return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
            }
            let a = args[0];
            let b = args[1];
            if a.dim != b.dim {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: a.dim,
                    right: b.dim,
                }));
            }
            let pick = if name == "min" {
                if a.value <= b.value {
                    a
                } else {
                    b
                }
            } else if a.value >= b.value {
                a
            } else {
                b
            };
            return Ok(pick);
        }
        "clamp" => {
            if args.len() != 3 {
                return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
            }
            let x = args[0];
            let lo = args[1];
            let hi = args[2];
            if x.dim != lo.dim || x.dim != hi.dim {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: x.dim,
                    right: lo.dim,
                }));
            }
            if lo.value > hi.value { return Err(super::numeric_values::reversed_clamp_bounds()); }
            let mut out = x;
            if out.value < lo.value {
                out = lo;
            }
            if out.value > hi.value {
                out = hi;
            }
            return Ok(out);
        }
        "mod" => {
            if args.len() != 2 {
                return Err(EvalError::Message("FATAL:FORMULA_FUNC_ARG".to_string()));
            }
            let a = args[0];
            let b = args[1];
            if a.dim != b.dim {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: a.dim,
                    right: b.dim,
                }));
            }
            let raw_b = b.value.raw_i64();
            if raw_b == 0 {
                return Err(EvalError::Message("FATAL:FORMULA_MOD_ZERO".to_string()));
            }
            let raw = a.value.raw_i64().checked_rem(raw_b)
                .ok_or(ddonirang_core::ArithmeticFaultKind::Overflow)?;
            return Ok(UnitValue {
                value: Fixed64::from_raw_i64(raw),
                dim: a.dim,
            });
        }
        _ => {}
    }
    Err(EvalError::Message(format!(
        "FATAL:FORMULA_FUNC_UNKNOWN:{}",
        name
    )))
}

pub(super) fn eval_formula_pow(base: UnitValue, exponent: UnitValue) -> Result<UnitValue, EvalError> {
    if exponent.dim != UnitDim::NONE {
        return Err(EvalError::Message("FATAL:FORMULA_POW_INVALID".to_string()));
    }
    if exponent.value.frac_part() != 0 {
        return Err(EvalError::Message("FATAL:FORMULA_POW_INVALID".to_string()));
    }
    let exp = exponent.value.int_part();
    if exp < 0 {
        return Err(EvalError::Message("FATAL:FORMULA_POW_INVALID".to_string()));
    }
    if exp == 0 {
        return Ok(UnitValue {
            value: Fixed64::from_i64(1),
            dim: UnitDim::NONE,
        });
    }
    let mut result = base;
    for _ in 1..exp {
        result = UnitValue {
            value: result.value.checked_mul(base.value)?,
            dim: result.dim.add(base.dim),
        };
    }
    Ok(result)
}

#[cfg(test)]
mod remainder_panic_regression {
    use super::*;

    fn quantity(raw: i64) -> UnitValue {
        UnitValue { value: Fixed64::from_raw_i64(raw), dim: UnitDim::NONE }
    }

    fn operator(left: i64, right: i64) -> Result<UnitValue, EvalError> {
        eval_formula_expr(&FormulaExpr::Binary {
            op: FormulaOp::Mod,
            left: Box::new(FormulaExpr::Number(quantity(left))),
            right: Box::new(FormulaExpr::Number(quantity(right))),
        }, &BTreeMap::new())
    }

    #[test]
    fn minimum_raw_remainder_rejects_with_existing_typed_overflow() {
        for result in [operator(i64::MIN, -1),
            eval_formula_func("mod", vec![quantity(i64::MIN), quantity(-1)])] {
            assert!(matches!(result, Err(EvalError::ArithmeticFault(
                ddonirang_core::ArithmeticFaultKind::Overflow))));
        }
    }

    #[test]
    fn ordinary_raw_remainders_and_existing_zero_errors_are_preserved() {
        for (left, right) in [(5, 2), (-5, 2), (5, -2), (-5, -2), (i64::MIN, 1)] {
            assert_eq!(operator(left, right).unwrap().value.raw_i64(), left % right);
            assert_eq!(eval_formula_func("mod", vec![quantity(left), quantity(right)])
                .unwrap().value.raw_i64(), left % right);
        }
        for result in [operator(1, 0), eval_formula_func("mod", vec![quantity(1), quantity(0)])] {
            assert!(matches!(result, Err(EvalError::Message(ref text))
                if text == "FATAL:FORMULA_MOD_ZERO"));
        }
    }
}


// Called only with an admitted rational evaluation context. This does not
// change UnitValue evaluation used by numerical analysis. The common lexer
// and parser retain decimal spelling; no rounded Fixed64 is reverse-cast.
pub(super) fn eval_formula_binary64(
    parsed: &ParsedFormula,
    env: &BTreeMap<String, Value>,
) -> Result<Value, EvalError> {
    use ddonirang_core::binary64::{Binary64Operation, Binary64Value};
    fn visit(
        expr: &FormulaExpr,
        env: &BTreeMap<String, Value>,
    ) -> Result<Binary64Value, EvalError> {
        match expr {
            FormulaExpr::ExactNumber { value, .. } => {
                Binary64Value::from_exact(value, UnitDim::NONE)
                    .map_err(EvalError::Binary64Conversion)
            }
            FormulaExpr::Number(_) => Err("8셈수 수식에는 정확한 원문 상수가 필요합니다".to_string().into()),
            FormulaExpr::Var(name) => match env.get(name) {
                Some(Value::Binary64(value)) => Ok(*value),
                _ => Err("8셈수 수식의 주입 값은 명시적으로 셈수로 바꿔 주세요".to_owned().into()),
            },
            FormulaExpr::Unary { op, expr } => {
                let value = visit(expr, env)?;
                match op {
                    FormulaOp::Add => Ok(value),
                    FormulaOp::Sub => Ok(value.negate()),
                    _ => Err("8셈수 수식에서 지원하지 않는 단항 연산입니다".to_owned().into()),
                }
            }
            FormulaExpr::Binary { op, left, right } => {
                let left = visit(left, env)?;
                let right = visit(right, env)?;
                let operation = match op {
                    FormulaOp::Add => Binary64Operation::Add,
                    FormulaOp::Sub => Binary64Operation::Subtract,
                    FormulaOp::Mul => Binary64Operation::Multiply,
                    FormulaOp::Div => Binary64Operation::Divide,
                    _ => return Err("8셈수 수식에서 지원하지 않는 연산입니다".to_owned().into()),
                };
                left.arithmetic(right, operation).map_err(EvalError::Binary64Arithmetic)
            }
            FormulaExpr::Func { name, args } => {
                let [arg] = args.as_slice() else {
                    return Err("8셈수 수식 함수에는 값 하나를 주세요".to_owned().into());
                };
                let input = visit(arg, env)?;
                if name == "sqrt" {
                    input.sqrt().map_err(EvalError::Binary64Arithmetic)
                } else {
                    super::numeric_values::binary64_transcendental(name, input)
                }
            }
        }
    }
    let result = visit(&parsed.expr, env)?;
    Ok(Value::Binary64(result))
}

/// An exact power with a small whole exponent. The size is bounded before any
/// multiplication, so nested powers cannot grow without limit.
pub(super) fn exact_formula_power(base: &BigRational, exponent: &BigRational) -> Result<BigRational, EvalError> {
    use num_traits::ToPrimitive;
    let bits = base.numer().bits().max(base.denom().bits());
    let Some(exponent) = exponent.is_integer().then(|| exponent.to_i32()).flatten()
        .filter(|exponent| bits.saturating_mul(u64::from(exponent.unsigned_abs())) <= 16_384) else {
        return Err("정확 수식의 거듭제곱은 너무 크지 않은 바른수 지수만 지원합니다".to_string().into());
    };
    if exponent < 0 && base.is_zero() { return Err("0으로 나눌 수 없습니다".to_string().into()); }
    Ok(base.pow(exponent))
}

/// What the static plan settles about one formula call.
#[derive(Clone)]
pub(super) enum FormulaCallKind {
    /// The use asks for 나눔수. The set names the 바른수 inputs.
    Required(BTreeSet<String>),
    /// The use asks for no kind.
    Settled(crate::numeric_constraint_plan::FormulaUse),
}

/// The arithmetic that a written formula needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormulaArithmetic {
    /// Sums, products and written whole powers of integers.
    Integral,
    /// Also quotients, decimals and other powers.
    Fractional,
    /// Other functions and constants, which keep their own rules.
    Other,
}

pub(crate) fn formula_arithmetic(formula: &Formula) -> FormulaArithmetic {
    parse_formula_value(formula).map_or(FormulaArithmetic::Other, |parsed| expression_arithmetic(&parsed.expr))
}

pub(super) fn expression_arithmetic(expr: &FormulaExpr) -> FormulaArithmetic {
    use FormulaArithmetic::{Fractional, Integral, Other};
    match expr {
        FormulaExpr::ExactNumber { value, .. } => if value.is_integer() { Integral } else { Fractional },
        FormulaExpr::Var(_) => Integral,
        FormulaExpr::Func { name, args } => match (exact_function(name), args.as_slice()) {
            (Some(op), [left, right]) => binary_arithmetic(op, left, right),
            (None, [value]) if exact_rounding(name).is_some() && expression_arithmetic(value) != Other => Integral,
            (None, [value]) if name == "abs" => expression_arithmetic(value),
            _ => Other,
        },
        FormulaExpr::Number(_) => Other,
        FormulaExpr::Unary { op: FormulaOp::Add | FormulaOp::Sub, expr } => expression_arithmetic(expr),
        FormulaExpr::Unary { .. } => Other,
        FormulaExpr::Binary { op, left, right } => binary_arithmetic(op, left, right),
    }
}

fn binary_arithmetic(op: &FormulaOp, left: &FormulaExpr, right: &FormulaExpr) -> FormulaArithmetic {
    use FormulaArithmetic::{Fractional, Integral, Other};
    let whole_power = matches!(right, FormulaExpr::ExactNumber { value, .. }
        if value.is_integer() && !num_traits::Signed::is_negative(value));
    match (expression_arithmetic(left), expression_arithmetic(right)) {
        (Other, _) | (_, Other) => Other,
        (Integral, Integral) if !matches!(op, FormulaOp::Div | FormulaOp::Pow)
            || matches!(op, FormulaOp::Pow) && whole_power => Integral,
        _ => Fractional,
    }
}

/// The functions that are another spelling of an exact operation.
pub(super) fn exact_function(name: &str) -> Option<&'static FormulaOp> {
    match name {
        "pow" | "powi" => Some(&FormulaOp::Pow),
        "mod" => Some(&FormulaOp::Mod),
        _ => None,
    }
}

/// The functions that take an exact number to a whole number. `round` takes
/// half away from zero.
pub(super) fn exact_rounding(name: &str) -> Option<fn(&BigRational) -> BigRational> {
    match name {
        "floor" => Some(BigRational::floor),
        "ceil" => Some(BigRational::ceil),
        "round" => Some(BigRational::round),
        _ => None,
    }
}

/// The names in the exponents of `pow`, or `None` when an exponent is written
/// as a fraction. Such a power is not exact, and stays a 수.
fn function_exponents(expr: &FormulaExpr) -> Option<BTreeSet<String>> {
    fn names(expr: &FormulaExpr, found: &mut BTreeSet<String>) {
        match expr {
            FormulaExpr::Var(name) => { found.insert(name.clone()); }
            FormulaExpr::Unary { expr, .. } => names(expr, found),
            FormulaExpr::Binary { left, right, .. } => { names(left, found); names(right, found); }
            FormulaExpr::Func { args, .. } => args.iter().for_each(|arg| names(arg, found)),
            FormulaExpr::Number(_) | FormulaExpr::ExactNumber { .. } => {}
        }
    }
    fn visit(expr: &FormulaExpr, found: &mut BTreeSet<String>) -> bool {
        match expr {
            FormulaExpr::Func { name, args } => {
                if let ("pow" | "powi", [_, exponent]) = (name.as_str(), args.as_slice()) {
                    if expression_arithmetic(exponent) != FormulaArithmetic::Integral { return false; }
                    names(exponent, found);
                }
                args.iter().all(|arg| visit(arg, found))
            }
            FormulaExpr::Unary { expr, .. } => visit(expr, found),
            FormulaExpr::Binary { left, right, .. } => visit(left, found) && visit(right, found),
            FormulaExpr::Var(_) | FormulaExpr::Number(_) | FormulaExpr::ExactNumber { .. } => true,
        }
    }
    let mut found = BTreeSet::new();
    visit(expr, &mut found).then_some(found)
}

pub(crate) fn formula_exponents(formula: &Formula) -> Option<BTreeSet<String>> {
    function_exponents(&parse_formula_value(formula).ok()?.expr)
}

pub(super) fn eval_formula_settled(
    parsed: &ParsedFormula,
    env: &BTreeMap<String, Value>,
    settled: &crate::numeric_constraint_plan::FormulaUse,
) -> Result<Value, EvalError> {
    use crate::numeric_constraint_plan::FormulaUse;
    let approximate = |env: &BTreeMap<String, Value>| publish_formula_result(parsed, env);
    let (integers, widened) = match settled {
        FormulaUse::Approximate { rounded } => {
            if let Some(value) = publish_formula_root(parsed, env)? {
                return Ok(value);
            }
            let mut env = env.clone();
            for (name, value) in &mut env {
                if let (true, Value::Rational(exact)) = (rounded.contains(name), &*value) {
                    let raw = ddonirang_numeric::round_scaled_ratio_to_i64(exact.ratio(), Fixed64::ONE_RAW as u64)
                        .ok_or(ddonirang_core::ArithmeticFaultKind::Overflow)?;
                    *value = Value::Fixed64(Fixed64::from_raw_i64(raw));
                }
            }
            return approximate(&env);
        }
        FormulaUse::Exact { integers, widened } => (integers, *widened),
    };
    if expression_arithmetic(&parsed.expr) == FormulaArithmetic::Other
        || !function_exponents(&parsed.expr).is_some_and(|names| names.is_subset(integers)) {
        return approximate(env);
    }
    let mut exact_env = env.clone();
    for (name, value) in &mut exact_env {
        if let Value::Fixed64(number) = value {
            if integers.contains(name) && number.frac_part() != 0 {
                return Err("정확 수식 입력의 정적 수 종류와 값 표현이 다릅니다".to_string().into());
            }
            // The answer of another formula may still be in the 수 carrier. It
            // is exact there.
            *value = super::make_rational_pack_from_big_rational(
                &super::numeric_values::ExactNumeric::from_fixed64(*number).value);
        }
    }
    let value = eval_formula_exact(parsed, &exact_env)?;
    if !widened && integers.len() == env.len() && expression_arithmetic(&parsed.expr) == FormulaArithmetic::Integral {
        let exact = exact_numeric_from_value(&value)?
            .ok_or_else(|| EvalError::from("정확 수식의 결과가 정확수가 아닙니다".to_string()))?.value;
        return Ok(super::numeric_values::make_integer_value(&exact.to_integer()));
    }
    Ok(value)
}

/// The written form that an exact answer follows: a quotient shows a fraction,
/// and a decimal without a quotient shows a decimal.
fn formula_display_intent(expr: &FormulaExpr, env: &BTreeMap<String, Value>) -> ddonirang_core::saved_rational::ExactDisplayIntent {
    use ddonirang_core::saved_rational::ExactDisplayIntent as Intent;
    match expr {
        FormulaExpr::ExactNumber { value, .. } if !value.is_integer() => Intent::Decimal,
        FormulaExpr::Var(name) => env.get(name).map_or(Intent::Neutral, super::numeric_values::value_display_intent).max(Intent::Neutral),
        FormulaExpr::Unary { expr, .. } => formula_display_intent(expr, env),
        FormulaExpr::Binary { op, left, right } => {
            let power = matches!(op, FormulaOp::Pow);
            let right = if power { Intent::Neutral } else { formula_display_intent(right, env) };
            formula_display_intent(left, env).combine(right, matches!(op, FormulaOp::Div))
        }
        FormulaExpr::Func { name, args } if matches!(name.as_str(), "pow" | "powi") => args.first().map_or(Intent::Neutral, |base| formula_display_intent(base, env)),
        FormulaExpr::Func { name, .. } if exact_rounding(name).is_some() => Intent::Neutral,
        FormulaExpr::Func { args, .. } => args.iter().map(|arg| formula_display_intent(arg, env)).max().unwrap_or(Intent::Neutral),
        FormulaExpr::ExactNumber { .. } | FormulaExpr::Number(_) => Intent::Neutral,
    }
}

pub(super) fn eval_formula_exact(
    parsed: &ParsedFormula,
    env: &BTreeMap<String, Value>,
) -> Result<Value, EvalError> {
    eval_formula_exact_inner(parsed, env, false)
}

fn eval_formula_exact_inner(
    parsed: &ParsedFormula, env: &BTreeMap<String, Value>, check_fixed_range: bool,
) -> Result<Value, EvalError> {
    use num_traits::Zero;
    fn binary(op:&FormulaOp,left:BigRational,right:BigRational)->Result<BigRational,EvalError> {
        match op {
            FormulaOp::Add=>Ok(left+right), FormulaOp::Sub=>Ok(left-right),
            FormulaOp::Mul=>Ok(left*right),
            FormulaOp::Div if right.is_zero()=>Err("0으로 나눌 수 없습니다".to_string().into()),
            FormulaOp::Div=>Ok(left/right),
            FormulaOp::Pow=>exact_formula_power(&left,&right),
            FormulaOp::Mod if right.is_zero()=>Err(EvalError::Message("FATAL:FORMULA_MOD_ZERO".to_string())),
            // The remainder has the sign of the dividend.
            FormulaOp::Mod=>{ let whole=(&left/&right).trunc(); Ok(left-right*whole) }
        }
    }
    fn visit(expr: &FormulaExpr, env: &BTreeMap<String, Value>, check_fixed_range: bool,
        ) -> Result<BigRational, EvalError> {
        let result = match expr {
            FormulaExpr::ExactNumber { value, .. } => Ok(value.clone()),
            FormulaExpr::Number(_) => Err("정확 수식에는 정확한 원문 상수가 필요합니다".to_string().into()),
            FormulaExpr::Var(name) => {
                let value=env.get(name).ok_or_else(||EvalError::from(format!("풀기: 키 '{name}'{particle} 없습니다",
                    particle = ddonirang_lang::name_particle(&name, "가"))))?;
                // Only exact carriers enter this path. Approximate inputs are
                // never widened based on their runtime numeric appearance.
                if matches!(value,Value::Fixed64(_) | Value::Unit(_)) {
                    return Err("정확 수식에는 형식이 공급된 정확수 입력이 필요합니다".to_string().into());
                }
                exact_numeric_from_value(value)?.map(|exact|exact.value)
                    .ok_or_else(||EvalError::from("정확 수식에는 정확수 입력이 필요합니다".to_string()))
            }
            FormulaExpr::Unary {op,expr} => {
                let value=visit(expr,env,check_fixed_range)?;
                match op {FormulaOp::Sub=>Ok(-value),FormulaOp::Add=>Ok(value),
                    _=>Err("정확 수식에서 지원하지 않는 단항 연산입니다".to_string().into())}
            }
            FormulaExpr::Binary {op,left,right} => {
                binary(op,visit(left,env,check_fixed_range)?,visit(right,env,check_fixed_range)?)
            }
            FormulaExpr::Func {name,args} if exact_function(name).is_some() && args.len()==2 =>
                binary(exact_function(name).expect("checked"),visit(&args[0],env,check_fixed_range)?,visit(&args[1],env,check_fixed_range)?),
            FormulaExpr::Func {name,args} if exact_rounding(name).is_some() && args.len()==1 =>
                Ok(exact_rounding(name).expect("checked")(&visit(&args[0],env,check_fixed_range)?)),
            FormulaExpr::Func {name,args} if name=="abs" && args.len()==1 =>
                Ok(num_traits::Signed::abs(&visit(&args[0],env,check_fixed_range)?)),
            FormulaExpr::Func {name,args} if name=="sqrt" && args.len()==1 => {
                // A supplied exact operand need not fit Fixed64 before taking its root.
                let check_input = check_fixed_range && !matches!(&args[0], FormulaExpr::Var(_));
                let value = visit(&args[0],env,check_input)?;
                if num_traits::Signed::is_negative(&value) {
                    return Err("음수의 제곱근을 구할 수 없습니다".to_string().into());
                }
                let n = value.numer().sqrt();
                let d = value.denom().sqrt();
                if &n * &n != *value.numer() || &d * &d != *value.denom() {
                    return Err("정확한 제곱근이 아닙니다".to_string().into());
                }
                Ok(BigRational::new(n,d))
            }
            FormulaExpr::Func {..}=>Err("정확 수식에서 지원하지 않는 함수입니다".to_string().into()),
        }?;
        let exact_input_root = matches!(expr, FormulaExpr::Func { name, args }
            if name == "sqrt" && matches!(args.as_slice(), [FormulaExpr::Var(_)]));
        if check_fixed_range && !exact_input_root && !result.is_zero()
            && ddonirang_numeric::round_scaled_ratio_to_i64(&result, Fixed64::ONE_RAW as u64) == Some(0)
        {
            return Err(EvalError::FormulaValueTooSmall);
        }
        Ok(result)
    }
    let value = visit(&parsed.expr, env, check_fixed_range)?;
    Ok(super::numeric_values::make_rational_with_intent(&value, formula_display_intent(&parsed.expr, env)))
}

#[cfg(test)]
mod exact_formula_regression {
    use super::*;
    fn evaluate(raw: &str) -> Result<Value,EvalError> {
        let parsed=parse_formula_value(&Formula {raw:raw.into(),dialect:FormulaDialect::Ascii,explicit_tag:false})?;
        eval_formula_exact(&parsed,&BTreeMap::new())
    }
    #[test]
    fn symbolic_decimal_leaves_preserve_display_and_exact_proof_input() {
        let formula = |raw: &str| Formula {
            raw: raw.into(), dialect: FormulaDialect::Ascii, explicit_tag: false,
        };
        assert_eq!(format_formula_body("0.3", &FormulaDialect::Ascii).unwrap(), "0.3");
        assert_eq!(format_formula_body("0.00000000001", &FormulaDialect::Ascii).unwrap(), "0.00000000001");
        assert!(!symbolic_formulas_equivalent(&formula("0.00000000001"), &formula("0")).unwrap());
        assert!(symbolic_formulas_equivalent(&formula("0.1+0.2"), &formula("3/10")).unwrap());
        assert!(symbolic_formulas_equivalent(&formula("0.3^2"), &formula("9/100")).unwrap());
        assert!(!symbolic_formulas_equivalent(&formula("pi"), &formula("3.1415926535")).unwrap());
        assert!(!verify_symbolic_assertion(&formula("0.00000000001"), &formula("0")).unwrap());
    }

    #[test]
    fn formulas_with_different_names_are_not_compared_or_proved() {
        let formula = |raw: &str| Formula {
            raw: raw.to_string(), dialect: FormulaDialect::Ascii, explicit_tag: true,
        };
        for (left, right) in [("y = x + 1", "z = x + 1"), ("y = x + 1", "x + 1"), ("x + 1", "y = x + 1")] {
            let (left, right) = (formula(left), formula(right));
            for message in [
                symbolic_formulas_equivalent(&left, &right).unwrap_err().message(),
                verify_symbolic_assertion(&left, &right).unwrap_err(),
                eval_symbolic_proof_tactic(&[Value::Formula(left.clone()), Value::Formula(right.clone())]).unwrap_err().message(),
            ] {
                assert!(message.contains("두 수식의 이름이 다릅니다"), "{message}");
            }
        }
        for (left, right, same) in [("y = x + 1", "y = 1 + x", true), ("x + 1", "1 + x", true), ("y = x + 1", "y = x + 2", false)] {
            let (left, right) = (formula(left), formula(right));
            assert_eq!(symbolic_formulas_equivalent(&left, &right).unwrap(), same);
            assert_eq!(verify_symbolic_assertion(&left, &right).unwrap(), same);
            let proof = eval_symbolic_proof_tactic(&[Value::Formula(left), Value::Formula(right)]).unwrap();
            assert!(matches!(proof.get("검증"), Some(Value::Bool(value)) if *value == same));
        }
    }

    #[test]
    fn decimal_and_fraction_constants_remain_exact() {
        for raw in ["2/6-1/3", "0.1+0.2-0.3", "3*(1/3)-1", "-(1/3)+2/6", "(1/3)^2-1/9", "3^(0-2)-1/9", "abs(0-1/3)-1/3"] {
            let value=evaluate(raw).unwrap();
            let exact=exact_numeric_from_value(&value).unwrap().unwrap();
            assert_eq!(exact.value.numer().to_string(),"0", "{raw}");
            assert_eq!(exact.value.denom().to_string(),"1", "{raw}");
        }
    }
    #[test]
    fn legacy_division_diagnoses_proven_precision_loss() {
        let check = |raw: &str| {
            let parsed = parse_formula_value(&Formula {
                raw: raw.into(), dialect: FormulaDialect::Ascii, explicit_tag: false,
            }).unwrap();
            eval_formula_fixed64_call(&parsed, &BTreeMap::new())
        };
        for raw in ["1/3", "1/3*3-1", "3*(1/3)", "5^2/7", "abs(-5)/7", "((1/3)^2*9-1)*1000000"] {
            assert!(matches!(check(raw), Err(EvalError::FormulaPrecisionLoss)), "{raw}");
        }
        for raw in ["1/100000000000", "-1/100000000000", "0.00000000001"] {
            assert!(matches!(check(raw), Err(EvalError::FormulaValueTooSmall)), "{raw}");
        }
        for raw in ["1/4", "1/3-1/3", "0.1+0.2", "0.3/1", "sqrt(2)^2-2", "5^2/4", "abs(-3)/2"] {
            assert!(check(raw).is_ok(), "{raw}");
        }
    }

    #[test]
    fn exact_inputs_give_the_exact_answer() {
        use crate::numeric_constraint_plan::FormulaUse;
        let run = |raw: &str, x: i64| {
            let parsed = parse_formula_value(&Formula {
                raw: raw.into(), dialect: FormulaDialect::Ascii, explicit_tag: false,
            }).unwrap();
            let env = BTreeMap::from([("x".to_string(), Value::Fixed64(Fixed64::from_i64(x)))]);
            eval_formula_settled(&parsed, &env, &FormulaUse::Exact { integers: BTreeSet::from(["x".to_string()]), widened: false })
        };
        for (raw, x, numerator, denominator) in [("x*0.1", 10, 1, 1_i64), ("x*0.1", 1_000_000_000, 100_000_000, 1), ("x/5", 2, 2, 5),
            ("x/3", 1, 1, 3), ("(x+5)/(x*x)", 5, 2, 5), ("x^31", 2, 2_147_483_648_i64, 1_i64), ("-x^2/7", 3, -9, 7), ("x/2147483648", 5, 5, 2_147_483_648_i64),
            ("pow(0.1,x)", -9, 1_000_000_000, 1), ("pow(x,3)", -2, -8, 1), ("powi(x,-2)", 3, 1, 9), ("x%0.1", 2291, 0, 1), ("x%0.3", 1, 1, 10),
            ("x%3", -7, -1, 1), ("x%-3", 7, 1, 1), ("mod(x,3)", -7, -1, 1), ("mod(x/2,2)", 7, 3, 2),
            ("round(x/2)", 5, 3, 1), ("round(x/2)", -5, -3, 1), ("round(x/2)", 1, 1, 1), ("round(x*0.1)", 25, 3, 1), ("round(x/3)", 4, 1, 1),
            ("floor(x*0.1)", 30, 3, 1), ("floor(x/2)", -5, -3, 1), ("ceil(x*0.1)", 30, 3, 1), ("ceil(x/2)", -5, -2, 1), ("round(x/2)/2", 5, 3, 2)] {
            let exact = exact_numeric_from_value(&run(raw, x).unwrap()).unwrap().unwrap().value;
            assert_eq!(exact, BigRational::new(numerator.into(), denominator.into()), "{raw} {x}");
        }
        // The source decides the carrier. The value does not.
        for (raw, x, text) in [("x/2", 3, "3/2"), ("x/2", 4, "2"), ("x*0.1", 3, "0.3"), ("x*0.1", 10, "1"), ("x/5", 2, "2/5"), ("0.1*x/4", 3, "0.075")] {
            let value = run(raw, x).unwrap();
            let Value::Rational(ref answer) = value else { panic!("{raw} {x}") };
            assert_eq!(ddonirang_numeric::rational_display::human_text_with_intent(answer.ratio(), answer.display_intent()), text, "{raw} {x}");
        }
        assert!(matches!(run("x*2", 3), Ok(Value::Fixed64(value)) if value == Fixed64::from_i64(6)));
        assert!(matches!(run("x/3", 1), Ok(Value::Rational(_))));
        assert!(matches!(run("x/2147483648", 5), Ok(Value::Rational(_))));
        assert!(matches!(run("sqrt(x)/2", 4), Ok(Value::Fixed64(value)) if value == Fixed64::from_i64(1)));
        assert!(run("1/(x-1)", 1).is_err());
        assert!(run("x^(1/2)", 4).is_err());
        assert!(run("x%0", 4).is_err());
        assert!(run("pow(x,-1)", 0).is_err());
        // A power with a written fraction stays a 수.
        assert!(matches!(run("pow(x,0.5)", 4), Ok(Value::Fixed64(value)) if value == Fixed64::from_i64(2)));
        // A function outside the exact ones rounds half the same way.
        for (raw, x, answer) in [("round(sqrt(x)/2)", 25, 3), ("round(-sqrt(x)/2)", 25, -3), ("round(sqrt(x)/2)", 9, 2), ("round(sqrt(x)/2)", 1, 1), ("round(sqrt(x)/2)", 0, 0)] {
            assert!(matches!(run(raw, x), Ok(Value::Fixed64(value)) if value == Fixed64::from_i64(answer)), "{raw} {x}");
        }
        assert!(fixed64_round_half_away(Fixed64::MAX).is_err());
        assert!(matches!(run("x%3", 7), Ok(Value::Fixed64(value)) if value == Fixed64::from_i64(1)));
    }

    #[test]
    fn written_arithmetic_settles_the_answer_kind() {
        let kind = |raw: &str| formula_arithmetic(&Formula { raw: raw.into(), dialect: FormulaDialect::Ascii, explicit_tag: false });
        for raw in ["x", "2*x+1", "-x^2", "(x+1)^3", "x%2", "mod(x,y)", "pow(x,2)", "round(x/2)", "floor(0.1*x)", "1+abs(x)"] { assert_eq!(kind(raw), FormulaArithmetic::Integral, "{raw}"); }
        for raw in ["x/2", "4/2", "0.5*x", "x^(0-1)", "x^y", "pow(x,y)", "x%0.5", "abs(x)/7"] { assert_eq!(kind(raw), FormulaArithmetic::Fractional, "{raw}"); }
        for raw in ["sqrt(x)", "sqrt(x)%2", "abs(sqrt(x))", "round(sqrt(x))"] { assert_eq!(kind(raw), FormulaArithmetic::Other, "{raw}"); }
    }

    #[test]
    fn zero_divisor_and_unsupported_operations_do_not_succeed() {
        assert!(evaluate("1/(1-1)").is_err());
        assert!(evaluate("1%0").is_err());
        assert!(evaluate("sin(1)").is_err());
        assert!(evaluate("0^(0-1)").is_err());
        assert!(evaluate("2^(1/2)").is_err());
        assert!(evaluate("((9^999)^999)^999").is_err());
    }

    #[test]
    fn injected_fraction_keeps_its_denominator_and_wrong_answer_stays_wrong() {
        let parsed=parse_formula_value(&Formula {
            raw:"3*x-1".into(), dialect:FormulaDialect::Ascii, explicit_tag:false,
        }).unwrap();
        for (answer, numerator, denominator) in [("1/3","0","1"),("1/2","1","2")] {
            let env=BTreeMap::from([("x".to_string(),evaluate(answer).unwrap())]);
            let value=eval_formula_exact(&parsed,&env).unwrap();
            let exact=exact_numeric_from_value(&value).unwrap().unwrap();
            assert_eq!(exact.value.numer().to_string(),numerator);
            assert_eq!(exact.value.denom().to_string(),denominator);
        }
        // A missing input or an approximate carrier cannot manufacture an
        // exact input merely because its current bits look like an integer.
        assert!(eval_formula_exact(&parsed,&BTreeMap::new()).is_err());
        let approximate=BTreeMap::from([("x".to_string(),Value::Fixed64(Fixed64::from_i64(1)))]);
        assert!(eval_formula_exact(&parsed,&approximate).is_err());
    }
}
