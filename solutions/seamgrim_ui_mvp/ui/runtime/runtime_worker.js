import { WasmRuntimeAdapter } from "./runtime_bridge.js";
import { requireSafeWorkbenchResult } from "./execution_safety.js";

let currentRequestId=null;
const adapter = new WasmRuntimeAdapter({moduleCacheTag:new URL(self.location.href).searchParams.get('runtime_epoch')??'0',
  onModuleState:initialization=>{if(currentRequestId!==null)self.postMessage({id:currentRequestId,initialization});}});
const sessions = new Map();
const logicalSessions = new Map();
const logicalOperations = new Map([
  ["logicalStep", "step"], ["logicalSummary", "summary"],
  ["logicalSeal", "seal"], ["logicalAbort", "abort"], ["logicalClose", "close"],
  ["logicalStopRecordingV3", "stopRecording"],
  ["logicalRegisterInputProducer", "registerInputProducer"],
  ["logicalFinishPending", "finishPending"], ["logicalFinishNotice", "finishNotice"],
  ["logicalPreviewFinishPending", "previewFinishPending"],
  ["logicalResultIdentity", "resultIdentity"],
  ["logicalExportSavedProjectArtifact", "exportSavedProjectArtifact"],
  ["logicalExportProjectCheckpoint", "exportProjectCheckpoint"],
]);
const sessionOperations = new Set(["updateLogic", "configureProjectAssetsBinary", "reset", "getStateJson", "step", "setParam", "exportSavedProjectArtifact", "saveNativeCheckpoint", "close"]);
const adapterOperations = new Set([
  'initializeModule',
  "authoredProjectOperation",
  "observeMathNotebook",
  "observeAlgebraProject",
  "compareGeneralOriginalRecording",
  "verifyAssumptionSource",
  "canonMaegimPlan", "sourceAnalysis", "moduleDirectiveAnalysis", "sharedCompletion",
  "runSummaryWithSourceProfile", "planGajiExtraction", "projectSourceSha256",
  "exportInputTapeV1", "runSummaryWithTapeV1",
  "replayLogicalInput",
  "recordFiniteInput",
  "bindLogicalSource",
  "bindManipulationSource", "replayManipulationInput",
  "manipulationValueRaw",
  "buildLocalGajiArtifact", "planGajiLifecycle", "projectGraph", "projectSymbols",
  "prepareProjectLink", "planProjectEdit", "projectGajiLock", "publishLocalGotgan", "searchLocalGotgan",
]);
let nextSessionId = 1;
let queue = Promise.resolve();

function metadata(session) {
  return { executionModeDecision: session.getExecutionModeDecision(), configuredMadi: session.getConfiguredMadi(),nativeSourceBound:session.hasNativeSource?.()===true,nativeSourceSelection:session.nativeSourceSelection?.()??null,readOnlyBranch:session.isReadOnlyBranch?.()===true,acquisitionKey:session.acquisitionKey?.()??null,branchBinding:session.branchBinding?.()??null };
}

const acquisitionAcks = new Map();
function registerAcquisition(binding) {
  return new Promise((resolve, reject) => {
    acquisitionAcks.set(binding.acquisitionKey, {resolve,reject});
    self.postMessage({kind:'nativeBranchAcquisition', ...binding});
  });
}

async function dispatch({ operation, args, sessionId }) {
  if(operation==='disposeOwnedSessions'){
    const failures=[];
    for(const [id,session]of [...sessions].sort((a,b)=>Number(b[1].isReadOnlyBranch?.()===true)-Number(a[1].isReadOnlyBranch?.()===true))){
      try{await session.close();sessions.delete(id);}catch(error){failures.push(String(error));}
    }
    if(failures.length)throw new Error(failures.join('\n'));
    return {closed:true};
  }
  if(operation==='acquireOwnedBranch'){
    const parent=sessions.get(sessionId);
    if(!parent||parent.isReadOnlyBranch?.()===true||typeof parent.acquireOwnedBranch!=='function')throw new Error('E_EXECUTION_BRANCH_OWNER');
    const child=await parent.acquireOwnedBranch({...args[0],onAcquisition:registerAcquisition});
    if(child===parent)throw new Error('E_EXECUTION_BRANCH_OWNER');
    const id=nextSessionId++;sessions.set(id,child);
    return {sessionId:id,metadata:metadata(child)};
  }
  if (operation === "createLogicalSession" || operation === "createManipulationSession") {
    const session = await adapter[operation](args[0]);
    const id = nextSessionId++;
    logicalSessions.set(id, session);
    return { sessionId: id };
  }
  if (logicalOperations.has(operation)) {
    const session = logicalSessions.get(sessionId);
    if (!session) throw new Error("E_RUNTIME_SESSION_INVALID");
    const result = await session[logicalOperations.get(operation)](...args);
    if (operation === "logicalClose") logicalSessions.delete(sessionId);
    return result;
  }
  if (operation === "createSession" || operation === "createNativeBranchSession") {
    const session = await adapter[operation](args[0]);
    const id = nextSessionId++;
    sessions.set(id, session);
    return { sessionId: id, metadata: metadata(session) };
  }
  if (sessionId !== null) {
    const session = sessions.get(sessionId);
    if (!session || !sessionOperations.has(operation)) throw new Error("E_RUNTIME_SESSION_INVALID");
    const result = operation === "step" && args[0]?.observeStopSource === true
      ? await session.step({...args[0], observeSource:(path,sha256,start,end)=>{
          self.postMessage({id:currentRequestId, stepSource:{path,sha256,start,end}});
        }})
      : await session[operation](...args);
    if (operation === "close") sessions.delete(sessionId);
    if (operation === "step") requireSafeWorkbenchResult(result);
    return { result, metadata: metadata(session) };
  }
  if (!adapterOperations.has(operation)) throw new Error("E_RUNTIME_OPERATION_INVALID");
  const result = await adapter[operation](...args);
  return operation === "runSummaryWithSourceProfile" ? requireSafeWorkbenchResult(result) : result;
}

self.onmessage = ({ data }) => {
  if (data?.kind === 'nativeBranchAcquisitionAck') {
    const pending=acquisitionAcks.get(data.acquisitionKey);
    if (pending) {
      acquisitionAcks.delete(data.acquisitionKey);
      if(data.cancelled) pending.reject(new Error('E_EXECUTION_BRANCH_CANCELLED'));
      else pending.resolve();
    }
    return;
  }
  // One VM transaction at a time, including asynchronous module loading.
  queue = queue.then(async () => {
    currentRequestId=data.id;
    try { self.postMessage({ id: data.id, ok: true, value: await dispatch(data) }); }
    catch (error) {
      self.postMessage({ id: data.id, ok: false, error: { message: String(error?.message ?? error), code: error?.code ?? null } });
    } finally {currentRequestId=null;}
  });
};
