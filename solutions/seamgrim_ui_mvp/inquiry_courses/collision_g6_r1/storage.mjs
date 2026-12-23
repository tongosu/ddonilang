import {createAuthoredSourceStorage} from '../../ui/workbench/persistence/authored_source_save.js';
import {nativeSourceAvailable,nativeSourceRequest,sourceStorageErrorMessage} from '../../ui/runtime/native_source_transport.js';

const stable=value=>JSON.stringify(value,(_key,part)=>part&&typeof part==='object'&&!Array.isArray(part)
  ?Object.fromEntries(Object.entries(part).sort(([a],[b])=>a<b?-1:a>b?1:0)):part);

export function mazeStorageFailureMessage(error){
  const text=String(error?.message??error);
  if(text==='E_NATIVE_SOURCE_SAVE_WORLD_MISMATCH'||text.startsWith('E_NATIVE_SOURCE_SAVE_WORLD_MISMATCH: '))return '저장 완료를 확인하지 못했습니다. 저장본을 다시 열어 확인하세요.';
  if(mazeStorageRecoveryRequired(error))return '저장 상태에 복구 확인이 필요합니다. 기존 저장본과 진단을 보관하세요.';
  if(text==='E_NATIVE_SOURCE_READBACK')return '선택한 저장본과 응답이 다릅니다. 현재 작품을 유지했습니다.';
  if(text==='Native 저장 ACK가 현재 원문·입력·세계와 다릅니다. 저장 완료로 표시하지 않았습니다.')return '저장 응답이 맞지 않습니다. 다시 열어 실제 저장 상태를 확인하세요.';
  return sourceStorageErrorMessage(error);
}

export function mazeStorageRecoveryRequired(error){return String(error?.message??error)==='E_SOURCE_READ_CONFIRM: phase=cold-confirm cause=RecoveryRequired';}

export function createMazeNativeStorage(bridge){
  const sourceStorage=createAuthoredSourceStorage(bridge);
  const requireNative=async()=>{if(!await nativeSourceAvailable())throw new Error('Native 시작 프로그램에서 저장본을 여세요. 브라우저 저장으로 대체하지 않았습니다.');};
  return {
    async save({artifact,locator,session,binding,unchanged,onSourceSaved}){
      await requireNative();unchanged();
      const savedSource=locator?null:await sourceStorage.save(artifact,unchanged);
      unchanged();const actualLocator=JSON.parse(locator||savedSource.locator);
      if(savedSource){onSourceSaved?.(savedSource.locator);unchanged();}
      const summary=await session.summary();unchanged();
      if(!Array.isArray(summary.frames)||summary.frames.length!==summary.madi_count||summary.outcome==='ABORTED')throw new Error('정상 처리한 입력과 세계만 저장할 수 있습니다.');
      const identity=await session.resultIdentity();unchanged();
      const saved=await nativeSourceRequest('logical_save',artifact,{input_request:{binding,snapshots:summary.frames.map(frame=>frame.input)},
        state_hash:summary.state_hash,expected_result_identity:identity.result_identity});
      unchanged();
      if(saved.kind!=='native_logical_world'||saved.authored_project_json_utf8!==artifact||stable(saved.summary)!==stable(summary))throw new Error('Native 저장 ACK가 현재 원문·입력·세계와 다릅니다. 저장 완료로 표시하지 않았습니다.');
      actualLocator.authoring_selection=saved.authoring_selection;actualLocator.requires_new_run=false;
      return {locator:JSON.stringify(actualLocator),summary};
    },
    async open(locatorText,unchanged){
      await requireNative();unchanged();const locator=JSON.parse(locatorText);
      if(typeof locator.native_source_project_id!=='string')throw new Error('Native 원문 저장 위치가 필요합니다.');
      const artifact=await sourceStorage.reopen(locator.native_source_project_id,unchanged,locator);unchanged();
      return {artifact,locator:JSON.stringify(locator)};
    },
    async resume({artifact,binding,unchanged}){
      await requireNative();unchanged();
      const native=await nativeSourceRequest('logical_load',artifact,{input_request:{binding,snapshots:[]}});unchanged();
      if(native.kind!=='native_logical_world'||native.authored_project_json_utf8!==artifact||!Array.isArray(native.summary?.frames)
        ||native.summary.frames.length!==native.summary.madi_count||native.summary.outcome==='ABORTED')throw new Error('검증된 Native 논리 입력 저장본이 아닙니다.');
      const candidate=await bridge.createLogicalSession({bindingJson:JSON.stringify(binding),authoredProjectJson:artifact});
      try{
        // Native admits the saved world; this separate WASM replay only verifies
        // and presents its actual accepted inputs, as in the common Workbench.
        for(const frame of native.summary.frames){unchanged();await candidate.step(frame.input);}
        unchanged();const summary=await candidate.summary();unchanged();
        if(stable(summary)!==stable(native.summary))throw new Error('Native와 화면 재현의 입력·세계·결과가 다릅니다.');
        const last=summary.frames.at(-1)?.input;
        if(!last||last.madi+1!==summary.madi_count)throw new Error('복원할 마지막 마디가 없습니다.');
        return {session:candidate,summary,nextMadi:summary.madi_count,held:last.held,selection:native.authoring_selection};
      }catch(error){candidate.close();throw error;}
    },
  };
}
