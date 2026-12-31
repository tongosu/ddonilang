//! Rejections a first-time author meets, said in terms of what they wrote.
//! Every hint starts from an error the parser has already raised, so no hint
//! can reject a source that parses.
use super::*;

impl Parser {
    pub(super) fn beginner_hint(&self, error: ParseError) -> ParseError {
        if self.source_epoch != SourceEpoch::V25 {
            return error;
        }
        let index = self.tokens.partition_point(|token| token.span.end <= error.span.start);
        let Some(token) = self.tokens.get(index) else {
            return self.trailing_expression_hint(error, index);
        };
        // A closer where the sentence should end was never opened. A period
        // would not help, so name the missing opener instead. The marks are the
        // same in every source language.
        let unopened = match token.kind {
            TokenKind::RParen => Some(("(", ")")),
            TokenKind::RBracket => Some(("[", "]")),
            _ => None,
        };
        if let Some((open, close)) = unopened.filter(|_| error.message == "문장 종결") {
            return ParseError { span: error.span, message: Self::unopened_hint(open, close) };
        }
        if self.j1_executable_type_roles {
            return error;
        }
        if token.kind == TokenKind::Eof {
            return self.trailing_expression_hint(error, index);
        }
        if error.message == "문장 종결" && token.raw == "보여주기이" {
            return ParseError { span: error.span, message: "이 자리에는 `보여주기`를 쓰세요. 끝의 ‘이’를 빼세요.".to_string() };
        }
        if error.message == "문장 종결" && token.kind == TokenKind::LBrace
            && index.checked_sub(1).is_some_and(|i| self.tokens[i].kind == TokenKind::RParen)
        {
            return ParseError { span: error.span, message: "조건 뒤에 `이면`이 필요한지 확인하세요. 예: `(값 > 0)이면 { 값 보여주기. }.`".to_string() };
        }
        let before = |count: usize| index.checked_sub(count).map(|at| &self.tokens[at]);
        if token.kind == TokenKind::Equals
            && (error.message == ")" || error.message.contains("여기의 `=`를 `==`로 바꾸세요")) {
            if let Some(error) = self.reversed_condition_operator(index) {
                return error;
            }
        }
        let message = match error.message.as_str() {
            "명시 꼴바꿈" if before(1).is_some_and(|token| token.kind == TokenKind::LBrace)
                && before(2).is_some_and(|token| token.raw == "도움말") => Some(crate::help_block::PLACE.to_string()),
            ")" if token.kind == TokenKind::Equals => Some(Self::equality_hint()),
            ")" if matches!(before(2).map(|token| &token.kind), Some(TokenKind::LParen)) => {
                // `(합계 차림[1, 2])`: a standard callable written before its value.
                before(1).filter(|name| self.known_callable(name)).and_then(|name| {
                    let end = self.group_end(index)?;
                    Some(self.callable_last_hint(Some((name, index, end))))
                })
            }
            NAME_FIRST_CALL_ERROR => {
                let end = self.group_end(index + 1);
                let call = before(1).filter(|name| self.known_callable(name)).zip(end)
                    .map(|(name, end)| (name, index, end + 1));
                Some(self.callable_last_hint(call))
            }
            "호출가능 매개변수" if matches!(before(1).map(|token| &token.kind), Some(TokenKind::LParen)) => {
                self.group_end(index).filter(|&end| {
                    // `이름(받는자리:씨 --> 씨) := …` stays a definition being written.
                    !self.tokens[index..end].iter().any(|token| token.kind == TokenKind::TypeArrow)
                        && !self.tokens.get(end + 1).is_some_and(|next|
                            matches!(next.kind, TokenKind::Define | TokenKind::Colon | TokenKind::Equals))
                }).map(|end| {
                    let call = before(2).filter(|name| self.known_callable(name))
                        .map(|name| (name, index - 1, end + 1));
                    self.callable_last_hint(call)
                })
            }
            "표현식" if matches!(before(1).map(|token| &token.kind), Some(TokenKind::KwBoyeojugi))
                && before(2).map_or(true, |token| matches!(token.kind,
                    TokenKind::Dot | TokenKind::LBrace | TokenKind::RBrace)) => Some(self.show_last_hint(index)),
            text if text.starts_with("E_PACK_MIXED_SHAPE: 위치형 값꾸러미") => self.label_hint(index),
            _ => None,
        };
        match message {
            Some(message) => ParseError { span: error.span, message },
            None => error,
        }
    }

    fn trailing_expression_hint(&self, error: ParseError, index: usize) -> ParseError {
        if self.j1_executable_type_roles || error.message != "표현식" {
            return error;
        }
        let tokens = &self.tokens[..index];
        let tokens = match tokens.last() {
            Some(t) if t.kind == TokenKind::Eof => &tokens[..tokens.len()-1],
            _ => tokens,
        };
        let Some(dot) = tokens.last().filter(|t| t.kind == TokenKind::Dot) else { return error };
        let previous = tokens.iter().rev().nth(1);
        if previous.is_some_and(|t| matches!(t.kind, TokenKind::Define | TokenKind::Plus)) {
            return ParseError { span: self.to_ast_span(dot.span), message: "마침표 앞에 값이나 계산식을 적으세요.".to_string() };
        }
        let mut opens = Vec::new();
        for token in tokens {
            match token.kind {
                TokenKind::LBrace => opens.push(token),
                TokenKind::RBrace => { opens.pop(); }
                _ => {}
            }
        }
        if let Some(open) = opens.last() {
            return ParseError { span: self.to_ast_span(open.span), message: "이 중괄호를 닫는 `}`가 빠졌는지 확인하세요.".to_string() };
        }
        error
    }

    pub(super) fn equality_hint() -> String {
        "같은지 물을 때는 `=`가 아니라 `==`를 씁니다. 여기의 `=`를 `==`로 바꾸세요".to_string()
    }

    fn unopened_hint(open: &str, close: &str) -> String {
        format!("문장 종결: 짝이 없는 `{close}`가 있습니다. 앞에 `{open}`가 빠졌는지 보세요")
    }

    fn standard_callable(token: &Token) -> bool {
        let name = crate::stdlib::canonicalize_stdlib_alias(&token.raw);
        matches!(token.kind, TokenKind::Ident(_))
            && crate::stdlib::minimal_stdlib_sigs().iter().any(|sig| sig.name == name)
    }

    /// `Some(true)` for a 움직씨 that this source defines, `Some(false)` for a 셈씨.
    fn authored_action(&self, name: &Token) -> Option<bool> {
        if !matches!(name.kind, TokenKind::Ident(_)) { return None; }
        self.tokens.iter().enumerate().filter(|(_, token)| token.raw == name.raw).find_map(|(at, _)| {
            match self.tokens.get(at + 1)?.kind {
                TokenKind::Colon => {
                    let define = self.tokens[at + 2..].iter().take(40)
                        .take_while(|token| !matches!(token.kind, TokenKind::Dot | TokenKind::LBrace | TokenKind::Eof))
                        .position(|token| token.kind == TokenKind::Define)?;
                    match self.tokens[at + 1 + define].raw.as_str() {
                        "셈씨" => Some(false),
                        "움직씨" => Some(true),
                        _ => None,
                    }
                }
                TokenKind::LParen => {
                    let end = self.group_end(at + 2)?;
                    (self.tokens[at + 2..end].iter().any(|token| token.kind == TokenKind::TypeArrow)
                        && self.tokens.get(end + 1).is_some_and(|token| token.kind == TokenKind::Define))
                        .then_some(false)
                }
                _ => None,
            }
        })
    }

    fn known_callable(&self, name: &Token) -> bool {
        Self::standard_callable(name) || self.authored_action(name).is_some()
    }

    /// The token that closes the group whose contents start at `start`.
    fn group_end(&self, start: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(start) {
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen if depth == 0 => return Some(index),
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth = depth.checked_sub(1)?,
                TokenKind::Eof => return None,
                _ => {}
            }
        }
        None
    }

    /// Authored text of tokens `start..end`, when it is short enough to repeat.
    fn authored(&self, start: usize, end: usize) -> Option<&str> {
        let last = self.tokens.get(end.checked_sub(1)?)?;
        self.source.get(self.tokens.get(start)?.span.start..last.span.end)
            .filter(|text| !text.is_empty() && !text.contains(['\n', '`']) && text.chars().count() <= 40)
    }

    /// Tokens `start..end` with one pair of parentheses around the whole of them.
    fn grouped(&self, start: usize, end: usize) -> Option<String> {
        let text = self.authored(start, end)?;
        let whole = self.tokens[start].kind == TokenKind::LParen && self.group_end(start + 1) == Some(end - 1);
        Some(if whole { text.to_string() } else { format!("({text})") })
    }

    fn callable_last_hint(&self, call: Option<(&Token, usize, usize)>) -> String {
        let example = call
            .and_then(|(name, start, end)| {
                let values = self.grouped(start, end)?;
                // An action is a sentence of its own, not a value inside another one.
                Some(if self.authored_action(name) == Some(true) { format!("{values} {}.", name.raw) }
                    else { format!("({values} {})", name.raw) })
            })
            .unwrap_or_else(|| "((0 - 3) 절댓값) 보여주기.".to_string());
        format!("넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요. 예: `{example}`")
    }

    /// `보여주기 값.`, with `index` on the token after `보여주기`.
    fn show_last_hint(&self, index: usize) -> String {
        if self.tokens.get(index).is_some_and(|token| matches!(token.kind, TokenKind::Define)) {
            return "`보여주기`는 값을 보이는 말입니다. 다른 이름을 쓰세요. 예: `값 := 1. 값 보여주기.`".to_string();
        }
        let mut end = index;
        while let Some(token) = self.tokens.get(end) {
            let field = self.tokens.get(end + 1).is_some_and(|next|
                matches!(next.kind, TokenKind::Ident(_)) && next.span.start == token.span.end);
            match token.kind {
                TokenKind::Dot if !field => break,
                TokenKind::RBrace | TokenKind::Eof => break,
                _ => end += 1,
            }
        }
        if end == index {
            return "무엇을 보일지 없습니다. 보일 값을 앞에 적으세요. 예: `(5) 보여주기.`".to_string();
        }
        let value = self.grouped(index, end).unwrap_or_else(|| "(5)".to_string());
        format!("보일 값을 `보여주기` 앞에 적으세요. 예: `{value} 보여주기.`")
    }

    /// `(물 = 1)` where labels are not read, with `index` just past its `)`.
    fn label_hint(&self, index: usize) -> Option<String> {
        let close = index.checked_sub(1)?;
        let open = (0..close).rev().find(|&at| self.tokens[at].kind == TokenKind::LParen
            && self.group_end(at + 1) == Some(close))?;
        let name = &self.tokens[open + 1];
        if !matches!(name.kind, TokenKind::Ident(_)) || self.tokens[open + 2].kind != TokenKind::Equals {
            return None;
        }
        let mut depth = 0usize;
        let several = self.tokens[open + 1..close].iter().any(|token| {
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && token.kind == TokenKind::Comma
        });
        let made = self.tokens[..open].windows(2).any(|pair| pair[0].raw == name.raw
            && matches!(pair[1].kind, TokenKind::Define | TokenKind::Arrow | TokenKind::Colon));
        let value = self.authored(open + 3, close);
        Some(match value {
            Some(value) if made && !several => format!(
                "E_PACK_MIXED_SHAPE: `({0} = {value})`은 `{0}`이라는 이름표에 값을 넣는 꼴인데, 여기는 이름표를 받지 않습니다. 같은지 물으려면 `({0} == {value})`로 적으세요",
                name.raw),
            _ => format!(
                "E_PACK_MIXED_SHAPE: 여기는 이름표를 받지 않습니다. 묶음을 만들려면 `=` 대신 `:`를 써서 `({}: 3)`처럼 적으세요",
                name.raw),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::parse_v25;

    #[test]
    fn first_mistakes_are_answered_with_what_was_written() {
        for (source, expected) in [
            ("(5 = 5) 보여주기.", "`=`를 `==`로 바꾸세요"),
            ("물 := 1. (물 + 1 = 2) 보여주기.", "`=`를 `==`로 바꾸세요"),
            ("물 := 1. (물 + 1 = 2)이면 { 1 보여주기. }.", "`=`를 `==`로 바꾸세요"),
            ("물 := 1. (물 = 1) 보여주기.", "`(물 == 1)`로 적으세요"),
            ("물 := 1. ((물 = 1) 아님) 보여주기.", "`((물 == 값) 아님)`"),
            ("(값=5) 보여주기.", "`(값: 3)`처럼"),
            ("(나이=3, 이름=\"여우\") 보여주기.", "`(나이: 3)`처럼"),
            ("보여주기 (5).", "예: `(5) 보여주기.`"),
            ("물 := 1. 보여주기 물 + 1.", "예: `(물 + 1) 보여주기.`"),
            ("보여주기 (1) + (2).", "예: `((1) + (2)) 보여주기.`"),
            ("(매마디)마다 { 보여주기 1. }.", "예: `(1) 보여주기.`"),
            ("보여주기.", "무엇을 보일지 없습니다"),
            ("절댓값 (3) 보여주기.", "예: `((3) 절댓값)`"),
            ("(길이(\"가나다\")) 보여주기.", "예: `((\"가나다\") 길이)`"),
            ("(합계 차림[1, 2]) 보여주기.", "예: `((차림[1, 2]) 합계)`"),
            ("print(\"안녕\").", "예: `((0 - 3) 절댓값) 보여주기.`"),
        ] {
            let message = parse_v25(source, "first.ddn").err().unwrap_or_else(|| panic!("accepted: {source}")).message;
            assert!(message.contains(expected), "{source}\n{message}");
        }
    }

    #[test]
    fn a_callable_of_this_source_is_recommended_with_what_was_written() {
        let head = "(ㄱ:바른수, ㄴ:바른수) 더함:바른수:셈씨 := { 더함 <- ㄱ + ㄴ. }.\n\
            (누구:글) 인사:움직씨 := { 누구 보여주기. }.\n() 올:움직씨 := { \"올\" 보여주기. }.\n\
            한줄 (ㄱ:바른수 --> 바른수) := ㄱ + 1.\n(ㄱ:바른수) 배:바른수:셈씨 := { 배 <- ㄱ * 2. }.\n";
        for (source, form, fixed) in [
            ("(더함(3, 4)) 보여주기.", "예: `((3, 4) 더함)`", "((3, 4) 더함) 보여주기."),
            ("ㅅ := 더함(3, 4).", "예: `((3, 4) 더함)`", "ㅅ := ((3, 4) 더함)."),
            ("(더함(ㄱ=3, ㄴ=4)) 보여주기.", "예: `((ㄱ=3, ㄴ=4) 더함)`", "((ㄱ=3, ㄴ=4) 더함) 보여주기."),
            ("(배(3) + 1) 보여주기.", "예: `((3) 배)`", "(((3) 배) + 1) 보여주기."),
            ("(한줄(3)) 보여주기.", "예: `((3) 한줄)`", "((3) 한줄) 보여주기."),
            ("인사(\"보람\").", "예: `(\"보람\") 인사.`", "(\"보람\") 인사."),
            ("(매마디)마다 { 인사(\"보람\"). }.", "예: `(\"보람\") 인사.`", "(매마디)마다 { (\"보람\") 인사. }."),
            ("올().", "예: `() 올.`", "() 올."),
        ] {
            let error = parse_v25(&format!("{head}{source}"), "own.ddn").unwrap_err();
            assert!(error.message.contains(form), "{source}\n{}", error.message);
            parse_v25(&format!("{head}{fixed}"), "own.ddn").unwrap_or_else(|error| panic!("{fixed}\n{}", error.message));
        }
        let error = parse_v25(&format!("{head}(없는것(3)) 보여주기."), "own.ddn").unwrap_err();
        assert!(error.message.contains("((0 - 3) 절댓값)"), "{}", error.message);
    }

    #[test]
    fn reversed_comparisons_point_to_both_marks() {
        for source in [
            "(주문 => 8)이면 { 1 보여주기. }.",
            "(주문 =< 8)이면 { 1 보여주기. }.",
            "(주문 + 1 => 8)이면 { 1 보여주기. }.",
            "(줄[1] => 8)이면 { 1 보여주기. }.",
            "(주문 > 1 그리고 주문 => 8)이면 { 1 보여주기. }.",
            "(8 => 주문)이면 { 1 보여주기. }.",
            "(주문 => 8)이 될때 { 1 보여주기. }.",
            "{ 주문 => 9 }인 동안 { 주문 <- 0. }.",
        ] {
            let error = parse_v25(source, "compare.ddn").unwrap_err();
            let given = &source[error.span.start..error.span.end];
            let expected = if source.contains("=<") { "<=" } else { ">=" };
            assert_eq!(given, if expected == "<=" { "=<" } else { "=>" }, "{source}");
            assert!(error.message.contains(expected), "{source}: {}", error.message);
        }
        for source in ["(주문 = 8)이면 { 1 보여주기. }.", "(주문 = > 8)이면 { 1 보여주기. }."] {
            let error = parse_v25(source, "compare.ddn").unwrap_err();
            assert!(!error.message.contains("부등호를 먼저"), "{source}");
        }
    }

    #[test]
    fn a_closer_without_its_opener_does_not_ask_for_a_period() {
        for (source, open, close) in [
            ("2 + 3) 보여주기.", "(", ")"),
            ("물 := 1.\n물 + 1) 보여주기.", "(", ")"),
            ("물 := 1 + 2).", "(", ")"),
            ("(매마디)마다 { 2 + 3) 보여주기. }.", "(", ")"),
            ("물 := 1].", "[", "]"),
        ] {
            let error = parse_v25(source, "closer.ddn").err().unwrap_or_else(|| panic!("accepted: {source}"));
            assert_eq!(error.message, format!("문장 종결: 짝이 없는 `{close}`가 있습니다. 앞에 `{open}`가 빠졌는지 보세요"), "{source}");
            assert_eq!(&source[error.span.start..error.span.end], close, "{source}");
        }
        for source in ["(2 + 3) 보여주기", "물 := 3\n물 보여주기."] {
            let error = parse_v25(source, "period.ddn").unwrap_err();
            assert_eq!(error.message, crate::parser::MISSING_STMT_PERIOD_MESSAGE, "{source}");
        }
        assert_eq!(parse_v25("물 3.", "other.ddn").unwrap_err().message, "문장 종결");
    }

    #[test]
    fn message_points_to_the_source_instead_of_a_blank_line() {
        for (source, target, hint) in [
            ("값 := .\n", ".", "마침표 앞에"),
            ("값 := 2 + .\n", ".", "마침표 앞에"),
            ("값 := 3.\n값 보여주기이.\n", "보여주기이", "끝의 ‘이’"),
            ("값 := 3.\n(값 > 0)이면 { 값 보여주기.\n", "{", "중괄호"),
            ("값 := 3.\n(값 > 0) { 값 보여주기. }.\n", "{", "이면"),
        ] {
            let err = parse_v25(source, "guide.ddn").unwrap_err();
            assert_eq!(&source[err.span.start..err.span.end], target);
            assert!(err.message.contains(hint), "{}", err.message);
        }
        let first = parse_v25("값 = 5.", "guide.ddn").unwrap_err();
        assert!(first.message.contains(":="));
    }

    #[test]
    fn unrelated_mistakes_keep_their_own_words() {
        for (source, kept) in [
            ("(3 보여주기.", "파라미터"),
            ("물 := 1. (물 > 0 물 < 3)이면 { 1 보여주기. }.", "`그리고`로 이어"),
            ("더함(하나:바른수, 둘 --> 바른수) := 하나.", ":"),
        ] {
            let message = parse_v25(source, "kept.ddn").err().unwrap_or_else(|| panic!("accepted: {source}")).message;
            assert!(message.contains(kept) && !message.contains("예: `"), "{source}\n{message}");
        }
    }
}
