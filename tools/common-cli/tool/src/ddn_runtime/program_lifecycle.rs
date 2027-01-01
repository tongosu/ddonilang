//! Program source admission and lifecycle; implementations moved unchanged.
use ddonirang_lang::lexer::lesson_words::JA;
use super::*;

use crate::file_meta::captured_source_offset;


/// Saved definition owner still supplies permanent module/entry identities.
/// Recheck the actual source; no cached signature, bool or partition is a saved capability.
pub(crate) fn verify_piecewise_saved_definition(
    program: &CanonProgram, source: &str, path: &str,
    diagnostic: Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
) -> Result<(), String> {
    if program.origin.piecewise_definitions.is_empty(){return Ok(());}
    let checked = DdnProgram::from_source_epoch_with_mode_diagnostic(
        source, path, ParseMode::Strict, true, default_age_target(), None, diagnostic,
    )?;
    let normalized=ddonirang_lang::normalize(program,ddonirang_lang::NormalizationLevel::N1);
    if normalized!=ddonirang_lang::normalize(&checked.program,ddonirang_lang::NormalizationLevel::N1) {
        return Err("조건별 저장: 원문·실제 검사 프로그램 결속이 다릅니다".into());
    }
    if checked.piecewise_calculations.parents_len()!=program.origin.piecewise_definitions.len(){
        return Err("조건별 저장: 실제 검사된 부모 공급이 빠졌습니다".into());
    }
    Ok(())
}

#[cfg(test)]
mod wo30_piecewise_tests {
    use super::*;
    #[test]
    fn wo30_piecewise_source_requires_real_typed_private_calculation() {
        let source="요금 (사용량:나눔수~을 --> 나눔수) := 조건별 { 정의역: 0 <= 사용량 <= 6. 10 * 사용량 : 0 <= 사용량 <= 3. 30 + 20 * (사용량 - 3) : 3 < 사용량 <= 6. }.";
        let program=DdnProgram::from_v25_source(source,"요금.ddn").expect("checked private calculation");
        assert_eq!(program.piecewise_calculations.count(),1);
        let ordinary="두배하다 (값:바른수 --> 바른수) := 값 + 값.";
        assert!(DdnProgram::from_v25_source(ordinary,"기존.ddn").is_ok());
    }
}

impl DdnProgram {
    pub(super) fn check_value_type(&self,value:&Value,type_ref:&TypeRef)->Result<(),ddonirang_lang::runtime::TypeMismatchDetail>{
        let mut pending=vec![(value,type_ref)];
        while let Some((value,type_ref))=pending.pop(){
            if let TypeRef::Applied{name,args}=type_ref {
                // 비어 있을 수 있는 씨는 여기서 벗겨야 안의 가리킴·임자·맺음을 이 검사가 본다.
                if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="있없"&&args.len()==1 {
                    if !matches!(value,Value::None){pending.push((value,&args[0]));}
                    continue;
                }
                if name=="맺음"&&args.len()==2 {
                    let expected=ddonirang_lang::sum_owner::resolve_applied_sum_owner(type_ref,ddonirang_lang::Span{start:0,end:0})
                        .map_err(|_|ddonirang_lang::runtime::TypeMismatchDetail{expected:"맺음".into(),actual:ddonirang_lang::runtime::value_type_name(value)})?;
                    if let Value::SumBranch{owner,branch,payload}=value {
                        let selected=match branch.as_str(){"잘됨"=>Some(("값",0)),"안됨"=>Some((ddonirang_lang::sum_owner::RESULT_FAILURE_PIN,1)),_=>None};
                        if let Some((pin,index))=selected {
                            if owner==&expected.key&&payload.len()==1 {
                                if let Some(child)=payload.get(pin){pending.push((child,&args[index]));continue;}
                            }
                        }
                    }
                    return Err(ddonirang_lang::runtime::TypeMismatchDetail{expected:expected.key,actual:ddonirang_lang::runtime::value_type_name(value)});
                }
            }
            if let TypeRef::Tuple(kinds)=type_ref {
                let Value::Tuple(items)=value else {
                    return Err(ddonirang_lang::runtime::TypeMismatchDetail{expected:"위치형 씨".into(),actual:ddonirang_lang::runtime::value_type_name(value)});
                };
                if items.len()!=kinds.len(){
                    return Err(ddonirang_lang::runtime::TypeMismatchDetail{expected:format!("위치형 {}개",kinds.len()),actual:format!("위치형 {}개",items.len())});
                }
                pending.extend(items.iter().zip(kinds).rev());
                continue;
            }
            if let Some(result)=self.check_nominal_type(value,type_ref) {result?;continue;}
            if self.nominal_constructors.is_empty() {
                ddonirang_lang::runtime::check_value_type_with_records(value,type_ref,&self.record_schemas)?;
            } else {
                // 차림의 원소와 묶음씨의 칸에 든 이름씨도 같은 표로 살핀다.
                ddonirang_lang::runtime::check_value_type_with_owner(value,type_ref,&self.record_schemas,&|value,type_ref|self.check_nominal_type(value,type_ref))?;
            }
        }
        Ok(())
    }
    /// 이름씨·임자·가리킴은 선언의 표가 실행 쪽에만 있다. 그 밖의 씨면 `None`.
    fn check_nominal_type(&self,value:&Value,type_ref:&TypeRef)->Option<Result<(),ddonirang_lang::runtime::TypeMismatchDetail>>{
        let schema_of=|kind:&TypeRef|match kind {
            TypeRef::Named(name)=>self.products.get(name).and_then(|seed|self.nominal_constructors.get(&seed.id)),
            _=>None,
        };
        match type_ref {
            TypeRef::Applied{name,args} if name=="가리킴"&&args.len()==1=>{
                let expected=schema_of(&args[0]).filter(|schema|schema.category==1);
                let valid=matches!((value,expected),(Value::IdentityReference(reference),Some(schema))
                    if reference.profile_version==1&&reference.generation==0&&reference.target_type_identity.as_slice()==schema.name_type
                    &&reference.owner_space_identity.len()==32&&reference.target_identity.len()==32);
                Some(if valid{Ok(())}else{Err(ddonirang_lang::runtime::TypeMismatchDetail{expected:"원 임자에 결속된 가리킴".into(),actual:ddonirang_lang::runtime::value_type_name(value)})})
            }
            TypeRef::Named(name)=>{
                let schema=schema_of(type_ref)?;
                let matches=match value {
                    Value::NominalValueV1(value)=>schema.category==2&&value.name_type_identity()==&schema.name_type,
                    Value::SubjectHandleV1(value)=>schema.category==1&&value.name_type_identity==schema.name_type,
                    Value::FrozenSubjectViewV1(value)=>schema.category==1&&value.name_type_identity()==&schema.name_type,
                    _=>false,
                };
                Some(if matches{Ok(())}else{Err(ddonirang_lang::runtime::TypeMismatchDetail{
                    expected:crate::condition_hooks::without_addresses(name),actual:self.nominal_value_label(value).unwrap_or_else(||ddonirang_lang::runtime::value_type_name(value))})})
            }
            _=>None,
        }
    }
    /// 이름씨 값의 씨 이름. 이름을 찾지 못하면 `None`.
    pub(super) fn nominal_value_label(&self,value:&Value)->Option<String>{
        let Value::NominalValueV1(value)=value else {return None};
        self.nominal_type_ids().into_iter().find(|(_,(category,identity))|*category==2&&identity==value.name_type_identity()).map(|(name,_)|crate::condition_hooks::without_addresses(&name))
    }
    /// 차림 원소의 씨가 다르다는 잘못에서 이름씨의 지문을 적은 이름으로 바꾼다.
    pub(super) fn name_nominal_mismatch(&self,error:EvalError)->EvalError{
        match error {
            EvalError::TypeMismatch{pin,expected,actual,original_span}=>{
                let ids=self.nominal_type_ids();
                let label=|key:String|match key.strip_prefix(super::NOMINAL_ELEMENT_KEY){
                    Some(hex)=>ids.iter().find(|(_,(_,identity))|identity.iter().map(|byte|format!("{byte:02x}")).collect::<String>()==hex)
                        .map(|(name,_)|crate::condition_hooks::without_addresses(name)).unwrap_or_else(||"이름씨 값".to_string()),
                    None=>key,
                };
                EvalError::TypeMismatch{pin,expected:label(expected),actual:label(actual),original_span}
            }
            other=>other,
        }
    }
    pub(super) fn nominal_type_ids(&self)->BTreeMap<String,(u8,[u8;32])>{
        self.products.iter().filter_map(|(name,seed)|self.nominal_constructors.get(&seed.id)
            .map(|schema|(name.clone(),(schema.category,schema.name_type)))).collect()
    }
    pub(crate) fn bind_registered_project_context(&mut self,owned:&crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1)->Result<(),String> {
        if self.first_callable_context.is_some() {
            return Err("E_MULTILANG_DURABLE_CONTEXT_REQUIRED: DDL·프로필을 보존하는 실제 저장 문맥이 필요합니다".into());
        }
        if self.temporary_registration.is_some()||self.nominal_source_registration.is_some(){return Err("E_VC04_TEMPORARY_SAVED_ESCAPE: 임시 실행을 저장 작품 권한으로 바꿀 수 없습니다".into());}
        if !self.saved_project_sources.as_ref().is_some_and(|sources|Arc::ptr_eq(sources,owned.sources())) {
            return Err("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 다른 원문 소유자의 등록 자료입니다".into());
        }
        if let Some(registration)=owned.registration() {
            registration.bind_resolved_program(owned,&mut self.program)?;
            self.refresh_registered_executable_copies()?;
            self.nominal_constructors=registration.bind_constructors(owned,&self.program)?;
            let (atoms,proof)=registration.bind_atom_values(owned,&self.program)?.into_parts();
            self.registered_atom_literals=atoms;
            self.result_output_type_plan=self.numeric_constraint_plan.as_deref().and_then(|original|
                crate::registered_atom_contract::output_evidence::OutputTypePlanV1::compile(&self.program,&self.top_level_decl_names,self.host_numeric_supply.as_ref(),original,proof));
            self.registered_nominal_catalog=Some(Arc::new(registration.saved_nominal_catalog(owned)?));
            self.registered_atom_contracts=Arc::new(registration.verified_recorded_atom_contracts(owned)?.to_vec());
        }
        Ok(())
    }
    pub(crate) fn prepare_temporary_logical_execution(&mut self) -> Result<(), String> {
        self.temporary_source_profile[0] = crate::logical_input_tape::LOGICAL_INPUT_PROFILE;
        self.prepare_temporary_source_execution()
    }

    pub(crate) fn prepare_temporary_source_execution(&mut self)->Result<(),String>{
        // 등록 자료가 있는 작품은 그 정체를 쓴다. 없으면 원문에서 뽑은 임시 정체로 돈다(저장은 거부).
        let registered=self.saved_project_sources.is_some()
            &&(self.registered_nominal_catalog.is_some()||self.first_callable_context.is_some());
        if registered||self.temporary_registration.is_some()||self.nominal_source_registration.is_some(){return Ok(())}
        let Some(context)=crate::authored_project::registration::temporary::TemporaryRegisteredSource::prepare(self)? else{return Ok(())};
        context.bind_resolved_program(&mut self.program)?;
        self.refresh_registered_executable_copies()?;
        let constructors=context.bind_constructors(&self.program)?;
        let (atoms,proof)=context.bind_atoms(&self.program)?.into_parts();
        let stage=crate::unit_wire::subject_execution::SubjectExecutionStage::fresh_for_temporary(&context,&self.program)?;
        let catalog=context.catalog(&self.program)?;let contracts=context.contracts().to_vec();
        self.nominal_constructors=constructors;self.registered_atom_literals=atoms;
        self.result_output_type_plan=self.numeric_constraint_plan.as_deref().and_then(|original|
            crate::registered_atom_contract::output_evidence::OutputTypePlanV1::compile(&self.program,&self.top_level_decl_names,self.host_numeric_supply.as_ref(),original,proof));
        self.registered_nominal_catalog=Some(Arc::new(catalog));self.registered_atom_contracts=Arc::new(contracts);
        self.temporary_subject_bootstrap=stage;self.temporary_registration=Some(Arc::new(context));Ok(())
    }
    pub(crate) fn has_temporary_registration(&self)->bool{self.temporary_registration.is_some()}
    pub(crate) fn from_nominal_source_context(context:Arc<crate::authored_project::registration::nominal_source::RegisteredNominalSource>)->Result<Self,String>{
        let mut program=Self::from_rootless_nominal_capture(context.capture(),context.path())?;
        context.bind_resolved_program(&mut program.program)?;program.refresh_registered_executable_copies()?;
        let constructors=context.bind_constructors(&program.program)?;let (atoms,proof)=context.bind_atoms(&program.program)?.into_parts();
        let catalog=context.catalog(&program.program)?;let contracts=context.contracts().to_vec();
        program.nominal_constructors=constructors;program.registered_atom_literals=atoms;
        program.result_output_type_plan=program.numeric_constraint_plan.as_deref().and_then(|original|
            crate::registered_atom_contract::output_evidence::OutputTypePlanV1::compile(&program.program,&program.top_level_decl_names,program.host_numeric_supply.as_ref(),original,proof));
        program.registered_nominal_catalog=Some(Arc::new(catalog));program.registered_atom_contracts=Arc::new(contracts);
        program.nominal_source_registration=Some(context);Ok(program)
    }
    pub(super) fn refresh_registered_executable_copies(&mut self)->Result<(),String> {
        #[cfg(test)]
        let _refresh_observation=saved_program_rebuild::RegisteredRefreshObservation::begin();
        let seeds=self.program.items.iter().map(|TopLevelItem::SeedDef(seed)|(seed.id,seed)).collect::<HashMap<_,_>>();
        for seed in self.functions.values_mut().chain(self.products.values_mut()).chain(self.ordinary_overloads.values_mut().flat_map(|seeds|seeds.iter_mut())) {
            *seed=(*seeds.get(&seed.id).ok_or("E_RESOLVED_SUPPLY_EXECUTABLE_COPY: 실행 선언의 소유 원문이 없습니다")?).clone();
        }
        // Registration refreshes executable copies, not static S4 declarations.
        // Preserve the same source-checked admission used by initial construction.
        self.root_stmts=self.program.root_stmts.iter().filter(|stmt|
            !(self.identity_calculations.active() && matches!(stmt,Stmt::Definition{..}))).cloned().collect();
        self.derived_plan=Arc::new(persistent_dependencies::DerivedPlan::compile(&self.program)?);
        self.numeric_constraint_plan=Some(Arc::new(crate::numeric_constraint_plan::NumericConstraintPlan::compile_with_host(
            &self.program,&self.top_level_decl_names,self.host_numeric_supply.as_ref())?));
        Ok(())
    }
    pub fn from_source(source: &str, file_path: &str) -> Result<Self, String> {
        Self::from_source_with_mode(source, file_path, default_parse_mode())
    }

    pub fn from_source_with_mode(
        source: &str,
        file_path: &str,
        mode: ParseMode,
    ) -> Result<Self, String> {
        Self::from_source_with_mode_and_age_target(source, file_path, mode, default_age_target())
    }

    pub fn from_source_with_mode_and_age_target(
        source: &str,
        file_path: &str,
        mode: ParseMode,
        age_target: AgeTarget,
    ) -> Result<Self, String> {
        Self::from_source_epoch_with_mode(source, file_path, mode, false, age_target,None)
    }

    pub fn from_v25_source(source: &str, file_path: &str) -> Result<Self, String> {
        Self::from_v25_source_with_mode(source, file_path, default_parse_mode())
    }

    /// Compilation-local registered entry. This reuses the common parser,
    /// type planner and evaluator; it does not register a source-profile
    /// version or provide a durable/CLI/WASM context transport.
    pub fn from_public_callable_authored_source(source:&str,path:&str,owner:Arc<crate::authored_project::PublicCallableAuthoredContext>)->Result<Self,String>{
        Self::from_public_callable_authored_source_diagnostic(source,path,owner,None)
    }
    pub(crate) fn from_public_callable_authored_source_diagnostic(
        source:&str,path:&str,owner:Arc<crate::authored_project::PublicCallableAuthoredContext>,
        diagnostic_out:Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
    )->Result<Self,String>{
        owner.verify_runtime_activation(source,path)?;
        let capture=crate::source_snapshot_admission::capture_declared_v25(source.as_bytes())?;
        let mut program=Self::parse_captured_source_registered_with_diagnostic(source,path,ParseMode::Strict,true,default_age_target(),Some(capture),Some(crate::runtime_surface::bogae_host_numeric_supply()),None,Some(owner.compiler_context().clone()),None,diagnostic_out)?;
        program.public_callable_authored_owner=Some(owner);Ok(program)
    }
    pub fn public_callable_authored_owner(&self)->Option<&Arc<crate::authored_project::PublicCallableAuthoredContext>>{self.public_callable_authored_owner.as_ref()}

    pub fn from_first_callable_registered_source(
        source: &str, file_path: &str,
        context: Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>,
    ) -> Result<Self, String> {
        let capture = crate::source_snapshot_admission::capture_declared_v25(source.as_bytes())?;
        let program = Self::parse_captured_source_registered(source, file_path, ParseMode::Strict, true,
            default_age_target(), Some(capture), Some(crate::runtime_surface::bogae_host_numeric_supply()), Some(context),None,None)?;
        Ok(program)
    }

    pub fn first_callable_registered_context(&self) -> Option<&Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>> {
        self.first_callable_context.as_ref()
    }

    pub fn from_first_callable_authored_source(source: &str, path: &str,
        owner: Arc<crate::authored_project::FirstCallableAuthoredContext>) -> Result<Self, String> {
        owner.verify_runtime_activation(source,path)?;
        let mut program = Self::from_first_callable_registered_source(source, path, owner.compiler_context().clone())?;
        program.first_callable_authored_owner = Some(owner);
        Ok(program)
    }

    pub fn first_callable_authored_owner(&self) -> Option<&Arc<crate::authored_project::FirstCallableAuthoredContext>> {
        self.first_callable_authored_owner.as_ref()
    }

    pub fn from_v25_source_with_mode(
        source: &str,
        file_path: &str,
        mode: ParseMode,
    ) -> Result<Self, String> {
        Self::from_v25_source_with_mode_and_age_target(
            source,
            file_path,
            mode,
            default_age_target(),
        )
    }

    pub fn from_v25_source_with_mode_and_age_target(
        source: &str,
        file_path: &str,
        mode: ParseMode,
        age_target: AgeTarget,
    ) -> Result<Self, String> {
        Self::from_source_epoch_with_mode(source, file_path, mode, true, age_target,None)
    }

    pub fn from_supported_source_profile_with_mode(
        source: &str,
        file_path: &str,
        mode: ParseMode,
        profile: SupportedSourceProfile,
    ) -> Result<Self, String> {
        Self::from_supported_source_profile_with_mode_and_age_target(
            source,
            file_path,
            mode,
            profile,
            default_age_target(),
        )
    }

    pub fn from_supported_source_profile_with_mode_and_age_target(
        source: &str,
        file_path: &str,
        mode: ParseMode,
        profile: SupportedSourceProfile,
        age_target: AgeTarget,
    ) -> Result<Self, String> {
        match profile {
            SupportedSourceProfile::V1CoreV25JaBaseR1=>{
                let capture=crate::source_snapshot_admission::capture_declared_v25(source.as_bytes())?;
                let program=Self::parse_captured_source_registered(source,file_path,mode,true,age_target,Some(capture),
                    Some(crate::runtime_surface::bogae_host_numeric_supply()),None,None,
                    Some(ddonirang_lang::ddl::CheckedJ1Profile::resolve(ddonirang_lang::ddl::J1_SOURCE_PROFILE).map_err(|e|e.to_string())?))?;
                Ok(program)
            },
            SupportedSourceProfile::V1CoreV25 => {
                let program = Self::from_source_epoch_with_mode(
                    source, file_path, mode,true, age_target,Some(crate::runtime_surface::bogae_host_numeric_supply()),
                )?;
                Ok(program)
            }
        }
    }

    pub(crate) fn from_j1_source_with_mode_diagnostic(source:&str,path:&str,mode:ParseMode,age:AgeTarget)->Result<Self,crate::preprocess::ExecutionDiagnostic>{
        Self::from_supported_source_profile_diagnostic(source,path,mode,SupportedSourceProfile::V1CoreV25JaBaseR1,age)
    }

    pub(crate) fn from_supported_source_profile_diagnostic(source:&str,path:&str,mode:ParseMode,profile:SupportedSourceProfile,age:AgeTarget)->Result<Self,crate::preprocess::ExecutionDiagnostic>{
        Self::from_supported_source_profile_diagnostic_with_host(source,path,mode,profile,age,
            Some(crate::runtime_surface::bogae_host_numeric_supply()))
    }

    pub(crate) fn from_supported_source_profile_diagnostic_with_host(source:&str,path:&str,mode:ParseMode,profile:SupportedSourceProfile,age:AgeTarget,
        host:Option<crate::runtime_surface::BogaeHostNumericSupply>)->Result<Self,crate::preprocess::ExecutionDiagnostic>{
        Self::compile_supported_profile(source, path, mode, profile, age, host, None).map_err(|failure| {
            if profile != SupportedSourceProfile::V1CoreV25 { return failure; }
            crate::attached_call_hint::explain(failure, source, path)
        })
    }

    pub(crate) fn from_linked_profile_diagnostic(
        source: &str,
        path: &str,
        profile: SupportedSourceProfile,
        age: AgeTarget,
        entry: Arc<crate::local_project::LinkedEntrySource>,
    ) -> Result<Self, crate::preprocess::ExecutionDiagnostic> {
        let host = matches!(profile, SupportedSourceProfile::V1CoreV25JaBaseR1)
            .then(crate::runtime_surface::bogae_host_numeric_supply);
        Self::compile_supported_profile(source, path, ParseMode::Strict, profile, age, host, Some(entry))
    }

    /// The checks of one source without advice on a rejection.
    pub(crate) fn compile_supported_profile(
        source: &str,
        path: &str,
        mode: ParseMode,
        profile: SupportedSourceProfile,
        age: AgeTarget,
        host: Option<crate::runtime_surface::BogaeHostNumericSupply>,
        linked_entry: Option<Arc<crate::local_project::LinkedEntrySource>>,
    ) -> Result<Self, crate::preprocess::ExecutionDiagnostic> {
        fn failure(message:String,path:&str,phase:&'static str)->crate::preprocess::ExecutionDiagnostic{
            crate::preprocess::ExecutionDiagnostic{code:"E_PARSE",message,source_path:path.into(),span:None,phase,cause:None,offending_field:None,expected:None,actual:None}
        }
        if mode==ParseMode::HistoricalMigrationEvidence { return Err(failure("E_HISTORICAL_ASYNC_MIGRATION_EXECUTION_FORBIDDEN: migration evidence mode cannot enter product execution".into(),path,"source_capture")); }
        use crate::source_snapshot_admission::{
            capture_declared_v25_typed, declared_v25_admission_message, AdmissionError,
        };
        let capture = if linked_entry.is_some() {
            None
        } else {
            Some(capture_declared_v25_typed(source.as_bytes()).map_err(|error| {
            let is_bom = matches!(error, AdmissionError::Bom);
            let mut diagnostic = failure(declared_v25_admission_message(error), path, "source_capture");
            if is_bom {
                diagnostic.code = "E_SOURCE_UTF8_BOM_FORBIDDEN";
                diagnostic.phase = "source_ingress";
                diagnostic.span = Some((0, 3));
            }
                diagnostic
            })?)
        };
        let syntax=match profile { SupportedSourceProfile::V1CoreV25=>None, SupportedSourceProfile::V1CoreV25JaBaseR1=>Some(ddonirang_lang::ddl::CheckedJ1Profile::resolve(ddonirang_lang::ddl::J1_SOURCE_PROFILE).map_err(|error|failure(error.to_string(),path,"source_profile"))?) };
        let registered = linked_entry.as_ref().and_then(|entry| entry.gaji_ddl()).cloned();
        let host = host.or_else(|| registered.is_some().then(crate::runtime_surface::bogae_host_numeric_supply));
        let mut actual_failure=None;
        let mut program=Self::parse_captured_source_registered_with_diagnostic(source,path,mode,true,age,capture,
            host,None,registered,syntax,Some(&mut actual_failure))
            .map_err(|message| {
                if let Some(diagnostic) = actual_failure {
                    return diagnostic;
                }
                if profile == SupportedSourceProfile::V1CoreV25JaBaseR1
                    && linked_entry.is_none()
                    && message.starts_with("E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다:")
                {
                    return crate::runtime_surface::supported_source_parse_diagnostic(source, path, &message)
                        .unwrap_or_else(|| failure(message, path, "execution_parse"));
                }
                failure(message, path, "execution_parse")
            })?;
        if let Some(entry) = linked_entry {
            program.linked_entry_source = Some(entry.clone());
            program.linked_compiler_text = Some(Arc::from(source));
            program.place_linked_observations(
                |span| entry.original_span(span).ok(), |path| entry.original_text(path));
        }
        Ok(program)
    }

    pub(super) fn from_source_epoch_with_mode(
        source: &str,
        file_path: &str,
        mode: ParseMode,
        v25: bool,
        age_target: AgeTarget,
        host_numeric_supply:Option<crate::runtime_surface::BogaeHostNumericSupply>,
    ) -> Result<Self, String> {
        Self::from_source_epoch_with_mode_diagnostic(
            source, file_path, mode, v25, age_target, host_numeric_supply, None,
        )
    }

    fn from_source_epoch_with_mode_diagnostic(
        source: &str, file_path: &str, mode: ParseMode, v25: bool, age_target: AgeTarget,
        host_numeric_supply: Option<crate::runtime_surface::BogaeHostNumericSupply>,
        diagnostic: Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
    ) -> Result<Self, String> {
        if source.starts_with('\u{feff}') {
            return Err("E_SOURCE_UTF8_BOM_FORBIDDEN: 원문은 BOM 없는 UTF-8이어야 합니다".to_string());
        }
        if mode == ParseMode::HistoricalMigrationEvidence {
            return Err(
                "E_HISTORICAL_ASYNC_MIGRATION_EXECUTION_FORBIDDEN: migration evidence mode cannot enter product execution"
                    .to_string(),
            );
        }
        // A3-P7 / RD-643: capture the unmodified bytes once at the common
        // declared-v25 frontdoor, before metadata stripping/canonicalization.
        // Content-only observation provenance remains separate and unchanged.
        let source_capture = if v25 {
            Some(crate::source_snapshot_admission::capture_declared_v25(source.as_bytes())?)
        } else { None };
        Self::parse_captured_source_registered_with_diagnostic(
            source, file_path, mode, v25, age_target, source_capture,
            host_numeric_supply, None, None, None, diagnostic,
        )
    }

    /// RD-643 replay frontdoor: a typed saved capture, not a live editor buffer.
    /// Revalidate the seal but never allocate a new admission ordinal.
    pub(crate) fn from_sealed_v25_source_with_mode(
        source_capture: crate::source_snapshot_admission::SourceCapture,
        file_path: &str,
        mode: ParseMode,
        age_target: AgeTarget,
    ) -> Result<Self, String> {
        Self::from_sealed_v25_source_with_host(source_capture,file_path,mode,age_target,None)
    }

    pub(super) fn from_sealed_v25_source_with_host(
        source_capture:crate::source_snapshot_admission::SourceCapture,file_path:&str,mode:ParseMode,age_target:AgeTarget,
        host_numeric_supply:Option<crate::runtime_surface::BogaeHostNumericSupply>,
    )->Result<Self,String> {
        crate::source_snapshot_admission::replay(
            &crate::source_snapshot_admission::EpochSupply::for_declared_epoch(ddonirang_lang::SourceEpoch::V25),
            &source_capture,
        ).map_err(|_| "E_SOURCE_ADMISSION_CUSTODY: 저장된 원문 봉인과 글판이 맞지 않습니다".to_string())?;
        Self::parse_captured_source("", file_path, mode, true, age_target, Some(source_capture),host_numeric_supply)
    }

    /// Sealing proves source custody, not permission to bypass profile limits.
    pub(crate) fn from_sealed_supported_source_profile_with_mode(
        source_capture: crate::source_snapshot_admission::SourceCapture,
        file_path: &str,
        mode: ParseMode,
        profile: SupportedSourceProfile,
        age_target: AgeTarget,
    ) -> Result<Self, String> {
        match profile {
            SupportedSourceProfile::V1CoreV25JaBaseR1=>{
                crate::source_snapshot_admission::replay(&crate::source_snapshot_admission::EpochSupply::for_declared_epoch(ddonirang_lang::SourceEpoch::V25),&source_capture)
                    .map_err(|_|"E_SOURCE_ADMISSION_CUSTODY: 저장된 J1 원문 봉인이 맞지 않습니다".to_string())?;
                let program=Self::parse_captured_source_registered("",file_path,mode,true,age_target,Some(source_capture),
                    Some(crate::runtime_surface::bogae_host_numeric_supply()),None,None,
                    Some(ddonirang_lang::ddl::CheckedJ1Profile::resolve(ddonirang_lang::ddl::J1_SOURCE_PROFILE).map_err(|e|e.to_string())?))?;
                Ok(program)
            },
            SupportedSourceProfile::V1CoreV25 => {
                let program = Self::from_sealed_v25_source_with_host(
                    source_capture, file_path, mode, age_target,Some(crate::runtime_surface::bogae_host_numeric_supply()),
                )?;
                Ok(program)
            }
        }
    }

    /// A linked execution unit is derived code, not a new original snapshot.
    /// Keep the admitted original closure alive and recheck its existing seals.
    pub(crate) fn from_saved_v25_project_with_mode(
        saved: Arc<crate::project_revision_envelope_supply::VerifiedSavedV25Sources>,
        mode: ParseMode,
        age_target: AgeTarget,
    ) -> Result<Self, String> {
        Self::from_saved_v25_project_with_mode_diagnostic(saved, mode, age_target, None)
    }

    pub(crate) fn from_saved_v25_project_with_mode_diagnostic(
        saved: Arc<crate::project_revision_envelope_supply::VerifiedSavedV25Sources>,
        mode: ParseMode,
        age_target: AgeTarget,
        diagnostic_out: Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
    ) -> Result<Self, String> {
        let epoch=crate::source_snapshot_admission::EpochSupply::for_declared_epoch(
            ddonirang_lang::SourceEpoch::V25,
        );
        for (_,capture) in saved.captures() {
            crate::source_snapshot_admission::replay(&epoch,capture)
                .map_err(|_|"E_SOURCE_ADMISSION_CUSTODY: 저장된 프로젝트 원문 봉인이 맞지 않습니다".to_string())?;
        }
        let preparation=saved.preparation();
        let _start = crate::branch_names::ProjectStart::named(preparation.start_definition.as_deref());
        let mut program=if let Some(context)=saved.logic_callable_context(){
            let profile=saved.saved().j1_profile().ok_or("E_LOGIC_SOURCE_PROFILE_REQUIRED")?;
            Self::parse_captured_source_registered_contexts(&preparation.source,&preparation.target_path,mode,true,age_target,None,
                Some(crate::runtime_surface::bogae_host_numeric_supply()),None,None,Some(profile),Some(context.clone()),saved.linked_logic_program(),StandaloneLesson::Registered,None)?
        }else if let Some(context) = saved.public_callable_context().filter(|_| {
            saved.public_callable_artifact().is_some_and(|artifact| artifact.has_installed_gaji())
        }) {
            Self::parse_captured_source_registered_with_diagnostic(
                &preparation.source, &preparation.target_path, mode, true, age_target, None,
                Some(crate::runtime_surface::bogae_host_numeric_supply()), None,
                Some(context.compiler_context().clone()), saved.saved().j1_profile(), diagnostic_out,
            )?
        }else if let Some(profile)=saved.saved().j1_profile(){
            // Derived linked code reuses the admitted original captures above;
            // it is neither a new source identity nor another entropy request.
            Self::parse_captured_source_registered(&preparation.source,&preparation.target_path,mode,true,age_target,None,
                Some(crate::runtime_surface::bogae_host_numeric_supply()),None,None,Some(profile))?
        } else {
            let mut linked = None;
            saved_program_rebuild::compile(
                &preparation.source, &preparation.target_path, mode, age_target,
                diagnostic_out.as_ref().map(|_| &mut linked),
            )
            .map_err(|message| {
                if let (Some(out), Some(mut diagnostic)) = (diagnostic_out, linked) {
                    let original = diagnostic.span.and_then(|(start, end)| {
                        preparation.original_span(ddonirang_lang::Span::new(start, end)).ok()
                    });
                    if let Some((path, span)) = original {
                        diagnostic = diagnostic.remap_source(path, (span.start, span.end));
                    } else {
                        diagnostic.span = None;
                        diagnostic.source_path.clear();
                        diagnostic.cause = None;
                    }
                    *out = Some(diagnostic);
                }
                message
            })?
        };
        program.place_linked_observations(
            |span| saved.preparation().original_span(span).ok(),
            |path| saved.captures().iter().find(|(owner, _)| owner == path).map(|(_, capture)| capture.text()));
        program.saved_project_sources=Some(saved);
        Ok(program)
    }

    /// Linking several files produces one text, and an observation field is
    /// first located in that text. Name the file and the bytes its author
    /// wrote. A position is replaced only when the original text holds the
    /// same field name there. Embedded gaji code is already placed on entry.
    fn place_linked_observations<'a>(
        &mut self,
        original: impl Fn(ddonirang_lang::Span) -> Option<(String, ddonirang_lang::Span)>,
        text: impl Fn(&str) -> Option<&'a str>,
    ) {
        if self.embedded_gaji_canonical_source.is_some() { return; }
        for field in self.public_observation_source_refs.values_mut() {
            let Some((path, span)) = original(ddonirang_lang::Span::new(field.start, field.end)) else { continue };
            if text(&path).and_then(|text| text.get(span.start..span.end)) != Some(field.name.as_str()) { continue; }
            let Ok(path) = crate::logical_source_path::for_evidence(&path) else { continue };
            (field.path, field.start, field.end) = (Some(path), span.start, span.end);
        }
    }

    /// Compile linked J1 source without starting a world. Both the editor's
    /// preparation check and explicit execution use this original-byte mapping.
    pub(crate) fn from_linked_j1_preparation(
        preparation: &crate::local_project::AuthoredPreparation,
        profile: ddonirang_lang::ddl::CheckedJ1Profile,
        mode: ParseMode,
        age_target: AgeTarget,
        diagnostic_out: Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
    ) -> Result<Self, String> {
    let mut linked = None;
    Self::parse_captured_source_registered_with_diagnostic(&preparation.source,&preparation.target_path,mode,true,age_target,None,
        Some(crate::runtime_surface::bogae_host_numeric_supply()),None,None,Some(profile),
        diagnostic_out.as_ref().map(|_| &mut linked))
        .map(|mut program| {
            program.linked_entry_source = preparation.linked_entry_source.clone();
            if program.linked_entry_source.is_some() {
                program.linked_compiler_text = Some(Arc::from(preparation.source.as_str()));
            }
            if let Some(entry) = preparation.linked_entry_source.as_ref() {
                program.place_linked_observations(
                    |span| preparation.original_span(span).ok(), |path| entry.original_text(path));
            }
            program
        })
        .map_err(|message| {
            if let (Some(out), Some(mut diagnostic)) = (diagnostic_out, linked) {
                if let Some((path, span)) = diagnostic.span.and_then(|(start,end)|
                    preparation.original_span(ddonirang_lang::Span::new(start,end)).ok()
                ) {
                    diagnostic = diagnostic.remap_source(path, (span.start, span.end));
                } else {
                    diagnostic.span = None;
                    diagnostic.source_path.clear();
                    diagnostic.cause = None;
                }
                *out = Some(diagnostic);
            }
            message
        })
    }

    pub(crate) fn bind_logic_source_scopes(&mut self,scopes:BTreeMap<ddonirang_lang::NodeId,crate::authored_project::registration::CheckedLogicSourceScope>)->Result<(),String>{
        let sites=self.program.logic_call_sites();
        if sites.len()!=scopes.len(){return Err("E_LOGIC_SOURCE_SCOPE_DENOMINATOR".into());}
        for (node,span) in sites{
            let scope=scopes.get(&node).ok_or("E_LOGIC_SOURCE_SCOPE_REQUIRED")?;
            if scope.site()!=span{return Err("E_LOGIC_SOURCE_SITE_MISMATCH".into());}
            scope.verify_source_generation(self)?;
        }
        self.logic_source_scopes=Some(Arc::new(scopes));Ok(())
    }
    pub(crate) fn from_rootless_nominal_capture(capture:crate::source_snapshot_admission::SourceCapture,path:&str)->Result<Self,String>{
        let text=capture.text().to_owned();
        Self::parse_captured_source(&text,path,ParseMode::Strict,true,default_age_target(),Some(capture),None)
    }
    pub(super) fn parse_captured_source(
        source: &str,
        file_path: &str,
        mode: ParseMode,
        v25: bool,
        age_target: AgeTarget,
        source_capture: Option<crate::source_snapshot_admission::SourceCapture>,
        host_numeric_supply:Option<crate::runtime_surface::BogaeHostNumericSupply>,
    ) -> Result<Self, String> {
        Self::parse_captured_source_registered(source, file_path, mode, v25, age_target,
            source_capture, host_numeric_supply, None,None,None)
    }

    fn parse_captured_source_registered(
        source: &str, file_path: &str, mode: ParseMode, v25: bool, age_target: AgeTarget,
        source_capture: Option<crate::source_snapshot_admission::SourceCapture>,
        host_numeric_supply: Option<crate::runtime_surface::BogaeHostNumericSupply>,
        first_callable_context: Option<Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>>,
        public_callable_context: Option<Arc<ddonirang_lang::parser::RegisteredPublicCallableContext>>,
        j1_profile: Option<ddonirang_lang::ddl::CheckedJ1Profile>,
    ) -> Result<Self, String> {
        Self::parse_captured_source_registered_with_diagnostic(source,file_path,mode,v25,age_target,source_capture,
            host_numeric_supply,first_callable_context,public_callable_context,j1_profile,None)
    }

    pub(super) fn parse_captured_source_registered_with_diagnostic(
        source: &str, file_path: &str, mode: ParseMode, v25: bool, age_target: AgeTarget,
        source_capture: Option<crate::source_snapshot_admission::SourceCapture>,
        host_numeric_supply: Option<crate::runtime_surface::BogaeHostNumericSupply>,
        first_callable_context: Option<Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>>,
        public_callable_context: Option<Arc<ddonirang_lang::parser::RegisteredPublicCallableContext>>,
        j1_profile: Option<ddonirang_lang::ddl::CheckedJ1Profile>,
        diagnostic_out:Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
    ) -> Result<Self, String> {
        Self::parse_captured_source_registered_contexts(source,file_path,mode,v25,age_target,source_capture,host_numeric_supply,
            first_callable_context,public_callable_context,j1_profile,None,None,StandaloneLesson::Registered,diagnostic_out)
    }
    #[cfg(test)]
    fn from_english_show_trial(source: &str, path: &str) -> Result<Self, String> {
        let capture = crate::source_snapshot_admission::capture_declared_v25_typed(source.as_bytes())
            .map_err(crate::source_snapshot_admission::declared_v25_admission_message)?;
        Self::parse_captured_source_registered_contexts(
            source, path, ParseMode::Strict, true, default_age_target(), Some(capture),
            None, None, None, None, None, None, StandaloneLesson::EnglishShowTrial, None,
        )
    }

    fn parse_captured_source_registered_contexts(
        source:&str,file_path:&str,mode:ParseMode,v25:bool,age_target:AgeTarget,
        source_capture:Option<crate::source_snapshot_admission::SourceCapture>,host_numeric_supply:Option<crate::runtime_surface::BogaeHostNumericSupply>,
        first_callable_context:Option<Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>>,
        public_callable_context:Option<Arc<ddonirang_lang::parser::RegisteredPublicCallableContext>>,
        j1_profile:Option<ddonirang_lang::ddl::CheckedJ1Profile>,
        logic_context:Option<Arc<ddonirang_lang::parser::RegisteredLogicCallableContext>>,
        linked_logic:Option<&CanonProgram>,
        lesson: StandaloneLesson,
        mut diagnostic_out:Option<&mut Option<crate::preprocess::ExecutionDiagnostic>>,
    )->Result<Self,String>{
        if logic_context.is_some()&&(j1_profile.is_none()||first_callable_context.is_some()||public_callable_context.is_some()){
            return Err("E_LOGIC_SOURCE_CONTEXT_CONFLICT".into());
        }
        if mode == ParseMode::HistoricalMigrationEvidence {
            return Err("E_HISTORICAL_ASYNC_MIGRATION_EXECUTION_FORBIDDEN: migration evidence mode cannot enter product execution".to_string());
        }
        let source = source_capture.as_ref().map_or(source, |sealed| sealed.text());
        let temporary_source_profile = [
            if j1_profile.is_some() {
                JA.source_profile
            } else {
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY
            },
            age_target.label(),
        ];
        if j1_profile.is_none() && first_callable_context.is_none() && public_callable_context.is_none() {
            if first_callable_header_requires_context(source) {
                return Err("E_MULTILANG_CONTEXT_REQUIRED: 日本語の原本・DDL・登録文脈が必要です".into());
            }
            validate_no_legacy_header(source)?;
        }
        if let Err(message) = validate_no_legacy_boim_surface(source) {
            if let Some(slot) = diagnostic_out.as_deref_mut() {
                let span = ddonirang_lang::frontdoor::legacy_boim_surface_span(source)
                    .map(|span| (span.start, span.end));
                *slot = Some(crate::preprocess::ExecutionDiagnostic {
                    code: "E_BOIM_LEGACY_REMOVED", message: message.clone(),
                    source_path: file_path.to_string(), span, phase: "execution_parse",
                    cause: None, offending_field: None, expected: None, actual: None,
                });
            }
            return Err(message);
        }
        let meta_parse = split_file_meta(source);
        let mut top_level_decl_names = collect_top_level_decl_names(&meta_parse.stripped);
        let configured_madi = match lesson {
            StandaloneLesson::Registered => extract_setting_madi(&meta_parse.stripped)?,
            #[cfg(test)]
            StandaloneLesson::EnglishShowTrial =>
                source_validation::extract_english_trial_madi(&meta_parse.stripped)?,
        };
        let cleaned = if v25 {
            meta_parse.stripped.clone()
        } else {
            preprocess_source_for_parse(&meta_parse.stripped)?
        };
        let unlinked = if v25 {
            cleaned
        } else {
            ddonirang_lang::preprocess_frontdoor_source(&cleaned)
        };
        let embedded = if v25 && mode == ParseMode::Strict && source_capture.is_some()
            && first_callable_context.is_none() && public_callable_context.is_none()
            && logic_context.is_none() && linked_logic.is_none()
        {
            crate::local_project::prepare_embedded_gaji_source(&unlinked, file_path, j1_profile).map_err(|error| {
                let mut diagnostic = error.into_execution_diagnostic();
                if diagnostic.source_path == file_path {
                    diagnostic.span = diagnostic.span.map(|(start, end)| (
                        captured_source_offset(source, meta_parse.meta_lines, start),
                        captured_source_offset(source, meta_parse.meta_lines, end),
                    ));
                }
                let message = diagnostic.to_string();
                if let Some(slot) = diagnostic_out.as_deref_mut() { *slot = Some(diagnostic); }
                message
            })?
        } else { None };
        let prepared = embedded.as_ref().map_or(unlinked.as_str(), |(link, _, _)| link.source.as_str());
        let original_location = |start: usize, end: usize| {
            let (path, span) = match &embedded {
                Some((link, _, _)) => link.original_span(ddonirang_lang::Span::new(start, end)).ok()?,
                None => (file_path.to_string(), ddonirang_lang::Span::new(start, end)),
            };
            let range = if path == file_path && v25 {
                (captured_source_offset(source, meta_parse.meta_lines, span.start),
                 captured_source_offset(source, meta_parse.meta_lines, span.end))
            } else { (span.start, span.end) };
            Some((path, range))
        };
        // Retain the actual parser/canonical failure before the legacy String
        // boundary. Caller-owned storage cannot outlive or leak into a next run.
        let mut parse_failure=|error:ddonirang_lang::ParseError|{
            let registration_unavailable =
                error.code() == ddonirang_lang::STRUCTURE_PROFILE_REGISTRY_UNAVAILABLE;
            let location = original_location(error.span.start, error.span.end);
            let message = if registration_unavailable {
                error.message.clone()
            } else if let Some((_, (start, end))) = location.as_ref().filter(|(path, _)| embedded.is_some() && path == file_path) {
                format_parse_error(source, &ddonirang_lang::ParseError {
                    span: ddonirang_lang::Span::new(*start, *end), message: error.message.clone(),
                })
            } else {
                format_parse_error(prepared, &error)
            };
            if let Some(slot)=diagnostic_out.as_deref_mut(){
                let code=if j1_profile.is_some(){error.j1_source_code()}else{error.code()};
                let mut diagnostic=crate::preprocess::ExecutionDiagnostic::execution_mode_parse(error,file_path);
                diagnostic.code=code;if let Some(cause)=diagnostic.cause.as_mut(){cause.code=code;}
                // Metadata stripping retains lines but removes header bytes. Project
                // actual parser coordinates back to the captured original without reparsing.
                if let Some((path, range)) = location {
                    diagnostic = diagnostic.remap_source(path, range);
                } else if embedded.is_some() {
                    diagnostic.span = None;
                }
                diagnostic.message = message.clone();
                // An unknown name found before the type check is the same
                // rejection the type check gives: same code, same words.
                if let Some(text) = diagnostic.cause.as_ref().map(|cause| cause.message.clone())
                    .filter(|text| text.starts_with("E_CHECK_UNKNOWN_NAME: ")) {
                    diagnostic.message = text;
                    diagnostic.code = "E_CHECK_UNKNOWN_NAME";
                    diagnostic.cause = None;
                }
                // The structured code already identifies these assignment errors.
                // Keep the source position and correction, without internal parser labels.
                for prefix in [
                    "E_V25_DEFINITION_MIGRATION_REQUIRED: ",
                    "E_V25_DEFINITION_BINDING_CATEGORY: ",
                ] {
                    if let Some(guidance) = message.strip_prefix("파싱 실패: ").and_then(|text| text.strip_prefix(prefix)) {
                        diagnostic.message = guidance.to_owned();
                        if let Some(cause) = diagnostic.cause.as_mut() {
                            if let Some(text) = cause.message.strip_prefix(prefix) {
                                cause.message = text.to_owned();
                            }
                        }
                        break;
                    }
                }
                if !registration_unavailable {
                    diagnostic.phase = "execution_parse";
                }
                *slot = Some(diagnostic);
            }
            message
        };
        // The explicit trial owns its parse. Proof preparation parses registered syntax.
        let identity_prepared = if matches!(lesson, StandaloneLesson::Registered)
            && v25 && mode == ParseMode::Strict && j1_profile.is_none()
            && first_callable_context.is_none() && public_callable_context.is_none()
        {
            Some(ddonirang_lang::proof_authoring::prepare_source(&prepared,file_path)
                .map_err(&mut parse_failure)?)
        }else{None};
        let identity_calculations=Arc::new(if let Some(owner)=&identity_prepared {
            super::structure_identity_calculation::IdentityCalculations::compile(owner,&prepared,file_path)
                .map_err(&mut parse_failure)?
        }else{super::structure_identity_calculation::IdentityCalculations::default()});
        let mut program = if let Some(program)=linked_logic {
            if program.origin.source != prepared || program.origin.file_path != file_path {
                return Err("E_LOGIC_LINKED_SOURCE_SITE_MISMATCH".into());
            }
            Ok(program.clone())
        }else if let Some(context)=logic_context {
            ddonirang_lang::Parser::parse_with_logic_callable_context(&prepared,file_path,j1_profile.ok_or("E_LOGIC_SOURCE_PROFILE_REQUIRED")?,context)
        }else if let Some(profile)=j1_profile {
            if let Some((link, _, _)) = &embedded {
                ddonirang_lang::Parser::parse_j1_with_embedded_modules(
                    prepared, file_path, profile, mode, &link.embedded_source_ranges(),
                )
            } else {
                ddonirang_lang::parser::Parser::parse_j1_v25_with_mode(prepared,file_path,profile,mode)
            }
        }else if let Some(owner)=identity_prepared { Ok(owner.into_program()) }
        else if let Some(context) = &first_callable_context {
            ddonirang_lang::parser::Parser::parse_with_first_callable_context(&prepared, file_path, context.clone())
        } else if let Some(context)=&public_callable_context {
            ddonirang_lang::parser::Parser::parse_with_public_callable_context(&prepared,file_path,context.clone())
        } else if v25 {
            match lesson {
                StandaloneLesson::Registered => parse_v25_with_mode(&prepared, file_path, mode),
                #[cfg(test)]
                StandaloneLesson::EnglishShowTrial => {
                    ddonirang_lang::Parser::parse_english_show_trial(&prepared, file_path, mode)
                }
            }
        } else {
            parse_with_mode(&prepared, file_path, mode)
        }
        .map_err(&mut parse_failure)?;
        if let Some((span, message)) = program.origin.unknown_type_name() {
            return Err(parse_failure(ddonirang_lang::ParseError { span: *span, message: message.clone() }));
        }
        super::piecewise_calculation::verify_source_partitions(&program)
            .map_err(&mut parse_failure)?;
        let report = canonicalize(&mut program).map_err(&mut parse_failure)?;
        if v25 {
            top_level_decl_names = match lesson {
                StandaloneLesson::Registered => authored_top_level_decl_names(&program, prepared),
                #[cfg(test)]
                StandaloneLesson::EnglishShowTrial => source_validation::authored_decl_names_with_setup(
                    &program, prepared, Some(ddonirang_lang::lexer::lesson_words::ENGLISH_SHOW_TRIAL.setup),
                ),
            };
        }
        if v25 {
            if let Some((span, message)) = source_validation::engine_owned_write(&program) {
                return Err(parse_failure(ddonirang_lang::ParseError { span, message }));
            }
            if let Some((span, message)) = crate::branch_names::called_inner_name(&program, &prepared, &top_level_decl_names) {
                return Err(parse_failure(ddonirang_lang::ParseError { span, message }));
            }
            if let Some((span, message)) = crate::branch_names::single_expression_changing_read(&program, &prepared) {
                return Err(parse_failure(ddonirang_lang::ParseError { span, message }));
            }
            validate_v25_known_infix_operand_types(&program)?;
        }
        let mut authored_program = None;
        let mut hook_warnings = Vec::new();
        if v25 {
            if let Some((span, message)) = crate::source_analysis::nested_hook(&program) {
                return Err(parse_failure(ddonirang_lang::ParseError { span, message }));
            }
            if let Some((span, message)) = crate::condition_hooks::unusable_condition(&program, &top_level_decl_names) {
                return Err(parse_failure(ddonirang_lang::ParseError { span, message }));
            }
            hook_warnings = crate::condition_hooks::shared_write_warnings(&program, &prepared, &top_level_decl_names);
            if let Some(lowered) = crate::condition_hooks::lower(&program, &prepared, &top_level_decl_names) {
                top_level_decl_names.extend(crate::condition_hooks::saved_names(&program, &prepared));
                authored_program = Some(Arc::new(std::mem::replace(&mut program, lowered)));
            }
        }
        let mut parse_warnings: Vec<DdnParseWarning> = report
            .warnings
            .into_iter()
            .map(|warning| DdnParseWarning {
                code: warning.code.to_string(),
                message: warning.message,
                span_start: warning.span.start,
                span_end: warning.span.end,
            })
            .collect();
        parse_warnings.extend(phase_diagnostics::collect(&program));
        // Setup declarations may be inside the authored setup body. The
        // world-write walker intentionally excludes local definitions.
        let source_program = authored_program.as_deref().unwrap_or(&program);
        let mut world = crate::branch_names::root_world_names(source_program);
        world.extend(top_level_decl_names.iter().cloned());
        for statement in &source_program.root_stmts {
            if let ddonirang_lang::Stmt::DeclBlock { items, .. } = statement {
                world.extend(items.iter().map(|item| item.name.clone()));
            }
        }
        for ddonirang_lang::TopLevelItem::SeedDef(seed) in &source_program.items {
            if !matches!(seed.seed_kind, ddonirang_lang::SeedKind::Semssi | ddonirang_lang::SeedKind::ValueFunc) {
                continue;
            }
            let Some(body) = &seed.body else { continue; };
            let mut local: std::collections::BTreeSet<_> = seed.params.iter().map(|pin| pin.pin_name.clone()).collect();
            for statement in &body.stmts {
                match statement {
                    ddonirang_lang::Stmt::Definition { name, .. } => { local.insert(name.clone()); }
                    ddonirang_lang::Stmt::Mutate { target, .. } => {
                        let ddonirang_lang::ExprKind::Var(name) = &target.kind else { continue; };
                        if world.contains(name) && local.contains(name) {
                            parse_warnings.push(DdnParseWarning {
                                code: "W_LOCAL_WRITE_SHADOW".into(),
                                message: format!("셈씨 안의 `{name}`{particle} 지역값입니다. 여기서 바꿔도 바깥의 `{name}`{particle} 그대로입니다.",
                                    particle = ddonirang_lang::name_particle(&name, "은")),
                                span_start: target.span.start, span_end: target.span.end,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        parse_warnings.extend(hook_warnings);
        enforce_regex_age_gate(&program, age_target)?;
        enforce_assertion_age_gate(&program, age_target)?;
        enforce_state_machine_age_gate(&program, age_target)?;
        enforce_quantifier_age_gate(&program, age_target)?;
        let ast_fields = collect_public_observation_fields(&program);
        if (first_callable_context.is_some()||public_callable_context.is_some()) && !ast_fields.is_empty() {
            return Err("E_MULTILANG_OBSERVATION_SCOPE_UNSUPPORTED: 첫 함수의 관찰 의존 공급 범위를 벗어났습니다".into());
        }
        let original_fields = if embedded.is_some() {
            ast_fields.iter().map(|field| {
                let (_, (start, end)) = original_location(field.name_span.start, field.name_span.end)
                    .filter(|(path, (start, end))| path == file_path && source.get(*start..*end) == Some(field.name.as_str()))
                    .ok_or("E_BOIM_SOURCE_REF_MISMATCH: 공개 관찰 필드를 사용자 원문 위치와 연결할 수 없습니다")?;
                Ok(OriginalObservationFieldRef { name: field.name.clone(), path: None, start, end })
            }).collect::<Result<Vec<_>, String>>()?
        } else if v25 {
            source_validation::original_public_observation_fields_v25(source, prepared, &ast_fields)?
        } else {
            scan_original_public_observation_fields(source)?
        };
        if original_fields.len() != ast_fields.len()
            || original_fields
                .iter()
                .zip(&ast_fields)
                .any(|(original, ast)| original.name != ast.name)
        {
            return Err(
                "E_BOIM_SOURCE_REF_MISMATCH: 공개 관찰 필드를 사용자 원문 위치와 연결할 수 없습니다"
                    .to_string(),
            );
        }
        let public_observation_source_refs = original_fields
            .into_iter()
            .zip(ast_fields)
            .map(|(original, ast)| (ast.id, original))
            .collect();
        let public_observation_logical_path =
            crate::logical_source_path::for_evidence(&program.origin.file_path)?;
        let ordinary_callable_admission_evidence =
            ddonirang_lang::validate_ordinary_callable_admission(&program)
                .map_err(|failure| failure.diagnostic_message())?;
        let mut functions = HashMap::new();
        let mut products = HashMap::new();
        let mut record_schemas = BTreeMap::new();
        let mut ordinary_overloads = HashMap::<String, Vec<SeedDef>>::new();
        let root_stmts = program.root_stmts.iter().filter(|stmt|
            !(identity_calculations.active() && matches!(stmt,Stmt::Definition{..}))).cloned().collect();
        for item in &program.items {
            let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
            if matches!(seed.seed_kind,SeedKind::Product|SeedKind::Schema(_)) {
                let name = seed.canonical_name.clone();
                if seed.seed_kind==SeedKind::Product {
                    record_schemas.insert(name.clone(), seed.params.iter().map(|field|
                        (field.pin_name.clone(), field.type_ref.clone())).collect());
                }
                products.insert(name, seed.clone());
                continue;
            }
            for surface in seed.callable_surface_names() {
                functions.insert(surface.clone(), seed.clone());
                if ddonirang_lang::is_v1_ordinary_callable(seed) {
                    ordinary_overloads
                        .entry(surface)
                        .or_default()
                        .push(seed.clone());
                }
            }
        }
        let mut derived_site=None;
        let derived_plan=Arc::new(persistent_dependencies::DerivedPlan::compile_with_site(&program,&mut derived_site).map_err(|message|{
            // Same code and text as before; only the source place is added.
            if let (true,Some(slot),Some((path,range)))=(v25,diagnostic_out.as_deref_mut(),
                derived_site.and_then(|span|original_location(span.start,span.end))) {
                *slot=Some(crate::preprocess::ExecutionDiagnostic{code:"E_PARSE",message:message.clone(),source_path:path,span:Some(range),
                    phase:"execution_parse",cause:None,offending_field:None,expected:None,actual:None});
            }
            message
        })?);
        let numeric_constraint_plan = if v25 {
            let mut numeric_failure=None;
            Some(Arc::new(crate::numeric_constraint_plan::NumericConstraintPlan::compile_with_host_diagnostic(&program,&top_level_decl_names,host_numeric_supply.as_ref(),&mut numeric_failure)
                .map_err(|error|{
                    if let (Some(slot),Some(mut diagnostic))=(diagnostic_out.as_deref_mut(),numeric_failure){
                        if let Some((start,end))=diagnostic.span{
                            if let Some((path, range)) = original_location(start, end) {
                                diagnostic = diagnostic.remap_source(path, range);
                            } else { diagnostic.span = None; }
                        }
                        let message=diagnostic.message.clone();*slot=Some(diagnostic);return message;
                    }
                    if let Some(slot) = diagnostic_out.as_deref_mut() {
                        if let Some(mut diagnostic) = crate::runtime_surface::generic_source_execution_diagnostic(
                            prepared, file_path, &error,
                        ) {
                            // Compiler byte ranges refer to the prepared source. Remap the
                            // two input locations independently; one must not overwrite the other.
                            let remap = |value: &mut crate::preprocess::ExecutionDiagnostic| {
                                if let Some((start, end)) = value.span {
                                    if let Some((path, range)) = original_location(start, end) {
                                        value.source_path = path;
                                        value.span = Some(range);
                                    } else {
                                        value.span = None;
                                    }
                                }
                            };
                            remap(&mut diagnostic);
                            if let Some(cause) = diagnostic.cause.as_deref_mut() {
                                remap(cause);
                            }
                            *slot = Some(diagnostic);
                            return error;
                        }
                    }
                    if error.starts_with("E_TYPE_MISMATCH:")
                        || error.starts_with("E_TUPLE_STATIC_SELECTION:")
                        || error.starts_with("E_SELECTION_BOUNDS:") {
                        // Preserve the established source diagnostic and exact
                        // selection span when that checker independently
                        // proves the same invalid source. Otherwise retain
                        // N1's fail-closed diagnostic; never turn it into Ok.
                        if let Some(slot)=diagnostic_out.as_deref_mut() {
                            if let Some(mut diagnostic)=crate::source_analysis::existing_static_rejection_diagnostic(&program,file_path,None) {
                                if let Some((start,end))=diagnostic.span {
                                    if let Some((path, range)) = original_location(start, end) {
                                        diagnostic = diagnostic.remap_source(path, range);
                                    } else { diagnostic.span = None; }
                                }
                                let message=diagnostic.message.clone();*slot=Some(diagnostic);message
                            } else {error}
                        } else {crate::source_analysis::existing_static_rejection(&program).unwrap_or(error)}
                    } else {error}
                })?))
        } else { None };
        let source_identity=format!("sha256:{}", crate::runtime_surface::sha256_hex(source.as_bytes()));
        let piecewise_calculations=Arc::new(super::piecewise_calculation::CheckedCalculations::compile(
            &program,numeric_constraint_plan.as_deref(),&source_identity)
            .map_err(|error|format_parse_error(&prepared,&error))?);
        let first_callable_canonical_source = first_callable_context.as_ref().map(|context|
            ddonirang_lang::canonicalizer::canonicalize_first_callable_registered_source(&program, context)
                .map_err(|e| format!("{}", e))).transpose()?;
        let public_callable_canonical_source=public_callable_context.as_ref().map(|context|ddonirang_lang::canonicalizer::canonicalize_public_callable_registered_source(&program,context).map_err(|error|error.to_string())).transpose()?;
        let legacy_original_prefix = if v25 {
            None
        } else if program.origin.source == source {
            Some((0, source.len()))
        } else {
            // A synthetic update can retain an exact prefix of the original
            // while normalization changes later tokens. Project only bytes
            // before the first difference and never guess across a rewrite.
            let wrapper = "매틱:움직씨 = {\n";
            program.origin.source.strip_prefix(wrapper).map(|body| {
                let unchanged = body.bytes().zip(source.bytes())
                    .take_while(|(left, right)| left == right).count();
                (wrapper.len(), unchanged)
            })
        };
        let legacy_comment_locations = if v25 {
            None
        } else {
            crate::preprocess::LegacyCommentLocations::from_sources(source, &program.origin.source)
                .map(Arc::new)
        };
        Ok(Self {
            legacy_comment_locations,
            legacy_replay_display_only: false,
            legacy_pack_display: false,
            legacy_unit_diagnostic: false,
            legacy_recording_root_once: false,
            legacy_original_prefix,
            compatibility_source_text:if !v25 && prepared==meta_parse.stripped {Some(Arc::from(source))}else{None},
            public_callable_context,public_callable_authored_owner:None,public_callable_canonical_source,
            source_identity,
            source_capture,
            temporary_source_profile,
            source_j1_profile: j1_profile,
            #[cfg(test)]
            english_trial: matches!(lesson, StandaloneLesson::EnglishShowTrial),
            linked_entry_source: embedded.as_ref().and_then(|(link, _, _)| link.linked_entry_source.clone()),
            linked_compiler_text: embedded.as_ref().map(|(link, _, _)| Arc::from(link.source.as_str())),
            embedded_gaji_canonical_source: embedded.as_ref().map(|(_, canonical, _)| canonical.clone()),
            embedded_gaji_reparseable_source: embedded.map(|(_, _, reparseable)| reparseable),
            first_callable_context,
            first_callable_authored_owner: None,
            first_callable_canonical_source,
            saved_project_sources: None,
            logic_source_scopes:None,
            nominal_constructors:BTreeMap::new(),
            registered_atom_literals:BTreeMap::new(),
            result_output_type_plan:None,
            temporary_registration:None,
            nominal_source_registration:None,
            temporary_subject_bootstrap:None,
            registered_nominal_catalog:None,
            registered_atom_contracts:Arc::new(Vec::new()),
            program,
            authored_program,
            functions,
            ordinary_overloads,
            ordinary_callable_admission_evidence,
            products,
            record_schemas,
            root_stmts,
            derived_plan,
            top_level_decl_names,
            root_world_names: Default::default(),
            hooked_seeds: Default::default(),
            root_branch_names: Default::default(),
            file_meta: meta_parse.meta,
            parse_warnings,
            configured_madi,
            public_observation_source_refs,
            public_observation_logical_path,
            numeric_constraint_plan,
            piecewise_calculations,
            identity_calculations,
            host_numeric_supply,
        })
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
    pub(crate) fn enable_legacy_unit_diagnostic(&mut self) {
        self.legacy_unit_diagnostic = self.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25;
    }

    pub(crate) fn enable_legacy_pack_display(&mut self) {
        self.legacy_pack_display = self.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25;
    }

    pub(crate) fn preserve_legacy_replay_display_boundary(&mut self) {
        self.legacy_replay_display_only = true;
    }

    pub(crate) fn preserve_legacy_recording_root(&mut self, source: &str) {
        // A synthetic update owns these statements in the regular compatibility
        // entry. Historical project recording ran their actual root only once.
        let stripped = split_file_meta(source).stripped;
        let authored_root = ddonirang_lang::parse_with_mode(
            &stripped, "<legacy-recording-root>", ParseMode::Strict,
        );
        self.legacy_recording_root_once = self.program.root_stmts.is_empty()
            && matches!(self.program.items.as_slice(), [ddonirang_lang::TopLevelItem::SeedDef(seed)]
                if seed.canonical_name == "매틱")
            && authored_root.is_ok_and(|root| {
                root.source_epoch == ddonirang_lang::SourceEpoch::PreV25
                    && root.items.is_empty()
                    && !root.root_stmts.is_empty()
                    && root.root_stmts.iter().all(|stmt| matches!(stmt, Stmt::Mutate { .. } | Stmt::Expr { .. } | Stmt::Show { .. }))
            });
    }

    pub(super) fn legacy_span_in_original(&self, span: ddonirang_lang::Span) -> Option<(usize, usize)> {
        let (offset, unchanged) = self.legacy_original_prefix?;
        let start = span.start.checked_sub(offset)?;
        let end = span.end.checked_sub(offset)?;
        (end <= unchanged).then_some((start, end))
    }

    pub fn parse_warnings(&self) -> &[DdnParseWarning] {
        &self.parse_warnings
    }

    pub(crate) fn entry_source_parse_warnings(&self) -> std::borrow::Cow<'_, [DdnParseWarning]> {
        let Some(link) = self.linked_entry_source()
            .filter(|_| self.embedded_gaji_canonical_source.is_some())
        else {
            return std::borrow::Cow::Borrowed(self.parse_warnings());
        };
        // An editor snapshot describes the submitted file. Warnings in
        // linked gaji code have their own locations and are not entry edits.
        std::borrow::Cow::Owned(self.parse_warnings.iter().filter_map(|warning| {
            let (path, span, _) = self.embedded_original_site(
                ddonirang_lang::Span::new(warning.span_start, warning.span_end),
            )?;
            (path == link.entry_path()).then(|| DdnParseWarning {
                span_start: span.start,
                span_end: span.end,
                ..warning.clone()
            })
        }).collect())
    }

    pub(crate) fn sealed_source_capture(&self) -> Option<&crate::source_snapshot_admission::SourceCapture> {
        self.source_capture.as_ref()
    }

    pub(crate) fn source_j1_profile(&self) -> Option<ddonirang_lang::ddl::CheckedJ1Profile> {
        self.source_j1_profile
    }

    pub(crate) fn temporary_source_context(&self) -> (&str, [&'static str; 2]) {
        (&self.public_observation_logical_path, self.temporary_source_profile)
    }

    pub(crate) fn linked_entry_source(&self) -> Option<&Arc<crate::local_project::LinkedEntrySource>> {
        self.linked_entry_source.as_ref()
    }

    pub(super) fn compiler_source_text(&self) -> Option<&str> {
        self.source_capture.as_ref().map(|capture| capture.text())
            .or(self.linked_compiler_text.as_deref())
    }

    pub(crate) fn embedded_original_site(
        &self, span: ddonirang_lang::Span,
    ) -> Option<(String, ddonirang_lang::Span, &str)> {
        self.embedded_gaji_canonical_source.as_ref()?;
        let link = self.linked_entry_source()?;
        let (path, mut original) = link.original_span(span).ok()?;
        let text = if path == link.entry_path() {
            let text = self.sealed_source_capture()?.text();
            let meta = split_file_meta(text);
            original.start = captured_source_offset(text, meta.meta_lines, original.start);
            original.end = captured_source_offset(text, meta.meta_lines, original.end);
            text
        } else {
            link.original_text(&path)?
        };
        text.get(original.start..original.end)?;
        Some((path, original, text))
    }

    pub(crate) fn entry_snapshot_read(&self) -> Result<crate::source_snapshot_admission::invocation_read::SourceSnapshotRead<'_>, String> {
        use crate::source_snapshot_admission::invocation_read::SourceSnapshotRead;
        if let Some(sources) = self.sealed_project_sources() {
            return Ok(SourceSnapshotRead::for_saved_entry(sources));
        }
        let entry = match (self.sealed_source_capture(), &self.linked_entry_source) {
            (Some(capture), _) => capture,
            (None, Some(source)) => source.capture()?,
            (None, None) => return Err("E_SOURCE_SNAPSHOT_ENTRY_REQUIRED: 봉인된 실제 입구 원문이 필요합니다".into()),
        };
        Ok(SourceSnapshotRead::new(entry))
    }

    pub(crate) fn sealed_project_sources(&self) -> Option<&crate::project_revision_envelope_supply::VerifiedSavedV25Sources> {
        self.saved_project_sources.as_deref()
    }

    pub(crate) fn nominal_source_registration(&self)->Option<&crate::authored_project::registration::nominal_source::RegisteredNominalSource>{
        self.nominal_source_registration.as_deref()
    }

    pub fn ordinary_callable_admission_evidence(
        &self,
    ) -> &[ddonirang_lang::OrdinaryCallableAdmissionEvidence] {
        &self.ordinary_callable_admission_evidence
    }

    /// 서로 다른 이름씨를 `==`·`!=`로 견준 자리. 검사의 안내에만 쓴다.
    pub(crate) fn distinct_nominal_comparisons(&self) -> &[(ddonirang_lang::Span, String, String)] {
        self.numeric_constraint_plan.as_ref().map_or(&[], |plan| plan.distinct_nominal_comparisons.as_slice())
    }

    pub(crate) fn canonical_program(&self) -> &CanonProgram {
        &self.program
    }

    /// Definitions that hold a lifecycle hook, each with whether the source calls it.
    /// A hook stands at the root or directly in the start of a work, and such a
    /// start is not called: it would work once for every call in a madi.
    pub(super) fn hooked_seeds(&self) -> &[(String, bool)] {
        self.hooked_seeds.get_or_init(|| {
            let seeds = || self.program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed);
            let hooked = seeds().filter(|seed| seed.body.as_ref().and_then(source_validation::first_lifecycle_hook).is_some())
                .map(|seed| seed.canonical_name.clone()).collect::<Vec<_>>();
            if hooked.is_empty() || self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Arc::new(Vec::new()); }
            let owner = seeds().flat_map(|seed| seed.callable_surface_names().into_iter().map(|surface| (surface, seed.canonical_name.clone())))
                .collect::<BTreeMap<_, _>>();
            let mut called = source_validation::source_calls::in_stmts(&self.program.root_stmts, &owner);
            for body in seeds().filter_map(|seed| seed.body.as_ref()) {
                called.extend(source_validation::source_calls::in_body(body, &owner));
            }
            Arc::new(hooked.into_iter().map(|name| { let is_called = called.contains(&name); (name, is_called) }).collect())
        })
    }

    /// Names that a branch or loop of the root body must not take as its own
    /// first binding: lifecycle bodies and derived bindings own them.
    pub(super) fn root_world_names(&self) -> &std::collections::BTreeSet<String> {
        self.root_world_names.get_or_init(|| Arc::new(crate::branch_names::root_world_names(&self.program)))
    }

    pub(super) fn root_branch_names(&self) -> &crate::branch_names::BranchNames {
        self.root_branch_names.get_or_init(|| Arc::new(crate::branch_names::BranchNames::of_root(&self.program)))
    }

    pub(crate) fn has_top_level_declaration(&self, name: &str) -> bool {
        self.top_level_decl_names.contains(name)
    }

    pub fn configured_madi(&self) -> Option<u64> {
        self.configured_madi
    }

    pub fn has_root_program(&self) -> bool {
        !self.root_stmts.is_empty()
    }

    /// The program as written, before `이 될때` is rewritten for execution.
    pub(crate) fn authored_program(&self) -> &CanonProgram { self.authored_program.as_deref().unwrap_or(&self.program) }

    pub fn canonical_ddn(&self) -> String {
        self.supplied_canonical_ddn().map(str::to_owned).unwrap_or_else(|| {
            ddonirang_lang::normalize(self.authored_program(), ddonirang_lang::NormalizationLevel::N1)
        })
    }

    pub(crate) fn canonical_ddn_for_reparsing(&self) -> String {
        self.public_callable_canonical_source.as_deref()
            .or(self.first_callable_canonical_source.as_deref())
            .or(self.embedded_gaji_reparseable_source.as_deref())
            .map(str::to_owned).unwrap_or_else(|| {
            ddonirang_lang::Normalizer::normalize_reparseable_source(self.authored_program(), ddonirang_lang::NormalizationLevel::N1)
        })
    }

    fn supplied_canonical_ddn(&self) -> Option<&str> {
        self.public_callable_canonical_source.as_deref()
            .or(self.first_callable_canonical_source.as_deref())
            .or(self.embedded_gaji_canonical_source.as_deref())
    }

    pub fn execution_mode_decision(&self) -> ddonirang_lang::ExecutionModeDecision {
        ddonirang_lang::decide_execution_mode(&self.program)
    }
}

#[cfg(test)]
impl DdnRunner {
    // A V25 root definition is local to the root body, not a persistent world resource.
    pub(crate) fn first_callable_root_value(&self) -> Value {
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&self.program, &world, &defaults, None,
            InputState::new(0, 0), 0, 0, None);
        context.tuple_type_plan = Rc::clone(&self.tuple_type_plan);
        let mut locals = ValueBindings::default();
        for statement in &self.program.root_stmts {
            context.eval_root_stmt(&mut locals, statement).unwrap();
        }
        locals.get("金額").expect("registered root value").clone()
    }
}

#[cfg(test)]
mod multilang_first_runtime_tests {
    use super::*;
    use crate::runtime_surface::DEFAULT_UPDATE_NAME;
    use crate::authored_project::{ProjectArtifact, SourceFile, SourceSnapshot};
    const ORIGINAL: &str = "(총액합하다=총액합하다) 드러냄.\n(금액:나눔수~에, 세액:나눔수~을~를) 총액합하다{총액합하기}:나눔수:셈씨 := { 총액합하다 <- 금액 + 세액. }.\n";
    const DDL: &str = "#!日本語\n(金額:有理数~に, 税額:有理数~を) 合計する:有理数:関数 :={...}.\n";
    const SOURCE: &str = "#!日本語\n金額 := (金額=(100,1) 有理数, 税額=(10,1) 有理数) 合計する.\n";

    fn original() -> ProjectArtifact {
        let created = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot { root_path: None,
            entry_path: "세금.ddn".into(), files: vec![SourceFile { path: "세금.ddn".into(), text: ORIGINAL.into() }] }, "세금".into()).unwrap();
        crate::authored_project::open(created.save().unwrap().as_bytes()).unwrap()
    }
    fn owner(original: &ProjectArtifact) -> Arc<crate::authored_project::FirstCallableAuthoredContext> {
        Arc::new(original.first_callable_registration_context(original.authored_identity.modules[0].id.as_str(),
            "세금.ddn", DDL, "세금.일본어.ddl", "language-profile:ja", 1).unwrap())
    }
    fn input() -> InputSnapshot {
        InputSnapshot { tick_id: 0, dt: Fixed64::from_i64(1), keys_pressed: 0, last_key_name: String::new(),
            pointer_x_i32: 0, pointer_y_i32: 0, ai_injections: Vec::new(), net_events: Vec::new(),
            frame_source: ddonirang_core::InputSource::Person, rng_seed: 0 }
    }
    fn value(source: &str, owner: Arc<crate::authored_project::FirstCallableAuthoredContext>) -> Value {
        let program = DdnProgram::from_first_callable_authored_source(source, "利用.ddn", owner.clone()).unwrap();
        assert!(Arc::ptr_eq(program.first_callable_authored_owner().unwrap(), &owner));
        assert_eq!(program.sealed_source_capture().unwrap().text(), source);
        assert_eq!(program.canonical_program().items.len(), 1);
        let canonical = program.canonical_ddn();
        assert!(canonical.starts_with("#!日本語\n") && !canonical.contains("총액합하다"));
        let again = DdnProgram::from_first_callable_authored_source(&canonical, "正本.ddn", owner.clone()).unwrap();
        assert_eq!(again.canonical_ddn(), canonical);
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        let output = runner.run_update(&NuriWorld::new(), &input(), &HashMap::new()).unwrap();
        assert!(!output.resources.contains_key("금액") && !output.resources.contains_key("세액"));
        runner.first_callable_root_value()
    }

    #[test]
    fn multilang_first_runtime_actual_registered_rational_call_and_required_rejections() {
        let original = original(); let owner = owner(&original);
        let actual = value(SOURCE, owner.clone());
        let exact = exact_numeric_from_value(&actual).unwrap().unwrap();
        assert_eq!(exact.value, BigRational::from_integer(BigInt::from(110)));
        let korean = format!("{}\n채비 {{ 금액 := (금액=(100,1) 나눔수, 세액=(10,1) 나눔수) 총액합하기. }}.",
            owner.compiler_context().original_public().directives.declaration_source);
        let korean = DdnProgram::from_v25_source(&korean, "사용.ddn").unwrap();
        let korean = DdnRunner::new(korean, DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(), &input(), &HashMap::new()).unwrap();
        assert_eq!(actual, korean.resources["금액"]);
        let fractions = SOURCE.replace("(100,1)", "(1,3)").replace("(10,1)", "(1,6)");
        let actual = value(&fractions, owner.clone());
        assert_eq!(exact_numeric_from_value(&actual).unwrap().unwrap().value, BigRational::new(BigInt::from(1), BigInt::from(2)));
        for invalid in [SOURCE.replace(", 税額=(10,1) 有理数", ""),
            SOURCE.replace("税額=(10,1)", "金額=(10,1)"),
            SOURCE.replace("(100,1) 有理数", "\"100\""), SOURCE.replace("合計する", "total")] {
            assert!(DdnProgram::from_first_callable_authored_source(&invalid, "利用.ddn", owner.clone()).is_err(), "{invalid}");
        }
    }

    #[test]
    fn multilang_first_runtime_real_project_module_owners_reopen_and_same_spelling_stay_distinct() {
        let original = original(); let first = owner(&original);
        let pin = first.pin_source_span("金額").unwrap();
        assert_eq!(pin.source_path, "세금.ddn");
        assert!(pin.source_text[pin.span.start..pin.span.end].starts_with("금액:나눔수"));
        let definition = first.definition_source_span();
        assert!(definition.source_text[definition.span.start..definition.span.end].contains("총액합하다"));
        let reopened = crate::authored_project::open(original.save().unwrap().as_bytes()).unwrap();
        let restored = owner(&reopened);
        assert_eq!(first.project_identity(), restored.project_identity());
        assert_eq!(first.module_identity(), restored.module_identity());
        assert_eq!(value(SOURCE, first.clone()), value(SOURCE, restored));
        let duplicate = original.duplicate().unwrap();
        let duplicate = crate::authored_project::open(duplicate.save().unwrap().as_bytes()).unwrap();
        let other = owner(&duplicate);
        assert_ne!(first.module_identity(), other.module_identity());
        assert_ne!(first.project_identity(), other.project_identity());
        assert_eq!(value(SOURCE, first), value(SOURCE, other));
        assert!(original.first_callable_registration_context("not-an-issued-module", "세금.ddn", DDL,
            "세금.일본어.ddl", "language-profile:ja", 1).is_err());
        let mut stale = original.clone(); stale.source_snapshot.files[0].text.push(' ');
        assert!(stale.first_callable_registration_context(stale.authored_identity.modules[0].id.as_str(), "세금.ddn", DDL,
            "세금.일본어.ddl", "language-profile:ja", 1).err().unwrap().contains("E_MULTILANG_ORIGINAL_CHECKSUM_STALE"));
    }

    #[test]
    fn multilang_first_runtime_analysis_stale_context_is_not_a_current_binding_or_profile() {
        use crate::source_analysis::*;
        let original = original(); let first = owner(&original); let other = owner(&original);
        const SOURCE: &str = "#!日本語\n金額 := (金額=(100,1) 有理数, 税額=(10,1) 有理数) 合計する.\n";
        let request = || SourceAnalysisRequest { source_text: SOURCE.into(), path: "利用.ddn".into(),
            analysis_generation: 7, source_profile_identity: "v1-core-v25".into() };
        let analysis = analyze_source_with_first_callable_context(request(), first.compiler_context().clone());
        assert_eq!(analysis.snapshot().outcome, "ACCEPTED", "{:?}", analysis.snapshot());
        assert!(analysis.is_current_for(SOURCE, 7, first.compiler_context()));
        assert!(!analysis.is_current_for(SOURCE, 8, first.compiler_context()));
        assert!(!analysis.is_current_for(&(SOURCE.to_owned()+" "), 7, first.compiler_context()));
        assert!(!analysis.is_current_for(SOURCE, 7, other.compiler_context()));
        let declaration = analysis.original_declaration().unwrap();
        assert_eq!(declaration.pin("金額").unwrap().pin_name, "금액");
        let missing = analyze_source(request());
        assert_eq!(missing.outcome, "UNSUPPORTED");
        assert_eq!(missing.diagnostics[0].code, "E_MULTILANG_CONTEXT_REQUIRED");
        assert!(resolve_supported_source_profile(Some("1")).is_err());
        assert!(DdnProgram::from_v25_source(SOURCE, "利用.ddn").err().unwrap().contains("E_MULTILANG_CONTEXT_REQUIRED"));
    }
}


#[cfg(test)]
mod r31_j1_runtime_tests{
    use super::*;
    fn input()->ddonirang_core::InputSnapshot{ddonirang_core::InputSnapshot{tick_id:0,dt:ddonirang_core::Fixed64::from_i64(1),keys_pressed:0,last_key_name:String::new(),pointer_x_i32:0,pointer_y_i32:0,ai_injections:vec![],net_events:vec![],frame_source:ddonirang_core::InputSource::Person,rng_seed:0}}
    #[test]
    fn english_show_trial_is_explicit_and_preserves_the_registered_lessons() {
        let run = |program, update_name: &str| {
            let result = DdnRunner::new(program, update_name)
                .run_update(&ddonirang_core::NuriWorld::new(), &input(), &std::collections::HashMap::new())
                .unwrap();
            assert_eq!(result.display_outputs.len(), 1);
            assert_eq!(result.display_outputs[0].text, "1");
        };
        let registered = |source, profile| {
            DdnProgram::from_supported_source_profile_with_mode(
                source, "main.ddn", ParseMode::Strict, profile,
            )
        };
        let ko = SupportedSourceProfile::V1CoreV25;
        let ja = SupportedSourceProfile::V1CoreV25JaBaseR1;
        let update = crate::runtime_surface::DEFAULT_UPDATE_NAME;
        run(registered("1 보여주기.", ko).unwrap(), update);
        run(registered("#!日本語\n1 表示.", ja).unwrap(), "実行");
        run(DdnProgram::from_english_show_trial("1 show.", "main.ddn").unwrap(), update);
        assert!(registered("1 show.", ko).is_err());
        assert!(registered("#!日本語\n1 show.", ja).is_err());
        for bad in ["1 show", "1 Show.", "1 showed.", "1 보여주기.", "1 表示.", "1 show. 1 show."] {
            assert!(DdnProgram::from_english_show_trial(bad, "main.ddn").is_err());
        }
    }

    #[test]
    fn english_second_lesson_has_ten_explicit_executable_examples() {
        use ddonirang_lang::runtime::Value;
        let examples: &[(&str, u64, &[&str])] = &[
            ("#!English\n1 show.", 1, &["1"]),
            ("#!English\n(3 + 4) show.", 1, &["7"]),
            ("#!English\nheight := 3.\nheight show.", 1, &["3"]),
            ("#!English\nheight := 3.\nheight <- height - 1.\nheight show.", 1, &["2"]),
            ("#!English\n(2.5) round show.", 1, &["3"]),
            ("#!English\n(number=2.56, decimals=1) round show.", 1, &["2.6"]),
            ("#!English\nlist[list[true, false], list[false, true]] show.", 1, &["list[list[true, false], list[false, true]]"]),
            ("#!English\nsetup { h := 4. }.\n(step) every { h <- h - 1. h show. }.", 1, &["3"]),
            ("#!English\nsettings { step_count: 3. }.\nsetup { h:integer := 4. }.\n(step) every { h <- h - 1. h show. }.", 3, &["3", "2", "1"]),
            ("#!English\nsetup {\n    bounce:rational := 0.8.\n    height:rational := 100.\n    velocity:rational := 0.\n}.\n(step) every {\n    velocity <- velocity - 1.\n    height <- height + velocity.\n    (height < 0) then {\n        height <- 0.\n        velocity <- 0 - velocity * bounce.\n    }.\n    height show.\n    velocity show.\n}.", 14, &["99", "-1", "97", "-2", "94", "-3", "90", "-4", "85", "-5", "79", "-6", "72", "-7", "64", "-8", "55", "-9", "45", "-10", "34", "-11", "22", "-12", "9", "-13", "0", "11.2"]),
        ];
        for &(source, steps, expected) in examples {
            let program = DdnProgram::from_english_show_trial(source, "lesson.ddn")
                .unwrap_or_else(|error| panic!("{source}: {error}"));
            if source.contains("setup { h") {
                assert!(program.top_level_decl_names.contains("h"), "{source}");
            }
            if source.contains("bounce:rational") {
                for name in ["bounce", "height", "velocity"] {
                    assert!(program.top_level_decl_names.contains(name), "{name}: {source}");
                }
            }
            assert_eq!(program.program.origin.source, source);
            if source.contains("step_count:") {
                assert_eq!(program.configured_madi(), Some(steps));
            }
            let mut runner = DdnRunner::new(program, crate::runtime_surface::DEFAULT_UPDATE_NAME);
            use ddonirang_core::Nuri;
            let mut world = ddonirang_core::platform::DetNuri::new();
            let mut observed = Vec::new();
            let mut visible = Vec::new();
            for tick in 0..steps {
                let mut frame = input();
                frame.tick_id = tick;
                let result = runner.run_update(world.world(), &frame, &std::collections::HashMap::new()).unwrap();
                observed.extend(result.display_outputs.iter().map(|row| row.text.clone()));
                let mut overrides = BTreeMap::new();
                crate::output_display::record_rational_overrides(
                    &mut overrides, &result.display_outputs, &result.rational_outputs, true, |_| None,
                );
                visible.extend(result.display_outputs.iter().map(|row| {
                    overrides.get(&(row.madi, row.line_no)).unwrap_or(&row.text).clone()
                }));
                world.apply_patch(&result.patch, tick, &mut ddonirang_core::signals::VecSignalSink::default());
            }
            if source.contains("list[") {
                assert_eq!(observed, ["차림[차림[참, 거짓], 차림[거짓, 참]]"]);
                let value = Value::List(vec![
                    Value::List(vec![Value::Bool(true), Value::Bool(false)]),
                    Value::List(vec![Value::Bool(false), Value::Bool(true)]),
                ]);
                assert_eq!(super::super::value_bridge::english_trial_display(&value), expected[0]);
            } else if source.contains("decimals=1") {
                assert_eq!(observed, ["13/5"], "{source}");
                assert_eq!(visible, expected, "{source}");
            } else if source.contains("bounce:rational") {
                assert_eq!(visible, expected, "{source}");
                assert_eq!(observed.last().map(String::as_str), Some("56/5"), "{source}");
            } else {
                assert_eq!(observed, expected, "{source}");
            }
        }
    }

    #[test]
    fn english_trial_checks_header_roles_and_named_arity() {
        let parse = |source: &str| DdnProgram::from_english_show_trial(source, "lesson.ddn");
        for bad in [
            "#!english\n1 show.", "#!日本語\n1 show.", "#!English\n1 보여주기.",
            "#!English\n(2.56, 1) round show.", "#!English\n(number=2.56, 1) round show.",
            "#!English\n(number=2.56, number=1) round show.",
            "#!English\n(number=2.56, missing=1) round show.", "#!English\nstep show.",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("#!English\n(decimals=1, number=2.56) round show.").is_ok());
        let lesson = parse("#!English\nsettings { guide: \"step_count: 80.\". step_count: 3. }.\n1 show.").unwrap();
        assert_eq!(lesson.configured_madi(), Some(3));
        assert_eq!(super::super::value_bridge::english_trial_display(&ddonirang_lang::runtime::Value::Bool(false)), "false");
    }

    #[test]fn r31_j1_actual_common_runtime_and_explicit_profile(){
        let raw="#!日本語\n(金額:有理数~に, 税額:有理数~を) 合計:有理数:関数 := { 合計 <- 金額 + 税額. }.\n実行:手続き := { ((税額=(3,1) 有理数, 金額=(12,1) 有理数) 合計) 表示. 真 表示. 偽 表示. }.";
        let profile=resolve_supported_source_profile(Some(ddonirang_lang::ddl::J1_SOURCE_PROFILE)).unwrap();
        let program=DdnProgram::from_supported_source_profile_with_mode(raw,"main.ddn",ParseMode::Strict,profile).unwrap();
        let result=DdnRunner::new(program,"実行").run_update(&ddonirang_core::NuriWorld::new(),&input(),&std::collections::HashMap::new()).unwrap();
        assert_eq!(result.display_outputs.iter().map(|r|r.text.as_str()).collect::<Vec<_>>(),vec!["15/1","真","偽"]);
        assert!(DdnProgram::from_supported_source_profile_with_mode(raw,"main.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25).is_err());
        assert!(DdnProgram::from_supported_source_profile_with_mode("実行:手続き := {}.","main.ddn",ParseMode::Strict,profile).is_err());
        assert!(resolve_supported_source_profile(Some(" v1-core-v25-ja-base-r1 ")).is_err());
        assert!(resolve_supported_source_profile(Some(" v1-core-v25 ")).is_ok());
    }
}

#[test]
fn numeric_rejection_keeps_original_utf8_span_in_run_summary() {
    use crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic;
    for (source, expected) in [
        ("값들:(나눔수)차림 := 차림[2.5, 4.0].\n(((값들) 합계) + 1) 보여주기.", (48, 68)),
        ("값들:(나눔수)차림 := 차림[2.5, 4.0].\r\n(((값들) 합계) + 1) 보여주기.", (49, 69)),
        ("((() 무작위) < 1) 보여주기.", (2, 14)),
        ("값:바른수 := 0.5.", (17, 20)),
        ("값들 := 차림[1, 2]. 값들[0.5] 보여주기.", (31, 34)),
    ] {
        let error = run_summary_from_supported_source_profile_diagnostic(
            source, "a.ddn", None, Some("v1-core-v25"),
        ).expect_err("invalid source");
        assert_eq!(error.code, "E_TYPE_MISMATCH", "{source}");
        assert_eq!(error.span, Some(expected), "{source}");
    }
}

#[cfg(test)]
mod r31_j1_same_attempt_diagnostic_tests{
    use super::*;
    #[test]fn r31_j1_actual_parse_error_keeps_code_span_path_and_cause(){
        let raw="#!日本語\n((金額=(4,1) 有理数） 倍) 表示.\n";
        let error=match DdnProgram::from_j1_source_with_mode_diagnostic(raw,"same-attempt.ddn",ParseMode::Strict,default_age_target()){
            Ok(_)=>panic!("fullwidth accepted"),Err(error)=>error,
        };
        let start=raw.find('）').unwrap();assert_eq!(error.code,"E_MULTILANG_FULLWIDTH_SYNTAX");assert_eq!(error.span,Some((start,start+3)));
        assert_eq!(error.source_path,"same-attempt.ddn");let cause=error.cause.unwrap();assert_eq!(cause.code,error.code);assert_eq!(cause.span,error.span);
        assert!(DdnProgram::from_j1_source_with_mode_diagnostic("#!日本語\n実行:手続き := { 真 表示. }.","valid.ddn",ParseMode::Strict,default_age_target()).is_ok());
    }
}

#[cfg(test)]
mod r31_j1_static_diagnostic_tests {
    use super::*;
    #[test]
    fn j1_lambda_numeric_rejection_keeps_its_source_diagnostic() {
        for (operation, expression, failing_source) in [
            ("거르기", "값 |-> 값 > 1", "값 |-> 값 > 1"),
            ("변환", "값 |-> 값 + 1", "값 + 1"),
            ("바꾸기", "값 |-> 값 + 1", "값 + 1"),
        ] {
            let input = format!(
                "#!日本語\n목록 := 列[1,2,3]. 결과 := (목록, ({expression})) {operation}. 결과 表示.\n",
            );
            let error = DdnProgram::from_j1_source_with_mode_diagnostic(
                &input, "lambda.ddn", ParseMode::Strict, default_age_target(),
            ).err().expect("unresolved numeric operands must be rejected");
            let start = input.find(failing_source).unwrap();
            assert_eq!(error.code, "E_TYPE_MISMATCH");
            assert_eq!(error.phase, "source_type_check");
            assert_eq!(error.source_path, "lambda.ddn");
            assert_eq!(error.span, Some((start, start + failing_source.len())));
        }
    }

    #[test]
    fn r31_j1_static_type_rejection_keeps_same_attempt_utf8_span() {
        let raw="#!日本語\r\n実行:手続き := { (真 + 1) 表示. }.";
        let typed=DdnProgram::from_j1_source_with_mode_diagnostic(raw,"edited.ddn",ParseMode::Strict,default_age_target()).err().expect("type mismatch");
        let original=DdnProgram::from_supported_source_profile_with_mode(raw,"edited.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25JaBaseR1).err().expect("same rejection");
        assert_eq!(typed.code,"E_CHECK_TYPE_MISMATCH");assert_eq!(typed.message,original);
        let start=raw.find('真').unwrap();assert_eq!(typed.span,Some((start,start+"真 + 1".len())));
        assert_eq!(typed.source_path,"edited.ddn");assert_eq!(typed.phase,"source_type_check");
        let valid="#!日本語\r\n実行:手続き := { 真 表示. }.";
        assert!(DdnProgram::from_j1_source_with_mode_diagnostic(valid,"valid.ddn",ParseMode::Strict,default_age_target()).is_ok());
    }
}

#[cfg(test)]
mod ko_same_attempt_diagnostic_tests {
    use super::*;
    #[test]
    fn generic_conflict_keeps_both_input_ranges_at_workbench_compiler_boundary() {
        let source = "(값씨:씨자리) 두고\n(첫값:값씨, 다음값:값씨) 먼저받기:값씨:셈씨 := { 먼저받기 <- 첫값. }.\n(30,\"센서\") 먼저받기 보여주기.\n";
        let error = DdnProgram::from_supported_source_profile_diagnostic(
            source, "generic.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25, default_age_target(),
        ).err().expect("conflicting generic inputs must fail");
        let first = source.find("30").unwrap();
        let second = source.find("\"센서\"").unwrap();
        assert_eq!(error.code, "E_GENERIC_UNIFY_CONFLICT");
        assert_eq!(error.phase, "source_type_check");
        assert_eq!(error.source_path, "generic.ddn");
        assert_eq!(error.span, Some((second, second + "\"센서\"".len())));
        let related = error.cause.as_deref().expect("first input range");
        assert_eq!(related.code, error.code);
        assert_eq!(related.span, Some((first, first + "30".len())));
        assert_eq!(related.source_path, error.source_path);
        let request = serde_json::json!({"source_text":source,"path":"generic.ddn",
            "analysis_generation":0,"source_profile_identity":"v1-core-v25"});
        let snapshot: serde_json::Value = serde_json::from_str(
            &crate::source_analysis::source_analysis_snapshot_json(&request.to_string()).unwrap(),
        ).unwrap();
        let diagnostics = snapshot["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0]["code"], error.code);
        assert_eq!(diagnostics[0]["span"]["start"], first);
        assert_eq!(diagnostics[0]["span"]["end"], first + "30".len());
        assert_eq!(diagnostics[1]["code"], error.code);
        assert_eq!(diagnostics[1]["span"]["start"], second);
        assert_eq!(diagnostics[1]["span"]["end"], second + "\"센서\"".len());
    }

    #[test]
    fn ko_admission_failure_is_not_fabricated_as_a_parser_span() {
        let source="#설명: 금지된 과거 머리\n4 보여주기.";
        let error=DdnProgram::from_supported_source_profile_diagnostic(source,"머리.또니",ParseMode::Strict,SupportedSourceProfile::V1CoreV25,default_age_target()).err().unwrap();
        assert!(error.message.contains("E_FRONTDOOR_LEGACY_HEADER_FORBIDDEN"));
        assert_eq!(error.span,None);assert!(error.cause.is_none());
    }
    #[test]
    fn ko_same_attempt_error_preserves_original_utf8_metadata_and_new_attempt() {
        let raw="기준값 := 4.\n결과 := 기준값 * 2.\n계산 결과 보여주기.\n";
        for prefix in ["", "#제목: 한글 머리\r\n", "#제목: 다른 판\n#메모: 두 머리\n"] {
            let source=format!("{prefix}{raw}");
            let error=DdnProgram::from_supported_source_profile_diagnostic(&source,"값과글.또니",ParseMode::Strict,SupportedSourceProfile::V1CoreV25,default_age_target()).err().expect("invalid sentence");
            let plain=DdnProgram::from_supported_source_profile_with_mode(&source,"값과글.또니",ParseMode::Strict,SupportedSourceProfile::V1CoreV25).err().unwrap();
            assert_eq!(error.message,plain);assert_eq!(error.code,"E_PARSE");
            let start=source.find("결과 보여주기").unwrap();assert_eq!(error.span,Some((start,start+"결과".len())));
            assert_eq!(error.source_path,"값과글.또니");assert_eq!(error.phase,"execution_parse");
            let cause=error.cause.unwrap();assert_eq!(cause.span,error.span);assert_eq!(cause.code,error.code);
        }
        assert!(DdnProgram::from_supported_source_profile_diagnostic("4 보여주기.","정상.또니",ParseMode::Strict,SupportedSourceProfile::V1CoreV25,default_age_target()).is_ok());
    }
}
