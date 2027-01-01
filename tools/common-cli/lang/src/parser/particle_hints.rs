//! Rejections of a call whose particles do not pick one parameter each.
//! They name the parameters and only advise labels, which always resolve.
use super::*;

/// One argument as written: its particle, its label and its source text.
pub(super) struct WrittenArg {
    josa: Option<String>,
    pin: Option<String>,
    text: Option<String>,
}

impl Parser {
    fn explains_particles(&self) -> bool {
        self.source_epoch == SourceEpoch::V25 && !self.j1_executable_type_roles
            && self.mode != ParseMode::HistoricalMigrationEvidence
    }

    pub(super) fn written_args(&self, args: &[ArgBinding]) -> Vec<WrittenArg> {
        if !self.explains_particles() { return Vec::new(); }
        args.iter().map(|arg| WrittenArg {
            josa: arg.josa.clone(),
            pin: arg.resolved_pin.clone(),
            text: self.source.get(arg.expr.span.start..arg.expr.span.end).map(str::trim)
                .filter(|text| !text.is_empty() && !text.contains(['\n', '`', ',']) && text.chars().count() <= 24)
                .map(str::to_string),
        }).collect()
    }

    /// The callable as spelled at the end of the call, else its resolved name.
    fn written_callable<'a>(&'a self, func: &'a str, span: Span) -> &'a str {
        self.source.get(span.start..span.end)
            .and_then(|text| text.trim_end().rsplit(|ch: char| ch.is_whitespace() || ch == ')').next())
            .filter(|word| !word.is_empty() && (func.starts_with(word) || word.starts_with(func)))
            .unwrap_or(func)
    }

    pub(super) fn particle_unknown(&self, func: &str, span: Span, josa: &str, params: &[ParamPin]) -> String {
        if !self.explains_particles() {
            return format!("조사 '{josa}'에 해당하는 핀이 없습니다");
        }
        let name = self.written_callable(func, span);
        if params.iter().all(|param| param.josa_list.is_empty()) {
            return format!("`{name}`{} 조사로 부를 수 없습니다. {}", topic(name), label_advice(name, params, "이름표로 적으세요"));
        }
        format!("`{name}`에는 조사 `{josa}`로 받는 자리가 없습니다. {}", particle_table(name, params))
    }

    pub(super) fn particle_ambiguous(
        &self, func: &str, span: Span, josa: &str, params: &[ParamPin], args: &[WrittenArg], legacy: &str,
    ) -> String {
        if !self.explains_particles() { return legacy.to_string(); }
        let name = self.written_callable(func, span);
        let sharing = params.iter().filter(|param| param.josa_list.iter().any(|own| own == josa))
            .map(|param| format!("`{}`", param.pin_name)).collect::<Vec<_>>();
        let count = match sharing.len() { 2 => "둘".to_string(), 3 => "셋".to_string(), more => format!("{more}개") };
        format!(
            "E_PARSE_CALL_JOSA_AMBIGUOUS: `{name}`에는 조사 `{josa}`로 받는 자리가 {count}입니다({}). 어느 값이 어느 자리인지 이름표로 적으세요: `({}) {name}`",
            sharing.join(", "), labels(params, args))
    }

    pub(super) fn particle_repeated(
        &self, func: &str, span: Span, pin: &str, params: &[ParamPin], legacy: &str,
    ) -> String {
        if !self.explains_particles() { return legacy.to_string(); }
        let name = self.written_callable(func, span);
        format!("E_PARSE_CALL_PIN_DUPLICATE: `{name}`의 `{pin}` 자리에 값이 둘 들어왔습니다. {}", particle_table(name, params))
    }
}

fn topic(word: &str) -> &'static str {
    crate::name_particle(word, "는")
}

/// `(전체=5, 쓴양=값)`: each written value in the first free parameter it may
/// fill, in written order. A parameter with its own default is left out.
fn labels(params: &[ParamPin], args: &[WrittenArg]) -> String {
    let mut filled: Vec<Option<&str>> = vec![None; params.len()];
    for arg in args {
        let slot = params.iter().enumerate().position(|(index, param)| filled[index].is_none()
            && match (&arg.pin, &arg.josa) {
                (Some(pin), _) => *pin == param.pin_name,
                (None, Some(josa)) => param.josa_list.contains(josa),
                (None, None) => false,
            });
        if let Some(slot) = slot { filled[slot] = Some(arg.text.as_deref().unwrap_or("값")); }
    }
    params.iter().zip(filled)
        .filter(|(param, value)| value.is_some() || (param.default_value.is_none() && !param.optional))
        .map(|(param, value)| format!("{}={}", param.pin_name, value.unwrap_or("값")))
        .collect::<Vec<_>>().join(", ")
}

fn label_advice(name: &str, params: &[ParamPin], lead: &str) -> String {
    format!("{lead}: `({}) {name}`", labels(params, &[]))
}

/// Which particle each parameter takes, then the same call with labels.
fn particle_table(name: &str, params: &[ParamPin]) -> String {
    let rows = params.iter().map(|param| {
        let pin = &param.pin_name;
        if param.josa_list.is_empty() { format!("`{pin}`{} 조사 없이", topic(pin)) }
        else { format!("`{pin}`{} `{}`", topic(pin), param.josa_list.join("/")) }
    }).collect::<Vec<_>>();
    let last = if params.last().is_some_and(|param| param.josa_list.is_empty()) { " 받습니다" } else { "로 받습니다" };
    format!("{}{last}. {}", rows.join(", "), label_advice(name, params, "이름표로 적을 수도 있습니다"))
}

#[cfg(test)]
mod tests {
    use crate::parse_v25;

    fn call(first: &str, second: &str, written: &str) -> crate::ParseError {
        let source = format!("(전체:바른수{first}, 쓴양:바른수{second}) 남은물:바른수:셈씨 := {{ 남은물 <- 전체 - 쓴양. }}. ({written} 남은물) 보여주기.");
        parse_v25(&source, "particle.ddn").err().unwrap_or_else(|| panic!("accepted: {source}"))
    }

    #[test]
    fn particle_rejections_name_the_parameters_and_advise_labels() {
        for (first, second, written, code, expected) in [
            ("~에서", "~에서", "5에서 3에서", "E_PARSE_CALL_JOSA_AMBIGUOUS",
                "`남은물`에는 조사 `에서`로 받는 자리가 둘입니다(`전체`, `쓴양`). 어느 값이 어느 자리인지 이름표로 적으세요: `(전체=5, 쓴양=3) 남은물`"),
            ("~에서", "~에서", "5~에서 3~에서", "E_PARSE_CALL_JOSA_AMBIGUOUS", "`(전체=5, 쓴양=3) 남은물`"),
            ("~에서", "~을~를", "5에서 3에서", "E_PARSE_CALL_PIN_DUPLICATE",
                "`남은물`의 `전체` 자리에 값이 둘 들어왔습니다. `전체`는 `에서`, `쓴양`은 `을/를`로 받습니다. 이름표로 적을 수도 있습니다: `(전체=값, 쓴양=값) 남은물`"),
            ("~에서", "~을~를", "5에 3을", "E_PARSE",
                "`남은물`에는 조사 `에`로 받는 자리가 없습니다. `전체`는 `에서`, `쓴양`은 `을/를`로 받습니다."),
            ("", "", "5에서 3을", "E_PARSE", "`남은물`은 조사로 부를 수 없습니다. 이름표로 적으세요: `(전체=값, 쓴양=값) 남은물`"),
        ] {
            let error = call(first, second, written);
            assert_eq!(error.code(), code, "{}", error.message);
            assert!(error.message.contains(expected), "{}", error.message);
        }
    }
}
