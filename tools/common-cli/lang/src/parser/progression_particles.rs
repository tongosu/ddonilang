use super::*;

#[derive(Clone, Copy)]
struct Particle {
    first: usize,
    last: usize,
    span: Span,
}

#[derive(Default)]
struct Phrase {
    end: Option<Particle>,
    step: Option<Particle>,
    malformed: bool,
}

impl Parser {
    pub(super) fn starts_progression_particle_call(&self) -> bool {
        self.source_epoch == SourceEpoch::V25
            && self.current().raw == "부터"
            && self.progression_phrase(self.pos + 1).is_some()
    }

    pub(super) fn split_progression_start(&mut self) -> Result<(), ParseError> {
        let token = self.current();
        if self.source_epoch != SourceEpoch::V25 || !matches!(token.kind, TokenKind::Ident(_)) {
            return Ok(());
        }
        let Some(whole) = self.source.get(token.span.start..token.span.end) else {
            return Ok(());
        };
        let Some(base) = whole.strip_suffix("부터").filter(|base| !base.is_empty()) else {
            return Ok(());
        };
        if self.progression_phrase(self.pos + 1).is_none() {
            return Ok(());
        }
        if self.pattern_name_is_bound(whole) {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: format!("E_PARTICLE_NAME_AMBIGUOUS: '{whole}'의 이름·조사 결속이 유일하지 않습니다"),
            });
        }
        let boundary = token.span.start + base.len();
        let start = Token {
            kind: TokenKind::Ident(base.into()),
            raw: base.into(),
            span: crate::lexer::Span::new(token.span.start, boundary),
        };
        let particle = Token {
            kind: TokenKind::Josa("부터".into()),
            raw: "부터".into(),
            span: crate::lexer::Span::new(boundary, token.span.end),
        };
        self.tokens[self.pos] = start;
        self.tokens.insert(self.pos + 1, particle);
        Ok(())
    }

    // Find the exact tail at this grammar level before giving the particles
    // ownership. An unrelated callable with a 부터 pin keeps its usual parsing.
    fn progression_phrase(&self, start: usize) -> Option<Phrase> {
        let mut phrase = Phrase::default();
        let mut depth = 0usize;
        for index in start..self.tokens.len() {
            let token = &self.tokens[index];
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    depth += 1;
                    continue;
                }
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => {
                    depth -= 1;
                    continue;
                }
                _ if depth > 0 => continue,
                TokenKind::Dot if index > 0 && self.tokens.get(index + 1).is_some_and(
                    |next| self.tokens[index - 1].span.end == token.span.start
                        && token.span.end == next.span.start
                        && matches!(next.kind, TokenKind::Ident(_) | TokenKind::Josa(_)),
                ) => continue,
                TokenKind::Dot | TokenKind::Eof | TokenKind::Comma | TokenKind::Semicolon
                | TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace
                | TokenKind::KwBoyeojugi | TokenKind::Equals | TokenKind::Define
                | TokenKind::RelationEq | TokenKind::EqEq | TokenKind::NotEq
                | TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
                | TokenKind::And | TokenKind::Or => break,
                TokenKind::Ident(_) if token.raw == "범위짓기" => {
                    let qualified = index
                        .checked_sub(1)
                        .and_then(|i| self.tokens.get(i))
                        .is_some_and(|prev| matches!(prev.kind, TokenKind::Dot) && prev.span.end == token.span.start)
                        || self.tokens.get(index + 1..index + 3).is_some_and(|tail| {
                            matches!(tail[0].kind, TokenKind::Dot)
                                && matches!(tail[1].kind, TokenKind::Ident(_) | TokenKind::Josa(_))
                                && token.span.end == tail[0].span.start
                                && tail[0].span.end == tail[1].span.start
                        });
                    if !qualified {
                        return Some(phrase);
                    }
                }
                // Statement lookahead may already have marked this phrase.
                // Keep the recognized surface stable when it is reparsed.
                TokenKind::Ident(_) | TokenKind::Josa(_) | TokenKind::ProgressionParticle => {
                    if let Some(particle) = self.progression_particle_at(start, index, "전까지") {
                        phrase.malformed |= phrase.end.replace(particle).is_some() || phrase.step.is_some();
                    } else if let Some(particle) = self.progression_particle_at(start, index, "씩") {
                        phrase.malformed |= phrase.step.replace(particle).is_some() || phrase.end.is_none();
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn progression_particle_at(&self, first_operand: usize, last: usize, spelling: &str) -> Option<Particle> {
        let token = self.tokens.get(last)?;
        let end = token.span.end;
        let start = end.checked_sub(spelling.len())?;
        if self.source.get(start..end)? != spelling {
            return None;
        }
        // The ordinary lexer may split 전까지 as 전 + 까지, including
        // the case where 전 is attached to the end operand's identifier.
        let first = if start < token.span.start {
            let previous = last.checked_sub(1)?;
            if self.tokens[previous].span.end != token.span.start
                || start < self.tokens[previous].span.start
                || !matches!(self.tokens[previous].kind, TokenKind::Ident(_))
            {
                return None;
            }
            previous
        } else {
            last
        };
        (first >= first_operand).then_some(Particle { first, last, span: Span::new(start, end) })
    }

    fn mark_progression_particle(&mut self, particle: Particle) -> Result<(), ParseError> {
        let Particle { first, last, span } = particle;
        let initial = &self.tokens[first];
        let mut replacement = Vec::with_capacity(2);
        if initial.span.start < span.start {
            let base = &self.source[initial.span.start..span.start];
            let whole = &self.source[initial.span.start..span.end];
            if self.pattern_name_is_bound(whole)
                || (initial.raw != base && self.pattern_name_is_bound(&initial.raw))
            {
                return Err(ParseError {
                    span: Span::new(initial.span.start, span.end),
                    message: format!("E_PARTICLE_NAME_AMBIGUOUS: '{whole}'의 이름·조사 결속이 유일하지 않습니다"),
                });
            }
            replacement.push(Token {
                kind: TokenKind::Ident(base.into()),
                raw: base.into(),
                span: crate::lexer::Span::new(initial.span.start, span.start),
            });
        }
        replacement.push(Token {
            kind: TokenKind::ProgressionParticle,
            raw: self.source[span.start..span.end].into(),
            span: crate::lexer::Span::new(span.start, span.end),
        });
        self.tokens.splice(first..=last, replacement);
        Ok(())
    }

    pub(super) fn parse_progression_particle_call(&mut self, start: Expr) -> Result<Expr, ParseError> {
        if matches!(start.kind, ExprKind::Var(_)) && start.span.end == self.current().span.start {
            let whole = &self.source[start.span.start..self.current().span.end];
            if self.pattern_name_is_bound(whole) {
                return Err(ParseError {
                    span: Span::new(start.span.start, self.current().span.end),
                    message: format!("E_PARTICLE_NAME_AMBIGUOUS: '{whole}'의 이름·조사 결속이 유일하지 않습니다"),
                });
            }
        }
        let phrase = self.progression_phrase(self.pos + 1).expect("recognized progression phrase");
        let end_marker = phrase.end.filter(|_| !phrase.malformed)
            .ok_or_else(|| Self::progression_range_shape_error(start.span.merge(&self.to_ast_span(self.current().span))))?;
        if let Some(step_marker) = phrase.step {
            self.mark_progression_particle(step_marker)?;
        }
        self.mark_progression_particle(end_marker)?;
        self.advance(); // 부터
        let end = self.parse_addition()?;
        self.expect(&TokenKind::ProgressionParticle, "범위의 전까지")?;
        let mut args = vec![self.new_arg_binding(start), self.new_arg_binding(end)];
        if phrase.step.is_some() {
            let step = self.parse_addition()?;
            self.expect(&TokenKind::ProgressionParticle, "범위의 씩")?;
            args.push(self.new_arg_binding(step));
        }
        if self.current().raw != "범위짓기" {
            return Err(Self::progression_range_shape_error(self.to_ast_span(self.current().span)));
        }
        let tail = self.advance();
        let name = self.to_ast_span(tail.span);
        let span = args[0].span.merge(&name);
        self.progression_range(span, args, &["시작", "끝앞", "간격"], Some(name))
    }
}
