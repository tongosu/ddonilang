const HEAD: &str = "(ㄱ:바른수) 해보기:(바른수, 글)맺음:셈씨 := {\n    해보기 <- (바른수, 글)맺음.$안됨(까닭=\"못함\").\n}.\n채비 { 점:바른수 := 1. }.\n";

fn parse(body: &str) -> Result<(), String> {
    crate::parse_v25(&format!("{HEAD}{body}"), "꼭.ddn").map(|_| ()).map_err(|error| error.message)
}

#[test]
fn a_designated_call_cannot_also_recover() {
    for body in [
        "꼭 { ((0) 해보기) 해보고 안되면 { 점 <- 3. }. }.",
        "꼭 { ((0) 해보기) 해보고 안되면 까닭에 따라 { 까닭 보여주기. }. }.",
        "꼭 { (점 == 1)이면 { ((0) 해보기) 해보고 안되면 { 점 <- 3. }. }. }.",
        "꼭 { (번) 1..=2에 대해 { ((0) 해보기) 해보고 안되면 { 점 <- 3. }. }. }.",
        "꼭 ((0) 해보기) 해보고 안되면 { 점 <- 3. }.",
    ] {
        let message = parse(body).unwrap_err();
        assert!(message.contains("E_REQUIRED_CALL_RECOVERY_CONFLICT"), "{body}\n{message}");
    }
}

#[test]
fn recovery_outside_a_designated_call_still_parses() {
    for body in [
        "((0) 해보기) 해보고 안되면 { 점 <- 3. }.",
        "꼭 { 점 <- 2. (0) 해보기. }.",
        "꼭 (0) 해보기.",
        // A value that is already there is not a call, so nothing is designated.
        "값 := (0) 해보기.\n꼭 { 값 해보고 안되면 { 점 <- 3. }. }.",
        // `꼭` does not reach into the recovery body of another statement.
        "((0) 해보기) 해보고 안되면 { 꼭 { (0) 해보기. }. }.",
    ] {
        parse(body).unwrap_or_else(|message| panic!("{body}\n{message}"));
    }
}
