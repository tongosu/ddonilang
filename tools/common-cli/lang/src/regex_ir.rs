//! Syntax ownership for the V25 #또니정규 carrier (RD-367, RD-461, RD-475).
//! The arena is independent of a matching backend. Child indices always
//! precede their parent, so deep input never recurses in parsing or drop.

use std::collections::HashSet;
use std::ops::Range;

type NodeId = usize;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RegexIr<'a> {
    flags: Flags,
    nodes: Vec<Node<'a>>,
    root: NodeId,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Flags {
    case_insensitive: bool,
    multi_line: bool,
    dot_matches_newline: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Node<'a> {
    Scalar(char),
    Dot,
    Start,
    End,
    Class {
        negated: bool,
        items: Vec<ClassItem<'a>>,
    },
    Property {
        name: &'a str,
        negated: bool,
    },
    Splice(&'a str),
    Capture {
        name: &'a str,
        child: NodeId,
    },
    Sequence(Vec<NodeId>),
    Alternatives(Vec<NodeId>),
    Repeat {
        child: NodeId,
        min: u64,
        max: Option<u64>,
        greedy: bool,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum ClassItem<'a> {
    Scalar(char),
    Range(char, char),
    Property { name: &'a str, negated: bool },
}

#[derive(Default)]
struct Frame<'a> {
    capture: Option<&'a str>,
    sequence: Vec<NodeId>,
    alternatives: Vec<NodeId>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PatternError {
    pub(crate) span: Range<usize>,
    pub(crate) reason: &'static str,
}

struct Parser<'a> {
    source: &'a str,
    at: usize,
    nodes: Vec<Node<'a>>,
    captures: HashSet<&'a str>,
}

impl<'a> RegexIr<'a> {
    pub(crate) fn parse(source: &'a str) -> Result<Self, PatternError> {
        let mut parser = Parser {
            source,
            at: 0,
            nodes: Vec::new(),
            captures: HashSet::new(),
        };
        let flags = parser.flags()?;
        let mut frames = vec![Frame::default()];
        while let Some(ch) = parser.peek() {
            let start = parser.at;
            let frame = frames.last_mut().expect("root frame");
            match ch {
                '(' => {
                    parser.bump();
                    let capture = parser.group_header(start)?;
                    frames.push(Frame {
                        capture,
                        ..Frame::default()
                    });
                }
                ')' => {
                    if frames.len() == 1 {
                        return Err(parser.error(start, "여는 괄호가 없는 닫는 괄호입니다"));
                    }
                    parser.bump();
                    let frame = frames.pop().expect("nested frame");
                    let capture = frame.capture;
                    let child = parser.finish(frame);
                    let node = if let Some(name) = capture {
                        parser.push(Node::Capture { name, child })
                    } else {
                        child
                    };
                    let node = parser.repetition(node)?;
                    frames.last_mut().expect("parent group").sequence.push(node);
                }
                '|' => {
                    parser.bump();
                    let branch = parser.sequence(std::mem::take(&mut frame.sequence));
                    frame.alternatives.push(branch);
                }
                _ => {
                    let node = parser.atom()?;
                    let node = parser.push(node);
                    let node = parser.repetition(node)?;
                    frame.sequence.push(node);
                }
            }
        }
        if frames.len() != 1 {
            return Err(parser.error(parser.at, "정규 무늬의 괄호가 닫히지 않았습니다"));
        }
        let root = parser.finish(frames.pop().expect("root frame"));
        Ok(Self {
            flags,
            nodes: parser.nodes,
            root,
        })
    }
}

impl<'a> Parser<'a> {
    fn tail(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.tail().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.at += ch.len_utf8();
        Some(ch)
    }

    fn take(&mut self, text: &str) -> bool {
        if self.tail().starts_with(text) {
            self.at += text.len();
            true
        } else {
            false
        }
    }

    fn error(&self, start: usize, reason: &'static str) -> PatternError {
        let end = start.max(self.at);
        let end = if start == end {
            start + self.peek().map_or(0, char::len_utf8)
        } else {
            end
        };
        PatternError {
            span: start..end,
            reason,
        }
    }

    fn flags(&mut self) -> Result<Flags, PatternError> {
        let mut flags = Flags::default();
        if !self.tail().starts_with("(?") || !self.tail()[2..].starts_with(['i', 'm', 's']) {
            return Ok(flags);
        }
        self.at += 2;
        while !self.take(")") {
            let start = self.at;
            let flag = match self.bump() {
                Some('i') => &mut flags.case_insensitive,
                Some('m') => &mut flags.multi_line,
                Some('s') => &mut flags.dot_matches_newline,
                _ => return Err(self.error(start, "정규 무늬 머리표에는 i, m, s만 쓸 수 있습니다")),
            };
            if std::mem::replace(flag, true) {
                return Err(self.error(start, "정규 무늬 머리표에 같은 깃발이 두 번 나왔습니다"));
            }
        }
        Ok(flags)
    }

    fn name(&mut self, end: &str, start: usize) -> Result<&'a str, PatternError> {
        let from = self.at;
        if !self
            .peek()
            .is_some_and(|ch| crate::lexer::is_ident_continue(ch) && !ch.is_ascii_digit())
        {
            return Err(self.error(start, "정규 무늬에 이름이 필요합니다"));
        }
        while self.peek().is_some_and(crate::lexer::is_ident_continue) {
            self.bump();
        }
        let name = &self.source[from..self.at];
        if !self.take(end) {
            return Err(self.error(start, "정규 무늬의 이름 구분 기호가 닫히지 않았습니다"));
        }
        Ok(name)
    }

    fn group_header(&mut self, start: usize) -> Result<Option<&'a str>, PatternError> {
        if !self.take("?") || self.take(":") {
            return Ok(None);
        }
        if !self.take("<") {
            return Err(self.error(start, "허용되지 않는 정규 무늬 괄호 형식입니다"));
        }
        let name = self.name(">", start)?;
        if !self.captures.insert(name) {
            return Err(self.error(start, "같은 잡음 이름을 두 번 선언할 수 없습니다"));
        }
        Ok(Some(name))
    }

    fn atom(&mut self) -> Result<Node<'a>, PatternError> {
        let start = self.at;
        let node = match self.bump().expect("atom available") {
            '^' => Node::Start,
            '$' => Node::End,
            '.' => Node::Dot,
            '[' => return self.class(start),
            '{' => Node::Splice(self.name("}", start)?),
            '\\' => match self.escape(start)? {
                ClassItem::Scalar(ch) => Node::Scalar(ch),
                ClassItem::Property { name, negated } => Node::Property { name, negated },
                ClassItem::Range(..) => unreachable!("escape cannot produce a range"),
            },
            '*' | '+' | '?' | ']' | '}' => {
                return Err(self.error(start, "정규 무늬 기호의 위치가 맞지 않습니다"))
            }
            ch => Node::Scalar(ch),
        };
        Ok(node)
    }

    fn escape(&mut self, start: usize) -> Result<ClassItem<'a>, PatternError> {
        let scalar = match self.bump() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some(
                ch @ ('.' | '\\' | '[' | ']' | '{' | '}' | '(' | ')' | '|' | '^' | '$' | '*' | '+'
                | '?' | '-'),
            ) => ch,
            Some('u') if self.take("{") => {
                let from = self.at;
                while self.peek().is_some_and(|ch| ch.is_ascii_hexdigit()) {
                    self.bump();
                }
                let digits = &self.source[from..self.at];
                let Some(ch) = u32::from_str_radix(digits, 16)
                    .ok()
                    .and_then(char::from_u32)
                else {
                    return Err(self.error(start, "유니코드 스칼라 이스케이프가 올바르지 않습니다"));
                };
                if !self.take("}") {
                    return Err(self.error(start, "유니코드 스칼라 이스케이프가 닫히지 않았습니다"));
                }
                ch
            }
            Some(ch @ ('p' | 'P')) if self.take("{") => {
                let from = self.at;
                while self
                    .peek()
                    .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
                {
                    self.bump();
                }
                let name = &self.source[from..self.at];
                if !self.take("}") || !unicode_property(name) {
                    return Err(self.error(start, "정규 무늬에 등록된 유니코드 속성이 필요합니다"));
                }
                return Ok(ClassItem::Property {
                    name,
                    negated: ch == 'P',
                });
            }
            _ => return Err(self.error(start, "허용되지 않는 정규 무늬 이스케이프입니다")),
        };
        Ok(ClassItem::Scalar(scalar))
    }

    fn class(&mut self, start: usize) -> Result<Node<'a>, PatternError> {
        let negated = self.take("^");
        let mut items = Vec::new();
        while !self.take("]") {
            let left = self.class_item(start)?;
            let item = if self.tail().starts_with('-') && !self.tail().starts_with("-]") {
                let range_start = self.at;
                self.bump();
                match (left, self.class_item(start)?) {
                    (ClassItem::Scalar(a), ClassItem::Scalar(b)) if a <= b => {
                        ClassItem::Range(a, b)
                    }
                    _ => {
                        return Err(self.error(
                            range_start,
                            "문자 범위는 순서대로 놓은 두 스칼라여야 합니다",
                        ))
                    }
                }
            } else {
                left
            };
            items.push(item);
        }
        if items.is_empty() {
            return Err(self.error(start, "정규 무늬 문자 모음이 비어 있습니다"));
        }
        Ok(Node::Class { negated, items })
    }

    fn class_item(&mut self, start: usize) -> Result<ClassItem<'a>, PatternError> {
        let at = self.at;
        match self.bump() {
            Some('\\') => self.escape(at),
            Some(ch) if ch != ']' => Ok(ClassItem::Scalar(ch)),
            _ => Err(self.error(start, "정규 무늬 문자 모음이 닫히지 않았습니다")),
        }
    }

    fn repetition(&mut self, child: NodeId) -> Result<NodeId, PatternError> {
        let start = self.at;
        let (min, max) = match self.peek() {
            Some('*') => {
                self.bump();
                (0, None)
            }
            Some('+') => {
                self.bump();
                (1, None)
            }
            Some('?') => {
                self.bump();
                (0, Some(1))
            }
            Some('{') if self.tail()[1..].starts_with(|ch: char| ch.is_ascii_digit()) => {
                self.bump();
                let min = self.count(start)?;
                let max = if self.take(",") {
                    if self.peek() == Some('}') {
                        None
                    } else {
                        Some(self.count(start)?)
                    }
                } else {
                    Some(min)
                };
                if !self.take("}") || max.is_some_and(|max| max < min) {
                    return Err(self.error(start, "정규 무늬 반복 범위가 올바르지 않습니다"));
                }
                (min, max)
            }
            _ => return Ok(child),
        };
        let greedy = !self.take("?");
        if matches!(self.nodes[child], Node::Start | Node::End) {
            return Err(self.error(start, "시작·끝 위치에 반복을 붙일 수 없습니다"));
        }
        Ok(self.push(Node::Repeat {
            child,
            min,
            max,
            greedy,
        }))
    }

    fn count(&mut self, start: usize) -> Result<u64, PatternError> {
        let from = self.at;
        while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            self.bump();
        }
        self.source[from..self.at]
            .parse()
            .map_err(|_| self.error(start, "정규 무늬 반복 횟수가 올바르지 않습니다"))
    }

    fn push(&mut self, node: Node<'a>) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(node);
        id
    }

    fn sequence(&mut self, sequence: Vec<NodeId>) -> NodeId {
        match sequence.as_slice() {
            [node] => *node,
            _ => self.push(Node::Sequence(sequence)),
        }
    }

    fn finish(&mut self, mut frame: Frame<'a>) -> NodeId {
        let last = self.sequence(frame.sequence);
        if frame.alternatives.is_empty() {
            last
        } else {
            frame.alternatives.push(last);
            self.push(Node::Alternatives(frame.alternatives))
        }
    }
}

// Exact selectors only. Tables and case folding belong to the versioned profile.
fn unicode_property(name: &str) -> bool {
    matches!(
        name,
        "White_Space"
            | "L"
            | "Lu"
            | "Ll"
            | "Lt"
            | "Lm"
            | "Lo"
            | "M"
            | "Mn"
            | "Mc"
            | "Me"
            | "N"
            | "Nd"
            | "Nl"
            | "No"
            | "P"
            | "Pc"
            | "Pd"
            | "Ps"
            | "Pe"
            | "Pi"
            | "Pf"
            | "Po"
            | "S"
            | "Sm"
            | "Sc"
            | "Sk"
            | "So"
            | "Z"
            | "Zs"
            | "Zl"
            | "Zp"
            | "C"
            | "Cc"
            | "Cf"
            | "Cs"
            | "Co"
            | "Cn"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_flags_names_and_repetition_without_interpreting_text() {
        let ir =
            RegexIr::parse(r"(?si)^(?<이름>[가-힣\p{Lu}]{1,3}?)(?:{원문}|\u{1F9EA})$").unwrap();
        assert_eq!(
            ir.flags,
            Flags {
                case_insensitive: true,
                multi_line: false,
                dot_matches_newline: true
            }
        );
        assert!(matches!(ir.nodes[ir.root], Node::Sequence(ref nodes) if nodes.len() == 4));
        assert!(ir
            .nodes
            .iter()
            .any(|node| matches!(node, Node::Capture { name: "이름", .. })));
        assert!(ir.nodes.iter().any(|node| matches!(
            node,
            Node::Repeat {
                min: 1,
                max: Some(3),
                greedy: false,
                ..
            }
        )));
        assert!(ir.nodes.contains(&Node::Splice("원문")));
        assert!(ir.nodes.contains(&Node::Scalar('🧪')));
    }

    #[test]
    fn rejects_unapproved_syntax_and_invalid_shapes() {
        for source in [
            r"\1",
            r"\w",
            r"\b",
            r"\p{Letter}",
            r"\u{D800}",
            "(?=가)",
            "(?<=가)",
            "(?R)",
            "(?>a)",
            "a++",
            "a{3,2}",
            "a{2,가}",
            "a(?i)",
            "(?ii)a",
            "(?x)a",
            "(?<x>가)(?<x>나)",
            "[z-a]",
            "[]",
            "(가",
            "가)",
            "{1}",
        ] {
            assert!(RegexIr::parse(source).is_err(), "{source}");
        }
        for source in [
            r"\}🧪",
            "[}가]",
            "[{가]",
            "(가){2,3}",
            "{글이름}",
            r"\p{Lu}\u{AC00}",
        ] {
            assert!(RegexIr::parse(source).is_ok(), "{source}");
        }
    }

    #[test]
    fn deeply_nested_groups_use_frames_and_errors_point_to_utf8_bytes() {
        let deep = format!("{}🧪{}", "(".repeat(15_000), ")".repeat(15_000));
        let ir = RegexIr::parse(&deep).unwrap();
        assert_eq!(ir.nodes, vec![Node::Scalar('🧪')]);
        let error = RegexIr::parse(r"가🧪\w").unwrap_err();
        assert_eq!(error.span, 7..9);
    }
}
