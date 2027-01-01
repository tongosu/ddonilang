use super::{
    CanonError, MaegimControlField, MaegimControlItem, MaegimControlPlan, MaegimControlRange,
};
use ddonirang_lang::lexer::{Lexer, Token, TokenKind as K};

pub(super) struct LocatedControl {
    pub(super) item: MaegimControlItem,
    pub(super) name_span: (usize, usize),
    pub(super) literal_span: Option<(usize, usize)>,
}

fn malformed(message: &str) -> CanonError {
    CanonError::new("E_CANON_BAD_MAEGIM", message)
}

fn closing(tokens: &[Token], open: usize, left: &K, right: &K) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, token) in tokens.get(open..)?.iter().enumerate() {
        if token.kind == *left {
            depth += 1;
        } else if token.kind == *right {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

fn opening_paren(tokens: &[Token], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.get(..=close)?.iter().enumerate().rev() {
        match token.kind {
            K::RParen => depth += 1,
            K::LParen => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn source_text<'a>(source: &'a str, tokens: &[Token]) -> &'a str {
    let Some((first, last)) = tokens.first().zip(tokens.last()) else {
        return "";
    };
    &source[first.span.start..last.span.end]
}

fn fields(
    source: &str,
    tokens: &[Token],
    section: Option<&str>,
    output: &mut Vec<MaegimControlField>,
) -> Result<(), CanonError> {
    let mut i = 0;
    while i < tokens.len() {
        let K::Ident(name) = &tokens[i].kind else {
            return Err(malformed("매김 항목 이름이 필요합니다."));
        };
        i += 1;
        if matches!(tokens.get(i).map(|token| &token.kind), Some(K::LBrace)) {
            if section.is_some() || !matches!(name.as_str(), "가늠" | "갈래") {
                return Err(CanonError::new(
                    "E_CANON_MAEGIM_NESTED_SECTION_UNSUPPORTED",
                    format!("매김 중첩 섹션은 가늠/갈래만 허용됩니다: {name}"),
                ));
            }
            let end = closing(tokens, i, &K::LBrace, &K::RBrace)
                .ok_or_else(|| malformed("매김 섹션 닫는 중괄호가 필요합니다."))?;
            fields(source, &tokens[i + 1..end], Some(name), output)?;
            i = end + 1;
            if matches!(tokens.get(i).map(|token| &token.kind), Some(K::Dot)) {
                i += 1;
            }
            continue;
        }
        if !matches!(tokens.get(i).map(|token| &token.kind), Some(K::Colon)) {
            return Err(malformed("매김 항목의 콜론이 필요합니다."));
        }
        let start = i + 1;
        i = start;
        while i < tokens.len() && tokens[i].kind != K::Dot {
            if matches!(tokens[i].kind, K::Ident(_))
                && matches!(tokens.get(i + 1).map(|token| &token.kind), Some(K::Colon))
            {
                break;
            }
            let pair = match tokens[i].kind {
                K::LParen => Some((K::LParen, K::RParen)),
                K::LBracket => Some((K::LBracket, K::RBracket)),
                K::LBrace => Some((K::LBrace, K::RBrace)),
                _ => None,
            };
            if let Some((left, right)) = pair {
                i = closing(tokens, i, &left, &right)
                    .ok_or_else(|| malformed("매김 값의 닫는 구분자가 필요합니다."))?;
            }
            i += 1;
        }
        if start == i {
            return Err(malformed("매김 값과 문장 끝 점이 필요합니다."));
        }
        let value_canon = source_text(source, &tokens[start..i]).trim().to_string();
        let name = if let Some(section) = section {
            let supported = match section {
                "가늠" => matches!(name.as_str(), "범위" | "간격" | "분할수"),
                "갈래" => matches!(name.as_str(), "가만히" | "벗남다룸"),
                _ => false,
            };
            if !supported {
                return Err(CanonError::new(
                    "E_CANON_MAEGIM_NESTED_FIELD_UNSUPPORTED",
                    format!("매김 섹션 {section}에서 지원하지 않는 항목입니다: {name}"),
                ));
            }
            format!("{section}.{name}")
        } else {
            name.clone()
        };
        output.push(MaegimControlField { name, value_canon });
        if i < tokens.len() && tokens[i].kind == K::Dot {
            i += 1;
        }
    }
    Ok(())
}

fn literal_span(tokens: &[Token]) -> Option<(usize, usize)> {
    let numeric = |token: &Token| matches!(token.kind, K::Integer(_) | K::Float(_));
    match tokens {
        [value] if numeric(value) => Some((value.span.start, value.span.end)),
        [sign, value]
            if matches!(sign.kind, K::Plus | K::Minus)
                && numeric(value)
                && sign.span.end == value.span.start =>
        {
            Some((sign.span.start, value.span.end))
        }
        _ => None,
    }
}

fn project(
    source: &str,
    tokens: &[Token],
    keyword: usize,
    brace: usize,
    end: usize,
) -> Result<LocatedControl, CanonError> {
    let close = keyword.checked_sub(1).ok_or_else(|| malformed("매김 초기값이 필요합니다."))?;
    let (init, init_tokens) = if tokens[close].kind == K::RParen {
        let open = opening_paren(tokens, close).ok_or_else(|| malformed("매김 초기값 괄호가 필요합니다."))?;
        (open, &tokens[open + 1..close])
    } else {
        // The checked source also permits a bare numeric literal.
        let start = if close > 0 && matches!(tokens[close - 1].kind, K::Plus | K::Minus)
            && tokens[close - 1].span.end == tokens[close].span.start { close - 1 } else { close };
        let literal = &tokens[start..keyword];
        if literal_span(literal).is_none() {
            return Err(CanonError::new("E_CANON_MAEGIM_GROUPED_VALUE_REQUIRED",
                "매김은 숫자 또는 (<식>) 매김 { ... } 형태여야 합니다."));
        }
        (start, literal)
    };
    let op = init
        .checked_sub(1)
        .filter(|&i| matches!(tokens[i].kind, K::Define | K::Equals | K::Arrow))
        .ok_or_else(|| malformed("매김에 결속된 채비 선언이 필요합니다."))?;
    let boundary = tokens[..op]
        .iter()
        .rposition(|token| matches!(token.kind, K::LBrace | K::Dot))
        .map_or(0, |index| index + 1);
    let head = &tokens[boundary..op];
    let Some(Token {
        kind: K::Ident(name),
        span,
        ..
    }) = head.first()
    else {
        return Err(malformed("매김에 결속된 채비 이름이 필요합니다."));
    };
    let type_name = match head.get(1).map(|token| &token.kind) {
        Some(K::Colon) if head.len() > 2 => source_text(source, &head[2..]).to_string(),
        None => String::new(),
        _ => return Err(malformed("매김에 결속된 채비 씨가 올바르지 않습니다.")),
    };
    let mut projected = Vec::new();
    fields(source, &tokens[brace + 1..end], None, &mut projected)?;
    let field = |name: &str| {
        projected
            .iter()
            .find(|f| super::maegim_field_leaf_name(&f.name) == name)
    };
    let range = field("범위")
        .and_then(|f| super::parse_fallback_range(&f.value_canon))
        .map(
            |(min_expr_canon, max_expr_canon, inclusive_end)| MaegimControlRange {
                min_expr_canon,
                max_expr_canon,
                inclusive_end,
            },
        );
    let step_expr_canon = field("간격").map(|f| f.value_canon.clone());
    let split_count_expr_canon = field("분할수").map(|f| f.value_canon.clone());
    if step_expr_canon.is_some() && split_count_expr_canon.is_some() {
        return Err(CanonError::new(
            "E_CANON_MAEGIM_STEP_SPLIT_CONFLICT",
            "매김에서 간격과 분할수는 동시에 사용할 수 없습니다.",
        ));
    }
    Ok(LocatedControl {
        name_span: (span.start, span.end),
        literal_span: literal_span(init_tokens),
        item: MaegimControlItem {
            name: name.clone(),
            decl_kind: if tokens[op].kind == K::Equals {
                "butbak"
            } else {
                "gureut"
            }
            .into(),
            type_name,
            init_expr_canon: source_text(source, init_tokens).trim().into(),
            fields: projected,
            range,
            step_expr_canon,
            split_count_expr_canon,
        },
    })
}

fn validate(source: &str) -> Result<super::CanonOutput, CanonError> {
    crate::runtime_surface::canonicalize_shared_source_with_supported_profile(
        source,
        Some("v1-core-v25"),
    )
    .map_err(|error| CanonError::new("E_PARSE", error))
}

pub(super) fn controls(source: &str) -> Result<Vec<LocatedControl>, CanonError> {
    validate(source)?;
    controls_from_checked_source(source)
}

fn controls_from_checked_source(source: &str) -> Result<Vec<LocatedControl>, CanonError> {
    let tokens = Lexer::new(source)
        .tokenize()
        .map_err(|error| CanonError::new("E_PARSE", error.to_string()))?;
    let mut controls = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if matches!(&tokens[i].kind, K::Ident(name) | K::Josa(name) if name == "매김" || name == "조건")
        {
            let mut brace = i + 1;
            if matches!(tokens.get(brace).map(|t| &t.kind), Some(K::Colon)) {
                brace += 1;
            }
            if matches!(tokens.get(brace).map(|t| &t.kind), Some(K::LBrace)) {
                let end = closing(&tokens, brace, &K::LBrace, &K::RBrace)
                    .ok_or_else(|| malformed("매김 닫는 중괄호가 필요합니다."))?;
                controls.push(project(source, &tokens, i, brace, end)?);
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    Ok(controls)
}

pub(super) fn canonicalize_with_plan(source: &str) -> Result<super::CanonOutput, CanonError> {
    let mut canonical = validate(source)?;
    canonical.maegim_control_json = project_plan(source)?;
    Ok(canonical)
}

pub(super) fn plan(source: &str) -> Result<String, CanonError> {
    validate(source)?;
    project_plan(source)
}

fn project_plan(source: &str) -> Result<String, CanonError> {
    MaegimControlPlan {
        controls: controls_from_checked_source(source)?
            .into_iter()
            .map(|value| value.item)
            .collect(),
    }
    .to_json_string()
}
