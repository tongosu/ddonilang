import {canUseCourseEngine, canUseCourseSession} from "./course_engine_profile.mjs";
import { nativeSourceRequest } from './native_source_transport.js';

import {createInitializationObserver,RUNTIME_MAIN_MODULE_ID,RUNTIME_MODULE_IDS} from './runtime_initialization.js';
const SESSION_METHODS = ["updateLogic", "configureProjectAssetsBinary", "reset", "getStateJson", "step", "setParam", "exportSavedProjectArtifact", "saveNativeCheckpoint", "close"];
const ADAPTER_METHODS = [
  "authoredProjectOperation",
  "observeMathNotebook",
  "observeAlgebraProject",
  "compareGeneralOriginalRecording",
  "bindLogicalSource",
  "verifyAssumptionSource",
  "canonMaegimPlan", "sourceAnalysis", "moduleDirectiveAnalysis", "sharedCompletion",
  "runSummaryWithSourceProfile", "planGajiExtraction", "projectSourceSha256",
  "exportInputTapeV1", "runSummaryWithTapeV1",
  "replayLogicalInput",
  "recordFiniteInput",
  "bindManipulationSource", "replayManipulationInput",
  "manipulationValueRaw",
  "buildLocalGajiArtifact", "planGajiLifecycle", "projectGraph", "projectSymbols",
  "prepareProjectLink", "planProjectEdit", "projectGajiLock", "publishLocalGotgan",
  "searchLocalGotgan",
];

function runtimeError(message, code = "E_EXECUTION_CANCELLED") {
  const error = new Error(message);
  error.code = code;
  return error;
}

// This existing API throws Rust ExecutionDiagnostic JSON as its machine payload.
// Decode that payload only for its captured request, never positions from prose.
function machineDiagnostic(message,wireCode) {
  let value;try{value=JSON.parse(message);}catch{return null;}
  if(!value||typeof value!=='object'||Array.isArray(value)
      ||typeof value.code!=='string'||!/^E_[A-Z0-9_]+$/u.test(value.code)
      ||typeof value.message!=='string'||typeof value.phase!=='string'
      ||typeof value.source_path!=='string'||!Object.hasOwn(value,'source_span')
      ||(wireCode!==null&&wireCode!==undefined&&wireCode!==value.code))return null;
  return value;
}
function actualSourceDiagnostic(value,context) {
  if(!value||!context?.has(value.source_path))return null;
  const span=value.source_span;
  if(span!==null&&(!span||!Number.isSafeInteger(span.start)||!Number.isSafeInteger(span.end)
      ||span.start<0||span.end<span.start||span.end>context.get(value.source_path)))return null;
  return value;
}
function capturedDiagnosticContext(operation,request) {
  if(operation==='createSession'&&!request?.projectRuntimeArtifactText
      &&typeof request?.ddnSourceText==='string'&&typeof request.sourcePath==='string'&&request.sourcePath)
    return new Map([[request.sourcePath,new TextEncoder().encode(request.ddnSourceText).byteLength]]);
  if(operation==='runSummaryWithSourceProfile'&&typeof request?.sourceText==='string')
    return new Map([[String(request.sourcePath??'lesson.ddn'),new TextEncoder().encode(request.sourceText).byteLength]]);
  let snapshot;
  try {
    if(operation==='createSession'&&typeof request?.projectRuntimeArtifactText==='string'){
      const artifact=JSON.parse(request.projectRuntimeArtifactText);
      if(artifact.source_profile!==request.sourceProfileIdentity)return null;
      snapshot=artifact.source_snapshot;
    } else if(operation==='authoredProjectOperation'){
      const op=request?.operation;
      if(!['create','update','source_probe','source_prepare','public_callable_source_prepare','public_callable_source_run','linked_callable_source_run'].includes(op))return null;
      const input=JSON.parse(request.text);
      if(op==='public_callable_source_prepare'||op==='linked_callable_source_run'){
        snapshot=JSON.parse(input.consumer_project_json_utf8).source_snapshot;
      }else if(op==='public_callable_source_run'){
        const artifact=JSON.parse(input.source_artifact_utf8);
        if(artifact.schema!=='ddn.source_only_project_artifact.v1')return null;
        const payload=JSON.parse(artifact.project_payload_utf8);
        if(!['ddn.saved_runtime_project.v2','ddn.saved_runtime_project.v4'].includes(payload.schema))return null;
        snapshot=JSON.parse(payload.authored_project_json_utf8).source_snapshot;
      }else{
        snapshot=['create','update'].includes(op)?input.source_snapshot:JSON.parse(input.artifact_json_utf8).source_snapshot;
      }
    }
  }catch{return null;}
  if(!Array.isArray(snapshot?.files)||snapshot.files.length===0)return null;
  const rows=new Map();
  for(const file of snapshot.files){
    if(typeof file?.path!=='string'||!file.path||typeof file.text!=='string'||rows.has(file.path))return null;
    rows.set(file.path,new TextEncoder().encode(file.text).byteLength);
  }
  // This is request custody only. The Rust producer still admits the actual
  // profile, source, Definition/Pin, error and span; JSON is not a permit.
  return rows;
}

// Every WASM entry (including constructor, reset and receipt generation) runs
// outside the UI thread. Cancellation terminates that execution context; it
// never substitutes a partial JS result for an authoritative WASM frame.
let nextRuntimeInstance=1;
export class WorkerRuntimeAdapter {
  constructor({ workerFactory = generation => {const url=new URL('./runtime_worker.js',import.meta.url);url.searchParams.set('runtime_epoch',String(generation));return new Worker(url,{type:'module'});} } = {}) {
    this.workerFactory = workerFactory;
    this.runtimeInstance="runtime:"+nextRuntimeInstance++;
    this.initializationObservers=new Set();this.initializationState=null;this.initializationFlight=null;this.liveSessions=new Set();
    this.worker = null;
    this.nativeBranchLeases = new Set();
    this.pendingNativeAcquisitions = new Map();
    this.ownedAcquisitions=0;this.retirements=new Map();this.cleanupErrors=[];
    this.generation = 0;
    this.nextId = 1;
    this.pending = new Map();
    globalThis.addEventListener?.('pagehide',()=>{
      if(!this.nativeBranchLeases.size&&!this.ownedAcquisitions&&!this.pendingNativeAcquisitions.size)return;
      // Page teardown cannot await a dedicated Worker. These exact live child
      // locators are closed by the same serialized Native owner after any
      // already submitted execution; keepalive is transport, never a grant.
      for(const lease of this.nativeBranchLeases)nativeSourceRequest('readonly_branch_close',lease.authored,lease.binding,{keepalive:true}).catch(()=>{});
      this.nativeBranchLeases.clear();
      this.initializationState=null;this.liveSessions.clear();for(const observer of this.initializationObservers)observer.clear();
      for(const entry of this.pendingNativeAcquisitions.values())
        nativeSourceRequest('readonly_branch_cancel_acquire',entry.authored,{acquisition_key:entry.acquisitionKey},{keepalive:true}).catch(()=>{});
      this.pendingNativeAcquisitions.clear();
      const worker=this.worker;this.worker=null;this.generation++;
      for(const pending of this.pending.values())pending.reject(runtimeError('페이지를 닫아 실행 문맥을 폐기했습니다.'));
      this.pending.clear();worker?.terminate();
    },{once:true});
  }

  observeInitialization(options){return createInitializationObserver(this,options);}
  publishInitialization(id,pending,value){
    if(!RUNTIME_MODULE_IDS.includes(value.moduleId)||!['loading','ready','failed'].includes(value.status))return;
    const state={...value,schema:'seamgrim.runtime_initialization.v1',requestId:id,runtimeInstance:this.runtimeInstance,workerGeneration:this.generation};
    this.initializationState=state;
    for(const [observer,context] of pending.captures??[])try{observer.accept(state,context);}catch{}
  }
  initializeModule({moduleId=RUNTIME_MAIN_MODULE_ID,retryFailedRequestId=null}={}){
    if(!RUNTIME_MODULE_IDS.includes(moduleId))return Promise.reject(runtimeError('지원하지 않는 실행 모듈입니다.','E_RUNTIME_MODULE_UNSUPPORTED'));
    if(this.initializationFlight){
      for(const [id,pending] of this.pending){
        if(pending.initializing&&pending.moduleId===moduleId){
          const captures=new Map([...this.initializationObservers].map(observer=>[observer,observer.capture()]));
          const changed=captures.size!==pending.captures.size||[...captures].some(([observer,value])=>{const before=pending.captures.get(observer);return before?.key!==value?.key||before?.epoch!==value?.epoch;});
          pending.captures=captures;
          if(changed&&this.initializationState?.status==='loading')this.publishInitialization(id,pending,this.initializationState);
        }
      }
      return this.initializationFlight;
    }
    if(retryFailedRequestId!==null){
      if(this.initializationState?.status!=='failed'||this.initializationState.requestId!==retryFailedRequestId||this.initializationState.moduleId!==moduleId)return Promise.reject(runtimeError('이전 초기화 실패입니다.','E_RUNTIME_INITIALIZATION_STALE'));
      if(this.liveSessions.size||this.pending.size)return Promise.reject(runtimeError('진행 중인 실행을 먼저 마쳐 주세요.','E_RUNTIME_INITIALIZATION_BUSY'));
      this.cancelExecution('실패한 모듈 초기화를 명시적으로 다시 시도합니다.');
    }
    const flight=Promise.resolve().then(()=>this.request('initializeModule',[{moduleId}]));this.initializationFlight=flight;
    void flight.finally(()=>{if(this.initializationFlight===flight)this.initializationFlight=null;}).catch(()=>{});return flight;
  }
  ensureWorker() {
    if (this.worker) return this.worker;
    const worker = this.workerFactory(this.generation);
    this.worker = worker;
    worker.addEventListener('message',({data})=>{
      if(data?.kind==='engineDownload'){
        const active=this.initializationState;
        if(this.worker===worker&&active?.status==='loading'&&this.pending.has(active.requestId))
          globalThis.dispatchEvent?.(new CustomEvent('seamgrim:engine-download',{detail:data}));
        return;
      }
      if(data?.kind!=='nativeBranchAcquisition')return;
      const cancelled=this.worker!==worker;
      if(!cancelled)this.pendingNativeAcquisitions.set(data.acquisitionKey,data);
      worker.postMessage({kind:'nativeBranchAcquisitionAck',acquisitionKey:data.acquisitionKey,cancelled});
    });
    worker.onmessage = ({ data }) => {
      if (this.worker !== worker) return;
      const pending = this.pending.get(data?.id);
      if (!pending) return;
      if(data.initialization){this.publishInitialization(data.id,pending,data.initialization);return;}
      if (data.stepSource) {
        pending.onStepSource?.(data.stepSource);
        return;
      }
      this.pending.delete(data.id);
      if (data.ok) pending.resolve(data.value);
      else {
        const message = String(data.error?.message ?? "실행 작업에 실패했습니다.");
        // Preserve product diagnostics. A delivered product error is not a Worker failure.
        const machine=machineDiagnostic(message,data.error?.code);
        const diagnostic=actualSourceDiagnostic(machine,pending.diagnosticContext);
        const code = machine?.code ?? data.error?.code ?? message.match(/\b(E_[A-Z0-9_]+)\b/u)?.[1] ?? null;
        const error=runtimeError(message,code);
        if(machine)error.diagnosticMessage=machine.message;
        if(diagnostic){
          error.diagnostic=diagnostic;error.source_path=diagnostic.source_path;
          error.source_span=diagnostic.source_span;error.phase=diagnostic.phase;
          error.cause=diagnostic.cause??null;
        }
        pending.reject(error);
      }
    };
    worker.onerror = (event) => {
      if (this.worker !== worker) return;
      let initializationFailed=false;
      for(const [id,pending] of this.pending){
        if(pending.initializing||!this.initializationState||(this.initializationState.status==='loading'&&this.initializationState.requestId===id)){
          this.publishInitialization(id,pending,{moduleId:pending.moduleId,status:'failed',reason:{code:'E_RUNTIME_WORKER',message:String(event.message??'실행 모듈을 불러오지 못했습니다.')}});
          initializationFailed=true;
        }
      }
      // A later execution crash invalidates this Worker; it is not an initialization failure.
      this.cancelExecution(runtimeError(String(event.message ?? "실행 작업을 불러오지 못했습니다."), "E_RUNTIME_WORKER"),{preserveInitializationFailure:initializationFailed});
    };
    return worker;
  }

  async request(operation, args = [], sessionId = null, expectedGeneration = this.generation, sessionDiagnosticContext = null, onStepSource = null) {
    const maegim = operation === "canonMaegimPlan";
    const form = maegim ? {...args[1], source_text:args[0]} : args[0];
    const initialWasm = globalThis.seamgrimStarterWasm;
    if (initialWasm && (maegim || operation === "sourceAnalysis" || operation === "createSession")) {
      const source = form?.ddnSourceText ?? form?.source_text;
      const profile = form?.sourceProfileIdentity ?? form?.source_profile_identity;
      if (canUseCourseSession(form) && await canUseCourseEngine(source,profile)) {
        const courseWasmBytes = await initialWasm;
        if (expectedGeneration !== this.generation) throw runtimeError("중지된 실행입니다. 다시 실행해 주세요.");
        if (globalThis.seamgrimStarterWasm === initialWasm) {
          globalThis.seamgrimStarterWasm = null;
          if (courseWasmBytes) args = maegim
            ? [args[0], {...args[1], courseWasmBytes}]
            : [{...form,courseWasmBytes}, ...args.slice(1)];
        }
      }
    }
    if (expectedGeneration !== this.generation) return Promise.reject(runtimeError("중지된 실행입니다. 다시 실행해 주세요."));
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const request=args[0];
      const diagnosticContext=capturedDiagnosticContext(operation,request)??sessionDiagnosticContext;
      const captures=new Map([...this.initializationObservers].map(observer=>[observer,observer.capture()]));
      const pending={resolve,reject,diagnosticContext,captures,onStepSource,initializing:operation==='initializeModule',moduleId:request?.moduleId??RUNTIME_MAIN_MODULE_ID};
      this.pending.set(id,pending);
      if(operation==='initializeModule')this.publishInitialization(id,pending,{moduleId:request?.moduleId??RUNTIME_MAIN_MODULE_ID,status:'loading',reason:null});
      try { this.ensureWorker().postMessage({ id, operation, args, sessionId }); }
      catch (error) {this.publishInitialization(id,pending,{moduleId:request?.moduleId??RUNTIME_MAIN_MODULE_ID,status:'failed',reason:{code:error.code??'E_RUNTIME_WORKER',message:String(error.message??error)}});this.pending.delete(id);reject(error);}
    });
  }

  cancelExecution(reason = "실행을 중지했습니다.",{preserveInitializationFailure=false}={}) {
    if(!preserveInitializationFailure){this.initializationState=null;for(const observer of this.initializationObservers)observer.clear();}
    const error = reason instanceof Error ? reason : runtimeError(String(reason));
    const worker = this.worker;
    this.worker = null;
    this.generation += 1;
    this.liveSessions.clear();
    const leases=[...this.nativeBranchLeases];this.nativeBranchLeases.clear();
    if(worker&&(leases.length||this.ownedAcquisitions>0)){
      // Queue retirement behind the real in-flight acquisition/step. The old
      // generation cannot display its response but its owner is drained first.
      const id=this.nextId++,generation=this.generation-1;
      const retired=new Promise((resolve,reject)=>{
        const receive=({data})=>{if(data?.id!==id)return;worker.removeEventListener('message',receive);
          worker.terminate();if(data.ok)resolve();else reject(new Error(data.error?.message??'갈래 해제 실패'));};
        worker.addEventListener('message',receive);
        worker.postMessage({id,operation:'disposeOwnedSessions',args:[],sessionId:null});
      });
      this.retirements.set(generation,retired);
      void retired.catch(error=>this.cleanupErrors.push(String(error)));
    }else worker?.terminate();
    for (const pending of this.pending.values()) pending.reject(error);
    this.pending.clear();
  }

  async createSession(options = {}, operationName = "createSession") {
    const generation = this.generation;
    // Presentation callbacks cannot cross structured-clone boundaries.
    const transferable = Object.fromEntries(Object.entries(options).filter(([, value]) => typeof value !== "function"));
    const created = await this.request(operationName, [transferable], null, generation);
    return this.wrapSession(created,transferable,generation,operationName);
  }

  wrapSession(created,transferable,generation,operationName) {
    let diagnosticContext=capturedDiagnosticContext(operationName,transferable);
    let diagnosticSource=transferable.ddnSourceText;
    const liveKey=String(generation)+":"+created.sessionId;this.liveSessions.add(liveKey);
    let metadata = created.metadata;
    const nativeBranchLease = created.metadata.readOnlyBranch === true ? {
      authored: transferable.authoredProjectJson??transferable.projectRuntimeArtifactText,
      binding: { run_id: metadata.branchBinding.run_id, branch_session: metadata.branchBinding.branch_session },
    } : null;
    if (nativeBranchLease) {
      this.nativeBranchLeases.add(nativeBranchLease);
      this.pendingNativeAcquisitions.delete(metadata.acquisitionKey);
    }
    const session = {
      getExecutionModeDecision: () => metadata.executionModeDecision,
      getConfiguredMadi: () => metadata.configuredMadi,
      hasNativeSource: () => metadata.nativeSourceBound === true,
      nativeSourceSelection: () => metadata.nativeSourceSelection ?? null,
      isReadOnlyBranch: () => metadata.readOnlyBranch === true,
      branchBinding: () => metadata.branchBinding ?? null,
    };
    for (const operation of SESSION_METHODS) {
      session[operation] = async (...args) => {
        if(operation==='close'&&generation!==this.generation){await this.retirements.get(generation);return null;}
        // Only a successfully installed source changes later request custody.
        // A changed linked source cannot relabel the captured authored files.
        let nextContext=diagnosticContext;
        if(operation==='updateLogic'&&typeof args[0]==='string'&&args[0]!==diagnosticSource) {
          nextContext=!transferable.projectRuntimeArtifactText&&typeof transferable.sourcePath==='string'
            ?new Map([[transferable.sourcePath,new TextEncoder().encode(args[0]).byteLength]]):null;
        }
        try {
          let onStepSource = null;
          if (operation === "step" && typeof args[0]?.observeStopSource === "function") {
            const {observeStopSource: accept, ...options} = args[0];
            const bytes = new TextEncoder().encode(options.sourceText ?? "");
            const ownsSource = typeof diagnosticSource === "string" && options.sourceText === diagnosticSource
              && nextContext?.size === 1 && !metadata.nativeSourceBound && globalThis.crypto?.subtle;
            args = [{...options, observeStopSource:Boolean(ownsSource)}];
            if (ownsSource) {
              const digest = await crypto.subtle.digest("SHA-256",bytes);
              const sha256 = Array.from(new Uint8Array(digest), b=>b.toString(16).padStart(2,"0")).join("");
              onStepSource = value => {
                const {path,start,end}=value;
                if (value.sha256!==sha256 || nextContext.get(path)!==bytes.length
                    || !Number.isSafeInteger(start) || !Number.isSafeInteger(end)
                    || start < 0 || end <= start || end > bytes.length) { accept(null); return; }
                try {
                  const decoder=new TextDecoder("utf-8",{fatal:true});
                  const line=decoder.decode(bytes.slice(0,start)).split("\n").length;
                  decoder.decode(bytes.slice(start,end));
                  accept({source_path:path,source_sha256:sha256,source_span:{start,end,encoding:"utf-8-byte"},line});
                } catch { accept(null); }
              };
            }
          }
          const result = await this.request(operation, args, created.sessionId, generation, nextContext, onStepSource);
          if(operation==='updateLogic') {diagnosticContext=nextContext;diagnosticSource=args[0];}
          if(operation==='close')this.liveSessions.delete(liveKey);
          metadata = result.metadata;
          return result.result;
        } finally {
          if (operation === 'close' && nativeBranchLease) this.nativeBranchLeases.delete(nativeBranchLease);
        }
      };
    }
    session.acquireOwnedBranch=async options=>{
      if(metadata.readOnlyBranch===true)throw runtimeError('E_EXECUTION_BRANCH_OWNER');
      this.ownedAcquisitions++;
      try{
        const child=await this.request('acquireOwnedBranch',[options],created.sessionId,generation);
        return this.wrapSession(child,transferable,generation,'createNativeBranchSession');
      }finally{this.ownedAcquisitions--;}
    };
    return session;
  }

  createNativeBranchSession(options) { return this.createSession(options, "createNativeBranchSession"); }

  async createLogicalSession(options, operationName = "createLogicalSession") {
    const generation = this.generation;
    const created = await this.request(operationName, [options], null, generation);
    const liveKey=String(generation)+":"+created.sessionId;this.liveSessions.add(liveKey);
    const operations = { step:"logicalStep", summary:"logicalSummary", seal:"logicalSeal", stopRecording:"logicalStopRecordingV3", abort:"logicalAbort", close:"logicalClose", exportSavedProjectArtifact:"logicalExportSavedProjectArtifact", exportProjectCheckpoint:"logicalExportProjectCheckpoint" };
    Object.assign(operations,{registerInputProducer:"logicalRegisterInputProducer",finishPending:"logicalFinishPending",finishNotice:"logicalFinishNotice",previewFinishPending:"logicalPreviewFinishPending",resultIdentity:"logicalResultIdentity"});
    return Object.fromEntries(Object.entries(operations).map(([method, operation]) => [method,
      async (...args) => {const result=await this.request(operation,args,created.sessionId,generation);if(operation==='logicalClose')this.liveSessions.delete(liveKey);return result;},
    ]));
  }
  createManipulationSession(options) {return this.createLogicalSession(options,"createManipulationSession");}
}

for (const operation of ADAPTER_METHODS) {
  WorkerRuntimeAdapter.prototype[operation] = function (...args) { return this.request(operation, args); };
}
