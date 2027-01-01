//! Forms that v1.6 no longer reads. Each rejection names the form to write instead.
use super::*;

/// A hook has no word for leaving it early, so every refusal inside one says
/// the same two ways to skip the rest of its statements.
pub(super) const HOOK_EXIT_ADVICE: &str = "정해진 때에 하는 일은 중간에 끝내지 않습니다. 뒤의 문장을 하지 않으려면 그 문장을 `(조건)이면 { … }.`로 감싸거나, 할 일을 움직씨로 빼고 그 안에서 `마침.`을 쓰세요";

impl Parser {
    fn retired_form(&self, start: usize, end: usize, message: &str) -> ParseError {
        let span = Span { start: self.tokens[start].span.start, end: self.tokens[end].span.end };
        ParseError { span, message: message.to_string() }
    }

    /// `고르기:` heading a list of branches. A name spelled `고르기` keeps its own diagnostic.
    pub(super) fn retired_choose(&self) -> Option<ParseError> {
        if self.source_epoch != SourceEpoch::V25
            || !self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Colon))
            || !self.peek_kind_n_is(2, |kind| matches!(kind, TokenKind::LBrace | TokenKind::KwAniramyeon))
        {
            return None;
        }
        let mut depth = 0usize;
        let mut exhaustive = false;
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos) {
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace if depth == 0 => break,
                TokenKind::RBrace => depth -= 1,
                TokenKind::Dot if depth == 0 => break,
                TokenKind::Eof => break,
                _ if depth == 0 && token.raw == "모든" => {
                    exhaustive = self.tokens.get(index + 1).is_some_and(|next| next.raw == "경우")
                        && self.tokens.get(index + 2).is_some_and(|next| next.raw == "다룸");
                }
                _ => {}
            }
        }
        Some(self.retired_form(self.pos, self.pos, if exhaustive {
            "E_V25_CHOOSE_REMOVED: `고르기`와 `모든 경우 다룸`은 이제 없습니다. `(값 < 4)이면 { … } 아니면 { … }.`로 적으세요. 빠진 경우를 알리던 일은 하지 않으니, 마지막 `아니면`에 그때 할 일을 적으세요"
        } else {
            "E_V25_CHOOSE_REMOVED: `고르기`는 이제 없습니다. `(값 < 4)이면 { … } 아니면 (값 < 8)이면 { … } 아니면 { … }.`로 적으세요"
        }))
    }

    /// The hook `(조건)인 동안`, with the parser on `동안`.
    pub(super) fn retired_condition_hook(&self, start: Span) -> Option<ParseError> {
        (self.source_epoch == SourceEpoch::V25).then(|| ParseError {
            span: start.merge(&self.current_span()),
            message: "E_V25_HOOK_WHILE_REMOVED: `(조건)인 동안`은 이제 마디마다 살피는 데 쓰지 않습니다. 마디마다 살피려면 값을 바꾸는 묶음보다 뒤에 `(매마디)마다 { (조건)이면 { … }. }.`를 두고, 그 자리에서 되풀이하려면 `(조건)인 동안 { … }.`로 적으세요".to_string(),
        })
    }

    /// `값 돌려줘.`, `값 되돌림.` and `값 반환.`, with the parser on the last word.
    ///
    /// `이름 <- 값.` alone would go on to the next statement and change the
    /// answer, so the advice always leaves right after setting the result.
    pub(super) fn retired_return(&self, start: Span) -> Option<ParseError> {
        if self.source_epoch != SourceEpoch::V25 {
            return None;
        }
        // The lexer hands over `반환` spelled `되돌림`.
        let words = if self.current().raw == "돌려줘" { "`값 돌려줘.`은" } else { "`값 되돌림.`과 `값 반환.`은" };
        let advice = if self.hook_depth > 0 {
            format!("정해진 때에 하는 일은 답을 내지 않습니다. {HOOK_EXIT_ADVICE}")
        } else if !self.named_terminal_allowed || self.value_block_depth > 0 {
            "여기에는 답을 담을 자리가 없습니다. 이 일을 셈씨로 빼고 그 안에서 답을 담으세요. 예: `(ㄱ:바른수) 늘린값:바른수:셈씨 := { 늘린값 <- ㄱ + 1. }.`".to_string()
        } else if let Some(owner) = &self.result_place_owner {
            format!("답을 담고 바로 끝내도록 `{name} <- 값. 마침.`으로 적으세요. 맨 끝 문장이면 `마침.`은 없어도 됩니다", name = owner.canonical_name)
        } else if matches!(self.seed_kind_stack.last(), Some(SeedKind::Umjikssi)) {
            "이 움직씨는 답을 내지 않으니 여기서 끝내려면 `마침.`만 적으세요. 답을 내려면 머리에 결과 씨를 적고(예: `() 일:바른수:움직씨`) `일 <- 값. 마침.`으로 적으세요".to_string()
        } else {
            "머리에 결과 씨를 적고(예: `(ㄱ:바른수) 늘린값:바른수:셈씨`) `늘린값 <- 값. 마침.`으로 적으세요".to_string()
        };
        Some(ParseError {
            span: start.merge(&self.current_span()),
            message: format!("E_V25_RETURN_REMOVED: {words} 이제 쓰지 않습니다. {advice}"),
        })
    }

    /// Keep the migration diagnostic for a retired end hook.
    pub(super) fn unready_end_hook(&self, start: Span, cleanup: bool) -> Option<ParseError> {
        if self.source_epoch != SourceEpoch::V25 {
            return None;
        }
        Some(ParseError {
            span: start.merge(&self.current_span()),
            message: if cleanup {
                "E_V25_END_HOOK_NOT_READY: `(마무리)할때`를 조건이나 다른 묶음 밖으로 옮기세요. 작품의 시작 움직씨 바로 안이나 원문의 맨 바깥에 적습니다."
            } else {
                "E_V25_END_HOOK_NOT_READY: 작품이 끝날 때 할 일은 `(마무리)할때`로 적습니다."
            }.into(),
        })
    }

    /// `{ … }하고` whose opening brace is token `open`, with the parser just past the marker.
    pub(super) fn retired_do_block(&self, open: usize) -> Option<ParseError> {
        if self.source_epoch != SourceEpoch::V25 {
            return None;
        }
        // Leaving a callable from inside the block ends only the block, so
        // dropping the braces would change the answer.
        let leaves = self.tokens[open..self.pos].windows(2).any(|pair| {
            Self::token_text_is(&pair[0].kind, "마침") && matches!(pair[1].kind, TokenKind::Dot)
        });
        Some(self.retired_form(open, self.pos - 1, if leaves {
            "E_V25_DO_BLOCK_REMOVED: `{ … }하고`는 이제 쓰지 않습니다. 안에 `마침`이 있어 중괄호만 지우면 답이 달라집니다. 안의 일을 셈씨나 움직씨로 빼세요"
        } else {
            "E_V25_DO_BLOCK_REMOVED: `{ … }하고`는 이제 쓰지 않습니다. `하고`와 중괄호를 지우고 안의 문장을 그대로 적으세요. 안에서 `:=`로 만든 이름은 밖에서 쓰지 않는 새 이름으로 바꾸세요. 예: `안값 := 8. 안값 보여주기.`"
        }))
    }

    /// `{ … }.` standing as a whole statement. It never ran; the runtime asked for a removed marker.
    pub(super) fn bare_block_statement(&self, expr: &Expr) -> Option<ParseError> {
        (self.source_epoch == SourceEpoch::V25
            && matches!(expr.kind, ExprKind::Thunk(_))
            && matches!(self.current().kind, TokenKind::Dot | TokenKind::RBrace | TokenKind::Eof))
        .then(|| ParseError {
            span: expr.span,
            message: "E_V25_BARE_BLOCK: `{ … }`만으로는 문장이 되지 않습니다. 중괄호를 지우고 안의 문장을 그대로 적으세요. 안에서 `:=`로 만든 이름은 밖에서 쓰지 않는 새 이름으로 바꾸세요. 예: `안값 := 8. 안값 보여주기.`".to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::HOOK_EXIT_ADVICE;
    use crate::parse_v25;

    fn rejection(source: &str) -> crate::ParseError {
        parse_v25(source, "retired.ddn").err().unwrap_or_else(|| panic!("accepted: {source}"))
    }

    #[test]
    fn retired_forms_name_what_to_write_instead() {
        for (source, code, advice) in [
            ("값 <- 3. 고르기: { 값 < 4 }인것: { 1 보여주기. } 아니면: { 2 보여주기. }.", "E_V25_CHOOSE_REMOVED", "아니면 (값 < 8)이면"),
            ("값 <- 3. 고르기: { 값 < 4 } 인 경우 { 1 보여주기. } { 값 >= 4 } 인 경우 { 2 보여주기. } 모든 경우 다룸.", "E_V25_CHOOSE_REMOVED", "모든 경우 다룸"),
            ("값 <- 3. { 값 <- 8. }하고. 값 보여주기.", "E_V25_DO_BLOCK_REMOVED", "새 이름으로"),
            ("셈:바른수:셈씨 := { { (참)이면 { 셈 <- 5. 마침. }. }하고. 셈 <- 6. }.", "E_V25_DO_BLOCK_REMOVED", "셈씨나 움직씨로 빼세요"),
            ("일:움직씨 := { { 1 보여주기. 마침. }하고. 2 보여주기. }.", "E_V25_DO_BLOCK_REMOVED", "셈씨나 움직씨로 빼세요"),
            ("{ 1 보여주기. }. 2 보여주기.", "E_V25_BARE_BLOCK", "그대로 적으세요"),
        ] {
            let error = rejection(source);
            assert_eq!(error.code(), code, "{source}");
            assert!(error.message.contains(advice), "{source}\n{}", error.message);
        }
    }

    #[test]
    fn a_condition_in_parentheses_heads_a_loop() {
        let written = |source: &str| {
            let program = parse_v25(source, "loop.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            crate::normalize(&program, crate::NormalizationLevel::N1)
        };
        // Only the parenthesized condition is available in v25.
        let loop_text = written("값 <- 1. (값 < 3)인 동안 { 값 <- 값 + 1. }.");
        let old = rejection("값 <- 1. { 값 < 3 }인 동안 { 값 <- 값 + 1. }.");
        assert!(old.message.contains("E_WHILE_SURFACE") && old.message.contains("소괄호"));
        assert!(loop_text.contains("(값 < 3)인 동안 {"), "{loop_text}");
        assert_eq!(written(&loop_text), loop_text);
        for source in [
            "값 <- 0. ((값 < 3) 그리고 (값 >= 0))인 동안 { 값 <- 값 + 1. }.",
            "값 <- 0. (참)인 동안 { 값 <- 값 + 1. (값 == 2)이면 { 건너뛰기. }. (값 > 3)이면 { 멈추기. }. }.",
            "셈:바른수:셈씨 := { 번 := 0. (번 < 2)인 동안 { 번 <- 번 + 1. }. 셈 <- 번. }.",
        ] {
            assert_eq!(written(&written(source)), written(source), "{source}");
        }
        for (source, code) in [
            ("값 <- 0. ()인 동안 { 멈추기. }.", "E_CONDITION_SINGLE"),
            ("값 <- 0. (값 = 3)인 동안 { 값 <- 값 + 1. }.", "E_V25_DEFINITION_MIGRATION_REQUIRED"),
            ("값 <- 0. (값 < 3)인 동안: { 값 <- 값 + 1. }.", "E_WHILE_SURFACE"),
            ("값 <- 0. (값 < 1)인 동안 { 값 <- 값 + 1. }. 멈추기.", "E_LOOP_CONTROL_SCOPE"),
        ] {
            let error = rejection(source);
            assert!(error.message.contains(code), "{source}\n{}", error.message);
        }
    }

    #[test]
    fn a_single_equals_names_the_repair_that_fits_the_name() {
        const MAKE: &str = "이름을 처음 정할 때는 `:=`를 씁니다";
        const PUT: &str = "값을 넣을 때는 `<-`를 씁니다";
        const EITHER: &str = "이름을 처음 정하면 `:=`를, 이미 있는 이름에 값을 넣으면 `<-`를 씁니다";
        const SAME: &str = "같은지 볼 때는 `==`를 씁니다";
        for (source, advice) in [
            // A name that is being made: `<-` would only be refused again.
            ("물 = 10.", MAKE),
            ("물 = 10. 물 보여주기.", MAKE),
            ("불 := 1. 물 = 10.", MAKE),
            ("(매마디)마다 { 물 = 10. }.", MAKE),
            ("채비 { 불 := 1. }. 물 = 불 + 1.", MAKE),
            // A name made or read only inside a block that has closed is not in sight.
            ("() 붓기:움직씨 := { 물 := 1. 물 보여주기. }. 물 = 10. 물 보여주기.", MAKE),
            ("() 붓기:움직씨 := { 물 보여주기. }. 물 = 10.", MAKE),
            ("(매마디)마다 { 물 := 1. }. (매마디)마다 { 물 = 2. }.", MAKE),
            // A name whose making is still in sight.
            ("물 := 1. 물 = 10.", PUT),
            ("물:바른수 := 1. 물 = 10.", PUT),
            ("채비 { 물 := 1. }. (매마디)마다 { 물 = 물 + 1. }.", PUT),
            ("채비 { 물:바른수 := 1. }. () 붓기:움직씨 := { 물 = 2. }.", PUT),
            ("물 := 1. (매마디)마다 { 물 보여주기. 물 = 2. }.", PUT),
            ("(매마디)마다 { 물 := 1. (물 > 0)이면 { 물 = 2. }. }.", PUT),
            // Written in sight but never made there: it may live in another
            // file, be a pin, or not exist at all, so both repairs are named.
            ("물 보여주기. 물 = 10.", EITHER),
            ("물 <- 1. 물 = 10.", EITHER),
            ("짝 := (물: 3). 물 = 10. 물 보여주기.", EITHER),
            ("(물:바른수) 붓기:움직씨 := { 물 보여주기. }. 물 = 10. 물 보여주기.", EITHER),
            // A comparison keeps its own advice.
            ("물 := 1. (물 = 3)이면 { 1 보여주기. }.", SAME),
        ] {
            let error = rejection(source);
            assert_eq!(error.message, format!("E_V25_DEFINITION_MIGRATION_REQUIRED: {advice}."), "{source}");
        }
        // No two of the texts contain one another, so a display table keyed on one cannot pick up another.
        for one in [MAKE, PUT, EITHER, SAME] {
            for other in [MAKE, PUT, EITHER, SAME] {
                assert!(one == other || !one.contains(other), "{one} / {other}");
            }
        }
        // The advised spelling is accepted.
        for source in ["물 := 10.", "물 := 1. 물 <- 10.", "채비 { 물 := 1. }. (매마디)마다 { 물 <- 물 + 1. }.",
            "() 붓기:움직씨 := { 물 := 1. 물 보여주기. }. 물 := 10. 물 보여주기."] {
            parse_v25(source, "case.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
    }

    #[test]
    #[ignore = "정하지 않음: 시험판에서 마무리의 재요청은 거부"]
    fn observed_work_end_repeated_request() {
        let source = "(마무리)할때 { 작품끝내기. }.";
        assert!(rejection(source).message.contains("E_WORK_END_CLEANUP_ONLY"));
    }

    #[test]
    fn cleanup_requires_the_unshadowed_builtin_sum() {
        let normal = r#"채비 { 울림:바른수 := 0. }.
문열림:알림씨 := { 없음. }.
집:임자 := { (받은:문열림) 울리기:움직씨 {문열림을 받으면} := { 울림 <- 울림 + 1. }. }.
() 울려:움직씨 := { (문)의 (() 문열림) ~> 집. }.
() 두겹:움직씨 := { () 울려. }.
(값:바른수) 합계:바른수:움직씨 := { () 울려. 합계 <- 42. }.
((1) 합계) 보여주기."#;
        parse_v25(normal, "shadow.ddn").unwrap();
        let shadow = r#"채비 { 울림:바른수 := 0. }.
문열림:알림씨 := { 없음. }.
집:임자 := { (받은:문열림) 울리기:움직씨 {문열림을 받으면} := { 울림 <- 울림 + 1. }. }.
() 울려:움직씨 := { (문)의 (() 문열림) ~> 집. }.
() 두겹:움직씨 := { () 울려. }.
(값:바른수) 합계:바른수:움직씨 := { () 울려. 합계 <- 42. }.
(매마디)마다 { 작품끝내기. }. (마무리)할때 { ((1) 합계) 보여주기. }."#;
        let declaration = "(값:바른수) 합계:바른수:움직씨 := { () 울려. 합계 <- 42. }.";
        let later = format!("{}\n{declaration}", shadow.replace(declaration, ""));
        let nested = shadow.replace("((1) 합계) 보여주기.", "(거짓)이면 { ((1) 합계) 보여주기. }.");
        for source in [shadow, later.as_str(), nested.as_str()] {
            let error = rejection(source);
            assert!(error.message.contains("E_WORK_END_CLEANUP_ONLY"), "{source}");
            assert!(source[error.span.start..error.span.end].contains("합계"), "{source}");
        }
        let builtin = "채비 { 줄 := 차림[1,2]. }. (매마디)마다 { 작품끝내기. }.             (마무리)할때 { ((줄) 합계) 보여주기. }.";
        parse_v25(builtin, "sum.ddn").unwrap();
    }

    #[test]
    fn cleanup_rejects_nested_effects_at_the_offending_statement() {
        for (source, offending) in [
            ("(마무리)할때 { (거짓)이면 { () 울려. }. }.", "() 울려."),
            ("(마무리)할때 { (참)이면 { 1 보여주기. } 아니면 { 작품끝내기. }. }.", "작품끝내기."),
            (r#"(마무리)할때 { ((점=(() 울려)) 글무늬{"{점}"}) 보여주기. }."#, "울려"),
            ("(마무리)할때 { ((() 울려) 합계) 보여주기. }.", "울려"),
            ("(마무리)할때 { 줄[() 울려] <- 0. }.", "울려"),
        ] {
            let error = rejection(source);
            assert!(error.message.contains("E_WORK_END_CLEANUP_ONLY"), "{source}");
            assert!(source[error.span.start..error.span.end].contains(offending), "{source}");
        }
    }

    #[test]
    fn the_end_hook_is_refused_before_anything_runs() {
        for source in [
            "1 보여주기. (마무리)할때 { 2 보여주기. }.",
            "(마무리) 할때 { 2 보여주기. }.",
            "() 일:움직씨 := { (마무리)할때 { 2 보여주기. }. }.",
        ] {
            parse_v25(source, "end.ddn").unwrap();
        }
        for source in [
            "(마무리)할때 { () 보내기. }.",
            "실행:움직씨 := { (마무리)할때 { 작품끝내기. }. }.",
        ] {
            assert!(rejection(source).message.contains("E_WORK_END_CLEANUP_ONLY"));
        }
        for source in [
            "1 보여주기. (끝)할때 { 2 보여주기. }.",
            "() 일:움직씨 := { (1 == 1)이면 { (마무리)할때 { 2 보여주기. }. }. }.",
            // Inside a condition the advice to move the hook out would lead back here.
            "(1 == 1)이면 { (끝)할때 { 2 보여주기. }. }.",
        ] {
            let error = rejection(source);
            assert!(error.message.contains("E_V25_END_HOOK_NOT_READY"), "{source}\n{}", error.message);
            if source.contains("(마무리)") {
                assert!(error.message.contains("시작 움직씨 바로 안") && error.message.contains("맨 바깥"));
            } else {
                assert!(error.message.contains("`(마무리)할때`로 적습니다"));
            }
            assert!(source[error.span.start..error.span.end].ends_with("할때"), "{source}");
        }
        for source in ["(시작)할때 { 1 보여주기. }.", "끝 := 3. (끝) 보여주기.", "마무리 := 3. (마무리) 보여주기.", "끝 := 3. (끝 > 2)이 될때 { 1 보여주기. }."] {
            parse_v25(source, "end.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
    }

    #[test]
    fn leaving_a_hook_early_is_refused_with_the_way_around() {
        for (source, code) in [
            ("(매마디)마다 { (참)이면 { 마침. }. 9 보여주기. }.", "E_RESULTPLACE_TERMINAL_SCOPE"),
            ("(매마디)마다 { (ㅁ) 0..=2에 대해 { 마침. }. }.", "E_RESULTPLACE_TERMINAL_SCOPE"),
            ("(시작)할때 { 멈추기. }.", "E_LOOP_CONTROL_SCOPE"),
            ("ㄱ := 1. (ㄱ > 1)이 될때 { 건너뛰기. }.", "E_LOOP_CONTROL_SCOPE"),
        ] {
            let error = rejection(source);
            assert!(error.message.contains(code) && error.message.contains(HOOK_EXIT_ADVICE), "{source}\n{}", error.message);
        }
        for source in ["마침.", "멈추기.", "ㄷ := { 마침. 5 }한것."] {
            let error = rejection(source);
            assert!(!error.message.contains(HOOK_EXIT_ADVICE), "{source}\n{}", error.message);
        }
        for source in [
            "(매마디)마다 { (참)이면 { 9 보여주기. }. }.",
            "() 나르기:움직씨 := { (참)이면 { 마침. }. 9 보여주기. }. (매마디)마다 { () 나르기. }.",
            "(매마디)마다 { (ㅁ) 0..=2에 대해 { 멈추기. }. }.",
        ] {
            parse_v25(source, "hook.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
    }

    #[test]
    fn a_retired_return_names_a_form_that_keeps_the_answer() {
        for (source, advice) in [
            ("(ㄱ:바른수) 셈:바른수:셈씨 := { (ㄱ > 2)이면 { 5 돌려줘. }. 셈 <- 7. }.", "`셈 <- 값. 마침.`"),
            ("(ㄱ:바른수) 셈:바른수:셈씨 := { ㄱ 되돌림. }.", "`값 되돌림.`"),
            ("(ㄱ:바른수) 셈:바른수:셈씨 := { ㄱ 반환. }.", "`값 반환.`"),
            ("() 일:바른수:움직씨 := { 7 돌려줘. }.", "`일 <- 값. 마침.`"),
            ("() 일:움직씨 := { 7 돌려줘. }.", "`마침.`만"),
            ("(ㄱ:바른수) 셈:셈씨 := { ㄱ 돌려줘. }.", "머리에 결과 씨를"),
            ("(ㄱ:바른수) 셈:바른수:셈씨 := { ㄷ := { 5 돌려줘. }한것. 셈 <- ㄷ. }.", "셈씨로 빼고"),
            ("5 돌려줘.", "셈씨로 빼고"),
            ("(매마디)마다 { 5 돌려줘. }.", "`(조건)이면 { … }.`로 감싸거나"),
            ("ㄱ := 1. (ㄱ > 1)이 될때 { () 돌려줘. }.", "움직씨로 빼고"),
        ] {
            let error = rejection(source);
            assert_eq!(error.code(), "E_V25_RETURN_REMOVED", "{source}\n{}", error.message);
            assert!(error.message.contains(advice), "{source}\n{}", error.message);
        }
        crate::parse("(ㄱ:수) 셈:셈씨 = { ㄱ 돌려줘. }", "old.ddn").unwrap_or_else(|error| panic!("{}", error.message));
    }

    #[test]
    fn a_lone_underscore_is_not_a_name_and_labels_are_not_mixed() {
        for (source, code) in [
            ("_ <- 3. _ 보여주기.", "E_NAME_UNDERSCORE_ONLY"),
            ("채비 { _:바른수 <- 3. }.", "E_NAME_UNDERSCORE_ONLY"),
            ("(_) (1..=2)에 대해 { 1 보여주기. }.", "E_NAME_UNDERSCORE_ONLY"),
            ("(앞:바른수, 뒤:바른수) 빼기값:바른수:셈씨 := { 빼기값 <- 앞 - 뒤. }. ((7, 뒤=2) 빼기값) 보여주기.", "E_CALL_PIN_MIXED"),
            ("(앞:바른수, 뒤:바른수) 빼기값:바른수:셈씨 := { 빼기값 <- 앞 - 뒤. }. ((앞=7, 2) 빼기값) 보여주기.", "E_CALL_PIN_MIXED"),
        ] {
            let error = rejection(source);
            assert!(error.message.contains(code), "{source}\n{}", error.message);
        }
        for source in [
            "_값 <- 3. _값 보여주기.",
            "값_ <- 3. 값_ 보여주기.",
            "(앞:바른수, 뒤:바른수) 빼기값:바른수:셈씨 := { 빼기값 <- 앞 - 뒤. }. ((뒤=2, 앞=7) 빼기값) 보여주기. ((7, 2) 빼기값) 보여주기.",
        ] {
            parse_v25(source, "kept.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
    }

    #[test]
    fn a_range_may_carry_a_step() {
        let written = |source: &str| {
            let program = parse_v25(source, "range.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            crate::normalizer::Normalizer::normalize_reparseable_source(&program, crate::NormalizationLevel::N1)
        };
        // The step sits in the middle, and `N씩` after a finished range means the same.
        let stepped = written("(번) 0..2..=8에 대해 { 번 보여주기. }.");
        assert!(stepped.contains("0..2..=8"), "{stepped}");
        assert_eq!(written(&stepped), stepped);
        let suffixed = written("(번) 0..=8 2씩에 대해 { 번 보여주기. }.");
        assert!(suffixed.contains("0..=8 2씩"), "{suffixed}");
        assert_eq!(written(&suffixed), suffixed);
        for source in [
            "(번) 0..2..<8에 대해 { 번 보여주기. }.",
            "(번) 8..(-2)..=0에 대해 { 번 보여주기. }.",
            "간 <- 2. (번) 0..간..=8에 대해 { 번 보여주기. }.",
            "값들 <- 0..2..=6. 값들 보여주기.",
        ] {
            assert_eq!(written(&written(source)), written(source), "{source}");
        }
        // A value in parentheses is read twice; the step must survive both readings.
        for source in ["(0..=8 2씩) 보여주기.", "((0..<8 2씩)) 보여주기.", "차림[(0..=8 2씩)] 보여주기.",
            "처음 <- 0. 끝 <- 8. 걸음 <- 2. (처음..=끝 걸음씩) 보여주기."] {
            let text = written(source);
            assert!(text.contains("씩"), "{source}\n{text}");
            assert_eq!(written(&text), text, "{source}");
        }
        for (source, code) in [
            ("(번) 0..2..4..=8에 대해 { 번 보여주기. }.", "E_RANGE_STEP_SHAPE"),
            ("(번) 0..=2..=8에 대해 { 번 보여주기. }.", "E_RANGE_STEP_SHAPE"),
            ("(번) 0..2..8에 대해 { 번 보여주기. }.", "E_RANGE_STEP_SHAPE"),
            ("(번) 0..2..=8 2씩에 대해 { 번 보여주기. }.", "E_RANGE_STEP_SHAPE"),
            ("(번) 0..8 2씩에 대해 { 번 보여주기. }.", "E_RANGE_STEP_SHAPE"),
            ("(번) 0..0..=8에 대해 { 번 보여주기. }.", "E_RANGE_STEP_ZERO"),
            ("(번) 0..=8 0씩에 대해 { 번 보여주기. }.", "E_RANGE_STEP_ZERO"),
            ("(번) 0..(-1)..=8에 대해 { 번 보여주기. }.", "E_RANGE_STEP_DIRECTION"),
            ("(번) 8..2..=0에 대해 { 번 보여주기. }.", "E_RANGE_STEP_DIRECTION"),
        ] {
            let error = rejection(source);
            assert!(error.message.contains(code), "{source}\n{}", error.message);
        }
    }

    #[test]
    fn one_loop_head_may_name_several_axes() {
        let written = |source: &str| {
            let program = parse_v25(source, "axes.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            crate::normalizer::Normalizer::normalize_reparseable_source(&program, crate::NormalizationLevel::N1)
        };
        let text = written("가들 <- 차림[0, 1]. 나들 <- 차림[0, 1]. (ㄱ) 가들, (ㄴ) 나들에 대해 { (ㄱ * 10 + ㄴ) 보여주기. }.");
        assert!(text.contains("(ㄱ) 가들, (ㄴ) 나들에 대해 {"), "{text}");
        assert!(!text.contains(crate::ast::JOINED_AXIS_SOURCE), "{text}");
        assert_eq!(written(&text), text);
        for source in [
            "가들 <- 차림[0, 1]. (ㄱ) 가들, (ㄴ) 0..<2, (ㄷ:바른수) 차림[5, 6]에 대해 { (ㄱ + ㄴ + ㄷ) 보여주기. }.",
            "가들 <- 차림[0, 1]. (ㄱ) 가들, (ㄴ) 가들에 대해 { (ㄴ == 1)이면 { 멈추기. }. (ㄱ) 보여주기. }.",
        ] {
            assert_eq!(written(&written(source)), written(source), "{source}");
        }
        let error = rejection("가들 <- 차림[0, 1]. (ㄱ) 가들, (ㄱ) 가들에 대해 { ㄱ 보여주기. }.");
        assert!(error.message.contains("E_FOREACH_AXIS_DUPLICATE"), "{}", error.message);
        // No source may lean on another axis name, even when an outer name of that spelling exists.
        for source in [
            "(ㄱ) 0..<2, (ㄴ) ㄱ..<3에 대해 { ㄴ 보여주기. }.",
            "ㄱ <- 1. (ㄱ) 0..<2, (ㄴ) ㄱ..<3에 대해 { ㄴ 보여주기. }.",
            "ㄴ <- 1. (ㄱ) ㄴ..<3, (ㄴ) 0..<2에 대해 { ㄴ 보여주기. }.",
            "ㄱ <- 1. (ㄱ) 0..<2, (ㄴ) 0..<2, (ㄷ) 차림[(ㄱ + ㄴ)]에 대해 { ㄷ 보여주기. }.",
        ] {
            let error = rejection(source);
            assert!(error.message.contains("E_FOREACH_AXIS_DEPENDS"), "{source}\n{}", error.message);
        }
        parse_v25("ㄱ <- 1. (ㄱ) 0..<2에 대해 { (ㄴ) ㄱ..<3에 대해 { ㄴ 보여주기. }. }.", "nested.ddn").unwrap();
        parse_v25("끝 <- 3. (ㄱ) 0..<끝, (ㄴ) 0..<끝에 대해 { ㄴ 보여주기. }.", "shared.ddn").unwrap();
        parse_v25("ㄱ <- 1. (ㄱ) 0..<2에 대해 { (ㄴ) ㄱ..<3에 대해 { ㄴ 보여주기. }. }.", "nested.ddn").unwrap();
        parse_v25("끝 <- 3. (ㄱ) 0..<끝, (ㄴ) 0..<끝에 대해 { ㄴ 보여주기. }.", "shared.ddn").unwrap();
    }

    #[test]
    fn a_step_word_that_cannot_be_read_says_how_to_write_it() {
        for source in [
            "(ㄱ) 6..=0 (-2)씩에 대해 { ㄱ 보여주기. }.",
            "(ㄱ) 6..=0 -2씩에 대해 { ㄱ 보여주기. }.",
            "((0..=(4) 2씩) 길이) 보여주기.",
            "((0..=(4) 2씩)[1]) 보여주기.",
        ] {
            let error = rejection(source);
            assert!(error.message.contains("E_RANGE_STEP_SHAPE"), "{source}\n{}", error.message);
        }
        for source in [
            "(ㄱ) 6..(-2)..=0에 대해 { ㄱ 보여주기. }.",
            "(ㄱ) 0..=(4) 2씩에 대해 { ㄱ 보여주기. }.",
            "(ㄱ) 0..=6 - 2에 대해 { ㄱ 보여주기. }.",
            "값 <- 6 - 2. (ㄱ) 0..=값 2씩에 대해 { ㄱ 보여주기. }.",
        ] {
            parse_v25(source, "step.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
        let error = rejection("(ㄱ) 1..=3, (ㄴ) 1..=ㄱ에 대해 { ㄴ 보여주기. }.");
        assert!(error.message.contains("E_FOREACH_AXIS_DEPENDS"), "{}", error.message);
        // A step word too large for the small number it carries is refused before the run.
        for source in [
            "(ㄱ) 0..=4 2147483648씩에 대해 { ㄱ 보여주기. }.",
            "(ㄱ) 0..=200000000000000000000 100000000000000000000씩에 대해 { ㄱ 보여주기. }.",
        ] {
            let error = rejection(source);
            assert!(error.message.contains("E_RANGE_STEP_SHAPE") && error.message.contains("가운데"), "{source}\n{}", error.message);
        }
        parse_v25("(ㄱ) 0..=4 2147483647씩에 대해 { ㄱ 보여주기. }.", "step.ddn").unwrap();
        parse_v25("(ㄱ) 0..5000000000..=10000000000에 대해 { ㄱ 보여주기. }.", "step.ddn").unwrap();
        // A pin name, a field label and a field read spell an axis name without reading it.
        for source in [
            "(값) 0..<2, (칸) (값=2) 목록만들기에 대해 { 칸 보여주기. }.",
            "(값) 0..<2, (칸) 차림[(값: 2)]에 대해 { 칸 보여주기. }.",
            "묶음 <- (값: 2). (값) 0..<2, (칸) 차림[묶음.값]에 대해 { 칸 보여주기. }.",
        ] {
            parse_v25(source, "axis.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
        for source in [
            "(값) 0..<2, (칸) (값=값) 목록만들기에 대해 { 칸 보여주기. }.",
            "(값) 0..<2, (칸) 차림[(값: 값)]에 대해 { 칸 보여주기. }.",
            "(값) 0..<2, (칸) 차림[값.값]에 대해 { 칸 보여주기. }.",
        ] {
            let error = rejection(source);
            assert!(error.message.contains("E_FOREACH_AXIS_DEPENDS"), "{source}\n{}", error.message);
        }
    }

    #[test]
    fn forms_that_only_look_retired_still_parse() {
        for source in [
            "(ㄱ:바른수) 평균고르기:바른수:셈씨 := { 평균고르기 <- ㄱ. }. ((3) 평균고르기) 보여주기.",
            "값 <- 1. (값 < 3)인 동안 { 값 <- 값 + 1. }.",
            "값 <- 1. (매마디)마다 { (값 > 0)이면 { 값 보여주기. }. }.",
            "\"{ 1 }하고\" 보여주기.",
        ] {
            parse_v25(source, "kept.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
        }
    }

    #[test]
    fn only_a_condition_chain_without_a_last_else_is_reported_once() {
        for (source, count) in [
            ("ㄱ <- 1. (ㄱ < 1)이면 { 1 보여주기. }.", 0),
            ("ㄱ <- 1. (ㄱ < 1)이면 { 1 보여주기. } 아니면 { 2 보여주기. }.", 0),
            ("ㄱ <- 1. (ㄱ < 1)이면 { 1 보여주기. } 아니면 (ㄱ < 2)이면 { 2 보여주기. }.", 1),
            ("ㄱ <- 1. (ㄱ < 1)이면 { 1 보여주기. } 아니면 (ㄱ < 2)이면 { 2 보여주기. } 아니면 (ㄱ < 3)이면 { 3 보여주기. }.", 1),
            ("ㄱ <- 1. (ㄱ < 1)이면 { 1 보여주기. } 아니면 (ㄱ < 2)이면 { 2 보여주기. } 아니면 { }.", 0),
            ("ㄱ <- 1. (ㄱ < 1)이면 { 1 보여주기. } 아니면 { (ㄱ < 2)이면 { 2 보여주기. }. }.", 0),
            ("일:움직씨 := { ㄱ := 1. (ㄱ < 1)이면 { 1 보여주기. } 아니면 (ㄱ < 2)이면 { 2 보여주기. }. }.", 1),
        ] {
            let mut program = parse_v25(source, "chain.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            let report = crate::canonicalize(&mut program).unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            let found = report.warnings.iter().filter(|warning| warning.code == "W_CONDITION_CHAIN_OPEN").count();
            assert_eq!(found, count, "{source}");
        }
    }

    #[test]
    fn a_stated_law_is_reported_as_stated_only() {
        for (source, count) in [
            ("n 이 바른수 낱낱에 대해 { n > 5. }. \"끝\" 보여주기.", 1),
            ("n 이 바른수 중 하나가 { n > 5. }.", 1),
            ("n 이 바른수 낱낱에 대해 { n > 5. }. m 이 바른수 낱낱에 대해 { m == m. }.", 2),
            ("(참)이면 { n 이 바른수 낱낱에 대해 { n > 5. }. }.", 1),
            ("값 <- 1. (번) 1..=3에 대해 { 값 <- 값 + 번. }. 값 보여주기.", 0),
        ] {
            let mut program = parse_v25(source, "law.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            let report = crate::canonicalize(&mut program).unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            let found: Vec<_> = report.warnings.iter().filter(|warning| warning.code == "W_LAW_STATED_ONLY").collect();
            assert_eq!(found.len(), count, "{source}");
            for warning in found {
                assert!(source[warning.span.start..warning.span.end].contains("에 대해") || source[warning.span.start..warning.span.end].contains("하나가"), "{source}");
            }
        }
    }

    #[test]
    fn a_value_choice_is_read_written_and_read_again() {
        for source in [
            "ㄱ <- 3. ㄴ <- ((ㄱ > 2)이면 10 아니면 20). ㄴ 보여주기.",
            "ㄱ <- 3. (ㄱ > 2)이면 10 아니면 20 -> ㄴ. ㄴ 보여주기.",
            "ㄱ <- 3. (((ㄱ > 2)이면 10 아니면 20) + 1) 보여주기.",
            "ㄱ <- 3. ((ㄱ > 2)이면 ((ㄱ > 5)이면 1 아니면 2) 아니면 3) 보여주기.",
        ] {
            let program = parse_v25(source, "choice.ddn").unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            let written =
                crate::normalizer::Normalizer::normalize_reparseable_source(&program, crate::NormalizationLevel::N1);
            assert!(written.contains("이면") && written.contains("아니면"), "{source}\n{written}");
            let again = parse_v25(&written, "choice.ddn").unwrap_or_else(|error| panic!("{written}\n{}", error.message));
            let rewritten =
                crate::normalizer::Normalizer::normalize_reparseable_source(&again, crate::NormalizationLevel::N1);
            assert_eq!(written, rewritten, "{source}");
        }
        for (source, code) in [
            ("ㄱ <- 3. ㄴ <- (ㄱ > 2)이면 10 아니면 20.", "E_CHOICE_GROUP"),
            ("ㄱ <- 3. ㄴ <- ((ㄱ > 2)이면 10).", "E_CHOICE_ELSE"),
            ("ㄱ <- 3. ㄴ <- ((ㄱ > 2)이면 10 아니면 (ㄱ > 1)이면 20 아니면 30).", "E_CHOICE_CHAIN"),
        ] {
            let error = parse_v25(source, "choice.ddn").expect_err(source);
            assert!(error.message.contains(code), "{source}\n{}", error.message);
        }
        // 할 일을 가르는 조건문은 그대로 읽힌다.
        parse_v25("ㄱ <- 3. (ㄱ > 2)이면 { 1 보여주기. } 아니면 { 2 보여주기. }.", "choice.ddn").expect("조건문");
    }
}
