import {createWasmLoader} from '../wasm_runtime_loader.js';
const loader=createWasmLoader({modulePath:'./wasm/ddonirang_tool.js',artifactManifestRequired:true,requiredExports:['wasm_project_run_summary_json','authored_project_operation','DdnWasmVm']});
const parse=value=>typeof value==='string'?JSON.parse(value):value;
let vm=null,owner=null;
function retire(){vm?.free();vm=null;owner=null;}
function manifest(){const m=loader.getLastArtifactManifest();return {id:m.artifact_id,wasm:m.wasm_sha256,js:m.js_binding_sha256,fingerprint:loader.getLastArtifactFingerprint()};}
function stateResponse(state,summary={}) {
 const trace=state.public_observation_trace;return {...summary,recorded:true,output_rows:state.output_rows,runtime_output_log_texts:state.output_display.texts,runtime_state_hash:state.state_hash,runtime_engine_state:{observation_columns:state.observation_columns},project_observation_trace:trace,project_observation_trace_hash:state.public_observation_trace_hash,lock_sha256:trace.lock_identity||null};
}
function requestFromArchive(record){const source=record.source;return {schema:'ddn.virtual_project_source.v1',kind:'seamgrim.local_project_tree.v0',root_path:source.root_path,entry_path:source.entry_path,files:source.files.map(({path,text})=>({path,role:path===source.root_path?'root':path==='ddn.asset.json'?'asset_manifest':/\.(ddn|또니)$/u.test(path)?'ddn_source':'metadata',utf8_text:text}))};}
const matches=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
function inspect(api,raw){const record=parse(api.authored_project_operation('archived_project_inspect',raw));if(record.read_only!==true||record.execution_permitted!==false||record.write_permitted!==false)throw Error('저장본 열람 권한이 다릅니다.');return record;}
self.onmessage=async ({data})=>{
 const {ticket,action='run',request,raw,runId}=data;
 try{
  const api=await loader.ensureModule(),engine=manifest();let result;
  if(action==='engine'){self.postMessage({ticket,engine});return;}
  if(action==='inspect'){result=inspect(api,raw);self.postMessage({ticket,engine,archive:result});return;}
  if(action==='save'){
   if(!vm||owner?.runId!==runId)throw Error('현재 실행 기록을 다시 확인하세요.');
   const revision=Array.from(crypto.getRandomValues(new Uint8Array(32)),x=>x.toString(16).padStart(2,'0')).join('');
   const archived=vm.export_saved_project_artifact_json('',revision),record=inspect(api,archived);
   if(record.recorded_state_hash!==owner.stateHash||!matches(record.recorded_output.map(row=>row.text),owner.output))throw Error('저장본과 현재 실행이 다릅니다.');
   self.postMessage({ticket,engine,saved:archived,archive:record});return;
  }
  if(action==='reopen'){
   const archive=inspect(api,raw),source=requestFromArchive(archive);if(!source.files.some(f=>f.path==='data/물장부.csv')||!source.files.some(f=>f.path==='ddn.asset.json'))throw Error('물장부 저장본을 고르거나 옛 저장본 보기로 열어 주세요.');
   const revision=/^HistoryRevisionIdentity:([0-9a-f]+)$/u.exec(archive.recorded_revision)?.[1];if(!revision)throw Error('저장 판을 확인할 수 없습니다.');
   const candidate=api.DdnWasmVm.from_saved_project_artifact_json(raw,'',revision);let state;
   try{state=parse(candidate.get_state_json());if(state.state_hash!==archive.recorded_state_hash||!matches(state.output_display.texts,archive.recorded_output.map(row=>row.text)))throw Error('다시 읽은 실행 기록이 다릅니다.');}catch(e){candidate.free();throw e;}
   retire();vm=candidate;result=stateResponse(state);owner={runId:result.project_observation_trace.run_id,stateHash:result.runtime_state_hash,output:result.runtime_output_log_texts};self.postMessage({ticket,engine,request:source,result,archive});return;
  }
  if(action!=='run')throw Error('알 수 없는 작품 동작');
  retire();const summary=parse(api.wasm_project_run_summary_json(JSON.stringify(request),'',false,false));
  // Keep the established admission and failure diagnostics. For a successful
  // calculation create an authored VM in the same explicit action; the visible
  // record and any subsequent save are taken from this exact VM, not the summary.
  if(!summary.output_rows?.[0]?.cells?.length){self.postMessage({ticket,engine,result:summary});return;}
  const snapshot={root_path:request.root_path,entry_path:request.entry_path,files:request.files.map(f=>({path:f.path,text:f.utf8_text}))};
  const authored=api.authored_project_operation('create',JSON.stringify({source_profile:'v1-core-v25',module_name:'',source_snapshot:snapshot}));
  vm=api.DdnWasmVm.from_authored_project_json(authored);vm.configure_project_assets(JSON.stringify(request));const state=parse(vm.step_one());result=stateResponse(state,summary);
  if(result.runtime_state_hash!==summary.runtime_state_hash||!matches(result.runtime_output_log_texts,summary.runtime_output_log_texts)||!matches(result.output_rows,summary.output_rows)){retire();throw Error('실행과 저장할 기록의 결과가 다릅니다.');}
  owner={runId:result.project_observation_trace.run_id,stateHash:result.runtime_state_hash,output:result.runtime_output_log_texts};self.postMessage({ticket,engine,result});
 }catch(error){let diagnostic;try{diagnostic=JSON.parse(String(error))}catch{const message=String(error?.message??error),code=/^(E_[A-Z0-9_]+):/u.exec(message)?.[1]??error?.code??'E_WATERLEDGER_EXECUTION';diagnostic={code,message};}self.postMessage({ticket,diagnostic});}
};
