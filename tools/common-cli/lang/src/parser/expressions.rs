//! Existing expression precedence and primary parser methods; syntax and source spans unchanged.
use super::*;

impl Parser {
    /// The existing Korean single-value bare call is parenthesized and has
    /// exactly one value name followed by one callable token. Keep this lane
    /// separate from space-native, mixed, and multi-argument syntax.
    pub(super) fn single_bare_name_call_position(&self, value: usize, callable: usize) -> bool {
        self.source_epoch == SourceEpoch::V25
            && !self.j1_executable_type_roles
            && value.checked_sub(1).and_then(|index| self.tokens.get(index))
                .is_some_and(|token| matches!(token.kind, TokenKind::LParen))
            && self.tokens.get(callable).is_some_and(|token| matches!(token.kind, TokenKind::Ident(_)))
            && self.tokens.get(callable + 1).is_some_and(|token| matches!(token.kind, TokenKind::RParen))
    }

    /// Split only an already-bound value in this lexical scope. In v25 the
    /// lexer may leave an incomplete suffix (`반지름으` + `로`), so recover the
    /// complete contiguous spelling before checking all possible boundaries.
    /// The call elaborator still validates the actual particle/pin owner.
    fn split_bound_value_particle(&mut self) -> Result<(), ParseError> {
        let token = self.current().clone();
        let TokenKind::Ident(word) = &token.kind else { return Ok(()); };
        let adjacent = (self.source_epoch == SourceEpoch::V25).then(||
            self.tokens.get(self.pos + 1).filter(|next|
                token.span.end == next.span.start && matches!(next.kind, TokenKind::Josa(_))))
            .flatten();
        let whole = adjacent.map_or_else(|| word.clone(), |next| format!("{}{}", word, next.raw));
        let following = self.pos + if adjacent.is_some() { 2 } else { 1 };
        if let Some(suffix) = adjacent {
            if self.tokens.get(following).is_some_and(|next| matches!(next.kind, TokenKind::LBracket))
                && self.pattern_name_is_bound(&whole)
            {
                let mut value = token;
                value.span.end = suffix.span.end;
                value.kind = TokenKind::Ident(whole.clone());
                value.raw = whole;
                self.tokens[self.pos] = value;
                self.tokens.remove(self.pos + 1);
                return Ok(());
            }
        }
        // Explicit ForEach owns the existing `에 대해` grammatical boundary.
        let foreach_relation = self.tokens.get(following)
            .is_some_and(|next| matches!(next.kind, TokenKind::KwDaehae));
        if self.source_epoch != SourceEpoch::V25 && !foreach_relation
            && !self.pattern_name_is_bound(&whole)
            && self.tokens.get(following).is_some_and(|next| matches!(next.kind, TokenKind::Ident(_)))
        {
            if let Some(base) = whole.strip_suffix("의").filter(|base| self.pattern_name_is_bound(base)) {
                return Err(ParseError {
                    span: self.to_ast_span(crate::lexer::Span::new(token.span.start + base.len(), token.span.end)),
                    message: "E_FIELD_POSSESSIVE_SURFACE_FORBIDDEN: field 접근은 붙여 쓴 `A.B`만 허용합니다; `A의 B`와 `~의` pin 별칭은 지원하지 않습니다".into(),
                });
            }
        }
        if self.source_epoch != SourceEpoch::V25 && !foreach_relation
            && !word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return Ok(());
        }
        if !foreach_relation && !self.tokens.get(following).is_some_and(|next| matches!(next.kind,
            TokenKind::Ident(_) | TokenKind::Josa(_) | TokenKind::LParen
            | TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::StringLit(_))) {
            return Ok(());
        }
        let end = adjacent.map_or(token.span.end, |next| next.span.end);
        let had_adjacent = adjacent.is_some();
        if self.source_epoch == SourceEpoch::V25 && !foreach_relation {
            if let Some((value, suffix)) = self.capture_attached_names(&token, end) {
                self.tokens[self.pos] = value;
                if had_adjacent { self.tokens[self.pos + 1] = suffix; }
                else { self.tokens.insert(self.pos + 1, suffix); }
                return Ok(());
            }
            // A lexer-split suffix can instead be part of the declared whole
            // name. Actual split candidates above retain their ambiguity check.
            if had_adjacent && self.pattern_name_is_bound(&whole)
                && self.single_bare_name_call_position(self.pos, following)
            {
                let mut value = token.clone();
                value.span.end = end;
                value.kind = TokenKind::Ident(whole.clone());
                value.raw = whole;
                self.tokens[self.pos] = value;
                self.tokens.remove(self.pos + 1);
                return Ok(());
            }
        }
        let candidates: Vec<_> = ["에게서", "으로", "에서", "에게", "부터", "까지",
            "한테", "를", "을", "가", "이", "은", "는", "의", "로", "와", "과", "에"]
            .into_iter().filter_map(|particle| {
                if foreach_relation && particle != "에" { return None; }
                let base = whole.strip_suffix(particle)?;
                (!base.is_empty() && base.chars().all(|c|
                    ((self.source_epoch == SourceEpoch::V25 || foreach_relation) && c.is_alphanumeric())
                    || c.is_ascii_alphanumeric() || c == '_')
                    && (self.pattern_name_is_bound(base) || (foreach_relation && self.source_epoch != SourceEpoch::V25)))
                    .then_some((base.to_string(), particle))
            }).collect();
        if candidates.is_empty() { return Ok(()); }
        if candidates.len() != 1 || self.name_may_be_bound(&whole) {
            return Err(ParseError { span: self.to_ast_span(crate::lexer::Span::new(token.span.start, end)),
                message: format!("E_PARTICLE_NAME_AMBIGUOUS: '{}'의 이름·조사 결속이 유일하지 않습니다", whole) });
        }
        let (base, particle) = &candidates[0];
        let boundary = token.span.start + base.len();
        let mut value = token.clone();
        value.kind = TokenKind::Ident(base.clone());
        value.raw = base.clone();
        value.span.end = boundary;
        let mut suffix = token;
        suffix.kind = TokenKind::Josa((*particle).to_string());
        suffix.raw = (*particle).to_string();
        suffix.span.start = boundary;
        suffix.span.end = end;
        self.tokens[self.pos] = value;
        if had_adjacent { self.tokens[self.pos + 1] = suffix; }
        else { self.tokens.insert(self.pos + 1, suffix); }
        Ok(())
    }

    // Reconstruct only a reserved literal boundary that the legacy lexer may
    // have split as `거짓으` + `로`. Ordinary identifier splitting and the
    // selected callable's actual particle/pin validation remain unchanged.
    fn split_reserved_literal_particle(&mut self) -> Result<Option<bool>, ParseError> {
        if self.source_epoch != SourceEpoch::V25 { return Ok(None); }
        let token = self.current().clone();
        let TokenKind::Ident(word) = &token.kind else { return Ok(None); };
        let adjacent = self.tokens.get(self.pos + 1).filter(|next|
            token.span.end == next.span.start && matches!(next.kind, TokenKind::Josa(_)));
        let whole = match adjacent { Some(next) => format!("{}{}", word, next.raw), None => word.clone() };
        let following = self.pos + if adjacent.is_some() { 2 } else { 1 };
        if !self.tokens.get(following).is_some_and(|next| matches!(next.kind,
            TokenKind::Ident(_) | TokenKind::Josa(_) | TokenKind::LParen
            | TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::StringLit(_))) { return Ok(None); }
        let candidate = ["참", "거짓"].into_iter().find_map(|literal| {
            let suffix = whole.strip_prefix(literal)?;
            ["에게서", "으로", "에서", "에게", "부터", "까지", "한테", "를", "을", "가", "이", "은", "는", "의", "로", "와", "과", "에"]
                .contains(&suffix).then_some((literal, suffix))
        });
        let Some((literal, particle)) = candidate else { return Ok(None); };
        if self.pattern_name_is_bound(literal) { return Ok(None); }
        let end = adjacent.map_or(token.span.end, |next| next.span.end);
        if self.name_may_be_bound(word) || self.name_may_be_bound(&whole) {
            return Err(ParseError { span: self.to_ast_span(crate::lexer::Span::new(token.span.start, end)),
                message: format!("E_PARTICLE_NAME_AMBIGUOUS: '{}'의 이름·참거짓·조사 결속이 유일하지 않습니다", whole) });
        }
        let boundary = token.span.start + literal.len();
        let had_adjacent = adjacent.is_some();
        let mut value = token.clone(); value.kind = TokenKind::Ident(literal.into());
        value.raw = literal.into(); value.span.end = boundary;
        let mut suffix = token; suffix.kind = TokenKind::Josa(particle.into());
        suffix.raw = particle.into(); suffix.span.start = boundary; suffix.span.end = end;
        self.tokens[self.pos] = value;
        if had_adjacent { self.tokens[self.pos + 1] = suffix; }
        else { self.tokens.insert(self.pos + 1, suffix); }
        Ok(Some(literal == "참"))
    }

    pub(super) fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        if self.source_epoch == SourceEpoch::V25 {
            let checkpoint=self.pos;
            let start=self.to_ast_span(self.current().span);
            let mut parameter_tokens=Vec::new();
            // The same prefix can begin a call. Validate binder names only
            // after recognizing the anonymous-function arrow.
            if self.check_ident() {parameter_tokens.push(self.advance());}
            else if self.check(&TokenKind::LParen) {
                self.advance();
                while self.check_ident() {
                    parameter_tokens.push(self.advance());
                    if !self.check(&TokenKind::Comma){break;}self.advance();
                }
                if self.check(&TokenKind::RParen){self.advance();}else{self.pos=checkpoint;}
            }
            let arrow=self.check(&TokenKind::Pipe) && self.peek_kind_n_is(1,|k|matches!(k,TokenKind::RightArrow))
                && self.tokens[self.pos].span.end==self.tokens[self.pos+1].span.start;
            if self.pos!=checkpoint && arrow {
                let mut params=Vec::with_capacity(parameter_tokens.len());
                for token in parameter_tokens {
                    self.validate_ident_token(&token)?;
                    params.push(token.name().to_owned());
                }
                self.advance();self.advance();
                let mut seen=std::collections::HashSet::new();
                if params.iter().any(|p|!seen.insert(p.clone())){return Err(self.error("함수 받는자리 중복"));}
                let body=if self.check(&TokenKind::LBrace){self.parse_anonymous_block(&params)?}else{
                    // Expression and block bodies share the actual authored
                    // parameter scope, including particle/name boundaries.
                    self.enter_scope();
                    if let Some(scope)=self.declared_scopes.last_mut(){scope.ordinary.extend(params.iter().cloned());}
                    let parsed=self.parse_expr();self.exit_scope();parsed?
                };
                return Ok(Expr::new(self.next_id(),start.merge(&body.span),ExprKind::SeedLiteral{param:params.join(", "),body:Box::new(body)}));
            }
            self.pos=checkpoint;
        }
        let mut value = self.parse_pipe()?;
        if !self.at_absence_default() {
            return Ok(value);
        }
        // Right associative, below pipes. Do not recurse on a long chain.
        let mut operands = Vec::new();
        while self.at_absence_default() {
            self.advance();
            operands.push(value);
            value = self.parse_pipe()?;
        }
        for left in operands.into_iter().rev() {
            value = self.absence_default(left, value);
        }
        Ok(value)
    }

    pub(super) fn at_absence_default(&self) -> bool {
        self.source_epoch == SourceEpoch::V25 && !self.j1_executable_type_roles
            && self.current().raw == "없으면"
            && self.pos > 0 && matches!(self.tokens[self.pos - 1].kind, TokenKind::RParen)
            && self.peek_starts_expr()
            && !self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Plus | TokenKind::Minus | TokenKind::At))
    }

    // Keep the lookup in a private local. Choice evaluates just the selected
    // branch, including when work is suspended and resumed in the evaluator.
    fn absence_default(&mut self, left: Expr, fallback: Expr) -> Expr {
        let span = left.source_group_span.unwrap_or(left.span).merge(&fallback.span);
        let site = left.span;
        let id = self.next_id();
        let name = format!("없으면#{id}");
        let read = Expr::new(self.next_id(), site, ExprKind::Var(name.clone()));
        let test = Expr::new(self.next_id(), site, ExprKind::Var(name.clone()));
        let arg = self.new_arg_binding(test);
        let condition = Expr::new(self.next_id(), site, ExprKind::Call {
            func: "없는가".into(), args: vec![arg],
        });
        let result = Expr::new(self.next_id(), span, ExprKind::Choice {
            condition: Box::new(condition), then_value: Box::new(fallback), else_value: Box::new(read),
        });
        let binding = Stmt::Definition {
            id: self.next_id(), span: site, mood: Mood::Declarative,
            name, type_ref: TypeRef::Infer, value: left, reaction: None,
        };
        let statements = Body { id: self.next_id(), span: site, stmts: vec![binding] };
        Expr::new(id, span, ExprKind::FunctionBlock { statements, result: Box::new(result) })
    }

    pub(super) fn parse_pipe(&mut self) -> Result<Expr, ParseError> {
        let expr = self.parse_logical_or()?;
        if !self.check(&TokenKind::KwHaeseo) {
            return Ok(expr);
        }
        let mut stages = vec![expr];
        while self.check(&TokenKind::KwHaeseo) {
            if let Some(prev) = stages.last() {
                match &prev.kind {
                    ExprKind::Eval {
                        mode: ThunkEvalMode::Pipe,
                        ..
                    } => {}
                    ExprKind::Eval { .. } => {
                        return Err(ParseError {
                            span: prev.span,
                            message: "Gate0: {..}한것/인것/아닌것/하고 해서 표기는 금지입니다. {..}해서를 사용하세요".to_string(),
                        });
                    }
                    ExprKind::Thunk(_) => {
                        return Err(ParseError {
                            span: prev.span,
                            message: "Gate0: 토막 파이프는 {..}해서로 연결해야 합니다".to_string(),
                        });
                    }
                    _ => {}
                }
            }
            self.advance();
            let stage = self.parse_logical_or()?;
            if !matches!(stage.kind, ExprKind::Call { .. }) {
                return Err(ParseError {
                    span: stage.span,
                    message: "PIPE-CALL-ONLY-01: 파이프 단계는 호출식만 허용합니다".to_string(),
                });
            }
            stages.push(stage);
        }
        let span = stages
            .first()
            .expect("pipe stage")
            .span
            .merge(&stages.last().expect("pipe stage").span);
        Ok(Expr::new(self.next_id(), span, ExprKind::Pipe { stages }))
    }
    pub(super) fn parse_logical_or(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.parse_logical_and()?;
        while self.is_logical_or_op() {
            let japanese = self.is_j1_term_at_cursor("또는");
            let token = self.advance();
            let op = if japanese { "또는".to_owned() } else { token.raw };
            let r = self.parse_logical_and()?;
            l = Expr::new(
                self.next_id(),
                l.span.merge(&r.span),
                ExprKind::Infix {
                    left: Box::new(l),
                    op,
                    right: Box::new(r),
                },
            );
        }
        Ok(l)
    }
    pub(super) fn parse_logical_and(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.parse_equality()?;
        while self.is_logical_and_op() {
            let japanese = self.is_j1_term_at_cursor("그리고");
            let token = self.advance();
            let op = if japanese { "그리고".to_owned() } else { token.raw };
            let r = self.parse_equality()?;
            l = Expr::new(
                self.next_id(),
                l.span.merge(&r.span),
                ExprKind::Infix {
                    left: Box::new(l),
                    op,
                    right: Box::new(r),
                },
            );
        }
        Ok(l)
    }
    pub(super) fn is_logical_and_op(&self) -> bool {
        matches!(self.current().kind, TokenKind::And)
            || matches!(&self.current().kind, TokenKind::Ident(name) if name == "그리고")
            || self.is_j1_term_at_cursor("그리고")
            || (self.mathematical_condition && self.current().raw == "이고")
    }
    pub(super) fn is_logical_or_op(&self) -> bool {
        matches!(self.current().kind, TokenKind::Or)
            || matches!(&self.current().kind, TokenKind::Ident(name) if name == "또는")
            || self.is_j1_term_at_cursor("또는")
    }
    pub(super) fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.parse_comparison()?;
        let mut compared = false;
        while matches!(
            self.current().kind,
            TokenKind::RelationEq | TokenKind::EqEq | TokenKind::NotEq
        ) {
            let same = !matches!(self.current().kind, TokenKind::RelationEq);
            // `a == b == c` would compare the truth value of `a == b` with `c`.
            if compared && same && self.source_epoch == SourceEpoch::V25 {
                return Err(self.error("E_COMPARISON_CHAIN: 견줌은 한 번에 둘씩만 합니다. `첫 == 둘 그리고 둘 == 셋`처럼 나눠 적거나, 참거짓끼리 견주려면 괄호로 묶어 주세요"));
            }
            compared |= same;
            let op = self.advance().raw.clone();
            let r = self.parse_comparison()?;
            l = Expr::new(
                self.next_id(),
                l.span.merge(&r.span),
                ExprKind::Infix {
                    left: Box::new(l),
                    op,
                    right: Box::new(r),
                },
            );
        }
        Ok(l)
    }
    pub(super) fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.parse_range()?;
        while matches!(
            self.current().kind,
            TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
        ) {
            let op = self.advance().raw.clone();
            let r = self.parse_range()?;
            l = Expr::new(
                self.next_id(),
                l.span.merge(&r.span),
                ExprKind::Infix {
                    left: Box::new(l),
                    op,
                    right: Box::new(r),
                },
            );
        }
        Ok(l)
    }
    pub(super) fn parse_range(&mut self) -> Result<Expr, ParseError> {
        let left = self.parse_addition()?;
        if self.starts_progression_particle_call() {
            return self.parse_progression_particle_call(left);
        }
        if !matches!(self.current().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
            return Ok(left);
        }
        let op = self.advance();
        let mut inclusive = matches!(op.kind, TokenKind::DotDotEq);
        if self.source_epoch == SourceEpoch::V25 {
            if let Some(span) = self.negative_step_word_ahead() {
                return Err(ParseError {
                    span,
                    message: "E_RANGE_STEP_SHAPE: `씩` 앞에는 음수를 적지 않습니다. 음수 간격은 `6..(-2)..=0`처럼 가운데에 적으세요".into(),
                });
            }
        }
        let mut right = self.parse_addition()?;
        let mut flag_span = op.span;
        let mut step = None;
        // `0..=8 2씩` reads its step after its end; `0..2..=8` reads it before.
        let mut step_after_end = false;
        if self.source_epoch == SourceEpoch::V25 {
            if matches!(self.current().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
                // `시작..간격..=끝`: the middle `..` only separates the step, and the
                // last mark alone says whether the end is counted.
                if op.raw != ".." || self.current().raw == ".." {
                    return Err(ParseError {
                        span: left.span.merge(&self.to_ast_span(self.current().span)),
                        message: "E_RANGE_STEP_SHAPE: 간격을 둔 범위는 `0..2..=8`이나 `0..2..<8`처럼 `시작..간격..=끝`으로 적습니다. 가운데는 `..`, 끝 앞에는 `..=`(끝 포함)나 `..<`(끝 빼기)를 한 번만 씁니다".into(),
                    });
                }
                let end_op = self.advance();
                inclusive = matches!(end_op.kind, TokenKind::DotDotEq);
                flag_span = end_op.span;
                step = Some(std::mem::replace(&mut right, self.parse_addition()?));
                if matches!(self.current().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
                    return Err(ParseError {
                        span: left.span.merge(&self.to_ast_span(self.current().span)),
                        message: "E_RANGE_STEP_SHAPE: 범위에는 간격을 하나만 적습니다. `0..2..=8`처럼 `시작..간격..=끝`으로 적으세요".into(),
                    });
                }
            }
            if let Some(count) = self.range_step_word()? {
                if step.is_some() {
                    return Err(ParseError {
                        span: left.span.merge(&count.span),
                        message: "E_RANGE_STEP_SHAPE: 간격을 두 번 적었습니다. `0..2..=8`이나 `0..=8 2씩` 가운데 하나로만 적으세요".into(),
                    });
                }
                if op.raw == ".." {
                    return Err(ParseError {
                        span: left.span.merge(&count.span),
                        message: "E_RANGE_STEP_SHAPE: `씩`은 끝이 정해진 범위 뒤에 적습니다. 끝을 포함하면 `0..=8 2씩`, 빼면 `0..<8 2씩`으로 적으세요".into(),
                    });
                }
                step = Some(count);
                step_after_end = true;
            } else if let ExprKind::Call { func, args } = &right.kind {
                // `0..=(4) 2씩`: the closing parenthesis hands `2씩` to the call reader.
                // A name that begins with a digit cannot be a callable, so say what happened.
                let digits = func.strip_suffix("씩").is_some_and(|count| !count.is_empty() && count.chars().all(|ch| ch.is_ascii_digit()));
                if digits && args.len() == 1 {
                    return Err(ParseError {
                        span: right.span,
                        message: format!("E_RANGE_STEP_SHAPE: 끝이 괄호로 끝나면 뒤의 `{func}`{particle} 셈씨 부름으로 읽힙니다. `시작..간격..=끝` 꼴로 적거나 끝의 괄호를 벗기세요",
                            particle = crate::name_particle(&func, "이")),
                    });
                }
            }
        }
        if let Some(step) = &step {
            Self::static_range_step(&left, step, &right)?;
        }
        if self.source_epoch == SourceEpoch::V25 && op.raw == ".." && step.is_none() {
            self.authored_advice.push((
                self.to_ast_span(op.span),
                "W_RANGE_END_MARK",
                "끝을 빼려면 `0..<3`, 끝까지 넣으려면 `0..=3`처럼 적으세요. 지금은 끝을 뺍니다.".into(),
            ));
        }
        let op_span = flag_span;
        let span = left.span.merge(&right.span);
        let mut arg_start = self.new_arg_binding(left);
        arg_start.resolved_pin = Some("시작".to_string());
        arg_start.binding_reason = BindingReason::UserFixed;
        let mut arg_end = self.new_arg_binding(right);
        arg_end.resolved_pin = Some("끝".to_string());
        arg_end.binding_reason = BindingReason::UserFixed;
        let flag_value = if inclusive { 1 } else { 0 };
        let flag_expr = Expr::new(
            self.next_id(),
            self.to_ast_span(op_span),
            ExprKind::Literal(Literal::Fixed64(Fixed64::from_i64(flag_value))),
        );
        let mut arg_flag = self.new_arg_binding(flag_expr);
        arg_flag.resolved_pin = Some("끝포함".to_string());
        arg_flag.binding_reason = BindingReason::UserFixed;
        let mut args = vec![arg_start, arg_end, arg_flag];
        if let Some(step) = step {
            let mut arg_step = self.new_arg_binding(step);
            arg_step.resolved_pin = Some("간격".to_string());
            arg_step.binding_reason = BindingReason::UserFixed;
            if step_after_end {
                // Written order is 시작, 끝, 간격. A fifth place marks this order.
                let marker = Expr::new(self.next_id(), self.to_ast_span(op_span), ExprKind::Literal(Literal::Fixed64(Fixed64::from_i64(0))));
                let mut arg_marker = self.new_arg_binding(marker);
                arg_marker.resolved_pin = Some("씩".to_string());
                arg_marker.binding_reason = BindingReason::UserFixed;
                args.push(arg_step);
                args.push(arg_marker);
            } else {
                // Written order is 시작, 간격, 끝: the step is read before the end.
                args.insert(1, arg_step);
            }
        }
        Ok(Expr::new(
            self.next_id(),
            span,
            ExprKind::Call {
                args,
                func: "표준.범위".to_string(),
            },
        ))
    }

    /// `2씩` after a finished range, as in `0..=8 2씩`. The count is a whole
    /// number or a name; anything longer goes in the `시작..간격..=끝` form.
    /// `6..=0 (-2)씩` or `6..=0 -2씩`: a minus sign right before the step word.
    fn negative_step_word_ahead(&self) -> Option<Span> {
        let text = |at: usize| self.tokens.get(at).and_then(|token| self.source.get(token.span.start..token.span.end)).unwrap_or("");
        let digits = |word: &str| !word.is_empty() && word.chars().all(|ch| ch.is_ascii_digit());
        for at in self.pos..self.tokens.len().min(self.pos + 16) {
            match self.tokens[at].kind {
                TokenKind::Dot | TokenKind::LBrace | TokenKind::Comma => return None,
                TokenKind::Minus => {
                    let next = text(at + 1);
                    let counted = next.find("씩").is_some_and(|cut| digits(&next[..cut]))
                        || (digits(next) && text(at + 2).starts_with("씩")
                            && self.tokens[at + 1].span.end == self.tokens[at + 2].span.start);
                    let closed = digits(next) && matches!(self.tokens.get(at + 2).map(|token| &token.kind), Some(TokenKind::RParen))
                        && text(at + 3).starts_with("씩");
                    if counted || closed {
                        return Some(self.to_ast_span(self.tokens[at].span));
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn range_step_word(&mut self) -> Result<Option<Expr>, ParseError> {
        let token = self.current().clone();
        let Some(written) = self.source.get(token.span.start..token.span.end) else { return Ok(None) };
        // The lexer may hand over `2씩`, `2씩에` or `2` then `씩…`.
        let (count_text, tail_at) = if let Some(at) = written.find("씩") {
            (&written[..at], token.span.start + at)
        } else {
            let Some(next) = self.tokens.get(self.pos + 1) else { return Ok(None) };
            let next_text = self.source.get(next.span.start..next.span.end).unwrap_or("");
            if next.span.start != token.span.end || !next_text.starts_with("씩") { return Ok(None) }
            (written, next.span.start)
        };
        if count_text.is_empty() { return Ok(None) }
        let count_span = Span::new(token.span.start, tail_at);
        // The step word carries a small whole number. A larger one would be
        // squeezed into the fixed-point range, so it is sent to the middle form.
        if count_text.chars().all(|ch| ch.is_ascii_digit())
            && count_text.parse::<i64>().map_or(true, |number| number > i64::from(i32::MAX)) {
            return Err(ParseError {
                span: count_span,
                message: format!("E_RANGE_STEP_SHAPE: `씩` 앞의 수가 너무 큽니다({}까지). 큰 간격은 `0..5000000000..=10000000000`처럼 가운데에 적으세요", i32::MAX),
            });
        }
        let kind = if let Ok(number) = count_text.parse::<i64>() {
            ExprKind::Literal(Literal::Fixed64(Fixed64::from_i64(number)))
        } else if count_text.chars().all(|ch| ch.is_alphanumeric() || ch == '_') && !count_text.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
            ExprKind::Var(count_text.to_string())
        } else {
            return Err(ParseError {
                span: count_span,
                message: "E_RANGE_STEP_SHAPE: `씩` 앞에는 수나 이름 하나를 적습니다. 셈식은 `0..(간격 * 2)..=8`처럼 가운데에 적으세요".into(),
            });
        };
        let count = Expr::new(self.next_id(), count_span, kind);
        // Leave whatever follows `씩` (a particle such as `에`) for the caller.
        let after = tail_at + "씩".len();
        let mut end_index = self.pos;
        while self.tokens[end_index].span.end < after { end_index += 1; }
        let last = self.tokens[end_index].clone();
        // The step stays in the token list as one token. A reading that is
        // given up and tried again (a parenthesized value is read twice) must
        // find the step there the second time too.
        let word = self.source[token.span.start..after].to_string();
        let mut rest = vec![Token { kind: TokenKind::Ident(word.clone()), raw: word, span: crate::lexer::Span::new(token.span.start, after) }];
        if after < last.span.end {
            let text = self.source[after..last.span.end].to_string();
            rest.push(Token { kind: TokenKind::Josa(text.clone()), raw: text, span: crate::lexer::Span::new(after, last.span.end) });
        }
        self.tokens.splice(self.pos..=end_index, rest);
        self.advance();
        Ok(Some(count))
    }

    /// What can be told before the run: a step of zero, and a step that walks
    /// away from the end.
    fn static_range_step(start: &Expr, step: &Expr, end: &Expr) -> Result<(), ParseError> {
        fn whole(expr: &Expr) -> Option<i64> {
            if let Some(operand) = expr.source_negated_operand() { return whole(operand).map(|value| -value); }
            match &expr.kind {
                ExprKind::Literal(Literal::Int(value)) => Some(*value),
                ExprKind::Literal(Literal::Fixed64(value)) if value.frac_part() == 0 => Some(value.int_part()),
                _ => None,
            }
        }
        let Some(by) = whole(step) else { return Ok(()) };
        if by == 0 {
            return Err(ParseError { span: step.span, message: "E_RANGE_STEP_ZERO: 범위의 간격은 0이 될 수 없습니다".into() });
        }
        if let (Some(from), Some(to)) = (whole(start), whole(end)) {
            if (to > from && by < 0) || (to < from && by > 0) {
                return Err(ParseError {
                    span: start.span.merge(&end.span),
                    message: format!("E_RANGE_STEP_DIRECTION: {from}에서 {to}(으)로 가는데 간격이 {by}입니다. 간격의 부호를 바꾸세요"),
                });
            }
        }
        Ok(())
    }
    pub(super) fn parse_addition(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.parse_multiplication()?;
        while matches!(self.current().kind, TokenKind::Plus | TokenKind::Minus) {
            let op = self.advance().raw.clone();
            let r = self.parse_multiplication()?;
            l = Expr::new(
                self.next_id(),
                l.span.merge(&r.span),
                ExprKind::Infix {
                    left: Box::new(l),
                    op,
                    right: Box::new(r),
                },
            );
        }
        Ok(l)
    }
    // This is a spelling check, not a rewrite of the division tree.
    // Keep a whole quotient (6/2) and decimal operands on the ordinary path.
    fn attached_fraction(left: &str, right: &str) -> bool {
        let numerator = left.strip_prefix('-').unwrap_or(left);
        if numerator.is_empty() || right.is_empty()
            || !numerator.bytes().all(|c| c.is_ascii_digit())
            || !right.bytes().all(|c| c.is_ascii_digit())
        {
            return false;
        }
        if let (Ok(n), Ok(d)) = (numerator.parse::<u128>(), right.parse::<u128>()) {
            return d != 0 && n % d != 0;
        }
        // Do not make the diagnosis depend on a machine integer width.
        use ddonirang_core::exact_decimal::{parse_exact_decimal, ExactDecimalLimits};
        let parse = |text: &str| parse_exact_decimal(text, ExactDecimalLimits::arbitrary_precision());
        match (parse(numerator), parse(right)) {
            (Ok(n), Ok(d)) if d.numer().bits() != 0 => (n.numer() % d.numer()).bits() != 0,
            _ => false,
        }
    }

    fn check_attached_fraction(&self, previous: Option<Span>, operator: Span, right: &Expr) -> Result<(), ParseError> {
        let Some(left) = previous else { return Ok(()); };
        let ExprKind::Suffix { value, at: AtSuffix::Unit(_) } = &right.kind else { return Ok(()); };
        if left.end != operator.start || operator.end != right.span.start
            || right.source_group_span.is_some() || value.source_group_span.is_some()
            || value.span.start != right.span.start
        {
            return Ok(());
        }
        let Some(numerator) = self.source.get(left.start..left.end) else { return Ok(()); };
        let Some(denominator) = self.source.get(value.span.start..value.span.end) else { return Ok(()); };
        if !Self::attached_fraction(numerator, denominator) { return Ok(()); }
        let span = left.merge(&right.span);
        let message = match (
            self.source.get(left.start..value.span.end),
            self.source.get(value.span.end..right.span.end),
            self.source.get(right.span.start..right.span.end),
        ) {
            (Some(fraction), Some(unit), Some(divisor)) => format!(
                "E_UNIT_FRACTION_GROUP: 분수 전체에 단위를 붙이려면 `({fraction}){unit}`처럼 괄호로 묶으세요. 단위가 있는 수로 나누려면 `{numerator} / ({divisor})`처럼 적으세요"
            ),
            _ => "E_UNIT_FRACTION_GROUP: 분수 전체에 단위를 붙이려면 분수를 괄호로 묶으세요. 단위가 있는 수로 나누려면 그 수와 단위를 괄호로 묶으세요".into(),
        };
        Err(ParseError { span, message })
    }

    pub(super) fn parse_multiplication(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.parse_unary()?;
        // In a chain, the operand just before / is not the accumulated tree.
        let mut previous = l.source_group_span.is_none().then_some(l.span);
        while matches!(
            self.current().kind,
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent
        ) {
            let operator = self.to_ast_span(self.current().span);
            let op = self.advance().raw.clone();
            let r = self.parse_unary()?;
            if self.source_epoch == SourceEpoch::V25 && op == "/" {
                self.check_attached_fraction(previous, operator, &r)?;
            }
            previous = r.source_group_span.is_none().then_some(r.span);
            l = Expr::new(
                self.next_id(),
                l.span.merge(&r.span),
                ExprKind::Infix {
                    left: Box::new(l),
                    op,
                    right: Box::new(r),
                },
            );
        }
        Ok(l)
    }

    pub(super) fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let minus = self.check(&TokenKind::Minus).then(|| (self.current().span.start, self.tokens.get(self.pos + 1).cloned()));
        let expr = self.parse_signed()?;
        if let Some((start, Some(operand))) = minus {
            if self.source_epoch == SourceEpoch::V25
                && matches!(operand.kind, TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::Ident(_))
            {
                self.refuse_particle_after_negative(start, operand.span.start, &expr)?;
            }
        }
        Ok(expr)
    }

    /// `-7의 절댓값` reads as both `(-7)의 절댓값` and `-(7의 절댓값)`.
    fn refuse_particle_after_negative(&self, minus: usize, operand: usize, expr: &Expr) -> Result<(), ParseError> {
        let mut call = match &expr.kind {
            ExprKind::Infix { right, .. } if expr.source_unary_minus => right.as_ref(),
            _ => expr,
        };
        while let ExprKind::Call { args, func } = &call.kind {
            let Some(first) = args.iter().min_by_key(|arg| arg.expr.span.start) else { break };
            let leads = first.expr.span.start == operand || first.expr.span.start == minus;
            if !matches!(first.expr.kind, ExprKind::Call { .. }) && leads {
                let Some(particle) = &first.josa else { break };
                // A standard callable with one pin is written with `~의`.
                let name = crate::stdlib::canonicalize_stdlib_alias(func);
                let shown = if args.len() == 1 && crate::stdlib::has_sole_required_pin(name) { "의" } else { particle.as_str() };
                let end = first.expr.span.end;
                let text = |from: usize, to: usize| self.source.get(from..to).unwrap_or("").trim().to_string();
                let value = text(minus, end);
                let written = text(end, call.span.end);
                let rest = written.trim_start_matches('~').trim_start_matches(particle.as_str()).trim_end_matches(')').trim().to_string();
                return Err(ParseError {
                    span: Span::new(minus, call.span.end),
                    message: format!("E_PARTICLE_NEGATIVE_AMBIGUOUS: `{value}`에 바로 조사를 붙이면 빼기가 어디까지인지 알 수 없습니다. 음수를 넣으려면 `(({value}){shown} {rest})`, 나온 값의 부호를 바꾸려면 `-({}{shown} {rest})`로 쓰세요",
                        value.trim_start_matches('-').trim()),
                });
            }
            call = &first.expr;
        }
        Ok(())
    }

    fn parse_signed(&mut self) -> Result<Expr, ParseError> {
        if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::ExactSqrt) {
            let operator = self.advance();
            let mut operand = self.parse_unary()?;
            let span = self.to_ast_span(operator.span).merge(&operand.span);
            // The conversion following a completed radicand belongs to the
            // root expression. A conversion inside explicit parentheses stays
            // inside the radicand.
            let trailing_conversion = self.tokens.get(self.pos.saturating_sub(1))
                .is_some_and(|token| matches!(token.raw.as_str(), "나눔수로" | "바른수로"))
                && matches!(&operand.kind, ExprKind::Call {func,args}
                    if matches!(func.as_str(), RATIONAL_CONVERSION_FORM | INTEGER_CONVERSION_FORM) && args.len() == 1);
            if trailing_conversion {
                let ExprKind::Call { args, .. } = &mut operand.kind else { unreachable!("checked conversion") };
                let inner = args.remove(0);
                let root_span = self.to_ast_span(operator.span).merge(&inner.expr.span);
                let root = Expr::new(self.next_id(), root_span, ExprKind::Call {
                    func: EXACT_SQRT_FORM.into(), args: vec![inner],
                });
                args.push(self.new_arg_binding(root));
                operand.span = span;
                return Ok(operand);
            }
            let arg = ArgBinding { id: self.next_id(), span: operand.span, expr: operand,
                josa: None, resolved_pin: None, binding_reason: BindingReason::Positional };
            return Ok(Expr::new(self.next_id(), span, ExprKind::Call { func: EXACT_SQRT_FORM.into(), args: vec![arg] }));
        }
        if self.check(&TokenKind::Minus) {
            let op_token = self.advance();
            let number = self.current().clone();
            if matches!(number.kind, TokenKind::Integer(_) | TokenKind::Float(_)) {
                let checkpoint = self.pos;
                self.advance();
                if let Some(expr) = self.try_direct_binary64_literal(&number, Some(op_token.span))? {
                    return self.parse_primary_tail(expr, true);
                }
                self.pos = checkpoint;
            }
            if self.uses_exact_decimal_literal(&number, self.pos + 1)
                && !self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Caret))
            {
                self.advance();
                let span = self.to_ast_span(op_token.span).merge(&self.to_ast_span(number.span));
                let expr = self.exact_decimal_literal(format!("-{}", number.raw), span)?;
                return self.parse_primary_tail(expr, true);
            }
            if matches!(number.kind, TokenKind::Integer(_) | TokenKind::Float(_))
                && Fixed64::parse_decimal_exact(&number.raw).is_none()
                && !(self.source_epoch == SourceEpoch::V25
                    && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Caret)))
            {
                // 양수 magnitude가 표현 범위 밖이어도 signed MIN은 유효하다.
                // 일반 음수의 기존 0 - rhs AST는 이 경로에서 바꾸지 않는다.
                if let Some(value) = Fixed64::parse_decimal_exact(&format!("-{}", number.raw)) {
                    self.advance();
                    let span = self.to_ast_span(op_token.span)
                        .merge(&self.to_ast_span(number.span));
                    let mut expr = Expr::new(
                        self.next_id(), span, ExprKind::Literal(Literal::Fixed64(value)),
                    );
                    if self.source_epoch == SourceEpoch::V25 {
                        expr.numeric_literal_source = Some(NumericLiteralSource::from_token(
                            &format!("-{}", number.raw),
                            matches!(number.kind, TokenKind::Float(_)),
                        ));
                    }
                    return self.parse_primary_tail(expr, true);
                }
            }
            let rhs = self.parse_unary()?;
            let zero = Expr::new(
                self.next_id(),
                self.to_ast_span(op_token.span),
                ExprKind::Literal(Literal::Fixed64(Fixed64::from_i64(0))),
            );
            let span = zero.span.merge(&rhs.span);
            let mut expr = Expr::new(
                self.next_id(),
                span,
                ExprKind::Infix {
                    left: Box::new(zero),
                    op: op_token.raw.clone(),
                    right: Box::new(rhs),
                },
            );
            expr.source_unary_minus = true;
            return Ok(expr);
        }
        if self.check(&TokenKind::Plus) {
            self.advance();
            return self.parse_unary();
        }
        let left = self.parse_primary()?;
        if self.source_epoch != SourceEpoch::V25 || !self.check(&TokenKind::Caret) {
            return Ok(left);
        }
        const MAX_POWER_NESTING: u8 = 64;
        if self.power_depth == MAX_POWER_NESTING {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_EXACT_POWER_RESOURCE_LIMIT: 거듭제곱 식이 너무 깊습니다".into(),
            });
        }
        let op = self.advance().raw;
        self.power_depth += 1;
        let right = self.parse_unary();
        self.power_depth -= 1;
        let right = right?;
        Ok(Expr::new(self.next_id(), left.span.merge(&right.span), ExprKind::Infix {
            left: Box::new(left), op, right: Box::new(right),
        }))
    }
    pub(super) fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        if self.current().raw == "옛" {
            if self.after_condition.is_none() {
                return Err(ParseError { span: self.current_span(),
                    message: "옛은 마치면 조건 안에서만 쓰세요.".into() });
            }
            self.advance();
            let value = self.parse_primary_inner(true)?;
            if let Some((old, _)) = &mut self.after_condition {
                old.push(value.clone());
            }
            return Ok(value);
        }
        if self.current().raw == "답" {
            if let Some((_, answer)) = &mut self.after_condition {
                *answer = true;
            }
        }
        self.parse_primary_inner(true)
    }
    fn uses_exact_decimal_literal(&self, number: &Token, following: usize) -> bool {
        if matches!(number.kind, TokenKind::Float(_)) {
            return number.raw.contains('e') || self.source_epoch == SourceEpoch::V25;
        }
        self.source_epoch == SourceEpoch::V25 && matches!(number.kind, TokenKind::Integer(_))
            && self.tokens.get(following..following + 2)
                .is_some_and(|tokens| number.span.end == tokens[0].span.start
                    && matches!(tokens[0].kind, TokenKind::At)
                    && (matches!(tokens[1].kind, TokenKind::Ident(_)) || tokens[1].raw == "도"))
    }

    fn at_binary64_conversion(&self) -> Option<usize> {
        match self.current().raw.as_str() {
            "셈수로" | "8셈수로" => Some(1),
            "8" if self.tokens.get(self.pos + 1).is_some_and(|next|
                next.raw == "셈수로" && self.current().span.end == next.span.start) => Some(2),
            _ => None,
        }
    }

    fn numeric_conversion_ahead(&self) -> Option<(&'static str, usize)> {
        if self.source_epoch != SourceEpoch::V25 {
            return None;
        }
        self.at_binary64_conversion().map(|count| (BINARY64_CONVERSION_FORM, count))
            .or_else(|| (self.current().raw == "나눔수로").then_some((RATIONAL_CONVERSION_FORM, 1)))
            .or_else(|| (self.current().raw == "바른수로").then_some((INTEGER_CONVERSION_FORM, 1)))
    }

    fn consume_numeric_conversion(&mut self, arg: ArgBinding, first: Span, form: &str, count: usize) -> Expr {
        for _ in 0..count { self.advance(); }
        Expr::new(self.next_id(), first.merge(&self.previous_span()),
            ExprKind::Call { func: form.into(), args: vec![arg] })
    }

    fn try_direct_binary64_literal(&mut self, number: &Token, minus: Option<crate::lexer::Span>) -> Result<Option<Expr>, ParseError> {
        use ddonirang_core::binary64::{Binary64ConversionError, Binary64Value};
        use ddonirang_core::exact_decimal::{parse_exact_decimal, ExactDecimalError, ExactDecimalLimits};
        if self.source_epoch != SourceEpoch::V25 || !matches!(number.kind, TokenKind::Integer(_) | TokenKind::Float(_)) {
            return Ok(None);
        }
        let checkpoint = self.pos;
        let unit = if self.check(&TokenKind::At)
            && self.current().span.start == number.span.end
            && self.tokens.get(self.pos + 1).is_some_and(|next| matches!(next.kind, TokenKind::Ident(_) | TokenKind::LParen))
        {
            let at = self.advance();
            let AtSuffix::Unit(unit) = self.parse_at_payload(at.span.end)? else { unreachable!("unit token") };
            Some(unit)
        } else { None };
        let Some(tokens) = self.at_binary64_conversion() else {
            self.pos = checkpoint;
            return Ok(None);
        };
        for _ in 0..tokens { self.advance(); }
        let span = self.to_ast_span(minus.unwrap_or(number.span)).merge(&self.previous_span());
        let number_text = if minus.is_some() { format!("-{}", number.raw) } else { number.raw.clone() };
        let limits = ExactDecimalLimits { token_bytes: 1024, decimal_power: 1024, materialization_work: None };
        let ratio = parse_exact_decimal(&number_text, limits).map_err(|error| ParseError {
            span,
            message: match error {
                ExactDecimalError::Syntax => "E_EXACT_DECIMAL_SYNTAX: 잘못된 십진 리터럴입니다",
                _ => "E_EXACT_DECIMAL_RESOURCE_LIMIT: 십진 리터럴 입력 분석·전개 작업 한도를 넘었습니다",
            }.into(),
        })?;
        let (ratio, dim) = if let Some(unit) = &unit {
            if let Some(spec) = ddonirang_core::units::unit_spec_from_symbol(unit) {
                (ddonirang_core::exact_unit::ExactUnitValue::canonical_magnitude(&ratio, spec), spec.dim)
            } else {
                let (dim, scale) = ddonirang_core::units::linear_unit_expression(unit)
                    .ok_or_else(|| ParseError { span, message: super::contracts_literals::unknown_unit_message(unit) })?;
                (ratio * scale, dim)
            }
        } else { (ratio, ddonirang_core::UnitDim::NONE) };
        let value = Binary64Value::from_exact(&ratio, dim).map_err(|error| ParseError {
            span,
            message: match error {
                Binary64ConversionError::NonzeroRoundedToZero => "E_BINARY64_CONVERSION_ZERO: 0이 아닌 값이 셈수 범위에서 0이 됩니다",
                _ => "E_BINARY64_CONVERSION_RANGE: 셈수로 담을 수 있는 크기를 넘었습니다",
            }.into(),
        })?;
        let observed = unit.map_or(number_text.clone(), |unit| format!("{number_text}@{unit}"));
        let spelling = format!("{observed} 셈수로");
        Ok(Some(Expr::new(self.next_id(), span, ExprKind::Literal(Literal::Binary64 { spelling, value }))))
    }

    fn exact_decimal_literal(&mut self, spelling: String, span: Span) -> Result<Expr, ParseError> {
        use ddonirang_core::exact_decimal::{parse_exact_decimal, ExactDecimalError, ExactDecimalLimits};
        if self.source_epoch != SourceEpoch::V25 {
            return Err(ParseError { span, message: "E_PARSE: 지수 리터럴은 현행 원문에서만 쓸 수 있습니다".into() });
        }
        // Keep the source materialization envelope independent of the
        // arbitrary-precision normalized value.
        let limits = ExactDecimalLimits::arbitrary_precision();
        let ratio = parse_exact_decimal(&spelling, limits).map_err(|error| {
            let message = match error {
                ExactDecimalError::Syntax => "E_EXACT_DECIMAL_SYNTAX: 잘못된 십진 리터럴입니다",
                ExactDecimalError::ResourceLimit => "E_EXACT_DECIMAL_RESOURCE_LIMIT: 십진 리터럴 입력 분석·전개 작업 한도를 넘었습니다",
            };
            ParseError { span, message: message.into() }
        })?;
        let integer_exponent = spelling.contains('e') && ratio.is_integer()
            && !self.check(&TokenKind::At);
        use ddonirang_core::saved_rational::{ExactDisplayIntent, NormalizedRationalValueV1};
        let intent = if integer_exponent || !spelling.contains('.') && !spelling.contains('e') {
            ExactDisplayIntent::Neutral
        } else { ExactDisplayIntent::Decimal };
        let value = NormalizedRationalValueV1::from_ratio_with_intent(ratio, intent);
        if integer_exponent {
            let mut expr = Expr::new(self.next_id(), span, ExprKind::Literal(Literal::ExactInteger { spelling: spelling.clone(), value }));
            expr.numeric_literal_source = Some(NumericLiteralSource::from_token(&spelling, false));
            return Ok(expr);
        }
        Ok(Expr::new(self.next_id(), span, ExprKind::Literal(Literal::ExactDecimal { spelling, value })))
    }

    fn exact_integer_literal(&mut self, spelling: String, span: Span) -> Result<Expr, ParseError> {
        let mut expr = self.exact_decimal_literal(spelling.clone(), span)?;
        let ExprKind::Literal(Literal::ExactDecimal { value, .. }) = expr.kind else { unreachable!("exact decimal parser") };
        if !value.ratio().is_integer() {
            return Err(ParseError { span, message: "E_PARSE: 바른수 리터럴은 정수여야 합니다".into() });
        }
        expr.kind = ExprKind::Literal(Literal::ExactInteger { spelling: spelling.clone(), value });
        expr.numeric_literal_source = Some(NumericLiteralSource::from_token(&spelling, false));
        Ok(expr)
    }

    pub(super) fn parse_primary_inner(&mut self, allow_bare_bound_call: bool) -> Result<Expr, ParseError> {
        // EOF에서 advance()는 직전 토큰을 돌려준다. 열린 괄호를 다시
        // 읽어 재귀하지 말고 기존 표현식 오류로 끝낸다.
        if self.is_at_end() {
            return Err(self.error("표현식"));
        }
        // Embedded modules were separately lexed as Korean. Only a token
        // wholly inside an authorized module range belongs to that source.
        if self.j1_executable_type_roles && matches!(self.current().raw.as_str(), "참" | "거짓")
            && !self.j1_embedded_korean_ranges.iter().any(|range|
                range.start <= self.current().span.start && self.current().span.end <= range.end)
        {
            let word = if self.current().raw == "참" { "真" } else { "偽" };
            return Err(ParseError {
                span: self.current_span(),
                message: format!("E_J1_UNREGISTERED_SURFACE: 日本語の真偽値には「{word}」を使ってください。"),
            });
        }
        let reserved_literal = self.split_reserved_literal_particle()?;
        self.split_progression_start()?;
        self.split_bound_value_particle()?;
        if let Some(end)=self.find_matching_rparen_after_current_lparen() {
            if self.tokens.get(end+1).is_some_and(|token|matches!(token.kind,TokenKind::Ident(_)))
                && self.tokens.get(end+2).is_some_and(|token|matches!(token.kind,TokenKind::Dot))
                && self.tokens.get(end+3).is_some_and(|token|matches!(token.kind,TokenKind::BranchRole(_))) {
                let start=self.current_span();
                let kind=self.parse_type_ref()?;
                let resolved=crate::sum_owner::resolve_applied_sum_owner(&kind,start)
                    .map_err(|message|ParseError{span:start,message})?;
                self.expect_adjacent_dot(self.previous_span().end)?;
                let value=self.parse_sum_branch_value(resolved.key,Some(resolved.type_ref),start)?;
                return self.parse_primary_tail(value,allow_bare_bound_call);
            }
        }
        if let Some(end) = self.find_matching_rparen_after_current_lparen() {
            if let Some(provider) = self.tokens.get(end + 1).map(|token| token.raw.clone()) {
                if provider == "텐서로" || provider == "차림으로" {
                    return self.parse_tensor_provider(&provider);
                }
            }
        }
        if self.check(&TokenKind::LParen) && self.peek_tagged_template() {
            return self.parse_tagged_template();
        }
        if self.check(&TokenKind::LParen) && self.peek_tagged_formula() {
            return self.parse_tagged_formula();
        }
        let t = self.advance();
        if let Some(expr) = self.try_direct_binary64_literal(&t, None)? {
            return self.parse_primary_tail(expr, allow_bare_bound_call);
        }
        let expr = match &t.kind {
            TokenKind::Ident(_) if reserved_literal.is_some() => Expr::new(
                self.next_id(), self.to_ast_span(t.span),
                ExprKind::Literal(Literal::Bool(reserved_literal.expect("checked literal boundary"))),
            ),
            TokenKind::Float(_) | TokenKind::Integer(_) if self.uses_exact_decimal_literal(&t, self.pos) => {
                self.exact_decimal_literal(t.raw.clone(), self.to_ast_span(t.span))?
            }
            TokenKind::Integer(_) if self.source_epoch == SourceEpoch::V25
                && Fixed64::parse_decimal_exact(&t.raw).is_none() => {
                self.exact_integer_literal(t.raw.clone(), self.to_ast_span(t.span))?
            }
            TokenKind::Integer(_) | TokenKind::Float(_) => {
                if self.source_epoch != SourceEpoch::V25 && matches!(t.kind, TokenKind::Integer(_))
                    && t.raw.parse::<i64>().is_err() {
                    return Err(ParseError { span: self.to_ast_span(t.span), message: "E_INTEGER_LITERAL_RANGE: 정수 리터럴 범위 초과".into() });
                }
                let value = Fixed64::parse_decimal_exact(&t.raw).ok_or_else(|| {
                    let unit = self.check(&TokenKind::At) && t.span.end == self.current().span.start
                        && self.tokens.get(self.pos + 1)
                            .is_some_and(|token| matches!(token.kind, TokenKind::Ident(_) | TokenKind::LParen));
                    let message = if unit {
                        ddonirang_core::units::UNIT_VALUE_TOO_LARGE
                    } else {
                        "E_FIXED64_LITERAL_RANGE: 수치 리터럴 범위 초과 또는 잘못된 10진 표기"
                    };
                    ParseError { span: self.to_ast_span(t.span), message: message.into() }
                })?;
                let mut expr = Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span),
                    ExprKind::Literal(Literal::Fixed64(value)),
                );
                // Preserve the producer's token spelling before any Fixed64
                // rounding. B01 exact-context supply must use these digits,
                // never reverse-convert the evaluated numeric value.
                expr.numeric_literal_source = Some(NumericLiteralSource::from_token(
                    &t.raw, matches!(t.kind, TokenKind::Float(_)),
                ));
                expr
            }
            TokenKind::BytesLit(bytes) => Expr::new(
                self.next_id(),
                self.to_ast_span(t.span),
                ExprKind::Literal(Literal::Bytes(ddonirang_core::bytes::ByteSequence::new(bytes.clone()))),
            ),
            TokenKind::StringLit(s) => Expr::new(
                self.next_id(),
                self.to_ast_span(t.span),
                ExprKind::Literal(Literal::String(s.clone())),
            ),
            TokenKind::Atom(a) => {
                let id = self.next_id();
                let span = self.to_ast_span(t.span);
                self.atom_value_occurrences.insert(id, AtomValueOccurrence {span, label:a.clone(),role:AtomValueRole::LocalValue});
                Expr::new(id, span, ExprKind::Literal(Literal::Atom(a.clone())))
            },
            TokenKind::TemplateBlock(raw) => {
                let template = self.parse_template_block(raw, self.to_ast_span(t.span), None)?;
                Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span),
                    ExprKind::Template(template),
                )
            }
            TokenKind::FormulaBlock(raw) => {
                let formula =
                    self.parse_formula_block(raw, self.to_ast_span(t.span), None, false)?;
                Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span),
                    ExprKind::Formula(formula),
                )
            }
            TokenKind::AssertionBlock(raw) => {
                let assertion = self.parse_assertion_block(raw, self.to_ast_span(t.span))?;
                Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span),
                    ExprKind::Assertion(assertion),
                )
            }
            TokenKind::StateMachineBlock(raw) => {
                let span = self.to_ast_span(t.span);
                let kind = if self.source_epoch == SourceEpoch::V25
                    && crate::state_machine_spec::StateMachineSpec::has_structural_head(raw)
                {
                    let offset = t.span.end - raw.len() - 1;
                    ExprKind::StateMachineSpec(crate::state_machine_spec::StateMachineSpec::parse(raw, offset)?)
                } else {
                    ExprKind::StateMachine(self.parse_state_machine_block(raw, span)?)
                };
                Expr::new(self.next_id(), span, kind)
            }
            TokenKind::TypeArrow => {
                return Err(ParseError {
                    span: self.to_ast_span(t.span),
                    message: "E_FUNCTION_TYPE_ARROW_VALUE_POSITION: `-->`는 타입 위치에서만 사용할 수 있습니다".to_string(),
                });
            }
            TokenKind::BranchRole(_) => {
                return Err(ParseError {
                    span: self.to_ast_span(t.span),
                    message: "E_SUM_BRANCH_OWNER_REQUIRED: `$갈래` 앞에는 정확한 고름씨 이름이 필요합니다".to_string(),
                });
            }
            TokenKind::Nuance(level) => {
                let inner = self.parse_primary()?;
                Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span).merge(&inner.span),
                    ExprKind::Nuance {
                        level: level.clone(),
                        expr: Box::new(inner),
                    },
                )
            }
            TokenKind::At => {
                let path = match &self.current().kind {
                    TokenKind::StringLit(path) => path.clone(),
                    _ => return Err(self.error("@\"자원\"")),
                };
                let token = self.advance();
                Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span)
                        .merge(&self.to_ast_span(token.span)),
                    ExprKind::Literal(Literal::Resource(path)),
                )
            }
            TokenKind::LBrace => {
                if self.source_epoch == SourceEpoch::V25 && self.check_ident()
                    && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Colon))
                    && self.peek_kind_n_is(3, |kind| matches!(kind, TokenKind::Pipe))
                {
                    return self.parse_subject_filter(t, allow_bare_bound_call);
                }
                if let Some(param) = self.try_parse_seed_literal_params()? {
                    if self.source_epoch==SourceEpoch::V25{return Err(self.error("E_FUNCTION_LITERAL_MIGRATION_REQUIRED: 옛 함수 리터럴은 판본을 지정한 이관 입력에서만 사용하세요"));}
                    let body = self.parse_expr()?;
                    let close = self.expect(&TokenKind::RBrace, "}")?;
                    let span = self
                        .to_ast_span(t.span)
                        .merge(&body.span)
                        .merge(&self.to_ast_span(close.span));
                    Expr::new(
                        self.next_id(),
                        span,
                        ExprKind::SeedLiteral {
                            param,
                            body: Box::new(body),
                        },
                    )
                } else {
                    let open = self.pos - 1;
                    let body = self.parse_thunk_body_after_lbrace(self.to_ast_span(t.span))?;
                    let mut expr = Expr::new(self.next_id(), body.span, ExprKind::Thunk(body));
                    if let Some(mode) = self.consume_eval_marker(expr.span.end)? {
                        if mode == ThunkEvalMode::Do {
                            if let Some(error) = self.retired_do_block(open) { return Err(error); }
                        }
                        let span = expr.span.merge(&self.previous_span());
                        if let ExprKind::Thunk(body) = &expr.kind {
                            self.validate_eval_body(body, mode, span)?;
                            if mode == ThunkEvalMode::Value && self.source_epoch == SourceEpoch::V25 {
                                if let Some(error) = super::closed_sum_results::valueless_block_end(body) { return Err(error); }
                            }
                        }
                        expr = Expr::new(
                            self.next_id(),
                            span,
                            ExprKind::Eval {
                                thunk: Box::new(expr),
                                mode,
                            },
                        );
                    } else if self.check_adjacent_kw_haeseo(expr.span.end) {
                        let span = expr.span;
                        if let ExprKind::Thunk(body) = &expr.kind {
                            self.validate_eval_body(body, ThunkEvalMode::Pipe, span)?;
                        }
                        expr = Expr::new(
                            self.next_id(),
                            span,
                            ExprKind::Eval {
                                thunk: Box::new(expr),
                                mode: ThunkEvalMode::Pipe,
                            },
                        );
                    }
                    expr
                }
            }
            TokenKind::LBracket => {
                let mut args = Vec::new();
                if !self.check(&TokenKind::RBracket) {
                    loop {
                        let value = self.parse_expr()?;
                        args.push(self.new_arg_binding(value));
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                            continue;
                        }
                        break;
                    }
                }
                if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::RParen) {
                    let close = self.advance();
                    let span = self.to_ast_span(t.span).merge(&self.to_ast_span(close.span));
                    let pins: &[&str] = if args.len() == 3 {
                        &["시작", "간격", "끝앞"]
                    } else {
                        &["시작", "끝앞"]
                    };
                    return self.progression_range(span, args, pins, None);
                }
                let close = self.expect(&TokenKind::RBracket, "]")?;
                let span = self
                    .to_ast_span(t.span)
                    .merge(&self.to_ast_span(close.span));
                Expr::new(
                    self.next_id(),
                    span,
                    ExprKind::Call {
                        args,
                        func: "차림".to_string(),
                    },
                )
            }
            TokenKind::Ident(_) | TokenKind::Josa(_) | TokenKind::KwSam
                if !matches!(t.kind,TokenKind::KwSam)
                    || (self.source_epoch==SourceEpoch::PreV25
                        && self.check(&TokenKind::Dot)
                        && self.current().span.start==t.span.end
                        && self.tokens.get(self.pos+1).is_some_and(|field|
                            matches!(field.kind,TokenKind::Ident(_)|TokenKind::Josa(_))
                                && field.span.start==self.current().span.end)) => {
                return self.parse_named_or_parenthesized_primary(t, allow_bare_bound_call);
            }
            TokenKind::LParen => {
                return self.parse_named_or_parenthesized_primary(t, allow_bare_bound_call);
            }
            _ => return Err(self.error("표현식")),
        };
        self.parse_primary_tail(expr, allow_bare_bound_call)
    }

    #[inline(never)]
    fn parse_named_or_parenthesized_primary(
        &mut self, t: Token, allow_bare_bound_call: bool,
    ) -> Result<Expr, ParseError> {
        let expr = match &t.kind {
            TokenKind::Ident(_) | TokenKind::Josa(_) | TokenKind::KwSam
                if !matches!(t.kind,TokenKind::KwSam)
                    || (self.source_epoch==SourceEpoch::PreV25
                        && self.check(&TokenKind::Dot)
                        && self.current().span.start==t.span.end
                        && self.tokens.get(self.pos+1).is_some_and(|field|
                            matches!(field.kind,TokenKind::Ident(_)|TokenKind::Josa(_))
                                && field.span.start==self.current().span.end)) => {
                // Existing compatibility input paths are expressions here,
                // not a new Sam declaration or a freely usable keyword name.
                let n=match &t.kind {
                    TokenKind::Ident(name)|TokenKind::Josa(name)=>name.as_str(),
                    TokenKind::KwSam=>"샘",
                    _=>unreachable!("checked expression-name token"),
                };
                self.validate_ident_token(&t)?;
                if n == "없음" {
                    return Ok(Expr::new(
                        self.next_id(),
                        self.to_ast_span(t.span),
                        ExprKind::Literal(Literal::None),
                    ));
                }
                if n == "모음" && self.source_epoch == SourceEpoch::V25
                    && self.check(&TokenKind::LBrace)
                {
                    // The dialect table also maps 집합 to 모음. Here the original
                    // token selects a different semantic family (RD-447).
                    let mathematical = self.source.get(t.span.start..t.span.end) == Some("집합");
                    let open = self.advance();
                    if open.span.start != t.span.end {
                        return Err(ParseError {
                            span: self.to_ast_span(open.span),
                            message: if mathematical {
                                "E_MATH_SET_LITERAL_SURFACE: 집합과 여는 중괄호는 붙여 씁니다"
                            } else {
                                "E_SET_LITERAL_SURFACE: 모음과 여는 중괄호는 붙여 씁니다"
                            }.to_owned(),
                        });
                    }
                    let mut args = Vec::new();
                    if !self.check(&TokenKind::RBrace) {
                        loop {
                            let element = self.parse_expr()?;
                            args.push(self.new_arg_binding(element));
                            if !self.check(&TokenKind::Comma) {
                                break;
                            }
                            self.advance();
                        }
                    }
                    let close = self.expect(&TokenKind::RBrace, "}")?;
                    let name = self.to_ast_span(t.span);
                    let span = name.merge(&self.to_ast_span(close.span));
                    let literal = if mathematical {
                        let elements = args.into_iter().map(|arg| arg.expr).collect::<Vec<_>>();
                        let set = crate::mathematical_set::MathematicalSet::enumeration(&elements)?;
                        Expr::new(self.next_id(), span, ExprKind::MathematicalSet(set))
                    } else {
                        self.parsed_source_call(span, args, "모음".to_owned(), name)?
                    };
                    return self.parse_primary_tail(literal, allow_bare_bound_call);
                }
                if n == "정규식" && self.check(&TokenKind::LBrace) {
                    self.require_historical_regex_mode(self.to_ast_span(t.span))?;
                    let brace = self.current();
                    if brace.span.start != t.span.end {
                        return Err(self.error("Gate0: 정규식{ 는 붙여쓰기만 허용됩니다"));
                    }
                    let (regex, span) = self.parse_regex_literal_block(self.to_ast_span(t.span))?;
                    return Ok(Expr::new(
                        self.next_id(),
                        span,
                        ExprKind::Literal(Literal::Regex(regex)),
                    ));
                }
                let mut e = Expr::new(
                    self.next_id(),
                    self.to_ast_span(t.span),
                    ExprKind::Var(self.j1_probe_value_name(n).to_owned()),
                );
                let mut end = t.span.end;
                if n == "글무늬" && self.check(&TokenKind::LBrace) {
                    return Err(self.error("Gate0: 글무늬{ 는 붙여쓰기만 허용됩니다"));
                }
                if n == "수식" && self.check(&TokenKind::LBrace) {
                    return Err(self.error("Gate0: 수식{ 는 붙여쓰기만 허용됩니다"));
                }
                if n == "세움" && self.check(&TokenKind::LBrace) {
                    return Err(self.error("Gate0: 세움{ 는 붙여쓰기만 허용됩니다"));
                }
                if n == "상태머신" && self.check(&TokenKind::LBrace) {
                    return Err(self.error("Gate0: 상태머신{ 는 붙여쓰기만 허용됩니다"));
                }
                while self.check(&TokenKind::Dot) {
                    let dot = self.current();
                    if dot.span.start != end {
                        break;
                    }
                    let Some(next) = self.tokens.get(self.pos + 1) else {
                        break;
                    };
                    if matches!(next.kind, TokenKind::Eof | TokenKind::RBrace) {
                        break;
                    }
                    if next.span.start != dot.span.end {
                        break;
                    }
                    self.advance();
                    if matches!(self.current().kind,TokenKind::BranchRole(_)) {
                        let owner = match &e.kind {
                            ExprKind::Var(owner) => owner.clone(),
                            ExprKind::FieldAccess { target, field, .. } if matches!(&target.kind, ExprKind::Var(alias)
                                if self.discovering_module_declarations
                                    && self.schema_header_names.contains(&format!("{alias}."))) => {
                                let ExprKind::Var(alias) = &target.kind else { unreachable!() };
                                format!("{alias}.{field}")
                            }
                            _ => {
                                return Err(ParseError {
                                    span: e.span,
                                    message: "E_SUM_BRANCH_OWNER_REQUIRED: `$갈래` 앞에는 정확한 고름씨 이름이 필요합니다".to_string(),
                                })
                            }
                        };
                        e=self.parse_sum_branch_value(owner,None,e.span)?;
                        end = self.previous_span().end;
                        continue;
                    }
                    let field_token = self.expect_ident("필드")?;
                    let field = match &field_token.kind {
                        TokenKind::Ident(name) | TokenKind::Josa(name) => name.clone(),
                        _ => field_token.raw.clone(),
                    };
                    let span = e.span.merge(&self.to_ast_span(field_token.span));
                    e = Expr::new(
                        self.next_id(),
                        span,
                        ExprKind::FieldAccess {
                            target: Box::new(e),
                            field,
                            field_span: self.to_ast_span(field_token.span),
                        },
                    );
                    end = field_token.span.end;
                }
                if self.check(&TokenKind::LParen) {
                    // 온점을 빠뜨리고 다음 줄에 `(조건)이면`을 적은 것은 부름이 아니다.
                    if self.is_current_if_start() {
                        if let Some(error) = self.missing_period_after(end, self.current()) {
                            return Err(error);
                        }
                    }
                    return Err(self.error(
                        NAME_FIRST_CALL_ERROR,
                    ));
                }
                e
            }
            TokenKind::LParen => {
                if self.choice_value_starts_at(self.pos - 1) {
                    self.pos -= 1;
                    return self.parse_choice_value();
                }
                let mut args = Vec::new();
                let mut pack_fields = Vec::new();
                let mut saw_pack = false;
                let mut positional_comma = false;
                if !self.check(&TokenKind::RParen) {
                    loop {
                        if self.check_ident() && self.peek_is_colon() {
                            // RD090: a named pack cannot absorb and discard
                            // positional arguments or fixed call-pin bindings.
                            if !args.is_empty() {
                                return Err(self.error("E_PACK_MIXED_SHAPE: 위치값·고정 인자와 이름형 값꾸러미 필드를 섞을 수 없습니다"));
                            }
                            let field = self.pos;
                            let name = self.expect_ident("묶음 필드")?.name().to_owned();
                            self.expect(&TokenKind::Colon, ":")?;
                            let value = self.parse_expr();
                            // `(미리:주는이 다솜에게 3을 건네기)`: when no field can end
                            // here, the leading `이름:핀` may be a labelled argument.
                            if !saw_pack && (value.is_err() || !matches!(self.current().kind, TokenKind::Comma | TokenKind::RParen)) {
                                let after_field = self.pos;
                                self.pos = field;
                                if let Ok(arg) = self.parse_call_arg() {
                                    if self.check(&TokenKind::RParen) {
                                        args.push(arg);
                                        break;
                                    }
                                }
                                self.pos = after_field;
                            }
                            saw_pack = true;
                            pack_fields.push((name, value?));
                        } else if saw_pack {
                            return Err(self.error("E_PACK_MIXED_SHAPE: 이름형 값꾸러미 필드는 이름=값 형태여야 하며 위치값·고정 인자를 섞을 수 없습니다"));
                        } else {
                            let arg = self.parse_call_arg()?;
                            args.push(arg);
                        }
                        if self.check(&TokenKind::Comma) {
                            self.advance();
                            positional_comma = true;
                            if !saw_pack && self.check(&TokenKind::RParen) { break; }
                            continue;
                        }
                        // A registered Japanese public call may carry several
                        // particle-bound values without a comma. The existing
                        // owner check still verifies each particle and pin.
                        if self.j1_executable_type_roles && self.public_callable_context.is_some()
                            && args.last().is_some_and(|arg| arg.josa.is_some())
                            && self.token_starts_expr(&self.current().kind)
                        {
                            continue;
                        }
                        break;
                    }
                }
                if matches!(self.current().kind, TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::StringLit(_)) {
                    return Err(self.error("괄호 안 값 사이에 연산자·쉼표 또는 호출 조사가 필요합니다"));
                }
                let close = self.expect(&TokenKind::RParen, ")").map_err(|error| {
                    if self.j1_executable_type_roles || !self.check_ident()
                        || !self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::RParen))
                        || args.len() != 1 || saw_pack
                    {
                        return error;
                    }
                    if self.current().raw == "제곱근" {
                        return self.error("넘길 값을 괄호로 싸세요. 예: `((4) 제곱근)`");
                    }
                    error
                })?;
                let span = self
                    .to_ast_span(t.span)
                    .merge(&self.to_ast_span(close.span));
                if !saw_pack {
                    if self.check_adjacent_in(close.span.end) {
                        if self.tokens.get(self.pos+1).is_some_and(|token|self.schema_header_names.contains(&token.raw)) {
                            self.advance();
                            let owner=self.expect_ident("명목 schema 이름")?;
                            let id=self.next_id();self.schema_construction_nodes.insert(id);
                            return Ok(Expr::new(id,span.merge(&self.to_ast_span(owner.span)),ExprKind::Call{func:owner.raw,args}));
                        }
                        if self.imported_name_follows(self.pos + 1) {
                            self.advance();
                            let func = self.expect_owner_name("명목 schema 이름")?;
                            let id = self.next_id();
                            self.schema_construction_nodes.insert(id);
                            return Ok(Expr::new(id, span.merge(&self.previous_span()), ExprKind::Call { func, args }));
                        }
                        if self.at_labelled_call_in() {
                            // v25.169.0 9.4: `인` may follow arguments that are all labelled.
                            let word = self.advance().span; let word = self.to_ast_span(word);
                            let labelled = !args.is_empty()
                                && args.iter().all(|arg| arg.resolved_pin.is_some() && arg.josa.is_none());
                            let Some((func, func_span)) = self.parse_call_name()? else {
                                return Err(self.error("함수"));
                            };
                            if !labelled {
                                return Err(ParseError { span: word, message: format!(
                                    "E_CALL_IN_LABELS: `인`은 값을 모두 이름표로 적은 부름에만 붙입니다. `(받는자리=값)인 {func}`처럼 이름표를 모두 적거나, `인`을 빼세요") });
                            }
                            let call = self.parsed_source_call(span.merge(&func_span), args, func, func_span)?;
                            self.labelled_in_calls.insert(call.id);
                            return self.parse_primary_tail(call, allow_bare_bound_call);
                        }
                        self.advance();
                        let mut value_expr = self.parse_primary_inner(false)?;
                        value_expr = self.parse_index_suffix(value_expr)?;
                        value_expr = self.parse_at_suffix(value_expr)?;
                        let func_token = self.expect_ident("함수")?;
                        let func_name = match &func_token.kind {
                            TokenKind::Ident(name) | TokenKind::Josa(name) => name.clone(),
                            _ => return Err(self.error("함수")),
                        };
                        if !matches!(func_name.as_str(), "채우기" | "풀기" | "살피기") {
                            return Err(ParseError {
                                span: span.merge(&self.to_ast_span(func_token.span)),
                                message: "Gate0: (주입)인 표기는 채우기/풀기/살피기만 허용됩니다"
                                    .to_string(),
                            });
                        }
                        let inject = self.parse_injection_fields(args, span)?;
                        let merged_span = span
                            .merge(&value_expr.span)
                            .merge(&self.to_ast_span(func_token.span));
                        if func_name == "풀기" {
                            if let ExprKind::Formula(formula) = value_expr.kind {
                                return Ok(Expr::new(
                                    self.next_id(),
                                    merged_span,
                                    ExprKind::FormulaEval { formula, inject },
                                ));
                            }
                        }
                        if func_name == "채우기" {
                            if matches!(value_expr.kind, ExprKind::Template(_)) {
                                return Err(ParseError {
                                    span: value_expr.span,
                                    message: "Gate0: 글무늬{...} 채우기는 금지입니다. (<키=값, ...>) 글무늬{...}를 사용하세요".to_string(),
                                });
                            }
                        }
                        if func_name == "살피기" {
                            let pack_expr =
                                Expr::new(self.next_id(), span, ExprKind::Pack { fields: inject });
                            let mut arg_value = self.new_arg_binding(value_expr);
                            arg_value.resolved_pin = Some("세움".to_string());
                            arg_value.binding_reason = BindingReason::UserFixed;
                            let mut arg_pack = self.new_arg_binding(pack_expr);
                            arg_pack.resolved_pin = Some("값들".to_string());
                            arg_pack.binding_reason = BindingReason::UserFixed;
                            return Ok(Expr::new(
                                self.next_id(),
                                merged_span,
                                ExprKind::Call {
                                    args: vec![arg_value, arg_pack],
                                    func: func_name,
                                },
                            ));
                        }
                        let pack_expr =
                            Expr::new(self.next_id(), span, ExprKind::Pack { fields: inject });
                        let mut arg_value = self.new_arg_binding(value_expr);
                        arg_value.resolved_pin = Some(
                            if func_name == "채우기" {
                                "무늬"
                            } else {
                                "식"
                            }
                            .to_string(),
                        );
                        arg_value.binding_reason = BindingReason::UserFixed;
                        let mut arg_pack = self.new_arg_binding(pack_expr);
                        arg_pack.resolved_pin = Some("주입".to_string());
                        arg_pack.binding_reason = BindingReason::UserFixed;
                        return Ok(Expr::new(
                            self.next_id(),
                            merged_span,
                            ExprKind::Call {
                                args: vec![arg_value, arg_pack],
                                func: func_name,
                            },
                        ));
                    }
                    if matches!(self.current().kind, TokenKind::TemplateBlock(_))
                        || (self.check(&TokenKind::LParen) && self.peek_tagged_template())
                    {
                        let (template, template_span) =
                            if matches!(self.current().kind, TokenKind::TemplateBlock(_)) {
                                let token = self.advance();
                                let TokenKind::TemplateBlock(raw) = &token.kind else {
                                    return Err(self.error("글무늬 블록"));
                                };
                                (
                                    self.parse_template_block(
                                        raw,
                                        self.to_ast_span(token.span),
                                        None,
                                    )?,
                                    self.to_ast_span(token.span),
                                )
                            } else {
                                let tagged = self.parse_tagged_template()?;
                                let ExprKind::Template(template) = tagged.kind else {
                                    return Err(self.error("글무늬 블록"));
                                };
                                (template, tagged.span)
                            };
                        let inject = self.parse_injection_fields(args, span)?;
                        let merged_span = span.merge(&template_span);
                        return Ok(Expr::new(
                            self.next_id(),
                            merged_span,
                            ExprKind::TemplateRender { template, inject },
                        ));
                    }
                    if matches!(self.current().kind, TokenKind::FormulaBlock(_))
                        || (self.check(&TokenKind::LParen) && self.peek_tagged_formula())
                    {
                        let (formula, formula_span) =
                            if matches!(self.current().kind, TokenKind::FormulaBlock(_)) {
                                let token = self.advance();
                                let TokenKind::FormulaBlock(raw) = &token.kind else {
                                    return Err(self.error("수식 블록"));
                                };
                                (
                                    self.parse_formula_block(
                                        raw,
                                        self.to_ast_span(token.span),
                                        None,
                                        false,
                                    )?,
                                    self.to_ast_span(token.span),
                                )
                            } else {
                                let tagged = self.parse_tagged_formula()?;
                                let ExprKind::Formula(formula) = tagged.kind else {
                                    return Err(self.error("수식 블록"));
                                };
                                (formula, tagged.span)
                            };
                        let inject = self.parse_injection_fields(args, span)?;
                        let merged_span = span.merge(&formula_span);
                        return Ok(Expr::new(
                            self.next_id(),
                            merged_span,
                            ExprKind::FormulaEval { formula, inject },
                        ));
                    }
                }

                if self.source_epoch == SourceEpoch::V25 && self.current().raw == "범위짓기"
                    && !self.tokens.get(self.pos + 1..self.pos + 3).is_some_and(|tail| {
                        matches!(tail[0].kind, TokenKind::Dot)
                            && matches!(tail[1].kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                            && self.current().span.end == tail[0].span.start
                            && tail[0].span.end == tail[1].span.start
                    })
                {
                    let tail = self.advance();
                    let name_span = self.to_ast_span(tail.span);
                    let span = span.merge(&name_span);
                    if saw_pack {
                        return Err(Self::progression_range_shape_error(span));
                    }
                    return self.progression_range(span, args, &["시작", "끝앞", "간격"], Some(name_span));
                }
                if let Some((form, count)) = self.numeric_conversion_ahead() {
                    if saw_pack || positional_comma || args.len() != 1
                        || args[0].josa.is_some() || args[0].resolved_pin.is_some()
                    {
                        return Err(self.error("수 변환은 이름을 붙이지 않은 값 하나를 받습니다"));
                    }
                    return Ok(self.consume_numeric_conversion(args.remove(0), span, form, count));
                }
                if saw_pack {
                    let pack_expr = Expr::new(
                        self.next_id(),
                        span,
                        ExprKind::Pack {
                            fields: pack_fields,
                        },
                    );
                    if let Some((func_name, func_span)) = self.parse_call_name()? {
                        let arg = ArgBinding {
                            id: self.next_id(),
                            span: pack_expr.span,
                            expr: pack_expr,
                            josa: None,
                            resolved_pin: None,
                            binding_reason: BindingReason::Positional,
                        };
                        return self.parsed_source_call(span.merge(&func_span),vec![arg],func_name,func_span);
                    }
                    pack_expr
                } else {
                    if let Some((func_name, func_span)) = self.parse_call_name()? {
                        self.parsed_source_call(span.merge(&func_span),args,func_name,func_span)?
                    } else {
                        if args.len() == 1
                            && !positional_comma
                            && args[0].josa.is_none()
                            && args[0].resolved_pin.is_none()
                        {
                            let mut grouped = args.into_iter().next().unwrap().expr;
                            grouped.source_group_span = Some(span);
                            grouped
                        } else {
                            if self.source_epoch == SourceEpoch::V25 && args.len() >= 2
                                && args.iter().all(|arg| arg.josa.is_none() && arg.resolved_pin.is_some()) {
                                let mut names = std::collections::HashSet::new();
                                let mut fields = Vec::with_capacity(args.len());
                                for arg in args {
                                    let name = arg.resolved_pin.unwrap();
                                    if !names.insert(name.clone()) {
                                        return Err(ParseError { span: arg.span,
                                            message: format!("E_PACK_DUPLICATE_FIELD: 묶음의 이름표 {name}이 중복되었습니다") });
                                    }
                                    fields.push((name, arg.expr));
                                }
                                return Ok(Expr::new(self.next_id(), span, ExprKind::Pack { fields }));
                            }
                            if args.iter().any(|arg| arg.josa.is_some() || arg.resolved_pin.is_some()) {
                                return Err(self.error("E_PACK_MIXED_SHAPE: 위치형 값꾸러미에는 조사나 고정 받는자리를 넣을 수 없습니다"));
                            }
                            Expr::new(self.next_id(),span,ExprKind::TupleConstructor {
                                elements:args.into_iter().map(|arg| arg.expr).collect(),
                            })
                        }
                    }
                }
            }
            _ => unreachable!("only name and parenthesized forms are dispatched here"),
        };
        self.parse_primary_tail(expr, allow_bare_bound_call)
    }

    pub(super) fn progression_range_shape_error(span: Span) -> ParseError {
        ParseError {
            span,
            message: "E_PROGRESSION_RANGE_SHAPE: 범위짓기는 시작·끝앞과 선택 간격을 한 가지 표기로 받습니다".into(),
        }
    }

    pub(super) fn progression_range(
        &mut self, span: Span, mut args: Vec<ArgBinding>, positional: &[&str], tail: Option<Span>,
    ) -> Result<Expr, ParseError> {
        if !(2..=3).contains(&args.len()) || args.len() > positional.len()
            || args.iter().any(|arg| arg.josa.is_some())
        {
            return Err(Self::progression_range_shape_error(span));
        }
        if args.iter().all(|arg| arg.resolved_pin.is_none()) {
            for (arg, pin) in args.iter_mut().zip(positional) {
                arg.resolved_pin = Some((*pin).into());
                arg.binding_reason = BindingReason::UserFixed;
            }
        } else {
            let mut present = std::collections::HashSet::new();
            for arg in &mut args {
                // The general lexer normalizes 시작 to 처음. These exact pins
                // own their original spelling only in the range expression.
                let pin = self.authored_pin_label_spans.get(&arg.id)
                    .and_then(|site| self.source.get(site.start..site.end))
                    .filter(|pin| matches!(*pin, "시작" | "끝앞" | "간격"))
                    .ok_or_else(|| Self::progression_range_shape_error(span))?;
                if !present.insert(pin) { return Err(Self::progression_range_shape_error(span)); }
                arg.resolved_pin = Some(pin.into());
            }
            if !present.contains("시작") || !present.contains("끝앞") {
                return Err(Self::progression_range_shape_error(span));
            }
        }
        let form = crate::ast::PROGRESSION_RANGE_FORM.into();
        Ok(if let Some(tail) = tail {
            self.parsed_source_call(span, args, form, tail)?
        } else {
            Expr::new(self.next_id(), span, ExprKind::Call { args, func: form })
        })
    }

    fn parse_subject_filter(&mut self, open: Token, allow_bare_bound_call: bool) -> Result<Expr, ParseError> {
        let binder = self.expect_ident("임자 조건제시 이름")?;
        self.expect(&TokenKind::Colon, ":")?;
        let subject = self.expect_ident("원문에 선언된 임자씨")?;
        self.expect(&TokenKind::Pipe, "|")?;
        self.enter_scope();
        if let Some(scope) = self.declared_scopes.last_mut() {
            scope.ordinary.insert(binder.name().to_owned());
        }
        let saved_condition = self.mathematical_condition;
        self.mathematical_condition = self.has_mathematical_set_suffix();
        let predicate = self.parse_expr();
        self.mathematical_condition = saved_condition;
        self.exit_scope();
        let predicate = predicate?;
        let close = self.expect(&TokenKind::RBrace, "}")?;
        let suffix_span = self.current().span;
        if self.source.get(suffix_span.start..suffix_span.end) == Some("집합") {
            if suffix_span.start != close.span.end {
                return Err(ParseError {
                    span: self.to_ast_span(suffix_span),
                    message: "E_MATH_SET_SUFFIX: 수학 집합 조건제시는 닫는 중괄호에 집합을 붙여 씁니다".to_owned(),
                });
            }
            self.advance();
            let kind_span = self.to_ast_span(subject.span);
            let set = crate::mathematical_set::MathematicalSet::comprehension(
                binder.name().to_owned(), subject.name(), kind_span, &predicate,
            )?;
            let span = self.to_ast_span(open.span).merge(&self.to_ast_span(suffix_span));
            let expression = Expr::new(self.next_id(), span, ExprKind::MathematicalSet(set));
            return self.parse_primary_tail(expression, allow_bare_bound_call);
        }
        if self.current().raw != "모음" || self.current().span.start != close.span.end {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_SUBJECT_FILTER_SUFFIX: 임자 조건제시는 닫는 중괄호에 모음을 붙여 씁니다".to_owned(),
            });
        }
        let suffix = self.advance();
        let subject_expr = Expr::new(self.next_id(), self.to_ast_span(subject.span),
            ExprKind::Literal(Literal::String(subject.name().to_owned())));
        let predicate = Expr::new(self.next_id(), self.to_ast_span(binder.span).merge(&predicate.span),
            ExprKind::SeedLiteral { param: binder.raw, body: Box::new(predicate) });
        let args = vec![self.new_arg_binding(subject_expr), self.new_arg_binding(predicate)];
        let span = self.to_ast_span(open.span).merge(&self.to_ast_span(suffix.span));
        let filter = Expr::new(self.next_id(), span, ExprKind::Call { args, func: crate::ast::SUBJECT_FILTER_FORM.to_owned() });
        self.parse_primary_tail(filter, allow_bare_bound_call)
    }

    fn has_mathematical_set_suffix(&self) -> bool {
        let mut depth = 0;
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos) {
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace if depth == 0 => {
                    return self.tokens.get(index + 1).is_some_and(|suffix|
                        self.source.get(suffix.span.start..suffix.span.end) == Some("집합"));
                }
                TokenKind::RBrace => depth -= 1,
                TokenKind::Eof => break,
                _ => {}
            }
        }
        false
    }

    pub(super) fn parse_primary_tail(&mut self, mut expr: Expr, allow_bare_bound_call: bool) -> Result<Expr, ParseError> {
        expr = self.parse_index_suffix(expr)?;
        expr = self.parse_at_suffix(expr)?;
        expr = self.parse_not_suffix(expr)?;
        if let Some((form, count)) = self.numeric_conversion_ahead() {
            let start = expr.span;
            let arg = self.new_arg_binding(expr);
            return Ok(self.consume_numeric_conversion(arg, start, form, count));
        }
        if allow_bare_bound_call {
            return self.try_parse_bare_bound_call(expr);
        }
        Ok(expr)
    }

    pub(super) fn try_parse_seed_literal_params(&mut self) -> Result<Option<String>, ParseError> {
        if self.check_ident() && self.peek_kind_n_is(1, |k| matches!(k, TokenKind::Pipe)) {
            let param = self.expect_ident("씨앗 인자")?.name().to_owned();
            self.expect(&TokenKind::Pipe, "|")?;
            return Ok(Some(param));
        }
        if !self.check(&TokenKind::LParen) {
            return Ok(None);
        }
        let checkpoint = self.pos;
        self.advance();
        let mut params = Vec::new();
        loop {
            if !self.check_ident() {
                self.pos = checkpoint;
                return Ok(None);
            }
            params.push(self.expect_ident("씨앗 인자")?.name().to_owned());
            if self.check(&TokenKind::Comma) {
                self.advance();
                continue;
            }
            break;
        }
        if !self.check(&TokenKind::RParen) {
            self.pos = checkpoint;
            return Ok(None);
        }
        self.advance();
        if !self.check(&TokenKind::Pipe) {
            self.pos = checkpoint;
            return Ok(None);
        }
        self.advance();
        Ok(Some(params.join(", ")))
    }
}
