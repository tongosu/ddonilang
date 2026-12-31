//! Existing RD-072/073/082 applied Result owner; not a new generic syntax,
//! public identity encoding, Optional branch protocol, or persistence carrier.
use crate::ast::{Span,SumBranchPayload,TypeRef};

pub struct ResolvedAppliedSumOwner {
    pub type_ref:TypeRef,
    /// Compilation-local lookup projection, not a public TypeIdentity wire.
    pub key:String,
    pub branches:Vec<ResolvedSumBranch>,
}

#[derive(Clone)]
pub struct ResolvedSumBranch {
    pub name:String,
    pub payload:Vec<SumBranchPayload>,
}

/// RD-442's existing closed builtin schema. This is a compiler lookup result,
/// not a registered identity or authority; the caller resolves source-visible
/// user declarations before consulting the builtin owner.
pub const DATA_TEXT_FAILURE: &str = "자료글실패씨";

/// The declared pin shared by the applied 맺음 failure branch and its producers.
pub const RESULT_FAILURE_PIN: &str = "까닭";
pub const CSV_READ_RESULT: &str = "씨에스브이읽기씨";
pub const RNG_STATE: &str = "결정난수상태씨";
// NUL cannot be spelled as a source branch. State has no public constructor.
pub const RNG_STATE_INTERNAL_BRANCH: &str = "\0";
pub const RNG_RESULT: &str = "결정난수결과씨";
pub const RNG_FAILURE: &str = "결정난수실패씨";
pub const DATA_TEXT_FAILURE_BRANCHES: &[&str] = &[
    "중복키", "중복열", "씨불일치", "필수누락", "칸수불일치", "열이름불일치",
    "형식오류", "인용미종결", "범위초과", "지원하지않는씨",
];

/// A recovery pattern is local to a delivered cause. It is not a public
/// constructor or a saved nominal owner.
pub fn recovery_cause_branches() -> Vec<ResolvedSumBranch> {
    ["물림", "안됨"].into_iter().map(|name| ResolvedSumBranch {
        name: name.into(),
        payload: vec![SumBranchPayload {
            binder: "이유".into(), binder_span: Span { start: 0, end: 0 }, type_ref: TypeRef::Infer,
        }],
    }).collect()
}

pub fn resolve_named_builtin_sum_owner(name:&str)->Option<ResolvedAppliedSumOwner> {
    let pin = |binder: &str, kind| SumBranchPayload {
        binder: binder.into(), binder_span: Span { start: 0, end: 0 }, type_ref: kind,
    };
    let list = || TypeRef::Applied { name: "차림".into(), args: vec![TypeRef::Named("값".into())] };
    let branches = match name {
        "가리킴안됨" => ["끊김", "세대다름", "누리다름", "씨다름"].into_iter()
            .map(|name| ResolvedSumBranch { name: name.into(), payload: Vec::new() }).collect(),
        DATA_TEXT_FAILURE => DATA_TEXT_FAILURE_BRANCHES.iter()
            .map(|name| ResolvedSumBranch {
                name: (*name).into(), payload: vec![pin("위치", TypeRef::Named("값".into()))],
            }).collect(),
        CSV_READ_RESULT => vec![ResolvedSumBranch {
            name: "표".into(), payload: vec![pin("열들", list()), pin("행들", list())],
        }],
        // State has no source constructor or matchable representation.
        RNG_STATE => Vec::new(),
        RNG_RESULT => vec![ResolvedSumBranch {
            name: "표본".into(), payload: vec![
                pin("값", TypeRef::Named("값".into())), pin("난수", TypeRef::Named(RNG_STATE.into())),
            ],
        }],
        RNG_FAILURE => vec![ResolvedSumBranch {
            name: "실패".into(), payload: vec![pin("코드", TypeRef::Named("글".into()))],
        }],
        _ => return None,
    };
    Some(ResolvedAppliedSumOwner { type_ref: TypeRef::Named(name.into()), key: name.into(), branches })
}

/// Borrow the actually declared arguments without recursively cloning them.
/// None is the same existing default error type (글), not a free type slot.
pub fn resolve_result_type_arguments<'a>(name:&str,args:&'a [TypeRef])->Result<(&'a TypeRef,Option<&'a TypeRef>),String> {
    if name!="맺음" {
        return Err(format!("E_SUM_OWNER_UNSUPPORTED: `{name}`의 적용 고름씨 소유자 결속이 없습니다"));
    }
    match args {
        [value]=>Ok((value,None)),
        [value,error]=>Ok((value,Some(error))),
        _=>Err("E_SUM_OWNER_TYPE_ARGUMENTS: 맺음에는 된씨와 안된씨가 필요합니다".into()),
    }
}

pub fn resolve_applied_sum_owner(kind:&TypeRef,span:Span)->Result<ResolvedAppliedSumOwner,String> {
    let TypeRef::Applied{name,args}=kind else {return Err("E_SUM_OWNER_UNKNOWN: 적용 고름씨가 필요합니다".into())};
    let (value,error)=resolve_result_type_arguments(name,args)?;
    let args=vec![value.clone(),error.cloned().unwrap_or_else(||TypeRef::Named("글".into()))];
    let branches=vec![
        ResolvedSumBranch{name:"잘됨".into(),payload:vec![SumBranchPayload{binder:"값".into(),binder_span:span,type_ref:args[0].clone()}]},
        ResolvedSumBranch{name:"안됨".into(),payload:vec![SumBranchPayload{binder:RESULT_FAILURE_PIN.into(),binder_span:span,type_ref:args[1].clone()}]},
    ];
    let type_ref=TypeRef::Applied{name:"맺음".into(),args};
    let key=crate::runtime::format_type_ref(&type_ref);
    Ok(ResolvedAppliedSumOwner{type_ref,key,branches})
}
