//! Existing callable declarations, forms, parameters and type syntax; all method bodies and identities retained.
use super::*;

#[cfg(test)]
mod w22_tests {
    use crate::{parse_v25, parse_v25_and_normalize};
    use crate::ast::TopLevelItem;
    use crate::normalizer::NormalizationLevel;

    #[test]
    fn guseil_relation_requires_its_own_parser_instead_of_an_ordinary_call() {
        let adoption = "눈금자~는 높이를읽음~이라는 구실~을 막대읽기~로 맡음.";
        let requirement = "(값씨:씨자리, 값씨~는 비교할수있음~이라는 구실~을 맡아야함) 두고 (값:값씨) 읽기:값씨:셈씨 := { 읽기 <- 값. }.";
        for source in [adoption, requirement] {
            let error = parse_v25(source, "guseil.ddn").unwrap_err();
            assert_eq!(error.code(), "E_V1_GUSEIL_UNSUPPORTED", "{error:?}");
            assert!(source[error.span.start..error.span.end].starts_with("구실~을"));
            assert!(parse_v25_and_normalize(source, "guseil.ddn", NormalizationLevel::N1).is_err());
        }
        for source in ["구실 := 3. 구실 보여주기.", "엉뚱 := 3. 엉뚱 보여주기.",
            "눈금자~는 높이를읽음~이라는 엉뚱~을 막대읽기~로 맡음."] {
            parse_v25(source, "ordinary.ddn").unwrap();
        }
    }

    #[test]
    fn w22_explicit_same_binder_is_not_a_default_and_roundtrips() {
        let source = "(값=값:셈수~을) 두배하다:셈수:셈씨 := { 두배하다 <- 값 * 2. }.";
        let p = parse_v25(source, "binder.ddn").unwrap();
        let TopLevelItem::SeedDef(seed) = &p.items[0];
        assert_eq!(seed.params[0].explicit_local_name.as_deref(), Some("값"));
        assert!(seed.params[0].default_value.is_none());
        let canon = parse_v25_and_normalize(source, "binder.ddn", NormalizationLevel::N1).unwrap();
        // RD602: exact same-spelling full and short inputs canon to short.
        assert!(canon.contains("값:8셈수"));
        assert!(!canon.contains("값=값:"));
        assert_eq!(p.origin.source, source);
        assert_eq!(canon, parse_v25_and_normalize(&canon, "binder.ddn", NormalizationLevel::N1).unwrap());
    }

    #[test]
    fn w22_distinct_binder_is_not_silently_rebound() {
        let source = "(공개=지역:셈수~을) 두배하다:셈수:셈씨 := { 두배하다 <- 지역 * 2. }.";
        let error = parse_v25(source, "binder.ddn").unwrap_err();
        assert!(error.message.contains("E_CALLABLE_LOCAL_BINDER_UNSUPPORTED"));
    }

    #[test]
    fn w22_existing_default_and_explicit_morphology_remain_separate() {
        let p = parse_v25("(값:셈수=2) 두배하다:셈수:셈씨 := { 두배하다 <- 값 * 2. }.", "default.ddn").unwrap();
        let TopLevelItem::SeedDef(seed) = &p.items[0];
        assert!(seed.params[0].explicit_local_name.is_none());
        assert!(seed.params[0].default_value.is_some());
        let p = parse_v25("(대상=대상:셈수~을) 돕다{도우~도와}:셈수:셈씨 := { 돕다 <- 대상. }.", "forms.ddn").unwrap();
        let TopLevelItem::SeedDef(seed) = &p.items[0];
        assert_eq!(seed.alternate_forms, vec!["도우", "도와"]);
        assert_eq!(seed.rd714_first_call_forms(), vec!["돕기", "도우기", "도와기"]);
    }

    #[test]
    fn rd714_arrow_forms_and_short_form_hint() {
        for (name, form) in [("두배", "두배하기"), ("더하", "더하기")] {
            let source = format!("{name} (값:바른수 --> 바른수) := 값 * 2. ((값=9) {form}) 보여주기.");
            parse_v25(&source, "arrow.ddn").unwrap();
        }
        let source = "두배 (값:바른수 --> 바른수) := 값 * 2. ((값=9) 두배기) 보여주기.";
        let error = parse_v25(source, "arrow.ddn").unwrap_err();
        assert!(error.message.contains("두배하기"), "{}", error.message);
        // 연구82(v25.167.0) §2 replaces the RD-714 rule that expanded only the first ending `기`:
        // 「첫 E 한정은 새 판에서 등록·허용된 어미군으로 확장」. §3-1: the endings go on the same base.
        for form in ["두배하고", "두배하면", "두배하면서"] {
            parse_v25(&source.replace("두배기", form), "arrow.ddn").unwrap();
        }
        for form in ["두배고", "두배면", "두배면서"] {
            let error = parse_v25(&source.replace("두배기", form), "arrow.ddn").unwrap_err();
            assert!(error.message.contains(&form.replace("두배", "두배하")), "{}", error.message);
        }
    }

    // LANG v25.156.0 §3.4: 「실제 인자0 호출은 명시 등록 하기형으로 쓴다. root와 callable 본문에
    // 같은 규칙을 적용한다」. A hook body and a `…에 대해` body are no exception.
    #[test]
    fn rd714_niladic_form_is_a_call_in_hook_and_foreach_bodies() {
        use crate::{Expr, ExprKind, Stmt};
        fn calls(stmts: &[Stmt], found: &mut Vec<String>) {
            fn expr(e: &Expr, found: &mut Vec<String>) {
                match &e.kind {
                    ExprKind::Call { func, args } => { found.push(func.clone()); for arg in args { expr(&arg.expr, found); } }
                    ExprKind::Var(name) => found.push(format!("이름:{name}")),
                    _ => {}
                }
            }
            for stmt in stmts { match stmt {
                Stmt::Expr { expr: e, .. } | Stmt::Show { expr: e, .. } => expr(e, found),
                Stmt::Mutate { value, .. } | Stmt::Definition { value, .. } => expr(value, found),
                Stmt::DeclBlock { items, .. } => for item in items { if let Some(value) = &item.value { expr(value, found); } },
                Stmt::If { then_body, .. } => calls(&then_body.stmts, found),
                Stmt::Hook { body, .. } | Stmt::ForEach { body, .. } => calls(&body.stmts, found),
                _ => {}
            } }
        }
        let defs = "알림:움직씨 := { 1 보여주기. }.\n일곱:바른수:셈씨 := { 일곱 <- 7. }.\n";
        for (body, wanted) in [
            ("(매마디)마다 { 알림하기. }.", vec!["알림"]),
            ("(매마디)마다 { ㄱ := 일곱하기. }.", vec!["일곱"]),
            ("(매마디)마다 { (1 == 1)이면 { 알림하기. }. }.", vec!["알림"]),
            ("(시작)할때 { 알림하기. }.", vec!["알림"]),
            ("(ㄴ) 차림[1, 2]에 대해 { 알림하기. }.", vec!["알림"]),
            // A name the source writes with the same spelling stays a name.
            ("(매마디)마다 { 알림하기 := 3. 알림하기 보여주기. }.", vec!["이름:알림하기"]),
            // The bare name is not a call (§3.4: `결과 := 일곱.`은 호출이 아니다).
            ("(매마디)마다 { ㄱ := 일곱. }.", vec!["이름:일곱"]),
        ] {
            let program = parse_v25(&format!("{defs}{body}"), "hook.ddn").unwrap_or_else(|error| panic!("{body}: {}", error.message));
            let mut found = Vec::new();
            calls(&program.root_stmts, &mut found);
            for item in &program.items { let TopLevelItem::SeedDef(seed) = item; if !["알림", "일곱"].contains(&seed.canonical_name.as_str()) { if let Some(b) = &seed.body { calls(&b.stmts, &mut found); } } }
            assert_eq!(found.iter().filter(|name| !name.starts_with("이름:ㄱ") && !name.starts_with("이름:ㄴ")).cloned().collect::<Vec<_>>(), wanted, "{body}");
        }
    }

    #[test]
    fn rd714_explicit_stems_take_the_registered_endings_as_written() {
        let header = "(대상=대상:바른수~을) 돕다{거들}:바른수:셈씨 := { 돕다 <- 대상. }.";
        // 연구82(v25.167.0) §2 (the same replacement) and §3-2: each stem takes every registered
        // ending as written, and nothing else is added to it.
        for form in ["돕기", "거들기", "돕고", "돕면", "돕면서", "거들고", "거들면", "거들면서"] {
            parse_v25(&format!("{header} (3을 {form}) 보여주기."), "forms.ddn").unwrap();
        }
        for form in ["거들", "거들하기", "거들하고", "돕다기", "돕다고", "돕하고"] {
            assert!(parse_v25(&format!("{header} (3을 {form}) 보여주기."), "forms.ddn").is_err(), "{form}");
        }
    }
}

impl Parser {
    /// `첫째를 (0 - 1)로 늘린 …`: a particle attached to the closing parenthesis
    /// makes the group an argument. `이름 (핀:씨 --> 씨) := …` never has one there.
    fn grouped_value_takes_a_particle(&self) -> bool {
        if !self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LParen)) {
            return false;
        }
        let mut depth = 0usize;
        for pair in self.tokens[self.pos + 1..].windows(2) {
            match pair[0].kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return pair[0].span.end == pair[1].span.start
                            && matches!(pair[1].kind, TokenKind::Ident(_) | TokenKind::Josa(_));
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    pub(super) fn is_root_statement_start(&self) -> bool {
        if self.source_epoch == SourceEpoch::V25 && self.short_promise_end().is_some() {
            return true;
        }
        if self.is_required_call_stmt_start() {
            return true;
        }
        match &self.current().kind {
            TokenKind::Ident(_) | TokenKind::Josa(_) => {
                let v25 = self.source_epoch == SourceEpoch::V25;
                if v25 && self.is_attached_natural_foreach_head() {
                    return true;
                }
                if v25 && self.current().raw == "모음"
                    && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LBrace))
                {
                    return true;
                }
                if v25 && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Colon)) {
                    // Typed values use the statement grammar, including applied
                    // types. Preserve callable kinds and declaration bodies.
                    for (index, token) in self.tokens.iter().enumerate().skip(self.pos + 2) {
                        match token.kind {
                            TokenKind::KwImeumssi
                            | TokenKind::KwUmjikssi
                            | TokenKind::KwValueFunc
                            | TokenKind::KwHeureumssi
                            | TokenKind::KwGallaessi
                            | TokenKind::KwRelationssi
                            | TokenKind::KwSam
                            | TokenKind::KwIeumssi
                            | TokenKind::KwSemssi => return false,
                            TokenKind::Define | TokenKind::Equals => {
                                return !matches!(
                                    self.tokens.get(index + 1).map(|next| &next.kind),
                                    Some(TokenKind::LBrace)
                                );
                            }
                            TokenKind::Dot | TokenKind::Eof => return false,
                            _ => {}
                        }
                    }
                    return false;
                }
                if v25
                    && !self.peek_kind_n_is(1, |kind| {
                        matches!(kind, TokenKind::Colon | TokenKind::LParen | TokenKind::LBrace)
                    })
                {
                    return true;
                }
                if v25 && self.grouped_value_takes_a_particle() {
                    return true;
                }
                self.peek_kind_n_is(1, |kind| {
                    matches!(
                        kind,
                        TokenKind::Define
                            | TokenKind::Arrow
                            | TokenKind::RightArrow
                            | TokenKind::PlusArrow
                            | TokenKind::MinusArrow
                            | TokenKind::PlusEqual
                            | TokenKind::MinusEqual
                        | TokenKind::Dot
                        | TokenKind::KwBoyeojugi
                            | TokenKind::KwTolabogi
                    ) || (v25 && matches!(kind, TokenKind::Equals))
                })
            }
            // Callable headers begin with an identifier or parameter list.
            // Other statement heads (condition/loop/control and braced
            // expression conditions) are root-program statements.
            TokenKind::LParen if self.source_epoch == SourceEpoch::V25 => {
                if self.find_matching_rparen_after_current_lparen().is_some_and(|end|
                    self.tokens.get(end + 1).is_some_and(|token| token.raw == "두고")) {
                    return false;
                }
                let mut depth = 0usize;
                for (index, token) in self.tokens.iter().enumerate().skip(self.pos) {
                    match token.kind {
                        TokenKind::LParen => depth += 1,
                        TokenKind::RParen => {
                            depth -= 1;
                            if depth == 0 {
                                // A declaration continues as `(pins) name:` or
                                // `(pins) name{alternate~...}:`.
                                // Empty and ordinary argument lists belong to
                                // the root statement/call parser.
                                if !matches!(
                                    self.tokens.get(index + 1).map(|token| &token.kind),
                                    Some(TokenKind::Ident(_) | TokenKind::Josa(_))
                                ) {
                                    return true;
                                }
                                if matches!(
                                    self.tokens.get(index + 2).map(|token| &token.kind),
                                    Some(TokenKind::Colon)
                                ) {
                                    return false;
                                }
                                if matches!(
                                    self.tokens.get(index + 2).map(|token| &token.kind),
                                    Some(TokenKind::LBrace)
                                ) {
                                    for (close_index, token) in
                                        self.tokens.iter().enumerate().skip(index + 3)
                                    {
                                        match token.kind {
                                            TokenKind::RBrace => {
                                                return !matches!(
                                                    self.tokens
                                                        .get(close_index + 1)
                                                        .map(|next| &next.kind),
                                                    Some(TokenKind::Colon)
                                                );
                                            }
                                            TokenKind::Eof => return true,
                                            _ => {}
                                        }
                                    }
                                }
                                return true;
                            }
                        }
                        TokenKind::Eof => break,
                        _ => {}
                    }
                }
                false
            }
            TokenKind::LParen => {
                let mut depth = 0;
                for (offset, token) in self.tokens[self.pos..].iter().enumerate() {
                    match token.kind {
                        TokenKind::LParen => depth += 1,
                        TokenKind::RParen => {
                            depth -= 1;
                            if depth == 0 {
                                return !self.peek_kind_n_is(offset + 2, |kind| matches!(kind, TokenKind::Colon));
                            }
                        }
                        _ => {}
                    }
                }
                false
            }
            _ => true,
        }
    }
    pub(super) fn is_vc04_schema_start(&self) -> bool {
        self.is_vc04_schema_header_at(self.pos)
    }
    fn vc04_schema_category(&self, word: &str) -> Option<SchemaCategory> {
        match word {
            "임자" => Some(SchemaCategory::Subject),
            "이름씨" => Some(SchemaCategory::NominalValue),
            _ if self.j1_executable_type_roles
                && crate::dialect::j1_role_term("임자").is_some_and(|(term, _)| word == term) =>
                Some(SchemaCategory::Subject),
            _ if self.j1_executable_type_roles
                && crate::dialect::j1_role_term("이름씨").is_some_and(|(term, _)| word == term) =>
                Some(SchemaCategory::NominalValue),
            _ => None,
        }
    }

    pub(super) fn is_vc04_schema_header_at(&self,index:usize)->bool {
        let Some(row)=self.tokens.get(index..index+5)else{return false};
        let Some(category) = self.vc04_schema_category(&row[2].raw) else { return false };
        self.source_epoch==SourceEpoch::V25&&matches!(row[0].kind,TokenKind::Ident(_))
            &&matches!(row[1].kind,TokenKind::Colon)
            &&matches!(row[3].kind,TokenKind::Define)&&matches!(row[4].kind,TokenKind::LBrace)
            &&!(category == SchemaCategory::Subject && self.is_existing_reaction_owner_body(index+5))
    }
    /// Preserve the already-supported RD-293/445 owner body, not a permissive
    /// fallback for malformed slot schemas. The actual legacy parser remains
    /// responsible for admitting its receiver/provider declaration.
    pub(super) fn is_existing_reaction_owner_body(&self,start:usize)->bool {
        if !self.tokens.get(start).is_some_and(|t|matches!(t.kind,TokenKind::LParen)){return false;}
        let mut depth=0;
        for (index,token) in self.tokens.iter().enumerate().skip(start){
            match token.kind{
                TokenKind::LParen=>depth+=1,
                TokenKind::RParen=>{depth-=1;if depth==0 {
                    let raw=|offset:usize|self.tokens.get(index+offset).map(|t|t.raw.as_str());
                    let provider=self.tokens.get(index+2).is_some_and(|t|matches!(t.kind,TokenKind::Colon))
                        &&self.tokens.get(index+3).is_some_and(|t|matches!(t.kind,TokenKind::KwUmjikssi))
                        &&self.tokens.get(index+4).is_some_and(|t|matches!(t.kind,TokenKind::LBrace));
                    let receiver=matches!(raw(1),Some("를"|"을"))&&raw(2)==Some("받으면");
                    return provider||receiver;
                }},
                TokenKind::Dot|TokenKind::Eof=>return false,
                _=>{},
            }
        }
        false
    }

    pub(super) fn named_schema_head(&self) -> bool {
        self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::LParen)
            && self.find_matching_rparen_after_current_lparen().is_some_and(|end| {
                self.tokens.get(end + 1..end + 6).is_some_and(|head| {
                    matches!(head[0].kind, TokenKind::Ident(_))
                        && matches!(head[1].kind, TokenKind::Colon)
                        && self.vc04_schema_category(&head[2].raw) == Some(SchemaCategory::NominalValue)
                        && matches!(head[3].kind, TokenKind::Define)
                        && matches!(head[4].kind, TokenKind::LBrace)
                })
            })
    }

    pub(super) fn parse_vc04_schema(&mut self) -> Result<SeedDef, ParseError> {
        let start = self.current_span();
        let leading = self.check(&TokenKind::LParen);
        let mut params = if leading { self.parse_params()? } else { Vec::new() };
        if leading && params.iter().any(|pin| pin.type_ref == TypeRef::Infer
            || pin.default_value.is_some() || pin.optional || !pin.josa_list.is_empty()
            || pin.explicit_local_name.is_some()) {
            return Err(self.error("E_SCHEMA_SLOT_TYPE: 성분은 이름:씨로 적으세요"));
        }
        let name = self.expect_ident("schema 이름")?.name().to_owned();
        self.expect(&TokenKind::Colon, ":")?;
        let category_token = self.advance();
        let category = self.vc04_schema_category(&category_token.raw)
            .ok_or_else(|| self.error("E_SCHEMA_CATEGORY: 임자 또는 이름씨가 필요합니다"))?;
        self.expect(&TokenKind::Define, ":=")?;
        self.expect(&TokenKind::LBrace, "{")?;
        if leading && !self.check(&TokenKind::RBrace) {
            return Err(self.error("E_SCHEMA_SLOT_DUPLICATE: 성분은 이름씨 앞에만 적으세요"));
        }
        let mut names = HashSet::new();
        while !self.check(&TokenKind::RBrace) {
            let slot_start = self.current_span();
            let pin_name = self.expect_ident("schema 성분 이름")?.name().to_owned();
            if !names.insert(pin_name.clone()) {
                return Err(self.error("E_SCHEMA_SLOT_DUPLICATE: 같은 성분 이름을 중복 선언할 수 없습니다"));
            }
            self.expect(&TokenKind::Colon, ":")?;
            let type_ref = self.parse_type_ref()?;
            if type_ref == TypeRef::Infer {
                return Err(self.error("E_SCHEMA_SLOT_TYPE: 성분의 씨를 명시해야 합니다"));
            }
            self.expect(&TokenKind::Dot, "schema 성분 선언의 마침표 `.`")?;
            params.push(ParamPin { id: self.next_id(), span: slot_start.merge(&self.previous_span()),
                pin_name, explicit_local_name: None, type_ref, default_value: None, optional: false, josa_list: Vec::new() });
        }
        self.expect(&TokenKind::RBrace, "}")?;
        self.expect(&TokenKind::Dot, "schema 정의의 마침표 `.`")?;
        Ok(SeedDef { type_params: Vec::new(), proof_header: None, recursion_contract: None, id: self.next_id(), span: start.merge(&self.previous_span()),
            canonical_name: name, alternate_forms: Vec::new(), seed_kind: SeedKind::Schema(category),
            params, result_type: None, body: None, modifiers: Vec::new() })
    }

    pub(super) fn parse_seed_def(&mut self) -> Result<SeedDef, ParseError> {
        if self.check_ident() && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::LParen)) {
            return self.parse_named_single_expression_callable();
        }
        let start = self.current_span();
        let mut proof_header = None;
        let mut recursion_syntax = None;
        let mut type_params = Vec::new();
        if self.source_epoch == SourceEpoch::V25
            && self.find_matching_rparen_after_current_lparen().is_some_and(|end|
                self.tokens.get(end + 1).is_some_and(|token| token.raw == "두고"))
        {
            self.expect(&TokenKind::LParen, "(")?;
            let mut propositions = Vec::new();
            loop {
                if let Some(error) = self.unsupported_guseil_relation(true) { return Err(error); }
                if self.current().raw == "되부름" {
                    if recursion_syntax.is_some() {
                        return Err(self.error("E_RECURSION_CONTRACT_DUPLICATE: 되부름 계약은 하나만 적습니다"));
                    }
                    recursion_syntax = Some(self.parse_recursion_contract()?);
                    if !self.check(&TokenKind::Comma) { break; }
                    self.advance();
                    continue;
                }
                let span = self.current_span();
                let name = self.expect_ident("정적 매개변수")?.name().to_owned();
                self.expect(&TokenKind::Colon, ":")?;
                let kind = self.expect_ident("세움 또는 씨자리")?.raw.clone();
                if !matches!(kind.as_str(), "세움" | "씨자리") || name == "_" {
                    return Err(self.error("E_PROOF_STATIC_PARAMETER: 명시적인 세움 매개변수가 필요합니다"));
                }
                if propositions.iter().any(|(prior, _)| prior == &name)
                    || type_params.iter().any(|prior: &TypeParamDef| prior.name == name) {
                    return Err(self.error("E_GENERIC_DUPLICATE_PARAMETER: 정적 매개변수 이름이 중복됩니다"));
                }
                let span = span.merge(&self.previous_span());
                if kind == "씨자리" {
                    type_params.push(TypeParamDef { id: self.next_id(), name, span });
                } else {
                    propositions.push((name, span));
                }
                if !self.check(&TokenKind::Comma) { break; }
                self.advance();
            }
            self.expect(&TokenKind::RParen, ")")?;
            self.expect_ident("두고")?;
            if !propositions.is_empty() {
                if !type_params.is_empty() {
                    return Err(self.error("E_GENERIC_PROOF_HEADER_UNSUPPORTED: 씨자리와 세움을 함께 쓰는 머리는 아직 지원하지 않습니다"));
                }
                proof_header = Some(ProofHeader { propositions, evidence_bindings: Vec::new() });
            }
        }
        let params = if self.check(&TokenKind::LParen) {
            self.parse_params_with_proof_header(proof_header.as_mut())?
        } else {
            Vec::new()
        };
        // R3 has an already named structure goal, rather than a fresh P:세움
        // binder. Preserve the actual authored pin/local binding for consumers.
        // This is parser provenance, not admission or checker acceptance.
        if proof_header.is_none() && params.iter().any(|pin| matches!(
            &pin.type_ref, TypeRef::Applied { name, args }
                if name == "보임" && matches!(args.as_slice(), [TypeRef::StructureLaw { .. } | TypeRef::AlgebraEquality { .. } | TypeRef::AlgebraNonzero { .. }])
        )) {
            proof_header = Some(ProofHeader {
                propositions: Vec::new(),
                evidence_bindings: params.iter().map(|pin| ProofEvidenceBinding {
                    public_pin: pin.pin_name.clone(), local_name: pin.pin_name.clone(), span: pin.span,
                }).collect(),
            });
        }
        let recursion_contract = recursion_syntax.map(|(criterion_name, span, decrease)| {
            let mut candidates = params.iter().filter(|param| param.pin_name == criterion_name);
            let first = candidates.next();
            let pin = first.filter(|_| candidates.next().is_none()).ok_or_else(|| ParseError {
                span,
                message: "E_RECURSION_CRITERION_PIN: 기준은 이 정의 머리의 받는자리 하나여야 합니다".into(),
            })?;
            Ok::<_, ParseError>(RecursionContract { criterion_pin: pin.id, criterion_name, span, decrease })
        }).transpose()?;
        let name_token = self.expect_ident("씨앗 이름")?;
        let name_span = self.to_ast_span(name_token.span);
        let name = name_token.name().to_owned();
        let alternate_forms =
            if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::LBrace) {
                self.parse_callable_alternate_forms(&name)?
            } else {
                Vec::new()
            };
        self.expect(&TokenKind::Colon, ":")?;
        // Full callable declarations place an explicit result type between the
        // preferred name and the callable kind:
        // `(pins) name:Result:셈씨 := { ... }`.
        let parenthesized_goal = self.find_matching_rparen_after_current_lparen()
            .is_some_and(|end| self.tokens.get(end + 1).is_some_and(|t| t.raw == "보임")
                && self.tokens.get(end + 2).is_some_and(|t| matches!(t.kind, TokenKind::Colon)));
        let has_result_type = self.source_epoch == SourceEpoch::V25
            && (parenthesized_goal || self.tokens[self.pos..]
                .iter()
                .take_while(|token| {
                    !matches!(
                        token.kind,
                        TokenKind::Define | TokenKind::Equals | TokenKind::LBrace | TokenKind::Eof
                    )
                })
                .any(|token| matches!(token.kind, TokenKind::Colon)));
        let result_type = if has_result_type {
            let result_type = self.parse_type_ref()?;
            self.expect(&TokenKind::Colon, ":")?;
            Some(result_type)
        } else {
            None
        };
        let kind_word = self.current().raw.clone();
        let kind = self.parse_seed_kind()?;
        // RD714 takes the authored v25 canonical name as written. A spelling
        // ending in a generated suffix is not evidence of a different owner.
        // Legacy profiles and other definition kinds keep their prior gate.
        let rd714_authored_name = self.source_epoch == SourceEpoch::V25
            && matches!(kind, SeedKind::Semssi | SeedKind::Umjikssi)
            && alternate_forms.is_empty();
        if kind != SeedKind::Product && alternate_forms.is_empty()
            && !self.first_callable_ddl && !rd714_authored_name {
            self.validate_seed_name_tail(&name, start)?;
        }
        if result_type.is_some() && !matches!(kind, SeedKind::Semssi | SeedKind::Umjikssi) {
            return Err(self.error("결과 타입이 있는 셈씨 또는 움직씨 선언"));
        }
        if self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::Equals) {
            return Err(ParseError {
                span: self.current_span(),
                message: format!("E_V25_DEFINITION_MIGRATION_REQUIRED: {kind_word}{} 처음 정의할 때는 `:=`를 씁니다.", object_particle(&kind_word)),
            });
        }
        match self.source_epoch {
            SourceEpoch::V25 => self.expect(&TokenKind::Define, ":=")?,
            SourceEpoch::PreV25 => self.expect(&TokenKind::Equals, "=")?,
        };
        if self.first_callable_ddl {
            self.expect(&TokenKind::LBrace, "DDL 본문 생략의 {")?;
            self.expect(&TokenKind::DotDot, "DDL 본문 생략의 ..")?;
            self.expect(&TokenKind::Dot, "DDL 본문 생략의 .")?;
            self.expect(&TokenKind::RBrace, "DDL 본문 생략의 }")?;
            self.expect(&TokenKind::Dot, "DDL 선언 마침표")?;
            let seed = SeedDef {
                type_params, proof_header, recursion_contract, id: self.next_id(), span: start.merge(&self.previous_span()),
                canonical_name: name, alternate_forms, seed_kind: kind, params, result_type,
                body: None, modifiers: Vec::new(),
            };
            self.authored_definition_name_spans.insert(seed.id, name_span);
            return Ok(seed);
        }
        if result_type.is_some() && !self.check(&TokenKind::LBrace) {
            return Err(self.error("결과 타입이 있는 선언의 `{ ... }` 본문"));
        }
        self.enter_scope();
        if let Some(result_type) = &result_type {
            self.declare_typed_name(&name, result_type);
        }
        let mut has_result_place = result_type.is_some();
        for param in &params {
            let local_name = proof_header.as_ref().and_then(|header|
                header.evidence_bindings.iter().find(|binding| binding.public_pin == param.pin_name))
                .map(|binding| binding.local_name.as_str()).unwrap_or(&param.pin_name);
            has_result_place &= local_name != name;
            self.declare_typed_name(local_name, &param.type_ref);
        }
        self.seed_kind_stack.push(kind.clone());
        let mut help = None;
        let body_result = if self.check(&TokenKind::LBrace) {
            let place = has_result_place.then(|| ResultPlaceOwner {
                canonical_name: name.clone(),
                scope_depth: self.declared_scopes.len(),
                generated_call_forms: if rd714_authored_name {
                    SeedDef::rd714_generated_forms(&name)
                } else {
                    Vec::new()
                },
            });
            let previous_place = std::mem::replace(&mut self.result_place_owner, place);
            let previous_terminal_scope = std::mem::replace(
                &mut self.named_terminal_allowed,
                matches!(kind, SeedKind::Semssi | SeedKind::Umjikssi),
            );
            let body = self.parse_with_loop_body(false, |parser| {
                parser.parse_body_with_header(matches!(kind, SeedKind::Semssi | SeedKind::Umjikssi))
            });
            self.named_terminal_allowed = previous_terminal_scope;
            self.result_place_owner = previous_place;
            match body {
                Ok(body) => {
                    // V25의 `이름:씨 := { ... }.` 종결자는 선언에 속한다.
                    // root statement로 넘기거나 본문 span에 포함하지 않는다.
                    if self.source_epoch == SourceEpoch::V25
                        && matches!(kind, SeedKind::Semssi | SeedKind::Umjikssi) {
                        help = self.help_after_body();
                    }
                    if kind != SeedKind::Product
                        && self.source_epoch == SourceEpoch::V25 && self.check(&TokenKind::Dot) {
                        self.advance();
                    }
                    Ok(body)
                }
                Err(err) => {
                    self.seed_kind_stack.pop();
                    self.exit_scope();
                    return Err(err);
                }
            }
        } else {
            let expr = self.parse_expr()?;
            let mood = self.consume_optional_terminator()?;
            Ok(Body {
                id: self.next_id(),
                span: expr.span,
                stmts: vec![Stmt::Return {
                    id: self.next_id(),
                    span: expr.span,
                    mood,
                    value: expr,
                }],
            })
        };
        self.seed_kind_stack.pop();
        let body = body_result?;
        if kind == SeedKind::Product {
            if self.source_epoch == SourceEpoch::V25 {
                self.expect(&TokenKind::Dot, "묶음씨 정의의 마침표 `.`")?;
            }
            if !body.stmts.is_empty() {
                return Err(ParseError { span: body.span, message:
                    "E_PRODUCT_SCHEMA_BODY: 묶음씨 본문은 실행문 없는 빈 schema여야 합니다".into() });
            }
            let mut names = HashSet::new();
            for field in &params {
                if !names.insert(&field.pin_name) {
                    return Err(ParseError { span: field.span, message:
                        format!("E_PRODUCT_FIELD_DUPLICATE: 필드 `{}`{particle} 중복되었습니다", field.pin_name,
                            particle = crate::name_particle(&field.pin_name, "가")) });
                }
                if field.type_ref == TypeRef::Infer || field.optional || field.default_value.is_some()
                    || !field.josa_list.is_empty() {
                    return Err(ParseError { span: field.span, message:
                        "E_PRODUCT_FIELD_SCHEMA: 묶음씨 필드는 명시적 `이름:씨`이며 callable 받는자리·기본값을 갖지 않습니다".into() });
                }
            }
        }
        self.exit_scope();
        let seed = SeedDef {
            type_params,
            proof_header,
            recursion_contract,
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            canonical_name: name,
            alternate_forms,
            seed_kind: kind,
            params,
            result_type,
            body: Some(body),
            modifiers: Vec::new(),
        };
        // Product declarations use a parenthesized field list. They do not
        // match the leading-name VC04 header scan. Register only after the
        // product body and every field have passed the existing checks.
        if self.source_epoch == SourceEpoch::V25 && seed.seed_kind == SeedKind::Product {
            self.product_sequence_names.insert(seed.canonical_name.clone());
        }
        if let Some(help) = help { self.definition_help.insert(seed.id, help); }
        self.authored_definition_name_spans.insert(seed.id, name_span);
        Ok(seed)
    }

    fn parse_recursion_contract(&mut self) -> Result<(String, Span, RecursionDecrease), ParseError> {
        let start = self.current_span();
        self.advance();
        self.expect(&TokenKind::Equals, "=")?;
        let role_span = self.current_span();
        let role = self.advance();
        let structural = match &role.kind {
            TokenKind::BranchRole(name) if name == "짜임" => true,
            TokenKind::BranchRole(name) if name == "바닥" => false,
            _ => return Err(ParseError {
                span: role_span, message: "E_RECURSION_CONTRACT_KIND: $짜임 또는 $바닥을 적습니다".into(),
            }),
        };
        self.expect(&TokenKind::LParen, "(")?;
        if self.current().raw != "기준" {
            return Err(self.error("E_RECURSION_CRITERION_PIN: 기준=받는자리 꼴이 필요합니다"));
        }
        self.advance();
        self.expect(&TokenKind::Equals, "=")?;
        let criterion = self.expect_ident("기준 받는자리")?;
        let relation = if !structural && self.check(&TokenKind::Comma) {
            self.advance();
            if self.current().raw != "관계" {
                return Err(self.error("E_RECURSION_RELATION: 관계=등록이름 꼴이 필요합니다"));
            }
            self.advance();
            self.expect(&TokenKind::Equals, "=")?;
            Some(self.expect_ident("등록된 바닥 관계 이름")?.name().to_owned())
        } else {
            None
        };
        self.expect(&TokenKind::RParen, ")")?;
        let decrease = if structural {
            RecursionDecrease::StructuralChild
        } else {
            RecursionDecrease::WellFounded { relation }
        };
        Ok((criterion.name().to_owned(), start.merge(&self.previous_span()), decrease))
    }

    /// RD-406 current surface: `name (pin:type, ... --> result) := expr.`
    ///
    /// This remains a named callable (`SeedKind::ValueFunc`) instead of being
    /// lowered into an ordinary binding or an anonymous expression.
    pub(super) fn parse_named_single_expression_callable(&mut self) -> Result<SeedDef, ParseError> {
        let start = self.current_span();
        let name_token = self.expect_ident("호출가능 정의 이름")?;
        let name_span = self.to_ast_span(name_token.span);
        let name = name_token.name().to_owned();
        let conditional_body = self.tokens[self.pos..].windows(3)
            .take_while(|pair| !matches!(pair[0].kind, TokenKind::Eof))
            .find(|pair| matches!(pair[0].kind, TokenKind::Define))
            .is_some_and(|pair| pair[1].raw == "조건별" && matches!(pair[2].kind,TokenKind::LBrace));
        if !conditional_body { self.validate_seed_name_tail(&name, self.previous_span())?; }
        self.expect(&TokenKind::LParen, "(")?;

        let mut params = Vec::new();
        loop {
            if self.check(&TokenKind::TypeArrow) {
                break;
            }
            let param_start = self.current_span();
            let pin_name = self.expect_ident("호출가능 매개변수")?.name().to_owned();
            self.expect(&TokenKind::Colon, ":")?;
            let type_ref = match self.parse_type_operand()? {
                ParsedTypeOperand::Single(type_ref) => type_ref,
                ParsedTypeOperand::FunctionParams(_) => {
                    return Err(self.error("호출가능 매개변수 타입"));
                }
            };
            let mut conditional_josa = Vec::new();
            while conditional_body && self.check(&TokenKind::Tilde) {
                self.advance();
                if let TokenKind::Josa(josa) = &self.current().kind {
                    conditional_josa.push(josa.clone()); self.advance();
                } else { return Err(self.error("조건별 입력의 조사")); }
            }
            params.push(ParamPin {
                id: self.next_id(),
                span: param_start.merge(&self.previous_span()),
                pin_name,
                explicit_local_name: None,
                type_ref,
                default_value: None,
                optional: false,
                josa_list: conditional_josa,
            });
            if self.check(&TokenKind::Comma) {
                self.advance();
                continue;
            }
            if self.check(&TokenKind::TypeArrow) {
                break;
            }
            return Err(self.error("`,` 또는 `-->`"));
        }
        self.expect(&TokenKind::TypeArrow, "-->")?;
        let result_type = match self.parse_type_operand()? {
            ParsedTypeOperand::Single(type_ref) => type_ref,
            ParsedTypeOperand::FunctionParams(_) => return Err(self.error("호출가능 결과 타입")),
        };
        self.expect(&TokenKind::RParen, ")")?;
        self.expect(&TokenKind::Define, ":=")?;
        if conditional_body {
            let seed = self.parse_piecewise_definition(start,name,Vec::new(),SeedKind::ValueFunc,
                params,Some(result_type),Vec::new(),None)?;
            self.authored_definition_name_spans.insert(seed.id, name_span);
            return Ok(seed);
        }
        if self.check(&TokenKind::LBrace) {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_RD406_SINGLE_EXPRESSION_BODY_REQUIRED: named callable 본문은 하나의 식이어야 합니다".to_string(),
            });
        }

        self.enter_scope();
        for param in &params {
            self.declare_typed_name(&param.pin_name, &param.type_ref);
        }
        self.seed_kind_stack.push(SeedKind::ValueFunc);
        let expr = self.parse_expr();
        self.seed_kind_stack.pop();
        let expr = match expr {
            Ok(expr) => expr,
            Err(error) => {
                self.exit_scope();
                return Err(error);
            }
        };
        let mood = match self.consume_stmt_terminator() {
            Ok(mood) => mood,
            Err(error) => {
                self.exit_scope();
                return Err(error);
            }
        };
        self.exit_scope();
        let expr_span = expr.span;
        let seed = SeedDef {
            type_params: Vec::new(),
            proof_header: None, recursion_contract: None,
            id: self.next_id(),
            span: start.merge(&self.previous_span()),
            canonical_name: name,
            alternate_forms: Vec::new(),
            seed_kind: SeedKind::ValueFunc,
            params,
            result_type: Some(result_type),
            body: Some(Body {
                id: self.next_id(),
                span: expr_span,
                stmts: vec![Stmt::Return {
                    id: self.next_id(),
                    span: expr_span,
                    mood,
                    value: expr,
                }],
            }),
            modifiers: Vec::new(),
        };
        self.authored_definition_name_spans.insert(seed.id, name_span);
        Ok(seed)
    }

    pub(super) fn parse_callable_alternate_forms(
        &mut self,
        canonical_name: &str,
    ) -> Result<Vec<String>, ParseError> {
        let start = self.current_span();
        self.expect(&TokenKind::LBrace, "{")?;
        let mut forms = Vec::new();
        loop {
            let token = self.expect_ident("명시 꼴바꿈")?;
            let form = token.raw.clone();
            let form_span = self.previous_span();
            if form == canonical_name || forms.iter().any(|existing| existing == &form) {
                return Err(ParseError {
                    span: form_span,
                    message: format!(
                        "E_CALLABLE_SURFACE_DUPLICATE: '{}' 표면이 같은 정의에 중복 등록되었습니다",
                        form
                    ),
                });
            }
            forms.push(form);
            if self.check(&TokenKind::Tilde) {
                self.advance();
                continue;
            }
            break;
        }
        // A declaration inside an unknown J1 block is not an unclosed alias list.
        if self.j1_executable_type_roles && (self.check(&TokenKind::Colon) || self.check(&TokenKind::Define)) {
            return Err(ParseError {
                span: start,
                message: "E_J1_UNREGISTERED_SURFACE: ブロックの名前を確認してください。例: 準備 { 高さ:整数 := 1. }.".into(),
            });
        }
        self.expect(&TokenKind::RBrace, "}")
            .map_err(|_| ParseError {
                span: start,
                message: "E_CALLABLE_SURFACE_SET_UNCLOSED: 명시 꼴바꿈은 `}`로 닫아야 합니다"
                    .to_string(),
            })?;
        Ok(forms)
    }

    pub(super) fn bind_registered_forms(&mut self, program: &CanonProgram) -> Result<(), ParseError> {
        let preferred: HashSet<String> = program
            .items
            .iter()
            .map(|item| {
                let TopLevelItem::SeedDef(seed) = item;
                seed.canonical_name.clone()
            })
            .collect();
        let builtins: HashSet<String> = minimal_stdlib_sigs()
            .iter()
            .map(|signature| signature.name.to_string())
            .collect();

        for item in &program.items {
            let TopLevelItem::SeedDef(seed) = item;
            self.registered_definitions.insert(seed.id, seed.clone());
            if seed.alternate_forms.is_empty() {
                for form in seed.rd714_first_call_forms() {
                    // Existing exact legacy tails already have an owner in
                    // the ordinary resolver. Do not reclassify their origin
                    // metadata as a newly registered alternate.
                    if ["고", "면", "면서"].iter().any(|tail|
                        form == format!("{}{}", seed.canonical_name, tail)) {
                        continue;
                    }
                    if self.registered_forms.get(&form).is_some_and(|owner| {
                        owner != &seed.canonical_name && self.explicitly_registered_owners.contains(owner)
                    }) {
                        return Err(ParseError {
                            span: seed.span,
                            message: format!("E_CALLABLE_SURFACE_AMBIGUOUS: '{form}' 표면에 둘 이상의 정의 소유자가 있습니다"),
                        });
                    }
                    self.registered_form_candidates.entry(form.clone()).or_default().push(seed.id);
                    // Keep an exact owner only while the surface has one
                    // canonical family. Disjoint overload candidates remain
                    // candidates for the existing typed call resolver.
                    let owners: HashSet<_> = self.registered_form_candidates[&form].iter()
                        .filter_map(|id| self.registered_definitions.get(id))
                        .map(|definition| definition.canonical_name.as_str()).collect();
                    if owners.len() == 1 {
                        self.registered_forms.insert(form, seed.canonical_name.clone());
                    } else {
                        self.registered_forms.remove(&form);
                    }
                }
                continue;
            }
            if !crate::ordinary_callable::is_v1_ordinary_callable(seed) {
                return Err(ParseError {
                    span: seed.span,
                    message: "E_REGISTERED_FORM_CONTEXT: 현재 등록 표면은 호출가능 정의 문맥에서만 허용됩니다"
                        .to_string(),
                });
            }
            self.explicitly_registered_owners
                .insert(seed.canonical_name.clone());
            for form in &seed.callable_surface_names() {
                if builtins.contains(form)
                    || (form != &seed.canonical_name && preferred.contains(form))
                    || self
                        .registered_forms
                        .get(form)
                        .is_some_and(|owner| owner != &seed.canonical_name)
                {
                    return Err(ParseError {
                        span: seed.span,
                        message: format!(
                            "E_CALLABLE_SURFACE_AMBIGUOUS: '{}' 표면에 둘 이상의 정의 소유자가 있습니다",
                            form
                        ),
                    });
                }
                self.registered_forms
                    .insert(form.clone(), seed.canonical_name.clone());
                self.registered_form_candidates
                    .entry(form.clone())
                    .or_default()
                    .push(seed.id);
            }
        }

        // The preferred spelling denotes the complete overload family. Each
        // alternate remains the exact subset that explicitly registered it.
        for owner in &self.explicitly_registered_owners {
            let candidates = program
                .items
                .iter()
                .filter_map(|item| {
                    let TopLevelItem::SeedDef(seed) = item;
                    (&seed.canonical_name == owner).then_some(seed.id)
                })
                .collect();
            self.registered_form_candidates
                .insert(owner.clone(), candidates);
        }
        Ok(())
    }
    pub(super) fn parse_params(&mut self) -> Result<Vec<ParamPin>, ParseError> {
        self.parse_params_with_proof_header(None)
    }

    fn parse_params_with_proof_header(&mut self, mut header: Option<&mut ProofHeader>) -> Result<Vec<ParamPin>, ParseError> {
        self.expect(&TokenKind::LParen, "(")?;
        let mut ps = Vec::new();
        let mut seen_default = false;
        while !self.check(&TokenKind::RParen) {
            let s = self.current_span();
            let name = self.expect_ident("파라미터")?.name().to_owned();
            let mut explicit_local_name = None;
            if let Some(header) = header.as_deref_mut() {
                self.expect(&TokenKind::Equals, "공개핀=본문변수")?;
                let local_name = self.expect_ident("증거 본문 변수")?.name().to_owned();
                header.evidence_bindings.push(ProofEvidenceBinding {
                    public_pin: name.clone(), local_name,
                    span: s.merge(&self.previous_span()),
                });
            } else if self.source_epoch == SourceEpoch::V25
                && self.check(&TokenKind::Equals)
                && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Ident(_) | TokenKind::Josa(_)))
                && self.peek_kind_n_is(2, |kind| matches!(kind, TokenKind::Colon)) {
                // A typed binder before ':' is not an expression default.
                self.advance();
                let local = self.expect_ident("본문 변수")?.name().to_owned();
                if local != name {
                    return Err(self.error("E_CALLABLE_LOCAL_BINDER_UNSUPPORTED: 서로 다른 공개핀과 본문 변수의 소비 연결은 아직 지원하지 않습니다"));
                }
                explicit_local_name = Some(local);
            }
            let type_ref = if self.check(&TokenKind::Colon) {
                self.advance();
                self.parse_type_ref()?
            } else if self.check(&TokenKind::Arrow) || self.check(&TokenKind::Equals) {
                TypeRef::Infer
            } else {
                return Err(
                    self.error("받는 자리는 `(이름:씨)`로 적습니다.")
                );
            };
            let mut josa_list = Vec::new();
            while self.check(&TokenKind::Tilde) {
                self.advance();
                josa_list.push(self.explicit_call_particle("조사")?);
            }
            let mut optional = false;
            if self.check(&TokenKind::Question) {
                self.advance();
                optional = true;
            }
            let mut default_value = None;
            if self.check(&TokenKind::Equals) {
                self.advance();
                default_value = Some(self.parse_expr()?);
                seen_default = true;
            } else if seen_default {
                return Err(self.error("반드시 받을 값은 기본값이 있는 자리보다 앞에 적으세요"));
            }
            ps.push(ParamPin {
                id: self.next_id(),
                span: s.merge(&self.previous_span()),
                pin_name: name,
                explicit_local_name,
                type_ref,
                default_value,
                optional,
                josa_list,
            });
            if self.check(&TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RParen, ")")?;
        Ok(ps)
    }

    pub(super) fn parse_type_ref(&mut self) -> Result<TypeRef, ParseError> {
        let operand = self.parse_type_operand()?;
        if self.current().raw == "이고" {
            let ParsedTypeOperand::Single(first) = operand else {
                return Err(self.error("논리곱의 명제 항"));
            };
            let mut parts = vec![first];
            while self.current().raw == "이고" {
                self.advance();
                let ParsedTypeOperand::Single(part) = self.parse_type_operand()? else {
                    return Err(self.error("논리곱의 명제 항"));
                };
                parts.push(part);
            }
            return Ok(TypeRef::PropositionConjunction(parts));
        }
        if self.check(&TokenKind::TypeArrow) {
            self.advance();
            let params = match operand {
                ParsedTypeOperand::Single(param) => vec![param],
                ParsedTypeOperand::FunctionParams(params) => params,
            };
            let result = match self.parse_type_operand()? {
                ParsedTypeOperand::Single(result) => result,
                ParsedTypeOperand::FunctionParams(_) => {
                    return Err(ParseError {
                        span: self.current_span(),
                        message: "E_FUNCTION_TYPE_ARROW_NON_ASSOCIATIVE: 고차 함수 타입은 안쪽 함수 타입을 괄호로 묶어야 합니다".to_string(),
                    });
                }
            };
            if self.check(&TokenKind::TypeArrow) {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "E_FUNCTION_TYPE_ARROW_NON_ASSOCIATIVE: `-->`는 비결합입니다. 고차 함수 타입은 괄호로 묶으세요".to_string(),
                });
            }
            if self.check(&TokenKind::RightArrow) {
                return Err(ParseError {
                    span: self.current_span(),
                    message: "E_FUNCTION_TYPE_RIGHT_ARROW_FORBIDDEN: 함수 타입에는 `->`가 아니라 `-->`를 사용하세요".to_string(),
                });
            }
            return Ok(TypeRef::Function {
                params,
                result: Box::new(result),
            });
        }
        if self.check(&TokenKind::RightArrow) {
            return Err(ParseError {
                span: self.current_span(),
                message: "E_FUNCTION_TYPE_RIGHT_ARROW_FORBIDDEN: 함수 타입에는 `->`가 아니라 `-->`를 사용하세요".to_string(),
            });
        }
        match operand {
            ParsedTypeOperand::Single(type_ref) => Ok(type_ref),
            ParsedTypeOperand::FunctionParams(_) => Err(ParseError {
                span: self.current_span(),
                message: "E_FUNCTION_TYPE_ARROW_EXPECTED: 타입 목록 뒤에는 `-->`와 결과 타입이 필요합니다".to_string(),
            }),
        }
    }

    fn explicit_goal_call(&self, expr: &Expr) -> Result<crate::ast::ExplicitGoalCall, ParseError> {
        let error = || ParseError {
            span: expr.source_group_span.unwrap_or(expr.span),
            message: "E_PROOF_CARD_GOAL_CALL: 양변에 받는자리 하나를 명시한 셈씨 호출이 필요합니다".into(),
        };
        let ExprKind::Call { func, args } = &expr.kind else { return Err(error()); };
        let [arg] = args.as_slice() else { return Err(error()); };
        let (Some(pin), ExprKind::Var(argument)) = (&arg.resolved_pin, &arg.expr.kind)
            else { return Err(error()); };
        if arg.binding_reason != BindingReason::UserFixed || arg.josa.is_some() {
            return Err(error());
        }
        Ok(crate::ast::ExplicitGoalCall {
            name: func.clone(), pin: pin.clone(), argument: argument.clone(),
            span: expr.source_group_span.unwrap_or(expr.span),
            pin_span: self.authored_pin_label_spans.get(&arg.id).copied().unwrap_or(arg.span),
            argument_span: arg.expr.span,
        })
    }

    fn resolve_j1_type_spelling<'token>(
        &self, token: &'token Token, is_named: bool,
    ) -> Result<&'token str, ParseError> {
        let name = token.name();
        let declared = self.schema_header_names.contains(name)
            || self.j1_declared_type_words.contains(name)
            || self.product_definitions.contains_key(name) || self.sum_definitions.contains_key(name);
        // An explicitly declared user type remains its own lexical owner.
        if declared { return Ok(name); }
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence
            && crate::stdlib::is_retired_integer_spelling(name) {
            return Err(ParseError { span: self.to_ast_span(token.span), message: crate::stdlib::integer_migration_message(name) });
        }
        // The dialect table maps 집합 to 모음, but RD-447 keeps the mathematical set apart from the runtime collection.
        if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence
            && name == "모음" && self.source.get(token.span.start..token.span.end) == Some("집합") {
            return Err(ParseError {
                span: self.to_ast_span(token.span),
                message: "E_MATH_SET_TYPE: `집합`은 수식의 집합입니다. 실행하는 값의 씨는 `모음`으로 적으세요".to_owned(),
            });
        }
        if !self.j1_executable_type_roles { return Ok(name); }
        let collection_roles = ["짝맞춤", "차림", "모음"];
        let named_roles = ["없음", "수", "글"];
        let roles = collection_roles.into_iter().chain(named_roles.into_iter().filter(|_| is_named));
        for role in roles {
            let (current, retired) = crate::dialect::j1_role_term(role).expect("J1 type role is registered");
            if name == current {
                return Ok(role);
            }
            if let Some(retired) = retired.filter(|retired| *retired == name) {
                return Err(ParseError {
                    span: self.to_ast_span(token.span),
                    message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
                });
            }
        }
        // Setup blocks and nested bodies are not revisited after parsing.
        Ok(match name {
            "整数" if is_named => "바른수",
            "有理数" if is_named => "나눔수",
            "真偽" if is_named => "참거짓",
            _ => name,
        })
    }

    pub(super) fn parse_type_operand(&mut self) -> Result<ParsedTypeOperand, ParseError> {
        if self.source_epoch == SourceEpoch::V25 && self.current().raw == "도" {
            return Err(ParseError {
                span: self.current_span(),
                message: "NAME-LINT-01: 도를 씨 이름으로 쓸 수 없습니다. 각도 값에 30@도처럼 단위를 붙이세요.".into(),
            });
        }
        if self.source_epoch == SourceEpoch::V25 && self.current().raw == "8"
            && self.tokens.get(self.pos + 1).is_some_and(|next|
                next.raw == "셈수" && self.current().span.end == next.span.start)
        {
            self.advance();
            let end = self.advance().span.end;
            return self.parse_type_unit("8셈수", end).map(ParsedTypeOperand::Single);
        }
        if let Some(end) = self.find_matching_rparen_after_current_lparen() {
            if self.source_epoch == SourceEpoch::V25
                && self.tokens.get(end + 1).is_some_and(|token| token.raw == "보임")
                && self.tokens[self.pos+1..end].iter().any(|token| matches!(token.kind,TokenKind::RelationEq | TokenKind::NotEq)) {
                self.advance();
                let expression=self.parse_expr()?;
                self.expect(&TokenKind::RParen,")")?;
                self.expect_ident("보임")?;
                let ExprKind::Infix {left,op,right}=&expression.kind else {
                    return Err(self.error("E_PROOF_ALGEBRA_GOAL: 정적 등식 목표가 필요합니다"));
                };
                let goal=if op=="=:=" && (matches!(left.kind, ExprKind::Call { .. })
                    || matches!(right.kind, ExprKind::Call { .. })) {
                    TypeRef::CardCallEquality {
                        left: self.explicit_goal_call(left)?,
                        right: self.explicit_goal_call(right)?,
                    }
                } else if op=="=:=" { TypeRef::AlgebraEquality {
                    left:crate::algebra_syntax::term(left)?,right:crate::algebra_syntax::term(right)?,
                }} else if op=="!=" {
                    let zero=crate::algebra_syntax::term(right)?;
                    if !matches!(zero.kind,AlgebraTermKind::Integer(0)) {return Err(self.error("E_PROOF_NONZERO_INPUT: 명시 비영 입력은 식 != 0 꼴이어야 합니다"));}
                    TypeRef::AlgebraNonzero{term:crate::algebra_syntax::term(left)?}
                } else {return Err(self.error("E_PROOF_ALGEBRA_GOAL: 정적 등식 또는 명시 비영 입력이 필요합니다"));};
                return Ok(ParsedTypeOperand::Single(TypeRef::Applied {name:"보임".into(),args:vec![goal]}));
            }
            if self.tokens.get(end + 1).is_some_and(|token| token.raw == "텐서씨") {
                return self.parse_tensor_type().map(ParsedTypeOperand::Single);
            }
        }
        if self.check(&TokenKind::LParen) {
            let proof_goal = self.find_matching_rparen_after_current_lparen().is_some_and(|end|
                self.tokens.get(end + 1).is_some_and(|token| token.raw == "보임"));
            self.advance();
            let mut args = Vec::new();
            if self.check(&TokenKind::RParen) {
                self.advance();
                if self.check(&TokenKind::TypeArrow) {
                    return Ok(ParsedTypeOperand::FunctionParams(args));
                }
                return Err(ParseError {
                    span: self.current_span(),
                    message: "E_FUNCTION_TYPE_ARROW_EXPECTED: 빈 타입 목록 뒤에는 `-->`와 결과 타입이 필요합니다".to_string(),
                });
            }
            loop {
                if proof_goal && self.check_ident()
                    && self.peek_kind_n_is(1, |kind| matches!(kind, TokenKind::Dot)) {
                    let structure=self.expect_ident("구조 목표")?.name().to_owned();
                    self.advance();
                    let member=self.expect_ident("구조 법칙 목표")?.name().to_owned();
                    if structure=="_" || (member!="법칙" && !COORDINATE_GOAL_MEMBERS.contains(&member.as_str())) {
                        return Err(self.error("E_PROOF_GOAL: 구조의 명시된 법칙 목표가 필요합니다"));
                    }
                    args.push(TypeRef::StructureLaw{structure,member});
                } else {
                    args.push(self.parse_type_ref()?);
                }
                if self.check(&TokenKind::Comma) {
                    self.advance();
                    continue;
                }
                break;
            }
            self.expect(&TokenKind::RParen, ")")?;
            if self.check_ident() && self.current().raw != "이고" {
                let token=self.expect_ident("타입")?.clone();
                let name=self.resolve_j1_type_spelling(&token, false)?.to_owned();let span=self.to_ast_span(token.span);
                if let Some(sites)=&mut self.type_reference_sites{sites.push((name.clone(),span,false));}
                if name == "_" {
                    return Err(self.error("타입 이름"));
                }
                if self.source_epoch == SourceEpoch::V25 && self.mode != ParseMode::HistoricalMigrationEvidence {
                    if let [TypeRef::Named(unit)] = args.as_slice() {
                        let name = self.resolve_j1_type_spelling(&token, true).unwrap_or(&name);
                        if is_number_type(name) && ddonirang_core::units::unit_expression_dim(unit).is_some() {
                            return Err(ParseError { span, message: retired_unit_type_message(name, unit, self.j1_executable_type_roles) });
                        }
                    }
                }
                return Ok(ParsedTypeOperand::Single(TypeRef::Applied { name, args }));
            }
            if self.check(&TokenKind::TypeArrow) {
                return Ok(ParsedTypeOperand::FunctionParams(args));
            }
            if args.len() == 1 && matches!(args.first(), Some(TypeRef::Function { .. } | TypeRef::Tuple(_) | TypeRef::PropositionConjunction(_))) {
                return Ok(ParsedTypeOperand::Single(args.pop().expect("grouped type")));
            }
            if args.len() >= 2 {
                return Ok(ParsedTypeOperand::Single(TypeRef::Tuple(args)));
            }
            return Err(ParseError {
                span: self.current_span(),
                message: "E_FUNCTION_TYPE_GROUP_INVALID: 괄호 타입 목록에는 적용 타입 이름 또는 `-->`가 필요합니다".to_string(),
            });
        }
        if self.imported_name_follows(self.pos) {
            let name = self.expect_owner_name("타입")?;
            return Ok(ParsedTypeOperand::Single(TypeRef::Named(name)));
        }
        let token = self.expect_ident("타입")?.clone();
        let name = self.resolve_j1_type_spelling(&token, true)?;
        let span = self.to_ast_span(token.span);
        if let Some(sites) = &mut self.type_reference_sites {
            sites.push((name.to_owned(), span, true));
        }
        if name == "_" {
            return Ok(ParsedTypeOperand::Single(TypeRef::Infer));
        }
        // Resolve the authored default at the source boundary. Internal
        // Q31.32 suppliers and stored descriptors keep their original kind.
        let name = if self.source_epoch == SourceEpoch::V25
            && self.mode != ParseMode::HistoricalMigrationEvidence
            && name == "셈수"
        {
            "8셈수"
        } else {
            name
        };
        let name = name.to_owned();
        self.parse_type_unit(&name, token.span.end).map(ParsedTypeOperand::Single)
    }

    /// Reads the unit joined to a number type, as in `나눔수@kg` and `나눔수@m/s`.
    fn parse_type_unit(&mut self, name: &str, end: usize) -> Result<TypeRef, ParseError> {
        if self.source_epoch != SourceEpoch::V25 || !self.check(&TokenKind::At) || self.current().span.start != end {
            return Ok(TypeRef::Named(name.into()));
        }
        let at = self.advance().span;
        let mut unit = String::new();
        let mut previous = at.end;
        let mut depth = 0usize;
        while !self.is_at_end() && self.current().span.start == previous {
            match &self.current().kind {
                TokenKind::Ident(symbol) => unit.push_str(symbol),
                TokenKind::Integer(number) => unit.push_str(&number.to_string()),
                TokenKind::Slash => unit.push('/'),
                TokenKind::Star => unit.push('*'),
                TokenKind::Caret => unit.push('^'),
                TokenKind::LParen if depth < 2 => { depth += 1; unit.push('('); }
                TokenKind::RParen if depth > 0 => { depth -= 1; unit.push(')'); }
                _ => break,
            }
            previous = self.advance().span.end;
        }
        if unit.starts_with('(') && unit.ends_with(')') && depth == 0 {
            unit = unit[1..unit.len() - 1].to_owned();
        }
        let span = self.to_ast_span(crate::lexer::Span { start: at.start, end: previous });
        let refuse = |message: String| Err(ParseError { span, message });
        if let Some(message) = crate::type_names::absent_number_message(name) {
            let kind = crate::stdlib::canonicalize_type_alias(name);
            return refuse(format!("E_TYPE_UNIT_KIND: {message}. 예: `{kind}@{unit}`"));
        }
        if !matches!(name, "나눔수" | "정확수" | "8셈수" | "바른수") {
            return refuse(format!("E_TYPE_UNIT_KIND: `{name}`에는 단위를 붙일 수 없습니다. `나눔수@{unit}`처럼 수의 씨에 붙이세요"));
        }
        if unit.is_empty() {
            return refuse(format!("E_TYPE_UNIT_KIND: `@` 뒤에 단위를 붙여 적으세요. 예: `{}@kg`", authored_number_type(name)));
        }
        // 분모가 어디까지인지 보이지 않는 글은 정본 글과 겹쳐도 원문에서 받지 않는다.
        let unclear = unit.split(['(', ')']).step_by(2).any(|part|
            part.split_once('/').is_some_and(|(_, below)| below.contains(['*', '/'])));
        if unclear {
            return refuse(format!("E_UNIT_DENOMINATOR: 단위 `{unit}`의 분모가 어디까지인지 알 수 없습니다. `m^3/(kg*s^2)`처럼 분모를 괄호로 묶으세요"));
        }
        if ddonirang_core::units::unit_expression_dim(&unit).is_none() {
            return refuse(super::contracts_literals::unknown_unit_message(&unit));
        }
        if name == "바른수" && !ddonirang_core::units::unit_expression_counts(&unit) {
            return refuse(format!("E_TYPE_UNIT_KIND: `바른수@{unit}`는 읽지 않습니다. `m`, `kg`, `s` 같은 기본 단위로 적거나 `나눔수@{unit}`를 쓰세요"));
        }
        Ok(TypeRef::Named(format!("{name}@{unit}")))
    }
    pub(super) fn parse_seed_kind(&mut self) -> Result<SeedKind, ParseError> {
        let t = self.advance();
        match &t.kind {
            TokenKind::KwImeumssi => Ok(SeedKind::Imeumssi),
            TokenKind::KwUmjikssi => Ok(SeedKind::Umjikssi),
            TokenKind::KwValueFunc => Ok(SeedKind::Semssi),
            TokenKind::KwHeureumssi => Ok(SeedKind::Heureumssi),
            TokenKind::KwGallaessi => Ok(SeedKind::Gallaessi),
            TokenKind::KwRelationssi => Ok(SeedKind::Relationssi),
            TokenKind::KwSam => Ok(SeedKind::Sam),
            TokenKind::KwIeumssi => Ok(SeedKind::Ieumssi),
            TokenKind::KwSemssi => Ok(SeedKind::Semssi),
            TokenKind::Ident(name) | TokenKind::Josa(name) => {
                if self.j1_executable_type_roles {
                    // Resolve the declaration role only after the callable parser has
                    // reached its kind slot. The same spelling can be a user name.
                    for (role, kind) in [
                        ("이음씨", SeedKind::Ieumssi),
                        ("갈래씨", SeedKind::Gallaessi),
                        ("흐름씨", SeedKind::Heureumssi),
                        ("일때씨", SeedKind::Named("일때씨".into())),
                        ("어찌씨", SeedKind::Named("어찌씨".into())),
                        ("맞물림씨", SeedKind::Relationssi),
                        ("임자", SeedKind::Named("임자".into())),
                    ] {
                        let (current, retired) = crate::dialect::j1_role_term(role)
                            .expect("the J1 declaration kind is registered in the dialect table");
                        if current.split('/').any(|term| term == name) {
                            return Ok(kind);
                        }
                        if retired.is_some_and(|retired| retired.split('/').any(|term| term == name)) {
                            return Err(ParseError {
                                span: self.to_ast_span(t.span),
                                message: format!("E_J1_RETIRED_TERM: 「{name}」は「{current}」に変わりました"),
                            });
                        }
                    }
                    let (current, retired) = crate::dialect::changed_j1_term("알림씨")
                        .expect("the J1 notification kind is registered in the dialect table");
                    if name == current {
                        return Ok(SeedKind::Named("알림씨".into()));
                    }
                    if name == retired {
                        return Err(ParseError {
                            span: self.to_ast_span(t.span),
                            message: format!("E_J1_RETIRED_TERM: 「{retired}」は「{current}」に変わりました"),
                        });
                    }
                }
                if self.source_epoch == SourceEpoch::V25 && name == "샘" {
                    return Ok(SeedKind::Sam);
                }
                if name == "묶음씨" {
                    return Ok(SeedKind::Product);
                }
                if self.source_epoch == SourceEpoch::V25 && name == "일묶음씨" {
                    return Err(ParseError {
                        span: self.to_ast_span(t.span),
                        message: "`일묶음씨`는 아직 지원하지 않습니다".into(),
                    });
                }
                if let Some(replacement) = legacy_seed_kind_replacement(name) {
                    return Err(ParseError {
                        span: self.to_ast_span(t.span),
                        message: format!(
                            "`{name}`{particle_2} 더 이상 허용하지 않습니다. `{replacement}`{particle} 사용하세요",
                            particle_2 = crate::name_particle(&name, "는"),
                            particle = crate::name_particle(&replacement, "를")
                        ),
                    });
                }
                self.validate_ident_token_allow_reserved(&t, &["임자"])?;
                let span = self.to_ast_span(t.span);
                if let Some(sites) = &mut self.type_reference_sites { sites.push((name.clone(), span, true)); }
                Ok(SeedKind::Named(name.clone()))
            }
            _ => Err(self.error("씨앗 종류")),
        }
    }
}

fn is_number_type(name: &str) -> bool {
    matches!(crate::stdlib::canonicalize_type_alias(name), "수" | "바른수" | "나눔수" | "정확수" | "셈수" | "8셈수")
}

/// 원문에 적는 수의 씨 이름.
fn authored_number_type(name: &str) -> &str {
    match crate::stdlib::canonicalize_type_alias(name) { "8셈수" => "셈수", "수" => "나눔수", other => other }
}

fn retired_unit_type_message(name: &str, unit: &str, japanese: bool) -> String {
    // 일본어 이름이 등록된 수의 씨는 둘뿐이다.
    let word = match authored_number_type(name) { "나눔수" => "有理数", "바른수" => "整数", _ => "" };
    if japanese && !word.is_empty() {
        return format!("E_TYPE_UNIT_FORM: 単位つきの型は`{word}@{unit}`と書いてください");
    }
    format!("E_TYPE_UNIT_FORM: 단위를 적는 씨 `({unit}){name}`{particle} `{}@{unit}`처럼 적으세요", authored_number_type(name),
        particle = crate::name_particle(&name, "는"))
}

/// `을` after a final consonant, otherwise `를`.
fn object_particle(word: &str) -> &'static str {
    crate::name_particle(word, "를")
}

#[cfg(test)]
mod root_statement_tests {
    use crate::{ast::Stmt, parse_v25};

    const SCALE: &str = "(대상:바른수~을~를, 배율:바른수~로~으로) 늘린:바른수:셈씨 := { 늘린 <- 대상 * 배율. }.\n첫째 := 4.\n";

    #[test]
    fn a_sentence_may_start_with_a_name_and_a_grouped_argument() {
        for sentence in ["첫째를 (-1)로 늘린 == -4.", "첫째를 ((1 + 1) * 2)로 늘린 == 16.", "첫째를 (첫째)로 늘린."] {
            let program = parse_v25(&format!("{SCALE}{sentence}"), "start.ddn")
                .unwrap_or_else(|error| panic!("{sentence}\n{}", error.message));
            assert_eq!(program.items.len(), 1, "{sentence}");
            assert!(matches!(program.root_stmts.last(), Some(Stmt::Expr { .. })), "{sentence}");
        }
    }

    #[test]
    fn a_single_expression_callable_still_starts_a_definition() {
        for source in ["더 (ㄱ:바른수 --> 바른수) := ㄱ + 1.", "더(ㄱ:바른수 --> 바른수) := (ㄱ)를 (1)로 늘린."] {
            let program = parse_v25(&format!("{SCALE}{source}"), "definition.ddn")
                .unwrap_or_else(|error| panic!("{source}\n{}", error.message));
            assert_eq!(program.items.len(), 2, "{source}");
        }
        assert!(parse_v25("절댓값(-3) 보여주기.", "call.ddn").is_err_and(|error| error.message.contains("넣을 값을 앞에")));
    }
}

#[cfg(test)]
mod receiving_place_advice_tests {
    use crate::parse_v25;

    #[test]
    fn a_receiving_place_without_a_type_is_told_the_spelling_that_is_accepted() {
        for source in ["(물) 붓기:움직씨 := { 물 보여주기. }.", "(물 := 3) 붓기:움직씨 := { 물 보여주기. }."] {
            let error = match parse_v25(source, "case.ddn") {
                Ok(_) => panic!("{source}"),
                Err(error) => error,
            };
            assert!(error.message.contains("받는 자리는 `(이름:씨)`로 적습니다."), "{source}\n{}", error.message);
            assert!(!error.message.contains("<-"), "{source}\n{}", error.message);
        }
        parse_v25("(물:바른수) 붓기:움직씨 := { 물 보여주기. }.", "case.ddn")
            .unwrap_or_else(|error| panic!("{}", error.message));
    }
}
