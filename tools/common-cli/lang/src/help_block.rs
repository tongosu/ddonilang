//! 셈씨와 움직씨의 정의에 붙는 `도움말 { … }`을 원문에서 뜬다.
//!
//! 도움말은 메모처럼 낱말로 쪼개지 않고 건너뛴다. 그래서 실행의 재료와 세계에
//! 들어가지 않는다. `틀린예`에는 읽을 수 없는 줄도 오므로 여기서는 괄호와
//! 따옴표의 짝만 본다. 정의에 붙었는지는 파서가 살핀다.

use crate::ast::Span;

pub(crate) const PLACE: &str = "E_HELP_PLACE: 도움말은 셈씨나 움직씨의 정의에만 붙습니다. 정의를 닫는 `}` 바로 뒤, 온점 앞에 적으세요.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpBlock {
    /// `도움말`부터 닫는 중괄호까지. 정의의 온점은 들지 않는다.
    pub span: Span,
    /// 소개 글의 따옴표까지.
    pub summary: Span,
    /// `예`의 중괄호 안쪽.
    pub examples: Option<Span>,
    /// `틀린예`의 줄마다 하나씩. 빈 줄과 메모뿐인 줄은 들지 않는다.
    pub rejected: Option<Vec<Span>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HelpError {
    pub pos: usize,
    pub message: String,
}

fn error<T>(pos: usize, message: impl Into<String>) -> Result<T, HelpError> {
    Err(HelpError { pos, message: message.into() })
}

/// 도움말을 같은 길이의 빈칸으로 비운 원문. 낱말로 읽지 않고 줄을 훑는 검사가 쓴다.
pub(crate) fn blanked(source: &str) -> std::borrow::Cow<'_, str> {
    let blocks = crate::lexer::Lexer::help_blocks(source);
    if blocks.is_empty() { return source.into(); }
    let mut text = source.to_owned();
    for block in blocks {
        let range = block.span.start..block.span.end;
        let blank: String = source[range.clone()].bytes()
            .map(|byte| if matches!(byte, b'\r' | b'\n') { byte as char } else { ' ' }).collect();
        text.replace_range(range, &blank);
    }
    text.into()
}

/// `도움말`의 첫 글자에 서 있고 블록이 이어지는가. 다른 꼴을 가진 이름
/// `도움말{으로~로}:움직씨`는 도움말이 아니다.
pub(crate) fn starts_at(source: &str, pos: usize) -> bool {
    let Some(content) = source.get(pos..)
        .and_then(|rest| rest.strip_prefix("도움말"))
        .and_then(|rest| rest.trim_start().strip_prefix('{')) else { return false; };
    !content.split_once('}').is_some_and(|(forms, after)|
        !forms.trim().is_empty()
            && forms.chars().all(|ch| ch.is_alphanumeric() || ch == '~' || ch.is_whitespace())
            && after.trim_start().starts_with(':'))
}

/// `starts_at`이 참인 자리에서 블록 하나를 읽는다.
pub(crate) fn read(source: &str, start: usize) -> Result<HelpBlock, HelpError> {
    let mut reader = Reader { source, pos: start + "도움말".len() };
    reader.skip_space();
    let open = reader.pos;
    reader.pos += 1;
    reader.skip_trivia();
    if reader.peek() != Some('"') {
        return error(reader.pos, "E_HELP_SUMMARY: 도움말의 맨 처음에는 소개 글을 하나 적습니다. 예: `도움말 { \"처음 있던 것에서 쓴 것을 뺍니다.\". }.`");
    }
    let from = reader.pos;
    reader.string()?;
    let summary = Span::new(from, reader.pos);
    reader.dot("소개 글")?;
    let mut examples = None;
    let mut rejected = None;
    let mut last: Option<(&str, usize)> = None;
    loop {
        reader.skip_trivia();
        let at = reader.pos;
        match reader.peek() {
            None => return reader.unclosed(open, '{'),
            Some('}') => {
                reader.pos += 1;
                return Ok(HelpBlock { span: Span::new(start, reader.pos), summary, examples, rejected });
            }
            _ => {}
        }
        let word = reader.word();
        reader.skip_space();
        let body = reader.pos;
        let repeated = match word {
            "예" if reader.peek() == Some('{') => examples.is_some(),
            "틀린예" if reader.peek() == Some('{') => rejected.is_some(),
            _ => {
                // 칸의 `}.`을 빠뜨리면 도움말의 `}.`이 칸을 닫고, 도움말 밖의 줄을 만난다.
                let close = last.map(|(word, line)|
                    format!(" 도움말이 이미 끝났어야 하면 {line}번째 줄의 `{word} {{`를 닫는 `}}.`이 빠졌는지 보세요.")).unwrap_or_default();
                return error(at, format!("E_HELP_ITEM: 도움말에는 소개 글 하나와 `예 {{ … }}.`, `틀린예 {{ … }}.`만 적습니다.{close}"));
            }
        };
        if repeated {
            return error(at, format!("E_HELP_REPEATED: `{word}`{particle} 도움말 하나에 한 번만 적습니다. 앞의 `{word}`에 이어서 적으세요.",
                particle = crate::name_particle(&word, "는")));
        }
        reader.pos += 1;
        if word == "예" {
            reader.balanced(body)?;
            examples = Some(Span::new(body + 1, reader.pos - 1));
        } else {
            rejected = Some(reader.lines(body)?);
        }
        reader.dot(&format!("`{word}`"))?;
        last = Some((word, source[..body].matches('\n').count() + 1));
    }
}

struct Reader<'a> {
    source: &'a str,
    pos: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str { &self.source[self.pos..] }
    fn peek(&self) -> Option<char> { self.rest().chars().next() }

    fn skip_space(&mut self) {
        self.pos += self.rest().len() - self.rest().trim_start().len();
    }

    /// `//`, `?? `, `!! `는 줄 끝까지, `??{ }`와 `!!{ }`는 짝이 맞는 데까지다.
    fn note(&mut self) -> bool {
        let rest = self.rest();
        let marked = rest.starts_with("??") || rest.starts_with("!!");
        if marked && rest[2..].starts_with('{') {
            let mut depth = 0usize;
            for (offset, ch) in rest.char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 { self.pos += offset + 1; return true; }
                    }
                    _ => {}
                }
            }
            return false;
        }
        if rest.starts_with("//") || marked && rest[2..].starts_with([' ', '\t']) {
            self.pos += rest.find(['\r', '\n']).unwrap_or(rest.len());
            return true;
        }
        false
    }

    fn skip_trivia(&mut self) {
        loop {
            self.skip_space();
            if !self.note() { return; }
        }
    }

    fn word(&mut self) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|ch: char| !(ch.is_alphanumeric() || ch == '_')).unwrap_or(rest.len());
        self.pos += end;
        &rest[..end]
    }

    fn dot(&mut self, after: &str) -> Result<(), HelpError> {
        let end = self.pos;
        self.skip_trivia();
        if self.peek() != Some('.') {
            return error(end, format!("E_HELP_DOT: 도움말의 {after} 뒤에 온점 `.`을 적습니다."));
        }
        self.pos += 1;
        Ok(())
    }

    fn unclosed<T>(&self, at: usize, mark: char) -> Result<T, HelpError> {
        let line = self.source[..at].matches('\n').count() + 1;
        let name = if mark == '"' { "따옴표" } else { "괄호" };
        error(at, format!("E_HELP_END: {line}번째 줄에서 연 {name} `{mark}`가 닫히지 않아 도움말의 끝을 찾지 못했습니다. 그 줄에서 짝을 맞추세요."))
    }

    /// 여는 따옴표에 서서 닫는 따옴표 뒤로 간다.
    fn string(&mut self) -> Result<(), HelpError> {
        let at = self.pos;
        self.pos += 1;
        while let Some(ch) = self.peek() {
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(()),
                '\\' => self.pos += self.peek().map_or(0, char::len_utf8),
                _ => {}
            }
        }
        self.unclosed(at, '"')
    }

    /// 여는 중괄호 바로 뒤에서 시작해 짝이 맞는 중괄호 뒤로 간다.
    fn balanced(&mut self, open: usize) -> Result<(), HelpError> {
        let mut opened = vec![(open, '{')];
        while let Some(ch) = self.peek() {
            if self.note() { continue; }
            if ch == '"' { self.string()?; continue; }
            // `예`를 닫지 않고 `틀린예`로 넘어간 것이다.
            if opened.len() == 1 && self.source[..self.pos].ends_with(char::is_whitespace)
                && self.rest().strip_prefix("틀린예").is_some_and(|rest| rest.trim_start().starts_with('{')) {
                return self.unclosed(open, '{');
            }
            self.mark(ch, &mut opened)?;
            self.pos += ch.len_utf8();
            if opened.is_empty() { return Ok(()); }
        }
        let (at, mark) = opened[opened.len() - 1];
        self.unclosed(at, mark)
    }

    fn mark(&self, ch: char, opened: &mut Vec<(usize, char)>) -> Result<(), HelpError> {
        let mate = match ch {
            '(' | '{' => { opened.push((self.pos, ch)); return Ok(()); }
            ')' => '(',
            '}' => '{',
            _ => return Ok(()),
        };
        match opened.last() {
            Some((_, mark)) if *mark == mate => { opened.pop(); Ok(()) }
            // 닫는 중괄호가 먼저 왔으면 안쪽 괄호가 열린 채다.
            Some((at, mark)) if ch == '}' => self.unclosed(*at, *mark),
            _ => {
                let line = self.source[..self.pos].matches('\n').count() + 1;
                error(self.pos, format!("E_HELP_END: {line}번째 줄의 닫는 괄호 `{ch}`에 짝이 없어 도움말의 끝을 찾지 못했습니다. 그 줄에서 짝을 맞추세요."))
            }
        }
    }

    /// `틀린예`의 줄. 줄마다 짝이 맞아야 하고, 짝이 없는 `}`가 블록을 닫는다.
    fn lines(&mut self, open: usize) -> Result<Vec<Span>, HelpError> {
        let mut found = Vec::new();
        loop {
            self.skip_trivia();
            let from = self.pos;
            let mut end = from;
            let mut opened = Vec::new();
            loop {
                let Some(ch) = self.peek() else {
                    let (at, mark) = opened.last().copied().unwrap_or((open, '{'));
                    return self.unclosed(at, mark);
                };
                if matches!(ch, '\r' | '\n') {
                    if let Some((at, mark)) = opened.last() { return self.unclosed(*at, *mark); }
                    break;
                }
                if ch == '}' && opened.is_empty() {
                    if end > from { found.push(Span::new(from, end)); }
                    self.pos += 1;
                    return Ok(found);
                }
                if ch == '"' {
                    let at = self.pos;
                    self.string()?;
                    if self.source[at..self.pos].contains('\n') { return self.unclosed(at, '"'); }
                } else if self.note() {
                    continue;
                } else {
                    self.mark(ch, &mut opened)?;
                    self.pos += ch.len_utf8();
                    if ch.is_whitespace() { continue; }
                }
                end = self.pos;
            }
            if end > from { found.push(Span::new(from, end)); }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::normalizer::{normalize, NormalizationLevel, Normalizer};
    use crate::{parse_v25, CanonProgram};

    const HEAD: &str = "(전체:바른수~에서, 쓴것:바른수~을~를) 남은것:바른수:셈씨 := { 남은것 <- 전체 - 쓴것. }";
    const TAIL: &str = "\n8에서 3을 남은것 보여주기.";

    fn parse(source: &str) -> CanonProgram {
        parse_v25(source, "help.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message))
    }

    fn with(help: &str) -> String { format!("{HEAD} 도움말 {{{help}}}.{TAIL}") }

    fn only(program: &CanonProgram) -> &super::HelpBlock {
        assert_eq!(program.origin.definition_help.len(), 1);
        program.origin.definition_help.values().next().unwrap()
    }

    #[test]
    fn help_changes_neither_execution_text_nor_its_own_words() {
        let plain = normalize(&parse(&format!("{HEAD}.{TAIL}")), NormalizationLevel::N1);
        for help in [
            " \"뺍니다.\". ",
            "\n    \"뺍니다.\".\n    예 { 8에서 3을 남은것 == 5. }.\n    틀린예 { (전체=8) 남은것. }.\n",
            " \"글 안의 } 와 ( 와 \\\" 는 괜찮다\". 예 { \"}\" 보여주기. // } (\n }. ",
            " \"메모\". ?? 안의 ( 메모\n !!{ 또 } 틀린예 {\n  1 +* 2 ===.\n\n  // 메모뿐인 줄 (\n  (1 == 1)이면 { 1 보여주기. }\n }. ",
        ] {
            let source = with(help);
            let program = parse(&source);
            assert_eq!(normalize(&program, NormalizationLevel::N1), plain, "{source}");
            let block = only(&program).span;
            let formatted = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
            assert_eq!(formatted.matches(&source[block.start..block.end]).count(), 1, "{formatted}");
            let again = parse(&formatted);
            assert_eq!(normalize(&again, NormalizationLevel::N1), plain, "{formatted}");
            assert_eq!(Normalizer::normalize_reparseable_source(&again, NormalizationLevel::N1), formatted);
        }
    }

    #[test]
    fn help_parts_keep_their_authored_text() {
        let source = with("\"뺍니다.\". 예 { 8에서 3을 남은것 == 5. }. 틀린예 {\n (전체=8) 남은것. // 까닭\n\n 1 +* 2 ===.\n}.");
        let program = parse(&source);
        let help = only(&program);
        let text = |span: crate::ast::Span| &source[span.start..span.end];
        assert_eq!(text(help.summary), "\"뺍니다.\"");
        assert_eq!(text(help.examples.unwrap()), " 8에서 3을 남은것 == 5. ");
        assert_eq!(help.rejected.as_ref().unwrap().iter().map(|line| text(*line)).collect::<Vec<_>>(),
            ["(전체=8) 남은것.", "1 +* 2 ===."]);
    }

    #[test]
    fn every_definition_shape_that_has_a_body_takes_help() {
        for source in [
            "하나:셈씨 := { 하나 <- 1. } 도움말 { \"하나\". }.\n(() 하나) 보여주기.",
            "() 인사:움직씨 := { \"안녕\" 보여주기. } 도움말 { \"인사\". }.\n() 인사.",
            "() 인사:움직씨 := { \"안녕\" 보여주기. } 도움말 { \"인사\". }\n() 인사.",
            "요금 (사용량:나눔수~을 --> 나눔수) := 조건별 { 정의역: 0 <= 사용량 <= 6. 10 : 0 <= 사용량 <= 3. 20 : 3 < 사용량 <= 6. } 도움말 { \"요금\". }.\n((사용량=0) 요금) 보여주기.",
        ] {
            let program = parse(source);
            only(&program);
            assert!(!normalize(&program, NormalizationLevel::N1).contains("도움말"), "{source}");
            let formatted = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
            only(&parse(&formatted));
        }
    }

    #[test]
    fn a_sum_that_is_read_ahead_leaves_help_with_its_callable() {
        let sum = "색:고름씨 := { $빨강. $파랑. }";
        for source in [
            format!("{}\n{sum}.", with("\"글\".")),
            format!("{sum}.\n{}", with("\"글\".")),
            format!("(매마디)마다 {{ 고른:색 := 색.$파랑. }}.\n{}\n{sum}.", with("\"글\".")),
        ] {
            only(&parse(&source));
        }
        let error = parse_v25(&format!("{sum} 도움말 {{ \"글\". }}.\n{HEAD}.{TAIL}"), "help.ddn").err().expect("sum help");
        assert!(error.message.starts_with("E_HELP_PLACE"), "{}", error.message);
    }

    #[test]
    fn a_name_spelled_like_help_is_still_a_name() {
        for source in [
            "도움말 := 3. 도움말 보여주기.",
            "(1 == 1)이면 { 1 보여주기. }. 도움말 := 2. 도움말 보여주기.",
            "\"} 도움말 {\" 보여주기.",
            "// } 도움말 {\n1 보여주기.",
        ] {
            assert!(parse(source).origin.definition_help.is_empty(), "{source}");
        }
        assert!(!super::starts_at("도움말{으로~로}:움직씨 := { }", 0));
        assert!(super::starts_at("도움말 {}", 0));
    }

    #[test]
    fn mistakes_point_at_their_line() {
        for (help, code, at) in [
            ("", "E_HELP_SUMMARY", "}.\n8"),
            (" 예 { 1 보여주기. }. ", "E_HELP_SUMMARY", "예 {"),
            (" \"글\" ", "E_HELP_DOT", " }.\n8"),
            (" \"글\". 예 { 1 보여주기. } ", "E_HELP_DOT", " }.\n8"),
            (" \"글\". 원문 { 1 }. ", "E_HELP_ITEM", "원문"),
            (" \"글\". \"또\". ", "E_HELP_ITEM", "\"또\""),
            (" \"글\". 예 { 1 보여주기. }. 예 { 2 보여주기. }. ", "E_HELP_REPEATED", "예 { 2"),
            (" \"글\". 틀린예 {\n (전체=8 남은것.\n}. ", "E_HELP_END: 2번째 줄", "(전체=8 남"),
            (" \"글\". 틀린예 {\n (1 == 1)이면 { 1 보여주기.\n}. ", "E_HELP_END: 2번째 줄", "{ 1 보"),
            (" \"글\". 틀린예 {\n \"안녕 보여주기.\n}. ", "E_HELP_END: 2번째 줄", "\"안녕"),
            (" \"글\". 틀린예 {\n 전체=8) 남은것.\n}. ", "E_HELP_END: 2번째 줄", ") 남은것.\n}"),
            (" \"글\". 예 {\n (8 보여주기.\n}. ", "E_HELP_END: 2번째 줄", "(8 보"),
            (" \"글\".\n예 {\n 1 보여주기.\n 틀린예 { 2. }. ", "E_HELP_END: 2번째 줄", "{\n 1 보"),
            (" \"글\".\n예 {\n 1 보여주기. ", "2번째 줄의 `예 {`를 닫는 `}.`이 빠졌는지", "8에서"),
        ] {
            let source = with(help);
            let error = parse_v25(&source, "help.ddn").err().unwrap_or_else(|| panic!("accepted: {source}"));
            assert!(error.message.contains(code), "{source}\n{}", error.message);
            assert_eq!(error.span.start, source.rfind(at).unwrap(), "{source}\n{}", error.message);
        }
    }

    #[test]
    fn line_scans_do_not_read_help() {
        for line in ["#이름: 옛머리", "살림.가 <- 3.", "바탕.나 <- 3.", "1..<3 // (", "보임 { 값: 1. }."] {
            let source = with(&format!("\"글\".\n틀린예 {{\n{line}\n}}."));
            assert_eq!(super::blanked(&source).len(), source.len());
            assert_eq!(super::blanked(&source).lines().count(), source.lines().count());
            crate::validate_no_legacy_header(&source).unwrap();
            crate::validate_no_legacy_root_surface(&source).unwrap();
            crate::validate_no_legacy_range_comment(&source).unwrap();
            crate::validate_no_legacy_root_hide_directive(&source).unwrap();
            crate::validate_no_legacy_boim_surface(&source).unwrap();
        }
        assert!(crate::validate_no_legacy_header(&format!("{}\n#이름: 옛머리\n", with("\"글\"."))).is_err());
    }

    #[test]
    fn help_belongs_to_a_callable_definition() {
        for source in [
            "(1 == 1)이면 { 1 보여주기. } 도움말 { \"글\". }.",
            "(매마디)마다 { 1 보여주기. } 도움말 { \"글\". }.",
            "(ㄱ:바른수) 점:묶음씨 := { } 도움말 { \"글\". }.",
            "하나:셈씨 := { 하나 <- 1. }. 도움말 { \"글\". }.",
            "도움말 { \"글\". }.\n하나:셈씨 := { 하나 <- 1. }.",
        ] {
            let error = parse_v25(source, "help.ddn").err().unwrap_or_else(|| panic!("accepted: {source}"));
            assert!(error.message.contains("E_HELP_PLACE"), "{source}\n{}", error.message);
            assert!(error.span.start >= source.find("도움말").unwrap());
        }
    }
}
