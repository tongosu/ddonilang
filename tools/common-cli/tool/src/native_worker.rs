//! Native framed Worker adapter. All evaluation belongs to runtime_surface.
use serde_json::{json, Value};
use std::io::{self, BufReader, Read};
use std::path::Path;
use crate::worker_protocol::{jsonrpc_result,jsonrpc_error,read_frame,write_frame};
use crate::native_run_request::{RunInputFlag, RunInputOptionError, RunInputOptions};

pub use crate::source_decoding::decode_source;
pub(crate) fn read_source(path:&str)->Result<String,String>{
    let mut bytes=Vec::new();
    let mut file=std::fs::File::open(path).map_err(|e|format!("파일 열기 실패: {e}"))?;
    file.read_to_end(&mut bytes).map_err(|e|format!("파일 읽기 실패: {e}"))?;
    decode_source(&bytes)
}
pub use crate::runtime_initial_state::parse_seed;
enum WorkerOptionsError {
    StandaloneWorker,
    Invalid(String),
}

impl From<String> for WorkerOptionsError {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}

fn options(args: &[String]) -> Result<RunInputOptions<'_>, WorkerOptionsError> {
    let mut out = RunInputOptions::default();
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 0;
    while index < args.len() {
        let (flag, inline) = args[index].split_once('=').map_or((args[index].as_str(), None), |(a,b)|(a,Some(b)));
        if args[index] == "worker" {
            return Err(WorkerOptionsError::StandaloneWorker);
        }
        let Some(kind) = RunInputFlag::from_name(flag) else {
            return Err(format!("E_CLI_OPTION_UNKNOWN {flag}: 공통 Worker에 아직 이관되지 않은 실행 옵션입니다").into());
        };
        if kind != RunInputFlag::State && !seen.insert(flag) {
            return Err(format!("E_CLI_OPTION_DUPLICATE {flag}").into());
        }
        let value = match inline {
            Some(value) if !value.is_empty() => value,
            Some(_) => return Err(format!("E_CLI_OPTION_VALUE_REQUIRED {flag}").into()),
            None => {
                index += 1;
                args.get(index).filter(|v|!v.is_empty() && !v.starts_with("--"))
                    .ok_or_else(||format!("E_CLI_OPTION_VALUE_REQUIRED {flag}"))?
            }
        };
        out.insert(kind, value, inline.is_some()).map_err(|error| match error {
            RunInputOptionError::InvalidMadi => format!("E_CLI_OPTION_VALUE_INVALID --madi={value}"),
            RunInputOptionError::InvalidValue(message) => message,
        })?;
        index += 1;
    }
    Ok(out.finish())
}
fn failure(code:i32,message:String)->Value{
    json!({"ok":false,"exit_code":code,"stdout":[],"stderr":message.lines().collect::<Vec<_>>()})
}
fn project_summary(summary:Value, include_view:bool)->Result<Value,String>{
    if summary.get("schema").and_then(Value::as_str)!=Some("ddn.ddonirang_tool.shared_run_summary.v1"){
        return Err("E_WORKER_SUMMARY_SCHEMA 공통 실행 결과 형식을 확인할 수 없습니다".into());
    }
    let lines=summary.get("output_log_texts").and_then(Value::as_array).ok_or("E_WORKER_SUMMARY_OUTPUT")?;
    if lines.iter().any(|v|!v.is_string()){return Err("E_WORKER_SUMMARY_OUTPUT".into());}
    let state_hash=summary.get("state_hash").filter(|v|v.is_string()).ok_or("E_WORKER_SUMMARY_STATE_HASH")?;
    let mut result=json!({"ok":true,"exit_code":0,"stdout":lines,"stderr":[],"state_hash":state_hash});
    for key in ["public_observation_trace_hash","source_path","source_profile_identity","parse_warnings"]{
        if let Some(value)=summary.get(key){result[key]=value.clone();}
    }
    if include_view {
        if let Some(view)=summary.pointer("/engine_state/view_meta") { result["view_meta"]=view.clone(); }
        if let Some(hash)=summary.get("view_hash") { result["view_hash"]=hash.clone(); }
    }
    // There is no legacy trace_hash in a shared summary. Never relabel an observation hash as one.
    Ok(result)
}
fn evaluate(path:&str,args:&[String],parsed:RunInputOptions<'_>,spawn:bool,include_view:bool)->Value{
    let source_path = match crate::logical_source_path::check_disk_source(Path::new(path)) {
        Ok(source_path) => source_path,
        Err(error) => return failure(1, error),
    };
    let Some(path) = source_path.to_str() else {
        return failure(1, format!("E_PROJECT_SOURCE_PATH 원문 경로가 UTF-8이 아닙니다. {}", source_path.display()));
    };
    if spawn {
        let exe=match std::env::current_exe(){Ok(exe)=>exe,Err(error)=>return failure(1,error.to_string())};
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("run-summary").arg(format!("--input-file={path}")).args(args);
        let output=match cmd.output(){Ok(output)=>output,Err(error)=>return failure(1,error.to_string())};
        if !output.status.success(){return failure(output.status.code().unwrap_or(-1),String::from_utf8_lossy(&output.stderr).into_owned());}
        return match serde_json::from_slice::<Value>(&output.stdout).map_err(|e|format!("E_WORKER_SUMMARY_DECODE {e}")).and_then(|summary|project_summary(summary,include_view)){Ok(result)=>result,Err(error)=>failure(1,error)};
    }
    let source=match read_source(path){Ok(source)=>source,Err(error)=>return failure(1,error)};
    let input_tape = match parsed.sam_path
        .map(|path|crate::input_tape::read_input_tape(Path::new(path))).transpose() {
        Ok(tape) => tape, Err(error) => return failure(1,error),
    };
    let summary = crate::native_run_request::execute_from_source(
        &source, path, parsed.requested_ticks, parsed.seed, parsed.source_profile,
        input_tape.as_ref(), &parsed.state_assignments, |resolved| {
            std::fs::read_to_string(resolved).map_err(|error|format!("E_INIT_STATE_FILE {} {}",resolved.display(),error))
        },
    );
    match summary.and_then(|summary|project_summary(summary,include_view)){
        Ok(result)=>result,Err(error)=>failure(1,error)
    }
}
fn handle(request: Value, public: bool) -> Value {
    let id=request.get("id").cloned().unwrap_or(Value::Null);
    if request.get("jsonrpc").and_then(Value::as_str)!=Some("2.0"){return jsonrpc_error(id,-32600,"jsonrpc=2.0 이어야 합니다");}
    let params=request.get("params");
    match request.get("method").and_then(Value::as_str){
        None=>jsonrpc_error(id,-32600,"method 누락"),
        Some("reset")=>{let empty=match params{None|Some(Value::Null)=>true,Some(Value::Array(v))=>v.is_empty(),Some(Value::Object(v))=>v.is_empty(),_=>false};if empty{jsonrpc_result(id,json!({}))}else{jsonrpc_error(id,-32602,"reset은 params를 받지 않습니다")}},
        Some("run_file")=>{
            let Some(params)=params.and_then(Value::as_object)else{return jsonrpc_error(id,-32602,"params는 객체여야 합니다")};
            let Some(path)=params.get("path").and_then(Value::as_str)else{return jsonrpc_error(id,-32602,"params.path 누락")};
            let args=match params.get("args"){
                None=>Vec::new(),Some(Value::Array(items))=>{let mut args=Vec::new();for value in items{let Some(text)=value.as_str()else{return jsonrpc_error(id,-32602,"params.args는 문자열 배열이어야 합니다")};args.push(text.to_string());}args},
                _=>return jsonrpc_error(id,-32602,"params.args는 배열이어야 합니다")
            };
            let parsed = match options(&args) {
                Ok(parsed) => Ok(parsed),
                Err(WorkerOptionsError::Invalid(message)) => Err(message),
                Err(WorkerOptionsError::StandaloneWorker) => {
                    return jsonrpc_error(id, -32602, "params.args에 worker는 허용되지 않습니다");
                }
            };
            let spawn = match params.get("mode") {
                None => false,
                Some(value) if value.as_str() == Some("inproc") => false,
                Some(value) if value.as_str() == Some("spawn") => true,
                Some(_) => return jsonrpc_error(id, -32602, "params.mode는 inproc|spawn 이어야 합니다"),
            };
            let include_view=match params.get("include_view_meta") {
                None=>false,Some(Value::Bool(value))=>*value,
                _=>return jsonrpc_error(id,-32602,"params.include_view_meta는 참거짓이어야 합니다")
            };
            let result = match parsed {
                Ok(_) if public && spawn => failure(2, "E_WORKER_MODE: 공개 Worker는 inproc 모드만 지원합니다".into()),
                Ok(parsed) if public && parsed.source_profile.is_none() => {
                    failure(2, "E_SOURCE_PROFILE_REQUIRED --source-profile".into())
                }
                Ok(parsed) => evaluate(path, &args, parsed, spawn, include_view),
                Err(message) => failure(2, message),
            };
            jsonrpc_result(id, result)
        },
        Some(_)=>jsonrpc_error(id,-32601,"지원하지 않는 method")
    }
}
#[cfg(feature = "internal-tools")]
pub fn run() -> Result<(), String> {
    run_stdio(false)
}

pub fn run_public() -> Result<(), String> {
    run_stdio(true)
}

fn run_stdio(public: bool) -> Result<(), String> {
    let input=io::stdin();let output=io::stdout();let mut reader=BufReader::new(input.lock());let mut writer=output.lock();
    while let Some(frame)=read_frame(&mut reader)?{
        let reply=match serde_json::from_slice::<Value>(&frame){Ok(request)=>handle(request, public),Err(error)=>jsonrpc_error(Value::Null,-32700,&format!("요청 파싱 실패: {error}"))};
        write_frame(&mut writer,&reply)?;
    }Ok(())
}
