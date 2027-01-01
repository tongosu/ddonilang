//! Source review only. This never changes the source used by the runner.
use super::*;
use ddonirang_lang::Token;

#[derive(Deserialize)]
struct Review {
    #[serde(flatten)]
    request: SourceAnalysisRequest,
    #[serde(default)]
    source_version: Option<String>,
    #[serde(default)]
    display_language: Option<String>,
}

#[derive(Clone, Copy)]
enum Kind {
    Setting,
    Slider,
    Output,
    Pack,
    Round,
    Make,
    Call,
    Old,
    Unknown,
}

struct Issue {
    kind: Kind,
    at: (usize, usize),
    changes: Vec<(usize, usize, &'static str)>,
}

fn mark(token: &Token, kind: Kind, text: Option<&'static str>) -> Issue {
    let (a, b) = (token.span.start, token.span.end);
    Issue {
        kind,
        at: (a, b),
        changes: text.into_iter().map(|s| (a, b, s)).collect(),
    }
}

fn message(kind: Kind, lang: &str) -> &'static str {
    let choices = match kind {
        Kind::Setting => ("마디수 뒤의 쌍점은 값 앞에 있어요. 마디수=4처럼 적으세요.",
            "マディ数の後のコロンは値の前にあります。マディ数=4 のように書きます。",
            "The colon after the step count precedes a value. Write 마디수=4."),
        Kind::Slider => ("매김의 범위와 간격은 값이에요. 쌍점을 =로 바꾸세요.",
            "設定の範囲と間隔は値です。コロンを = に替えてください。",
            "The range and interval are values. Replace the colon with =."),
        Kind::Output => ("내보임의 칸에 보낼 값 앞에는 =를 써요. 날=날처럼 적으세요.",
            "出力する欄の値の前には = を使います。날=날 のように書きます。",
            "Use = before a value sent to an output field, as in 날=날."),
        Kind::Pack => ("묶음의 칸에 담을 값 앞에는 =를 써요. 이름=\"하늘\"처럼 적으세요.",
            "組の欄に入れる値の前には = を使います。名前=\"空\" のように書きます。",
            "Use = before a value in a record field, as in 이름=\"하늘\"."),
        Kind::Round => ("반올림에 넘길 값 앞의 쌍점을 =로 바꾸세요. 수=2.5처럼 적으세요.",
            "丸めに渡す値の前のコロンを = に替えます。数=2.5 のように書きます。",
            "Replace the colon before the rounding argument with =, as in 수=2.5."),
        Kind::Make => ("새 값을 만드는 이름 앞에 인이 빠졌어요. )인 물건처럼 적으세요.",
            "値を作る名前の前に 인 が抜けています。)인 물건 のように書きます。",
            "The constructor is missing 인 before its name. Write )인 물건."),
        Kind::Call => ("움직씨를 부르는 이름 앞에 빈 괄호가 빠졌어요. () 덜기.처럼 적으세요.",
            "動作の呼び出しには名前の前に空の括弧が必要です。() 덜기. のように書きます。",
            "The call needs empty parentheses before the name. Write () 덜기."),
        Kind::Old => ("변수 이름 ‘옛’이 마치면에서 쓰는 말과 겹쳐요. 같은 변수를 가리키는 곳만 함께 바꾸세요.",
            "名前の 옛 は事後条件の語と重なります。同じ変数を指す箇所だけを一緒に変更してください。",
            "The name 옛 conflicts with a postcondition keyword. Rename only references to that variable."),
        Kind::Unknown => ("처음 담는지 바꾸는지 알 수 없어요. 답을 처음 담는 곳을 확인하세요.",
            "初期化か更新か判断できません。答えを最初に設定した箇所を確認してください。",
            "It is unclear whether this creates or updates a value. Find the first assignment to 답."),
    };
    match lang {
        "ja" => choices.1,
        "en" => choices.2,
        _ => choices.0,
    }
}

fn first(source: &str, tokens: &[Token]) -> Option<Issue> {
    use TokenKind::*;
    let mut braces = Vec::new();
    let mut parens = Vec::new();
    let mut groups = Vec::new();
    let mut findings = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        match t.kind {
            LBrace => braces.push(i),
            RBrace => {
                braces.pop();
            }
            LParen => parens.push(i),
            RParen => {
                if let Some(start) = parens.pop() {
                    groups.push((start, i));
                }
            }
            Colon if parens.is_empty() => {
                let Some(&open) = braces.last() else { continue };
                let label = tokens.get(i.wrapping_sub(1))?.raw.as_str();
                let owner = tokens.get(open.wrapping_sub(1))?.raw.as_str();
                let kind = match (owner, label) {
                    ("설정", "마디수") => Kind::Setting,
                    ("매김", "범위" | "간격") => Kind::Slider,
                    _ => continue,
                };
                if matches!(tokens.get(i + 1)?.kind, Integer(_) | Float(_)) {
                    let mut issue = mark(t, kind, Some("="));
                    if owner == "매김" {
                        let mut end = i + 1;
                        while let Some(field) = tokens.get(end) {
                            if matches!(field.kind, RBrace | LBrace)
                                || source[t.span.end..field.span.start].contains(['\r', '\n'])
                            {
                                break;
                            }
                            if matches!(field.kind, Colon)
                                && matches!(tokens[end - 1].raw.as_str(), "범위" | "간격")
                                && tokens
                                    .get(end + 1)
                                    .is_some_and(|n| matches!(n.kind, Integer(_) | Float(_)))
                            {
                                issue.changes.push((field.span.start, field.span.end, "="));
                            }
                            end += 1;
                        }
                    }
                    findings.push(issue);
                }
            }
            _ => {}
        }
    }
    for (start, end) in groups {
        let Some(after) = tokens.get(end + 1) else {
            continue;
        };
        let prev = tokens.get(start.wrapping_sub(1));
        let owner = after.raw.as_str();
        let constructor = tokens.windows(3).any(|w| {
            w[0].raw == owner
                && matches!(w[1].kind, Colon)
                && matches!(w[2].raw.as_str(), "이름씨" | "묶음씨")
        });
        if constructor
            && tokens
                .get(end + 2)
                .is_some_and(|n| matches!(n.kind, Colon | Define))
        {
            continue;
        }
        let kind = match owner {
            "반올림" => Kind::Round,
            "내보임" => Kind::Output,
            _ if constructor => Kind::Make,
            _ if matches!(after.kind, Dot) && prev.is_some_and(|p| matches!(p.kind, Define)) => {
                Kind::Pack
            }
            _ => continue,
        };
        let mut depth = 0;
        let mut fields = Vec::new();
        let mut named = false;
        let mut certain = true;
        for i in start + 1..end {
            match tokens[i].kind {
                LParen | LBrace | LBracket => depth += 1,
                RParen | RBrace | RBracket => depth -= 1,
                Colon | Equals
                    if depth == 0
                        && matches!(tokens[i - 1].kind, Ident(_))
                        && (i == start + 2 || matches!(tokens[i - 2].kind, Comma)) =>
                {
                    named = true;
                    if matches!(tokens[i].kind, Colon) {
                        let value = &tokens[i + 1];
                        let safe =
                            matches!(value.kind, Integer(_) | Float(_) | StringLit(_) | Atom(_))
                                || matches!(kind, Kind::Output) && value.raw == tokens[i - 1].raw;
                        if !safe {
                            certain = false;
                        }
                        fields.push(&tokens[i]);
                    }
                }
                _ => {}
            }
        }
        if let Some(t) = fields.first() {
            let mut issue = mark(t, kind, None);
            if certain && !matches!(kind, Kind::Make) {
                issue.changes = fields
                    .iter()
                    .map(|f| (f.span.start, f.span.end, "="))
                    .collect();
            }
            findings.push(issue);
        } else if named && matches!(kind, Kind::Make) {
            let mut issue = mark(after, kind, None);
            let a = tokens[end].span.end;
            let b = after.span.start;
            if source
                .get(a..b)
                .is_some_and(|s| s.chars().all(|c| c == ' ' || c == '\t'))
            {
                issue
                    .changes
                    .push((a, a, if a == b { "인 " } else { "인" }));
            }
            findings.push(issue);
        }
    }
    for (i, t) in tokens.iter().enumerate() {
        if t.raw == "옛" && tokens.get(i + 1).is_some_and(|n| matches!(n.kind, Define)) {
            let mut issue = mark(t, Kind::Old, None);
            // A binding that crosses a block or a second declaration needs an owner
            // lookup. Only a single, straight-line binding with one read is proven here.
            let uses: Vec<_> = tokens.iter().filter(|n| n.raw == "옛").collect();
            if uses.len() == 2
                && tokens.iter().all(|n| !matches!(n.kind, LBrace | RBrace))
                && !tokens.iter().any(|n| n.raw == "이전값")
                && tokens
                    .get(i + 2)
                    .is_some_and(|n| matches!(n.kind, Integer(_) | Float(_) | StringLit(_)))
                && tokens.get(i + 3).is_some_and(|n| matches!(n.kind, Dot))
                && tokens.get(i + 4).is_some_and(|n| n.raw == "옛")
                && tokens.get(i + 5).is_some_and(|n| n.raw == "보여주기")
                && !source[t.span.start..uses[1].span.end].contains(['\n', '\r'])
            {
                issue.changes = uses
                    .iter()
                    .map(|n| (n.span.start, n.span.end, "이전값"))
                    .collect();
            }
            findings.push(issue);
        }
        if t.raw == "답"
            && tokens.get(i + 1).is_some_and(|n| n.raw == "<-")
            && !tokens[..i].iter().any(|x| x.raw == "답")
        {
            findings.push(mark(t, Kind::Unknown, None));
        }
        if matches!(t.kind, Ident(_))
            && tokens.get(i + 1).is_some_and(|n| matches!(n.kind, Dot))
            && tokens
                .get(i.wrapping_sub(1))
                .is_some_and(|p| matches!(p.kind, Dot | LBrace))
            && tokens[..i]
                .windows(3)
                .any(|w| w[0].raw == t.raw && matches!(w[1].kind, Colon) && w[2].raw == "움직씨")
        {
            let mut issue = mark(t, Kind::Call, None);
            issue.changes.push((t.span.start, t.span.start, "() "));
            findings.push(issue);
        }
    }
    findings.into_iter().min_by_key(|item| item.at.0)
}

fn legacy_version(value: Option<&str>) -> bool {
    let Some(version) = value else { return false };
    let version = version.strip_prefix('v').unwrap_or(version);
    let mut parts = version.split('.');
    parts.next() == Some("1")
        && parts.next() == Some("11")
        && parts.next().map_or(true, |v| {
            !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
        })
        && parts.next().is_none()
}

pub(super) fn review(raw: &str) -> Result<String, String> {
    let input: Review = serde_json::from_str(raw)
        .map_err(|error| format!("E_SOURCE_ANALYSIS_REQUEST_INVALID {error}"))?;
    let request = input.request;
    let origin = input.source_version.as_deref();
    let lang = input.display_language.as_deref().unwrap_or("ko");
    let source = &request.source_text;
    let issue = Lexer::new(source)
        .tokenize()
        .ok()
        .and_then(|tokens| first(source, &tokens));
    let mut corrected = None;
    let mut snapshot = analyze_source(request.clone());
    if let Some(mut issue) = issue.filter(|_| snapshot.outcome != "UNSUPPORTED") {
        let (a, b) = issue.at;
        let prefix = &source[..a];
        let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
        let column = prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        let explanation = message(issue.kind, lang);
        let location = match lang {
            "ja" => format!("{line}行{column}列"),
            "en" => format!("Line {line}, column {column}"),
            _ => format!("{line}행 {column}열"),
        };
        let message = format!("{location} · {explanation}");
        let code = "W_LEGACY_SOURCE_FORM";
        let generation = request.analysis_generation.to_be_bytes();
        let start = a.to_be_bytes();
        let end = b.to_be_bytes();
        let revision = &snapshot.source_revision_identity;
        let identity = deterministic_identity(
            "ddn.source_analysis_diagnostic.candidate.v1",
            &[
                revision.as_bytes(),
                &generation,
                code.as_bytes(),
                &start,
                &end,
            ],
        );
        let mut proposal = None;
        if legacy_version(origin) && !issue.changes.is_empty() {
            let lo = issue.changes.first().unwrap().0;
            let hi = issue.changes.last().unwrap().1;
            let original = &source[lo..hi];
            if !original.contains(['\r', '\n']) {
                let mut candidate = source.clone();
                for (start, end, replacement) in issue.changes.drain(..).rev() {
                    candidate.replace_range(start..end, replacement);
                }
                // A spelling match does not prove that the new expression is valid.
                // Keep an unresolved source in review, without a proposed rewrite.
                let mut check = request.clone();
                check.source_text = candidate.clone();
                if analyze_source(check).outcome == "ACCEPTED" {
                    let replacement = &candidate[lo..candidate.len() - (source.len() - hi)];
                    let proposal_identity = deterministic_identity(
                        "ddn.source_analysis_repair_proposal.candidate.v1",
                        &[
                            revision.as_bytes(),
                            identity.as_bytes(),
                            &lo.to_be_bytes(),
                            &hi.to_be_bytes(),
                            original.as_bytes(),
                            replacement.as_bytes(),
                        ],
                    );
                    proposal = Some(SourceAnalysisRepairProposal {
                        schema: REPAIR_PROPOSAL_SCHEMA,
                        fix_id: "FIX_SOURCE_LEGACY_FORM",
                        source_revision_identity: revision.clone(),
                        analysis_generation: request.analysis_generation,
                        diagnostic_identity: identity.clone(),
                        original_source_span: SourceAnalysisOriginalSourceSpan {
                            coordinate_space: "original-source",
                            encoding: "utf-8-byte",
                            half_open: true,
                            start: lo,
                            end: hi,
                        },
                        expected_text: original.to_owned(),
                        replacement_text: replacement.to_owned(),
                        proposal_identity,
                        explanation,
                    });
                    corrected = Some(candidate);
                }
            }
        }
        snapshot.diagnostics.insert(
            0,
            SourceAnalysisDiagnostic {
                code: code.into(),
                severity: "warning",
                message,
                path: request.path,
                span: Some(SourceAnalysisSpan {
                    encoding: "utf-8-byte",
                    start: a,
                    end: b,
                }),
                diagnostic_identity: Some(identity),
                repair_proposal: proposal,
            },
        );
    }
    let mut response = serde_json::to_value(snapshot)
        .map_err(|error| format!("E_SOURCE_ANALYSIS_SERIALIZE_FAILED {error}"))?;
    if let Some(text) = corrected {
        response["corrected_source"] = text.into();
    }
    Ok(response.to_string())
}
