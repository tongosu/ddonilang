//! Existing statement, hook and iteration parser methods; Parser state and all method bodies unchanged.
use super::*;

impl Parser {
    fn consume_j1_statement_term(&mut self, kind: TokenKind, role: &str) -> Result<bool, ParseError> {
        if self.check(&kind) {
            self.advance();
            return Ok(true);
        }
        if !self.j1_executable_type_roles || !matches!(self.current().kind, TokenKind::Ident(_)) {
            return Ok(false);
        }
        let (current, retired) = crate::dialect::changed_j1_term(role)
            .expect("J1 statement role is registered in the dialect table");
        let word = self.current().raw.as_str();
        if word == retired {
            return Err(ParseError {
                span: self.current_span(),
                message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
            });
        }
        if word != current {
            return Ok(false);
        }
        self.advance();
        Ok(true)
    }

    pub(super) fn parse_anonymous_block(&mut self,params:&[String])->Result<Expr,ParseError>{
        let start=self.current_span();self.expect(&TokenKind::LBrace,"{")?;
        self.enter_scope();
        if let Some(scope)=self.declared_scopes.last_mut(){scope.ordinary.extend(params.iter().cloned());}
        let previous_place = self.result_place_owner.take();
        let previous_terminal_scope = std::mem::take(&mut self.named_terminal_allowed);
        let previous_loop_body = std::mem::replace(&mut self.in_loop_body, false);
        self.body_depth+=1;
        let parsed=(||{
            let mut stmts=Vec::new();let mut result=None;
            while !self.check(&TokenKind::RBrace){
                let stmt=self.parse_stmt(true)?;
                // A terminated expression statement never becomes a result.
                if self.check(&TokenKind::RBrace)&&!matches!(self.tokens[self.pos.saturating_sub(1)].kind,TokenKind::Dot){
                    if let Stmt::Expr{expr,..}=stmt{result=Some(expr);break;}
                    return Err(self.error("E_FUNCTION_TAIL_REQUIRED: 익명 함수 블록의 마지막 결과 식이 필요합니다"));
                }
                stmts.push(stmt);
            }
            let result=result.ok_or_else(||self.error("E_FUNCTION_TAIL_REQUIRED: 익명 함수 블록의 마지막 결과 식이 필요합니다"))?;
            self.expect(&TokenKind::RBrace,"}")?;let span=start.merge(&self.previous_span());
            let statements=Body{id:self.next_id(),span,stmts};
            Ok(Expr::new(self.next_id(),span,ExprKind::FunctionBlock{statements,result:Box::new(result)}))
        })();
        self.body_depth=self.body_depth.saturating_sub(1);self.exit_scope();
        self.in_loop_body = previous_loop_body;
        self.result_place_owner = previous_place;
        self.named_terminal_allowed = previous_terminal_scope;
        parsed
    }

    pub(super) fn parse_body(&mut self) -> Result<Body, ParseError> {
        self.parse_body_with_header(false)
    }
    pub(super) fn parse_body_with_header(&mut self, allow_promises: bool) -> Result<Body, ParseError> {
        self.body_depth+=1;
        let result=self.parse_body_inner(allow_promises);
        self.body_depth=self.body_depth.saturating_sub(1);
        result
    }
    fn parse_body_inner(&mut self, allow_promises: bool) -> Result<Body, ParseError> {
        let s = self.current_span();
        self.expect(&TokenKind::LBrace, "{")?;
        self.enter_scope();
        let mut stmts = Vec::new();
        if allow_promises && self.source_epoch == SourceEpoch::V25 {
            while let Some(end) = self.short_promise_end() {
                stmts.push(self.parse_short_promise(self.current_span(), end)?);
            }
        }
        while !self.check(&TokenKind::RBrace) {
            stmts.push(self.parse_stmt(false)?);
        }
        self.expect(&TokenKind::RBrace, "}")?;
        self.exit_scope();
        Ok(Body {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            stmts,
        })
    }

    pub(super) fn expect_colon_or_lbrace(&mut self, context: &str) -> Result<(), ParseError> {
        if self.check(&TokenKind::Colon) {
            self.advance();
        }
        if !self.check(&TokenKind::LBrace) {
            return Err(self.error(context));
        }
        Ok(())
    }

    pub(super) fn parse_thunk_body_after_lbrace(&mut self, start: Span) -> Result<Body, ParseError> {
        self.enter_scope();
        self.value_block_depth += 1;
        let parsed = (|| {
            let mut stmts = Vec::new();
            while !self.check(&TokenKind::RBrace) {
                stmts.push(self.parse_with_loop_body(false, |parser| parser.parse_stmt(true))?);
            }
            self.expect(&TokenKind::RBrace, "}")?;
            Ok(stmts)
        })();
        self.value_block_depth -= 1;
        self.exit_scope();
        let stmts = parsed?;
        if self.source_epoch == SourceEpoch::V25 {
            self.check_value_block_expressions(&stmts, true)?;
        }
        Ok(Body {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            stmts,
        })
    }

    pub(super) fn is_ordinary_while_start(&self) -> bool {
        if !self.check(&TokenKind::LBrace) {
            return false;
        }
        let mut depth = 0usize;
        for (offset, token) in self.tokens[self.pos..].iter().enumerate() {
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        return self
                            .tokens
                            .get(self.pos + offset + 1)
                            .is_some_and(|next| Self::token_text_is(&next.kind, "인"))
                            && self
                                .tokens
                                .get(self.pos + offset + 2)
                                .is_some_and(|next| matches!(next.kind, TokenKind::KwDongan));
                    }
                }
                _ => {}
            }
        }
        false
    }

    pub(super) fn parse_body_with_chaebi_restriction(&mut self) -> Result<Body, ParseError> {
        self.chaebi_forbidden_depth += 1;
        let body = self.parse_body();
        self.chaebi_forbidden_depth = self.chaebi_forbidden_depth.saturating_sub(1);
        body
    }

    /// `멈추기` and `건너뛰기` act on the nearest loop whose body holds them. A
    /// called word, a hook and a value block each start outside every loop.
    pub(super) fn parse_with_loop_body<T>(
        &mut self,
        in_loop_body: bool,
        parse: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        let previous = std::mem::replace(&mut self.in_loop_body, in_loop_body);
        let parsed = parse(self);
        self.in_loop_body = previous;
        parsed
    }

    fn parse_loop_body(&mut self) -> Result<Body, ParseError> {
        self.parse_with_loop_body(true, Self::parse_body_with_chaebi_restriction)
    }

    fn require_loop_body(&self, word: &str) -> Result<(), ParseError> {
        if self.source_epoch != SourceEpoch::V25 || self.in_loop_body || self.probing_loop_head {
            return Ok(());
        }
        let advice = if self.hook_depth > 0 && self.value_block_depth == 0 {
            super::retired_forms::HOOK_EXIT_ADVICE
        } else {
            "`에 대해`, `인 동안`, `되풀이`의 본문 안에 바로 적으세요"
        };
        Err(ParseError {
            span: self.current_span(),
            message: format!("E_LOOP_CONTROL_SCOPE: {word}{particle} 되풀이 안에서만 쓸 수 있습니다. {advice}",
                particle = crate::name_particle(&word, "는")),
        })
    }

    // Same legacy grammar is owned by the common parser, not a preprocessor.
    // The V25 value-definition `:=` boundary remains unchanged.
    pub(super) fn is_lifecycle_block_start(&self) -> bool {
        if self.source_epoch != SourceEpoch::PreV25 { return false; }
        let named = matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind),Some(TokenKind::Equals));
        let head = self.pos + if named { 2 } else { 0 };
        if named && !matches!(self.current().kind,TokenKind::Ident(_)|TokenKind::Josa(_)) { return false; }
        if !self.tokens.get(head).is_some_and(|t| matches!(&t.kind,TokenKind::Ident(name) if name=="판" || name=="마당")) { return false; }
        let after = head + 1;
        matches!(self.tokens.get(after).map(|t| &t.kind),Some(TokenKind::LBrace)) ||
            (matches!(self.tokens.get(after).map(|t| &t.kind),Some(TokenKind::Colon)) &&
             matches!(self.tokens.get(after+1).map(|t| &t.kind),Some(TokenKind::LBrace)))
    }

    fn parse_lifecycle_block(&mut self) -> Result<Stmt,ParseError> {
        let start=self.current_span();
        let named=matches!(self.tokens.get(self.pos+1).map(|t| &t.kind),Some(TokenKind::Equals));
        let name=if named {
            let name=self.current().raw.clone();self.advance();self.expect(&TokenKind::Equals,"=")?;Some(name)
        }else{None};
        let kind=match &self.current().kind {
            TokenKind::Ident(name) if name=="판"=>LifecycleUnitKind::Pan,
            TokenKind::Ident(name) if name=="마당"=>LifecycleUnitKind::Madang,
            _=>return Err(self.error("판 또는 마당 선언이 필요합니다")),
        };
        self.advance();self.expect_colon_or_lbrace("판·마당 선언에는 본문이 필요합니다")?;
        let body=self.parse_body()?;
        if let Some(name)=&name {
            if let Some(first)=self.lifecycle_named_units.get(name) {
                let prefix=&self.source[..first.start];
                let line=prefix.bytes().filter(|byte|*byte==b'\n').count()+1;
                let column=prefix[prefix.rfind('\n').map_or(0,|offset|offset+1)..].chars().count()+1;
                return Err(ParseError{span:start,message:format!("E_PARSE_LIFECYCLE_NAME_DUPLICATE: 중복 판·마당 이름: {name} (첫 선언 {line}:{column})")});
            }
            self.lifecycle_named_units.insert(name.clone(),start);
        }
        let mood=self.consume_stmt_terminator()?;
        Ok(Stmt::LifecycleBlock{id:self.next_id(),span:start.merge(&self.previous_span()),mood,name,kind,body})
    }

    fn check_discarded_expression(&mut self, stmt: &Stmt, empty_body: bool) -> Result<(), ParseError> {
        let Stmt::Expr { expr, .. } = stmt else { return Ok(()); };
        if empty_body && Self::is_none_value(expr) { return Ok(()); }
        self.check_discarded_value(expr)
    }

    fn is_none_value(expr: &Expr) -> bool {
        matches!(expr.kind, ExprKind::Literal(Literal::None))
            || matches!(&expr.kind, ExprKind::Var(name) if name == "없음")
    }

    // A call may do work, and so may a form that only chooses or groups
    // calls. A bare calculation inside such a form is still refused.
    fn check_discarded_value(&mut self, expr: &Expr) -> Result<(), ParseError> {
        match &expr.kind {
            // The last stage of a pipe is always a call.
            ExprKind::Call { .. } | ExprKind::Pipe { .. } => return Ok(()),
            // Resolve discarded name statements with the same lexical owners
            // as other niladic calls. During module discovery defer only
            // possible RD714 forms until the linked text is parsed.
            ExprKind::Var(name) if !self.discovering_module_declarations || name.ends_with('기') => {
                self.discarded_call_candidates.insert(expr.id, (expr.span, DiscardedName::Unused));
                return Ok(());
            }
            // A qualified form is still a field access during module discovery.
            // Linking checks the export and reparses the rewritten execution text.
            ExprKind::FieldAccess { target, field, .. }
                if self.discovering_module_declarations && field.ends_with('기')
                    && matches!(&target.kind, ExprKind::Var(alias)
                        if self.schema_header_names.contains(&format!("{alias}."))) =>
            {
                return Ok(());
            }
            ExprKind::Choice { then_value, else_value, .. }
                if !(Self::is_none_value(then_value) && Self::is_none_value(else_value)) =>
            {
                for side in [then_value, else_value] {
                    if !Self::is_none_value(side) { self.check_discarded_value(side)?; }
                }
                return Ok(());
            }
            ExprKind::Eval { thunk, mode: ThunkEvalMode::Value } => {
                if let ExprKind::Thunk(body) = &thunk.kind {
                    let only_none = matches!(body.stmts.as_slice(),
                        [Stmt::Expr { expr, .. }] if Self::is_none_value(expr));
                    if !only_none { return self.check_value_block_expressions(&body.stmts, false); }
                }
            }
            _ => {}
        }
        Err(self.unused_expression_error(expr.span))
    }

    pub(super) fn unused_expression_error(&self, span: Span) -> ParseError {
        if !self.j1_executable_type_roles {
            if let (Some(number), Some(rest)) = (self.source.get(span.start..span.end), self.source.get(span.end..)) {
                if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) {
                    if let Some(tail) = rest.strip_prefix('.') {
                        let shown = tail.trim_start();
                        if shown.starts_with("보여주기.") {
                            return ParseError { span, message: format!(
                                "E_UNUSED_EXPRESSION: 온점은 문장을 끝냅니다. 수를 보이려면 `{number} 보여주기.`처럼 적으세요.") };
                        }
                        if let Some((power, after)) = tail.split_once(char::is_whitespace) {
                            if power.starts_with(['e', 'E']) && power.len() > 1
                                && power[1..].bytes().all(|byte| byte.is_ascii_digit())
                                && after.trim_start().starts_with("보여주기.")
                            {
                                return ParseError { span, message: format!(
                                    "E_UNUSED_EXPRESSION: 지수 앞의 온점을 빼고 `{number}{power} 보여주기.`처럼 적으세요.") };
                            }
                        }
                    }
                }
            }
        }
        ParseError {
            span,
            message: if self.j1_executable_type_roles {
                "E_UNUSED_EXPRESSION: 式の値が使われていません。名前に入れるか、式の後に「表示」を書いてください。"
            } else {
                "E_UNUSED_EXPRESSION: 이 식의 값을 쓰는 곳이 없습니다. 이름에 담거나 식 뒤에 ‘보여주기’를 적으세요."
            }.into(),
        }
    }

    // An explicit period inside a branch does not discard the branch's
    // result. Check the enclosing value block once its tail is known.
    // `없음` as the block's own result calculates nothing, so it may stay
    // even when nobody uses that result.
    fn check_value_block_expressions(&mut self, stmts: &[Stmt], value_used: bool) -> Result<(), ParseError> {
        let mut pending = vec![(stmts, true)];
        while let Some((body, gives_result)) = pending.pop() {
            for (index, stmt) in body.iter().enumerate() {
                let tail = gives_result && index + 1 == body.len();
                if !(tail && value_used) { self.check_discarded_expression(stmt, tail || body.len() == 1)?; }
                match stmt {
                    Stmt::If { then_body, else_body, .. } => {
                        pending.push((&then_body.stmts, tail));
                        if let Some(other) = else_body { pending.push((&other.stmts, tail)); }
                    }
                    Stmt::Choose { branches, else_body, .. } => {
                        for branch in branches { pending.push((&branch.body.stmts, tail)); }
                        pending.push((&else_body.stmts, tail));
                    }
                    Stmt::SumMatch { arms, default_body, .. } => {
                        for arm in arms { pending.push((&arm.body.stmts, tail)); }
                        if let Some(other) = default_body { pending.push((&other.stmts, tail)); }
                    }
                    Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } =>
                        pending.push((&body.stmts, false)),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub(super) fn parse_stmt(&mut self, allow_implicit_terminator: bool) -> Result<Stmt, ParseError> {
        let start = self.pos;
        let mut stmt=self.parse_stmt_inner(allow_implicit_terminator)?;
        if self.source_epoch == SourceEpoch::V25 && self.value_block_depth == 0 {
            if matches!(&stmt, Stmt::Expr { expr, .. } if expr.is_work_end_request()) {
                return Ok(stmt);
            }
            let anonymous_tail = allow_implicit_terminator && self.check(&TokenKind::RBrace)
                && !matches!(self.tokens[self.pos.saturating_sub(1)].kind, TokenKind::Dot);
            if !anonymous_tail {
                let empty_body = start > 0 && matches!(self.tokens[start - 1].kind, TokenKind::LBrace)
                    && self.check(&TokenKind::RBrace);
                let help_comparison = matches!(&stmt, Stmt::Expr { expr, .. }
                    if self.help_example_start.is_some_and(|start| expr.span.start >= start)
                        && matches!(&expr.kind, ExprKind::Infix { op, .. }
                            if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=" | "=:=")));
                if !help_comparison {
                    self.check_discarded_expression(&stmt, empty_body)?;
                }
            }
        }
        if self.source_epoch==SourceEpoch::PreV25 {
            if let Stmt::Expr{expr,..}=&mut stmt {
                if let ExprKind::Var(name)=&expr.kind {
                    if matches!(name.as_str(),"시작하기"|"넘어가기"|"불러오기") {
                        expr.kind=ExprKind::Call{func:name.clone(),args:Vec::new()};
                    }
                }
            }
        }
        match &stmt {
            Stmt::Mutate { target, value, .. } => {
                if let ExprKind::Var(name) = &target.kind {
                    self.note_attached_binding_type(name, value);
                }
            }
            Stmt::Definition { name, value, .. } => self.note_attached_binding_type(name, value),
            Stmt::If { .. } | Stmt::Choose { .. } => {
                // A name that every branch hands on is read after the condition,
                // so a particle may be attached to it there too.
                for (name, values) in super::attached_names::names_after(&stmt).unwrap_or_default() {
                    for value in values { self.note_attached_binding_type(name, value); }
                }
            }
            _ => {}
        }
        Ok(stmt)
    }

    /// RD-234 reserves these explicit relation roles. They cannot be
    /// canonicalized as ordinary argument lists while K0 is unimplemented.
    /// The rest of the source, including names `구실` and `맡음`, keeps the
    /// existing ordinary name and call grammar.
    pub(super) fn unsupported_guseil_relation(&self, constraint: bool) -> Option<ParseError> {
        if self.source_epoch != SourceEpoch::V25 { return None; }
        let [subject, topic_marker, topic, role, relation_marker, relation, guseil,
            object_marker, object, tail @ ..] = self.tokens.get(self.pos..)? else { return None; };
        let is_name = |token: &Token| matches!(&token.kind, TokenKind::Ident(_) | TokenKind::Josa(_));
        if !is_name(subject) || topic_marker.kind != TokenKind::Tilde
            || !matches!(&topic.kind, TokenKind::Josa(name) if name == "는" || name == "은")
            || !is_name(role) || relation_marker.kind != TokenKind::Tilde
            || !matches!(&relation.kind, TokenKind::Josa(name) if name == "이라는")
            || !Self::token_text_is(&guseil.kind, "구실") || object_marker.kind != TokenKind::Tilde
            || !matches!(&object.kind, TokenKind::Josa(name) if name == "을" || name == "를") {
            return None;
        }
        let end = if constraint {
            let [requirement, boundary, ..] = tail else { return None; };
            if !Self::token_text_is(&requirement.kind, "맡아야함")
                || !matches!(boundary.kind, TokenKind::Comma | TokenKind::RParen) { return None; }
            requirement
        } else {
            let [implementation, marker, instrument, adoption, boundary, ..] = tail else { return None; };
            if !is_name(implementation) || marker.kind != TokenKind::Tilde
                || !matches!(&instrument.kind, TokenKind::Josa(name) if name == "로" || name == "으로")
                || !Self::token_text_is(&adoption.kind, "맡음")
                || !matches!(boundary.kind, TokenKind::Dot | TokenKind::RBrace | TokenKind::Eof) { return None; }
            adoption
        };
        Some(ParseError {
            span: self.to_ast_span(guseil.span).merge(&self.to_ast_span(end.span)),
            message: "E_V1_GUSEIL_UNSUPPORTED: 구실 채택과 씨자리의 구실 요구는 언어 명세에 있지만 현재 실행기에서 아직 지원하지 않습니다.".into(),
        })
    }

    pub(super) fn parse_stmt_inner(&mut self, allow_implicit_terminator: bool) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        if self.source_epoch == SourceEpoch::V25 && Self::token_text_is(&self.current().kind, "작품끝내기")
            && self.peek_kind_n_is(1, |token| matches!(token, TokenKind::Dot))
        {
            self.advance();
            let expr = Expr::new(self.next_id(), s, ExprKind::Var("작품끝내기".into()));
            let mood = self.consume_stmt_terminator()?;
            return Ok(Stmt::Expr { id: self.next_id(), span: s.merge(&self.previous_span()), mood, expr });
        }
        if let Some(error) = self.unsupported_guseil_relation(false) { return Err(error); }
        if self.is_required_call_stmt_start() {
            self.advance();
            let single = !self.check(&TokenKind::LBrace);
            let (body, mood, recovery) = if single {
                let mut stmt = self.parse_stmt(false)?;
                match &stmt {
                    Stmt::Expr { expr, .. } if matches!(expr.kind, ExprKind::Call { .. }) => {}
                    Stmt::RequiredBlock { .. } => {}
                    Stmt::Mutate { value, keep_on_failure: Some(_), .. }
                        if matches!(value.kind, ExprKind::Call { .. }) => {
                            return Err(Self::required_recovery_conflict(value.span));
                        }
                    // `꼭 (호출) 안되면 { … }` is refused by name below.
                    Stmt::Try { action, mode: TryMode::Recovery { .. }, .. }
                        if matches!(action.kind, ExprKind::Call { .. }) => {}
                    _ => return Err(ParseError { span: s, message: "E_REQUIRED_CALL_SHAPE: 꼭 뒤에는 호출 또는 호출 블록이 필요합니다".into() }),
                }
                Self::mark_required_calls(&mut stmt)?;
                (Body { id: self.next_id(), span: s.merge(&self.previous_span()), stmts: vec![stmt] }, Mood::Declarative, None)
            } else {
                let mut body = self.parse_body()?;
                for stmt in &mut body.stmts { Self::mark_required_calls(stmt)?; }
                let recovery = if self.source_epoch == SourceEpoch::V25 && self.current().raw == "안되면" {
                    self.advance();
                    Some(self.parse_body()?)
                } else { None };
                (body, self.consume_optional_terminator()?, recovery)
            };
            return Ok(Stmt::RequiredBlock { id: self.next_id(), span: s.merge(&self.previous_span()), mood, body, single, recovery });
        }
        if self.source_epoch == SourceEpoch::V25
            && matches!(&self.current().kind, TokenKind::Ident(name) if name == "마침")
            && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Dot))
        {
            if !self.named_terminal_allowed {
                return Err(ParseError {
                    span: s,
                    message: if self.hook_depth > 0 && self.value_block_depth == 0 {
                        format!("E_RESULTPLACE_TERMINAL_SCOPE: 마침은 이름 있는 셈씨·움직씨 안에서만 씁니다. {}", super::retired_forms::HOOK_EXIT_ADVICE)
                    } else {
                        "E_RESULTPLACE_TERMINAL_SCOPE: 마침은 이름 있는 셈씨·움직씨 본문에서 사용하세요".into()
                    },
                });
            }
            self.advance();
            self.expect(&TokenKind::Dot, "마침.")?;
            return Ok(Stmt::Finish {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood: Mood::Declarative,
            });
        }
        if self.is_lifecycle_block_start() { return self.parse_lifecycle_block(); }
        if let Some(provider)=self.try_parse_reaction_provider()? {
            return Ok(provider);
        }
        if matches!(self.current().kind, TokenKind::Pragma(_)) {
            return Err(ParseError {
                span: s,
                message: "길잡이말(#...)은 더 이상 허용하지 않습니다. 설정:/보개:/슬기: 블록을 사용하세요".to_string(),
            });
        }
        if matches!(self.current().kind, TokenKind::BogeaJangmyeonBlock(_)) {
            return Err(ParseError {
                span: s,
                message: "`보개장면`은 더 이상 허용하지 않습니다. `보개마당`을 사용하세요"
                    .to_string(),
            });
        }
        if matches!(self.current().kind, TokenKind::BogeaMadangBlock(_)) {
            return self.parse_bogae_madang_block_stmt();
        }
        if matches!(self.current().kind, TokenKind::JjaimBlock(_)) {
            return self.parse_jjaim_block_stmt();
        }
        if self.peek_legacy_boim_block() {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_BOIM_LEGACY_REMOVED: `보임 {}` 블록은 제거되었습니다. `(<이름>=<식>, ...) 내보임.`을 사용하세요".to_string(),
            });
        }
        if self.source_epoch == SourceEpoch::V25 && self.peek_legacy_l11_brace_block() {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_V25_DEFINITION_MIGRATION_REQUIRED: V25에서는 이전 brace형 L11 선언을 사용할 수 없습니다. `(<항목>=value) 쓰임.` 또는 `(<항목>=value) 드러냄.`처럼 현재 typed directive를 사용하세요".to_string(),
            });
        }
        if self.peek_meta_block_kind().is_some() {
            return self.parse_meta_block_stmt();
        }
        if self.check(&TokenKind::KwGoreugi) {
            if let Some(error) = self.retired_choose() { return Err(error); }
            return self.parse_choose_stmt();
        }
        if self.counted_repeat_start() {
            return self.parse_counted_repeat();
        }
        if self.check(&TokenKind::KwBanbok) {
            return self.parse_repeat_stmt();
        }
        if self.check(&TokenKind::KwMeomchugi) {
            return self.parse_break_stmt();
        }
        if self.check(&TokenKind::KwGeonneottwigi) {
            return self.parse_continue_stmt();
        }
        if self.source_epoch == SourceEpoch::V25 {
            if self.short_promise_end().is_some() {
                return Err(ParseError {
                    span: s,
                    message: "약속은 셈씨·움직씨·매마디의 맨 앞에만 적으세요. 시작·될때·알림을 받는 몸에서는 약속을 넣은 보통 움직씨를 부르세요".into(),
                });
            }
        }
        if self.source_epoch == SourceEpoch::V25 && self.is_current_if_start()
            && !self.choice_value_starts_at(self.pos) {
            let condition = self.parse_if_condition()?;
            return self.parse_if_stmt_from_condition(s, condition);
        }
        if self.is_foreach_start() {
            return self.parse_foreach_stmt();
        }
        if self.is_quantifier_start() {
            return self.parse_quantifier_stmt();
        }
        if let Some(error) = self.legacy_decl_block_error() {
            return Err(error);
        }
        if let Some(kind) = self.peek_decl_block_kind() {
            return self.parse_decl_block(kind);
        }
        if self.is_sum_definition_stmt_start() {
            return self.parse_sum_definition_stmt();
        }
        if self.source_epoch == SourceEpoch::V25 && self.is_legacy_definition_stmt_start() {
            if self.is_inside_braced_condition() {
                if let Some(error) = self.reversed_condition_operator(self.pos + 1) {
                    return Err(error);
                }
            }
            return Err(ParseError {
                span: self.current_span(),
                message: if self.is_inside_braced_condition() {
                    "E_V25_DEFINITION_MIGRATION_REQUIRED: 같은지 볼 때는 `==`를 씁니다."
                } else {
                    match self.legacy_definition_name_in_sight() {
                        Some(true) => "E_V25_DEFINITION_MIGRATION_REQUIRED: 값을 넣을 때는 `<-`를 씁니다.",
                        Some(false) => "E_V25_DEFINITION_MIGRATION_REQUIRED: 이름을 처음 정할 때는 `:=`를 씁니다.",
                        None => "E_V25_DEFINITION_MIGRATION_REQUIRED: 이름을 처음 정하면 `:=`를, 이미 있는 이름에 값을 넣으면 `<-`를 씁니다.",
                    }
                }.to_string(),
            });
        }
        if self.source_epoch == SourceEpoch::V25 && self.is_definition_stmt_start() {
            return self.parse_definition_stmt();
        }
        if self.source_epoch == SourceEpoch::V25 && self.paren_while_end().is_some() {
            return self.parse_paren_while_stmt(s);
        }
        if self.is_hook_start() {
            return self.parse_hook_stmt();
        }
        if self.is_natural_foreach_start() {
            return self.parse_natural_foreach_stmt();
        }
        if self.is_beat_block_start() {
            return self.parse_beat_block_stmt();
        }
        if self.check(&TokenKind::KwManyak) {
            if self.source_epoch == SourceEpoch::V25 {
                return Err(self.error("E_V25_IF_SURFACE: 조건문은 '(조건)이면 { ... } 아니면 { ... }.'로 작성하세요"));
            }
            return self.parse_manyak_if_stmt();
        }
        if self.is_sum_match_stmt_start() {
            if let Some(stmt) = self.try_parse_sum_match_stmt()? { return Ok(stmt); }
        }
        if let Some(stmt) = self.try_parse_receive_stmt()? {
            return Ok(stmt);
        }
        if self.peek_public_observation_stmt() {
            return self.parse_public_observation_stmt();
        }

        if self.is_ordinary_while_start() {
            if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence {
                return Err(self.error("E_WHILE_SURFACE: 되풀이의 조건은 소괄호로 싸세요. 예: `(수 < 10)인 동안 { 수 <- 수 + 1. }.`"));
            }
            self.advance(); // 여는 중괄호
            let thunk_body = self.parse_thunk_body_after_lbrace(s)?;
            self.validate_eval_body(&thunk_body, ThunkEvalMode::Bool, thunk_body.span)?;
            let thunk = Expr::new(self.next_id(), thunk_body.span, ExprKind::Thunk(thunk_body));
            self.advance(); // 구조적 미리보기에서 확인한 정확한 `인`
            self.expect(&TokenKind::KwDongan, "동안")?;
            let condition = Expr::new(
                self.next_id(),
                thunk.span,
                ExprKind::Eval {
                    thunk: Box::new(thunk),
                    mode: ThunkEvalMode::Bool,
                },
            );
            if !self.check(&TokenKind::LBrace) {
                return Err(
                    self.error("E_WHILE_SURFACE: 동안 다음에는 콜론 없이 '{'가 와야 합니다")
                );
            }
            let body = self.parse_loop_body()?;
            let mood = self.consume_optional_terminator()?;
            return Ok(Stmt::While {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                condition,
                body,
            });
        }

        self.parse_expression_statement(s, allow_implicit_terminator)
    }

    #[inline(never)]
    fn parse_expression_statement(
        &mut self, s: Span, allow_implicit_terminator: bool,
    ) -> Result<Stmt, ParseError> {
        let explicit_sender = self.try_parse_message_sender_prefix()?;
        let e = self.parse_expr()?;
        if let Some(error) = self.bare_block_statement(&e) { return Err(error); }
        if self.check(&TokenKind::TypeArrow) {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_FUNCTION_TYPE_ARROW_VALUE_POSITION: `-->`는 타입 위치에서만 사용할 수 있습니다".to_string(),
            });
        }
        if self.check(&TokenKind::AsyncLeftArrow) || self.check(&TokenKind::RendezvousLeftArrow) {
            let transfer = if self.check(&TokenKind::AsyncLeftArrow) {
                MessageTransfer::ASYNC
            } else {
                MessageTransfer::RENDEZVOUS
            };
            self.advance();
            let sender = self.try_parse_message_sender_prefix()?;
            let payload = self.parse_expr()?;
            let mood = self.consume_stmt_terminator()?;
            return Ok(Stmt::Send {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                transfer,
                sender,
                payload,
                receiver: e,
            });
        }

        if self.check(&TokenKind::PersistentDependencyArrow) {
            if self.peek_kind_n_is(1,|kind|matches!(kind,TokenKind::Gt)) {
                return Err(ParseError {span:self.current_span(),message:"E_BIDIRECTIONAL_BINDING_UNSUPPORTED: `<<->>` 양방향 맞춤은 베타2에서 지원하지 않습니다. 두 `<<-`로 대신하지 않습니다".into()});
            }
            let ExprKind::Var(name)=&e.kind else {
                return Err(ParseError {span:e.span,message:"E_DERIVED_TARGET: 지속 파생 대상은 맨 바깥 이름 하나여야 합니다. 칸·선택 자리는 지원하지 않습니다".into()});
            };
            if explicit_sender.is_some() || !self.seed_kind_stack.is_empty() || self.body_depth!=0 {
                return Err(ParseError {span:e.span,message:"E_DERIVED_SCOPE: 지속 파생은 맨 바깥 이름·채비에만 선언합니다. 셈씨·움직씨 안에서는 지원하지 않습니다".into()});
            }
            let name=name.clone();self.advance();
            let value=self.parse_expr()?;
            let mood=self.consume_stmt_terminator()?;
            return Ok(Stmt::DerivedBinding {id:self.next_id(),span:s.merge(&self.previous_span()),mood,name,value});
        }

        let mut sender = explicit_sender;
        let mut payload = e;

        if Self::token_text_is(&self.current().kind, "의") {
            self.advance();
            sender = Some(payload);
            payload = self.parse_expr()?;
        }

        if self.check(&TokenKind::DoubleArrow) || self.check(&TokenKind::AsyncRightArrow) {
            let transfer = if self.check(&TokenKind::AsyncRightArrow) {
                MessageTransfer::ASYNC
            } else if self.mode == ParseMode::HistoricalMigrationEvidence {
                MessageTransfer::historical_async_for_migration()
            } else {
                MessageTransfer::RENDEZVOUS
            };
            self.advance();
            let receiver = self.parse_expr()?;
            let mood = self.consume_stmt_terminator()?;
            return Ok(Stmt::Send {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                transfer,
                sender,
                payload,
                receiver,
            });
        }

        if sender.is_some() {
            if self.current().raw == "->" {
                return Err(self.error("E_SEND_RECEIVER_REQUIRED: 알림을 보낼 때는 -> 대신 ~>를 쓰세요."));
            }
            return Err(self.error("E_SEND_RECEIVER_REQUIRED: 보내는 문장에만 보낸 이의 이름을 적으세요. 알림을 보내려면 받을 곳을 적으세요."));
        }
        let e = payload;

        // A J1 guard word belongs to this slot only before its body.
        let possible_guard = self.check(&TokenKind::KwNeuljikeobogo)
            || self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LBrace));
        if possible_guard && self.consume_j1_statement_term(TokenKind::KwNeuljikeobogo, "늘지켜보고")? {
            let body = self.parse_body()?;
            self.validate_guard_body(&body, s.merge(&self.previous_span()))?;
            let mood = self.consume_optional_terminator()?;
            return Ok(Stmt::Guard {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                condition: e,
                body,
            });
        }

        if self.source_epoch == SourceEpoch::V25 && self.current().raw == "안되면" {
            let span = self.current_span();
            self.advance();
            if self.pattern_name_is_bound("까닭") {
                self.shadowed_recovery_causes.push(span);
            }
            let binder = SumPatternBinder { id: self.next_id(), span, pin: "까닭".into(), registered_pin_identity: None };
            let body = self.parse_sum_match_arm_body(&[binder])?;
            let mood = self.consume_optional_terminator()?;
            return Ok(Stmt::Try { id: self.next_id(), span: s.merge(&self.previous_span()), mood,
                action: e, mode: TryMode::Recovery { cause_span: Some(span) }, body });
        }
        if self.check(&TokenKind::KwHaebogo) {
            self.advance();
            if self.source_epoch == SourceEpoch::V25 && self.current().raw == "안되면" {
                return Err(ParseError {
                    span: self.previous_span().merge(&self.current_span()),
                    message: "이제 `안되면 { … }`으로 적으세요. 블록 안에서 `까닭`을 바로 읽습니다".into(),
                });
            }
            self.expect(&TokenKind::Colon, ":")?;
            let previous_probe_scope = self.j1_probe_scope_start;
            if self.j1_executable_type_roles {
                self.j1_probe_scope_start = Some(self.declared_scopes.len());
            }
            let parsed = self.parse_body();
            self.j1_probe_scope_start = previous_probe_scope;
            let body = parsed?;
            let mood = self.consume_optional_terminator()?;
            return Ok(Stmt::Try {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                action: e,
                mode: TryMode::Probe,
                body,
            });
        }

        let contract_condition = matches!(e.kind, ExprKind::Eval { mode: ThunkEvalMode::Bool, .. });
        let contract = if contract_condition || self.check(&TokenKind::KwJeonjehae) || self.check(&TokenKind::KwBojanghago) {
            if self.consume_j1_statement_term(TokenKind::KwJeonjehae, "바탕으로")? {
                Some(ContractKind::Pre)
            } else if self.consume_j1_statement_term(TokenKind::KwBojanghago, "다짐하고")? {
                Some(ContractKind::Post)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(kind) = contract {
            let mode = self.parse_contract_mode()?;
            self.ensure_eval_condition(&e, "계약 조건")?;
            if !self.consume_j1_statement_term(TokenKind::KwAniramyeon, "아니면")? {
                return Err(self.error("아니면"));
            }
            let else_body = self.parse_body()?;
            let then_body = if self.consume_j1_statement_term(TokenKind::KwMajeumyeon, "맞으면")? {
                Some(self.parse_body()?)
            } else {
                None
            };
            let mood = self.consume_optional_terminator()?;
            return Ok(Stmt::Contract {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                kind,
                mode,
                condition: e,
                then_body,
                else_body,
            });
        }

        if self.check(&TokenKind::KwIlttae) || self.check(&TokenKind::KwMajeumyeon) {
            if self.source_epoch == SourceEpoch::V25 {
                return Err(self.error("E_V25_IF_SURFACE: 조건문은 '(조건)이면 { ... } 아니면 { ... }.'로 작성하세요"));
            }
            self.advance();
            return self.parse_if_stmt_from_condition(s, e);
        }

        if self.check(&TokenKind::KwDongan) {
            return Err(ParseError {
                span: e.span.merge(&self.current_span()),
                message:
                    "E_WHILE_SURFACE: 되풀이는 `(조건)인 동안 { ... }.`으로 적습니다"
                        .to_string(),
            });
        }

        if matches!(
            self.current().kind,
            TokenKind::PlusEqual | TokenKind::MinusEqual
        ) {
            return Err(self.error("'+='/'-='는 미지원입니다. '+<-'/'-<-'를 사용하세요"));
        }
        if let Some(op) = self.consume_compound_update() {
            let v = self.parse_expr()?;
            let deferred_span = self.consume_deferred_marker()?;
            let deferred = deferred_span.is_some();
            let mood = self.consume_stmt_terminator()?;
            if !matches!(&e.kind, ExprKind::Var(_)) {
                return Err(self.error("복합 갱신(+<-, -<-)은 이름 대상만 허용됩니다"));
            }
            self.ensure_root_declared_for_write(&e)?;
            let span = e.span.merge(&v.span);
            let value_expr = Expr::new(
                self.next_id(),
                span,
                ExprKind::Infix {
                    left: Box::new(e.clone()),
                    op: op.to_string(),
                    right: Box::new(v),
                },
            );
            return Ok(Stmt::Mutate {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                target: e,
                value: value_expr,
                deferred,
                deferred_span,
                keep_on_failure: None,
                right_arrow: false,
            });
        }
        if self.consume_right_arrow() {
            if self.source_epoch != SourceEpoch::V25 {
                let target = self.parse_expr()?;
                let deferred_span = self.consume_deferred_marker()?;
                let deferred = deferred_span.is_some();
                let mood = self.consume_stmt_terminator()?;
                return self.build_mutate_stmt_from_assignment(
                    s,
                    target,
                    e,
                    mood,
                    deferred,
                    deferred_span,
                    None,
                    false,
                );
            }
            let destination_start = self.pos;
            let destination_expr = self.parse_expr().map_err(|error| {
                // A right-arrow destination is complete before a new-line
                // parenthesis. Keep the same-line forbidden call diagnostic.
                if error.message == NAME_FIRST_CALL_ERROR && self.pos == destination_start + 1 {
                    let previous = &self.tokens[self.pos - 1];
                    if let Some(hint) = self.missing_period_after(previous.span.end, self.current()) {
                        return hint;
                    }
                }
                error
            })?;
            if matches!(&destination_expr.kind, ExprKind::Var(_))
                && !self.is_owned_result_place(&destination_expr)
            {
                let mood = self.consume_stmt_terminator()?;
                return self.build_mutate_stmt_from_assignment(
                    s, destination_expr, e, mood, false, None, None, true,
                );
            }
            let destination = self.build_result_flow_destination(destination_expr)?;
            if self.consume_deferred_marker()?.is_some() {
                return Err(self.error(
                    "E_RESULT_FLOW_DEFERRED_FORBIDDEN: `->` 결과흐름에는 미루기를 붙일 수 없습니다",
                ));
            }
            let mood = self.consume_stmt_terminator()?;
            Ok(Stmt::ResultFlow {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                producer: e,
                destination,
            })
        } else if self.consume_arrow() {
            let value = self.parse_expr()?;
            if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::KwHaebogo)
                && self.tokens.get(self.pos + 1).is_some_and(|t| t.raw == "안되면")
            {
                return Err(ParseError { span: self.current_span(), message: "값을 유지하려면 `값 <- A 안되면 그대로둠.`으로 적으세요".into() });
            }
            if self.source_epoch == SourceEpoch::V25 && self.current().raw == "안되면"
                && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LBrace))
            {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "값을 넣는 문장 뒤에 `안되면 { … }`을 붙일 수 없습니다. 실패할 때 앞의 값을 지키려면 `이름 <- 부름 안되면 그대로둠.`으로 적으세요. 실패한 까닭을 보려면 부름을 따로 적으세요. 예: `부름 안되면 { 까닭 보여주기. }.`".into(),
                });
            }
            let keep_on_failure = self.consume_keep_on_failure();
            let deferred_span = self.consume_deferred_marker()?;
            let deferred = deferred_span.is_some();
            let mood = self.consume_stmt_terminator()?;
            self.build_mutate_stmt_from_assignment(s, e, value, mood, deferred, deferred_span, keep_on_failure, false)
        } else if self.check(&TokenKind::KwBoyeojugi) {
            self.advance();
            let mood = self.consume_stmt_terminator()?;
            Ok(Stmt::Show {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                expr: e,
            })
        } else if self.consume_j1_statement_term(TokenKind::KwTolabogi, "톺아보기")? {
            let mood = self.consume_stmt_terminator()?;
            Ok(Stmt::Inspect {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                expr: e,
            })
        } else if self.check(&TokenKind::KwDollyeojwo) {
            if let Some(error) = self.retired_return(s) {
                return Err(error);
            }
            self.advance();
            let mood = self.consume_stmt_terminator()?;
            Ok(Stmt::Return {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                value: e,
            })
        } else {
            if allow_implicit_terminator && self.check(&TokenKind::RBrace) {
                return Ok(Stmt::Expr {
                    id: self.next_id(),
                    span: s.merge(&self.previous_span()),
                    mood: Mood::Declarative,
                    expr: e,
                });
            }
            let mood = self.consume_stmt_terminator()?;
            Ok(Stmt::Expr {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                mood,
                expr: e,
            })
        }
    }

    pub(super) fn is_beat_block_start(&self) -> bool {
        if !self.is_beat_block_head() {
            return false;
        }
        self.peek_kind_n_is(1, |k| matches!(k, TokenKind::LBrace))
            || (self.peek_kind_n_is(1, |k| matches!(k, TokenKind::Colon))
                && self.peek_kind_n_is(2, |k| matches!(k, TokenKind::LBrace)))
    }

    pub(super) fn is_beat_block_head(&self) -> bool {
        matches!(self.current().kind, TokenKind::KwBeat)
    }

    pub(super) fn token_text_is(token: &TokenKind, expected: &str) -> bool {
        match token {
            TokenKind::Ident(name) | TokenKind::Josa(name) => name == expected,
            TokenKind::KwIlttae => matches!(expected, "일때" | "할때"),
            TokenKind::KwDongan => expected == "동안",
            _ => false,
        }
    }

    fn split_attached_receive_sender(&mut self) {
        let Some(index) = (self.pos..self.tokens.len().min(self.pos + 32))
            .take_while(|&index| !matches!(self.tokens[index].kind, TokenKind::Eof | TokenKind::Dot
                | TokenKind::AsyncLeftArrow | TokenKind::AsyncRightArrow | TokenKind::RendezvousLeftArrow | TokenKind::DoubleArrow))
            .find(|&index| {
            let token = &self.tokens[index];
            matches!(&token.kind, TokenKind::Ident(name) if name.strip_suffix("에게서").is_some_and(|base| !base.is_empty()))
                && self.tokens.get(index + 1..index + 8).is_some_and(|head|
                    matches!(head[0].kind, TokenKind::LParen)
                    && matches!(head[1].kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                    && matches!(head[2].kind, TokenKind::Colon)
                    && matches!(head[3].kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                    && matches!(head[4].kind, TokenKind::RParen)
                    && matches!(&head[5].kind, TokenKind::Josa(name) if name == "을" || name == "를")
                    && Self::token_text_is(&head[6].kind, "받으면"))
        }) else { return; };
        let token = &self.tokens[index];
        let base = token.raw.strip_suffix("에게서").expect("checked sender marker");
        let boundary = token.span.start + base.len();
        let marker = Token { kind: TokenKind::Josa("에게서".into()), raw: "에게서".into(),
            span: crate::lexer::Span::new(boundary, token.span.end) };
        let sender = Token { kind: TokenKind::Ident(base.into()), raw: base.into(),
            span: crate::lexer::Span::new(token.span.start, boundary) };
        self.tokens[index] = sender;
        self.tokens.insert(index + 1, marker);
    }

    pub(super) fn try_parse_receive_stmt(&mut self) -> Result<Option<Stmt>, ParseError> {
        let checkpoint = self.pos;
        let statement_start = self.current_span();
        self.split_attached_receive_sender();
        let sender = if let Some(sender_end) = self.receive_sender_filter_index() {
            let marker = self.tokens[sender_end].clone();
            self.tokens[sender_end].kind = TokenKind::Eof;
            let parsed = self.parse_expr();
            self.tokens[sender_end] = marker;
            let sender = parsed?;
            if self.pos != sender_end {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "E_ASYNC_SENDER_FILTER_PARSE_CANDIDATE: `에게서` 앞에는 하나의 sender identity 식이 필요합니다".to_string(),
                });
            }
            self.advance();
            Some(sender)
        } else {
            None
        };
        let mut binding = None;
        let mut payload_type = None;
        let mut condition = None;

        if self.has_typed_receive_binding_head() {
            self.advance();
            let binding_name = match self.current().kind.clone() {
                TokenKind::Ident(name) | TokenKind::Josa(name) => name,
                _ => return Err(self.error("sender-filter receive binding name")),
            };
            self.advance();
            self.expect(&TokenKind::Colon, ":")?;
            let type_name = match self.current().kind.clone() {
                TokenKind::Ident(name) | TokenKind::Josa(name) => name,
                _ => return Err(self.error("sender-filter receive payload type")),
            };
            self.advance();
            self.expect(&TokenKind::RParen, ")")?;
            if !matches!(&self.current().kind, TokenKind::Josa(josa) if josa == "을" || josa == "를")
            {
                return Err(self.error("을/를"));
            }
            self.advance();
            binding = Some(binding_name);
            payload_type = Some(type_name);
        } else if self.check(&TokenKind::LParen) {
            if !self.has_receive_binding_head() {
                if sender.is_some() {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: "E_ASYNC_SENDER_FILTER_PARSE_CANDIDATE: sender-filter 뒤에는 `(이름:형)를 받으면`이 필요합니다".to_string(),
                    });
                }
                self.pos = checkpoint;
                return Ok(None);
            }
            self.advance();
            let (TokenKind::Ident(name) | TokenKind::Josa(name)) = self.current().kind.clone()
            else {
                self.pos = checkpoint;
                return Ok(None);
            };
            self.advance();
            binding = Some(name);
            if !self.check(&TokenKind::RParen) {
                condition = Some(self.parse_expr()?);
            }
            if !self.check(&TokenKind::RParen) {
                return Err(self.error(")"));
            }
            self.advance();
            if !Self::token_text_is(&self.current().kind, "인") {
                self.pos = checkpoint;
                return Ok(None);
            }
            self.advance();
        }

        let (kind, start) = if payload_type.is_some() {
            (None, statement_start)
        } else {
            let Some((kind, start)) = self.try_consume_receive_kind_name() else {
                self.pos = checkpoint;
                return Ok(None);
            };
            (kind, start)
        };
        if !Self::token_text_is(&self.current().kind, "받으면") {
            self.pos = checkpoint;
            return Ok(None);
        }
        if !self.in_imja_seed_body() {
            return Err(ParseError {
                span: start,
                message: "`받으면`은 `임자` 본문 안에서만 사용할 수 있습니다".to_string(),
            });
        }
        self.advance();
        let body = self.parse_with_loop_body(false, Self::parse_body)?;
        let mood = self.consume_optional_terminator()?;
        Ok(Some(Stmt::Receive {
            id: self.next_id(),
            span: statement_start.merge(&self.previous_span()),
            mood,
            sender,
            kind,
            binding,
            payload_type,
            condition,
            body,
        }))
    }

    pub(super) fn try_parse_message_sender_prefix(&mut self) -> Result<Option<Expr>, ParseError> {
        let Some(sender_end) = self.message_sender_possessive_index() else {
            return Ok(None);
        };
        let marker = self.tokens[sender_end].clone();
        self.tokens[sender_end].kind = TokenKind::Eof;
        let parsed = self.parse_expr();
        self.tokens[sender_end] = marker;
        let sender = parsed?;
        if self.pos != sender_end {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_ASYNC_SENDER_IDENTITY_PARSE_CANDIDATE: 하나의 알림에는 보낸 이 하나를 적으세요. 예: `(문)의 (() 켜라) ~> 등.`".to_string(),
            });
        }
        self.advance();
        Ok(Some(sender))
    }

    pub(super) fn message_sender_possessive_index(&self) -> Option<usize> {
        let mut possessive = None;
        let mut depth = 0usize;
        let reversed = self.pos.checked_sub(1).is_some_and(|previous| {
            matches!(self.tokens[previous].kind, TokenKind::AsyncLeftArrow | TokenKind::RendezvousLeftArrow)
        });
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos) {
            // Only a possessive at the send boundary can identify the sender.
            // Keep nested payload expressions, including their arrows, opaque.
            match token.kind {
                // A recovery body starts a different statement.
                TokenKind::LBrace if depth == 0 && index > self.pos
                    && self.tokens[index - 1].raw == "안되면" => return None,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                    depth = depth.checked_sub(1)?;
                }
                TokenKind::Eof => return None,
                _ if depth != 0 => continue,
                TokenKind::Dot | TokenKind::Question | TokenKind::Bang => return None,
                TokenKind::Josa(ref josa) if reversed && josa == "의" => return Some(index),
                TokenKind::Josa(ref josa) if josa == "의" && possessive.is_none() => {
                    possessive = Some(index)
                }
                TokenKind::AsyncLeftArrow | TokenKind::RendezvousLeftArrow => return None,
                TokenKind::AsyncRightArrow | TokenKind::DoubleArrow => return possessive,
                _ => {}
            }
        }
        None
    }

    pub(super) fn receive_sender_filter_index(&self) -> Option<usize> {
        self.tokens
            .iter()
            .enumerate()
            .skip(self.pos)
            .take(32)
            .take_while(|(_, token)| {
                !matches!(
                    token.kind,
                    TokenKind::Eof
                        | TokenKind::Dot
                        | TokenKind::AsyncLeftArrow
                        | TokenKind::AsyncRightArrow
                        | TokenKind::RendezvousLeftArrow
                        | TokenKind::DoubleArrow
                )
            })
            .find_map(|(index, token)| Self::token_text_is(&token.kind, "에게서").then_some(index))
    }

    pub(super) fn has_typed_receive_binding_head(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        let Some(name) = self.tokens.get(self.pos + 1) else {
            return false;
        };
        let Some(colon) = self.tokens.get(self.pos + 2) else {
            return false;
        };
        let Some(type_name) = self.tokens.get(self.pos + 3) else {
            return false;
        };
        let Some(close) = self.tokens.get(self.pos + 4) else {
            return false;
        };
        let Some(object) = self.tokens.get(self.pos + 5) else {
            return false;
        };
        let Some(receive) = self.tokens.get(self.pos + 6) else {
            return false;
        };
        matches!(name.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
            && matches!(colon.kind, TokenKind::Colon)
            && matches!(type_name.kind, TokenKind::Ident(_) | TokenKind::Josa(_))
            && matches!(close.kind, TokenKind::RParen)
            && matches!(&object.kind, TokenKind::Josa(josa) if josa == "을" || josa == "를")
            && Self::token_text_is(&receive.kind, "받으면")
    }

    pub(super) fn has_receive_binding_head(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        let mut depth = 0usize;
        for idx in self.pos..self.tokens.len() {
            match self.tokens.get(idx).map(|token| &token.kind) {
                Some(TokenKind::LParen) => depth += 1,
                Some(TokenKind::RParen) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let Some(in_token) = self.tokens.get(idx + 1) else {
                            return false;
                        };
                        return Self::token_text_is(&in_token.kind, "인")
                            && self.receive_tail_starts_at(idx + 2);
                    }
                }
                Some(TokenKind::Eof) | None => return false,
                _ => {}
            }
        }
        false
    }

    pub(super) fn receive_tail_starts_at(&self, idx: usize) -> bool {
        let Some(token) = self.tokens.get(idx) else {
            return false;
        };
        let text = match &token.kind {
            TokenKind::Ident(text) | TokenKind::Josa(text) => text,
            _ => return false,
        };
        let after_kind_idx = if text
            .strip_suffix('를')
            .or_else(|| text.strip_suffix('을'))
            .is_some()
        {
            idx + 1
        } else if self.tokens.get(idx + 1).is_some_and(
            |token| matches!(&token.kind, TokenKind::Josa(josa) if josa == "을" || josa == "를"),
        ) {
            idx + 2
        } else {
            return false;
        };
        self.tokens
            .get(after_kind_idx)
            .is_some_and(|token| Self::token_text_is(&token.kind, "받으면"))
    }

    pub(super) fn try_consume_receive_kind_name(&mut self) -> Option<(Option<String>, Span)> {
        let start = self.current_span();
        let text = match &self.current().kind {
            TokenKind::Ident(text) | TokenKind::Josa(text) => text.clone(),
            _ => return None,
        };
        let kind = if let Some(raw) = text.strip_suffix('를').or_else(|| text.strip_suffix('을'))
        {
            self.advance();
            raw.to_string()
        } else if self.peek_kind_n_is(
            1,
            |kind| matches!(kind, TokenKind::Josa(josa) if josa == "을" || josa == "를"),
        ) {
            self.advance();
            self.advance();
            text
        } else {
            return None;
        };
        if kind == "알림" {
            Some((None, start))
        } else {
            Some((Some(kind), start))
        }
    }

    pub(super) fn is_hook_start(&self) -> bool {
        self.is_every_madi_hook_start()
            || self.is_start_end_hook_start()
            || self.is_condition_hook_start()
    }

    pub(super) fn is_start_end_hook_start(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        self.peek_kind_n_is(1, |token| self.start_end_hook_kind(token).is_some())
            && self.peek_kind_n_is(2, |token| matches!(token, TokenKind::RParen))
            && self.peek_kind_n_is(3, |token| self.is_hook_word(token, "할때"))
    }

    fn start_end_hook_kind(&self, token: &TokenKind) -> Option<HookKind> {
        if Self::token_text_is(token, "시작") || self.is_hook_word(token, "처음") {
            Some(HookKind::Start)
        } else if self.is_hook_word(token, "끝")
            || (self.source_epoch == SourceEpoch::V25 && Self::token_text_is(token, "마무리"))
        {
            Some(HookKind::End)
        } else {
            None
        }
    }

    pub(super) fn find_matching_rparen_after_current_lparen(&self) -> Option<usize> {
        if !self.check(&TokenKind::LParen) {
            return None;
        }
        let mut depth = 0usize;
        for idx in self.pos..self.tokens.len() {
            match self.tokens.get(idx).map(|t| &t.kind) {
                Some(TokenKind::LParen) => depth += 1,
                Some(TokenKind::RParen) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(idx);
                    }
                }
                Some(TokenKind::Eof) | None => return None,
                _ => {}
            }
        }
        None
    }

    fn is_j1_when_becomes(&self, token: &TokenKind) -> bool {
        self.j1_executable_type_roles && Self::token_text_is(token, JA.when_becomes)
    }

    pub(super) fn is_condition_hook_start(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        if self.is_every_madi_hook_start() || self.is_start_end_hook_start() {
            return false;
        }
        let Some(rparen_idx) = self.find_matching_rparen_after_current_lparen() else {
            return false;
        };
        let after = rparen_idx + 1;
        let Some(first) = self.tokens.get(after).map(|t| &t.kind) else {
            return false;
        };
        if self.is_j1_when_becomes(first) {
            return true;
        }
        if matches!(first, TokenKind::Josa(name) if name == "이" || name == "가")
            && self
                .tokens
                .get(after + 1)
                .map(|t| Self::token_text_is(&t.kind, "될때"))
                .unwrap_or(false)
        {
            return true;
        }
        Self::token_text_is(first, "인")
            && self
                .tokens
                .get(after + 1)
                .map(|t| {
                    matches!(t.kind, TokenKind::KwDongan) || Self::token_text_is(&t.kind, "동안")
                })
                .unwrap_or(false)
    }

    pub(super) fn is_required_call_stmt_start(&self) -> bool {
        self.source_epoch == SourceEpoch::V25
            && matches!(&self.current().kind, TokenKind::Ident(name) if name == "꼭")
            && self.peek_starts_expr()
            && self.tokens[self.pos + 1].span.start > self.current().span.end
    }

    fn required_recovery_conflict(span: Span) -> ParseError {
        ParseError { span, message: "E_REQUIRED_CALL_RECOVERY_CONFLICT: 같은 호출에는 꼭과 안되면을 함께 쓸 수 없습니다".into() }
    }

    fn mark_required_calls(stmt: &mut Stmt) -> Result<(), ParseError> {
        let mark = |expr: &mut Expr| {
            if matches!(expr.kind, ExprKind::Call { .. }) { expr.required_call = true; }
        };
        let scan = |body: &mut Body| body.stmts.iter_mut().try_for_each(Self::mark_required_calls);
        match stmt {
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => mark(expr),
            Stmt::Mutate { value, keep_on_failure, .. } => {
                mark(value);
                if value.required_call && keep_on_failure.is_some() {
                    return Err(Self::required_recovery_conflict(value.span));
                }
            }
            Stmt::Definition { value, .. } | Stmt::ResultFlow { producer: value, .. } => mark(value),
            // A call written straight into `꼭` is a designated call, so it cannot also recover (RD-713).
            Stmt::Try { action, mode: TryMode::Recovery { .. }, .. }
                if matches!(action.kind, ExprKind::Call { .. }) => {
                return Err(Self::required_recovery_conflict(action.span));
            }
            Stmt::If { then_body, else_body, .. } => {
                scan(then_body)?;
                if let Some(body) = else_body { scan(body)?; }
            }
            Stmt::Repeat { body, .. } | Stmt::While { body, .. } | Stmt::ForEach { body, .. } => scan(body)?,
            Stmt::Choose { branches, else_body, .. } => {
                for branch in branches { scan(&mut branch.body)?; }
                scan(else_body)?;
            }
            Stmt::SumMatch { arms, default_body, .. } => {
                for arm in arms { scan(&mut arm.body)?; }
                if let Some(body) = default_body { scan(body)?; }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn parse_manyak_if_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        self.advance();
        let condition = self.parse_expr()?;
        self.expect(&TokenKind::KwIramyeon, "이라면")?;
        self.parse_if_stmt_from_condition(start, condition)
    }

    /// The closing token of a group at the cursor that `이면` directly follows.
    /// The braced spelling is found too, so that it is refused by name.
    fn if_condition_end(&self) -> Option<usize> {
        if !matches!(self.current().kind, TokenKind::LParen | TokenKind::LBrace) { return None; }
        let mut depth = 0usize;
        for (offset, token) in self.tokens[self.pos..].iter().enumerate() {
            match token.kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => depth += 1,
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                    depth -= 1;
                    if depth == 0 {
                        let end = self.pos + offset;
                        return self.condition_marker_at(end + 1).then_some(end);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn short_promise_otherwise(&self, token: &Token) -> bool {
        if !self.j1_executable_type_roles { return token.raw == "아니면"; }
        // The J1 lexer leaves the word as an identifier here: the preceding
        // token closes a condition, not an if body. Recognize the retired
        // spelling only to let the ordinary statement reader diagnose it.
        crate::dialect::changed_j1_term("아니면").is_some_and(|(current, retired)|
            matches!(token.kind, TokenKind::Ident(_)) && (token.raw == current || token.raw == retired))
    }

    /// The closing parenthesis of a short promise condition at the cursor when the otherwise term
    /// directly follows it. Elsewhere `먼저` stays an ordinary name.
    pub(super) fn short_promise_end(&self) -> Option<usize> {
        if !matches!(self.current().raw.as_str(), "먼저" | "마치면" | "내내") { return None; }
        let open = self.pos + 1;
        if !matches!(self.tokens.get(open)?.kind, TokenKind::LParen) { return None; }
        let mut depth = 0usize;
        for (offset, token) in self.tokens[open..].iter().enumerate() {
            match token.kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => depth += 1,
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        let end = open + offset;
                        return self.tokens.get(end + 1)
                            .is_some_and(|next| self.short_promise_otherwise(next)).then_some(end);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn parse_short_promise(&mut self, start: Span, end: usize) -> Result<Stmt, ParseError> {
        let timing = match self.current().raw.as_str() {
            "먼저" => ShortPromise::Before,
            "마치면" => ShortPromise::After,
            "내내" => ShortPromise::Invariant,
            _ => return Err(self.error("약속의 시점")),
        };
        self.advance();
        let whole = self.current_span().merge(&self.to_ast_span(self.tokens[end].span));
        let previous = self.after_condition.take();
        if timing == ShortPromise::After {
            self.after_condition = Some((Vec::new(), false));
        }
        let condition = self.parse_paren_condition(whole, " 아니면 물림", |parser| {
            parser.tokens.get(parser.pos + 1).is_some_and(|next| parser.short_promise_otherwise(next))
        })?;
        if !self.consume_j1_statement_term(TokenKind::KwAniramyeon, "아니면")? {
            return Err(self.error("아니면"));
        }
        let reason = if self.current().raw == "물림" || self.current().raw == "알림" {
            None
        } else {
            // At this one reason position, a declared nullary branch can
            // own the name before an attached 로/으로. A full declared spelling wins.
            if let TokenKind::BranchRole(full) = &self.current().kind {
                let branches = || self.declared_sums.iter().chain(self.sum_definitions.iter())
                    .flat_map(|(_, entries)| entries.iter());
                if !branches().any(|entry| entry.name == *full) {
                    if let Some((name, suffix)) = ["으로", "로"].into_iter().find_map(|suffix| {
                        let name = full.strip_suffix(suffix)?;
                        (self.current().raw.ends_with(suffix) && branches().any(|entry|
                            entry.name == name && entry.payload.is_empty())).then_some((name.to_owned(), suffix))
                    }) {
                        let token = &mut self.tokens[self.pos];
                        let end = token.span.end;
                        let split = end - suffix.len();
                        token.raw.truncate(token.raw.len() - suffix.len());
                        token.span.end = split;
                        token.kind = TokenKind::BranchRole(name);
                        self.tokens.insert(self.pos + 1, Token {
                            kind: TokenKind::Josa(suffix.into()), raw: suffix.into(),
                            span: crate::lexer::Span::new(split, end),
                        });
                    }
                }
            }
            let expression = if let TokenKind::BranchRole(branch) = &self.current().kind {
                let owners = self.declared_sums.iter().chain(self.sum_definitions.iter())
                    .filter(|(_, branches)| branches.iter().any(|entry| entry.name == *branch))
                    .map(|(owner, _)| owner.clone()).collect::<std::collections::BTreeSet<_>>();
                if owners.len() != 1 {
                    return Err(ParseError { span: self.current_span(),
                        message: "물림의 갈래 앞에 고름씨 이름을 적으세요. 예: (덜기탈.$잠김)으로 물림 또는 덜기탈.$모자람(얼마=3)로 물림".into() });
                }
                self.parse_sum_branch_value(owners.into_iter().next().unwrap(), None, self.current_span())?
            } else {
                self.parse_primary_inner(false)?
            };
            if !matches!(expression.kind, ExprKind::Literal(Literal::String(_)) | ExprKind::SumBranchValue { .. }) {
                return Err(ParseError { span: expression.span, message: "물림의 이유에는 글이나 고름의 갈래를 적으세요".into() });
            }
            if !matches!(self.current().raw.as_str(), "로" | "으로") {
                return Err(self.error("물림의 이유 뒤에는 로를 적으세요"));
            }
            self.advance();
            if self.current().raw != "물림" { return Err(self.error("물림")); }
            Some(expression)
        };
        // RD-042: `아니면 [물림/알림]`, the two modes of the braced promise.
        let mode = match self.current().raw.as_str() {
            "물림" => ContractMode::Abort,
            "알림" => ContractMode::Alert,
            _ => return Err(ParseError {
                span: self.current_span(),
                message: "E_PROMISE_FIRST_SURFACE: 약속의 `(조건) 아니면` 뒤에는 `물림`이나 `알림`만 적습니다. `먼저 (물 > 0) 아니면 물림.`처럼 적으세요".into(),
            }),
        };
        self.advance();
        let after = self.previous_span();
        if self.check(&TokenKind::LBrace) || self.current().raw == "맞으면" {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_PROMISE_FIRST_SURFACE: 짧은 약속에는 할 일을 붙일 수 없습니다. `물림`이나 `알림` 바로 뒤에 마침표를 찍으세요".into(),
            });
        }
        let mood = self.consume_optional_terminator()?;
        let stmts = reason.into_iter().map(|expr| Stmt::Expr {
            id: self.next_id(), span: expr.span, mood: Mood::Declarative, expr,
        }).collect();
        let else_body = Body { id: self.next_id(), span: after, stmts };
        let id = self.next_id();
        self.short_promises.insert(id, timing);
        if let Some((old, answer)) = self.after_condition.take() {
            if !old.is_empty() { self.promise_old.insert(id, old); }
            if answer { self.promise_answers.insert(id); }
        }
        self.after_condition = previous;
        Ok(Stmt::Contract {
            id,
            span: start.merge(&self.previous_span()),
            mood,
            kind: if timing == ShortPromise::Before { ContractKind::Pre } else { ContractKind::Post },
            mode,
            condition,
            then_body: None,
            else_body,
        })
    }

    fn condition_marker_at(&self, position: usize) -> bool {
        self.tokens.get(position).is_some_and(|next| {
            next.raw == "이면" || (self.j1_executable_type_roles
                && crate::dialect::j1_role_term("이면").is_some_and(|(term, _)| next.raw == term))
        })
    }

    pub(super) fn is_current_if_start(&self) -> bool {
        self.if_condition_end().is_some()
    }

    /// 연구92: the group opening at `open` is a condition whose `이면` is
    /// followed by a value rather than a body.
    pub(super) fn choice_value_starts_at(&self, open: usize) -> bool {
        if self.source_epoch != SourceEpoch::V25
            || !self.tokens.get(open).is_some_and(|token| matches!(token.kind, TokenKind::LParen)) {
            return false;
        }
        let mut depth = 0usize;
        for (offset, token) in self.tokens[open..].iter().enumerate() {
            match token.kind {
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => depth += 1,
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let end = open + offset;
                        return self.condition_marker_at(end + 1)
                            && self.tokens.get(end + 2).is_some_and(|next| !matches!(next.kind, TokenKind::LBrace | TokenKind::Colon));
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// `(조건)이면 값식1 아니면 값식2`. Inside another expression the whole
    /// choice is wrapped in parentheses; only a statement that ends with
    /// `-> 이름.` may leave them out.
    pub(super) fn parse_choice_value(&mut self) -> Result<Expr, ParseError> {
        const WRAP: &str = "E_CHOICE_GROUP: 값을 고르는 식은 전체를 괄호로 쌉니다. `((조건)이면 값1 아니면 값2)`처럼 적으세요";
        let open = self.pos;
        let before = open.checked_sub(1).map(|at| &self.tokens[at].kind);
        let grouped = matches!(before, Some(TokenKind::LParen));
        let leads_statement = matches!(before, None | Some(TokenKind::Dot | TokenKind::LBrace | TokenKind::RBrace
            | TokenKind::Semicolon | TokenKind::Question | TokenKind::Bang));
        if !grouped && !leads_statement {
            return Err(self.error(WRAP));
        }
        let start = self.current_span();
        let condition = self.parse_if_condition()?;
        let then_value = self.parse_expr()?;
        let japanese_else = self.is_j1_term_at_cursor("아니면");
        if !japanese_else && !(matches!(self.current().kind, TokenKind::KwAniramyeon) && self.current().raw == "아니면") {
            return Err(self.error("E_CHOICE_ELSE: 값을 고르는 식에는 `아니면`과 그때의 값이 있어야 합니다. `(조건)이면 값1 아니면 값2`처럼 적으세요. 할 일을 가르려면 `(조건)이면 { … }`처럼 중괄호를 씁니다"));
        }
        self.advance();
        if self.is_current_if_start() {
            return Err(self.error("E_CHOICE_CHAIN: 값을 고르는 식을 잇달아 적을 수 없습니다. 안쪽 것을 `((조건)이면 값1 아니면 값2)`처럼 괄호로 싸세요"));
        }
        let else_value = self.parse_expr()?;
        let closes = if grouped { self.check(&TokenKind::RParen) } else { self.check(&TokenKind::RightArrow) };
        if !closes {
            return Err(self.error(WRAP));
        }
        let span = start.merge(&self.previous_span());
        Ok(Expr::new(self.next_id(), span, ExprKind::Choice {
            condition: Box::new(condition), then_value: Box::new(then_value), else_value: Box::new(else_value),
        }))
    }

    /// `(조건)이면`: one truth-valued expression. It keeps the evaluated block
    /// of the braced spelling, so its execution is the same.
    fn parse_if_condition(&mut self) -> Result<Expr, ParseError> {
        let start = self.current_span();
        let end = self.if_condition_end().expect("the caller found `이면`");
        let whole = start.merge(&self.to_ast_span(self.tokens[end].span));
        if self.check(&TokenKind::LBrace) {
            let written = self.source.get(whole.start + 1..whole.end - 1).unwrap_or("").trim();
            let example = if written.is_empty() || written.contains('\n') || written.chars().count() > 40 {
                "조건"
            } else {
                written.trim_end_matches('.')
            };
            let then = self.source.get(self.tokens[end + 1].span.start..self.tokens[end + 1].span.end).unwrap_or("이면");
            return Err(ParseError {
                span: whole,
                message: format!("E_V25_IF_SURFACE: 조건은 중괄호가 아니라 소괄호로 적습니다. `({example}){then} {{ ... }}`처럼 고치세요"),
            });
        }
        let condition = self.parse_paren_condition(whole, "이면", |parser| {
            parser.condition_marker_at(parser.pos + 1)
        })?;
        self.advance(); // 정확한 `이면`
        Ok(condition)
    }

    /// The `(조건)` of `(조건)이면` and `(조건)인 동안`, from the opening
    /// parenthesis through the closing one. `closes` tells whether the word
    /// after the parenthesis the parser stands on is the expected one.
    fn parse_paren_condition(
        &mut self,
        whole: Span,
        word: &str,
        closes: impl Fn(&Self) -> bool,
    ) -> Result<Expr, ParseError> {
        self.advance();
        if self.check(&TokenKind::RParen) {
            return Err(ParseError {
                span: whole,
                message: format!("E_CONDITION_SINGLE: 조건이 비었습니다. `(점수 > 50){word}`처럼 참거짓을 내는 식을 적으세요"),
            });
        }
        if self.is_legacy_definition_stmt_start() {
            if let Some(error) = self.reversed_condition_operator(self.pos + 1) {
                return Err(error);
            }
            return Err(self.error("E_V25_DEFINITION_MIGRATION_REQUIRED: 같은지 볼 때는 `==`를 씁니다."));
        }
        self.enter_scope();
        let value = self.parse_with_loop_body(false, |parser| parser.parse_expr())?;
        self.exit_scope();
        // Reading a name such as `값들의` can split one token in two, so the
        // index found before the read may no longer be the closing one.
        let closed = self.check(&TokenKind::RParen) && closes(self);
        if !closed && self.check(&TokenKind::Equals) {
            return Err(self.error(&format!("E_CONDITION_SINGLE: {}", Self::equality_hint())));
        }
        if !closed && self.current().raw == "보여주기" {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_CONDITION_SHOW: 조건에서는 보여줄 수 없습니다. 조건은 살피기만 합니다. `보여주기`는 조건 밖에 따로 적으세요".into(),
            });
        }
        if !closed {
            return Err(ParseError {
                span: whole,
                message: "E_CONDITION_SINGLE: 조건에는 참거짓을 내는 식을 하나만 적습니다. 둘 다 살피려면 `그리고`로 이어 주세요".into(),
            });
        }
        self.advance();
        let stmt = Stmt::Expr { id: self.next_id(), span: value.span, mood: Mood::Declarative, expr: value };
        let body = Body { id: self.next_id(), span: whole, stmts: vec![stmt] };
        self.validate_eval_body(&body, ThunkEvalMode::Bool, body.span)?;
        let thunk = Expr::new(self.next_id(), body.span, ExprKind::Thunk(body));
        Ok(Expr::new(self.next_id(), thunk.span, ExprKind::Eval {
            thunk: Box::new(thunk), mode: ThunkEvalMode::Bool,
        }))
    }

    /// `인 동안` at token `index`.
    fn in_dongan_at(&self, index: usize) -> bool {
        self.tokens.get(index).is_some_and(|next| Self::token_text_is(&next.kind, "인"))
            && self.tokens.get(index + 1).is_some_and(|next| {
                matches!(next.kind, TokenKind::KwDongan) || Self::token_text_is(&next.kind, "동안")
            })
    }

    /// The closing parenthesis of `(조건)인 동안`, when the statement starts with one.
    pub(super) fn paren_while_end(&self) -> Option<usize> {
        let end = self.find_matching_rparen_after_current_lparen()?;
        self.in_dongan_at(end + 1).then_some(end)
    }

    /// `(조건)인 동안 { … }.`: a loop. The condition is read as `(조건)이면`
    /// reads it. The body is evaluated repeatedly within the current tick.
    fn parse_paren_while_stmt(&mut self, start: Span) -> Result<Stmt, ParseError> {
        let end = self.paren_while_end().expect("the caller found `인 동안`");
        let whole = self.current_span().merge(&self.to_ast_span(self.tokens[end].span));
        let condition = self.parse_paren_condition(whole, "인 동안", |parser| parser.in_dongan_at(parser.pos + 1))?;
        self.advance(); // `인`
        self.advance(); // `동안`
        if !self.check(&TokenKind::LBrace) {
            return Err(self.error("E_WHILE_SURFACE: 동안 다음에는 콜론 없이 '{'가 와야 합니다"));
        }
        let body = self.parse_loop_body()?;
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::While { id: self.next_id(), span: start.merge(&self.previous_span()), mood, condition, body })
    }

    pub(super) fn parse_if_stmt_from_condition(
        &mut self,
        mut start: Span,
        mut condition: Expr,
    ) -> Result<Stmt, ParseError> {
        let mut earlier = Vec::new();
        let (then_body, else_body) = loop {
            let then_body = self.parse_body()?;
            let Some(pos) = self.find_if_else_lead_pos() else {
                break (then_body, None);
            };
            if self.source_epoch == SourceEpoch::V25
                && (pos != self.pos || self.tokens[pos].raw != "아니면") {
                return Err(self.error("E_V25_IF_SURFACE: '아니면'은 앞 본문의 닫는 중괄호 바로 뒤에 작성하세요"));
            }
            self.pos = pos;
            self.advance();
            if self.source_epoch != SourceEpoch::V25 || !self.is_current_if_start() {
                break (then_body, Some(self.parse_body()?));
            }
            earlier.push((start, condition, then_body));
            start = self.current_span();
            condition = self.parse_if_condition()?;
        };
        let mood = self.consume_optional_terminator()?;
        let end = self.previous_span();
        let mut span = start.merge(&end);
        let mut stmt = Stmt::If {
            id: self.next_id(), span, mood: mood.clone(), condition, then_body, else_body, else_is_chain: false,
        };
        for (start, condition, then_body) in earlier.into_iter().rev() {
            let else_body = Some(Body { id: self.next_id(), span, stmts: vec![stmt] });
            span = start.merge(&end);
            stmt = Stmt::If {
                id: self.next_id(), span, mood: mood.clone(), condition, then_body, else_body, else_is_chain: true,
            };
        }
        Ok(stmt)
    }

    pub(super) fn find_if_else_lead_pos(&self) -> Option<usize> {
        if matches!(self.current().kind, TokenKind::KwAniramyeon) {
            return Some(self.pos);
        }
        if matches!(
            self.current().kind,
            TokenKind::Dot | TokenKind::Question | TokenKind::Bang | TokenKind::Semicolon
        ) {
            let next = self.pos + 1;
            if matches!(
                self.tokens.get(next).map(|token| &token.kind),
                Some(TokenKind::KwAniramyeon)
            ) {
                return Some(next);
            }
        }
        None
    }

    pub(super) fn parse_hook_stmt(&mut self) -> Result<Stmt, ParseError> {
        self.hook_depth += 1;
        let result = self.parse_hook_stmt_inner();
        self.hook_depth -= 1;
        result
    }

    fn parse_hook_stmt_inner(&mut self) -> Result<Stmt, ParseError> {
        if self.is_every_madi_hook_start() {
            return self.parse_every_madi_hook_stmt();
        }
        if self.is_start_end_hook_start() {
            return self.parse_start_end_hook_stmt();
        }
        self.parse_condition_hook_stmt()
    }

    fn is_hook_word(&self, token: &TokenKind, role: &str) -> bool {
        Self::token_text_is(token, role)
            || (self.j1_executable_type_roles
                && crate::dialect::j1_role_term(role)
                    .is_some_and(|(word, _)| Self::token_text_is(token, word)))
    }

    pub(super) fn is_every_madi_hook_start(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        let every_madi = self.peek_kind_n_is(1, |k| {
            matches!(k, TokenKind::Ident(name) | TokenKind::Josa(name) if name == "매마디" || name == "매틱")
        }) && self.peek_kind_n_is(2, |k| matches!(k, TokenKind::RParen))
            && (self.peek_kind_n_is(3, |k| Self::token_text_is(k, "마다"))
                || (self.peek_kind_n_is(3, |k| self.is_hook_word(k, "마다"))
                    && self.peek_kind_n_is(4, |k| matches!(k, TokenKind::LBrace))));
        if every_madi {
            return true;
        }
        // Recognize the existing numeric hook shell even when its unit or
        // suffix is invalid, so the producer reports the actual offending token.
        let numeric=if self.peek_kind_n_is(1,|k|matches!(k,TokenKind::Minus)){2}else{1};
        if !self.peek_kind_n_is(numeric,|k|matches!(k,TokenKind::Integer(_)|TokenKind::Float(_)))
            || !self.peek_kind_n_is(numeric+2,|k|matches!(k,TokenKind::RParen)) {return false;}
        self.peek_kind_n_is(numeric+3,|k|self.is_hook_word(k,"마다"))
            || (self.peek_kind_n_is(numeric+1,|k|self.is_hook_word(k,"마디"))
                && self.peek_kind_n_is(numeric+3,|k|matches!(k,TokenKind::Ident(_)|TokenKind::Josa(_)|TokenKind::KwIlttae))
                && self.peek_kind_n_is(numeric+4,|k|matches!(k,TokenKind::LBrace)))
    }

    pub(super) fn parse_every_madi_hook_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        self.expect(&TokenKind::LParen, "(")?;
        let kind = match &self.current().kind {
            TokenKind::Ident(name) | TokenKind::Josa(name)
                if name == "매마디" || name == "매틱" =>
            {
                self.advance();
                HookKind::EveryMadi
            }
            TokenKind::Integer(value) => {
                let number_span=self.current_span();
                let interval=value.parse::<i64>().map_err(|_| ParseError {span:number_span,
                    message:"E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID: 마디 간격이 지원 범위를 넘었습니다".into()})?;
                self.advance();
                if interval<=0 {
                    return Err(ParseError{span:number_span,message:"E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID: (N마디)마다에서 N은 양의 정수여야 합니다".into()});
                }
                if self.j1_executable_type_roles {
                    let (current, retired) = crate::dialect::changed_j1_term("마디")
                        .expect("the J1 madi unit is registered in the dialect table");
                    if Self::token_text_is(&self.current().kind, retired) {
                        return Err(ParseError {
                            span: self.current_span(),
                            message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
                        });
                    }
                }
                if !self.is_hook_word(&self.current().kind,"마디") {
                    let span=self.current_span();
                    let unit=self.source.get(span.start..span.end).unwrap_or("");
                    return Err(ParseError{span,message:format!("E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED: (N마디)마다에서 단위는 `마디`만 허용됩니다: {unit}")});
                }
                self.advance();
                HookKind::EveryNMadi(interval as u64)
            }
            TokenKind::Float(_) | TokenKind::Minus => {
                let mut span=self.current_span();
                if matches!(self.current().kind,TokenKind::Minus){
                    if let Some(number)=self.tokens.get(self.pos+1){span=span.merge(&Span::new(number.span.start,number.span.end));}
                }
                return Err(ParseError{span,message:"E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID: (N마디)마다에서 N은 양의 정수여야 합니다".into()});
            }
            _ => return Err(self.error("매마디 또는 N마디")),
        };
        self.expect(&TokenKind::RParen, ")")?;
        if !self.is_hook_word(&self.current().kind,"마다") {
            let span=self.current_span();
            let suffix=self.source.get(span.start..span.end).unwrap_or("");
            return Err(ParseError{span,message:format!("E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED: (N마디) 뒤에는 `마다`만 허용됩니다: {suffix}")});
        }
        self.advance();
        if self.check(&TokenKind::Colon) {
            return Err(self.error("`(매마디)마다` 뒤에는 ':' 없이 바로 '{'를 사용하세요"));
        }
        self.chaebi_forbidden_depth += 1;
        let body = self.parse_with_loop_body(false, |parser| {
            parser.parse_body_with_header(matches!(kind, HookKind::EveryMadi))
        });
        self.chaebi_forbidden_depth -= 1;
        let body = body?;
        let mood = self.consume_optional_terminator()?;
        let span = start.merge(&self.previous_span());
        Ok(Stmt::Hook {
            id: self.next_id(),
            span,
            mood,
            kind,
            body,
        })
    }

    pub(super) fn parse_start_end_hook_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        self.expect(&TokenKind::LParen, "(")?;
        // The selected start is known only after linking, as for the other hooks.
        let hook_place = self.body_depth == 0
            || (self.body_depth == 1 && matches!(self.seed_kind_stack.last(), Some(SeedKind::Umjikssi)));
        let cleanup = Self::token_text_is(&self.current().kind, "마무리");
        let closing = self.source_epoch == SourceEpoch::V25 && hook_place && cleanup;
        let kind = self.start_end_hook_kind(&self.current().kind)
            .ok_or_else(|| self.error("시작 또는 끝"))?;
        self.advance();
        self.expect(&TokenKind::RParen, ")")?;
        if !self.is_hook_word(&self.current().kind, "할때") {
            return Err(self.error("할때"));
        }
        if matches!(kind, HookKind::End) && !closing {
            if let Some(error) = self.unready_end_hook(start, cleanup) {
                return Err(error);
            }
        }
        self.advance();
        let (body, mood, span) = self.parse_hook_body_and_span(
            start,
            "`(시작)할때` 뒤에는 ':' 없이 바로 '{'를 사용하세요",
        )?;
        if closing {
            // Keep the cleanup subset closed: no arbitrary callable, even
            // behind a false condition or inside a template injection.
            fn plain(expr: &Expr) -> bool {
                match &expr.kind {
                    ExprKind::Literal(_) | ExprKind::Var(_) => true,
                    ExprKind::Infix { left, right, .. } => plain(left) && plain(right),
                    _ => false,
                }
            }
            fn output(expr: &Expr) -> bool {
                match &expr.kind {
                    ExprKind::TemplateRender { inject, .. } =>
                        inject.iter().all(|(_, value)| plain(value)),
                    ExprKind::Call { func, args } if func == "합계" =>
                        matches!(args.as_slice(), [arg] if plain(&arg.expr)),
                    _ => plain(expr),
                }
            }
            fn place(target: &Expr) -> bool {
                match &target.kind {
                    ExprKind::Var(_) => true,
                    ExprKind::SelectionPlace { target, index } =>
                        matches!(target.kind, ExprKind::Var(_)) && plain(index),
                    ExprKind::MultiAxisSelection(selection) =>
                        selection.writable && matches!(selection.target.kind, ExprKind::Var(_))
                            && matches!(selection.selectors.as_slice(),
                                [TensorAxisSelector::Index(index)] if plain(index)),
                    _ => false,
                }
            }
            let mut pending: Vec<_> = body.stmts.iter().rev().collect();
            while let Some(stmt) = pending.pop() {
                let span = match stmt {
                    Stmt::Show { expr, .. } if output(expr) => {
                        // The complete name resolution must still authorize
                        // this call, including definitions later in the file.
                        if matches!(&expr.kind, ExprKind::Call { .. }) {
                            self.cleanup_sum_calls.push((expr.id, expr.span));
                        }
                        continue;
                    }
                    Stmt::Show { expr, .. } => expr.span,
                    Stmt::Mutate { target, value, deferred: false, keep_on_failure: None, .. } => {
                        if !place(target) { target.span }
                        else if !plain(value) { value.span }
                        else { continue; }
                    }
                    Stmt::If { condition, then_body, else_body, .. } => {
                        if !plain(condition) { condition.span } else {
                            if let Some(other) = else_body {
                                pending.extend(other.stmts.iter().rev());
                            }
                            pending.extend(then_body.stmts.iter().rev());
                            continue;
                        }
                    }
                    _ => Self::stmt_span(stmt),
                };
                return Err(ParseError {
                    span,
                    message: "E_WORK_END_CLEANUP_ONLY: 마무리에는 값 정리와 보여주기만 적으세요. 새 알림·예약·끝내기는 쓸 수 없습니다".into(),
                });
            }
        }
        Ok(Stmt::Hook {
            id: self.next_id(),
            span,
            mood,
            kind,
            body,
        })
    }

    pub(super) fn parse_condition_hook_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        self.expect(&TokenKind::LParen, "(")?;
        let condition = self.parse_expr()?;
        self.expect(&TokenKind::RParen, ")")?;
        let japanese = self.is_j1_when_becomes(&self.current().kind);
        if japanese || matches!(&self.current().kind, TokenKind::Josa(name) if name == "이" || name == "가") {
            self.advance();
            if !japanese {
                if !Self::token_text_is(&self.current().kind, "될때") {
                    return Err(self.error("될때"));
                }
                self.advance();
            }
            let (body, mood, span) = self.parse_hook_body_and_span(
                start,
                "`(조건)이 될때` 뒤에는 ':' 없이 바로 '{'를 사용하세요",
            )?;
            return Ok(Stmt::HookWhenBecomes {
                id: self.next_id(),
                span,
                mood,
                condition,
                body,
            });
        }
        if Self::token_text_is(&self.current().kind, "인") {
            self.advance();
            if !matches!(self.current().kind, TokenKind::KwDongan)
                && !Self::token_text_is(&self.current().kind, "동안")
            {
                return Err(self.error("동안"));
            }
            if let Some(error) = self.retired_condition_hook(start) { return Err(error); }
            self.advance();
            let (body, mood, span) = self.parse_hook_body_and_span(
                start,
                "`(조건)인 동안` 뒤에는 ':' 없이 바로 '{'를 사용하세요",
            )?;
            return Ok(Stmt::HookWhile {
                id: self.next_id(),
                span,
                mood,
                condition,
                body,
            });
        }
        Err(self.error("일을 시작할 때를 적으세요"))
    }

    pub(super) fn parse_hook_body_and_span(
        &mut self,
        start: Span,
        colon_message: &str,
    ) -> Result<(Body, Mood, Span), ParseError> {
        if self.check(&TokenKind::Colon) {
            return Err(ParseError {
                span: self.current_span(),
                message: colon_message.to_string(),
            });
        }
        let body = self.parse_with_loop_body(false, Self::parse_body_with_chaebi_restriction)?;
        let mood = self.consume_optional_terminator()?;
        let span = start.merge(&self.previous_span());
        Ok((body, mood, span))
    }

    pub(super) fn parse_beat_block_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        self.advance();
        self.expect_colon_or_lbrace("덩이 본문")?;
        self.expect(&TokenKind::LBrace, "{")?;
        self.enter_scope();
        self.beat_depth += 1;

        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            if self.check(&TokenKind::Eof) {
                self.beat_depth = self.beat_depth.saturating_sub(1);
                self.exit_scope();
                return Err(self.error("}"));
            }
            match self.parse_stmt(false) {
                Ok(stmt) => stmts.push(stmt),
                Err(err) => {
                    self.beat_depth = self.beat_depth.saturating_sub(1);
                    self.exit_scope();
                    return Err(err);
                }
            }
        }
        self.expect(&TokenKind::RBrace, "}")?;
        self.beat_depth = self.beat_depth.saturating_sub(1);
        self.exit_scope();
        let body = Body {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            stmts,
        };
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::BeatBlock {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            body,
        })
    }

    pub(super) fn consume_deferred_marker(&mut self) -> Result<Option<Span>, ParseError> {
        if !matches!(self.current().kind, TokenKind::KwReserve) {
            return Ok(None);
        }
        if self.beat_depth == 0 {
            return Err(ParseError {
                span: self.current_span(),
                message: "`미루기` 대입은 `덩이 {}` 안에서만 사용할 수 있습니다".to_string(),
            });
        }
        let span = self.current_span();
        self.advance();
        Ok(Some(span))
    }

    pub(super) fn peek_meta_block_kind(&self) -> Option<MetaBlockKind> {
        let name = match &self.current().kind {
            TokenKind::Ident(name) | TokenKind::Josa(name) => name.as_str(),
            _ => return None,
        };
        let kind = match name {
            "설정" => MetaBlockKind::Setting,
            "보개" | "모양" => MetaBlockKind::Bogae,
            "슬기" => MetaBlockKind::Seulgi,
            _ => return None,
        };
        if self.peek_kind_n_is(1, |k| matches!(k, TokenKind::Colon)) {
            if self.peek_kind_n_is(2, |k| matches!(k, TokenKind::LBrace)) {
                return Some(kind);
            }
            return None;
        }
        if self.peek_kind_n_is(1, |k| matches!(k, TokenKind::LBrace)) {
            return Some(kind);
        }
        None
    }

    pub(super) fn peek_legacy_boim_block(&self) -> bool {
        if !Self::token_text_is(&self.current().kind, "보임") {
            return false;
        }
        if self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LBrace)) {
            return true;
        }
        self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Colon))
            && self.peek_kind_n_is(2, |kind| matches!(kind, TokenKind::LBrace))
    }

    pub(super) fn peek_public_observation_stmt(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        let mut depth = 0usize;
        for index in self.pos..self.tokens.len() {
            match self.tokens[index].kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self
                            .tokens
                            .get(index + 1)
                            .map(|token| Self::token_text_is(&token.kind, "내보임")
                                || Self::token_text_is(&token.kind, "보임"))
                            .unwrap_or(false);
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    pub(super) fn parse_public_observation_stmt(&mut self) -> Result<Stmt, ParseError> {
        let open = self.expect(&TokenKind::LParen, "(")?;
        let start = self.to_ast_span(open.span);
        if self.check(&TokenKind::RParen) {
            return Err(ParseError {
                span: start.merge(&self.current_span()),
                message: "E_BOIM_EMPTY_PACK: 공개 관찰 값꾸러미는 비어 있을 수 없습니다"
                    .to_string(),
            });
        }

        let mut fields = Vec::new();
        let mut names = HashSet::new();
        loop {
            if !self.check_ident() {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "E_BOIM_FIELD_NAME_REQUIRED: 공개 관찰 식에는 `이름=식`이 필요합니다"
                        .to_string(),
                });
            }
            let name_token = self.expect_ident("공개 관찰 필드 이름")?;
            let name = match &name_token.kind {
                TokenKind::Ident(name) | TokenKind::Josa(name) => self
                    .source
                    .get(name_token.span.start..name_token.span.end)
                    .map(str::to_string)
                    .unwrap_or_else(|| name.clone()),
                _ => unreachable!(),
            };
            let name_span = self.to_ast_span(name_token.span);
            let value = if self.check(&TokenKind::Colon) || self.check(&TokenKind::Equals) {
                self.advance();
                self.parse_expr()?
            } else if fields.is_empty() && self.check(&TokenKind::RParen) {
                Expr::new(self.next_id(), name_span, ExprKind::Var(name.clone()))
            } else {
                return Err(ParseError {
                    span: name_span,
                    message: "E_BOIM_FIELD_NAME_REQUIRED: 여러 공개 관찰 필드는 모두 `이름=식`으로 작성해야 합니다".to_string(),
                });
            };

            if !names.insert(name.clone()) {
                return Err(ParseError {
                    span: name_span,
                    message: format!(
                        "E_BOIM_DUPLICATE_FIELD: 공개 관찰 필드 `{name}`{particle} 중복되었습니다",
                        particle = crate::name_particle(&name, "이")
                    ),
                });
            }
            let field_span = name_span.merge(&value.span);
            fields.push(PublicObservationField {
                id: self.next_id(),
                span: field_span,
                name,
                name_span,
                value,
            });

            if self.check(&TokenKind::Comma) {
                self.advance();
                if self.check(&TokenKind::RParen) {
                    return Err(ParseError {
                        span: self.current_span(),
                        message:
                            "E_BOIM_FIELD_NAME_REQUIRED: 마지막 쉼표 뒤에 공개 관찰 필드가 필요합니다"
                                .to_string(),
                    });
                }
                continue;
            }
            break;
        }

        self.expect(&TokenKind::RParen, ")")?;
        if Self::token_text_is(&self.current().kind, "보임") {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_BOIM_LEGACY_REMOVED: 공개 관찰 선언은 `(필드들) 내보임.`을 사용하세요".to_string(),
            });
        }
        if !Self::token_text_is(&self.current().kind, "내보임") {
            return Err(self.error("내보임"));
        }
        self.advance();
        let mood = self.consume_stmt_terminator()?;
        Ok(Stmt::PublicObservation {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            fields,
        })
    }

    pub(super) fn parse_meta_block_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        let kind = self
            .peek_meta_block_kind()
            .ok_or_else(|| self.error("설정/보개/슬기 블록"))?;
        self.advance();
        self.expect_colon_or_lbrace("메타 블록 본문")?;
        self.expect(&TokenKind::LBrace, "{")?;

        let mut entries = Vec::new();
        let mut control_fields = HashSet::new();
        let mut control_separator = None;
        let track_nested_setting = self.source_epoch == SourceEpoch::V25
            && matches!(kind, MetaBlockKind::Setting);
        while !self.check(&TokenKind::RBrace) {
            if self.check(&TokenKind::Eof) {
                return Err(self.error("}"));
            }
            if track_nested_setting && !self.check(&TokenKind::Dot) {
                self.check_control_entry(true, &mut control_fields, &mut control_separator)?;
            }
            let mut entry = String::new();
            let mut setting_depth = 0;
            loop {
                match &self.current().kind {
                    TokenKind::Eof => return Err(self.error("}")),
                    TokenKind::Dot | TokenKind::RBrace if setting_depth == 0 => break,
                    TokenKind::LBrace if track_nested_setting => setting_depth += 1,
                    TokenKind::RBrace => setting_depth -= 1,
                    _ => {}
                }
                append_meta_entry_token(&mut entry, &self.advance());
            }
            if self.check(&TokenKind::Dot) {
                self.advance();
            }
            let trimmed = entry.trim();
            if !trimmed.is_empty() {
                entries.push(trimmed.to_string());
            }
        }
        self.expect(&TokenKind::RBrace, "}")?;
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::MetaBlock {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            kind,
            entries,
        })
    }

    pub(super) fn parse_bogae_madang_block_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        let token = self.advance();
        let raw = match &token.kind {
            TokenKind::BogeaMadangBlock(s) => s.clone(),
            _ => unreachable!(),
        };
        if self.source_epoch == SourceEpoch::V25 && raw.contains('(') {
            self.authored_advice.push((start, "W_BOGAE_MADANG_NOT_DRAWN",
                "이 실행에서는 보개마당 안의 동작으로 그림을 그리지 않습니다. 화면에 보일 값을 내보임으로 적었는지 확인하세요".into()));
        }
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::MetaBlock {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            kind: MetaBlockKind::BogeaMadang,
            entries: vec![raw],
        })
    }

    pub(super) fn is_profiled_structure_start(&self) -> bool {
        let Some(end) = self.find_matching_rparen_after_current_lparen() else {
            return false;
        };
        self.tokens
            .get(self.pos + 1)
            .is_some_and(|pin| matches!(pin.raw.as_str(), "차림새" | "설정"))
            && self.peek_kind_n_is(2, |kind| matches!(kind, TokenKind::Equals))
            && self.tokens.get(end + 1).is_some_and(|body| {
                matches!(body.kind, TokenKind::JjaimBlock(_)) && body.raw.starts_with("짜임")
            })
    }

    pub(super) fn parse_profiled_structure(&mut self) -> Result<Expr, ParseError> {
        self.expect(&TokenKind::LParen, "(")?;
        self.advance(); // Exact selector pin, checked in this grammar position.
        self.expect(&TokenKind::Equals, "=")?;
        let descriptor = self.parse_expr()?;
        self.expect(&TokenKind::RParen, ")")?;
        self.advance(); // Opaque balanced body. The selected provider owns its grammar.
        self.consume_optional_terminator()?;
        Ok(descriptor)
    }

    pub(super) fn parse_jjaim_block_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        let token = self.advance();
        let raw = match &token.kind {
            TokenKind::JjaimBlock(s) => s.clone(),
            _ => unreachable!(),
        };
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::MetaBlock {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            kind: MetaBlockKind::Jjaim,
            entries: vec![raw],
        })
    }

    pub(super) fn peek_decl_block_kind(&self) -> Option<DeclKind> {
        let Some(t0) = self.tokens.get(self.pos) else {
            return None;
        };
        let TokenKind::Ident(name) = &t0.kind else {
            return None;
        };
        let Some(t1) = self.tokens.get(self.pos + 1) else {
            return None;
        };
        if !matches!(t1.kind, TokenKind::Colon | TokenKind::LBrace) {
            return None;
        }
        match name.as_str() {
            "채비" => Some(DeclKind::Gureut),
            "성질" if self.in_imja_seed_body() => Some(DeclKind::Gureut),
            _ => None,
        }
    }

    pub(super) fn legacy_decl_block_error(&self) -> Option<ParseError> {
        let Some(t0) = self.tokens.get(self.pos) else {
            return None;
        };
        let TokenKind::Ident(name) = &t0.kind else {
            return None;
        };
        let Some(t1) = self.tokens.get(self.pos + 1) else {
            return None;
        };
        if matches!(t1.kind, TokenKind::LBrace)
            && self.tokens.get(self.pos + 3).is_some_and(|token| matches!(token.kind, TokenKind::Colon))
        {
            let matches_role = |word: &str, role: &str| {
                word == role || self.j1_executable_type_roles
                    && crate::dialect::j1_role_term(role).is_some_and(|(current, retired)| {
                        word == current || retired == Some(word)
                    })
            };
            let field = &self.tokens[self.pos + 2].raw;
            if matches_role(name, "실행정책") && ["실행모드", "효과정책", "열림허용"].iter()
                .any(|role| matches_role(field, role))
            {
                return Some(ParseError {
                    span: self.current_span(),
                    message: "E_EXEC_POLICY_MIGRATION_REQUIRED: 이전 실행정책 블록은 현행 실행계약으로 대체되었습니다. 현재 실행기의 기본 실행계약을 사용하려는 경우에만 이 블록을 지우세요".into(),
                });
            }
        }
        if !matches!(t1.kind, TokenKind::Colon) {
            return None;
        }
        if self.tokens.get(self.pos + 2).is_some_and(|token| matches!(token.kind, TokenKind::LBrace)) {
            for role in ["함께:", "나란히:", "해보기:", "붙잡기:"] {
                if role.strip_suffix(':') == Some(name.as_str()) {
                    return Some(ParseError {
                        span: self.current_span(),
                        message: format!("E_V1_RESERVED_BLOCK_UNSUPPORTED: `{role}`{particle} 예약된 블록 머릿말이며 아직 실행할 수 없습니다",
                            particle = crate::name_particle(&role, "는")),
                    });
                }
                if self.j1_executable_type_roles {
                    let (current, retired) = crate::dialect::j1_role_term(role)
                        .expect("reserved block heading is in the dialect table");
                    if retired.and_then(|word| word.strip_suffix(':')) == Some(name.as_str()) {
                        let retired = retired.expect("matched retired heading");
                        return Some(ParseError {
                            span: self.current_span(),
                            message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
                        });
                    }
                    if current.strip_suffix(':') == Some(name.as_str()) {
                        return Some(ParseError {
                            span: self.current_span(),
                            message: format!("E_V1_RESERVED_BLOCK_UNSUPPORTED: `{current}`{particle} 예약된 블록 머릿말이며 아직 실행할 수 없습니다",
                                particle = crate::name_particle(&current, "는")),
                        });
                    }
                }
            }
        }
        if self.j1_executable_type_roles
            && self.tokens.get(self.pos + 2)
                .is_some_and(|token| matches!(token.kind, TokenKind::LBrace))
            && ["그릇채비:", "붙박이마련:"].into_iter().any(|role| {
                crate::dialect::j1_role_term(role)
                    .and_then(|(word, _)| word.strip_suffix(':')) == Some(name.as_str())
            })
        {
            return Some(ParseError {
                span: self.current_span(),
                message: format!(
                    "宣言ブロックに「{name}:」は使えません。「채비 {{ 値:整数 := 3. }}.」のように書いてください"
                ),
            });
        }
        match name.as_str() {
            "그릇채비" | "붙박이마련" | "붙박이채비" | "바탕칸" | "바탕칸표" => Some(ParseError {
                span: self.current_span(),
                message: format!(
                    "`{name}:`는 더 이상 허용하지 않습니다. 선언 블록은 `채비`만 사용합니다"
                ),
            }),
            _ => None,
        }
    }

    pub(super) fn parse_decl_block(&mut self, _kind: DeclKind) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        let keyword = self.advance().raw.clone(); // consume keyword ident
        if keyword != "채비" && !(keyword == "성질" && self.in_imja_seed_body()) {
            return Err(ParseError {
                span: s,
                message: "선언 블록 머릿말은 `채비`만 사용합니다. `성질`은 `임자` 본문 안에서만 허용됩니다".to_string(),
            });
        }
        self.expect_colon_or_lbrace("선언 블록 본문")?;
        self.expect(&TokenKind::LBrace, "{")?;
        if self.chaebi_forbidden_depth > 0 {
            return Err(ParseError {
                span: s,
                message:
                    "E_CHAEBI_IN_LOOP: `채비 {}`는 되풀이하거나 정해진 때에 하는 일 안에 적을 수 없습니다. 원문의 맨 바깥에 적으세요."
                        .to_string(),
            });
        }
        let mut items = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            let item_start = self.current_span();
            let name = self.expect_ident("선언 이름")?.name().to_owned();
            self.check_new_binding_name(&name, item_start)?;
            if name == "없음" && self.check(&TokenKind::Dot) {
                return Err(ParseError {
                    span: self.current_span(),
                    message:
                        "채비 항목은 `이름:씨 := 값.` 형태여야 합니다. 비울 때는 `채비 { }.`를 사용하세요"
                            .to_string(),
                });
            }
            let type_ref = if self.check(&TokenKind::Colon) {
                self.advance();
                self.parse_type_ref()?
            } else if self.check(&TokenKind::Arrow)
                || self.check(&TokenKind::Equals)
                || self.check(&TokenKind::Define)
            {
                TypeRef::Infer
            } else {
                return Err(
                    self.error("채비 항목은 `이름:씨 := 값.` 또는 `이름 := 값.` 형태여야 합니다")
                );
            };
            let mut item_kind = DeclKind::Gureut;
            let mut value = None;
            if self.source_epoch == SourceEpoch::V25 && (self.check(&TokenKind::Arrow) || self.check(&TokenKind::Equals)) {
                return Err(ParseError {
                    span: self.current_span(),
                    message: if self.check(&TokenKind::Equals) {
                        format!("E_V25_DEFINITION_BINDING_CATEGORY: `채비`의 이름 도입에는 `:=`를 사용하세요. `=`가 아니라 `{name} := 값.`처럼 적습니다")
                    } else {
                        "E_V25_DEFINITION_BINDING_CATEGORY: `채비`의 이름 도입에는 `:=`를 사용하고 이미 만든 이름의 값을 바꿀 때만 `<-`를 사용하세요".to_string()
                    },
                });
            }
            if self.check(&TokenKind::Define) {
                self.advance();
                value = Some(self.parse_declaration_initializer(&type_ref)?);
            } else if self.check(&TokenKind::Arrow) {
                self.advance();
                value = Some(self.parse_declaration_initializer(&type_ref)?);
            } else if self.check(&TokenKind::Equals) {
                item_kind = DeclKind::Butbak;
                self.advance();
                value = Some(self.parse_declaration_initializer(&type_ref)?);
            }
            self.consume_decl_item_control_suffix_if_present()?;
            self.expect(&TokenKind::Dot, ".")?;
            let span = item_start.merge(&self.previous_span());
            let item = DeclItem {
                id: self.next_id(),
                span,
                name: name.clone(),
                kind: item_kind,
                type_ref,
                value,
            };
            self.declare_typed_name(&name, &item.type_ref);
            items.push(item);
        }
        self.expect(&TokenKind::RBrace, "}")?;
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::DeclBlock {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            mood,
            kind: DeclKind::Gureut,
            items,
        })
    }

    pub(super) fn is_definition_stmt_start(&self) -> bool {
        if !self.check_ident() {
            return false;
        }
        self.peek_kind_n_is(1, |kind| {
            matches!(kind, TokenKind::Define | TokenKind::Colon)
        })
    }

    /// `{ 이름 = 값 }인 동안`.
    fn is_inside_braced_condition(&self) -> bool {
        let mut depth = 0usize;
        for pair in self.tokens[self.pos..].windows(2) {
            match pair[0].kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace if depth == 0 => return matches!(pair[1].raw.as_str(), "인" | "인동안"),
                TokenKind::RBrace => depth -= 1,
                TokenKind::Dot if depth == 0 => return false,
                _ => {}
            }
        }
        false
    }

    /// Which repair fits the name at the cursor of a retired `이름 = 값`.
    /// The parser keeps no name table, so this reads the tokens before it:
    /// `Some(true)` when a `:=` that made the name is still in sight (in a
    /// block that is still open, or in a top-level `채비`), `Some(false)` when
    /// the name is nowhere in sight, and `None` when it is only read, pinned
    /// or assigned there, which does not tell whether it exists.
    fn legacy_definition_name_in_sight(&self) -> Option<bool> {
        let name = &self.current().raw;
        // Block ids open at each token; a `채비` block at the top is remembered.
        let (mut open, mut next_block, mut preparing) = (Vec::<usize>::new(), 0usize, Vec::<usize>::new());
        let mut sightings: Vec<(Vec<usize>, bool)> = Vec::new();
        for (index, token) in self.tokens[..self.pos].iter().enumerate() {
            match token.kind {
                TokenKind::LBrace => {
                    next_block += 1;
                    if open.is_empty() && index.checked_sub(1).is_some_and(|before| self.tokens[before].raw == "채비") {
                        preparing.push(next_block);
                    }
                    open.push(next_block);
                }
                TokenKind::RBrace => { open.pop(); }
                TokenKind::Ident(_) if token.raw == *name => {
                    let after = &self.tokens[index + 1..self.pos];
                    if matches!(after.first().map(|next| &next.kind), Some(TokenKind::Equals)) { continue; }
                    // `이름 :=` or `이름:씨 :=`, the type being a few plain tokens.
                    let made = after.iter().take(8).map(|next| &next.kind)
                        .take_while(|kind| !matches!(kind, TokenKind::Dot | TokenKind::LBrace | TokenKind::RBrace
                            | TokenKind::LParen | TokenKind::RParen | TokenKind::Comma | TokenKind::Equals | TokenKind::Arrow)
                            || matches!(kind, TokenKind::Define))
                        .enumerate()
                        .find(|(_, kind)| matches!(kind, TokenKind::Define))
                        .is_some_and(|(at, _)| at == 0 || matches!(after[0].kind, TokenKind::Colon));
                    sightings.push((open.clone(), made));
                }
                _ => {}
            }
        }
        let in_sight = |blocks: &Vec<usize>| open.starts_with(blocks)
            || (blocks.len() == 1 && preparing.contains(&blocks[0]));
        if sightings.iter().any(|(blocks, made)| *made && in_sight(blocks)) { return Some(true); }
        if sightings.iter().any(|(blocks, _)| in_sight(blocks)) { return None; }
        Some(false)
    }

    pub(super) fn reversed_condition_operator(&self, index: usize) -> Option<ParseError> {
        let equals = self.tokens.get(index)?;
        let sign = self.tokens.get(index + 1)?;
        if equals.kind != TokenKind::Equals || equals.span.end != sign.span.start {
            return None;
        }
        let hint = match sign.kind {
            TokenKind::Gt => "크거나 같은지 볼 때는 `>=`를 씁니다. 부등호를 먼저 적으세요.",
            TokenKind::Lt => "작거나 같은지 볼 때는 `<=`를 씁니다. 부등호를 먼저 적으세요.",
            _ => return None,
        };
        Some(ParseError {
            span: Span::new(equals.span.start, sign.span.end),
            message: format!("E_V25_DEFINITION_MIGRATION_REQUIRED: {hint}"),
        })
    }

    pub(super) fn is_legacy_definition_stmt_start(&self) -> bool {
        self.check_ident() && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Equals))
    }

    fn consume_keep_on_failure(&mut self) -> Option<Span> {
        if self.source_epoch != SourceEpoch::V25 ||
            !self.tokens.get(self.pos..self.pos + 2).is_some_and(|tokens|
                tokens.iter().map(|token| token.raw.as_str()).eq(["안되면", "그대로둠"]))
        {
            return None;
        }
        self.advance(); self.advance();
        Some(self.previous_span())
    }

    pub(super) fn conditional_rebinding_error(span: Span) -> ParseError {
        ParseError { span, message: "E_CONDITIONAL_REBINDING_UNASSIGNED: 이미 값이 들어 있는 이름에 새 값을 바로 담을 때만 그대로둠을 쓸 수 있습니다".into() }
    }

    fn check_new_binding_name(&self, name: &str, span: Span) -> Result<(), ParseError> {
        if self.source_epoch == SourceEpoch::V25 && name == "없으면" {
            return Err(ParseError {
                span,
                message: "E_V25_RESERVED_BINDING: `없으면`은 값을 찾지 못했을 때 쓰는 말입니다. 새 이름은 `대신값 := 3.`처럼 다른 이름으로 적으세요".into(),
            });
        }
        Ok(())
    }

    pub(super) fn parse_definition_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        let name = self.expect_ident("정의 이름")?.name().to_owned();
        self.check_new_binding_name(&name, start)?;
        if self.source_epoch == SourceEpoch::V25 && self.declared_scopes.len() > 1
            && self.is_declared(&name)
            && !self.declared_scopes.last().is_some_and(|scope| scope.explicit.contains(&name))
        {
            let message = if matches!(self.seed_kind_stack.last(), Some(SeedKind::Semssi | SeedKind::ValueFunc)) {
                format!("여기서 만든 `{name}`{particle} 이 블록 안에서만 쓰입니다. 바깥 이름과 구별하려면 새 이름을 정하세요.",
                    particle = crate::name_particle(&name, "은"))
            } else {
                format!("여기서 만든 `{name}`{particle} 이 블록 안에서만 쓰입니다. 바깥의 값을 바꾸려면 `{name} <- 값.`처럼 적으세요",
                    particle = crate::name_particle(&name, "은"))
            };
            self.authored_advice.push((start, "W_INNER_DEFINITION_SHADOW", message));
        }
        let type_ref = if self.check(&TokenKind::Colon) {
            self.advance();
            self.parse_type_ref()?
        } else {
            TypeRef::Infer
        };
        if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::Equals) {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_V25_DEFINITION_MIGRATION_REQUIRED: 이름과 씨를 처음 정할 때는 `:=`를 씁니다.".to_string(),
            });
        }
        self.expect(&TokenKind::Define, ":=")?;
        let value = self.parse_declaration_initializer(&type_ref)?;
        if let Some(span) = self.consume_keep_on_failure() {
            return Err(Self::conditional_rebinding_error(span));
        }
        let mood = self.consume_stmt_terminator()?;
        self.declare_typed_name(&name, &type_ref);
        Ok(Stmt::Definition {
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            mood,
            name,
            type_ref,
            value,
            reaction: None,
        })
    }

    fn parse_declaration_initializer(&mut self, type_ref: &TypeRef) -> Result<Expr, ParseError> {
        let TypeRef::Applied { name, args } = type_ref else { return self.parse_expr() };
        let [element] = args.as_slice() else { return self.parse_expr() };
        if self.source_epoch != SourceEpoch::V25
            || crate::stdlib::canonicalize_type_alias(name) != "차림"
        {
            return self.parse_expr();
        }

        // Parentheses around the whole initializer do not add a value context.
        // Do not pass the element type through an argument, selector or operator.
        let start = self.pos;
        let open = self.tokens[start..].iter().take_while(|token| token.kind == TokenKind::LParen).count();
        let first = start + open;
        let Some([word, left, right]) = self.tokens.get(first..first + 3) else { return self.parse_expr() };
        if !matches!(&word.kind, TokenKind::Ident(name) if name == "차림")
            || left.kind != TokenKind::LBracket || right.kind != TokenKind::RBracket
        {
            return self.parse_expr();
        }
        let end = first + 3 + open;
        if !self.tokens.get(first + 3..end).is_some_and(|tokens|
            tokens.iter().all(|token| token.kind == TokenKind::RParen))
            || !self.tokens.get(end).is_some_and(|token| matches!(token.kind,
                TokenKind::Dot | TokenKind::Question | TokenKind::Bang)
                || matches!(token.name(), "매김" | "조건"))
        {
            return self.parse_expr();
        }
        if !concrete_empty_sequence_element(element, &self.schema_header_names, |name| {
            self.product_sequence_names.contains(name) || self.known_sum(name).is_some()
        }) {
            if matches!(element, TypeRef::Named(name) if name == "묶음") {
                return Err(ParseError {
                    span: self.to_ast_span(word.span).merge(&self.to_ast_span(right.span)),
                    message: "E_COLLECTION_CONSTRUCTOR_ELEMENT_TYPE_REQUIRED: `묶음`만으로는 빈 차림의 원소 씨를 정할 수 없습니다. 첫 묶음을 넣어 시작하세요. 예: `점들 := 차림[(가로:1, 세로:2)].`".into(),
                });
            }
            return self.parse_expr();
        }
        let span = self.to_ast_span(word.span).merge(&self.to_ast_span(right.span));
        let group_span = (open > 0).then(||
            self.to_ast_span(self.tokens[start].span).merge(&self.to_ast_span(self.tokens[end - 1].span)));
        self.pos = end;
        let mut expression = Expr::new(self.next_id(), span, ExprKind::CollectionConstructor { elements: Vec::new() });
        expression.source_group_span = group_span;
        Ok(expression)
    }

    pub(super) fn try_parse_reaction_provider(&mut self) -> Result<Option<Stmt>,ParseError> {
        // A3-P4 physical placement: closed RD-445 registration before :=.
        if self.source_epoch!=SourceEpoch::V25 || !self.check(&TokenKind::LParen) {
            return Ok(None);
        }
        let mut depth=0;
        let mut header_end=None;
        for (index,token) in self.tokens.iter().enumerate().skip(self.pos) {
            match token.kind {
                TokenKind::LParen=>depth+=1,
                TokenKind::RParen=>{depth-=1;if depth==0 {header_end=Some(index);break;}},
                TokenKind::Dot|TokenKind::Eof=>break,
                _=>{}
            }
        }
        let Some(end)=header_end else {return Ok(None)};
        let is_provider=self.tokens.get(end+2).is_some_and(|t|matches!(t.kind,TokenKind::Colon))
            && self.tokens.get(end+3).is_some_and(|t|matches!(t.kind,TokenKind::KwUmjikssi))
            && self.tokens.get(end+4).is_some_and(|t|matches!(t.kind,TokenKind::LBrace));
        if !is_provider {return Ok(None)}
        if !self.in_imja_seed_body() {return Err(self.error("E_REACTION_OWNER: 반응 움직씨는 임자 정의 안에서만 선언합니다"));}
        let start=self.current_span();
        let params=self.parse_params()?;
        if params.len()!=1 {return Err(self.error("E_REACTION_PAYLOAD: 반응에는 형을 밝힌 알림 받는자리 하나가 필요합니다"));}
        let payload=params.into_iter().next().unwrap();
        let name=self.expect_ident("반응 움직씨 이름")?.name().to_owned();
        self.expect(&TokenKind::Colon,":")?;
        self.parse_seed_kind()?;
        self.expect(&TokenKind::LBrace,"{")?;
        let mut alert_type=self.expect_ident("알림씨 이름")?.name().to_owned();
        // RD-445 has a fixed object-particle role. The payload declaration
        // supplies the only eligible alert name, even for forward definitions.
        // Do not restore the lexer's suffix guessing for ordinary names.
        let attached_alert = match &payload.type_ref {
            TypeRef::Named(expected) if Self::token_text_is(&self.current().kind,"받으면") => {
                let matches = |suffix: &str| alert_type.strip_suffix(suffix) == Some(expected.as_str());
                let attached = if self.j1_executable_type_roles {
                    crate::dialect::j1_role_term("~을/~를")
                        .and_then(|(term, _)| term.strip_prefix('~'))
                        .is_some_and(matches)
                } else {
                    ["을","를"].into_iter().any(matches)
                };
                attached.then_some(expected)
            }
            _ => None,
        };
        if let Some(expected)=attached_alert {
            alert_type=expected.clone();
        } else {
            let explicit_j1_particle = self.j1_executable_type_roles && self.check(&TokenKind::Tilde);
            if explicit_j1_particle {
                self.advance();
            }
            let particle=self.advance();
            let object_particle = matches!(&particle.kind, TokenKind::Josa(josa) if josa == "을" || josa == "를"
                || (explicit_j1_particle
                    && crate::dialect::j1_role_term("~을/~를")
                        .and_then(|(term, _)| term.strip_prefix('~')) == Some(josa.as_str())));
            if !object_particle {
                if !self.j1_executable_type_roles {
                    return Err(self.error("E_REACTION_REGISTRATION: 알림씨 뒤에는 을/를 받으면이 필요합니다"));
                }
                return Err(ParseError {
                    span: self.to_ast_span(particle.span),
                    message: "E_REACTION_REGISTRATION: 通知名の後に「~を 받으면」と書いてください".into(),
                });
            }
        }
        if !Self::token_text_is(&self.current().kind,"받으면") {return Err(self.error("E_REACTION_REGISTRATION: 받으면이 필요합니다"));}
        self.advance();self.expect(&TokenKind::RBrace,"}")?;
        if payload.type_ref!=TypeRef::Named(alert_type.clone()) || payload.default_value.is_some() || payload.optional {
            return Err(self.error("E_REACTION_PAYLOAD: 등록 알림씨와 받는자리 씨가 같아야 합니다"));
        }
        self.expect(&TokenKind::Define,":=")?;
        self.enter_scope();self.declare_typed_name(&payload.pin_name,&payload.type_ref);
        self.declare_name("받는이");
        let body=self.parse_with_loop_body(false,Self::parse_body);self.exit_scope();
        let body=body?;
        let value=Expr::new(self.next_id(),body.span,ExprKind::Thunk(body));
        let mood=self.consume_optional_terminator()?;
        Ok(Some(Stmt::Definition {id:self.next_id(),span:start.merge(&self.previous_span()),mood,
            name,type_ref:TypeRef::Named("움직씨".into()),value,
            reaction:Some(ReactionRegistration{alert_type,payload})}))
    }

    pub(super) fn consume_decl_item_control_suffix_if_present(&mut self) -> Result<(), ParseError> {
        while self.is_decl_item_control_suffix_head() {
            if self.source_epoch == SourceEpoch::V25 && Self::token_text_is(&self.current().kind, "조건") {
                return Err(self.error("E_DECL_CONDITION_UNSUPPORTED: 채비의 `조건 { … }`은 아직 지켜 주지 못합니다. 값을 쓰기 전에 `(…)이면`으로 살펴 주세요"));
            }
            self.advance(); // 매김|조건
            if self.check(&TokenKind::Colon) {
                self.advance();
            }
            self.expect(&TokenKind::LBrace, "{")?;
            let mut depth = 1usize;
            let mut entry_start = true;
            let mut control_fields = HashSet::new();
            let mut control_separator = None;
            while depth > 0 {
                if self.is_at_end() {
                    return Err(self.error("`매김/조건` 블록 닫는 `}`가 필요합니다"));
                }
                if self.source_epoch == SourceEpoch::V25 && depth == 1 && entry_start
                    && !matches!(self.current().kind, TokenKind::RBrace | TokenKind::Dot)
                {
                    self.check_control_entry(false, &mut control_fields, &mut control_separator)?;
                }
                if matches!(self.current().kind, TokenKind::DotDot) && self.current().raw == "..<" {
                    // 매김 `범위:`의 끝 표기는 정본이 아직 정하지 않았다(연구 71 §3.2).
                    return Err(self.error("E_MAEGIM_RANGE_END_MARK_UNDECIDED: 매김의 `범위=`에는 아직 `..<`를 쓸 수 없습니다. `범위=0..40`처럼 `..`로 적으세요"));
                }
                entry_start = false;
                match self.advance().kind {
                    TokenKind::LBrace => depth += 1,
                    TokenKind::RBrace => {
                        depth -= 1;
                        entry_start = depth == 1;
                    }
                    TokenKind::Dot if depth == 1 => entry_start = true,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn check_control_entry(&self, setting: bool, fields: &mut HashSet<String>,
        separator: &mut Option<bool>) -> Result<(), ParseError> {
        let token = self.current();
        let name = token.raw.as_str();
        let next = self.tokens.get(self.pos + 1).map(|t| &t.kind);
        let block = matches!(next, Some(TokenKind::LBrace));
        let field = matches!(next, Some(TokenKind::Colon | TokenKind::Equals));
        if field {
            if !fields.insert(name.to_owned()) {
                return Err(self.error("E_CONTROL_DUPLICATE_FIELD: 같은 항목을 두 번 적을 수 없습니다"));
            }
            let equals = matches!(next, Some(TokenKind::Equals));
            if separator.is_some_and(|previous| previous != equals) {
                return Err(self.error("E_CONTROL_MIXED_SEPARATOR: 한 블록 안에서 :와 =를 섞지 마세요"));
            }
            *separator = Some(equals);
        }
        if setting && name == "쓸감" && block {
            let mut depth = 0;
            for nested in &self.tokens[self.pos + 1..] {
                match nested.kind {
                    TokenKind::LBrace => depth += 1,
                    TokenKind::RBrace => {
                        depth -= 1;
                        if depth == 0 { break; }
                    }
                    TokenKind::Equals if depth == 1 => return Err(ParseError {
                        span: self.to_ast_span(nested.span),
                        message: "E_RESOURCE_FIELD_SEPARATOR: 자원 항목의 =는 아직 사용할 수 없습니다".into(),
                    }),
                    _ => {}
                }
            }
        }
        let valid = if setting {
            matches!(name, "마디수" | "제목" | "설명" | "길잡이" | "ステップ数" | "案内" | "題名")
                || (matches!(name, "보개" | "쓸감") && block)
        } else {
            matches!(name, "범위" | "간격" | "분할수" | "範囲" | "刻み")
                || (matches!(name, "가늠" | "갈래") && block)
        };
        if field && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind),
            Some(TokenKind::Dot | TokenKind::RBrace | TokenKind::Eof))
        {
            return Err(ParseError { span: self.current_span(), message: if self.j1_executable_type_roles {
                "E_CONTROL_ITEM_VALUE: 項目名の後に値を書いてください。".into()
            } else {
                "E_CONTROL_ITEM_VALUE: 항목 이름 뒤에 값을 적으세요.".into()
            }});
        }
        if !setting && matches!(name, "범위" | "範囲") && field {
            let has_range = self.tokens.iter().skip(self.pos + 2)
                .take_while(|t| !matches!(t.kind, TokenKind::Dot | TokenKind::RBrace | TokenKind::Eof))
                .any(|t| matches!(t.kind, TokenKind::DotDot | TokenKind::DotDotEq));
            if !has_range {
                return Err(ParseError { span: self.current_span(), message: if self.j1_executable_type_roles {
                    "E_ADJUST_RANGE: 範囲の両端を「1..5」のように二つの点でつないでください。".into()
                } else {
                    "E_ADJUST_RANGE: 매김의 범위는 ‘1..5’처럼 두 수 사이에 점을 두 개 적으세요.".into()
                }});
            }
        }
        if valid && (field || block) {
            return Ok(());
        }
        let message = if self.j1_executable_type_roles {
            if setting {
                "E_UNKNOWN_SETTING_ITEM: 設定には「ステップ数: 3.」のように書いてください。"
            } else {
                "E_UNKNOWN_ADJUST_ITEM: 調整には「範囲: 1..5. 刻み: 1.」のように書いてください。"
            }.to_owned()
        } else if !valid && (field || block) {
            let block_name = if setting { "설정" } else { "매김" };
            let hint = match (setting, name) {
                (true, "마디슈" | "마디숫자" | "마디수수") => " 혹시 ‘마디수’를 쓰려 했나요? 예: 마디수=5.",
                (false, "간겨" | "간긱") => " 혹시 ‘간격’을 쓰려 했나요? 예: 간격=1.",
                (false, "범우" | "범위이") => " 혹시 ‘범위’를 쓰려 했나요? 예: 범위=1..5.",
                _ => "",
            };
            format!("E_UNKNOWN_CONTROL_ITEM: {block_name}에 ‘{name}’ 항목은 없습니다.{hint}")
        } else if setting {
            "E_UNKNOWN_SETTING_ITEM: 설정에는 ‘마디수=5.’처럼 항목 이름과 값을 적으세요.".to_owned()
        } else {
            "E_UNKNOWN_ADJUST_ITEM: 매김에는 ‘범위=1..5. 간격=1.’처럼 항목 이름과 값을 적으세요.".to_owned()
        };
        Err(ParseError { span: self.current_span(), message })
    }

    pub(super) fn is_decl_item_control_suffix_head(&self) -> bool {
        matches!(
            &self.current().kind,
            TokenKind::Ident(name) | TokenKind::Josa(name) if name == "매김" || name == "조건"
        )
    }

    pub(super) fn parse_choose_stmt(&mut self) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        self.expect(&TokenKind::KwGoreugi, "고르기")?;
        self.expect(&TokenKind::Colon, ":")?;
        let mut branches = Vec::new();
        let mut else_body = None;
        loop {
            let possible_else = self.check(&TokenKind::KwAniramyeon)
                || self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Colon));
            if possible_else && self.consume_j1_statement_term(TokenKind::KwAniramyeon, "아니면")? {
                self.expect(&TokenKind::Colon, ":")?;
                else_body = Some(self.parse_body()?);
                break;
            }
            if self.check(&TokenKind::RBrace) || self.check(&TokenKind::Eof) {
                break;
            }
            let cond = self.parse_expr()?;
            self.ensure_eval_condition(&cond, "고르기 조건")?;
            self.expect(&TokenKind::Colon, ":")?;
            let body = self.parse_body()?;
            branches.push(ChooseBranch {
                condition: cond,
                body,
            });
        }
        let Some(else_body) = else_body else {
            return Err(self.error("고르기에는 아니면 절이 필요합니다"));
        };
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::Choose {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            mood,
            branches,
            else_body,
        })
    }

    // Only an attached, unsigned decimal count followed by the exact loop head.
    fn counted_repeat_start(&self) -> bool {
        if self.source_epoch != SourceEpoch::V25 || self.j1_executable_type_roles {
            return false;
        }
        self.tokens.get(self.pos..self.pos + 3).is_some_and(|head| {
            matches!(head[0].kind, TokenKind::Integer(_))
                && head[0].span.end == head[1].span.start
                && head[1].raw == "번"
                && matches!(head[2].kind, TokenKind::KwBanbok)
                && head[2].raw == "되풀이"
        })
    }

    fn parse_counted_repeat(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        let count = self.parse_primary_inner(false)?;
        self.advance(); // 번
        self.expect(&TokenKind::KwBanbok, "되풀이")?;

        let mut zero = Expr::new(self.next_id(), start, ExprKind::Literal(Literal::Fixed64(Fixed64::from_i64(0))));
        // The generated start is the integer zero, not an approximate Fixed64.
        zero.numeric_literal_source = Some(crate::ast::NumericLiteralSource::from_token("0", false));
        let args = vec![self.new_arg_binding(zero), self.new_arg_binding(count)];
        let iterable = self.progression_range(start.merge(&self.previous_span()), args, &["시작", "끝앞"], None)?;
        let body = self.parse_loop_body()?;
        let mood = self.consume_optional_terminator()?;
        let id = self.next_id();
        Ok(Stmt::ForEach {
            id, span: start.merge(&self.previous_span()), mood,
            item: format!("횟수#{id}"), item_type: None, iterable, body,
        })
    }

    pub(super) fn parse_repeat_stmt(&mut self) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        self.expect(&TokenKind::KwBanbok, "반복")?;
        self.expect_colon_or_lbrace("반복 본문")?;
        let body = self.parse_loop_body()?;
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::Repeat {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            mood,
            body,
        })
    }

    pub(super) fn parse_break_stmt(&mut self) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        self.require_loop_body("멈추기")?;
        self.expect(&TokenKind::KwMeomchugi, "멈추기")?;
        let mood = self.consume_stmt_terminator()?;
        Ok(Stmt::Break {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            mood,
        })
    }

    pub(super) fn parse_continue_stmt(&mut self) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        self.require_loop_body("건너뛰기")?;
        self.expect(&TokenKind::KwGeonneottwigi, "건너뛰기")?;
        let mood = self.consume_stmt_terminator()?;
        Ok(Stmt::ContinueLoop {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            mood,
        })
    }

    pub(super) fn is_foreach_start(&self) -> bool {
        if !self.check(&TokenKind::LParen) {
            return false;
        }
        let mut idx = self.pos + 1;
        let mut depth = 0usize;
        let mut saw_name = false;
        while let Some(token) = self.tokens.get(idx) {
            match &token.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    if depth == 0 {
                        idx += 1;
                        break;
                    }
                    depth -= 1;
                }
                TokenKind::Ident(_) | TokenKind::Josa(_) if depth == 0 => {
                    saw_name = true;
                }
                TokenKind::Comma if depth == 0 => {
                    return false;
                }
                _ => {}
            }
            idx += 1;
        }
        if !saw_name {
            return false;
        }
        let mut depth = 0usize;
        while let Some(token) = self.tokens.get(idx) {
            match &token.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    if depth > 0 {
                        depth -= 1;
                    }
                }
                TokenKind::KwDaehae if depth == 0 => {
                    return self
                        .tokens
                        .get(idx + 1)
                        .map(|tok| matches!(tok.kind, TokenKind::Colon | TokenKind::LBrace)
                            || (tok.raw == "한꺼번에" && self.tokens.get(idx + 2)
                                .is_some_and(|body| matches!(body.kind, TokenKind::Colon | TokenKind::LBrace))))
                        .unwrap_or(false);
                }
                TokenKind::Dot => {
                    if !self
                        .tokens
                        .get(idx + 1)
                        .map(|tok| matches!(tok.kind, TokenKind::Ident(_) | TokenKind::Josa(_)))
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
                TokenKind::RBrace | TokenKind::Eof => break,
                // A body opens here, so `대해` further on belongs to a statement
                // inside it, as in `(매마디)마다 { (하나) (목록)에 대해 { … }. }.`
                TokenKind::LBrace if depth == 0 && self.source_epoch == SourceEpoch::V25 => break,
                _ => {}
            }
            idx += 1;
        }
        false
    }

    pub(super) fn is_quantifier_start(&self) -> bool {
        if !matches!(
            self.current().kind,
            TokenKind::Ident(_) | TokenKind::Josa(_)
        ) {
            return false;
        }
        if !self.peek_kind_n_is(
            1,
            |kind| matches!(kind, TokenKind::Josa(name) if name == "이" || name == "가"),
        ) {
            return false;
        }
        if !self.peek_kind_n_is(2, |kind| {
            matches!(kind, TokenKind::Ident(_) | TokenKind::Josa(_))
        }) {
            return false;
        }
        if self.peek_kind_n_is(3, |kind| Self::token_text_is(kind, "낱낱에"))
            && self.peek_kind_n_is(4, |kind| matches!(kind, TokenKind::KwDaehae))
            && self.peek_kind_n_is(5, |kind| matches!(kind, TokenKind::Colon | TokenKind::LBrace))
        { return true; }
        if self.peek_kind_n_is(3, |kind| Self::token_text_is(kind, "중")) {
            let offset = if self.peek_kind_n_is(4, |kind| Self::token_text_is(kind, "딱")) { 5 } else { 4 };
            if self.peek_kind_n_is(offset, |kind| Self::token_text_is(kind, "하나가"))
                && self.peek_kind_n_is(offset + 1, |kind| matches!(kind, TokenKind::Colon | TokenKind::LBrace))
            { return true; }
        }
        if self.peek_kind_n_is(
            3,
            |kind| matches!(kind, TokenKind::Ident(name) if name == "낱낱"),
        ) && self.peek_kind_n_is(
            4,
            |kind| matches!(kind, TokenKind::Josa(name) if name == "에"),
        ) && self.peek_kind_n_is(5, |kind| matches!(kind, TokenKind::KwDaehae))
        {
            return self
                .tokens
                .get(self.pos + 6)
                .map(|token| matches!(token.kind, TokenKind::Colon | TokenKind::LBrace))
                .unwrap_or(false);
        }
        if self.peek_kind_n_is(
            3,
            |kind| matches!(kind, TokenKind::Ident(name) if name == "중"),
        ) && self.peek_kind_n_is(
            4,
            |kind| matches!(kind, TokenKind::Ident(name) if name == "하나"),
        ) && self.peek_kind_n_is(
            5,
            |kind| matches!(kind, TokenKind::Josa(name) if name == "가"),
        ) {
            return self
                .tokens
                .get(self.pos + 6)
                .map(|token| matches!(token.kind, TokenKind::Colon | TokenKind::LBrace))
                .unwrap_or(false);
        }
        if self.peek_kind_n_is(
            3,
            |kind| matches!(kind, TokenKind::Ident(name) if name == "중"),
        ) && self.peek_kind_n_is(
            4,
            |kind| matches!(kind, TokenKind::Ident(name) if name == "딱"),
        ) && self.peek_kind_n_is(
            5,
            |kind| matches!(kind, TokenKind::Ident(name) if name == "하나"),
        ) && self.peek_kind_n_is(
            6,
            |kind| matches!(kind, TokenKind::Josa(name) if name == "가"),
        ) {
            return self
                .tokens
                .get(self.pos + 7)
                .map(|token| matches!(token.kind, TokenKind::Colon | TokenKind::LBrace))
                .unwrap_or(false);
        }
        false
    }

    pub(super) fn parse_foreach_stmt(&mut self) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        // `(ㄱ)가들, (ㄴ)나들에 대해 { ... }`: one head may name several axes.
        let mut axes: Vec<(String, Option<TypeRef>, Expr, Span)> = Vec::new();
        let mut source_tokens: Vec<(usize, usize)> = Vec::new();
        loop {
            let name_span = self.current_span();
            self.expect(&TokenKind::LParen, "(")?;
            let name = self.expect_ident("항목")?.name().to_owned();
            let item_type = if self.check(&TokenKind::Colon) {
                self.advance();
                Some(self.parse_type_ref()?)
            } else {
                None
            };
            self.expect(&TokenKind::RParen, ")")?;
            self.split_foreach_call_relation();
            let source_start = self.pos;
            let iterable = self.parse_expr()?;
            source_tokens.push((source_start, self.pos));
            if let Some((_, _, _, first)) = axes.iter().find(|(prior, _, _, _)| prior == &name) {
                return Err(ParseError {
                    span: first.merge(&name_span),
                    message: format!("E_FOREACH_AXIS_DUPLICATE: 축 이름 `{name}`을(를) 두 번 적었습니다. 축마다 다른 이름을 적으세요"),
                });
            }
            axes.push((name, item_type, iterable, name_span));
            if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::Comma)
                && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LParen)) {
                self.advance();
                continue;
            }
            break;
        }
        if axes.len() > 1 {
            // Sources are evaluated once before the loop, so none may lean on an axis name.
            for (index, (start, end)) in source_tokens.iter().enumerate() {
                for at in *start..*end {
                    let token = &self.tokens[at];
                    let TokenKind::Ident(word) = &token.kind else { continue };
                    // A pin name (`값=2`), a field label (`값: 2`) and a field read
                    // (`묶음.값`) only spell the name; they do not read the axis.
                    let label = matches!(self.tokens.get(at + 1).map(|next| &next.kind), Some(TokenKind::Equals | TokenKind::Colon));
                    let member = at > *start && matches!(self.tokens[at - 1].kind, TokenKind::Dot)
                        && self.tokens[at - 1].span.end == token.span.start;
                    if label || member { continue; }
                    let Some((other, _, _, _)) = axes
                        .iter()
                        .enumerate()
                        .find(|(at, (name, _, _, _))| *at != index
                            && (name == word || word.strip_suffix("에") == Some(name.as_str())))
                        .map(|(_, axis)| axis)
                    else {
                        continue;
                    };
                    return Err(ParseError {
                        span: axes[index].3.clone(),
                        message: format!(
                            "E_FOREACH_AXIS_DEPENDS: 축 `{}`의 대상이 다른 축 이름 `{other}`을(를) 씁니다. 한 머리의 대상은 되풀이를 돌기 전에 한 번씩 셈합니다. 축끼리 기대려면 `({other}) … 에 대해 {{ ({}) … 에 대해 {{ … }} }}`처럼 겹쳐 적으세요",
                            axes[index].0, axes[index].0
                        ),
                    });
                }
            }
        }
        if Self::token_text_is(&self.current().kind, "에") { self.advance(); }
        self.expect(&TokenKind::KwDaehae, "대해")?;
        let simultaneous = self.current().raw == "한꺼번에";
        if simultaneous {
            if axes.len() != 1 {
                return Err(self.error("한꺼번에는 한 축만 쓸 수 있습니다."));
            }
            self.advance();
        }
        self.expect_colon_or_lbrace("대해 본문")?;
        self.enter_scope();
        for (name, item_type, _, _) in &axes {
            self.declare_typed_name(name, item_type.as_ref().unwrap_or(&TypeRef::Infer));
        }
        let body = match self.parse_loop_body() {
            Ok(body) => body,
            Err(err) => {
                self.exit_scope();
                return Err(err);
            }
        };
        self.exit_scope();
        let mood = self.consume_optional_terminator()?;
        let span = s.merge(&self.previous_span());
        if axes.len() == 1 {
            let (item, item_type, iterable, _) = axes.pop().expect("one axis");
            let id = self.next_id();
            if simultaneous { self.simultaneous.insert(id); }
            return Ok(Stmt::ForEach { id, span, mood, item, item_type, iterable, body });
        }
        Ok(self.joined_axes(span, mood, axes, body))
    }

    /// Several axes are one loop over every combination. Each source is read
    /// once, left to right, before the first turn; the rightmost axis turns
    /// fastest. The sources are held under names no source text can spell, and
    /// an inner axis that stops takes the outer axes with it (the runtime looks
    /// for the same names).
    fn joined_axes(&mut self, span: Span, mood: Mood, axes: Vec<(String, Option<TypeRef>, Expr, Span)>, body: Body) -> Stmt {
        let owner = self.next_id();
        let mut held = Vec::with_capacity(axes.len());
        let mut loops = Vec::with_capacity(axes.len());
        for (index, (item, item_type, iterable, _)) in axes.into_iter().enumerate() {
            let name = format!("{}{owner}#{index}", crate::ast::JOINED_AXIS_SOURCE);
            let source_span = iterable.span;
            held.push(Stmt::Definition {
                id: self.next_id(), span: source_span, mood: Mood::Declarative,
                name: name.clone(), type_ref: TypeRef::Infer, value: iterable, reaction: None,
            });
            loops.push((item, item_type, Expr::new(self.next_id(), source_span, ExprKind::Var(name))));
        }
        // Every turn supplies every axis name afresh. An outer axis keeps its
        // item under a held name, and each turn starts by giving it back, so a
        // body that rebinds an axis name does not carry that into the next turn.
        let last = loops.len() - 1;
        let kept: Vec<String> = (0..last).map(|index| format!("{}{owner}#v{index}", crate::ast::JOINED_AXIS_SOURCE)).collect();
        let mut inner = body;
        let mut restores = Vec::with_capacity(last);
        for (index, (item, _, _)) in loops.iter().take(last).enumerate() {
            let target = Expr::new(self.next_id(), span, ExprKind::Var(item.clone()));
            let value = Expr::new(self.next_id(), span, ExprKind::Var(kept[index].clone()));
            restores.push(Stmt::Mutate {
                id: self.next_id(), span, mood: Mood::Declarative, target, value,
                deferred: false, deferred_span: None, keep_on_failure: None, right_arrow: false,
            });
        }
        restores.append(&mut inner.stmts);
        inner.stmts = restores;
        let mut nested = None;
        for (index, (item, item_type, iterable)) in loops.into_iter().enumerate().rev() {
            if let Some(statement) = nested.take() {
                let value = Expr::new(self.next_id(), span, ExprKind::Var(item.clone()));
                let keep = Stmt::Definition {
                    id: self.next_id(), span, mood: Mood::Declarative,
                    name: kept[index].clone(), type_ref: TypeRef::Infer, value, reaction: None,
                };
                inner = Body { id: self.next_id(), span, stmts: vec![keep, statement] };
            }
            nested = Some(Stmt::ForEach {
                id: self.next_id(), span, mood: Mood::Declarative, item, item_type, iterable,
                body: std::mem::replace(&mut inner, Body { id: 0, span, stmts: Vec::new() }),
            });
        }
        held.push(nested.expect("at least two axes"));
        let truth = Expr::new(self.next_id(), span, ExprKind::Literal(Literal::Bool(true)));
        let stmt = Stmt::Expr { id: self.next_id(), span, mood: Mood::Declarative, expr: truth };
        let condition_body = Body { id: self.next_id(), span, stmts: vec![stmt] };
        let thunk = Expr::new(self.next_id(), span, ExprKind::Thunk(condition_body));
        let condition = Expr::new(self.next_id(), span, ExprKind::Eval { thunk: Box::new(thunk), mode: ThunkEvalMode::Bool });
        Stmt::If {
            id: owner, span, mood, condition,
            then_body: Body { id: self.next_id(), span, stmts: held },
            else_body: None, else_is_chain: false,
        }
    }

    // An explicit foreach head owns the final `에 대해` boundary. After
    // parenthesized call arguments a registered callable can carry that
    // grammatical particle; the neutral lexer no longer guesses its end.
    // Preserve a declared complete callable name and the explicit `~에` form.
    fn split_foreach_call_relation(&mut self) {
        let mut depth = 0usize;
        for index in self.pos..self.tokens.len() {
            match self.tokens[index].kind {
                TokenKind::LParen | TokenKind::LBracket => depth += 1,
                TokenKind::RParen | TokenKind::RBracket => depth = depth.saturating_sub(1),
                TokenKind::KwDaehae if depth == 0 => {
                    if index < self.pos + 2 || !matches!(self.tokens[index - 2].kind, TokenKind::RParen)
                        || !matches!(self.tokens.get(index + 1).map(|token| &token.kind), Some(TokenKind::Colon | TokenKind::LBrace))
                    { return; }
                    let token = self.tokens[index - 1].clone();
                    let TokenKind::Ident(name) = &token.kind else { return; };
                    let Some(base) = name.strip_suffix('에').filter(|base| !base.is_empty()) else { return; };
                    if !token.raw.ends_with('에') { return; }
                    let known = |name: &str| {
                        self.registered_forms.contains_key(name) || self.registered_form_candidates.contains_key(name)
                            || minimal_stdlib_sigs().iter().any(|sig| sig.name == crate::stdlib::canonicalize_stdlib_alias(name))
                    };
                    if !known(base) || known(name) || self.pattern_name_is_bound(name) { return; }
                    let boundary = token.span.end - '에'.len_utf8();
                    let mut callable = token.clone();
                    callable.kind = TokenKind::Ident(base.into());
                    callable.raw.truncate(token.raw.len() - '에'.len_utf8());
                    callable.span.end = boundary;
                    self.tokens[index - 1] = callable;
                    // The relation is consumed by this foreach grammar; the
                    // remaining `대해` is the explicit boundary token.
                    return;
                }
                TokenKind::LBrace | TokenKind::RBrace | TokenKind::Eof if depth == 0 => return,
                _ => {}
            }
        }
    }

    pub(super) fn is_attached_natural_foreach_head(&self) -> bool {
        if !matches!(&self.current().kind, TokenKind::Ident(name)
            if name.strip_suffix("마다").is_some_and(|base| !base.is_empty()))
            || !self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LBrace))
        { return false; }
        // A declaration with explicit alternate forms still owns its entire
        // name when the matching brace is followed by the declaration colon.
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos + 1) {
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        return !self.tokens.get(index + 1).is_some_and(|next| matches!(next.kind, TokenKind::Colon));
                    }
                }
                TokenKind::Eof => break,
                _ => {}
            }
        }
        true
    }

    // The short iteration head has a fixed grammar marker before its body.
    // Keep the lexer neutral and identify that marker here, after definition
    // heads have already been considered.
    fn split_natural_foreach_head(&mut self) {
        let mut index = self.pos;
        loop {
            let Some(token) = self.tokens.get(index) else { return; };
            if !matches!(token.kind, TokenKind::Ident(_) | TokenKind::Josa(_)) { return; }
            if self.tokens.get(index + 1).is_some_and(|next| matches!(next.kind, TokenKind::LBrace)) {
                let Some(base) = token.raw.strip_suffix("마다").filter(|base| !base.is_empty()) else { return; };
                let boundary = token.span.start + base.len();
                // The base names a value. An alias spelling of it stays a name.
                let name = base;
                if self.source_epoch == SourceEpoch::V25 && index == self.pos
                    && !self.pattern_name_is_bound(name)
                { return; }
                let suffix = Token { kind: TokenKind::Josa("마다".into()), raw: "마다".into(),
                    span: crate::lexer::Span::new(boundary, token.span.end) };
                let value = Token { kind: TokenKind::Ident(name.into()), raw: name.into(),
                    span: crate::lexer::Span::new(token.span.start, boundary) };
                self.tokens[index] = value;
                self.tokens.insert(index + 1, suffix);
                return;
            }
            if !self.tokens.get(index + 1..index + 3).is_some_and(|tail|
                matches!(tail[0].kind, TokenKind::Dot) && token.span.end == tail[0].span.start
                    && tail[0].span.end == tail[1].span.start) { return; }
            index += 2;
        }
    }

    pub(super) fn is_natural_foreach_start(&mut self) -> bool {
        self.split_natural_foreach_head();
        let saved_pos = self.pos;
        let saved_nid = self.nid;
        // This look ahead may read the loop body as a value block. The real
        // parse that follows decides where `멈추기` and `건너뛰기` belong.
        let probing = std::mem::replace(&mut self.probing_loop_head, true);
        let parsed = self.parse_expr();
        self.probing_loop_head = probing;
        let is_mada = parsed.is_ok()
            && Self::token_text_is(&self.current().kind, "마다")
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|token| matches!(token.kind, TokenKind::LBrace));
        self.pos = saved_pos;
        self.nid = saved_nid;
        is_mada
    }

    pub(super) fn parse_natural_foreach_stmt(&mut self) -> Result<Stmt, ParseError> {
        let start = self.current_span();
        // The name before `마다` also looks ahead into the loop body.
        let probing = std::mem::replace(&mut self.probing_loop_head, true);
        let iterable = self.parse_expr();
        self.probing_loop_head = probing;
        let iterable = iterable?;
        if !Self::token_text_is(&self.current().kind, "마다") {
            return Err(self.error("마다"));
        }
        self.advance();
        if self.check(&TokenKind::Colon) {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_NATURAL_FOREACH_COLON_FORBIDDEN: `대상마다` 뒤에는 ':' 없이 바로 '{'를 사용하세요".to_string(),
            });
        }
        if !self.check(&TokenKind::LBrace) {
            return Err(self.error("짧은 `마다` 본문"));
        }
        let item = match &iterable.kind {
            ExprKind::Var(name) => name.clone(),
            ExprKind::FieldAccess { field, .. } => field.clone(),
            _ => {
                return Err(ParseError {
                    span: iterable.span,
                    message: "E_NATURAL_FOREACH_BINDER_NAME_REQUIRED: 짧은 `마다`의 대상은 binder 이름을 보존할 수 있는 direct path여야 합니다".to_string(),
                })
            }
        };
        let item_type = self.natural_iterable_item_type(&iterable);
        self.enter_scope();
        self.declare_typed_name(&item, &item_type);
        let body = match self.parse_loop_body() {
            Ok(body) => body,
            Err(err) => {
                self.exit_scope();
                return Err(err);
            }
        };
        self.exit_scope();
        let mood = self.consume_optional_terminator()?;
        let id = self.next_id();
        self.natural_foreach_ids.insert(id);
        Ok(Stmt::ForEach {
            id,
            span: start.merge(&self.previous_span()),
            mood,
            item,
            item_type: Some(item_type),
            iterable,
            body,
        })
    }

    pub(super) fn natural_iterable_item_type(&self, iterable: &Expr) -> TypeRef {
        let container = match &iterable.kind {
            ExprKind::Var(name) => self.declared_type(name),
            _ => None,
        };
        match container {
            Some(TypeRef::Applied { name, args })
                if matches!(name.as_str(), "차림" | "모음") && args.len() == 1 =>
            {
                args[0].clone()
            }
            Some(TypeRef::Named(name)) if matches!(name.as_str(), "차림" | "모음" | "짝맞춤") => {
                TypeRef::Infer
            }
            Some(TypeRef::Infer) | None => TypeRef::Infer,
            Some(other) => other,
        }
    }

    pub(super) fn parse_quantifier_stmt(&mut self) -> Result<Stmt, ParseError> {
        let s = self.current_span();
        let variable = self.expect_ident("양화 변수")?.name().to_owned();
        let token = self.advance();
        let subject = match &token.kind {
            TokenKind::Josa(name) => name.as_str(),
            _ => "",
        };
        if subject != "이" && subject != "가" {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: "양화 머릿말은 '<변수> 이/가 <영역> ...' 형태여야 합니다".to_string(),
            });
        }
        let domain = self.parse_type_ref()?;
        let kind = self.parse_quantifier_kind()?;
        self.expect_colon_or_lbrace("양화 본문")?;
        self.enter_scope();
        self.declare_name(&variable);
        let body = match self.parse_body_with_chaebi_restriction() {
            Ok(body) => body,
            Err(err) => {
                self.exit_scope();
                return Err(err);
            }
        };
        self.exit_scope();
        self.validate_quantifier_body(&body, s.merge(&self.previous_span()))?;
        let mood = self.consume_optional_terminator()?;
        Ok(Stmt::Quantifier {
            id: self.next_id(),
            span: s.merge(&self.previous_span()),
            mood,
            kind,
            variable,
            domain,
            body,
        })
    }

    pub(super) fn parse_quantifier_kind(&mut self) -> Result<QuantifierKind, ParseError> {
        if Self::token_text_is(&self.current().kind, "낱낱에") {
            self.advance();
            self.expect(&TokenKind::KwDaehae, "대해")?;
            return Ok(QuantifierKind::ForAll);
        }
        if matches!(&self.current().kind, TokenKind::Ident(name) if name == "낱낱") {
            self.advance();
            let token = self.advance();
            if !matches!(token.kind, TokenKind::Josa(ref name) if name == "에") {
                return Err(ParseError {
                    span: self.to_ast_span(token.span),
                    message: "전칭 양화는 '낱낱에 대해' 형태여야 합니다".to_string(),
                });
            }
            self.expect(&TokenKind::KwDaehae, "대해")?;
            return Ok(QuantifierKind::ForAll);
        }
        if matches!(&self.current().kind, TokenKind::Ident(name) if name == "중") {
            self.advance();
            if matches!(&self.current().kind, TokenKind::Ident(name) if name == "딱") {
                self.advance();
                if Self::token_text_is(&self.current().kind, "하나가") {
                    self.advance();
                    return Ok(QuantifierKind::ExistsUnique);
                }
                let one = self.expect_ident("하나")?;
                if one.raw != "하나" {
                    return Err(ParseError {
                        span: self.to_ast_span(one.span),
                        message: "유일 양화는 '중 딱 하나가' 형태여야 합니다".to_string(),
                    });
                }
                let subject = self.advance();
                if !matches!(subject.kind, TokenKind::Josa(ref name) if name == "가") {
                    return Err(ParseError {
                        span: self.to_ast_span(subject.span),
                        message: "유일 양화는 '중 딱 하나가' 형태여야 합니다".to_string(),
                    });
                }
                return Ok(QuantifierKind::ExistsUnique);
            }
            if Self::token_text_is(&self.current().kind, "하나가") {
                self.advance();
                return Ok(QuantifierKind::Exists);
            }
            let one = self.expect_ident("하나")?;
            if one.raw != "하나" {
                return Err(ParseError {
                    span: self.to_ast_span(one.span),
                    message: "존재 양화는 '중 하나가' 형태여야 합니다".to_string(),
                });
            }
            let subject = self.advance();
            if !matches!(subject.kind, TokenKind::Josa(ref name) if name == "가") {
                return Err(ParseError {
                    span: self.to_ast_span(subject.span),
                    message: "존재 양화는 '중 하나가' 형태여야 합니다".to_string(),
                });
            }
            return Ok(QuantifierKind::Exists);
        }
        Err(ParseError {
            span: self.current_span(),
            message: "양화 머릿말은 '낱낱에 대해' / '중 하나가' / '중 딱 하나가'만 허용됩니다"
                .to_string(),
        })
    }

}

fn concrete_empty_sequence_element(
    element: &TypeRef,
    schema_names: &HashSet<String>,
    is_sum: impl Fn(&str) -> bool,
) -> bool {
    let mut pending = vec![element];
    while let Some(kind) = pending.pop() {
        match kind {
            TypeRef::Named(name) => {
                if schema_names.contains(name) || is_sum(name) {
                    continue;
                }
                let canonical = crate::stdlib::canonicalize_type_alias(name);
                if matches!(canonical, "수" | "값" | "차림" | "모음" | "짝맞춤" | "묶음") {
                    return false;
                }
                if !crate::ordinary_callable::closed_non_callable_type(kind)
                    && !matches!(canonical,
                        "8셈수" | "보기값" | "보개시간값" | "장면요소값" | "장면값" |
                        "으뜸보개관계값" | "겹보개관계값" | "곁보개관계값" | "돋보개관계값" |
                        "보개관계값" | "보개짜임값" |
                        crate::stdlib::source_snapshot::SNAPSHOT_TYPE |
                        crate::stdlib::source_snapshot::RANGE_TYPE)
                {
                    return false;
                }
            }
            TypeRef::Applied { name, args } => {
                let canonical = crate::stdlib::canonicalize_type_alias(name);
                match (canonical, args.as_slice()) {
                    ("수", [TypeRef::Named(unit)]) if is_known_unit(unit) => {}
                    ("차림" | "모음" | "있없" | "맺음", [_])
                    | ("짝맞춤" | "맺음", [_, _]) => pending.extend(args),
                    _ => return false,
                }
            }
            TypeRef::Tuple(elements) => pending.extend(elements),
            TypeRef::Tensor { element, .. } => pending.push(element),
            TypeRef::Function { params, result } => {
                pending.extend(params);
                pending.push(result);
            }
            _ => return false,
        }
    }
    true
}
