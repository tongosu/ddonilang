//! Native CLI and framed Worker share initial-value decoding and runtime selection.
//! Callers retain argument handling and file-output protection; no evaluator lives here.
use std::path::Path;
use crate::input_tape::InputTape;

#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RunInputFlag {
    Madi,
    Seed,
    SourceProfile,
    Sam,
    State,
}

impl RunInputFlag {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "--madi" => Some(Self::Madi),
            "--seed" => Some(Self::Seed),
            "--source-profile" => Some(Self::SourceProfile),
            "--sam" => Some(Self::Sam),
            "--state" => Some(Self::State),
            _ => None,
        }
    }
}

#[doc(hidden)]
pub enum RunInputOptionError {
    InvalidMadi,
    InvalidValue(String),
}

#[doc(hidden)]
#[derive(Default)]
pub struct RunInputOptions<'a> {
    pub requested_ticks: Option<u32>,
    pub seed: u64,
    pub source_profile: Option<&'a str>,
    pub sam_path: Option<&'a str>,
    pub state_assignments: Vec<String>,
    spaced_state_assignments: Vec<String>,
}

impl<'a> RunInputOptions<'a> {
    pub fn insert(
        &mut self,
        flag: RunInputFlag,
        value: &'a str,
        inline: bool,
    ) -> Result<(), RunInputOptionError> {
        use crate::runtime_initial_state::{assignment_parts, parse_seed};
        use RunInputOptionError::{InvalidMadi, InvalidValue};
        match flag {
            RunInputFlag::Madi => {
                self.requested_ticks = if value == "configured" {
                    None
                } else {
                    Some(value.parse::<u32>().ok().filter(|ticks| *ticks > 0).ok_or(InvalidMadi)?)
                };
            }
            RunInputFlag::Seed => self.seed = parse_seed(value).map_err(InvalidValue)?,
            RunInputFlag::SourceProfile => self.source_profile = Some(value),
            RunInputFlag::Sam => self.sam_path = Some(value),
            RunInputFlag::State => {
                assignment_parts(value).map_err(InvalidValue)?;
                let target = if inline { &mut self.state_assignments } else { &mut self.spaced_state_assignments };
                target.push(value.to_owned());
            }
        }
        Ok(())
    }

    pub fn finish(mut self) -> Self {
        // The existing command applies inline assignments before spaced ones.
        self.state_assignments.append(&mut self.spaced_state_assignments);
        self
    }
}


/// Retain the existing CLI selection order: inline assignments, then spaced ones.
/// Validation stays with the entry point; never reinterpret duplicate-key precedence.
pub fn take_state_assignments(args: &mut Vec<String>) -> Vec<String> {
    let mut values = Vec::new();
    while let Some(index) = args.iter().position(|arg|arg.starts_with("--state=")) {
        values.push(args.remove(index)["--state=".len()..].to_string());
    }
    while let Some(index) = args.iter().position(|arg|arg == "--state") {
        let value = if index + 1 < args.len() { args.remove(index + 1) } else { String::new() };
        args.remove(index);
        if value.is_empty() { break; }
        values.push(value);
    }
    values
}

pub fn execute_from_source<F>(
    source: &str, path: &str, requested_ticks: Option<u32>, seed: u64,
    profile: Option<&str>, input_tape: Option<&InputTape>, state_assignments: &[String],
    read_state_file: F,
) -> Result<serde_json::Value, String>
where F: FnMut(&Path) -> Result<String, String> {
    execute(source,path,requested_ticks,seed,profile,input_tape,state_assignments,read_state_file,false)
}

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub fn execute_with_legacy_trace<F>(
    source:&str,path:&str,ticks:Option<u32>,seed:u64, tape:Option<&InputTape>,
    states:&[String], read_state_file:F,
) -> Result<serde_json::Value,String>
where F: FnMut(&Path) -> Result<String,String> {
    execute(source,path,ticks,seed,None,tape,states,read_state_file,true)
}

pub(crate) fn parse_initial_state<F>(
    path: &str, state_assignments: &[String], mut read_state_file: F,
) -> Result<std::collections::BTreeMap<String, crate::runtime_initial_state::InitialStateValue>, String>
where F: FnMut(&Path) -> Result<String, String> {
    use crate::runtime_initial_state::{assignment_parts,parse_value,parse_compatibility_fixed};
    let mut initial=std::collections::BTreeMap::new();
    let base=Path::new(path).parent().unwrap_or_else(||Path::new("."));
    for assignment in state_assignments {
        let (key,text)=assignment_parts(assignment)?;
        let mut numeric_gap=false;
        let value=parse_value(text,|text|{
            let legacy=parse_compatibility_fixed(text,|raw|raw.clamp(i64::MIN as i128,i64::MAX as i128)as i64);
            let checked=ddonirang_core::Fixed64::parse_decimal(text).map(|value|value.raw_i64());
            if legacy.is_some() && legacy!=checked{numeric_gap=true;None}else{legacy}
        },|file|{
            let file=Path::new(file);let resolved=if file.is_absolute(){file.to_path_buf()}else{base.join(file)};
            read_state_file(&resolved)
        })?;
        if numeric_gap{return Err("E_INITIAL_STATE_NUMERIC_POLICY_GAP: 기존 초기값 해석과 현행 수 계약의 raw 값이 달라 이 입력은 실행하지 않습니다".into());}
        initial.insert(key,value);
    }
    Ok(initial)
}

fn execute<F>(
    source: &str, path: &str, requested_ticks: Option<u32>, seed: u64,
    profile: Option<&str>, input_tape: Option<&InputTape>, state_assignments: &[String],
    read_state_file: F, legacy_trace: bool,
) -> Result<serde_json::Value,String>
where F: FnMut(&Path) -> Result<String,String> {
    #[cfg(not(all(not(target_arch="wasm32"),feature="internal-tools")))]
    let _ = legacy_trace;
    if !state_assignments.is_empty() {
        if profile.is_some(){return Err("E_INITIAL_STATE_CONTEXT_UNSUPPORTED: 초기 상태 인수는 기존 호환 원문의 새 실행에서만 사용합니다".into());}
        let initial = parse_initial_state(path, state_assignments, read_state_file)?;
        #[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
        if legacy_trace { return crate::runtime_surface::run_summary_with_legacy_cli_trace(
            source,path,requested_ticks,seed,input_tape,Some(&initial),None); }
        crate::runtime_surface::run_summary_from_source_with_initial_state(
            source,path,requested_ticks,seed,input_tape,&initial)
    }else{
        #[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
        if legacy_trace { return crate::runtime_surface::run_summary_with_legacy_cli_trace(
            source,path,requested_ticks,seed,input_tape,None,None); }
        match (profile, input_tape) {
        (Some(profile), Some(tape)) => crate::runtime_surface::run_summary_from_supported_source_profile_with_seed_and_input_tape(
            source, path, requested_ticks, Some(profile), seed, tape),
        (None, Some(tape)) => crate::runtime_surface::run_summary_from_source_with_seed_and_input_tape(
            source, path, requested_ticks, seed, tape),
        (Some(profile), None) => crate::runtime_surface::run_summary_from_supported_source_profile_with_seed(
            source, path, requested_ticks, Some(profile), seed),
        (None, None) => crate::runtime_surface::run_summary_from_source_with_seed(
            source, path, requested_ticks, seed),
    }}
}
