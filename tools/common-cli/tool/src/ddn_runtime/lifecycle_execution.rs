//! Compatibility lifecycle execution. Source definitions own the registry;
//! active indices are candidates until the actual resulting world is accepted.
use super::*;
use ddonirang_core::Nuri;
use crate::runtime_lifecycle::{LifecycleFamily, LifecycleTransitionVerb,
    LifecycleView, LifecycleSelectionError};

type Active = (Option<usize>, Option<usize>);

#[derive(Clone, Default)]
pub(super) struct CompatibilityLifecycle {
    pan: Vec<Body>,
    madang: Vec<Body>,
    pan_names: BTreeMap<String, usize>,
    madang_names: BTreeMap<String, usize>,
    pub(super) active: Active,
}

impl CompatibilityLifecycle {
    pub(super) fn from_program(program: &CanonProgram) -> Self {
        let mut result=Self::default();
        if program.source_epoch!=ddonirang_lang::SourceEpoch::PreV25 {return result;}
        for stmt in &program.root_stmts {
            let Stmt::LifecycleBlock{name,kind,body,..}=stmt else {continue;};
            let (units,names)=match kind {
                ddonirang_lang::ast::LifecycleUnitKind::Pan=>(&mut result.pan,&mut result.pan_names),
                ddonirang_lang::ast::LifecycleUnitKind::Madang=>(&mut result.madang,&mut result.madang_names),
            };
            if let Some(name)=name {names.insert(name.clone(),units.len());}
            units.push(body.clone());
        }
        result
    }
    pub(super) fn has_units(&self)->bool {!self.pan.is_empty()||!self.madang.is_empty()}
}

pub(super) struct PendingLifecycleCommit {
    expected_world: ddonirang_core::platform::StateHash,
    pub(super) previous_keys:Option<u64>,
    madi: u64,
    pub(super) active: Active,
}

impl PendingLifecycleCommit {
    pub(super) fn verify_world(&self, world: &NuriWorld, madi: u64) -> Result<(), String> {
        if self.madi != madi || self.expected_world != world.state_hash() {
            return Err("E_RUNTIME_LIFECYCLE_COMMIT_MISMATCH: 전환 후보와 확정할 실행 세계가 다릅니다".into());
        }
        Ok(())
    }
}

impl DdnRunner {
    pub(crate) fn has_compatibility_finish_hook(&self)->bool {
        self.program.program.source_epoch==ddonirang_lang::SourceEpoch::PreV25
            && self.program.program.root_stmts.iter().any(|stmt|matches!(stmt,
                Stmt::Hook{kind:ddonirang_lang::HookKind::End,..}))
    }
    /// Internal Rust host seam, not a serialized receipt or authority token.
    pub fn has_pending_lifecycle_commit(&self)->bool {self.lifecycle_pending.is_some()}

    /// Accept only this runner's candidate, after its patch was applied to the
    /// actual candidate world. No UI JSON can issue an active-unit identity.
    pub fn commit_lifecycle_world(&mut self,world:&NuriWorld,madi:u64)->Result<(),String> {
        if let Some(pending)=self.lifecycle_pending.take() {
            if let Err(error) = pending.verify_world(world, madi) {
                if let Some(previous)=pending.previous_keys{self.prev_keys_pressed=previous;}
                return Err(error);
            }
            self.lifecycle_active=pending.active;
        }
        Ok(())
    }

    pub fn discard_lifecycle_candidate(&mut self) {
        if let Some(pending)=self.lifecycle_pending.take(){
            if let Some(previous)=pending.previous_keys{self.prev_keys_pressed=previous;}
        }
    }

    pub(crate) fn validate_lifecycle_source_replacement(&self)->Result<(),String> {
        if self.lifecycle_active.0.is_some() || self.lifecycle_active.1.is_some() || self.lifecycle_pending.is_some() {
            return Err("E_RUNTIME_LIFECYCLE_RESTART_REQUIRED: 판·마당을 실행한 뒤에는 명시적으로 초기화하고 원문을 바꾸세요".into());
        }
        Ok(())
    }

    pub(super) fn staged_lifecycle_candidate(world:&NuriWorld,patch:&Patch,madi:u64,active:Active)->PendingLifecycleCommit {
        let mut candidate=ddonirang_core::platform::DetNuri::new();
        *candidate.world_mut()=world.clone();
        let mut sink=ddonirang_core::signals::VecSignalSink::default();
        candidate.apply_patch(patch,madi,&mut sink);
        PendingLifecycleCommit{expected_world:candidate.world().state_hash(),madi,active,previous_keys:None}
    }

    /// World-only snapshots do not carry the active unit. Until a checked
    /// continuation contract supplies it, reject restoration before mutation.
    pub(crate) fn validate_lifecycle_restore(&self)->Result<(),String> {
        if self.program.program.root_stmts.iter().any(|stmt|matches!(stmt,Stmt::LifecycleBlock{..})) {
            return Err("E_RUNTIME_LIFECYCLE_RESTORE_UNSUPPORTED: 판·마당 전환 문맥을 담지 않은 세계만으로 이어 실행할 수 없습니다".into());
        }
        Ok(())
    }
}

fn code(verb:LifecycleTransitionVerb,reason:&str)->&'static str {
    use LifecycleTransitionVerb::*;
    match (verb,reason) {
        (Start,"arity")=>"E_RUNTIME_LIFECYCLE_START_TARGET_ARITY",
        (Next,"arity")=>"E_RUNTIME_LIFECYCLE_NEXT_TARGET_ARITY",
        (Call,"arity")=>"E_RUNTIME_LIFECYCLE_CALL_TARGET_ARITY",
        (Start,"unknown")=>"E_RUNTIME_LIFECYCLE_START_TARGET_UNKNOWN",
        (Next,"unknown")=>"E_RUNTIME_LIFECYCLE_NEXT_TARGET_UNKNOWN",
        (Call,"unknown")=>"E_RUNTIME_LIFECYCLE_CALL_TARGET_UNKNOWN",
        (Start,"conflict")=>"E_RUNTIME_LIFECYCLE_START_TARGET_FAMILY_CONFLICT",
        (Next,"conflict")=>"E_RUNTIME_LIFECYCLE_NEXT_TARGET_FAMILY_CONFLICT",
        (Call,"conflict")=>"E_RUNTIME_LIFECYCLE_CALL_TARGET_FAMILY_CONFLICT",
        (Start,"ambiguous")=>"E_RUNTIME_LIFECYCLE_START_TARGET_FAMILY_AMBIGUOUS",
        (Next,"ambiguous")=>"E_RUNTIME_LIFECYCLE_NEXT_TARGET_FAMILY_AMBIGUOUS",
        (Call,"ambiguous")=>"E_RUNTIME_LIFECYCLE_CALL_TARGET_FAMILY_AMBIGUOUS",
        _=>unreachable!("internal lifecycle reason"),
    }
}

impl EvalContext<'_> {
    pub(super) fn eval_compatibility_lifecycle(&mut self,locals:&HashMap<String,Value>,func:&str,args:Vec<Value>)->Result<Value,EvalError> {
        let verb=match func {
            "시작하기"=>LifecycleTransitionVerb::Start,
            "넘어가기"=>LifecycleTransitionVerb::Next,
            "불러오기"=>LifecycleTransitionVerb::Call,
            _=>unreachable!("checked lifecycle callable"),
        };
        if args.len()>1 {return Err(EvalError::Lifecycle{code:code(verb,"arity"),message:format!("{} 전환 대상 인자 개수 오류: 기대=0또는1 실제={}",verb.as_korean(),args.len())});}
        let target=match args.first() {
            None=>None,
            Some(Value::String(value))=>Some(value.as_str()),
            Some(value)=>return Err(EvalError::Lifecycle{code:"E_RUNTIME_TYPE_MISMATCH",message:format!("전환 대상은 글이어야 합니다. 기대=글 실제={}",ddonirang_lang::runtime::value_type_name(value))}),
        };
        if self.owns_pure_local_bindings() {return Err(EvalError::Lifecycle{code:"E_RUNTIME_LIFECYCLE_CONTEXT",message:"순수 호출 안에서 판·마당의 실행 상태를 바꿀 수 없습니다".into()});}
        let units=&self.compatibility_lifecycle;
        let selection=LifecycleView{
            lifecycle_pan_name_to_index:&units.pan_names,
            lifecycle_madang_name_to_index:&units.madang_names,
            pan_count:units.pan.len(),madang_count:units.madang.len(),
            lifecycle_active_pan:units.active.0,lifecycle_active_madang:units.active.1,
        }.select(verb,target).map_err(|error|match error {
            LifecycleSelectionError::Unknown{target,family,..}=>EvalError::Lifecycle{code:code(verb,"unknown"),message:format!("선언된 {family} 전환 대상을 찾을 수 없습니다: {target}")},
            LifecycleSelectionError::FamilyConflict{target,hint_family,declared_family,..}=>EvalError::Lifecycle{code:code(verb,"conflict"),message:format!("전환 대상의 종류가 다릅니다: {target} (힌트={hint_family} 선언={declared_family})")},
            LifecycleSelectionError::Ambiguous{target,..}=>EvalError::Lifecycle{code:code(verb,"ambiguous"),message:format!("판과 마당을 구별할 수 없는 전환 대상입니다: {target}")},
        })?;
        if let Some(selection)=selection {
            if selection.activate {
                match selection.family {LifecycleFamily::Pan=>self.compatibility_lifecycle.active.0=Some(selection.index),LifecycleFamily::Madang=>self.compatibility_lifecycle.active.1=Some(selection.index)}
            }
            let body=match selection.family {LifecycleFamily::Pan=>&self.compatibility_lifecycle.pan,LifecycleFamily::Madang=>&self.compatibility_lifecycle.madang}[selection.index].clone();
            let mut scope=locals.clone();
            match self.eval_body_unscoped(&mut scope,&body)? {
                FlowControl::Continue=>{},
                _=>return Err(EvalError::Lifecycle{code:"E_RUNTIME_LIFECYCLE_CONTROL_FLOW",message:"판·마당 전환 본문에서 바깥 호출로 제어를 넘길 수 없습니다".into()}),
            }
        }
        Ok(Value::None)
    }
}
