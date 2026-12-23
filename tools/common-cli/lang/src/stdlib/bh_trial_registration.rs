//! v25.168 trial ordinary builtin definition and pin custody. IDs are issued
//! once by the definition owner, independently of spelling or slot number.
use std::collections::HashSet;
use crate::j1_basic_registration::J1BasicCallable;

pub const VERSION: u16 = 1;
pub const OWNER: &str = "1a1520e63a7a9a1c21eee043b8f504e988ac1b2b158d87cc5b1a51a59ec7bf3d";

pub(crate) struct OrdinaryContract {
    pub definition: &'static str,
    pub roles: &'static [&'static str],
    pub pin_ids: &'static [&'static str],
    pub signature_params: &'static [&'static str],
    pub projected: J1BasicCallable,
}

pub(crate) const CONTRACTS: &[OrdinaryContract] = &[
    // transform
    OrdinaryContract { definition: "3f8a90926d392742015f18e01999cccecd07be4c04855ab1dd1d123ac01653de", roles: &["차림", "함수"],
        pin_ids: &["1d6c93a49903dab6491f5425bc5a2cb7d7f98c4348b3288873788c3a78d6f0b2", "d515e56c432df0082ade2760374468ff3e343a041766854dbcc3bfc82701f4da"], signature_params: &["차림", "함수"],
        projected: J1BasicCallable { surface: "変換する", original: "변환", pins: &[("配列", "차림"), ("関数", "함수")], result: "(U)차림" },
    },
    // each
    OrdinaryContract { definition: "7d3f75743e47af2009d617892f55f6f01db107379bb8201865f694ea63dd4b9c", roles: &["차림", "함수"],
        pin_ids: &["0f7d27204ea77839b266f78bcd3af8134ac92064c8ee56cce8528482b20c03b2", "905e46e7f6f76285e70581fc4d722156f167bac507b0ab6298cdcfe19ca3392f"], signature_params: &["차림", "함수"],
        projected: J1BasicCallable { surface: "各要素に実行する", original: "각각돌며", pins: &[("配列", "차림"), ("関数", "함수")], result: "공" },
    },
    // fold
    OrdinaryContract { definition: "23d1fe29421b34c3e00c6fbdda648948d095b71f01c82383e0eddf4c7da9d6d6", roles: &["차림", "초기", "함수"],
        pin_ids: &["44049fa75d793b2f0e6089da988fd98c9fd3c45c48fd9340be1e0c1fe67a72c8", "f4a9e2f2ca9d0587689f8df1c402b56c5b40cd36bdda801d51411cce787fd35b", "fc1b0be87df0755a0c8e66042a6210d27d1a475d9973fb6caae94bd236467816"], signature_params: &["차림", "초기", "함수"],
        projected: J1BasicCallable { surface: "畳み込む", original: "합치기", pins: &[("配列", "차림"), ("初期", "초기"), ("関数", "함수")], result: "U" },
    },
    // linear
    OrdinaryContract { definition: "c2cfa7e17308552e6dcfac2bd46cc9ea77b26d9188a41be99ebd07ae5de2b56a", roles: &["시작", "끝", "t"],
        pin_ids: &["dddaa7add2d4ce5699e30ec0cae10a64da36ca5a5fe78391847331aee184da06", "571f8114011f35868d19eebffb40473e64c5c0f79f97c5cb0a4e437888a5da69", "7587473b98a98e4f88881d0d6143a0d781b2719b7304fab544c566ec0a219dd6"], signature_params: &["시작", "끝", "t(0..1)"],
        projected: J1BasicCallable { surface: "線形補間", original: "보간.선형", pins: &[("開始", "시작"), ("終了", "끝"), ("t", "t")], result: "값" },
    },
    // smooth
    OrdinaryContract { definition: "81c5bcaf923c11edf2fb2a7ed0b715377e4024e372878dc23ef9acd1708f0064", roles: &["이전", "새값", "alpha"],
        pin_ids: &["2e410f86aae37c256b9898185dcfc4053dae47947e0f98bc8173bea869d152e4", "167e8afd37bb4e0dacb6df1f310bb3fcad44eafce052c40b6a038a0efdee812c", "ec0542d97957a78f8b58796e0e0f6919c8c18c13bd3a43ad6c1f70cd1c81b317"], signature_params: &["이전", "새값", "alpha(0..1)"],
        projected: J1BasicCallable { surface: "指数平滑化", original: "필터.지수평활", pins: &[("前回", "이전"), ("新しい_値", "새값"), ("alpha", "alpha")], result: "값" },
    },
    // inequality
    OrdinaryContract { definition: "414674cac79cdd72adb6bcc68ee7c4a8e03fe91b4452849cc79b5de1772c8590", roles: &["조건들", "변수"],
        pin_ids: &["9d3cc5c66012bd1408759420ad9e3a48abef9e6181303f07c1f9b2ff8d797d9b", "5e39e1ec6be04b1c4fba86907c9059890a906d28b6e69699e0b60b3381a0e60e"], signature_params: &["조건들", "변수"],
        projected: J1BasicCallable { surface: "一次不等式を解く", original: "선형부등식.풀기", pins: &[("条件", "조건들"), ("変数", "변수")], result: "묶음" },
    },
    // min
    OrdinaryContract { definition: "14a69f0e4f9f2495791098b228e25fa90732322a0e875d4abdc307d1114e4b8b", roles: &["왼값", "오른값"],
        pin_ids: &["6bba888a22d822b45056dee756067d31a0c05e90414403436b8d3f70002316c0", "b4ed40b467ab25fa67719d9b237e9aee3b03d6a3284acc52ab3ddb73ba26acaa"], signature_params: &["수", "수"],
        projected: J1BasicCallable { surface: "最小値", original: "최솟값", pins: &[("左の値", "왼값"), ("右の値", "오른값")], result: "수" },
    },
    // max
    OrdinaryContract { definition: "ff04363334cdddeb818e4a3b6857aab8399ab70c018f65efaf8dea0f22447d93", roles: &["왼값", "오른값"],
        pin_ids: &["81f027e2b3704b82c479c4ed75b68a86d443b8b80e88427421bd7ea4fa221eb9", "3f8196acfbe920d7bff4cc74aaaf66ebb1a1c15d22050c842a97e19f33a89327"], signature_params: &["수", "수"],
        projected: J1BasicCallable { surface: "最大値", original: "최댓값", pins: &[("左の値", "왼값"), ("右の値", "오른값")], result: "수" },
    },
    // clamp
    OrdinaryContract { definition: "9adcd0c45b0d724f521b6bdf8b6339d833e7a5786225bc2c540e21856316d551", roles: &["값", "최소", "최대"],
        pin_ids: &["d8a84cf2df650f570fef8b66a0c65925d02590aa860180e0ac38bcfeb112500d", "314e4958c90936b46a3f206dd3786eef5679c136a5d085312d9f4194bfb222c8", "6a795b9ee68a09508b23521dd8ce53c3b4635131635d6fb76ff35f4046ba6b32"], signature_params: &["수", "수", "수"],
        projected: J1BasicCallable { surface: "範囲に収める", original: "범위에맞추기", pins: &[("値", "값"), ("下限", "최소"), ("上限", "최대")], result: "수" },
    },
    // sin
    OrdinaryContract { definition: "31ad8ef27771db7746f40dc741342fcf6e79d501017b43e329f91f92e3c978f0", roles: &["수"],
        pin_ids: &["3f4d04d043413c61e12ada5ea9d3e0a8736b245d33dba21d35c9b7ff55855e6b"], signature_params: &["수"],
        projected: J1BasicCallable { surface: "sin", original: "사인", pins: &[("数", "수")], result: "수" },
    },
    // cos
    OrdinaryContract { definition: "371938d35a932943b7048409e51344ad81155b9b96f48e3d887c9297ae4aa605", roles: &["수"],
        pin_ids: &["5a37be11b0070d79c6e4dde5491d5a282981b4cb84d4e2d7fe67d5a5e908393d"], signature_params: &["수"],
        projected: J1BasicCallable { surface: "cos", original: "코사인", pins: &[("数", "수")], result: "수" },
    },
    // tan
    OrdinaryContract { definition: "198afcbf045f2b119b550c32a7a8278b5cc637f2cab0511204405209472ba9b9", roles: &["수"],
        pin_ids: &["cf2dee83334ec754325da7b1a7332a4efefc8cf2d9867250a70710469417433d"], signature_params: &["수"],
        projected: J1BasicCallable { surface: "tan", original: "탄젠트", pins: &[("数", "수")], result: "수" },
    },
    // asin
    OrdinaryContract { definition: "be0d6d3f23bbf2537fd155ab4f1efa5d0c94e9e0edf6a064c28dfd4f9368fb90", roles: &["수"],
        pin_ids: &["6787e2fcaad09648dde07f4a2384fceeb686315b1d73c51cf135288c2ff2e3da"], signature_params: &["수"],
        projected: J1BasicCallable { surface: "asin", original: "아크사인", pins: &[("数", "수")], result: "수" },
    },
    // acos
    OrdinaryContract { definition: "1a656e20d71ff0134aecf12582e60d33812306f8cd50488facf97b104cc36eaa", roles: &["수"],
        pin_ids: &["8c5b92bddf9bebde1067bc58ce1a4c962dcc448df6cbb5a9477f03c0cf9cf048"], signature_params: &["수"],
        projected: J1BasicCallable { surface: "acos", original: "아크코사인", pins: &[("数", "수")], result: "수" },
    },
    // atan
    OrdinaryContract { definition: "f69e824a17df549f64f2d51c845310e73d864b223de0b848a714a2ee905c7e8e", roles: &["수"],
        pin_ids: &["d6b09d4df0fbae15e3d534076472ae6a80eb8a90b51286de5c91f2967eac8052"], signature_params: &["수"],
        projected: J1BasicCallable { surface: "atan", original: "아크탄젠트", pins: &[("数", "수")], result: "수" },
    },
    // atan2
    OrdinaryContract { definition: "2f222646235556b58ff661eb0b148d356d9a1456c7f1c80b2fec21a47816f839", roles: &["세로", "가로"],
        pin_ids: &["6025c615e6b8a8083a7fca651788711d75e63b54808da5b78e05b26a8bb890f9", "5900204fb90109dbd0b0bae9bf414a40c1ca4b0943a0085d924a12114ae21f00"], signature_params: &["수", "수"],
        projected: J1BasicCallable { surface: "atan2", original: "방향각", pins: &[("縦", "세로"), ("横", "가로")], result: "수" },
    },
    // pow
    OrdinaryContract { definition: "489d5ef5f9c6e5d1b8907984352c6c49a4e06df97fd2c1f763e2be4d76e5ad4c", roles: &["밑", "지수"],
        pin_ids: &["91558f836f3271fd9bdf877bd7e06b3c0afc42acf02cee819e5e8bc23bffd6f7", "c56306ff57cdc25177ccdd9badda79a60d5a1911a44cd9ab64b057f4998225fb"], signature_params: &["수", "수"],
        projected: J1BasicCallable { surface: "べき乗", original: "거듭제곱", pins: &[("底", "밑"), ("指数", "지수")], result: "수" },
    },
    // number
    OrdinaryContract { definition: "9d0790cb571d71a71909710a5ed9dde7553a0b1a532226157b681cbf49f0bae9", roles: &["값"],
        pin_ids: &["385c655340212bd84d941f1896a09212bf325320646bb91dfd71c8b58b4e038e"], signature_params: &["값"],
        projected: J1BasicCallable { surface: "数", original: "수", pins: &[("値", "값")], result: "수" },
    },
    // integer
    OrdinaryContract { definition: "ab7e613b1e65d2fdee44b7515d0b2d4a438540229a8d033d9844dfe09279ef09", roles: &["값"],
        pin_ids: &["b6316a582e133378e152c538ad15e4681db77302303710bcd12729189d965b6a"], signature_params: &["값"],
        projected: J1BasicCallable { surface: "整数", original: "바른수", pins: &[("値", "값")], result: "바른수" },
    },
    // rational
    OrdinaryContract { definition: "3e5551b459d5d028fe64052fe788efa815204ef54275972077852d68a307d619", roles: &["분자", "분모"],
        pin_ids: &["9f71ee17c94365df57121fb7e7dc2eb4518da93a3625cbe062bb7023d336c50e", "43ab82f3af6c7bf7d607fff8b3edac7630ce08fa94b2637a8491c2fa1afd83b6"], signature_params: &["분자", "분모"],
        projected: J1BasicCallable { surface: "有理数", original: "나눔수", pins: &[("分子", "분자"), ("分母", "분모")], result: "나눔수" },
    },
];

pub(crate) fn contract(name: &str) -> Option<&'static OrdinaryContract> {
    CONTRACTS.iter().find(|row| row.projected.original == name)
}

impl OrdinaryContract {
    pub(crate) fn slot(&self, role: &str) -> Option<usize> {
        let pin = self.roles.iter().zip(self.pin_ids).find_map(|(name, id)| (*name == role).then_some(id))?;
        self.pin_ids.iter().position(|identity| identity == pin)
    }
}

pub(crate) fn valid() -> bool {
    static VALID: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALID.get_or_init(validate)
}

fn validate() -> bool {
    let valid_id = |id: &str| id.len() == 64 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && id.bytes().any(|b| b != b'0');
    let mut ids = HashSet::from([OWNER]);
    let mut names = HashSet::new();
    let signatures = super::minimal_stdlib_sigs();
    valid_id(OWNER) && VERSION == 1 && CONTRACTS.iter().all(|row| {
        let projected = &row.projected;
        valid_id(row.definition) && ids.insert(row.definition)
            && names.insert(projected.original)
            && row.pin_ids.len() == row.roles.len()
            && row.pin_ids.iter().all(|id| valid_id(id) && ids.insert(id))
            && row.roles.iter().copied().eq(projected.pins.iter().map(|(_, role)| *role))
            && signatures.iter().filter(|sig| sig.name == projected.original
                && sig.params == row.signature_params && sig.ret == projected.result).count() == 1
    })
}
