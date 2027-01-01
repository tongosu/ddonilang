//! Compilation-local source-owned function-call bindings. Not a public
//! FunctionArtifact/EffectAtom registry, Native grant or serialization format.
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};
use ddonirang_lang::{CanonProgram,Expr,ExprKind,NodeId,SeedDef,TopLevelItem,TypeRef};

#[derive(Clone,Debug)]
pub(crate) struct SourceCall {
    call:NodeId,
    definition:Arc<SeedDef>,
    authored_pins:Vec<NodeId>,
    argument_nodes:Vec<(NodeId,NodeId)>,
    parameter_order:Vec<usize>,
    evaluation_order:Vec<usize>,
}
/// A function value belongs to the run that made it; world state does not keep it.
pub(crate) fn world_store_message(name:Option<&str>)->String{
    let place=name.map(|name|format!("'{name}'에는 ")).unwrap_or_default();
    format!("E_FUNCTION_WORLD_STORE: 세계에는 함수값을 담을 수 없습니다. {place}셈한 결과를 담고, 함수값은 쓰는 자리에서 `셈법:바른수 --> 바른수 := …`처럼 만드세요")
}

/// Builtins whose answer depends on their arguments alone. A function value may
/// call them: they read no world, input, random or outside state. A builtin
/// that is not listed here is never guessed to be pure from its spelling.
const PURE_BUILTINS:&[&str]=&[
    // 수
    "절댓값","제곱","거듭제곱","제곱근","최댓값","최솟값","범위에맞추기","사인","코사인","탄젠트","아크사인","아크코사인","아크탄젠트","방향각",
    "바닥","천장","올림","내림","반올림","수","셈수","바른수","나눔수","곱수","그리고","또는","아님","아니다",
    // 글과 바이트
    "글로","숫자로","길이","글자수","코드점수","코드점들","글자뽑기","글바꾸기","글바꾸기!","다듬기","대문자로바꾸기","소문자로바꾸기","자르기","붙이기","이어붙이기",
    "되풀이하기","채우기","시작하나","끝나나","포함하나","들어있나","찾아보기","찾기","토막내기","뒤집기","UTF8바이트열로","UTF8NFC글로",
    "정규맞추기","정규찾기","정규캡처하기","정규이름캡처하기","정규바꾸기","정규나누기",
    "제이슨.읽기","제이슨.쓰기","씨에스브이.읽기","씨에스브이.쓰기",
    // 통계
    "합계","평균","백분위수","분위수","표본분산","표준편차","상관계수","표준편차셈수","상관계수셈수","짝자료통계","짝자료통계셈수","지니",
    // 모아 담은 값
    "차림","목록","모음","짝맞춤","범위","첫번째","마지막","추가","제거","펼치기","차림.값","차림.바꾼값","표준.범위","묶음값","키목록","값목록","쌍목록",
    "짝맞춤.값","짝맞춤.바꾼값","짝맞춤.필수값","있는가","없는가","텐서.형상","텐서.자료","텐서.배치","텐서.값","텐서.바꾼값",
    "흐름.만들기","흐름.밀어넣기","흐름.차림","흐름.최근값","흐름.길이","흐름.용량","흐름.비우기","흐름.잘라보기",
    // 받은 셈씨는 저마다의 봉인된 그래프로 돈다.
    "바꾸기","변환","거르기","정렬","합치기","각각돌며",
    // 수식과 수치
    "풀기","정리하기","전개하기","인수분해하기","미분하기","적분하기","동치인가","잇기","증명하기","방정식풀기","다항식.풀기","선형부등식.풀기","수치해.이분법",
    "적분.오일러","적분.반암시적오일러","적분.속도베를레","적분.사다리꼴","미분.중앙차분","보간.선형","보간.계단","필터.이동평균","필터.지수평활",
    "물리1d.위치갱신","물리1d.속도갱신","물리1d.탄성충돌1d",
    "이음관계.관계목록","이음관계.정규화","이음관계.방정식목록","이음관계.방정식화","이음관계.값관계목록","이음관계.값주입","이음관계.풀기","이음관계.풀이값목록","이음관계.풀이원복",
    "이음관계.범위위반목록","이음관계.범위검사","이음관계.풀고범위위반목록","이음관계.풀고범위검사","이음관계.풀고범위행목록","이음관계.풀고범위보고서","이음관계.보고서문자표",
    "이음관계.풀고범위문자표","이음관계.풀고범위케이스","이음관계.풀고범위스위트","이음관계.풀고범위스위트문자표","이음관계.풀고범위스위트상세문자표","이음관계.풀고범위실행상세문자표",
    "이음관계.풀고범위스위트요약","이음관계.풀고범위실행요약","이음관계.풀고범위스위트판정","이음관계.풀고범위실행판정",
    // 난수의 상태를 값으로 받아 값으로 돌려준다.
    "결정난수.만들기","결정난수.범위정수","결정난수.참거짓","결정난수.하나뽑기","결정난수.섞기","결정난수.눈금값",
    "무작위가방.만들기","무작위가방.꺼내기","무작위가방.미리보기","무작위가방.남은것","무작위가방.비었나",
    // 보일 것을 값으로 짓는다.
    "표준장면.선분","표준장면.원","표준장면.다각형","표준장면.글","표준장면.평면","표준장면.면","표준장면.카메라","표준장면.입체","표준보기.장면","표준보기.결과표",
    "표준보개.으뜸","표준보개.짜임","표준보개.겹","표준보개.곁","표준보개.돋","표준시간.공통","표준시간.고정마디","표준시간.상대마디",
    // 격자
    "격자.만들기","격자.너비","격자.높이","격자.값","격자.바꾼값","격자.안인가","격자.막혔나","격자.길찾기","격자줄.찬줄목록","격자줄.지우기",
    "블록조각.만들기","블록조각.칸목록","블록조각.이동","블록조각.회전","블록조각.충돌?","블록조각.고정","테트로미노.이름목록","테트로미노.만들기","테트로미노.목록",
    "낙하조각.만들기","낙하조각.조각","낙하조각.위치","낙하조각.배치","낙하조각.이동","낙하조각.회전",
    "격자게임.스폰","격자게임.놓을수있나","격자게임.중력틱","격자게임.고정","격자게임.다음조각","격자게임.회전시도",
    "격자게임상태.초기화","격자게임상태.만들기","격자게임상태.상태","격자게임상태.틱","격자게임상태.상태인가","격자게임상태.바꾸기","격자게임상태.멈춤","격자게임상태.재개",
    "격자게임홀드.초기화","격자게임홀드.칸","격자게임홀드.썼나","격자게임홀드.교체","격자게임홀드.초기화턴",
    "격자게임점수.초기화","격자게임점수.더하기","격자게임점수.점수","격자게임점수.줄수","격자게임점수.레벨",
    "격자게임세션.만들기","격자게임세션.격자","격자게임세션.가방","격자게임세션.상태","격자게임세션.점수","격자게임세션.낙하조각","격자게임세션.바꾸기",
    "격자게임보기.칸목록","격자게임보기.문자판","격자게임보기.상태요약","격자게임보기.유령조각","격자게임보기.유령보개목록","격자게임보기.보개목록","격자게임보기.보개크기",
];
/// Every other registered builtin, with what its answer depends on.
const EFFECT_BUILTINS:&[(&str,&[&str])]=&[
    ("뽑을 때마다 답이 달라집니다. 먼저 뽑아 차림에 담고 그 차림을 넘기거나, 되풀이로 푸세요",
        &["무작위","무작위정수","무작위선택","주사위씨.만들기","주사위씨.뽑기","주사위씨.골라뽑기","주사위씨.실수뽑기"]),
    ("누르는 키와 입력을 읽습니다. 입력을 먼저 이름에 담아 쓰세요",
        &["입력키","입력키?","입력키!","눌렸나","막눌렸나","입력사상.만들기","입력사상.방향","입력사상.동작","입력사상.알림결속","입력사상.사건들","누른키들","격자게임.입력적용","격자게임.한틱"]),
    ("작품의 자료를 엽니다. 자료를 먼저 이름에 담아 쓰세요",
        &["자원","자료.열기","표준장면.그림","원문고정본.현재","원문고정본.바이트들","원문고정본.바이트길이","원문고정본.바이트","원문고정본.바이트범위"]),
    ("보여 준 기록을 읽습니다. 셈씨 밖에서 만드세요",
        &["표준보기.막대","표준보기.시간선","표준보기.좌표선","표준보기.흩어진점"]),
    ("작품의 흐름이나 상태를 바꿉니다. 셈씨 밖에서 부르세요",
        &["시작하기","넘어가기","불러오기","처음으로","지금상태","다음으로","살피기","조작단계"]),
    ("작품 바깥과 주고받습니다. 받은 값을 먼저 이름에 담아 쓰세요",
        &["열림.난수","열림.난수.뽑기","열림.난수.하나","열림.네트워크.요청","열림.시각.지금","열림.파일.읽기","열림.풀이.확인","열림.호스트FFI.호출","열림.GPU.실행"]),
    ("아직 함수값 안에서 돌지 않습니다. 되풀이로 푸세요",&["해찾기","반례찾기"]),
];
fn effect_reason(func:&str)->Option<&'static str>{
    use ddonirang_lang::stdlib::canonicalize_stdlib_alias as canonical;
    EFFECT_BUILTINS.iter().find(|(_,names)|names.iter().any(|name|canonical(name)==canonical(func))).map(|(reason,_)|*reason)
}
fn is_pure_builtin(func:&str)->bool{
    use ddonirang_lang::{ast,stdlib::canonicalize_stdlib_alias as canonical};
    if matches!(func,ast::BINARY64_CONVERSION_FORM|ast::RATIONAL_CONVERSION_FORM|ast::INTEGER_CONVERSION_FORM|ast::EXACT_SQRT_FORM|ast::PROGRESSION_RANGE_FORM){return true;}
    static NAMES:std::sync::OnceLock<BTreeSet<&'static str>>=std::sync::OnceLock::new();
    NAMES.get_or_init(||PURE_BUILTINS.iter().map(|name|canonical(name)).collect()).contains(canonical(func))
}
/// A step of a body which only makes a value from its parts. It is kept in the
/// same inventory as calls, so a proof caller still has to refuse it.
pub(crate) fn is_value_step(expr:&Expr)->bool{
    matches!(&expr.kind,ExprKind::TemplateRender{..}|ExprKind::FormulaEval{..}|ExprKind::Template(_)|ExprKind::Formula(_)
        |ExprKind::Pipe{..}|ExprKind::FlowValue|ExprKind::Nuance{..}|ExprKind::SumBranchValue{..}
        |ExprKind::ProductConstruction{category:None|Some(ddonirang_lang::SchemaCategory::NominalValue),..})
}
/// A call which no authored definition or held value answers. A builtin with an
/// effect gives the reason why a function value cannot call it.
pub(crate) fn builtin_call(program:&CanonProgram,expr:&Expr,shadowed:impl Fn(&str)->bool)->Option<Result<(),String>>{
    if program.source_epoch!=ddonirang_lang::SourceEpoch::V25{return None;}
    if is_value_step(expr){return Some(Ok(()));}
    let ExprKind::Call{func,..}=&expr.kind else{return None};
    let answer=if is_pure_builtin(func){Ok(())}else{
        Err(format!("E_FUNCTION_BODY_EFFECT: 함수 자리에 넘기는 셈씨 안에서는 '{func}' 셈을 쓸 수 없습니다. {}",effect_reason(func)?))
    };
    let builtin=!shadowed(func)
        && ![&program.origin.authored_call_candidates,&program.origin.registered_call_candidates].iter()
            .any(|calls|calls.get(&expr.id).is_some_and(|candidates|!candidates.is_empty()))
        && !program.items.iter().any(|TopLevelItem::SeedDef(seed)|seed.callable_surface_names().iter().any(|name|name==func));
    builtin.then_some(answer)
}

/// A text is a value, not a definition: it is never looked up as a callable.
pub(crate) fn function_name_text_message(name:&str)->String{
    let name=name.trim_start_matches('#');
    if is_pure_builtin(name){
        return format!("함수 자리에는 글이 아니라 셈씨를 넘깁니다. '{name}'{particle} 부르는 셈씨를 만들어 그 이름을 따옴표 없이 쓰세요",
            particle = ddonirang_lang::name_particle(&name, "을"));
    }
    format!("함수 자리에는 글이 아니라 셈씨를 넘깁니다. 셈씨 이름을 따옴표 없이 쓰세요: {name}")
}

/// The name belongs to an action, which has no value to hand over.
fn action_name_message(name:&str)->String{
    format!("함수 자리에는 셈씨를 넘깁니다. 움직씨는 넘길 수 없습니다: {name}")
}

/// The function argument of a builtin which applies one, when it is written as
/// the bare name of an authored definition (RD-085). The definition supplies
/// its own function type; the common expected-function check then seals it.
/// `shadowed` answers for ordinary values, which always win over a definition.
pub(crate) fn named_builtin_function(program:&CanonProgram,expr:&Expr,shadowed:impl Fn(&str)->bool)->Result<Option<(usize,TypeRef)>,String>{
    use ddonirang_lang::{SeedKind,stdlib::builtin_registry as builtin};
    if program.source_epoch!=ddonirang_lang::SourceEpoch::V25{return Ok(None);}
    let ExprKind::Call{func,args}=&expr.kind else{return Ok(None)};
    let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
    let count=match canonical{
        builtin::바꾸기|builtin::변환|builtin::정렬|builtin::거르기|builtin::각각돌며=>2,
        builtin::합치기=>3,_=>return Ok(None),
    };
    if args.len()!=count||shadowed(func)||shadowed(canonical)
        ||[&program.origin.authored_call_candidates,&program.origin.registered_call_candidates].iter()
            .any(|calls|calls.get(&expr.id).is_some_and(|candidates|!candidates.is_empty()))
        ||program.items.iter().any(|TopLevelItem::SeedDef(seed)|seed.canonical_name==*func||seed.canonical_name==canonical){return Ok(None);}
    let transform = program.origin.vc17_named_calls.get(&expr.id)
        == Some(&ddonirang_lang::stdlib::vc17::Definition::CollectionTransform);
    let named = args.iter().position(|arg| matches!(arg.resolved_pin.as_deref(), Some("함수" | "기준"))
        || (transform && arg.resolved_pin.as_deref() == Some("바꿀셈씨")));
    let slot=match named{
        Some(slot)=>slot,
        None if args.iter().all(|arg|arg.resolved_pin.is_none())=>count-1,
        None=>return Ok(None),
    };
    if let ExprKind::Literal(ddonirang_lang::Literal::String(name)|ddonirang_lang::Literal::Atom(name))=&args[slot].expr.kind{
        // Dropping the quotes would only move the refusal.
        let mut named=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed).filter(|seed|seed.canonical_name==*name).peekable();
        if named.peek().is_some() && named.all(|seed|matches!(seed.seed_kind,SeedKind::Umjikssi)){return Err(action_name_message(name));}
        return Err(function_name_text_message(name));
    }
    let ExprKind::Var(name)=&args[slot].expr.kind else{return Ok(None)};
    if shadowed(name){return Ok(None);}
    let mut found=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed).filter(|seed|seed.canonical_name==*name);
    let Some(seed)=found.next()else{return Ok(None)};
    if found.next().is_some(){return Err(format!("함수 자리의 '{name}'이라는 셈씨가 여럿이라 하나로 정할 수 없습니다"));}
    match seed.seed_kind{
        SeedKind::Semssi|SeedKind::ValueFunc=>{},
        SeedKind::Umjikssi=>return Err(action_name_message(name)),
        _=>return Ok(None),
    }
    let Some(result)=&seed.result_type else{return Ok(None)};
    Ok(Some((slot,TypeRef::Function{params:seed.params.iter().map(|pin|pin.type_ref.clone()).collect(),result:Box::new(result.clone())})))
}
/// `작은순` or `큰순` as written in the `기준` place of `정렬`: the place, and
/// whether the larger number comes first. Nothing is asked about other owners.
pub(crate) fn written_sort_order(func:&str,args:&[ddonirang_lang::ast::ArgBinding])->Option<(usize,bool)>{
    use ddonirang_lang::stdlib::{builtin_registry as builtin,canonicalize_stdlib_alias};
    if canonicalize_stdlib_alias(func)!=builtin::정렬||args.len()!=2{return None;}
    let slot=match args.iter().position(|arg|arg.resolved_pin.as_deref()==Some("기준")){
        Some(slot)=>slot,
        None if args.iter().all(|arg|arg.resolved_pin.is_none())=>1,
        None=>return None,
    };
    let ExprKind::Var(name)=&args[slot].expr.kind else{return None};
    match name.as_str(){"작은순"=>Some((slot,false)),"큰순"=>Some((slot,true)),_=>None}
}
/// The same, when `정렬` is the builtin and the name is nobody else's: a value or
/// a definition of that name wins.
pub(crate) fn sort_number_order(program:&CanonProgram,expr:&Expr,shadowed:impl Fn(&str)->bool)->Option<(usize,bool)>{
    use ddonirang_lang::stdlib::builtin_registry as builtin;
    if program.source_epoch!=ddonirang_lang::SourceEpoch::V25{return None;}
    let ExprKind::Call{func,args}=&expr.kind else{return None};
    let (slot,larger_first)=written_sort_order(func,args)?;
    let ExprKind::Var(name)=&args[slot].expr.kind else{return None};
    if shadowed(func)||shadowed(builtin::정렬){return None;}
    let authored=[&program.origin.authored_call_candidates,&program.origin.registered_call_candidates].iter()
        .any(|calls|calls.get(&expr.id).is_some_and(|candidates|!candidates.is_empty()))
        ||program.items.iter().any(|TopLevelItem::SeedDef(seed)|[func.as_str(),builtin::정렬,name.as_str()].contains(&seed.canonical_name.as_str()));
    (!shadowed(name)&&!authored).then_some((slot,larger_first))
}
impl SourceCall {
    /// The source callable is selected independently of an expected callback.
    /// Only a unique, unshadowed actual declaration can supply these pins.
    pub(crate) fn expected_arguments(program:&CanonProgram,expr:&Expr,shadowed:bool)->Result<Option<Self>,String>{
        if shadowed||program.source_epoch!=ddonirang_lang::SourceEpoch::V25{return Ok(None);}
        let ExprKind::Call{func,..}=&expr.kind else{return Ok(None)};
        use ddonirang_lang::ordinary_callable::{resolve_scalar_math_callable,ScalarMathCallableOwner};
        let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
        let declared=matches!(resolve_scalar_math_callable(program,func),Some(ScalarMathCallableOwner::Declared(_)));
        if !declared && !crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_none()){return Ok(None);}
        let mut candidates=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed)
            .filter(|seed|seed.callable_surface_names().iter().any(|name|name==func));
        let Some(seed)=candidates.next()else{return Ok(None)};
        if candidates.next().is_some()||!seed.type_params.is_empty()
            ||!seed.params.iter().any(|pin|matches!(pin.type_ref,TypeRef::Function{..})){return Ok(None);}
        Self::bind(program,expr,seed.id).map(Some)
    }

    /// Select only when independent source input types prove one admitted
    /// candidate and exclude all others. Missing evidence stays unresolved.
    pub(crate) fn resolve_typed_overload(
        program: &CanonProgram, expr: &Expr, actuals: &[Option<TypeRef>], shadowed: bool,
    ) -> Option<Self> {
        use ddonirang_lang::ordinary_callable::{is_v1_ordinary_callable, OrdinaryInputDomains};
        if shadowed || program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return None; }
        let ExprKind::Call { func, args } = &expr.kind else { return None; };
        if args.len() != actuals.len() { return None; }
        let source_owners = program.origin.authored_call_candidates.get(&expr.id)?;
        let family = program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
            .filter(|seed| is_v1_ordinary_callable(seed) && seed.callable_surface_names().iter().any(|surface| surface == func))
            .collect::<Vec<_>>();
        if family.len() < 2 { return None; }
        let mut selected = None;
        let domains = OrdinaryInputDomains::new(program);
        for seed in family.into_iter().filter(|seed| source_owners.contains(&seed.id)) {
            let Ok(binding) = Self::bind(program, expr, seed.id) else { continue; };
            let Ok(expected) = binding.authored_types() else { return None; };
            if expected.iter().zip(actuals).any(|(pin, actual)| actual.as_ref()
                .is_some_and(|actual| domains.disjoint(pin, actual))) { continue; }
            if selected.is_some() || !expected.iter().zip(actuals).all(|(pin, actual)| actual.as_ref()
                .is_some_and(|actual| domains.same(pin, actual))) { return None; }
            selected = Some(binding);
        }
        selected
    }
    /// Select the actual parsed owner once; spelling is not used at execution.
    pub(crate) fn bind(program:&CanonProgram,expr:&Expr,definition:NodeId)->Result<Self,String>{
        let ExprKind::Call{args,func}=&expr.kind else{return Err("E_FUNCTION_CALL_SOURCE: 실제 호출 노드가 필요합니다".into())};
        let mut found=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed).filter(|seed|seed.id==definition);
        let seed=found.next().ok_or("E_FUNCTION_CALL_OWNER: 실제 정의 owner가 없습니다")?;
        if found.next().is_some()||!seed.callable_surface_names().iter().any(|surface|surface==func){return Err("E_FUNCTION_CALL_OWNER: 정의 소유와 호출 표면이 다릅니다".into());}
        for candidates in [program.origin.authored_call_candidates.get(&expr.id),program.origin.registered_call_candidates.get(&expr.id)].into_iter().flatten(){
            if !candidates.contains(&seed.id){return Err("E_FUNCTION_CALL_OWNER: 원문 해소의 실제 정의와 다릅니다".into());}
        }
        let mut supplied=BTreeMap::new();let mut authored_pins=Vec::with_capacity(args.len());
        for (ordinal,arg) in args.iter().enumerate(){
            let pin=if let Some(name)=&arg.resolved_pin{seed.params.iter().find(|pin|&pin.pin_name==name)}
                else if arg.josa.is_none(){seed.params.get(ordinal)}else{None}
                .ok_or("E_FUNCTION_CALL_PIN_OWNER: 실제 받는자리의 유일 해소가 필요합니다")?;
            if supplied.insert(pin.id,ordinal).is_some(){return Err("E_FUNCTION_CALL_PIN_DUPLICATE: 같은 받는자리에 인자가 겹칩니다".into());}
            authored_pins.push(pin.id);
        }
        let parameter_order=seed.params.iter().map(|pin|supplied.get(&pin.id).copied()
            .ok_or_else(||"E_FUNCTION_CALL_REQUIRED_PIN: 해소된 실제 인자가 부족합니다".to_string())).collect::<Result<Vec<_>,_>>()?;
        if supplied.len()!=seed.params.len(){return Err("E_FUNCTION_CALL_PIN_OWNER: 다른 정의의 받는자리입니다".into());}
        Ok(Self{call:expr.id,definition:Arc::new(seed.clone()),authored_pins,argument_nodes:args.iter().map(|a|(a.id,a.expr.id)).collect(),parameter_order,evaluation_order:program.origin.argument_evaluation_order(expr.id,args)?})
    }
    pub(crate) fn same_binding(&self,other:&Self)->bool{self.call==other.call&&self.definition.id==other.definition.id&&self.authored_pins==other.authored_pins&&self.argument_nodes==other.argument_nodes&&self.parameter_order==other.parameter_order&&self.evaluation_order==other.evaluation_order}
    pub(crate) fn call(&self)->NodeId{self.call}
    pub(crate) fn definition(&self)->&SeedDef{&self.definition}
    pub(crate) fn authored_types(&self)->Result<Vec<&TypeRef>,String>{self.authored_pins.iter().map(|id|
        self.definition.params.iter().find(|pin|pin.id==*id).map(|pin|&pin.type_ref)
            .ok_or_else(||"E_FUNCTION_CALL_PIN_OWNER: 봉인한 받는자리가 정의에 없습니다".into())).collect()}
    pub(crate) fn parameter_order(&self)->&[usize]{&self.parameter_order}
    pub(crate) fn evaluation_order(&self)->&[usize]{&self.evaluation_order}
    pub(crate) fn verify(&self,expr:&Expr)->Result<(),String>{
        let ExprKind::Call{args,..}=&expr.kind else{return Err("E_FUNCTION_CALL_SOURCE: 실제 호출 노드가 다릅니다".into())};
        if expr.id!=self.call||args.iter().map(|a|(a.id,a.expr.id)).collect::<Vec<_>>()!=self.argument_nodes||args.len()!=self.authored_pins.len()||self.parameter_order.iter().copied().collect::<BTreeSet<_>>().len()!=args.len()||self.evaluation_order.iter().copied().collect::<BTreeSet<_>>().len()!=args.len()||self.evaluation_order.iter().any(|index|*index>=args.len()){
            return Err("E_FUNCTION_CALL_SOURCE: 봉인한 호출·받는자리 수가 다릅니다".into());
        }Ok(())
    }
}

/// The actual typed anonymous source root, before runtime values exist.
#[derive(Clone,Debug)]
pub(crate) struct FunctionRoot {
    pub body:Expr,
    pub parameter_names:Vec<String>,
    pub function_type:TypeRef,
}
#[derive(Clone,Debug,Default)]
pub(crate) struct FunctionGraphs(BTreeMap<NodeId,Arc<CheckedGraph>>);
#[derive(Clone,Debug)]
pub(crate) struct SourceCaptureBinding {pub scope:NodeId,pub declaration:NodeId,pub name:String,pub kind:TypeRef}
#[derive(Clone,Debug)]
pub(crate) struct CheckedGraph {
    root:NodeId,
    calls:BTreeMap<NodeId,SourceCall>,
    builtins:BTreeSet<NodeId>,
    globals:BTreeMap<NodeId,SourceCaptureBinding>,
    callee_globals:BTreeMap<NodeId,Vec<SourceCaptureBinding>>,
}
impl FunctionGraphs {
    pub(crate) fn get(&self,root:NodeId)->Option<Arc<CheckedGraph>>{self.0.get(&root).cloned()}
    pub(crate) fn source_capture_owners(&self)->BTreeSet<NodeId>{self.0.values().flat_map(|graph|graph.globals.keys().copied()).collect()}
    fn seed_edges(seed:&SeedDef,plan:&crate::numeric_constraint_plan::NumericConstraintPlan)->Result<(BTreeSet<NodeId>,Vec<SourceCaptureBinding>),String>{
        // Empty effects are proved from actual closed source bodies. Neither
        // builtin spelling nor a work-cost row issues an EffectAtomRef.
        if !matches!(seed.seed_kind,ddonirang_lang::SeedKind::Semssi|ddonirang_lang::SeedKind::ValueFunc)
            || !seed.type_params.is_empty() || seed.proof_header.is_some()
            || !seed.modifiers.is_empty() || seed.result_type.is_none()
            || seed.params.iter().any(|pin|matches!(pin.type_ref,TypeRef::Infer)||pin.optional||pin.default_value.is_some()){
            return Err("E_FUNCTION_BODY_EFFECT: 실제 순수 원문 정의의 완결된 입력·결과·효과 공급이 필요합니다".into());
        }
        let body=seed.body.as_ref().ok_or("E_FUNCTION_CALL_GRAPH_UNSUPPORTED: 호출할 실제 원문 본문이 없습니다")?;
        let mut bound:std::collections::HashSet<_>=seed.params.iter().map(|p|p.pin_name.clone()).collect();
        bound.insert(seed.canonical_name.clone());
        let (free,edges)=crate::source_analysis::function_statement_capture_sites(&body.stmts,&bound)?;
        let mut captures=BTreeMap::new();
        for (site,name) in free{
            if plan.sort_order_names.contains(&site){continue;}
            let (scope,declaration)=plan.source_capture_reads.get(&site).copied().flatten()
                .ok_or("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 넘긴 셈씨가 바깥에서 어느 이름을 읽어야 할지 정할 수 없습니다. 필요한 값을 셈씨 안에서 정해 주세요.")?;
            let binding=plan.source_capture_bindings.get(&declaration).filter(|binding|binding.scope==scope&&binding.name==name)
                .ok_or("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 넘긴 셈씨가 바깥에서 읽을 값을 정할 수 없습니다. 셈씨 안에서 값을 정하거나 필요한 값을 받는 자리에 넣어 주세요.")?;
            captures.insert(declaration,binding.clone());
        }
        Ok((edges,captures.into_values().collect()))
    }
    fn located(error:String,span:ddonirang_lang::Span)->String{format!("{error}; 원문 {}..{}",span.start,span.end)}
    fn call_error(program:&CanonProgram,id:NodeId,error:String)->String{
        program.origin.node_spans.get(&id).copied().map_or(error.clone(),|span|Self::located(error,span))
    }
    fn close(program:&CanonProgram,root:NodeId,mut pending:BTreeSet<NodeId>,initial:Option<(NodeId,Vec<SourceCaptureBinding>)>,plan:&crate::numeric_constraint_plan::NumericConstraintPlan,
        proof_termination: Option<&[ddonirang_lang::StructuralRecursionEvidence]>,
    )->Result<Arc<CheckedGraph>,String>{
        let mut calls=BTreeMap::new();let mut visited=BTreeSet::new();let mut builtins=BTreeSet::new();
        let mut globals=BTreeMap::new();let mut callee_globals=BTreeMap::new();
        if let Some((owner,bindings))=initial{
            for binding in &bindings{globals.insert(binding.declaration,binding.clone());}
            callee_globals.insert(owner,bindings);visited.insert(owner);
        }
        while let Some(call)=pending.pop_first(){
            // A held function value carries the graph it was sealed with.
            if proof_termination.is_none()&&plan.value_applications.contains_key(&call){continue;}
            if proof_termination.is_none()&&!plan.source_calls.contains_key(&call)&&plan.pure_builtin_calls.contains(&call){builtins.insert(call);continue;}
            if let Some(reason)=plan.source_call_rejections.get(&call){return Err(Self::call_error(program,call,reason.clone()));}
            if let Some(reason)=plan.effect_builtin_calls.get(&call).filter(|_|!plan.source_calls.contains_key(&call)){return Err(Self::call_error(program,call,reason.clone()));}
            let target=plan.source_calls.get(&call).ok_or_else(||
                Self::call_error(program,call,"E_FUNCTION_CALL_GRAPH_UNSUPPORTED: 실제 정의·받는자리·효과가 해소된 원문 호출 공급이 필요합니다".to_string()))?;
            if let Some(evidence) = proof_termination {
                require_kernel_recursion_lowering(evidence, target.definition().id)?;
            }
            calls.insert(call,target.clone());
            if visited.insert(target.definition().id){
                let (edges,bindings)=Self::seed_edges(target.definition(),plan).map_err(|e|Self::located(e,target.definition().span))?;
                for binding in &bindings{globals.insert(binding.declaration,binding.clone());}
                callee_globals.insert(target.definition().id,bindings);
                pending.extend(edges.into_iter().filter(|edge|!calls.contains_key(edge)));
            }
        }
        Ok(Arc::new(CheckedGraph{root,calls,builtins,globals,callee_globals}))
    }
    pub(crate) fn closed_source_definitions(
        program: &CanonProgram,
        seed: &SeedDef,
        plan: &crate::numeric_constraint_plan::NumericConstraintPlan,
    ) -> Result<BTreeSet<NodeId>, String> {
        let checked = ddonirang_lang::checked_structural_recursion(program)
            .map_err(|error| Self::located(error.message, error.span))?;
        require_kernel_recursion_lowering(&checked, seed.id)?;
        let (edges, captures) = Self::seed_edges(seed, plan)?;
        let graph = Self::close(program, seed.id, edges, Some((seed.id, captures)), plan, Some(&checked))?;
        if !graph.globals.is_empty() {
            return Err("E_ASSERTION_CALL_CAPTURE: 세움에 연결할 함수는 바깥 값을 갈무리할 수 없습니다".to_owned());
        }
        let definitions: BTreeMap<_, _> = program.items.iter()
            .map(|TopLevelItem::SeedDef(definition)| (definition.id, definition))
            .filter(|(id, _)| graph.callee_globals.contains_key(id))
            .collect();
        let mut termination_edges = BTreeMap::new();
        for (&id, definition) in &definitions {
            let (calls, _) = Self::seed_edges(definition, plan)?;
            let targets = calls.into_iter().map(|call| {
                graph.calls.get(&call).map(|binding| binding.definition().id).ok_or_else(|| {
                    Self::call_error(program, call, "E_PROOF_CALL_BINDING: 검사한 호출의 정의 결속이 없습니다".into())
                })
            }).collect::<Result<BTreeSet<_>, _>>()?;
            termination_edges.insert(id, targets);
        }
        if has_recursive_source_calls(&termination_edges) {
            return Err(Self::located(
                "E_PROOF_CALL_TERMINATION: 세움과 정적 조건에는 유한 호출 한도만으로 재귀 종료를 보장할 수 없습니다".into(),
                seed.span,
            ));
        }
        Ok(definitions.keys().copied().collect())
    }

    pub(crate) fn compile(program:&CanonProgram,plan:&crate::numeric_constraint_plan::NumericConstraintPlan)->Result<Self,String>{
        let mut graphs=BTreeMap::new();
        for (id,root) in &plan.function_roots {
            if root.body.id!=*id || !matches!(root.function_type,TypeRef::Function{..}) {
                return Err("E_FUNCTION_CALL_SOURCE: 함수 본문·기대 함수씨가 다릅니다".into());
            }
            let bound=root.parameter_names.iter().cloned().collect();
            let (_,pending)=crate::source_analysis::function_expression_inventory(&root.body,&bound).map_err(|e|Self::located(e,root.body.span))?;
            graphs.insert(*id,Self::close(program,*id,pending,None,plan,None)?);
        }
        for (id,seed) in &plan.named_function_roots{
            if seed.id!=*id{return Err("E_FUNCTION_CALL_OWNER: 함수 원문 정의가 다릅니다".into());}
            let (edges,bindings)=Self::seed_edges(seed,plan).map_err(|e|Self::located(e,seed.span))?;
            graphs.insert(*id,Self::close(program,*id,edges,Some((*id,bindings)),plan,None)?);
        }
        Ok(Self(graphs))
    }
}
impl CheckedGraph {
    pub(crate) fn root(&self)->NodeId{self.root}
    pub(crate) fn globals(&self)->impl Iterator<Item=&SourceCaptureBinding>{self.globals.values()}
    pub(crate) fn callee_globals(&self,definition:NodeId)->Option<&[SourceCaptureBinding]>{self.callee_globals.get(&definition).map(Vec::as_slice)}
    pub(crate) fn call(&self,id:NodeId)->Option<SourceCall>{self.calls.get(&id).cloned()}
    pub(crate) fn is_builtin(&self,id:NodeId)->bool{self.builtins.contains(&id)}
}

fn require_kernel_recursion_lowering(
    evidence: &[ddonirang_lang::StructuralRecursionEvidence], definition: NodeId,
) -> Result<(), String> {
    if let Some(edge) = evidence.iter().find(|edge| edge.caller() == definition) {
        return Err(FunctionGraphs::located(
            "E_PROOF_RECURSOR_REQUIRED: 구조 감소를 확인한 재귀도 세움이나 정적 조건에 넣으려면 원시 재귀자로 바꾸고 커널에서 검사해야 합니다".into(),
            edge.span(),
        ));
    }
    Ok(())
}

/// A bounded runtime call can be cyclic; a proof caller needs its own
/// termination evidence before it can use such a graph.
fn has_recursive_source_calls(edges: &BTreeMap<NodeId, BTreeSet<NodeId>>) -> bool {
    let mut indegree: BTreeMap<_, _> = edges.keys().map(|&node| (node, 0usize)).collect();
    for target in edges.values().flatten() {
        let Some(count) = indegree.get_mut(target) else { return true; };
        *count += 1;
    }
    let mut ready: BTreeSet<_> = indegree.iter()
        .filter_map(|(&node, &count)| (count == 0).then_some(node))
        .collect();
    let mut visited = 0;
    while let Some(node) = ready.pop_first() {
        visited += 1;
        for target in &edges[&node] {
            let count = indegree.get_mut(target).expect("target was checked before sorting");
            *count -= 1;
            if *count == 0 { ready.insert(*target); }
        }
    }
    visited != edges.len()
}

#[cfg(test)]
mod termination_tests {
    use super::*;

    // A new builtin has to be placed: callable in a function value, or refused with a reason.
    #[test]
    fn v16_every_registered_builtin_is_pure_or_has_a_reason() {
        use ddonirang_lang::stdlib::{builtin_registry::SPELLINGS_BY_KEY, canonicalize_stdlib_alias};
        let wrong: Vec<_> = SPELLINGS_BY_KEY.iter().map(|(_, name)| *name)
            .filter(|name| canonicalize_stdlib_alias(name) == *name)
            .filter(|name| is_pure_builtin(name) == effect_reason(name).is_some()).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        let known: BTreeSet<_> = SPELLINGS_BY_KEY.iter().map(|(_, name)| *name).collect();
        let unknown: Vec<_> = PURE_BUILTINS.iter().chain(EFFECT_BUILTINS.iter().flat_map(|(_, names)| names.iter()))
            .filter(|name| !known.contains(**name)).collect();
        assert!(unknown.is_empty(), "{unknown:?}");
    }

    #[test]
    fn proof_termination_rejects_direct_and_mutual_cycles() {
        let direct = BTreeMap::from([(1, BTreeSet::from([1]))]);
        let mutual = BTreeMap::from([
            (1, BTreeSet::from([2])),
            (2, BTreeSet::from([3])),
            (3, BTreeSet::from([2])),
        ]);
        let shared = BTreeMap::from([
            (1, BTreeSet::from([2, 3])),
            (2, BTreeSet::from([4])),
            (3, BTreeSet::from([4])),
            (4, BTreeSet::new()),
        ]);
        assert!(has_recursive_source_calls(&direct));
        assert!(has_recursive_source_calls(&mutual));
        assert!(!has_recursive_source_calls(&shared));
    }
}
