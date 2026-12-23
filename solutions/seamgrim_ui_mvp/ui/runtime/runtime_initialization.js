// These display identifiers confer no execution or storage authority.
export const RUNTIME_MAIN_MODULE_ID = new URL('../wasm/ddonirang_tool.js',import.meta.url).pathname;
export const RUNTIME_STARTER_MODULE_ID = new URL('../wasm/starter/ddonirang_tool.js',import.meta.url).pathname;
export const RUNTIME_MODULE_IDS=Object.freeze([RUNTIME_MAIN_MODULE_ID,RUNTIME_STARTER_MODULE_ID,new URL('../../wasm/ddonirang_tool.js',import.meta.url).pathname]);
export function createInitializationObserver(adapter,{readContext,onChange=()=>{}}={}) {
  if(typeof readContext!=='function')throw new TypeError('readContext가 필요합니다.');
  let state=null,context=null,disposed=false,epoch=0;
  const read=()=>{const value=readContext();if(typeof value!=='string'||!value)throw new TypeError('현재 작품·판본 문맥이 필요합니다.');return value;};
  const snapshot=()=>{if(disposed)return null;if(context!==read()){state=null;context=null;epoch++;}return state===null?null:structuredClone(state);};
  const observer={capture:()=>disposed?null:{key:read(),epoch},accept(value,captured){
    if(disposed||captured===null||(captured.epoch!==epoch||captured.key!==read()))return;
    state=structuredClone(value);context=captured.key;try{onChange(snapshot());}catch{}
  },clear(){epoch++;state=null;context=null;try{onChange(null);}catch{}}};
  adapter.initializationObservers.add(observer);
  return Object.freeze({getSnapshot:snapshot,
    initialize:()=>{if(disposed)throw new Error('관찰이 종료됐습니다.');return adapter.initializeModule();},
    retry:()=>{const current=snapshot();if(!current||current.status!=='failed')return Promise.reject(new Error('현재 실패한 초기화만 다시 시도할 수 있습니다.'));return adapter.initializeModule({moduleId:current.moduleId,retryFailedRequestId:current.requestId});},
    contextChanged:()=>observer.clear(),dispose:()=>{disposed=true;adapter.initializationObservers.delete(observer);state=null;}
  });
}
