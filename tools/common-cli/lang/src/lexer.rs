// lang/src/lexer.rs
#[doc(hidden)]
pub mod lesson_words;
use lesson_words::{JA, KO};
use crate::dialect::DialectConfig;
use std::collections::HashSet;
use std::fmt;
use unicode_normalization::UnicodeNormalization;

/// Length of the existing one- or two-apostrophe identifier suffix.
#[doc(hidden)]
pub fn prime_derivative_suffix_len(characters: impl Iterator<Item = char>) -> usize {
    characters.take(2).take_while(|&ch| ch == '\'').count()
}

/// Internal scanner shared by the common and historical CLI token adapters.
#[doc(hidden)]
pub fn is_line_pragma_prefix(prefix: impl DoubleEndedIterator<Item = char>) -> bool {
    prefix
        .rev()
        .take_while(|&ch| ch != '\n')
        .all(|ch| matches!(ch, ' ' | '\t' | '\r' | '\u{feff}'))
}

/// Scans after the '#' and leaves LF for the token adapter to handle.
#[doc(hidden)]
pub fn scan_line_pragma(
    characters: impl Iterator<Item = char>,
) -> (String, usize, usize) {
    let mut text = String::new();
    let mut byte_count = 0;
    let mut character_count = 0;
    for ch in characters.take_while(|&ch| ch != '\n') {
        byte_count += ch.len_utf8();
        character_count += 1;
        if !text.is_empty() || !matches!(ch, ' ' | '\t') {
            text.push(ch);
        }
    }
    text.truncate(text.trim_end().len());
    (text, byte_count, character_count)
}



/// Returns the length of the ASCII numeric prefix. The common lexer retains
/// additional digit-followed points for its downstream literal diagnostics.
#[doc(hidden)]
pub fn scan_decimal_prefix(chars: impl Iterator<Item = char>, allow_repeated_points: bool) -> usize {
    let mut chars = chars.peekable();
    let mut len = 0;
    let mut saw_point = false;
    while let Some(ch) = chars.next() {
        if ch == '.'
            && (!saw_point || allow_repeated_points)
            && chars.peek().is_some_and(char::is_ascii_digit)
        {
            saw_point = true;
        } else if !ch.is_ascii_digit() {
            break;
        }
        len += 1;
    }
    len
}

#[doc(hidden)]
pub enum TextEscapeError {
    End,
    Unknown(char),
    UnterminatedMarkup,
}

/// The two CLI lexers share text escape recognition and preserve their own
/// coordinate and diagnostic conventions.
#[doc(hidden)]
pub fn scan_text_escape(
    chars: impl Iterator<Item = char> + Clone,
) -> Result<(String, usize, usize), TextEscapeError> {
    let starts_with = |surface: &str| {
        let mut next = chars.clone();
        surface.chars().all(|ch| next.next() == Some(ch))
    };
    let decoded = |value: &str, surface: &str| {
        Ok((value.to_owned(), surface.len(), surface.chars().count()))
    };
    for (surface, value) in [
        ("줄", "\n"), ("칸", "\t"), ("앞", "\r"), ("따옴", "\""), ("역빗금", "\\"),
    ] {
        if starts_with(surface) {
            return decoded(value, surface);
        }
    }
    for surface in ["반전끝", "굵게끝", "반전", "굵게", "되돌림"] {
        if starts_with(surface) {
            return decoded(&format!("\\{surface}"), surface);
        }
    }
    for (surface, opener) in [("색", "색{"), ("배경", "배경{")] {
        if starts_with(opener) {
            let mut markup = format!("\\{surface}{{");
            let mut bytes = opener.len();
            let mut scalars = opener.chars().count();
            for ch in chars.skip(scalars) {
                if ch == '\n' || ch == '\r' {
                    break;
                }
                markup.push(ch);
                bytes += ch.len_utf8();
                scalars += 1;
                if ch == '}' {
                    return Ok((markup, bytes, scalars));
                }
            }
            return Err(TextEscapeError::UnterminatedMarkup);
        }
    }
    let ch = chars.into_iter().next().ok_or(TextEscapeError::End)?;
    let value = match ch {
        'n' => "\n",
        'r' => "\r",
        't' => "\t",
        '"' => "\"",
        '\\' => "\\",
        other => return Err(TextEscapeError::Unknown(other)),
    };
    Ok((value.to_owned(), 1, 1))
}


/// Scans the raw body after an opening brace, stopping before the outer close.
#[doc(hidden)]
pub fn scan_raw_template_body(
    chars: impl Iterator<Item = char>,
) -> Option<(String, usize, usize)> {
    let mut chars = chars.peekable();
    let mut depth = 1;
    let mut body = String::new();
    let mut bytes = 0;
    let mut scalars = 0;
    while let Some(ch) = chars.next() {
        // Doubled braces escape literal text only. A slot owns its closing brace,
        // even when the outer block's close is immediately adjacent.
        if depth == 1 && matches!(ch, '{' | '}') && chars.next_if_eq(&ch).is_some() {
            body.push(ch);
            body.push(ch);
            bytes += 2;
            scalars += 2;
            continue;
        }
        match ch {
            '{' => depth += 1,
            '}' if depth == 1 => return Some((body, bytes, scalars)),
            '}' => depth -= 1,
            _ => {}
        }
        body.push(ch);
        bytes += ch.len_utf8();
        scalars += 1;
    }
    None
}

/// Normalizes line endings, one framing newline at each end, indentation,
/// and backslash line joins. The historical lexer retains a terminal empty line.
#[doc(hidden)]
pub fn normalize_raw_template(raw: &str, preserve_terminal_empty: bool) -> String {
    let text = raw.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.strip_prefix('\n').unwrap_or(&text);
    let text = text.strip_suffix('\n').unwrap_or(text);
    let lines = if preserve_terminal_empty {
        text
    } else {
        text.strip_suffix('\n').unwrap_or(text)
    };
    let indent = lines
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count())
        .min()
        .unwrap_or(0);
    let mut output = String::new();
    let mut lines = lines.split('\n').peekable();
    while let Some(line) = lines.next() {
        let start = line.bytes().take(indent).take_while(|b| matches!(b, b' ' | b'\t')).count();
        let line = &line[start..];
        if let Some(prefix) = line.strip_suffix('\\') {
            output.push_str(prefix);
        } else {
            output.push_str(line);
            if lines.peek().is_some() {
                output.push('\n');
            }
        }
    }
    output
}

pub(crate) fn normalize_regex_template(raw: &str) -> String {
    let text = template_line_endings(raw);
    let mut output = String::new();
    emit_regex_template(&text, |part, _| output.push_str(part));
    output
}

fn template_line_endings(raw: &str) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

fn emit_regex_template(text: &str, mut emit: impl FnMut(&str, usize)) {
    let framed = text.strip_prefix('\n').unwrap_or(text);
    let mut offset = text.len() - framed.len();
    let lines = framed.strip_suffix('\n').unwrap_or(framed);
    let indent = lines
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count())
        .min()
        .unwrap_or(0);
    let mut lines = lines.split('\n').peekable();
    while let Some(raw_line) = lines.next() {
        let start = raw_line.bytes().take(indent).take_while(|b| matches!(b, b' ' | b'\t')).count();
        let line = &raw_line[start..];
        let has_next_line = lines.peek().is_some();
        if let Some(prefix) = line.strip_suffix('\\').filter(|_| has_next_line) {
            emit(prefix, offset + start);
        } else {
            emit(line, offset + start);
            if has_next_line {
                emit("\n", offset + raw_line.len());
            }
        }
        offset += raw_line.len() + 1;
    }
}

/// Maps a V25 template diagnostic through framing, indentation and joins.
pub(crate) fn authored_template_span(raw: &str, span: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let text = template_line_endings(raw);
    let (mut offset, mut last) = (0, 0);
    let (mut start, mut end) = (None, None);
    emit_regex_template(&text, |part, origin| {
        if part.is_empty() {
            return;
        }
        let next = offset + part.len();
        if (offset..next).contains(&span.start) {
            start = Some(origin + span.start - offset);
        }
        if (offset + 1..=next).contains(&span.end) {
            end = Some(origin + span.end - offset);
        }
        offset = next;
        last = origin + part.len();
    });
    let start = original_line_ending_offset(raw, start.unwrap_or(last));
    if span.is_empty() {
        return start..start;
    }
    start..original_line_ending_offset(raw, end.unwrap_or(last))
}

fn original_line_ending_offset(raw: &str, normalized_offset: usize) -> usize {
    let mut removed = 0;
    for (original_offset, pair) in raw.as_bytes().windows(2).enumerate() {
        if pair == b"\r\n" {
            if original_offset - removed >= normalized_offset {
                break;
            }
            removed += 1;
        }
    }
    normalized_offset + removed
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Integer(String),
    Float(String),
    StringLit(String),
    BytesLit(Vec<u8>),
    Atom(String),
    Variable(String),
    Nuance(String),
    BranchRole(String),
    Pragma(String),
    AssertionBlock(String),
    TemplateBlock(String),
    FormulaBlock(String),
    StateMachineBlock(String),
    BogeaMadangBlock(String),
    BogeaJangmyeonBlock(String),
    JjaimBlock(String),
    KwImeumssi,
    KwUmjikssi,
    KwGallaessi,
    KwRelationssi,
    KwValueFunc,
    KwSam,
    KwHeureumssi,
    KwIeumssi,
    KwSemssi,
    KwManyak,
    KwIramyeon,
    KwIlttae,
    KwAniramyeon,
    KwBanbok,
    KwButeo,
    KwKkaji,
    KwDongan,
    KwDaehae,
    KwMeomchugi,
    KwGeonneottwigi,
    KwDollyeojwo,
    KwTolabogi,
    KwAllyeo,
    KwHaebogo,
    KwAndoemyeon,
    KwGoreugi,
    KwMajeumyeon,
    KwJeonjehae,
    KwBojanghago,
    KwHaeseo,
    KwNeuljikeobogo,
    KwBoyeojugi,
    KwBeat,
    KwReserve,
    Josa(String),
    /// Parser-owned separator of a complete RD-618 phrase. The lexer never emits it.
    ProgressionParticle,
    At,
    Question,
    Bang,
    Tilde,
    Colon,
    Define,
    Equals,
    Arrow,
    RightArrow,
    TypeArrow,
    AsyncLeftArrow,
    AsyncRightArrow,
    RendezvousLeftArrow,
    PersistentDependencyArrow,
    /// Successor rendezvous `~~>` token. Explicit migration-evidence mode may
    /// reinterpret the same historical bytes as `HistoricalAsync`.
    DoubleArrow,
    Dot,
    DotDot,
    DotDotEq,
    Comma,
    Semicolon,
    Pipe,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    ExactSqrt,
    Plus,
    PlusArrow,
    PlusEqual,
    Minus,
    MinusArrow,
    MinusEqual,
    Star,
    Slash,
    Percent,
    Caret,
    RelationEq,
    EqEq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
    Not,
    Eof,
}

#[cfg(test)]
mod r20_korean_header_tests {
    use super::*;
    #[test]
    fn r20_korean_header_keeps_original_utf8_spans_and_default_lexer() {
        let raw="#!한국어\r\n// 日本語 위치\r\n값 <- 1.\r\n";
        let (mut lexer,header)=Lexer::with_korean_source_header(raw).unwrap();
        assert_eq!(header,Some("#!한국어"));let tokens=lexer.tokenize().unwrap();
        assert_eq!(tokens[0].span.start,raw.find("값").unwrap());
        assert_eq!(&raw[tokens[0].span.start..tokens[0].span.end],tokens[0].raw);
        assert_eq!(tokens.last().unwrap().span.end,raw.len());
        assert!(matches!(Lexer::new(raw).tokenize().unwrap()[0].kind,TokenKind::Pragma(_)));
    }
    #[test]
    fn r20_header_unknown_duplicate_and_nonfirst_are_not_silently_accepted() {
        for raw in ["#!日本語\n값 <- 1.","#!韓國語\n값 <- 1.","#!한국어 \n값 <- 1."] {
            assert!(Lexer::with_korean_source_header(raw).is_err());
        }
        for raw in [" #!한국어\n값 <- 1.","\n#!한국어\n값 <- 1.","#!한국어\n#!한국어\n값 <- 1."] {
            let (mut lexer,_)=Lexer::with_korean_source_header(raw).unwrap();
            let error=lexer.tokenize().unwrap_err();assert!(error.message.contains("HEADER_NOT_FIRST"));
            assert!(error.pos>0);
        }
    }
    #[test]
    fn r20_header_spelling_in_strings_and_comments_is_not_metadata() {
        let raw="// #!한국어\n글 <- \"#!한국어\".\n";
        let (mut lexer,header)=Lexer::with_korean_source_header(raw).unwrap();assert_eq!(header,None);
        let tokens=lexer.tokenize().unwrap();
        assert!(!tokens.iter().any(|t|matches!(t.kind,TokenKind::Pragma(_))));
        assert!(tokens.iter().any(|t|t.raw=="\"#!한국어\""));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}
impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub raw: String,
}

impl Token {
    pub(crate) fn name(&self) -> &str {
        match &self.kind {
            TokenKind::Ident(name) if !unicode_normalization::is_nfc(&self.raw) => name,
            _ => &self.raw,
        }
    }
}

pub struct Lexer<'a> {
    source: &'a str,
    pos: usize,
    pending: Option<Token>,
    dialect: DialectConfig,
    public_callable_projection: Option<crate::ddl::RegisteredSuccessorProfile>,
    public_callable_declaration: bool,
    first_callable_registered: bool,
    first_callable_projection: Option<crate::ddl::CheckedFirstCallableProfile>,
    korean_header_aware: bool,
    local_state_names: bool,
    j1_profile: Option<crate::ddl::CheckedJ1Profile>,
    rejected_j1_word_end: Option<usize>,
    authoring_notes: Vec<Span>,
    help_blocks: Vec<crate::help_block::HelpBlock>,
    help_error: Option<LexError>,
}

/// The ASCII syntax character that a lookalike from another keyboard stands for.
fn halfwidth_syntax(ch: char) -> Option<char> {
    match ch {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(ch as u32 - 0xfee0),
        '。' => Some('.'),
        '、' => Some(','),
        '“' | '”' => Some('"'),
        '×' => Some('*'),
        '÷' => Some('/'),
        '−' => Some('-'),
        _ => None,
    }
}

impl<'a> Lexer<'a> {
    /// Internal mapped-source fragments only. Public source admission still
    /// requires with_j1_profile's exact byte-zero header.
    pub fn with_j1_linked_source(source:&'a str,profile:crate::ddl::CheckedJ1Profile)->Self{
        let mut lexer=Self::new(source);lexer.j1_profile=Some(profile);lexer
    }
    pub fn with_j1_profile(source:&'a str,profile:crate::ddl::CheckedJ1Profile)->Result<Self,LexError>{
        if source.lines().next()!=Some(JA.header){return Err(LexError::new(0,"E_J1_HEADER_PROFILE_MISMATCH: 일본어 글판 원문 첫 줄에 #!日本語를 적어 주세요"));}
        let mut lexer=Self::new(source);lexer.j1_profile=Some(profile);
        lexer.pos=source.find('\n').map_or(source.len(),|at|at+1);Ok(lexer)
    }

    pub(crate) fn for_state_machine_spec(source: &'a str) -> Self {
        let mut lexer = Self::new(source);
        lexer.local_state_names = true;
        lexer
    }

    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            pos: 0,
            pending: None,
            dialect: DialectConfig::from_source(source),
            public_callable_projection: None,public_callable_declaration:false,
            first_callable_registered: false,
            first_callable_projection: None,
            korean_header_aware: false,
            local_state_names: false,
            j1_profile: None,
            rejected_j1_word_end: None,
            authoring_notes: Vec::new(),
            help_blocks: Vec::new(),
            help_error: None,
        }
    }
    /// Existing Korean source selection, not a new profile or execution grant.
    /// Consume only the exact byte-zero registered header with the ordinary
    /// cursor. Original source and all later token spans remain unchanged.
    pub fn with_korean_source_header(source: &'a str) -> Result<(Self, Option<&'static str>), LexError> {
        let mut lexer=Self::new(source);
        lexer.korean_header_aware=true;
        let first=source.lines().next().unwrap_or("");
        if first==KO.header {
            let end=source.find('\n').map_or(source.len(),|end|end+1);
            while lexer.pos<end {lexer.advance();}
            Ok((lexer,Some(KO.header)))
        } else if source.starts_with("#!") {
            Err(LexError::new(0,"E_MULTILANG_HEADER_UNSUPPORTED: 이 공통 원문 경로는 등록된 한국어 머리표만 받습니다"))
        } else {Ok((lexer,None))}
    }

    /// Explicit declaration-side context, never inferred from locale/header.
    /// The original binding must come from the common public-declaration path.
    pub fn with_first_callable_registration(
        source: &'a str,
        _original: &crate::ddl::FirstCallableJaDeclarationBinding<'_>,
    ) -> Result<Self, LexError> {
        let header = source.split('\n').next().unwrap_or("").trim_end_matches('\r');
        if header != JA.header {
            return Err(LexError::new(0, "E_MULTILANG_HEADER_REQUIRED: 登録された #!日本語 が必要です"));
        }
        let mut lexer = Self::new(source);
        lexer.first_callable_registered = true;
        lexer.pos = source.find('\n').map_or(source.len(), |end| end + 1);
        Ok(lexer)
    }
    /// Existing Korean source grammar with only the exact registered foreign
    /// call surface added by a checked registry owner. A header is not authority.
    pub(crate) fn with_first_callable_projection(
        source:&'a str,_original:&crate::ddl::FirstCallableJaDeclarationBinding<'_>,
        profile:&crate::ddl::CheckedFirstCallableProfile,
    )->Result<Self,LexError>{
        let mut lexer=Self::new(source);
        lexer.first_callable_projection=Some(profile.clone());
        Ok(lexer)
    }
    pub(crate) fn with_public_callable_projection(source:&'a str,profile:&crate::ddl::RegisteredSuccessorProfile,declaration:bool)->Result<Self,LexError>{
        let mut lexer=Self::new(source);
        if declaration {
            if source.lines().next()!=Some(JA.header){return Err(LexError::new(0,"E_MULTILANG_HEADER_REQUIRED"));}
            lexer.pos=source.find('\n').map_or(source.len(),|end|end+1);
        }else if source.starts_with("#!"){
            return Err(LexError::new(0,"E_MULTILANG_SUCCESSOR_HEADER_SCOPE: 실행 틀은 기존 한국어 문법과 명시 옮김을 사용하세요"));
        }
        lexer.public_callable_projection=Some(profile.clone());lexer.public_callable_declaration=declaration;Ok(lexer)
    }

    #[doc(hidden)]
    pub fn tokenize_j1_source(
        source: &'a str,
        profile: crate::ddl::CheckedJ1Profile,
    ) -> Result<Vec<Token>, (LexError, Span)> {
        let scalar_end = |pos: usize| {
            pos + source.get(pos..).and_then(|tail| tail.chars().next()).map_or(0, char::len_utf8)
        };
        let mut lexer = Self::with_j1_profile(source, profile).map_err(|error| {
            let span = Span::new(error.pos, scalar_end(error.pos));
            (error, span)
        })?;
        lexer.tokenize().map_err(|error| {
            let end = lexer.rejected_j1_word_end.unwrap_or_else(|| scalar_end(error.pos));
            let span = Span::new(error.pos, end);
            (error, span)
        })
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, LexError> {
        self.rejected_j1_word_end = None;
        // F5-GA[LEXER-EOF]: 성공 반환에는 항상 EOF 토큰이 붙는다. 토큰 오류는 ?로 반환되어 불완전한 벡터를 소비자에게 주지 않는다.
        let mut tokens = Vec::new();
        while !self.is_eof() {
            self.skip_whitespace();
            if self.is_eof() {
                break;
            }
            if self.peek_char() == Some('#') && self.is_line_directive_start() {
                if self.korean_header_aware && self.source[self.pos..].starts_with("#!") {
                    return Err(LexError::new(self.pos,"E_MULTILANG_HEADER_NOT_FIRST: 언어 머리표는 byte zero에서 한 번만 지정하세요"));
                }
                if self.first_callable_registered {
                    return Err(LexError::new(self.pos, "E_MULTILANG_DUPLICATE_HEADER: 先頭以外の言語ヘッダーは使えません"));
                }
                tokens.push(self.read_line_pragma());
                continue;
            }
            tokens.push(self.next_token()?);
        }
        if let Some(error) = self.help_error.take() { return Err(error); }
        tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(self.pos, self.pos),
            raw: String::new(),
        });
        // The web runtime must report excessive bracket nesting before recursive
        // parsing and value construction. Quoted text and comments are not tokens.
        #[cfg(target_arch = "wasm32")]
        check_web_bracket_depth(&tokens)?;
        self.keep_authored_names(&mut tokens);
        Ok(tokens)
    }

    /// The alias word and the whole identifier, including a derivative mark.
    fn authored_alias(&self, token: &Token) -> Option<(&'a str, &'a str)> {
        let TokenKind::Ident(name) = &token.kind else { return None; };
        let source: &'a str = self.source;
        let full = source.get(token.span.start..token.span.end)?;
        let word = full.trim_end_matches('\'');
        (full != name.as_str()
            && self.dialect.canonicalize_keyword(word) == Some(name.trim_end_matches('\'')))
            .then_some((word, full))
    }

    /// The dialect table maps words, not places. Without this step `보통 <- 1.`
    /// and `일반 <- 2.` would write to one name. Undo the mapping for every
    /// identifier that the grammar does not read as the mapped word.
    fn keep_authored_names(&self, tokens: &mut [Token]) {
        let kind = |index: Option<usize>| index.and_then(|index| tokens.get(index)).map(|token| &token.kind);
        let mut names = HashSet::new();
        let mut keep = Vec::new();
        let mut undecided = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            let Some((text, full)) = self.authored_alias(token) else { continue; };
            let previous = kind(index.checked_sub(1));
            let next = kind(Some(index + 1));
            let after = kind(Some(index + 2));
            if self.dialect.is_contextual_alias(text) {
                // Block heads and the contract mode are the places where the
                // parser compares these words with their canonical spelling.
                let block_head = matches!(next, Some(TokenKind::LBrace))
                    || matches!((next, after), (Some(TokenKind::Colon), Some(TokenKind::LBrace)));
                let contract_mode = matches!((previous, next), (Some(TokenKind::LParen), Some(TokenKind::RParen)))
                    && matches!(kind(index.checked_sub(2)), Some(TokenKind::KwJeonjehae | TokenKind::KwBojanghago));
                let block_tail = matches!(previous, Some(TokenKind::RBrace))
                    && self.dialect.canonicalize_keyword(text) == Some("오면");
                if !(block_head || contract_mode || block_tail) { keep.push((index, full.to_owned())); }
            } else if self.dialect.is_type_alias(text) {
                let after_colon = matches!(previous, Some(TokenKind::Colon));
                let field = matches!(previous, Some(TokenKind::Dot))
                    && tokens[index - 1].span.end == token.span.start;
                let applied = type_with_arguments(tokens, index);
                let bound = !after_colon && !applied && matches!(next, Some(TokenKind::Colon | TokenKind::Define
                    | TokenKind::Equals | TokenKind::Arrow | TokenKind::PlusArrow | TokenKind::MinusArrow
                    | TokenKind::PlusEqual | TokenKind::MinusEqual));
                let may_be_name = if after_colon { field_value(tokens, index) }
                    else { !applied && !type_argument(tokens, index) };
                if field || bound {
                    keep.push((index, full.to_owned()));
                    if !field { names.insert(text); }
                } else if may_be_name {
                    undecided.push((index, text, full.to_owned()));
                }
            }
        }
        keep.extend(undecided.into_iter()
            .filter(|(_, text, _)| names.contains(*text)).map(|(index, _, full)| (index, full)));
        for (index, text) in keep {
            tokens[index].kind = TokenKind::Ident(text.clone());
            tokens[index].raw = text;
        }
    }

    // Source-bound checkpoints for the common module-prefix owner. No caller
    // can assign a position; failed lookahead leaves the real cursor intact.
    pub(crate) fn prefix_checkpoint(&self)->Self {
        Self{source:self.source,pos:self.pos,pending:self.pending.clone(),korean_header_aware:self.korean_header_aware,j1_profile:self.j1_profile,
            rejected_j1_word_end:None,authoring_notes:self.authoring_notes.clone(),help_blocks:self.help_blocks.clone(),help_error:self.help_error.clone(),local_state_names:self.local_state_names,
            public_callable_projection:self.public_callable_projection.clone(),public_callable_declaration:self.public_callable_declaration,
            dialect:self.dialect.clone(),first_callable_registered:self.first_callable_registered,first_callable_projection:self.first_callable_projection.clone()}
    }
    pub(crate) fn prefix_token_start(&mut self)->(usize,Option<char>){
        self.skip_whitespace();(self.pos,self.peek_char())
    }
    pub(crate) fn next_common_prefix_token(&mut self)->Result<Token,LexError>{
        self.skip_whitespace();
        if let Some(error)=self.help_error.take(){return Err(error);}
        if self.is_eof(){return Ok(Token{kind:TokenKind::Eof,span:Span::new(self.pos,self.pos),raw:String::new()});}
        if self.peek_char()==Some('#') && self.is_line_directive_start(){
            if self.first_callable_registered{return Err(LexError::new(self.pos,"E_MULTILANG_DUPLICATE_HEADER: 先頭以外の言語ヘッダーは使えません"));}
            return Ok(self.read_line_pragma());
        }
        let public_projection=self.public_callable_projection.take();
        let public_declaration=self.public_callable_declaration;self.public_callable_declaration=false;
        let registered=self.first_callable_registered;
        let projection=self.first_callable_projection.take();
        self.first_callable_registered=false;
        let result=self.next_token();
        self.public_callable_projection=public_projection;self.public_callable_declaration=public_declaration;
        self.first_callable_registered=registered;
        self.first_callable_projection=projection;
        result
    }

    fn next_token(&mut self) -> Result<Token, LexError> {
        // Only the explicitly registered Japanese surface uses this rejection.
        // Fullwidth ASCII and CJK punctuation are syntax mistakes, not names.
        let is_fullwidth_syntax = |c: char| matches!(c,
            '\u{ff01}'..='\u{ff5e}' | '、' | '。' | '〈' | '〉' | '《' | '》'
            | '「' | '」' | '『' | '』' | '【' | '】' | '〔' | '〕'
            | '〖' | '〗' | '〘' | '〙' | '〚' | '〛' | '・');
        if self.j1_profile.is_some() {
            let start=self.pos;let ch=self.peek_char().ok_or_else(||LexError::new(start,"EOF"))?;
            if is_fullwidth_syntax(ch) {
                let advice = match ch {
                    '「' | '」' => "文字列は半角の二重引用符で囲みます。例: \"こんにちは\" 表示.".to_string(),
                    _ => match halfwidth_syntax(ch) {
                        Some(syntax) => format!("全角の「{ch}」を半角の「{syntax}」に直してください。"),
                        None => "半角の記号を使ってください。例: (1 + 2) 表示.".to_string(),
                    },
                };
                return Err(LexError::new(start, format!("E_MULTILANG_FULLWIDTH_SYNTAX: {advice}")));
            }
            if ch=='#'&&self.source[start..].starts_with("#!"){return Err(LexError::new(start,"E_J1_DUPLICATE_HEADER"));}
            if !ch.is_ascii() && !ch.is_whitespace()
                && !is_ident_continue(ch) && !is_japanese_name_start(ch)
            {
                while let Some(next)=self.peek_char(){
                    if is_fullwidth_syntax(next){return Err(LexError::new(self.pos,"E_MULTILANG_FULLWIDTH_SYNTAX: ASCII 구문 기호가 필요합니다"));}
                    if next.is_whitespace()||next.is_ascii()&&!(next.is_alphanumeric()||next=='_'){break;}
                    self.advance();
                }
                self.rejected_j1_word_end = Some(self.pos);
                return Err(LexError::new(start, "E_J1_UNREGISTERED_SURFACE"));
            }
        }
        if let Some(profile)=self.public_callable_projection.clone(){
            let start=self.pos;let ch=self.peek_char().ok_or_else(||LexError::new(start,"EOF"))?;
            if is_fullwidth_syntax(ch){return Err(LexError::new(start,"E_MULTILANG_FULLWIDTH_SYNTAX: ASCII 숫자·구문 기호를 사용하세요"));}
            let foreign=!ch.is_ascii()&&!ch.is_whitespace()&&!matches!(ch,'가'..='힣'|'ㄱ'..='ㅎ'|'ㅏ'..='ㅣ');
            if foreign||self.public_callable_declaration&&(ch.is_alphabetic()||ch=='_'){
                while let Some(next)=self.peek_char(){
                    if is_fullwidth_syntax(next){return Err(LexError::new(self.pos,"E_MULTILANG_FULLWIDTH_SYNTAX: ASCII 숫자·구문 기호를 사용하세요"));}
                    // Declaration and use must check the same complete registered word.
                    if next.is_whitespace()||next.is_ascii()&&!(next.is_alphanumeric()||next=='_'){break;}
                    self.advance();
                }
                let raw = &self.source[start..self.pos];
                let name: String = raw.nfc().collect();
                let registered = profile.surfaces().iter().any(|row|
                    row.surface == name || row.pins.iter().any(|pin| pin.surface == name));
                let kind = match (self.public_callable_declaration, name.as_str()) {
                    (true, word) if word == JA.function => TokenKind::KwSemssi,
                    (_, "に" | "を") => TokenKind::Josa(name),
                    // A projected name from an older edition still wins over a particle.
                    (_, "から" | "まで") if !registered => TokenKind::Josa(name),
                    (true, word) if crate::ddl::public_ddl_type_name(word).is_some() => {
                        TokenKind::Ident(name)
                    }
                    (_, word) if word == JA.rational => TokenKind::Ident(name),
                    _ if registered => TokenKind::Ident(name),
                    _ => return Err(LexError::new(start, "E_MULTILANG_UNREGISTERED_SURFACE")),
                };
                return Ok(Token{kind,span:Span::new(start,self.pos),raw:raw.into()});
            }
        }

        if self.first_callable_projection.is_some() {
            let start=self.pos;
            let ch=self.peek_char().ok_or_else(||LexError::new(start,"EOF"))?;
            if is_fullwidth_syntax(ch) {
                return Err(LexError::new(start, &format!("E_MULTILANG_FULLWIDTH_SYNTAX: ASCII の数字・構文記号を使ってください (encoding=utf-8-byte byte={}..{})", start, start + ch.len_utf8())));
            }
            if !ch.is_ascii() && !ch.is_whitespace() && !matches!(ch,'가'..='힣'|'ㄱ'..='ㅎ'|'ㅏ'..='ㅣ') {
                while let Some(next)=self.peek_char(){
                    if is_fullwidth_syntax(next) {
                        return Err(LexError::new(self.pos, &format!("E_MULTILANG_FULLWIDTH_SYNTAX: ASCII の数字・構文記号を使ってください (encoding=utf-8-byte byte={}..{})", self.pos, self.pos + next.len_utf8())));
                    }
                    if next.is_ascii()||next.is_whitespace()||matches!(next,'가'..='힣'|'ㄱ'..='ㅎ'|'ㅏ'..='ㅣ'){break;}
                    self.advance();
                }
                let raw=&self.source[start..self.pos];
                let r=crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
                let kind=if r.pin_particles.contains(&raw){TokenKind::Josa(raw.into())}
                    else if raw==r.callable_name||raw==r.rational_type_name||r.pin_names.contains(&raw){TokenKind::Ident(raw.into())}
                    else{return Err(LexError::new(start,"E_MULTILANG_UNREGISTERED_SURFACE: この範囲では未登録の表面です"));};
                return Ok(Token{kind,span:Span::new(start,self.pos),raw:raw.into()});
            }
        }
        if self.first_callable_registered {
            let start = self.pos;
            let ch = self.peek_char().ok_or_else(|| LexError::new(start, "EOF"))?;
            if is_fullwidth_syntax(ch) {
                return Err(LexError::new(start, &format!("E_MULTILANG_FULLWIDTH_SYNTAX: ASCII の数字・構文記号を使ってください (encoding=utf-8-byte byte={}..{})", start, start + ch.len_utf8())));
            }
            if ch.is_alphabetic() || ch == '_' || (!ch.is_ascii() && !ch.is_whitespace()) {
                while let Some(next) = self.peek_char() {
                    if is_fullwidth_syntax(next) {
                        return Err(LexError::new(self.pos, &format!("E_MULTILANG_FULLWIDTH_SYNTAX: ASCII の数字・構文記号を使ってください (encoding=utf-8-byte byte={}..{})", self.pos, self.pos + next.len_utf8())));
                    }
                    if next.is_ascii() && !(next.is_alphanumeric() || next == '_') || next.is_whitespace() {
                        break;
                    }
                    self.advance();
                }
                let raw = &self.source[start..self.pos];
                let registry = crate::ddl::FIRST_CALLABLE_JA_REGISTRATION;
                let kind = if raw == registry.callable_kind_name {
                    TokenKind::KwSemssi
                } else if registry.pin_particles.contains(&raw) {
                    TokenKind::Josa(raw.to_owned())
                } else if raw == registry.callable_name || raw == registry.rational_type_name
                    || registry.pin_names.contains(&raw)
                {
                    TokenKind::Ident(raw.to_owned())
                } else {
                    return Err(LexError::new(start, "E_MULTILANG_UNREGISTERED_SURFACE: この範囲では未登録の表面です"));
                };
                return Ok(Token { kind, span: Span::new(start, self.pos), raw: raw.to_owned() });
            }
            if ch == '#' {
                return Err(LexError::new(start, "E_MULTILANG_DUPLICATE_HEADER: 先頭以外の言語ヘッダーは使えません"));
            }
        }
        if let Some(token) = self.pending.take() {
            return Ok(token);
        }
        let start = self.pos;
        if let Some(token) = self.try_read_sym3_token() {
            return Ok(token);
        }
        let ch = self
            .peek_char()
            .ok_or_else(|| LexError::new(self.pos, "EOF"))?;
        let kind = match ch {
            '0'..='9' => return self.read_number(),
            '"' => return self.read_string(),
            '#' => return self.read_atom(),
            '$' => return self.read_nuance(),
            '?' => {
                if self.peek_ahead(1)
                    .map(|c| matches!(c, '가'..='힣' | 'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | 'ㄱ'..='ㅎ' | 'ㅏ'..='ㅣ'))
                    .unwrap_or(false)
                {
                    return self.read_variable();
                }
                self.advance();
                TokenKind::Question
            }
            '가'..='힣' | 'ㄱ'..='ㅎ' | 'ㅏ'..='ㅣ' => return self.read_hangul(),
            'a'..='z' | 'A'..='Z' | '_' => return self.read_ascii(),
            ch if is_japanese_name_start(ch) => {
                let raw = self.read_identifier_body();
                if let Some(block) = self.read_j1_madang_if_block(start, raw) {
                    return block;
                }
                return Ok(self.japanese_name_token(start, raw));
            }
            ':' => {
                self.advance();
                if self.peek_char() == Some('=') {
                    self.advance();
                    TokenKind::Define
                } else {
                    TokenKind::Colon
                }
            }
            '=' => {
                self.advance();
                if self.peek_char() == Some(':') && self.peek_ahead(1) == Some('=') {
                    self.advance();
                    self.advance();
                    TokenKind::RelationEq
                } else if self.peek_char() == Some('=') {
                    self.advance();
                    TokenKind::EqEq
                } else {
                    TokenKind::Equals
                }
            }
            '<' => {
                self.advance();
                match self.peek_char() {
                    Some('=') => {
                        self.advance();
                        TokenKind::LtEq
                    }
                    Some('-') => {
                        self.advance();
                        TokenKind::Arrow
                    }
                    Some('<') => {
                        self.advance();
                        if self.peek_char() == Some('-') {
                            self.advance();
                            TokenKind::PersistentDependencyArrow
                        } else {
                            return Err(LexError::new(start, "<<-"));
                        }
                    }
                    Some('~') => {
                        self.advance();
                        if self.peek_char() == Some('~') {
                            self.advance();
                            TokenKind::RendezvousLeftArrow
                        } else {
                            TokenKind::AsyncLeftArrow
                        }
                    }
                    _ => TokenKind::Lt,
                }
            }
            '>' => {
                self.advance();
                if self.peek_char() == Some('=') {
                    self.advance();
                    TokenKind::GtEq
                } else {
                    TokenKind::Gt
                }
            }
            '@' => {
                self.advance();
                TokenKind::At
            }
            '~' => {
                if self.peek_ahead(1) == Some('~') && self.peek_ahead(2) == Some('>') {
                    self.advance();
                    self.advance();
                    self.advance();
                    TokenKind::DoubleArrow
                } else if self.peek_ahead(1) == Some('>') {
                    self.advance();
                    self.advance();
                    TokenKind::AsyncRightArrow
                } else {
                    return Ok(self.read_tilde_token());
                }
            }
            '!' => {
                self.advance();
                if self.peek_char() == Some('=') {
                    self.advance();
                    TokenKind::NotEq
                } else {
                    TokenKind::Bang
                }
            }
            '&' => {
                self.advance();
                if self.peek_char() == Some('&') {
                    self.advance();
                    TokenKind::And
                } else {
                    return Err(LexError::new(start, "Gate0: '&'는 예약 기호입니다"));
                }
            }
            '[' => {
                self.advance();
                TokenKind::LBracket
            }
            ']' => {
                self.advance();
                TokenKind::RBracket
            }
            '|' => {
                self.advance();
                if self.peek_char() == Some('|') {
                    self.advance();
                    TokenKind::Or
                } else {
                    TokenKind::Pipe
                }
            }
            '.' => {
                if self.peek_ahead(1) == Some('.') {
                    self.advance();
                    self.advance();
                    if self.peek_char() == Some('=') {
                        self.advance();
                        TokenKind::DotDotEq
                    } else if self.peek_char() == Some('<') && self.peek_ahead(1) != Some('-') {
                        // 끝을 뺀 범위 `0..<3`. `..<-`는 넣기 화살표와 헷갈리므로 받지 않는다.
                        self.advance();
                        TokenKind::DotDot
                    } else {
                        TokenKind::DotDot
                    }
                } else {
                    self.advance();
                    TokenKind::Dot
                }
            }
            ',' => {
                self.advance();
                TokenKind::Comma
            }
            '(' => {
                self.advance();
                TokenKind::LParen
            }
            ')' => {
                self.advance();
                TokenKind::RParen
            }
            '{' => {
                self.advance();
                TokenKind::LBrace
            }
            '}' => {
                self.advance();
                TokenKind::RBrace
            }
            '+' => {
                self.advance();
                if self.peek_char() == Some('<') && self.peek_ahead(1) == Some('-') {
                    self.advance();
                    self.advance();
                    TokenKind::PlusArrow
                } else if self.peek_char() == Some('=') {
                    self.advance();
                    TokenKind::PlusEqual
                } else {
                    TokenKind::Plus
                }
            }
            '-' => {
                self.advance();
                if self.peek_char() == Some('-') && self.peek_ahead(1) == Some('>') {
                    self.advance();
                    self.advance();
                    TokenKind::TypeArrow
                } else if self.peek_char() == Some('>') {
                    self.advance();
                    TokenKind::RightArrow
                } else if self.peek_char() == Some('<') && self.peek_ahead(1) == Some('-') {
                    self.advance();
                    self.advance();
                    TokenKind::MinusArrow
                } else if self.peek_char() == Some('=') {
                    self.advance();
                    TokenKind::MinusEqual
                } else {
                    TokenKind::Minus
                }
            }
            '√' => {
                self.advance();
                TokenKind::ExactSqrt
            }
            '*' => {
                self.advance();
                TokenKind::Star
            }
            '/' => {
                self.advance();
                TokenKind::Slash
            }
            '%' => {
                self.advance();
                TokenKind::Percent
            }
            '^' => {
                self.advance();
                TokenKind::Caret
            }
            _ => {
                let ch = self.peek_char();
                self.advance();
                return Err(LexError::new(start, match ch.and_then(halfwidth_syntax) {
                    Some(syntax) => format!("알 수 없는 문자: `{}`를 `{syntax}`로 바꿔 주세요", &self.source[start..self.pos]),
                    None => "알 수 없는 문자".to_string(),
                }));
            }
        };
        Ok(Token {
            kind,
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        })
    }

    fn read_hangul(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        let text = self.read_identifier_body();
        if let Some(block) = self.read_j1_madang_if_block(start, text) {
            return block;
        }
        if text.chars().any(is_japanese_name_start) {
            return Ok(self.japanese_name_token(start, text));
        }
        if text == "글무늬" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_template_block(start);
            }
            self.pos = checkpoint;
        }
        if text == "바이트열" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_bytes_literal(start);
            }
            self.pos = checkpoint;
        }
        if text == "수식" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_formula_block(start);
            }
            self.pos = checkpoint;
        }
        if text == "세움" || text == "세움씨" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_assertion_block(start);
            }
            self.pos = checkpoint;
        }
        if text == "상태머신" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_state_machine_block(start);
            }
            self.pos = checkpoint;
        }
        if text == "보개마당" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_bogae_madang_block(start, false);
            }
            self.pos = checkpoint;
        }
        if text == "보개장면" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_bogae_madang_block(start, true);
            }
            self.pos = checkpoint;
        }
        if text == "짜임" || text == "구성" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_jjaim_block(start);
            }
            self.pos = checkpoint;
        }
        let mut lexeme = text.to_string();
        if let Some(canon) = self.dialect.canonicalize_keyword(text) {
            lexeme = canon.to_string();
        }
        if lexeme == "입력키" || lexeme == "찾기" || lexeme == "글바꾸기" || lexeme == "충돌"
        {
            if let Some(suffix) = self.peek_char() {
                let can_use_suffix = matches!(suffix, '?' | '!')
                    && !(suffix == '?' && self.peek_ahead(1) == Some('?'))
                    && !self.peek_ahead(1).map(is_ident_continue).unwrap_or(false)
                    && !(lexeme == "찾기" && suffix == '!')
                    && !(lexeme == "글바꾸기" && suffix == '?')
                    && !(lexeme == "충돌" && suffix == '!');
                if can_use_suffix {
                    lexeme.push(suffix);
                    self.advance();
                }
            }
        }
        if let Some(kind) = keyword_kind_for(&lexeme) {
            // V25 reads the exact spelling `샘` as a name, never its aliases.
            let raw = if kind == TokenKind::KwSam { text.to_string() } else { lexeme };
            return Ok(Token {
                kind,
                span: Span::new(start, self.pos),
                raw,
            });
        }
        self.append_prime_derivative_suffix(&mut lexeme);

        let josa_list = [
            "에게서",
            "를",
            "을",
            "가",
            "이",
            "은",
            "는",
            "에게",
            "의",
            "로",
            "으로",
            "와",
            "과",
            "에",
            "에서",
            "부터",
            "까지",
            "마다",
            "도",
            "만",
            "뿐",
            "밖에",
            "처럼",
            "보다",
            "한테",
        ];
        if josa_list.iter().any(|j| *j == lexeme.as_str()) {
            return Ok(Token {
                kind: TokenKind::Josa(lexeme.clone()),
                span: Span::new(start, self.pos),
                raw: lexeme,
            });
        }
        Ok(Token {
            kind: TokenKind::Ident(lexeme.clone()),
            span: Span::new(start, self.pos),
            raw: lexeme,
        })
    }

    fn read_bytes_literal(&mut self, start: usize) -> Result<Token, LexError> {
        self.advance();
        self.skip_whitespace();
        let mut bytes = Vec::new();
        if self.peek_char() != Some('}') {
            loop {
                let item_start = self.pos;
                if self.peek_char() != Some('0') || self.peek_ahead(1) != Some('x') {
                    return Err(LexError::new(item_start, "E_BYTES_LITERAL_INVALID: 0x와 두 자리 16진수가 필요합니다"));
                }
                self.advance(); self.advance();
                let mut byte = 0u8;
                for _ in 0..2 {
                    let Some(digit) = self.peek_char().filter(|c| c.is_ascii_hexdigit()) else {
                        return Err(LexError::new(item_start, "E_BYTES_LITERAL_INVALID: 두 자리 16진수가 필요합니다"));
                    };
                    // F5-GA[BYTE-HEX]: 같은 digit을 ASCII 16진수로 걸렀으므로 변환은 Some이다. 두 자리 누적값도 255를 넘지 않는다.
                    byte = byte * 16 + digit.to_digit(16).unwrap() as u8;
                    self.advance();
                }
                bytes.push(byte);
                self.skip_whitespace();
                if self.peek_char() == Some('}') { break; }
                if self.peek_char() != Some(',') {
                    return Err(LexError::new(self.pos, "E_BYTES_LITERAL_INVALID: 쉼표 또는 닫는 중괄호가 필요합니다"));
                }
                self.advance(); self.skip_whitespace();
            }
        }
        if self.peek_char() != Some('}') {
            return Err(LexError::new(start, "E_BYTES_LITERAL_INVALID: 바이트열이 닫히지 않았습니다"));
        }
        self.advance();
        Ok(Token { kind: TokenKind::BytesLit(bytes), span: Span::new(start, self.pos), raw: self.source[start..self.pos].into() })
    }

    fn read_number(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        self.pos += scan_decimal_prefix(self.source[start..].chars(), true);
        let exponent = self.source[self.pos..].strip_prefix('e').and_then(|tail| {
            let digits = tail.strip_prefix(['+', '-']).unwrap_or(tail);
            let sign_bytes = tail.len() - digits.len();
            let count = digits.bytes().take_while(u8::is_ascii_digit).count();
            (count != 0).then_some(1 + sign_bytes + count)
        });
        if let Some(bytes) = exponent {
            self.pos += bytes;
        }
        let raw = &self.source[start..self.pos];
        let kind = if exponent.is_some() || raw.contains('.') {
            TokenKind::Float(raw.to_string())
        } else {
            let digits = raw.trim_start_matches('0');
            TokenKind::Integer(if digits.is_empty() { "0".into() } else { digits.into() })
        };
        Ok(Token {
            kind,
            span: Span::new(start, self.pos),
            raw: raw.to_string(),
        })
    }

    fn read_string(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        self.advance();
        let mut c = String::new();
        let mut closed = false;
        while let Some(ch) = self.peek_char() {
            if ch == '"' {
                self.advance();
                closed = true;
                break;
            }
            if ch == '\\' {
                self.advance();
                c.push_str(&self.read_string_escape(start)?);
                continue;
            }
            self.advance();
            // Same line-ending rule as normalize_raw_template: the file's line
            // ending must not become part of the text.
            if ch == '\r' {
                if self.peek_char() == Some('\n') { self.advance(); }
                c.push('\n');
            } else {
                c.push(ch);
            }
        }
        if !closed {
            return Err(LexError::new(start, "문자열이 닫히지 않았습니다"));
        }
        Ok(Token {
            kind: TokenKind::StringLit(c),
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        })
    }

    fn read_string_escape(&mut self, start: usize) -> Result<String, LexError> {
        let (value, bytes, _) = scan_text_escape(self.source[self.pos..].chars())
            .map_err(|error| match error {
                TextEscapeError::End => LexError::new(self.pos, "문자열 종료"),
                TextEscapeError::Unknown(other) =>
                    LexError::new(self.pos, &format!("알 수 없는 글 이스케이프: \\{}", other)),
                TextEscapeError::UnterminatedMarkup =>
                    LexError::new(start, "콘솔 표지 본문이 닫히지 않았습니다"),
            })?;
        self.pos += bytes;
        Ok(value)
    }

    fn read_atom(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        self.advance();
        while let Some(ch) = self.peek_char() {
            if matches!(ch, '가'..='힣' | 'a'..='z' | '0'..='9' | '_') {
                self.advance();
            } else {
                break;
            }
        }
        Ok(Token {
            kind: TokenKind::Atom(self.source[start + 1..self.pos].to_string()),
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        })
    }

    fn read_line_pragma(&mut self) -> Token {
        let start = self.pos;
        self.advance(); // '#'
        let (text, byte_count, _) = scan_line_pragma(self.source[self.pos..].chars());
        self.pos += byte_count;
        Token {
            kind: TokenKind::Pragma(text),
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        }
    }

    fn read_variable(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        self.advance();
        while let Some(ch) = self.peek_char() {
            if matches!(ch, '가'..='힣' | 'a'..='z' | '0'..='9' | '_') {
                self.advance();
            } else {
                break;
            }
        }
        Ok(Token {
            kind: TokenKind::Variable(self.source[start + 1..self.pos].to_string()),
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        })
    }

    fn read_nuance(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        self.advance(); // '$'
        if self.peek_char() == Some('!') {
            return Err(LexError::new(
                start,
                "E_V1_MOOD_UNSUPPORTED: `$!` 말결은 언어 사양에 있으나 아직 실행할 수 없습니다",
            ));
        }
        // An owner-scoped branch uses the same admitted name characters as
        // its declaring source. The sigil still denotes a branch, not a word
        // in the surrounding language vocabulary.
        let raw = self.read_identifier_body();
        if raw.is_empty() {
            return Err(LexError::new(start, "Gate0: '$' 뒤에는 갈래 이름이 필요합니다"));
        }
        let canonical = |name: &str| {
            if name.chars().any(is_japanese_name_start) {
                name.nfc().collect()
            } else {
                name.to_owned()
            }
        };
        if let Some(name) = raw
            .strip_suffix("이면")
            .filter(|name| !self.local_state_names && !name.is_empty())
        {
            // Compute the tail's offset before NFC, using the original bytes.
            let tail_start = start + 1 + name.len();
            self.pending = Some(Token {
                kind: TokenKind::KwMajeumyeon,
                span: Span::new(tail_start, tail_start + "이면".len()),
                raw: "이면".to_string(),
            });
            return Ok(Token {
                kind: TokenKind::BranchRole(canonical(name)),
                span: Span::new(start, tail_start),
                raw: self.source[start..tail_start].to_string(),
            });
        }
        Ok(Token {
            kind: TokenKind::BranchRole(canonical(raw)),
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        })
    }

    fn read_template_block(&mut self, start: usize) -> Result<Token, LexError> {
        self.advance(); // consume '{'
        let (body, bytes, _) = scan_raw_template_body(self.source[self.pos..].chars())
            .ok_or_else(|| LexError::new(start, "글무늬 블록이 닫히지 않았습니다"))?;
        self.pos += bytes + 1; // include the outer close in the token
        Ok(Token {
            kind: TokenKind::TemplateBlock(body),
            span: Span::new(start, self.pos),
            raw: self.source[start..self.pos].to_string(),
        })
    }

    fn read_bogae_madang_block(
        &mut self,
        start: usize,
        legacy_alias: bool,
    ) -> Result<Token, LexError> {
        self.advance(); // consume '{'
        let mut depth = 1usize;
        let mut body = String::new();
        while let Some(ch) = self.peek_char() {
            if ch == '{' {
                depth += 1;
                body.push(ch);
                self.advance();
                continue;
            }
            if ch == '}' {
                depth = depth.saturating_sub(1);
                self.advance();
                if depth == 0 {
                    let end = self.pos;
                    return Ok(Token {
                        kind: if legacy_alias {
                            TokenKind::BogeaJangmyeonBlock(body)
                        } else {
                            TokenKind::BogeaMadangBlock(body)
                        },
                        span: Span::new(start, end),
                        raw: self.source[start..end].to_string(),
                    });
                }
                body.push('}');
                continue;
            }
            body.push(ch);
            self.advance();
        }
        Err(LexError::new(start, "보개마당 블록이 닫히지 않았습니다"))
    }

    // The view-stage body is an opaque, view-only block in the existing
    // grammar. Resolve its registered J1 header only in the block position;
    // the same spelling remains an ordinary name elsewhere.
    fn read_j1_madang_if_block(&mut self, start: usize, word: &str) -> Option<Result<Token, LexError>> {
        self.j1_profile.as_ref()?;
        let (current, retired) = crate::dialect::j1_role_term("보개마당")
            .expect("the J1 view-stage header is registered");
        if word != current && retired != Some(word) && !matches!(word, "보개마당" | "보개장면") {
            return None;
        }
        let name_end = self.pos;
        self.skip_inline_whitespace();
        if self.peek_char() != Some('{') {
            self.pos = name_end;
            return None;
        }
        let block = self.read_bogae_madang_block(start, false);
        // A brace immediately after a user name can declare callable stems.
        // A following colon belongs to that declaration, not a view stage.
        if block.is_ok() && self.peek_non_ws_char() == Some(':') {
            self.pos = name_end;
            return None;
        }
        if word == current {
            return Some(block);
        }
        self.rejected_j1_word_end = Some(name_end);
        let message = if retired == Some(word) {
            format!("E_J1_RETIRED_TERM: 「{word}」は「{current}」に変わりました")
        } else {
            format!("E_J1_UNREGISTERED_SURFACE: 「{word}」は日本語の基本語として登録されていません。「{current}」を使ってください（보개마당）")
        };
        Some(Err(LexError::new(start, &message)))
    }

    fn read_formula_block(&mut self, start: usize) -> Result<Token, LexError> {
        self.advance(); // consume '{'
        let mut depth = 1usize;
        let mut body = String::new();
        while let Some(ch) = self.peek_char() {
            if ch == '{' {
                depth += 1;
                body.push(ch);
                self.advance();
                continue;
            }
            if ch == '}' {
                depth = depth.saturating_sub(1);
                self.advance();
                if depth == 0 {
                    let end = self.pos;
                    return Ok(Token {
                        kind: TokenKind::FormulaBlock(body),
                        span: Span::new(start, end),
                        raw: self.source[start..end].to_string(),
                    });
                }
                body.push('}');
                continue;
            }
            body.push(ch);
            self.advance();
        }
        Err(LexError::new(start, "수식 블록이 닫히지 않았습니다"))
    }

    fn read_assertion_block(&mut self, start: usize) -> Result<Token, LexError> {
        self.advance(); // consume '{'
        let mut depth = 1usize;
        let mut body = String::new();
        while let Some(ch) = self.peek_char() {
            if ch == '{' {
                depth += 1;
                body.push(ch);
                self.advance();
                continue;
            }
            if ch == '}' {
                depth = depth.saturating_sub(1);
                self.advance();
                if depth == 0 {
                    let end = self.pos;
                    return Ok(Token {
                        kind: TokenKind::AssertionBlock(body),
                        span: Span::new(start, end),
                        raw: self.source[start..end].to_string(),
                    });
                }
                body.push('}');
                continue;
            }
            body.push(ch);
            self.advance();
        }
        Err(LexError::new(start, "세움 블록이 닫히지 않았습니다"))
    }

    fn read_state_machine_block(&mut self, start: usize) -> Result<Token, LexError> {
        self.advance(); // consume '{'
        let body_start = self.pos;
        let mut depth = 1usize;
        while let Some(ch) = self.peek_char() {
            match ch {
                '"' => { self.read_string()?; }
                '/' if self.peek_ahead(1) == Some('/') => self.skip_whitespace(),
                '{' => { depth += 1; self.advance(); }
                '}' => {
                    let close = self.pos;
                    depth -= 1;
                    self.advance();
                    if depth == 0 {
                        return Ok(Token {
                            kind: TokenKind::StateMachineBlock(self.source[body_start..close].to_owned()),
                            span: Span::new(start, self.pos),
                            raw: self.source[start..self.pos].to_owned(),
                        });
                    }
                }
                _ => self.advance(),
            }
        }
        Err(LexError::new(start, "상태머신 블록이 닫히지 않았습니다"))
    }

    fn read_jjaim_block(&mut self, start: usize) -> Result<Token, LexError> {
        self.advance(); // consume '{'
        let mut depth = 1usize;
        let mut body = String::new();
        while let Some(ch) = self.peek_char() {
            if ch == '{' {
                depth += 1;
                body.push(ch);
                self.advance();
                continue;
            }
            if ch == '}' {
                depth = depth.saturating_sub(1);
                self.advance();
                if depth == 0 {
                    let end = self.pos;
                    return Ok(Token {
                        kind: TokenKind::JjaimBlock(body),
                        span: Span::new(start, end),
                        raw: self.source[start..end].to_string(),
                    });
                }
                body.push('}');
                continue;
            }
            body.push(ch);
            self.advance();
        }
        Err(LexError::new(start, "짜임 블록이 닫히지 않았습니다"))
    }

    fn read_identifier_body(&mut self) -> &'a str {
        let start = self.pos;
        let mut after_kana = false;
        while let Some(ch) = self.peek_char() {
            let continuation = self.pos > start
                && (matches!(ch, 'ー' | '々' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ')
                    || after_kana && matches!(ch, '\u{3099}' | '\u{309a}'));
            if !is_ident_continue(ch) && !is_japanese_name_start(ch) && !continuation {
                break;
            }
            self.advance();
            after_kana = is_kana_letter(ch);
        }
        &self.source[start..self.pos]
    }

    fn japanese_name_token(&self, start: usize, raw: &str) -> Token {
        let kind = if self.j1_profile.is_some() && matches!(raw, "に" | "を") {
            TokenKind::Josa(raw.into())
        } else {
            TokenKind::Ident(raw.nfc().collect())
        };
        Token { kind, raw: raw.into(), span: Span::new(start, self.pos) }
    }

    fn read_ascii(&mut self) -> Result<Token, LexError> {
        let start = self.pos;
        let text = self.read_identifier_body();
        if let Some(block) = self.read_j1_madang_if_block(start, text) {
            return block;
        }
        if text.chars().any(is_japanese_name_start) {
            return Ok(self.japanese_name_token(start, text));
        }
        let mut lexeme = text.to_string();
        if let Some(canon) = self.dialect.canonicalize_keyword(text) {
            lexeme = canon.to_string();
        }
        if lexeme == "짜임" {
            let checkpoint = self.pos;
            self.skip_inline_whitespace();
            if self.peek_char() == Some('{') {
                return self.read_jjaim_block(start);
            }
            self.pos = checkpoint;
        }
        if let Some(kind) = keyword_kind_for(&lexeme) {
            // V25 reads the exact spelling `샘` as a name, never its aliases.
            let raw = if kind == TokenKind::KwSam { text.to_string() } else { lexeme };
            return Ok(Token {
                kind,
                span: Span::new(start, self.pos),
                raw,
            });
        }
        self.append_prime_derivative_suffix(&mut lexeme);
        Ok(Token {
            kind: TokenKind::Ident(lexeme.clone()),
            span: Span::new(start, self.pos),
            raw: lexeme,
        })
    }

    fn append_prime_derivative_suffix(&mut self, lexeme: &mut String) {
        let suffix = prime_derivative_suffix_len(self.source[self.pos..].chars());
        lexeme.push_str(&self.source[self.pos..self.pos + suffix]);
        self.pos += suffix;
    }

    fn try_read_sym3_token(&mut self) -> Option<Token> {
        let start = self.pos;
        let symbol_tokens: Vec<String> = self.dialect.symbol_tokens().to_vec();
        for token in symbol_tokens.iter() {
            if self.starts_with(token) {
                if let Some(canon) = self.dialect.canonicalize_symbol(token) {
                    if let Some(kind) = keyword_kind_for(canon) {
                        self.advance_str(token);
                        return Some(Token {
                            kind,
                            span: Span::new(start, self.pos),
                            raw: token.to_string(),
                        });
                    }
                }
            }
        }
        None
    }

    fn read_tilde_token(&mut self) -> Token {
        let start = self.pos;
        self.advance();
        let tail_start = self.pos;
        let mut paren_depth = 0usize;
        while let Some(ch) = self.peek_char() {
            if ch == '(' {
                paren_depth += 1;
                self.advance();
                continue;
            }
            if ch == ')' {
                if paren_depth == 0 {
                    break;
                }
                paren_depth -= 1;
                self.advance();
                continue;
            }
            if is_josa_tail_char(ch) {
                self.advance();
            } else {
                break;
            }
        }
        if self.pos > tail_start {
            let tail = self.source[tail_start..self.pos].to_string();
            let span = Span::new(tail_start, self.pos);
            self.pending = Some(Token {
                kind: TokenKind::Josa(tail.clone()),
                span,
                raw: tail,
            });
        }
        Token {
            kind: TokenKind::Tilde,
            span: Span::new(start, start + 1),
            raw: "~".to_string(),
        }
    }

    /// RD-251 authoring records share the source custody of comments but
    /// retain their exact authored bytes for the reparseable formatter.
    pub(crate) fn authoring_note_spans(source: &'a str) -> Result<Vec<Span>, LexError> {
        let mut lexer = if source.lines().next() == Some(JA.header) {
            let profile = crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE)
                .expect("registered J1 source profile");
            Self::with_j1_profile(source, profile)?
        } else { Self::new(source) };
        lexer.tokenize()?;
        Ok(lexer.authoring_notes)
    }

    /// 원문의 도움말 블록. 원문을 쪼갤 수 없으면 비어 있고, 그 까닭은 보통 길이 알린다.
    pub(crate) fn help_blocks(source: &'a str) -> Vec<crate::help_block::HelpBlock> {
        if !source.contains("도움말") || source.lines().next() == Some(JA.header) { return Vec::new(); }
        let mut lexer = Self::new(source);
        match lexer.tokenize() { Ok(_) => lexer.help_blocks, Err(_) => Vec::new() }
    }

    fn authored_note_end(&self) -> Option<usize> {
        let rest = self.source.get(self.pos..)?;
        if !(rest.starts_with("??") || rest.starts_with("!!")) { return None; }
        let content = &rest[2..];
        if content.starts_with('{') {
            let mut depth = 0usize;
            for (offset, ch) in content.char_indices() {
                if ch == '{' { depth += 1; }
                if ch == '}' {
                    depth -= 1;
                    if depth == 0 { return Some(self.pos + 2 + offset + ch.len_utf8()); }
                }
            }
            // An incomplete delimiter remains a source-syntax diagnostic.
            None
        } else if content.starts_with([' ', '\t']) {
            Some(self.pos + 2 + content.find(['\r', '\n']).unwrap_or(content.len()))
        } else {
            None
        }
    }

    fn skip_whitespace(&mut self) {
        // 도움말은 닫는 중괄호 뒤에만 온다. 다른 자리의 `도움말`은 이름이다.
        let after_brace = self.j1_profile.is_none() && self.source[..self.pos].ends_with('}');
        loop {
            while let Some(ch) = self.peek_char() {
                if ch.is_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if let Some(end) = self.authored_note_end() {
                self.authoring_notes.push(Span::new(self.pos, end));
                self.pos = end;
                continue;
            }
            if after_brace && crate::help_block::starts_at(self.source, self.pos) {
                match crate::help_block::read(self.source, self.pos) {
                    Ok(help) => {
                        self.pos = help.span.end;
                        self.help_blocks.push(help);
                        continue;
                    }
                    Err(error) => {
                        self.help_error = Some(LexError::new(error.pos, error.message));
                        self.pos = self.source.len();
                        break;
                    }
                }
            }
            if self.peek_char() == Some('/') && self.peek_ahead(1) == Some('/') {
                while let Some(ch) = self.peek_char() {
                    self.advance();
                    if matches!(ch, '\n' | '\r') {
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }

    fn skip_inline_whitespace(&mut self) {
        while let Some(ch) = self.peek_char() {
            if matches!(ch, ' ' | '\t' | '\r' | '\u{feff}') {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn is_line_directive_start(&self) -> bool {
        is_line_pragma_prefix(self.source[..self.pos].chars())
    }

    fn starts_with(&self, s: &str) -> bool {
        self.source[self.pos..].starts_with(s)
    }

    fn advance_str(&mut self, s: &str) {
        self.pos += s.len();
    }

    fn peek_char(&self) -> Option<char> {
        self.source[self.pos..].chars().next()
    }
    fn peek_ahead(&self, n: usize) -> Option<char> {
        self.source[self.pos..].chars().nth(n)
    }
    fn peek_non_ws_char(&self) -> Option<char> {
        let mut idx = self.pos;
        while idx < self.source.len() {
            let ch = self.source[idx..].chars().next()?;
            if !ch.is_whitespace() {
                return Some(ch);
            }
            idx += ch.len_utf8();
        }
        None
    }

    fn advance(&mut self) {
        if let Some(ch) = self.peek_char() {
            self.pos += ch.len_utf8();
        }
    }
    fn is_eof(&self) -> bool {
        self.pos >= self.source.len()
    }
}

fn is_josa_tail_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '-'
}

// RD-482 B⑤. Use only the kana and unified Han ranges, intersected with the
// Unicode 17 XID table. Compatibility normalization is not name admission.
pub(crate) fn is_japanese_name_start(ch: char) -> bool {
    is_kana_letter(ch)
        || (matches!(ch, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
            | '\u{20000}'..='\u{2ee5f}' | '\u{30000}'..='\u{3347f}')
            && unicode_ident::is_xid_start(ch))
}

pub(crate) fn is_registered_j1_name(text: &str) -> bool {
    if text.len() > 128 || !unicode_normalization::is_nfc(text)
        || matches!(text, "に" | "を" | "から") || [JA.function, JA.show, JA.yes, JA.no].contains(&text)
        // `整数`는 씨 이름이면서 이미 등록된 셈씨 이름이다.
        || text != JA.integer && crate::ddl::public_ddl_type_name(text).is_some()
    {
        return false;
    }
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return false };
    if !(first.is_ascii_alphabetic() || first == '_' || is_japanese_name_start(first)) {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || is_japanese_name_start(c)
        || matches!(c, 'ー' | '々' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ'))
}

fn is_kana_letter(ch: char) -> bool {
    matches!(ch, '\u{3041}'..='\u{3096}' | '\u{309f}' | '\u{30a1}'..='\u{30fa}'
        | '\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{1aff0}'..='\u{1b16f}')
        && unicode_ident::is_xid_start(ch)
}

pub(crate) fn is_ident_continue(ch: char) -> bool {
    matches!(
        ch,
        '가'..='힣' | 'ㄱ'..='ㅎ' | 'ㅏ'..='ㅣ' | 'a'..='z' | 'A'..='Z' | '0'..='9' | '_'
    )
}

/// 편집기용 한국어 렉서 키워드의 정본 철자입니다. 별칭은 포함하지 않습니다.
///
/// 말씨 표의 `ko_canon`과 렉서 고유 키워드를 투영합니다. 같은 토큰 종류라도
/// 정본 역할이 다른 철자(예: `맞으면`, `이면`)는 각각 남깁니다.
/// 이 목록은 예약어·표준 함수 전체나 위치별 구문 수용 여부를 뜻하지 않습니다.
/// 소비자는 원문 문맥과 명시적 후보 채택 정책을 별도로 적용해야 합니다.
pub const CANONICAL_LEXER_KEYWORDS: &[&str] = &[
    "이름씨", "움직씨", "셈씨", "이음씨", "흐름씨", "갈래씨", "고름씨", "맞물림씨",
    "샘", "그리고", "또는", "만약", "이라면", "일때", "아니면", "되풀이", "동안",
    "대해", "멈추기", "건너뛰기", "되돌림", "톺아보기", "해보고", "고르기", "맞으면",
    "이면", "바탕으로", "다짐하고", "해서", "늘지켜보고", "보여주기", "덩이", "미루기",
];

/// `(글, 수)짝맞춤`: the closing parenthesis touches the type it is applied to.
fn type_argument(tokens: &[Token], index: usize) -> bool {
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(index + 1) {
        match token.kind {
            TokenKind::LParen => depth += 1,
            TokenKind::RParen if depth > 0 => depth -= 1,
            TokenKind::RParen => return tokens.get(at + 1).is_some_and(|next|
                matches!(next.kind, TokenKind::Ident(_)) && next.span.start == token.span.end),
            TokenKind::LBrace | TokenKind::RBrace | TokenKind::Dot | TokenKind::Eof => return false,
            _ => {}
        }
    }
    false
}

/// `빵 := (칸: 배열)`: a word after `:` is a value when the parenthesis is a
/// pack. A parameter list is followed by the callable's name and `:`, and a
/// function type has an arrow.
fn field_value(tokens: &[Token], index: usize) -> bool {
    if index < 3 || !matches!(tokens[index - 3].kind, TokenKind::LParen | TokenKind::Comma) { return false; }
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(index + 1) {
        match token.kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
            TokenKind::RParen if depth == 0 => {
                let mut after = at + 1;
                while tokens.get(after + 1).is_some_and(|next| matches!(next.kind, TokenKind::Dot))
                    && tokens.get(after + 2).is_some_and(|next| matches!(next.kind, TokenKind::Ident(_)))
                    && tokens[after].span.end == tokens[after + 1].span.start { after += 2; }
                return !tokens.get(after + 1).is_some_and(|next| matches!(next.kind, TokenKind::Colon));
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace if depth > 0 => depth -= 1,
            TokenKind::TypeArrow if depth == 0 => return false,
            TokenKind::Dot | TokenKind::Eof if depth == 0 => return false,
            _ => {}
        }
    }
    false
}

/// `값들:(바른수) 배열`: the parenthesis before the word holds type arguments
/// when, going outward, it stands where a type is written after `:`.
fn type_with_arguments(tokens: &[Token], index: usize) -> bool {
    let is_close = |at: usize| matches!(tokens[at].kind, TokenKind::RParen);
    if index == 0 || !is_close(index - 1) { return false; }
    let mut depth = 0usize;
    for at in (0..index).rev() {
        match tokens[at].kind {
            TokenKind::RParen => depth += 1,
            TokenKind::LParen => {
                depth = depth.saturating_sub(1);
                if depth == 0 && at > 0 && matches!(tokens[at - 1].kind, TokenKind::Colon) { return true; }
            }
            TokenKind::LBrace | TokenKind::RBrace | TokenKind::Dot | TokenKind::Define
            | TokenKind::Colon if depth == 0 => return false,
            _ => {}
        }
    }
    false
}

fn keyword_kind_for(canon: &str) -> Option<TokenKind> {
    match canon {
        "이름씨" => Some(TokenKind::KwImeumssi),
        "움직씨" => Some(TokenKind::KwUmjikssi),
        "값함수" => None,
        "셈씨" => Some(TokenKind::KwSemssi),
        "이음씨" => Some(TokenKind::KwIeumssi),
        "흐름씨" => Some(TokenKind::KwHeureumssi),
        "갈래씨" | "고름씨" => Some(TokenKind::KwGallaessi),
        "관계씨" | "맞물림씨" => Some(TokenKind::KwRelationssi),
        "샘" => Some(TokenKind::KwSam),
        "그리고" => Some(TokenKind::And),
        "또는" => Some(TokenKind::Or),
        "만약" => Some(TokenKind::KwManyak),
        "이라면" => Some(TokenKind::KwIramyeon),
        "일때" => Some(TokenKind::KwIlttae),
        "아니면" | "아니라면" => Some(TokenKind::KwAniramyeon),
        "되풀이" | "반복" => Some(TokenKind::KwBanbok),
        "동안" => Some(TokenKind::KwDongan),
        "대해" => Some(TokenKind::KwDaehae),
        "멈추기" => Some(TokenKind::KwMeomchugi),
        "건너뛰기" => Some(TokenKind::KwGeonneottwigi),
        "되돌림" | "반환" | "돌려줘" => Some(TokenKind::KwDollyeojwo),
        "톺아보기" | "감사" => Some(TokenKind::KwTolabogi),
        "해보고" => Some(TokenKind::KwHaebogo),
        "안되면" => Some(TokenKind::KwAndoemyeon),
        "고르기" => Some(TokenKind::KwGoreugi),
        "맞으면" | "이면" => Some(TokenKind::KwMajeumyeon),
        "바탕으로" | "전제하에" => Some(TokenKind::KwJeonjehae),
        "다짐하고" | "보장하고" => Some(TokenKind::KwBojanghago),
        "해서" => Some(TokenKind::KwHaeseo),
        "늘지켜보고" => Some(TokenKind::KwNeuljikeobogo),
        "보여주기" => Some(TokenKind::KwBoyeojugi),
        "덩이" => Some(TokenKind::KwBeat),
        "미루기" => Some(TokenKind::KwReserve),
        _ => None,
    }
}

#[cfg(any(target_arch = "wasm32", test))]
fn check_web_bracket_depth(tokens: &[Token]) -> Result<(), LexError> {
    const LIMIT: usize = 128;
    let mut depth = 0usize;
    for token in tokens {
        match token.kind {
            TokenKind::LBracket => {
                depth += 1;
                if depth > LIMIT {
                    return Err(LexError::new(token.span.start, format!(
                        "E_WEB_BRACKET_DEPTH: 대괄호가 너무 깊습니다. 웹에서는 {LIMIT}겹까지 쓸 수 있습니다."
                    )));
                }
            }
            TokenKind::RBracket => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct LexError {
    pub pos: usize,
    pub message: String,
}
impl LexError {
    fn new(pos: usize, message: impl Into<String>) -> Self {
        Self {
            pos,
            message: message.into(),
        }
    }
}
impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "렉서 오류: {}", self.message)
    }
}
impl std::error::Error for LexError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_slots_close_before_text_brace_escapes() {
        for (tail, expected) in [
            ("안녕 {이름}}.", "안녕 {이름}"),
            ("{{이름}}}.", "{{이름}}"),
            ("{{{이름}}}}.", "{{{이름}}}"),
            ("{이름}}}}.", "{이름}}}"),
            ("{이름}{이름}}.", "{이름}{이름}"),
        ] {
            let (body, bytes, scalars) = scan_raw_template_body(tail.chars()).unwrap();
            assert_eq!(body, expected);
            assert_eq!(bytes, expected.len());
            assert_eq!(scalars, expected.chars().count());
            assert_eq!(&tail[bytes..], "}.");
        }
        assert!(scan_raw_template_body("안녕 {이름}".chars()).is_none());
        assert!(scan_raw_template_body("안녕 {이름".chars()).is_none());
    }

    #[test]
    fn attached_names_remain_whole_until_parser_resolution() {
        for (source, name) in [("살림마다 { }", "살림마다"), ("살림에 대해 { }", "살림에"),
            ("물차이 (값:바른수 --> 바른수) := 값.", "물차이"), ("철수에게서 (수:수)를 받으면 { }.", "철수에게서")] {
            let tokens = Lexer::new(source).tokenize().unwrap();
            assert_eq!(tokens[0].kind, TokenKind::Ident(name.to_owned()));
            assert_eq!(tokens[0].span.end, name.len());
        }
    }

    #[test]
    fn web_bracket_depth_counts_only_nested_tokens() {
        for depth in [128, 129] {
            let text = format!("{}1{} 보여주기.", "차림[".repeat(depth), "]".repeat(depth));
            let check = Lexer::new(&text).tokenize().and_then(|tokens| check_web_bracket_depth(&tokens));
            if depth == 128 {
                assert!(check.is_ok());
            } else {
                let error = check.unwrap_err();
                assert_eq!(error.pos, "차림[".len() * 128 + "차림".len());
                assert!(error.message.contains("128겹"));
            }
        }
        let text = format!("\"{}\" 보여주기. // {}\n{}", "[".repeat(200), "[".repeat(200), "차림[1] 보여주기. ".repeat(200));
        let tokens = Lexer::new(&text).tokenize().unwrap();
        assert!(check_web_bracket_depth(&tokens).is_ok());
    }

    #[test]
    fn line_start_hash_becomes_pragma_token() {
        let mut lexer = Lexer::new("#그래프(y축=x)\n살림.x <- 1.\n");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(matches!(tokens[0].kind, TokenKind::Pragma(_)));
        match &tokens[0].kind {
            TokenKind::Pragma(text) => assert_eq!(text, "그래프(y축=x)"),
            _ => unreachable!(),
        }
    }

    #[test]
    fn inline_hash_keeps_atom_token() {
        let mut lexer = Lexer::new("값 <- (#ascii) 수식{y=x}.");
        let tokens = lexer.tokenize().expect("tokenize");
        let has_ascii_atom = tokens
            .iter()
            .any(|token| matches!(&token.kind, TokenKind::Atom(text) if text == "ascii"));
        assert!(has_ascii_atom, "expected #ascii atom token");
    }

    #[test]
    fn english_keyword_is_only_active_under_en_dialect() {
        let mut ko = Lexer::new("if 참.\n");
        let ko_tokens = ko.tokenize().expect("tokenize");
        assert!(matches!(ko_tokens[0].kind, TokenKind::Ident(ref name) if name == "if"));

        let mut en = Lexer::new("#말씨: en\nif 참.\n");
        let en_tokens = en.tokenize().expect("tokenize");
        assert!(matches!(en_tokens[1].kind, TokenKind::KwIlttae));
    }

    #[test]
    fn unsupported_dialect_keeps_english_keyword_as_ident() {
        let mut lexer = Lexer::new("#말씨: xx\nif 참.\n");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(matches!(tokens[1].kind, TokenKind::Ident(ref name) if name == "if"));
    }

    #[test]
    fn map_lookup_optional_suffix_is_lexed_as_ident() {
        let mut lexer = Lexer::new("값 <- ((\"a\", 1) 짝맞춤, \"a\") 찾기?.\n");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "찾기?")));
    }

    #[test]
    fn string_replace_strict_suffix_is_lexed_as_ident() {
        let mut lexer = Lexer::new("값 <- (\"가\", 0, \"나\") 글바꾸기!.\n");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "글바꾸기!")));
    }

    #[test]
    fn double_arrow_uses_tilde_form() {
        let mut lexer = Lexer::new("왼 ~~> 오른.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::DoubleArrow)));
        let arrow = tokens
            .iter()
            .find(|token| matches!(token.kind, TokenKind::DoubleArrow))
            .expect("double arrow");
        assert_eq!(arrow.raw, "~~>");
    }

    #[test]
    fn function_type_arrow_uses_longest_match() {
        let mut lexer = Lexer::new("가씨 --> 나씨. 식 -> 자리.");
        let tokens = lexer.tokenize().expect("tokenize");
        let type_arrow = tokens
            .iter()
            .find(|token| matches!(token.kind, TokenKind::TypeArrow))
            .expect("type arrow");
        assert_eq!(type_arrow.raw, "-->");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::RightArrow)));
    }

    #[test]
    fn right_assignment_arrow_has_exact_two_byte_span() {
        let mut lexer = Lexer::new("3 -> 값.");
        let tokens = lexer.tokenize().expect("tokenize");
        let arrow = tokens
            .iter()
            .find(|token| matches!(token.kind, TokenKind::RightArrow))
            .expect("right assignment arrow");
        assert_eq!(arrow.raw, "->");
        assert_eq!(arrow.span, Span::new(2, 4));
    }

    #[test]
    fn assignment_arrow_token_family_keeps_longest_match_and_neighbors() {
        let mut lexer = Lexer::new("- > >= -<- +<- ~~> --> ->");
        let tokens = lexer.tokenize().expect("tokenize");
        let kinds: Vec<_> = tokens.iter().map(|token| &token.kind).collect();
        assert!(matches!(kinds[0], TokenKind::Minus));
        assert!(matches!(kinds[1], TokenKind::Gt));
        assert!(matches!(kinds[2], TokenKind::GtEq));
        assert!(matches!(kinds[3], TokenKind::MinusArrow));
        assert!(matches!(kinds[4], TokenKind::PlusArrow));
        assert!(matches!(kinds[5], TokenKind::DoubleArrow));
        assert!(matches!(kinds[6], TokenKind::TypeArrow));
        assert!(matches!(kinds[7], TokenKind::RightArrow));
        assert_eq!(tokens[6].raw, "-->");
        assert_eq!(tokens[7].raw, "->");
    }

    #[test]
    fn persistent_dependency_is_not_a_message_token() {
        let mut lexer = Lexer::new("왼 <<- 오른.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::PersistentDependencyArrow)));
        assert!(!tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::DoubleArrow)));
    }

    #[test]
    fn successor_delivery_arrows_have_distinct_tokens() {
        let mut lexer = Lexer::new("받는이 <~ 값. 값 ~> 받는이. 받는이 <~~ 값.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::AsyncLeftArrow)));
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::AsyncRightArrow)));
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::RendezvousLeftArrow)));
    }

    #[test]
    fn sender_filtered_typed_receive_tokens_preserve_exact_josa_boundary() {
        let tokens = Lexer::new("철수에게서 (받은수:수)를 받으면 { }.")
            .tokenize()
            .expect("tokenize");
        let kinds: Vec<_> = tokens.iter().map(|token| &token.kind).collect();
        assert!(matches!(&kinds[0], TokenKind::Ident(name) if name == "철수에게서"));
        assert!(matches!(&kinds[1], TokenKind::LParen));
        assert!(matches!(&kinds[2], TokenKind::Ident(name) if name == "받은수"));
        assert!(matches!(&kinds[3], TokenKind::Colon));
        assert!(matches!(&kinds[4], TokenKind::Ident(name) if name == "수"));
        assert!(matches!(&kinds[5], TokenKind::RParen));
        assert!(matches!(&kinds[6], TokenKind::Josa(josa) if josa == "를"));
        assert!(matches!(&kinds[7], TokenKind::Ident(name) if name == "받으면"));
    }

    #[test]
    fn bogae_madang_block_allows_space_before_lbrace() {
        let mut lexer = Lexer::new("보개마당 { #자막(\"테스트\"). }.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::BogeaMadangBlock(_))));
    }

    #[test]
    fn bogae_jangmyeon_alias_allows_space_before_lbrace() {
        let mut lexer = Lexer::new("보개장면 { #자막(\"테스트\"). }.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::BogeaJangmyeonBlock(_))));
    }

    #[test]
    fn jjaim_block_allows_space_before_lbrace() {
        let mut lexer = Lexer::new("짜임 { 상태 { x <- 0. }. }.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::JjaimBlock(_))));
    }

    #[test]
    fn guseong_alias_block_allows_space_before_lbrace() {
        let mut lexer = Lexer::new("구성 { 상태 { x <- 0. }. }.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::JjaimBlock(_))));
    }

    #[test]
    fn relation_eq_is_lexed_as_single_token() {
        let mut lexer = Lexer::new("a <- ((#ascii) 수식{x}) =:= ((#ascii) 수식{1}).");
        let tokens = lexer.tokenize().expect("tokenize");
        let relation = tokens
            .iter()
            .find(|token| matches!(token.kind, TokenKind::RelationEq))
            .expect("relation eq token");
        assert_eq!(relation.raw, "=:=");
    }

    #[test]
    fn ident_ending_with_josa_is_not_split_before_arithmetic_operator() {
        let mut lexer = Lexer::new("vx <- 초기속도 * cos_a.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "초기속도")));
        assert!(!tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Josa(ref name) if name == "도")));
    }

    #[test]
    fn ident_ending_with_josa_is_not_split_before_closing_paren() {
        let mut lexer = Lexer::new("(초기속도).");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "초기속도")));
        assert!(!tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Josa(ref name) if name == "도")));
    }

    #[test]
    fn ident_ending_with_josa_is_not_split_before_comparison_operator() {
        for operator in [">", ">=", "<", "<=", "==", "!="] {
            let source = format!("(변길이 {operator} 최대변길이)이면 {{}}.");
            let tokens = Lexer::new(&source).tokenize().expect("tokenize");
            assert!(tokens.iter().any(|token|
                matches!(&token.kind, TokenKind::Ident(name) if name == "변길이")),
                "비교 앞 이름의 조사 꼬리를 분리하면 안 됩니다: {operator}");
        }
    }

    #[test]
    fn mixed_ascii_korean_identifier_is_single_ident_token() {
        let mut lexer = Lexer::new("n목록 <- 1.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "n목록")));
    }

    #[test]
    fn prime_derivative_suffix_is_part_of_identifier() {
        let mut lexer = Lexer::new("위치' <- 위치''.");
        let tokens = lexer.tokenize().expect("tokenize");
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "위치'")));
        assert!(tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Ident(ref name) if name == "위치''")));
    }

    #[test]
    fn third_prime_derivative_marker_is_rejected_by_lexer() {
        let mut lexer = Lexer::new("위치''' <- 1.");
        let err = lexer.tokenize().expect_err("third prime must fail");
        assert_eq!(err.message, "알 수 없는 문자");
    }
}

#[cfg(test)]
mod r15_fullwidth_tests {
    use super::*;

    fn check(source: &str, projected: bool) -> Result<Vec<Token>, LexError> {
        let original = "(총액합하다=총액합하다) 드러냄.\n(금액:나눔수~에, 세액:나눔수~을~를) 총액합하다{총액합하기}:나눔수:셈씨 := { 총액합하다 <- 금액 + 세액. }.\n";
        let public = crate::frontdoor::parse_module_directive_frontdoor_with_mode(
            original, "세금.ddn", crate::ParseMode::Strict,
            &crate::ModuleDirectiveContext::default().with_public_definitions(["총액합하다"]),
        ).unwrap();
        let binding = crate::ddl::bind_first_callable_ja_declaration(&public, "language-profile:ja", 1).unwrap();
        if projected {
            let profile = crate::ddl::issued_first_callable_profile().unwrap();
            Lexer::with_first_callable_projection(source, &binding, &profile).unwrap().tokenize()
        } else {
            Lexer::with_first_callable_registration(source, &binding).unwrap().tokenize()
        }
    }

    #[test]
    fn registered_syntax_mistakes_report_exact_utf8_position_in_both_paths() {
        for projected in [false, true] {
            for (text, bad) in [("合計する。", '。'), ("有理数／有理数", '／'),
                ("金額、税額", '、'), ("に）", '）'), ("合＝計する", '＝'),
                ("(１００,1)", '１'), ("(100，1)", '，'), ("（100,1)", '（'),
                ("金額：有理数", '：'), ("合計する！", '！')] {
                let source = format!("#!日本語\n{text}");
                let err = check(&source, projected).unwrap_err();
                assert_eq!(err.pos, source.find(bad).unwrap(), "{projected}: {source}");
                assert!(err.message.starts_with("E_MULTILANG_FULLWIDTH_SYNTAX:"), "{err:?}");
                assert!(err.message.contains("ASCII"));
                assert!(err.message.contains(&format!("byte={}..{}", err.pos, err.pos + bad.len_utf8())));
            }
        }
    }

    #[test]
    fn registered_strings_and_ascii_tokens_keep_their_original_bytes() {
        for projected in [false, true] {
            let source = "#!日本語\n合計する (100,1) \"道／金額。＝１００\".";
            let tokens = check(source, projected).unwrap();
            assert!(tokens.iter().any(|t| matches!(&t.kind, TokenKind::StringLit(s) if s == "道／金額。＝１００")));
            assert!(tokens.iter().any(|t| t.raw == "合計する"));
            assert!(tokens.iter().all(|t| source.get(t.span.start..t.span.end) == Some(t.raw.as_str())));
            let unknown = check("#!日本語\n未知の名前", projected).unwrap_err();
            assert!(unknown.message.starts_with("E_MULTILANG_UNREGISTERED_SURFACE:"));
        }
        // The ordinary lexer remains the authority outside registered contexts.
        let plain = Lexer::new("合計する。").tokenize();
        assert!(!plain.err().is_some_and(|e| e.message.starts_with("E_MULTILANG_FULLWIDTH_SYNTAX:")));
    }
}

#[cfg(test)]
mod r31_j1_lexer_tests {
    use super::*;
    #[test] fn r31_j1_lex_is_explicit_and_keeps_literal_bytes_and_spans(){
        let profile=crate::ddl::CheckedJ1Profile::resolve(crate::ddl::J1_SOURCE_PROFILE).unwrap();
        let raw="#!日本語\r\n実行:手続き := { \"表示\" 表示. }.\r\n";
        let tokens=Lexer::with_j1_profile(raw,profile).unwrap().tokenize().unwrap();
        for token in &tokens{if !matches!(token.kind,TokenKind::Eof){assert_eq!(&raw[token.span.start..token.span.end],token.raw);}}
        assert!(matches!(tokens[0].kind,TokenKind::Ident(ref name) if name=="実行"));
        assert!(Lexer::with_j1_profile("実行:手続き := {}.",profile).is_err());
        assert!(crate::ddl::CheckedJ1Profile::resolve("v1-core-v25").is_err());
        let bad="#!日本語\n実行:手続き := { (金額） 表示. }.";
        let err=Lexer::with_j1_profile(bad,profile).unwrap().tokenize().unwrap_err();assert_eq!(err.pos,bad.find('）').unwrap());
        assert!(err.message.contains("FULLWIDTH"));
    }
}
