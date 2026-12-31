//! Process-boundary outcome classes shared by the two CLI frontdoors.
//!
//! This is an internal Rust contract. It is not a public diagnostic or wire ABI.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CliTerminalClass {
    Success,
    Usage,
    Policy,
    SemanticRefusal,
    Operation,
}

impl CliTerminalClass {
    pub const fn exit_code(self) -> i32 {
        match self {
            Self::Success => 0,
            Self::Usage => 2,
            Self::Policy | Self::SemanticRefusal | Self::Operation => 1,
        }
    }
}

pub fn parse_seed_argument(text: &str) -> Result<u64, String> {
    let trimmed = text.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        return u64::from_str_radix(hex, 16).map_err(|_| format!("seed 파싱 실패: {text}"));
    }
    trimmed
        .parse::<u64>()
        .map_err(|_| format!("seed 파싱 실패: {text}"))
}

#[cfg(test)]
mod tests {
    use super::{parse_seed_argument, CliTerminalClass};

    #[test]
    fn success_is_the_only_zero_terminal_class() {
        assert_eq!(CliTerminalClass::Success.exit_code(), 0);
        for class in [
            CliTerminalClass::Usage,
            CliTerminalClass::Policy,
            CliTerminalClass::SemanticRefusal,
            CliTerminalClass::Operation,
        ] {
            assert_ne!(class.exit_code(), 0, "{class:?}");
        }
    }

    #[test]
    fn usage_and_handled_failures_keep_distinct_exit_truth() {
        assert_eq!(CliTerminalClass::Usage.exit_code(), 2);
        assert_eq!(CliTerminalClass::Policy.exit_code(), 1);
        assert_eq!(CliTerminalClass::SemanticRefusal.exit_code(), 1);
        assert_eq!(CliTerminalClass::Operation.exit_code(), 1);
    }

    #[test]
    fn seed_parser_is_shared_for_decimal_hex_and_error_text() {
        assert_eq!(parse_seed_argument("42"), Ok(42));
        assert_eq!(parse_seed_argument("0x2a"), Ok(42));
        assert_eq!(parse_seed_argument("0X2A"), Ok(42));
        assert_eq!(
            parse_seed_argument("나쁨"),
            Err("seed 파싱 실패: 나쁨".to_string())
        );
    }
}
