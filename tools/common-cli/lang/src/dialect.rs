use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const DIALECT_TABLE_TSV: &str = include_str!("dialect_keywords_v8.tsv");

const TAG_COLUMNS_EXCLUDED: &[&str] = &["kind", "ko_canon", "ko_alias", "notes", "sym3", "ja_retired"];

#[derive(Clone, Debug)]
pub struct DialectConfig {
    #[allow(dead_code)]
    active_tag: Option<String>,
    keyword_map: HashMap<String, String>,
    symbol_map: HashMap<String, String>,
    symbol_tokens: Vec<String>,
    korean_aliases: HashSet<String>,
}

/// Aliases of these words stand where a type or category name is read.
const TYPE_WORDS: &[&str] = &["글", "값꾸러미", "차림", "모음", "짝맞춤", "겹차림", "임자", "알림씨"];

impl DialectConfig {
    pub fn from_source(source: &str) -> Self {
        let lexicon = DialectLexicon::get();
        let active_tag = detect_active_tag(source, &lexicon.header_tokens, &lexicon.tags);
        let keyword_map = build_active_keyword_map(&lexicon.by_lang, active_tag.as_deref());
        let tagged = active_tag.as_deref().filter(|tag| *tag != "ko").and_then(|tag| lexicon.by_lang.get(tag));
        let korean_aliases = lexicon.by_lang.get("ko").into_iter().flatten()
            .filter(|(token, canon)| token != canon && !tagged.is_some_and(|map| map.contains_key(*token)))
            .map(|(token, _)| token.clone()).collect();
        Self {
            korean_aliases,
            active_tag,
            keyword_map,
            symbol_map: lexicon.symbol_map.clone(),
            symbol_tokens: lexicon.symbol_tokens.clone(),
        }
    }

    pub fn canonicalize_keyword<'a>(&'a self, token: &str) -> Option<&'a str> {
        self.keyword_map.get(token).map(|value| value.as_str())
    }

    /// A Korean alias of a word that is not a type name. It has its grammatical
    /// meaning only where the grammar asks for that word, so elsewhere it is an
    /// ordinary name that must keep its authored spelling.
    pub(crate) fn is_contextual_alias(&self, token: &str) -> bool {
        self.korean_aliases.contains(token)
            && self.keyword_map.get(token).is_some_and(|canon| !TYPE_WORDS.contains(&canon.as_str()))
    }

    pub(crate) fn is_type_alias(&self, token: &str) -> bool {
        self.korean_aliases.contains(token)
            && self.keyword_map.get(token).is_some_and(|canon| TYPE_WORDS.contains(&canon.as_str()))
    }

    pub fn canonicalize<'a>(&'a self, token: &str) -> Option<&'a str> {
        self.canonicalize_keyword(token)
    }

    pub fn canonicalize_symbol<'a>(&'a self, token: &str) -> Option<&'a str> {
        self.symbol_map.get(token).map(|value| value.as_str())
    }

    pub fn canonicalize_josa<'a>(&'a self, token: &str) -> Option<&'a str> {
        DialectLexicon::get()
            .josa_role_map
            .get(token)
            .map(|value| value.as_str())
    }

    pub fn symbol_tokens(&self) -> &[String] {
        &self.symbol_tokens
    }

    pub fn sym3_tokens() -> &'static [String] {
        &DialectLexicon::get().symbol_tokens
    }

    pub fn is_inactive_keyword(&self, token: &str) -> bool {
        let lexicon = DialectLexicon::get();
        if !lexicon.all_keywords.contains_key(token) {
            return false;
        }
        !self.keyword_map.contains_key(token)
    }
}

/// A context-aware J1 consumer selects a role before using its approved term.
pub(crate) fn changed_j1_term(role: &str) -> Option<(&'static str, &'static str)> {
    let (current, retired) = j1_role_term(role)?;
    Some((current, retired?))
}

pub(crate) fn j1_role_term(role: &str) -> Option<(&'static str, Option<&'static str>)> {
    DialectLexicon::get()
        .j1_role_terms
        .get(role)
        .map(|(current, retired)| (current.as_str(), retired.as_deref()))
}

struct DialectLexicon {
    j1_role_terms: HashMap<String, (String, Option<String>)>,
    header_tokens: Vec<String>,
    tags: HashSet<String>,
    by_lang: HashMap<String, HashMap<String, String>>,
    all_keywords: HashMap<String, String>,
    josa_role_map: HashMap<String, String>,
    symbol_map: HashMap<String, String>,
    symbol_tokens: Vec<String>,
}

impl DialectLexicon {
    fn get() -> &'static Self {
        static INSTANCE: OnceLock<DialectLexicon> = OnceLock::new();
        INSTANCE.get_or_init(Self::load)
    }

    fn load() -> Self {
        let mut lines = DIALECT_TABLE_TSV.lines();
        let header_line = lines
            .next()
            .unwrap_or_default()
            .trim_start_matches('\u{feff}');
        let headers: Vec<&str> = header_line.split('\t').collect();
        let mut tags = HashSet::new();
        let mut by_lang: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut all_keywords: HashMap<String, String> = HashMap::new();
        let mut josa_role_map: HashMap<String, String> = HashMap::new();
        let mut symbol_map: HashMap<String, String> = HashMap::new();
        let mut header_tokens: Vec<String> = Vec::new();
        let mut j1_role_terms = HashMap::new();

        for header in &headers {
            if TAG_COLUMNS_EXCLUDED.contains(header) {
                continue;
            }
            tags.insert((*header).to_string());
        }

        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let mut values: Vec<&str> = line.split('\t').collect();
            if values.len() < headers.len() {
                values.resize(headers.len(), "");
            }
            let mut row = HashMap::new();
            for (header, value) in headers.iter().zip(values.iter()) {
                row.insert(*header, (*value).trim());
            }
            let ko_canon = row.get("ko_canon").copied().unwrap_or_default();
            let ko_alias = row.get("ko_alias").copied().unwrap_or_default();
            let sym3_raw = row.get("sym3").copied().unwrap_or_default();
            let kind = row.get("kind").copied().unwrap_or_default();

            if let Some(&current) = row.get("ja").filter(|term| !term.is_empty()) {
                let retired = row.get("ja_retired").filter(|term| !term.is_empty())
                    .map(|term| (*term).to_owned());
                j1_role_terms.insert(ko_canon.to_owned(), (current.to_owned(), retired));
            }

            if kind == "josa" {
                let role = row.get("notes").copied().unwrap_or_default().trim();
                if !role.is_empty() {
                    for header in &headers {
                        if matches!(*header, "kind" | "notes") {
                            continue;
                        }
                        if let Some(raw) = row.get(*header).copied() {
                            insert_josa_tokens(&mut josa_role_map, raw, role);
                        }
                    }
                }
                continue;
            }

            if ko_canon.starts_with("#말씨") {
                let tokens = collect_header_tokens(&row, &headers);
                for token in tokens {
                    if !header_tokens.contains(&token) {
                        header_tokens.push(token);
                    }
                }
                continue;
            }

            let canon = match normalize_keyword_token(ko_canon) {
                Some(value) => value,
                None => continue,
            };

            let ko_map = by_lang.entry("ko".to_string()).or_default();
            insert_keyword(ko_map, &canon, &canon);
            insert_keyword(&mut all_keywords, &canon, &canon);

            for alias in split_keyword_alias_tokens(ko_alias) {
                if is_removed_legacy_keyword_alias(&alias, &canon) {
                    continue;
                }
                insert_keyword(ko_map, &alias, &canon);
                insert_keyword(&mut all_keywords, &alias, &canon);
            }

            for tag in tags.iter() {
                if let Some(raw) = row.get(tag.as_str()).copied() {
                    if let Some(token) = normalize_keyword_token(raw) {
                        let map = by_lang.entry(tag.to_string()).or_default();
                        insert_keyword(map, &token, &canon);
                        insert_keyword(&mut all_keywords, &token, &canon);
                    }
                }
            }

            for token in split_symbol_tokens(sym3_raw) {
                insert_symbol(&mut symbol_map, &token, &canon);
            }
        }

        if header_tokens.is_empty() {
            header_tokens.push("#말씨:".to_string());
            header_tokens.push("#사투리:".to_string());
            header_tokens.push("#dialect:".to_string());
        }

        let mut symbol_tokens: Vec<String> = symbol_map.keys().cloned().collect();
        symbol_tokens.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));

        Self {
            j1_role_terms,
            header_tokens,
            tags,
            by_lang,
            all_keywords,
            josa_role_map,
            symbol_map,
            symbol_tokens,
        }
    }
}

fn collect_header_tokens(row: &HashMap<&str, &str>, headers: &[&str]) -> Vec<String> {
    let mut tokens = Vec::new();
    for header in headers {
        if let Some(raw) = row.get(header).copied() {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            if raw.starts_with('#') {
                tokens.push(raw.to_string());
            }
        }
    }
    tokens
}

fn detect_active_tag(source: &str, headers: &[String], tags: &HashSet<String>) -> Option<String> {
    for line in source.lines() {
        let trimmed = line.trim_start_matches('\u{feff}').trim_start();
        // A header selects the dialect only ahead of the first code line. A later
        // look-alike can be the content of a multi-line text.
        if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with("//")
            && !trimmed.starts_with("??")
        {
            return None;
        }
        for header in headers {
            if trimmed.starts_with(header) {
                let rest = trimmed[header.len()..].trim();
                if rest.is_empty() {
                    return None;
                }
                let tag = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches(|ch: char| ch == '#' || ch == ':');
                if tag.is_empty() {
                    return None;
                }
                let normalized = normalize_tag(tag);
                return tags.contains(&normalized).then_some(normalized);
            }
        }
    }
    None
}

fn build_active_keyword_map(
    by_lang: &HashMap<String, HashMap<String, String>>,
    active_tag: Option<&str>,
) -> HashMap<String, String> {
    let mut keyword_map = HashMap::new();
    if let Some(ko_map) = by_lang.get("ko") {
        keyword_map.extend(ko_map.clone());
    }
    if let Some(tag) = active_tag {
        if tag != "ko" {
            if let Some(map) = by_lang.get(tag) {
                keyword_map.extend(map.clone());
            }
        }
    }
    keyword_map
}

fn normalize_tag(tag: &str) -> String {
    let mut out = String::new();
    for ch in tag.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_alphabetic() {
            out.push(ch);
        } else {
            break;
        }
    }
    out
}

fn insert_keyword(map: &mut HashMap<String, String>, token: &str, canon: &str) {
    map.entry(token.to_string())
        .or_insert_with(|| canon.to_string());
}

fn insert_josa_tokens(map: &mut HashMap<String, String>, raw: &str, role: &str) {
    for token in split_josa_tokens(raw) {
        if !token.starts_with('~') {
            continue;
        }
        map.entry(token).or_insert_with(|| role.to_string());
    }
}

fn insert_symbol(map: &mut HashMap<String, String>, token: &str, canon: &str) {
    if token.is_empty() {
        return;
    }
    map.entry(token.to_string())
        .or_insert_with(|| canon.to_string());
}

fn split_josa_tokens(raw: &str) -> Vec<String> {
    raw.split(|ch: char| ch.is_whitespace() || ch == '/')
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "∅")
        .map(|value| value.to_string())
        .collect()
}

fn normalize_keyword_token(token: &str) -> Option<String> {
    let mut text = token.trim().to_string();
    if text.is_empty() {
        return None;
    }
    if text.ends_with(':') {
        text.pop();
    }
    if text.is_empty() {
        return None;
    }
    if text.contains('#') {
        return None;
    }
    if text.contains(' ') || text.contains('\t') {
        return None;
    }
    if !is_ident_like(&text) {
        return None;
    }
    Some(text)
}

fn split_symbol_tokens(raw: &str) -> Vec<String> {
    raw.split(|ch: char| ch.is_whitespace() || ch == '/')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .collect()
}

fn split_keyword_alias_tokens(raw: &str) -> Vec<String> {
    raw.split(|ch: char| matches!(ch, '/' | '|' | ',' | ';'))
        .filter_map(normalize_keyword_token)
        .collect()
}

fn is_removed_legacy_keyword_alias(alias: &str, canon: &str) -> bool {
    matches!(
        (alias, canon),
        ("값함수", "셈씨")
            | ("일묶음씨", "갈래씨")
            | ("유지하고", "늘지켜보고")
            | ("검사할때", "늘지켜보고")
            | ("설정보개", "보개")
            | ("보임", "보개")
    )
}

fn is_ident_like(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !is_ident_start(first) {
        return false;
    }
    for ch in chars {
        if !is_ident_continue(ch) {
            return false;
        }
    }
    true
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    is_ident_start(ch) || ch.is_numeric()
}

#[cfg(test)]
mod tests {
    use super::DialectConfig;

    #[test]
    fn active_tag_enables_selected_language_only() {
        let ko = DialectConfig::from_source("일때 참.\n");
        assert_eq!(ko.canonicalize_keyword("if"), None);
        assert_eq!(ko.canonicalize_keyword("もし"), None);
        assert_eq!(ko.canonicalize_keyword("일때"), Some("일때"));

        let en = DialectConfig::from_source("#말씨: en\nif 참.\n");
        assert_eq!(en.canonicalize_keyword("if"), Some("일때"));
        assert_eq!(en.canonicalize_keyword("もし"), None);
    }

    #[test]
    fn sym3_symbol_is_always_available() {
        let ko = DialectConfig::from_source("일때 참.\n");
        let en = DialectConfig::from_source("#말씨: en\nif 참.\n");
        assert_eq!(ko.canonicalize_symbol("?=>"), Some("일때"));
        assert_eq!(en.canonicalize_symbol("?=>"), Some("일때"));
    }

    #[test]
    fn unsupported_tag_does_not_activate_other_language_tokens() {
        let cfg = DialectConfig::from_source("#말씨: xx\nif 참.\n");
        assert_eq!(cfg.canonicalize_keyword("if"), None);
        assert!(cfg.is_inactive_keyword("if"));
    }

    #[test]
    fn josa_tokens_are_canonicalized_to_roles() {
        let cfg = DialectConfig::from_source("#말씨: ko\n값~ob 보여주기.\n");
        assert_eq!(cfg.canonicalize_josa("~ob"), Some("object"));
        assert_eq!(cfg.canonicalize_josa("~sb"), Some("subject"));
    }

    #[test]
    fn ko_aliases_do_not_include_removed_legacy_keywords() {
        let cfg = DialectConfig::from_source("#말씨: ko\n");
        assert_eq!(cfg.canonicalize_keyword("값함수"), None);
        assert_eq!(cfg.canonicalize_keyword("일묶음씨"), None);
        assert_eq!(cfg.canonicalize_keyword("유지하고"), None);
        assert_eq!(cfg.canonicalize_keyword("검사할때"), None);
        assert_eq!(cfg.canonicalize_keyword("설정보개"), None);
        assert_eq!(cfg.canonicalize_keyword("보임"), None);
    }

    #[test]
    fn new_canon_keywords_are_mapped_in_ko() {
        let cfg = DialectConfig::from_source("#말씨: ko\n");
        assert_eq!(cfg.canonicalize_keyword("짜임"), Some("짜임"));
        assert_eq!(cfg.canonicalize_keyword("구성"), Some("짜임"));
        assert_eq!(cfg.canonicalize_keyword("너머"), Some("너머"));
        assert_eq!(cfg.canonicalize_keyword("효과"), Some("너머"));
        assert_eq!(cfg.canonicalize_keyword("바깥"), Some("너머"));
        assert_eq!(cfg.canonicalize_keyword("올때"), Some("오면"));
        assert_eq!(cfg.canonicalize_keyword("오면"), Some("오면"));
    }

    #[test]
    fn input_keyword_collision_is_resolved() {
        let cfg = DialectConfig::from_source("#말씨: ko\n");
        assert_eq!(cfg.canonicalize_keyword("입력"), Some("입력"));
        assert_eq!(cfg.canonicalize_keyword("샘입력"), Some("샘"));
        assert_eq!(cfg.canonicalize_keyword("샘"), Some("샘"));
    }

    #[test]
    fn new_keywords_are_available_in_en_and_ja_dialects() {
        let en = DialectConfig::from_source("#말씨: en\n");
        assert_eq!(en.canonicalize_keyword("component"), Some("짜임"));
        assert_eq!(en.canonicalize_keyword("external"), Some("너머"));
        assert_eq!(en.canonicalize_keyword("exec_policy"), Some("실행정책"));
        assert_eq!(en.canonicalize_keyword("event"), Some("알림"));
        assert_eq!(en.canonicalize_keyword("caption"), Some("자막"));

        let ja = DialectConfig::from_source("#말씨: ja\n");
        assert_eq!(ja.canonicalize_keyword("構成"), Some("짜임"));
        assert_eq!(ja.canonicalize_keyword("外部"), Some("너머"));
        assert_eq!(ja.canonicalize_keyword("もっと見る"), Some("더보기"));
        for retired in ["kouseitai", "gaiiki", "motto"] {
            assert_eq!(ja.canonicalize_keyword(retired), None);
        }
    }

    #[test]
    fn alert_aliases_are_normalized_to_alrim() {
        let cfg = DialectConfig::from_source("#말씨: ko\n");
        assert_eq!(cfg.canonicalize_keyword("알림"), Some("알림"));
        assert_eq!(cfg.canonicalize_keyword("소식"), Some("알림"));
        assert_eq!(cfg.canonicalize_keyword("알람"), Some("알림"));
    }
}
