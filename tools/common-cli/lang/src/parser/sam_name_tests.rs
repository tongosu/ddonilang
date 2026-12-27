use crate::lexer::{Lexer, TokenKind};
use crate::{parse_v25, parse_with_mode, ParseMode};

/// `샘` is an ordinary V25 name (RD-482), wherever a name may be written.
#[test]
fn sam_is_read_like_any_other_name() {
    for source in [
        "샘 <- 3. 샘 보여주기.",
        "샘 := 3. (샘 + 1) 보여주기.",
        "샘:바른수 := 3. 샘 보여주기.",
        "ㄱ := (샘: 3). (ㄱ.샘) 보여주기.",
        "ㄱ := 1. ㄴ := (칸: 샘). ㄱ 보여주기.",
        "샘 := (물: 3). 샘.물 보여주기.",
        "채비 { 샘 := 5. }. (매마디)마다 { 샘 <- 샘 - 1. 샘 보여주기. }.",
        "(샘) 1..2에 대해: { 샘 보여주기. }.",
        "() 샘:움직씨 := { 1 보여주기. }. () 샘.",
        "빛:고름씨 := { 샘. 물. }. $샘 보여주기.",
    ] {
        let twin = source.replace('샘', "솔");
        let named = parse_v25(source, "sam.ddn").map(|_| ()).map_err(|error| error.message.replace('샘', "솔"));
        let other = parse_v25(&twin, "sam.ddn").map(|_| ()).map_err(|error| error.message);
        assert_eq!(named, other, "{source}");
    }
    parse_v25("샘 := 3. 샘 보여주기.", "sam.ddn").expect("a plain name");
}

/// The definition kind keeps working, and an alias is not folded into `샘`.
#[test]
fn sam_kind_and_aliases_keep_their_meaning() {
    parse_v25("() 물건:샘 := { 1 보여주기. }. () 물건.", "sam.ddn").expect("definition kind");
    assert!(parse_v25("샘입력 := 3. 샘입력 보여주기.", "sam.ddn").is_err());
    let tokens = Lexer::new("샘입력 샘").tokenize().expect("tokens");
    let raws: Vec<_> = tokens.iter().filter(|token| token.kind == TokenKind::KwSam).map(|token| token.raw.as_str()).collect();
    assert_eq!(raws, ["샘입력", "샘"]);
}

/// The older profile still reserves it for keyboard input.
#[test]
fn sam_stays_reserved_before_v25() {
    assert!(parse_with_mode("샘 <- 3.", "sam.ddn", ParseMode::Strict).is_err());
}
