//! Time-model inputs are evaluated exactly before admission to Fixed64.
//! Both the completed exact bindings and admitted raw values survive a pause.
use super::*;
use super::super::preparation as shared;
use shared::{Environment,PreparationCursor,PreparationStage,PreparationSnapshot,TimeGridWire};
use slice_archive::ModelArchivePhase;

pub(super) struct PreparedTimeValues {
    pub(super) base: BTreeMap<String,Quantity>,
    pub(super) budget: WorkSliceBudget,
    pub(super) snapshot: Option<Result<PreparationSnapshot,String>>,
    pub(super) restored_grid: Option<TimeGridWire>,
}

fn base_owner(decl: &ModelDeclaration) -> bool {
    matches!(decl.role,PrimaryRole::Axis|PrimaryRole::Continuous|PrimaryRole::Input)
}

fn stage_length(stage:PreparationStage, program:&ModelProgram, definition:&ModelDefinition, request:&RunRequest)->usize {
    match stage {
        PreparationStage::Prelude=>program.ir.exact_prelude_bindings.len(),
        PreparationStage::Fixed|PreparationStage::Admit=>definition.declarations.len(),
        PreparationStage::Inputs=>request.input_bindings.len(),
        PreparationStage::Overrides=>request.initial_overrides.len(),
        PreparationStage::Required|PreparationStage::Complete=>0,
    }
}

fn restore_values(snapshot:&PreparationSnapshot,program:&ModelProgram,definition:&ModelDefinition,request:&RunRequest,
    declarations:&BTreeMap<&str,&ModelDeclaration>,context:&ReceiptContext)->Result<(Environment,BTreeMap<String,i64>),ModelExecutionError> {
    let cursor=snapshot.cursor;let reject=||shared::invalid(context,definition.span);
    if cursor.stage==PreparationStage::Required || cursor.next>stage_length(cursor.stage,program,definition,request){return Err(reject());}
    let mut owners=BTreeMap::new();
    for binding in &program.ir.exact_prelude_bindings[..cursor.prefix(PreparationStage::Prelude,program.ir.exact_prelude_bindings.len())] {
        owners.insert(shared::source_key(&binding.name,declarations),None);
    }
    for decl in &definition.declarations[..cursor.prefix(PreparationStage::Fixed,definition.declarations.len())] {
        if matches!(decl.initialization,Initialization::Fixed(_)){owners.insert(decl.name.clone(),Some(decl));}
    }
    for field in &request.input_bindings[..cursor.prefix(PreparationStage::Inputs,request.input_bindings.len())] {
        let decl=declarations.get(field.name.as_str()).ok_or_else(reject)?;
        if decl.role!=PrimaryRole::Input || decl.unknown{return Err(reject());}
        owners.insert(field.name.clone(),Some(*decl));
    }
    for field in &request.initial_overrides[..cursor.prefix(PreparationStage::Overrides,request.initial_overrides.len())] {
        let decl=declarations.get(field.name.as_str()).ok_or_else(reject)?;
        if !decl.accepts_initial_override || decl.unknown{return Err(reject());}
        owners.insert(field.name.clone(),Some(*decl));
    }
    let values=snapshot.decode_values(context,definition.span)?;
    if values.len()!=owners.len(){return Err(reject());}
    for (name,owner) in owners {
        let quantity=values.get(&name).ok_or_else(reject)?;
        // Time-model input expressions use exact arithmetic until admission,
        // even when the declared model output kind is Fixed64.
        if quantity.numeric_kind!=NumericKind::Exact{return Err(reject());}
        if let Some(decl)=owner {
            if quantity.dimension!=decl.model_type.dimension.unwrap_or(UnitDim::NONE)
                || quantity.authored_unit!=decl.model_type.unit
                || quantity.authored_scale!=unit_scale(decl.model_type.unit.as_deref()).map_err(|_|reject())? {return Err(reject());}
        }
    }
    let raw_base=snapshot.time_base.as_ref().ok_or_else(reject)?;
    let expected=definition.declarations[..cursor.prefix(PreparationStage::Admit,definition.declarations.len())].iter().filter(|d|base_owner(d));
    let mut expected_count=0usize;
    for decl in expected {
        expected_count+=1;
        if !values.contains_key(&decl.name)||!raw_base.contains_key(&decl.name){return Err(reject());}
    }
    if raw_base.len()!=expected_count{return Err(reject());}
    Ok((values,raw_base.clone()))
}

async fn pause(cursor:PreparationCursor,values:&Environment,base:&BTreeMap<String,i64>,budget:&WorkSliceBudget,
    context:&ReceiptContext,span:ModelSpan,archive:Option<&ModelPassArchive<'_>>)->Result<(),ModelExecutionError> {
    shared::pause_with_snapshot(budget,context,span,BACKEND_ID,archive,||PreparationSnapshot::capture_time(cursor,values,base)).await
}

pub(super) async fn prepare_values(program:&ModelProgram,definition:&ModelDefinition,request:&RunRequest,
    declarations:&BTreeMap<&str,&ModelDeclaration>,context:&ReceiptContext,mut budget:WorkSliceBudget,
    archive:Option<&ModelPassArchive<'_>>)->Result<PreparedTimeValues,ModelExecutionError> {
    let (mut cursor,mut exact,mut raw_base,restored_grid)=if let Some(archive)=archive.filter(|a|a.resume.is_some()) {
        let reject=||shared::invalid(context,request.span);
        let packet=archive.resume.ok_or_else(reject)?;
        if packet.backend_id!=BACKEND_ID{return Err(reject());}
        let snapshot=packet.preparation.as_ref().ok_or_else(reject)?;
        let (values,base)=restore_values(snapshot,program,definition,request,declarations,context)?;
        if packet.phase==ModelArchivePhase::Solver {
            if snapshot.cursor.stage!=PreparationStage::Complete||snapshot.time_grid.is_none(){return Err(reject());}
        } else {
            if snapshot.time_grid.is_some(){return Err(reject());}
            budget=shared::reopen_budget(archive,context,request.span,0)?;
        }
        (snapshot.cursor,values,base,snapshot.time_grid)
    } else {
        budget.validate_live_execution(&context.work_cost.borrow()).map_err(|error|work_cost_failure(error,request.span,context))?;
        let cursor=PreparationCursor::START;let exact=BTreeMap::new();let base=BTreeMap::new();
        pause(cursor,&exact,&base,&budget,context,definition.span,archive).await?;
        (cursor,exact,base,None)
    };
    while cursor.stage!=PreparationStage::Complete {
        let length=stage_length(cursor.stage,program,definition,request);
        if cursor.next==length{cursor.advance_time();continue;}
        let span=match cursor.stage {
            PreparationStage::Prelude=>{
                let binding=&program.ir.exact_prelude_bindings[cursor.next];charge_model_elements(context,binding.span,1)?;
                let expression=shared::outside_expression(&binding.value,&exact);
                let node=expression.node.as_ref().ok_or_else(||time_error("자료 값의 typed 식이 없습니다",binding.span,context))?;
                let quantity=eval_node(node,&exact,Some(NumericKind::Exact),binding.span,context)?;
                exact.insert(shared::source_key(&binding.name,declarations),quantity);binding.span
            }
            PreparationStage::Fixed=>{
                let decl=&definition.declarations[cursor.next];let span=decl.identity.span;charge_model_elements(context,span,1)?;
                match &decl.initialization {
                    Initialization::Fixed(expr)=>{exact.insert(decl.name.clone(),exact_value(expr,decl,&exact,context)?);}
                    Initialization::Guess(_)|Initialization::Computed=>return Err(time_error("어림·계산 초기조건은 이 직접 시간 모형에서 지원하지 않습니다",span,context)),
                    Initialization::None=>{},
                }
                span
            }
            PreparationStage::Inputs=>{
                let field=&request.input_bindings[cursor.next];charge_model_elements(context,field.span,1)?;
                let decl=declarations.get(field.name.as_str()).ok_or_else(||time_error("다른 소유자의 들임입니다",field.span,context))?;
                if decl.role!=PrimaryRole::Input||decl.unknown{return Err(time_error("이 선언은 들임 권한이 없습니다",field.span,context));}
                exact.insert(field.name.clone(),exact_value(&shared::outside_expression(&field.value,&exact),decl,&exact,context)?);field.span
            }
            PreparationStage::Overrides=>{
                let field=&request.initial_overrides[cursor.next];charge_model_elements(context,field.span,1)?;
                let decl=declarations.get(field.name.as_str()).ok_or_else(||time_error("다른 소유자의 처음 값입니다",field.span,context))?;
                if !decl.accepts_initial_override||decl.unknown{return Err(time_error("이 선언은 처음받음 권한이 없습니다",field.span,context));}
                exact.insert(field.name.clone(),exact_value(&shared::outside_expression(&field.value,&exact),decl,&exact,context)?);field.span
            }
            PreparationStage::Admit=>{
                let decl=&definition.declarations[cursor.next];let span=decl.identity.span;charge_model_elements(context,span,1)?;
                if base_owner(decl){
                    let q=exact.get(&decl.name).ok_or_else(||time_error(format!("초기 값이 없는 선언: {}",decl.name),span,context))?;
                    raw_base.insert(decl.name.clone(),admit(q.base_value.clone(),span,context)?.raw_i64());
                }
                span
            }
            _=>unreachable!("time preparation stage"),
        };
        cursor.next+=1;if cursor.next==length{cursor.advance_time();}
        pause(cursor,&exact,&raw_base,&budget,context,span,archive).await?;
    }
    let snapshot=archive.filter(|a|a.slot.is_some()).map(|_|PreparationSnapshot::capture_time(PreparationCursor::COMPLETE,&exact,&raw_base));
    let base=raw_base.into_iter().map(|(name,value)|{
        let dimension=exact[&name].dimension;
        (name,Quantity{value:Fixed64::from_raw_i64(value),dimension})
    }).collect();
    Ok(PreparedTimeValues{base,budget,snapshot,restored_grid})
}
