//! `미리의등불`: a value, its particle and a callable written without a space.
//!
//! Only a source that was already rejected comes here. A spaced form is
//! suggested when the same source passes every check with it, so the advice
//! never guesses a type, a particle or a meaning.

use crate::ddn_runtime::{default_age_target, DdnProgram, SupportedSourceProfile};
use crate::preprocess::ExecutionDiagnostic;

const UNKNOWN: &str = "정의되지 않은 이름입니다: ";
/// Each candidate costs one more check of a rejected source.
const MAX_CHECKS: usize = 9;

/// One way to read an attached name as `value particle callable`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Reading { value: String, particle: String, callable: String }

impl Reading {
    /// The forms to try, in the order to recommend them.
    fn forms(&self, statement: bool) -> Vec<String> {
        let Self { value, particle, callable } = self;
        let spaced = format!("{value}{particle} {callable}");
        if statement { return vec![spaced]; }
        // The outer parentheses keep the call one value next to `-`, `*` or
        // `^`. The inner ones part `아기` from another name `아기의`.
        vec![format!("({spaced})"), format!("(({value}){particle} {callable})")]
    }
}

/// Add the spaced form to an unknown-name rejection, or return it unchanged.
pub(crate) fn explain(mut diagnostic: ExecutionDiagnostic, source: &str, path: &str) -> ExecutionDiagnostic {
    diagnostic.message = explained(diagnostic.code, diagnostic.message, source, path);
    crate::diagnostic_display::add_beginner_hint(diagnostic, source)
}

/// The same advice for a caller that keeps the code and the message apart.
pub(crate) fn explained(code: &str, mut message: String, source: &str, path: &str) -> String {
    let unmade = unmade_name(&message);
    if code != "E_CHECK_UNKNOWN_NAME" && unmade.is_none() { return message; }
    let Some((place, name)) = unmade.clone().or_else(|| unknown_name(&message).map(|(at, name)| (at..at, name)))
        else { return message };
    let mut checks = 0;
    let mut found = Vec::new();
    let statement = is_statement(source, &name);
    for reading in readings(source, path, &name) {
        for form in reading.forms(statement) {
            if checks == MAX_CHECKS { break; }
            checks += 1;
            if passes(&replace_word(source, &name, &form), path) { found.push((reading, form)); break; }
        }
    }
    let hint = match found.as_slice() {
        [] => return message,
        [(reading, form)] => format!("`{}`{} `{}`{} 부르려면 띄어 쓰세요: `{form}`",
            reading.value, by(&reading.value), reading.callable, object(&reading.callable)),
        several => format!("여러 가지로 읽을 수 있습니다. 뜻에 맞게 띄어 쓰세요: {}",
            several.iter().map(|(_, form)| format!("`{form}`")).collect::<Vec<_>>().join(" 또는 ")),
    };
    // Making the attached name first would only hide the missing space.
    message.replace_range(place, &if unmade.is_some() { hint } else { format!(" ({hint})") });
    message
}

/// Every check that a source meets before it runs, without advice of its own.
fn passes(source: &str, path: &str) -> bool {
    DdnProgram::compile_supported_profile(source, path, ddonirang_lang::ParseMode::Strict,
        SupportedSourceProfile::V1CoreV25, default_age_target(), Some(crate::runtime_surface::bogae_host_numeric_supply()), None)
        .is_ok_and(|program| crate::source_analysis::passes_static_checks(program.canonical_program()))
}

/// The name an action uses without making it, and the advice to make it.
fn unmade_name(message: &str) -> Option<(std::ops::Range<usize>, String)> {
    let rest = &message[message.find("E_SEED_NAME_UNMADE: ")?..];
    let name = rest.split_once("쓰는 이름 `")?.1.split_once('`')?.0;
    let at = message.find("맨 위에 `채비 {")?;
    // The place in the source may follow the advice.
    let end = at + message[at..].find("받으세요")? + "받으세요".len();
    name.chars().all(is_word).then(|| (at..end, name.to_owned()))
}

/// The name in the rejection and where it ends, unless other advice follows it.
fn unknown_name(message: &str) -> Option<(usize, String)> {
    let start = message.find(UNKNOWN)? + UNKNOWN.len();
    let length = message[start..].find(char::is_whitespace).unwrap_or(message.len() - start);
    let rest = message[start + length..].trim_start_matches(' ');
    if rest.strip_prefix('(').is_some_and(|rest| !rest.starts_with(|ch: char| ch.is_ascii_digit())) { return None; }
    let name = &message[start..start + length];
    (!name.is_empty() && name.chars().all(is_word)).then(|| (start + length, name.to_owned()))
}

fn readings(source: &str, path: &str, name: &str) -> Vec<Reading> {
    let stripped = crate::file_meta::split_file_meta(source).stripped;
    let Ok(program) = ddonirang_lang::parse_v25_with_mode(&stripped, path, ddonirang_lang::ParseMode::Strict)
        else { return Vec::new() };
    let mut callables = Vec::<(String, Vec<String>)>::new();
    for ddonirang_lang::TopLevelItem::SeedDef(seed) in &program.items {
        let mut particles = seed.params.iter().flat_map(|param| param.josa_list.iter().cloned()).collect::<Vec<_>>();
        particles.push("의".to_owned());
        callables.push((seed.canonical_name.clone(), particles));
    }
    callables.extend(ddonirang_lang::stdlib::minimal_stdlib_sigs().iter()
        .filter(|sig| ddonirang_lang::stdlib::has_sole_required_pin(sig.name))
        .map(|sig| (sig.name.to_owned(), vec!["의".to_owned()])));
    let mut found = Vec::new();
    for (callable, particles) in callables {
        let Some(before) = name.strip_suffix(callable.as_str()) else { continue };
        for particle in particles {
            let Some(value) = before.strip_suffix(particle.as_str()).filter(|value| !value.is_empty()) else { continue };
            found.push(Reading { value: value.to_owned(), particle, callable: callable.clone() });
        }
    }
    found.sort();
    found.dedup();
    found
}

fn is_word(ch: char) -> bool { ch.is_alphanumeric() || ch == '_' || ch == '.' }

/// `보람에게인사.`: the name is a whole sentence, so the call needs no parentheses.
fn is_statement(source: &str, name: &str) -> bool {
    source.match_indices(name).any(|(at, _)| {
        let before = source[..at].trim_end();
        (before.is_empty() || before.ends_with(['.', '{', '}']))
            && source[at + name.len()..].trim_start().starts_with('.')
    })
}

/// Replace each whole-word occurrence; a longer name that contains it stays.
fn replace_word(source: &str, name: &str, form: &str) -> String {
    let mut out = String::with_capacity(source.len() + form.len());
    let mut rest = source;
    while let Some(at) = rest.find(name) {
        let end = at + name.len();
        let before = rest[..at].chars().next_back().or_else(|| out.chars().next_back());
        let after = &rest[end..];
        // A sentence ends with `.`, so only a `.` with a name after it joins.
        let joined = after.strip_prefix('.').map_or_else(
            || after.starts_with(is_word), |next| next.starts_with(|ch: char| ch.is_alphabetic()));
        out.push_str(&rest[..at]);
        out.push_str(if joined || before.is_some_and(is_word) { name } else { form });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn by(word: &str) -> &'static str { ddonirang_lang::name_particle(word, "로") }
fn object(word: &str) -> &'static str { ddonirang_lang::name_particle(word, "를") }

#[cfg(test)]
mod tests {
    use super::*;

    fn message(source: &str) -> String {
        let program = DdnProgram::from_supported_source_profile_diagnostic(source, "attached.ddn",
            ddonirang_lang::ParseMode::Strict, SupportedSourceProfile::V1CoreV25, default_age_target());
        match program {
            Err(diagnostic) => diagnostic,
            Ok(program) => crate::source_analysis::existing_static_rejection_diagnostic(
                program.canonical_program(), "attached.ddn", Some(source)).unwrap_or_else(|| panic!("accepted: {source}")),
        }.message
    }

    #[test]
    fn an_attached_call_is_answered_with_its_spaced_form() {
        let lamp = "(물:바른수~의) 등불:바른수:셈씨 := { 등불 <- 물 * 2. }. 미리 := 3. ";
        for (rest, expected) in [
            ("(미리의등불) 보여주기.", "`(미리의 등불)`"),
            ("답 := -미리의등불. 답 보여주기.", "`(미리의 등불)`"),
            ("글월 := \"가나다\". (글월의길이) 보여주기.", "`(글월의 길이)`"),
            ("(이름:글~에게) 인사:움직씨 := { 이름 보여주기. }. 보람 := \"보람\". 보람에게인사.", "`보람에게 인사`"),
            ("(ㅁ:바른수~의) 불:바른수:셈씨 := { 불 <- ㅁ. }. 미리의등 := 4. (미리의등의불) 보여주기.", "`(미리의등의 불)`"),
            ("(ㅁ:바른수~의) 의자:바른수:셈씨 := { 의자 <- ㅁ. }. (ㅁ:바른수~의) 자:바른수:셈씨 := { 자 <- ㅁ. }. \
              아기 := 3. 아기의 := 4. (아기의의자) 보여주기.", "`((아기)의 의자)` 또는 `(아기의의 자)`"),
        ] {
            let message = message(&format!("{lamp}{rest}"));
            assert!(message.contains(expected), "{rest}\n{message}");
        }
    }

    #[test]
    fn an_action_is_told_to_space_the_call_instead_of_making_the_name() {
        let head = "채비 { 물:바른수 := 3. }. (누구:글~에게) 인사:움직씨 := { 누구 보여주기. }. \
            (ㄱ:바른수~을~를) 두배:바른수:셈씨 := { 두배 <- ㄱ * 2. }. ";
        for (body, expected) in [
            ("보람 := \"보람\". 보람에게인사.", "`보람에게 인사`"),
            ("물 <- 물을두배.", "`(물을 두배)`"),
        ] {
            let message = message(&format!("{head}() 일:움직씨 := {{ {body} }}. () 일."));
            assert!(message.contains("E_SEED_NAME_UNMADE") && message.contains(expected), "{body}\n{message}");
            assert!(!message.contains("맨 위에 `채비"), "{body}\n{message}");
        }
        let typo = message(&format!("{head}() 일:움직씨 := {{ 물 <- 믈 + 1. }}. () 일."));
        assert!(typo.contains("`채비 { 믈 := … }.`") && !typo.contains("띄어"), "{typo}");
    }

    #[test]
    fn a_form_that_does_not_pass_is_not_suggested() {
        let lamp = "(물:바른수~의) 등불:바른수:셈씨 := { 등불 <- 물 * 2. }. ";
        for rest in ["(미리의등불) 보여주기.", "미리 := \"가\". (미리의등불) 보여주기.", "미리 := 3. (미리의등블) 보여주기."] {
            let message = message(&format!("{lamp}{rest}"));
            assert!(message.contains("정의되지 않은 이름입니다") && !message.contains("띄어"), "{rest}\n{message}");
        }
    }
}
