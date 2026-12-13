use std::collections::HashMap;

use crate::{
    ast::Span,
    lexer::{Lexer, Token, TokenKind},
    ParseError,
};

/// Authored specification only. Local states use indices into this spec;
/// event, guard and action references still require program resolution.
#[derive(Debug, Clone)]
pub struct StateMachineSpec {
    states: Vec<String>,
    initial: usize,
    transitions: Vec<Transition<usize>>,
}

#[derive(Debug, Clone)]
pub struct Transition<S> {
    from: S,
    to: S,
    event: NameSite,
    payload: NameSite,
    guard: NameSite,
    action: Action,
}

#[derive(Debug, Clone)]
pub enum Action {
    None,
    Named(NameSite),
    PlanSource(String),
}

#[derive(Debug, Clone)]
pub struct NameSite {
    pub spelling: String,
    pub span: Span,
}

impl Transition<usize> {
    pub fn states(&self) -> (usize, usize) { (self.from, self.to) }
    pub fn event(&self) -> &NameSite { &self.event }
    pub fn payload(&self) -> &NameSite { &self.payload }
    pub fn guard(&self) -> &NameSite { &self.guard }
    pub fn action(&self) -> &Action { &self.action }
}

type StateReference = (String, usize);

struct SpecParser<'a> {
    raw: &'a str,
    offset: usize,
    tokens: Vec<Token>,
    pos: usize,
}

impl StateMachineSpec {
    pub(crate) fn has_structural_head(raw: &str) -> bool {
        let mut lexer = Lexer::new(raw);
        let Ok(first) = lexer.next_common_prefix_token() else { return false; };
        matches!(first.raw.as_str(), "상태" | "처음" | "전이")
            && lexer.next_common_prefix_token().is_ok_and(|next| next.kind == TokenKind::Equals)
    }

    pub(crate) fn parse(raw: &str, offset: usize) -> Result<Self, ParseError> {
        let tokens = Lexer::for_state_machine_spec(raw).tokenize().map_err(|error| ParseError {
            span: Span::new(offset + error.pos, offset + error.pos + raw[error.pos..].chars().next().map_or(0, char::len_utf8)),
            message: error.message,
        })?;
        SpecParser { raw, offset, tokens, pos: 0 }.spec()
    }

    pub fn transitions(&self) -> &[Transition<usize>] { &self.transitions }

    pub(crate) fn source_text(&self) -> String {
        let states = self.states.iter().map(|name| format!("${name}")).collect::<Vec<_>>().join(", ");
        let transitions = self.transitions.iter().map(|transition| {
            let action = match &transition.action {
                Action::None => "없음",
                Action::Named(name) => name.spelling.as_str(),
                Action::PlanSource(source) => source,
            };
            format!("(전=${}, 후=${}, 사건={}, 내용={}, 조건={}, 행동={action})",
                self.states[transition.from], self.states[transition.to],
                transition.event.spelling, transition.payload.spelling, transition.guard.spelling)
        }).collect::<Vec<_>>().join(", ");
        format!("상태머신{{ 상태=차림[{states}]. 처음=${}. 전이=차림[{transitions}]. }}", self.states[self.initial])
    }
}

impl SpecParser<'_> {
    fn current(&self) -> &Token { &self.tokens[self.pos] }

    fn error(&self, token: &Token, message: &str) -> ParseError {
        ParseError {
            span: Span::new(self.offset + token.span.start, self.offset + token.span.end),
            message: format!("E_STATE_SPEC: {message}"),
        }
    }

    fn expect(&mut self, kind: TokenKind, message: &str) -> Result<&Token, ParseError> {
        if self.current().kind != kind {
            return Err(self.error(self.current(), message));
        }
        let at = self.pos;
        self.pos += 1;
        Ok(&self.tokens[at])
    }

    fn name(&mut self) -> Result<NameSite, ParseError> {
        let token = self.current();
        if !matches!(token.kind, TokenKind::Ident(_)) {
            return Err(self.error(token, "이름이 필요합니다"));
        }
        let name = NameSite {
            spelling: self.raw[token.span.start..token.span.end].to_owned(),
            span: Span::new(self.offset + token.span.start, self.offset + token.span.end),
        };
        self.pos += 1;
        Ok(name)
    }

    fn state(&mut self) -> Result<StateReference, ParseError> {
        let at = self.pos;
        let TokenKind::BranchRole(name) = &self.current().kind else {
            return Err(self.error(self.current(), "상태는 $가 붙은 지역 갈래로 적습니다"));
        };
        let name = name.clone();
        self.pos += 1;
        Ok((name, at))
    }

    fn state_index(&self, states: &HashMap<String, usize>, reference: &StateReference) -> Result<usize, ParseError> {
        states.get(&reference.0).copied().ok_or_else(||
            self.error(&self.tokens[reference.1], "이 명세에 선언되지 않은 상태입니다"))
    }

    fn start_list(&mut self) -> Result<(), ParseError> {
        if self.current().raw != "차림" {
            return Err(self.error(self.current(), "차림[...]이 필요합니다"));
        }
        self.pos += 1;
        self.expect(TokenKind::LBracket, "차림의 [가 필요합니다")?;
        Ok(())
    }

    fn more_items(&mut self) -> Result<bool, ParseError> {
        if self.current().kind == TokenKind::RBracket {
            self.pos += 1;
            return Ok(false);
        }
        self.expect(TokenKind::Comma, "차림 항 사이에 쉼표가 필요합니다")?;
        Ok(true)
    }

    fn action(&mut self) -> Result<Action, ParseError> {
        if self.current().kind != TokenKind::LBrace {
            let name = self.name()?;
            return Ok(if name.spelling == "없음" { Action::None } else { Action::Named(name) });
        }
        let start = self.current().span.start;
        self.pos += 1;
        let mut depth = 1;
        while self.current().kind != TokenKind::Eof {
            match self.current().kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => depth -= 1,
                _ => {}
            }
            let end = self.current().span.end;
            self.pos += 1;
            if depth == 0 {
                return Ok(Action::PlanSource(self.raw[start..end].to_owned()));
            }
        }
        Err(self.error(self.current(), "행동의 일묶음 중괄호가 닫히지 않았습니다"))
    }

    fn transition(&mut self) -> Result<Transition<StateReference>, ParseError> {
        self.expect(TokenKind::LParen, "전이는 괄호로 묶습니다")?;
        let (mut from, mut to, mut event, mut payload, mut guard, mut action)
            = (None, None, None, None, None, None);
        loop {
            let at = self.pos;
            let field = self.name()?;
            self.expect(TokenKind::Equals, "전이 필드의 =가 필요합니다")?;
            match field.spelling.as_str() {
                "전" if from.is_none() => from = Some(self.state()?),
                "후" if to.is_none() => to = Some(self.state()?),
                "사건" if event.is_none() => event = Some(self.name()?),
                "내용" if payload.is_none() => payload = Some(self.name()?),
                "조건" if guard.is_none() => guard = Some(self.name()?),
                "행동" if action.is_none() => action = Some(self.action()?),
                _ => return Err(self.error(&self.tokens[at], "알 수 없거나 중복된 전이 필드입니다")),
            }
            if self.current().kind == TokenKind::RParen { break; }
            self.expect(TokenKind::Comma, "전이 필드 사이에 쉼표가 필요합니다")?;
        }
        let (Some(from), Some(to), Some(event), Some(payload), Some(guard), Some(action))
            = (from, to, event, payload, guard, action)
        else {
            return Err(self.error(self.current(), "전·후·사건·내용·조건·행동을 모두 적습니다"));
        };
        self.pos += 1;
        Ok(Transition { from, to, event, payload, guard, action })
    }

    fn states(&mut self) -> Result<Vec<String>, ParseError> {
        self.start_list()?;
        let mut states = Vec::new();
        let mut names = std::collections::HashSet::new();
        loop {
            let (name, at) = self.state()?;
            if !names.insert(name.clone()) {
                return Err(self.error(&self.tokens[at], "같은 상태를 두 번 선언했습니다"));
            }
            states.push(name);
            if !self.more_items()? { return Ok(states); }
        }
    }

    fn transitions(&mut self) -> Result<Vec<Transition<StateReference>>, ParseError> {
        self.start_list()?;
        let mut transitions = Vec::new();
        if self.current().kind == TokenKind::RBracket {
            self.pos += 1;
            return Ok(transitions);
        }
        loop {
            transitions.push(self.transition()?);
            if !self.more_items()? { return Ok(transitions); }
        }
    }

    fn spec(mut self) -> Result<StateMachineSpec, ParseError> {
        let (mut states, mut initial, mut transitions) = (None, None, None);
        while self.current().kind != TokenKind::Eof {
            let at = self.pos;
            let field = self.name()?;
            self.expect(TokenKind::Equals, "명세 필드의 =가 필요합니다")?;
            match field.spelling.as_str() {
                "상태" if states.is_none() => states = Some(self.states()?),
                "처음" if initial.is_none() => initial = Some(self.state()?),
                "전이" if transitions.is_none() => transitions = Some(self.transitions()?),
                _ => return Err(self.error(&self.tokens[at], "알 수 없거나 중복된 명세 필드입니다")),
            }
            self.expect(TokenKind::Dot, "명세 필드의 마침표가 필요합니다")?;
        }
        let (Some(states), Some(initial), Some(transitions)) = (states, initial, transitions) else {
            return Err(self.error(self.current(), "상태·처음·전이를 모두 적습니다"));
        };
        let names = states.iter().cloned().enumerate().map(|(index, name)| (name, index)).collect();
        let initial = self.state_index(&names, &initial)?;
        let transitions = transitions.into_iter().map(|transition| Ok(Transition {
            from: self.state_index(&names, &transition.from)?,
            to: self.state_index(&names, &transition.to)?,
            event: transition.event,
            payload: transition.payload,
            guard: transition.guard,
            action: transition.action,
        })).collect::<Result<_, ParseError>>()?;
        Ok(StateMachineSpec { states, initial, transitions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ast::{ExprKind, Stmt}, parse_v25};

    fn parsed(source: &str) -> StateMachineSpec {
        let program = parse_v25(source, "명세.ddn").unwrap();
        let [Stmt::Mutate { value, .. }] = program.root_stmts.as_slice() else {
            panic!("expected one assignment");
        };
        let ExprKind::StateMachineSpec(spec) = &value.kind else {
            panic!("expected a structural specification");
        };
        spec.clone()
    }

    #[test]
    fn rd448_spec_resolves_local_states_and_keeps_event_action_order() {
        let source = "기계 <- 상태머신{ 전이=차림[(전=$닫힘, 후=$열림, 사건=문열림, 내용=자료, 조건=가능한가, 행동=없음)]. 처음=$닫힘. 상태=차림[$닫힘, $열림]. }.";
        let spec = parsed(source);
        assert_eq!(spec.initial,0);
        let [transition] = spec.transitions.as_slice() else { panic!("one transition expected"); };
        assert_eq!((transition.from,transition.to),(0,1));
        assert_eq!(transition.event.spelling,"문열림");
        assert_eq!(transition.payload.spelling,"자료");
        assert!(matches!(transition.action,Action::None));
        let canon = spec.source_text();
        assert_eq!(canon,parsed(&format!("기계 <- {canon}.")).source_text());
    }

    #[test]
    fn rd448_spec_reports_the_offending_utf8_state() {
        let source = "기계 <- 상태머신{ 상태=차림[$닫힘, $열림]. 처음=$누락. 전이=차림[]. }.";
        let err = parse_v25(source, "명세.ddn").unwrap_err();
        assert!(err.message.contains("선언되지 않은 상태"));
        assert_eq!(&source[err.span.start..err.span.end],"$누락");
    }

    #[test]
    fn rd448_spec_keeps_braces_inside_a_quoted_plan_and_dollar_suffix() {
        let source = r#"기계 <- 상태머신{
  // } is inside a comment
  상태=차림[$닫히면, $열림]. 처음=$닫히면.
  전이=차림[(전=$닫히면, 후=$열림, 사건=문열림, 내용=자료, 조건=가능한가, 행동={ "}" 보여주기. })].
}."#;
        let spec = parsed(source);
        assert_eq!(spec.states[0],"닫히면");
        assert!(matches!(&spec.transitions[0].action,Action::PlanSource(text) if text=="{ \"}\" 보여주기. }"));
    }
}
