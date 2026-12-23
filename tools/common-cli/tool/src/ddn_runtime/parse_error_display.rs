//! Parsing error text shown by the existing runtime callers.
use super::ParseError;

pub(crate) fn format_parse_error(source: &str, err: &ParseError) -> String {
    let mut line = 1usize;
    let mut col = 1usize;
    let mut line_start = 0usize;
    for (idx, ch) in source.char_indices() {
        if idx >= err.span.start {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
            line_start = idx + ch.len_utf8();
        } else {
            col += 1;
        }
    }
    let line_end = source[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(source.len());
    let line_text = &source[line_start..line_end];
    let caret = " ".repeat(col.saturating_sub(1)) + "^";
    if err.message == ddonirang_lang::parser::MISSING_STMT_PERIOD_MESSAGE {
        return format!("{line}줄 끝에 {} ({line}:{col})\n{}\n{caret}",
            err.message, line_text.trim_end_matches('\r'));
    }
    format!(
        "파싱 실패: {} ({}:{})\n{}\n{}",
        err.message, line, col, line_text, caret
    )
}
