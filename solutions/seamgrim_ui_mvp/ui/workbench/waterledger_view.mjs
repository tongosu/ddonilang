import {createResultGate} from './waterledger_result_gate.mjs';
import {uiMessage as launchText} from './display_locale.js';
let engineIdentity=null;
const dataPath='data/물장부.csv';
const sha=async text=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(text))),n=>n.toString(16).padStart(2,'0')).join('');
const jsonEqual=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
const diagnosticText=error=>{const code=error?.code??'',message=String(error?.message??error);return code&&!message.startsWith(code+':')?`${code} ${message}`:message;};
// 화면에 보이는 까닭. 자료와 등록이 어긋난 것은 무엇을 할지 말하고, 엔진이 준 부호는 뒤에 그대로 둔다.
const failureText=error=>{
  const text=diagnosticText(error);
  if(error?.code==='합계 보류')return String(error.message);
  if(!/RESOURCE_HASH_MISMATCH/u.test(text))return text;
  return launchText('water.mismatch',{text});
};
const file=(request,path)=>request?.files.find(row=>row.path===path)?.utf8_text;
function binding(current) {
  const request=current?.request;if(!request||!engineIdentity)return null;
  return {project:current.id,source:JSON.stringify(request),data:file(request,dataPath)??'',lock:JSON.stringify([file(request,'ddn.lock')??null,file(request,'ddn.asset.json')??null]),engine:engineIdentity.fingerprint};
}
function readData(request) {
  const lines=(file(request,dataPath)??'').split(/\r?\n/);const columns=lines.shift()?.split(',')??[];
  return {columns,rows:lines.flatMap((line,i)=>line===''?[]:[{ordinal:i+1,physicalLine:i+2,fields:Object.fromEntries(columns.map((key,j)=>[key,line.split(',')[j]??'']))}])};
}
async function resultFrom(request,response,engine) {
  const trace=response.project_observation_trace, output=response.runtime_output_log_texts??[],cells=response.output_rows?.[0]?.cells??[];
  if(!cells.length)return {failure:{code:'합계 보류',message:output.join('\n')||'현재 합계가 없습니다.'}};
  const manifest=JSON.parse(file(request,'ddn.asset.json')??'null');
  const registered=manifest?.entries?.find(x=>x.path===dataPath);
  const data=readData(request), columns=response.runtime_engine_state?.observation_columns??[];
  if(!registered?.hash||!trace?.run_id||trace.run_status!=='completed'||!response.runtime_state_hash||(!response.recorded&&(!response.project_graph_sha256||!response.linked_execution_source_sha256))||!response.project_observation_trace_hash||cells.length!==3||columns.length!==3||!jsonEqual(cells,trace.samples?.at(-1)?.cells)||response.output_rows[0].state_hash!==response.runtime_state_hash||trace.samples.at(-1).state_hash!==response.runtime_state_hash)throw Error('실행 결과와 자료 근거를 연결할 수 없습니다.');
  if(!cells.every((cell,i)=>cell.status==='present'&&typeof cell.value_text==='string'&&jsonEqual(cell.identity,columns[i].identity))||!jsonEqual(cells.map(c=>c.identity.name),['미리','다솜','전체']))throw Error('물장부 관찰값 구조가 다릅니다.');
  const exclusions=new Map();for(const line of output){const m=/^제외 자료행 ([1-9]\d*): (.+)$/u.exec(line);if(m)exclusions.set(Number(m[1]),m[2]);}
  const rawRows=data.rows.map(row=>({...row,identity:{data_blake3:registered.hash,ordinal:row.ordinal},excluded:exclusions.has(row.ordinal),reason:exclusions.get(row.ordinal)??''}));
  const rows=cells.slice(0,2).map((cell,i)=>({label:cell.identity.name,display:cell.value_text,canonical:cell.value_canon,unit:columns[i].unit,dtype:columns[i].dtype,observationIdentity:cell.identity,dataRows:rawRows.filter(row=>!row.excluded&&row.fields.이름===cell.identity.name).map(row=>row.identity)}));
  if(!rows.every(row=>row.dataRows.every(id=>id.data_blake3===registered.hash))||!cells.every((cell,i)=>cell.value_canon===output[i+1]))throw Error('표와 실행 관찰값의 결속이 다릅니다.');
  const sourceFiles=Object.fromEntries(await Promise.all(request.files.map(async x=>[x.path,await sha(x.utf8_text)])));
  return {rows,totalDisplay:cells[2].value_text,total:cells[2],rawRows,stateHash:response.runtime_state_hash,runId:trace.run_id,traceHash:response.project_observation_trace_hash,sourceIdentity:trace.source_identity,revisionIdentity:trace.revision_identity,graphHash:response.project_graph_sha256??null,linkedSourceHash:response.linked_execution_source_sha256??null,lockHash:response.lock_sha256,dataHash:registered.hash,dataSha256:sourceFiles[dataPath],sourceFiles,engine};
}
const fill=root=>{
  for(const node of root.querySelectorAll('[data-display-key]'))node.textContent=launchText(node.dataset.displayKey);
  for(const node of root.querySelectorAll('[data-display-label-key]'))node.setAttribute('aria-label',launchText(node.dataset.displayLabelKey));
};
export function mountWaterLedger({layout,readCurrent,openProject,openFile,openRestored,readPageContext}) {
  const doc=layout.ownerDocument,source=layout.querySelector('[data-testid="source-panel"]'),bogae=layout.querySelector('[data-testid="bogae-panel"]'),originalNext=bogae.nextSibling;
  const panel=doc.createElement('section');panel.dataset.testid='waterledger-result';panel.hidden=true;
  panel.innerHTML='<h2 data-display-key="water.title"></h2><p role="status" data-water-status></p><p data-water-failure role="alert" hidden></p><section data-water-current hidden><h3 data-display-key="water.perPerson"></h3><table><thead><tr><th data-display-key="water.resident"></th><th data-display-key="water.sum"></th><th data-display-key="water.rowsUsed"></th></tr></thead><tbody data-water-rows></tbody></table><p><span data-display-key="water.all"></span> <strong data-water-total></strong></p><div data-water-bars role="img" data-display-label-key="water.bars"></div><h3 data-display-key="water.evidence"></h3><table><thead><tr><th data-display-key="water.row"></th><th data-display-key="water.resident"></th><th data-display-key="water.amount"></th><th data-display-key="water.unit"></th><th data-display-key="water.state"></th></tr></thead><tbody data-water-evidence></tbody></table><button type="button" data-water-export data-display-key="water.export"></button> <button type="button" data-water-save data-display-key="water.save"></button> <p role="status" data-water-save-status></p> <button type="button" data-water-note data-display-key="water.note"></button></section>';fill(panel);
  bogae.append(panel);const $=selector=>panel.querySelector(selector);
  const input=doc.createElement('details');input.dataset.testid='waterledger-input';input.open=true;input.hidden=true;
  input.innerHTML='<summary data-display-key="water.raw"></summary><p data-water-input-info></p><button type="button" data-water-open-csv data-display-key="water.openCsv"></button> <button type="button" data-water-open-manifest data-display-key="water.openManifest"></button><table><thead><tr><th data-display-key="water.row"></th><th data-display-key="water.resident"></th><th data-display-key="water.amount"></th><th data-display-key="water.unit"></th></tr></thead><tbody data-water-input-rows></tbody></table>';fill(input);
  source.querySelector('.panel-header').after(input);
  input.querySelector('[data-water-open-csv]').onclick=()=>openFile(dataPath);
  input.querySelector('[data-water-open-manifest]').onclick=()=>openFile('ddn.asset.json');

  const note=doc.createElement('section');note.dataset.testid='waterledger-note';note.hidden=true;note.innerHTML='<h2 data-display-key="water.record"></h2><p data-water-note-status></p><pre data-water-note-record></pre><button type="button" data-water-note-close data-display-key="water.closeRecord"></button>';fill(note);
  const dialog=doc.querySelector('[data-testid="math-notebook-dialog"]');dialog.append(note);
  // Existing notebook dialog, read-only record reference. Opening never runs or saves.
  note.querySelector('[data-water-note-close]').onclick=()=>{dialog.close();$('[data-water-note]').focus();};
  dialog.addEventListener('close',()=>{note.hidden=true;delete dialog.dataset.waterledgerRecord;});
  const card=doc.createElement('div'),cardTitle=doc.createElement('strong'),cardText=doc.createElement('span'),launch=doc.createElement('div');
  card.className='sg-card waterledger-card';card.dataset.testid='waterledger-card';
  for(const [node,key] of [[cardTitle,'water.title'],[cardText,'water.cardText']]){node.dataset.displayKey=key;node.textContent=launchText(key);}
  launch.className='waterledger-launch sg-card-links';launch.dataset.displayLabelKey='water.example';launch.setAttribute('aria-label',launchText('water.example'));card.append(cardTitle,cardText,launch);
  for(const [title,key] of [['water.open','무단위/원본'],['water.openKg','kg명시/원본']]){const button=doc.createElement('button');button.type='button';button.dataset.displayKey=title;button.textContent=launchText(title);button.onclick=()=>openProject(key);launch.append(button);}
  // 첫 분류의 끝에 두고, 찾는 말이 있으면 맞을 때만 보인다. 카드 목록이 다시 그려질 때마다 제자리에 온다.
  const place=({tab,word})=>{const squeeze=text=>text.toLocaleLowerCase().replace(/\s+/gu,'');
    if(word?word.split(/\s+/u).every(part=>squeeze(cardTitle.textContent+cardText.textContent).includes(squeeze(part))):tab===0)doc.querySelector('[data-testid="cleanup-cards"]').append(card);};
  doc.addEventListener('ddn-browse-cards',event=>place(event.detail));
  place({tab:[...doc.querySelectorAll('[data-testid="cleanup-browser-tabs"] button')].findIndex(button=>button.getAttribute('aria-pressed')==='true'),word:doc.querySelector('[data-testid="cleanup-search"]').value.trim()});
  let worker=null,sequence=0,loading=false;
  const narrow=matchMedia('(max-width:720px)');
  const gate=createResultGate(()=>binding(readCurrent()),render);
  function addRow(table,values){const tr=doc.createElement('tr');for(const value of values){const td=doc.createElement('td');td.textContent=String(value??'');tr.append(td);}table.append(tr);}
  function reorder(first){const focused=doc.activeElement;if(first&&bogae.previousElementSibling!==null)layout.insertBefore(bogae,source);else if(!first&&bogae.nextSibling!==originalNext)layout.insertBefore(bogae,originalNext);if(focused&&bogae.contains(focused))focused.focus({preventScroll:true});}
  function render(state) {
    const live=readCurrent(),active=!!live;panel.hidden=!active;input.hidden=!active;
    if(!active){if(dialog.dataset.waterledgerRecord){dialog.close();note.hidden=true;delete dialog.dataset.waterledgerRecord;}delete layout.dataset.waterledgerActive;delete layout.dataset.waterledgerState;reorder(false);return;}
    layout.dataset.waterledgerActive='true';const result=state.current??state.previous;
    const data=readData(live.request),tbody=input.querySelector('[data-water-input-rows]');tbody.replaceChildren();
    input.querySelector('[data-water-input-info]').textContent=launchText('water.info',{count:data.rows.length,columns:data.columns.join(' · ')});
    input.querySelector('[data-water-open-manifest]').disabled=file(live.request,'ddn.asset.json')===undefined;
    for(const row of data.rows)addRow(tbody,[row.ordinal,row.fields.이름,row.fields.물,row.fields.단위??'']);

    layout.dataset.waterledgerState=state.current?'current':state.previous?'previous':state.running?'running':state.failure?'failed':'empty';
    $('[data-water-status]').textContent=launchText('water.'+(state.current?'current':state.previous?'previous':state.running?'running':state.failure?(state.failure.diagnostic.code==='합계 보류'?'held':'refused'):'first'));
    $('[data-water-failure]').hidden=!state.failure;$('[data-water-failure]').textContent=state.failure?failureText(state.failure.diagnostic):'';
    $('[data-water-current]').hidden=!result;$('[data-water-export]').disabled=!state.canExport;$('[data-water-save]').disabled=!state.canExport;
    paintRunStatus(state);reorder(narrow.matches&&!!(result||state.failure));
    const rows=$('[data-water-rows]'),bars=$('[data-water-bars]'),evidence=$('[data-water-evidence]');rows.replaceChildren();bars.replaceChildren();evidence.replaceChildren();$('[data-water-total]').textContent='';
    if(!result)return;
    $('[data-water-total]').textContent=result.totalDisplay;
    const amounts=result.rows.map(row=>Number(row.canonical.split('@')[0]));const maximum=Math.max(1,...amounts);
    result.rows.forEach((row,i)=>{addRow(rows,[row.label,row.display,row.dataRows.map(id=>id.ordinal).join('·')]);const line=doc.createElement('div'),label=doc.createElement('span'),track=doc.createElement('div'),bar=doc.createElement('div');line.className='water-bar-row';label.textContent=`${row.label} ${row.display}`;track.className='water-bar-track';bar.className='water-bar';bar.style.width=`${amounts[i]/maximum*100}%`;bar.dataset.value=row.canonical;track.append(bar);line.append(label,track);bars.append(line);});
    for(const row of result.rawRows)addRow(evidence,[row.ordinal,row.fields.이름,row.fields.물,row.fields.단위??'',row.excluded?launchText('water.excluded',{reason:row.reason}):launchText('water.included')]);
    if(dialog.dataset.waterledgerRecord){note.querySelector('[data-water-note-status]').textContent=launchText(state.current?'water.noteCurrent':'water.notePrevious');note.querySelector('[data-water-note-record]').textContent=JSON.stringify({runId:result.runId,stateHash:result.stateHash,dataHash:result.dataHash,rows:result.rows,total:result.totalDisplay},null,2);}
  }
  function paintRunStatus(state) {
    if(!readCurrent())return;
    const status=doc.querySelector('[data-testid="run-status"]');
    status.textContent=launchText(state.running?'water.running':state.failure?(state.failure.diagnostic.code==='합계 보류'?'water.heldShort':'water.refused'):state.current?'work.run.done':state.previous?'water.changed':'work.run.ready');
    const primary=doc.querySelector('[data-testid="lifecycle-run"]');
    primary.disabled=state.running||loading;primary.textContent=loading?launchText('water.preparing'):state.running?launchText('water.running'):'▶ '+launchText('run');
    primary.setAttribute('aria-label',launchText(state.running?'water.running':'run'));
  }
  function refresh(){gate.contextChanged();}
  function newWorker(){return new Worker(new URL('./waterledger_worker.mjs',import.meta.url),{type:'module'});}
  function call(target,action,fields={}){const ticket=++sequence;return new Promise((resolve,reject)=>{
    const done=()=>{clearTimeout(timer);target.removeEventListener('message',receive);target.removeEventListener('error',fail);};
    const receive=({data})=>{if(data.ticket!==ticket)return;done();if(data.diagnostic)reject(data.diagnostic);else resolve(data);};
    const fail=event=>{done();reject({code:'E_WORKER',message:event.message});};
    const timer=setTimeout(()=>{done();reject({code:'E_WORKER_TIMEOUT',message:'실행 시간이 길어 중지했습니다.'});},60000);
    target.addEventListener('message',receive);target.addEventListener('error',fail);target.postMessage({ticket,action,...fields});
  });}
  function sameEngine(engine){return !!engineIdentity&&engine?.fingerprint===engineIdentity.fingerprint&&engine.wasm===engineIdentity.wasm&&engine.js===engineIdentity.js;}
  async function ready(){if(!worker)worker=newWorker();if(!engineIdentity){const response=await call(worker,'engine');engineIdentity=response.engine;}return worker;}
  function download(text,name){const url=URL.createObjectURL(new Blob([text],{type:'application/json'}));const a=doc.createElement('a');a.href=url;a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);}
  async function run(){const current=readCurrent();if(!current||loading||gate.snapshot().running)return false;const captured=JSON.stringify(current);loading=true;paintRunStatus(gate.snapshot());let token,capturedBinding;
    try{const target=await ready();if(JSON.stringify(readCurrent())!==captured)return false;loading=false;capturedBinding=binding(current);token=gate.begin();if(token===null)return false;
      const data=await call(target,'run',{request:current.request});if(!sameEngine(data.engine))throw Error('실행판이 다릅니다.');const result=await resultFrom(current.request,data.result,data.engine);if(result.failure)gate.fail(token,capturedBinding,result.failure);else gate.complete(token,capturedBinding,result);return true;
    }catch(error){const diagnostic={code:error.code??'E_WATERLEDGER_BINDING',message:String(error.message??error)};if(token!=null)gate.fail(token,capturedBinding,diagnostic);else{if(worker)worker.terminate();worker=null;engineIdentity=null;const fault=$('[data-water-failure]');fault.hidden=false;fault.textContent=failureText(diagnostic);reorder(narrow.matches);}return false;}finally{loading=false;paintRunStatus(gate.snapshot());}}
  $('[data-water-save]').onclick=()=>gate.exportCurrent(async result=>{const captured=binding(readCurrent());const status=$('[data-water-save-status]');status.textContent='저장 자료 확인 중';try{
    const data=await call(worker,'save',{runId:result.runId});if(!sameEngine(data.engine)||data.archive.recorded_state_hash!==result.stateHash||!jsonEqual(binding(readCurrent()),captured)||gate.snapshot().current?.runId!==result.runId||!jsonEqual(data.archive.source.files.map(f=>({path:f.path,text:f.text})),readCurrent().request.files.map(f=>({path:f.path,text:f.utf8_text}))))throw Error('원문 또는 실행이 바뀌어 저장하지 않았습니다.');
    download(data.saved,'물장부_저장본.json');status.textContent='작품 저장 파일을 내려받기 요청했습니다.';
  }catch(error){status.textContent=`저장하지 못했습니다. ${diagnosticText(error)}`;}});
  const fileStatus=doc.createElement('p');fileStatus.setAttribute('role','status');fileStatus.dataset.waterFileStatus='';launch.append(fileStatus);
  const inspection=doc.createElement('dialog');inspection.dataset.testid='waterledger-archive';inspection.innerHTML='<h2>옛 저장본 · 읽기 전용</h2><p>당시 기록입니다. 실행하거나 현재 결과로 내보낼 수 없습니다.</p><p data-archive-status></p><pre data-archive-output></pre><details><summary>보존된 원문과 자료</summary><div data-archive-source></div></details><button type="button" data-archive-close>닫기</button>';doc.body.append(inspection);inspection.querySelector('[data-archive-close]').onclick=()=>inspection.close();
  function showArchive(value){inspection.querySelector('[data-archive-status]').textContent=`마디 ${value.recorded_committed_madi} · ${value.recorded_state_hash}`;inspection.querySelector('[data-archive-output]').textContent=value.recorded_output.map(row=>row.text).join('\n');const content=inspection.querySelector('[data-archive-source]');content.replaceChildren();for(const row of value.source.files){const h=doc.createElement('h3'),pre=doc.createElement('pre');h.textContent=row.path;pre.textContent=row.text;content.append(h,pre);}inspection.showModal();}
  async function readFile(file,mode){const origin=readPageContext();let candidate=newWorker();fileStatus.textContent='저장 자료 확인 중';try{
    if(file.size>64*1024*1024)throw Error('저장 파일이 64 MiB를 넘습니다.');const raw=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer());
    if(mode==='inspect'){const data=await call(candidate,'inspect',{raw});if(readPageContext()!==origin)throw Error('화면이 바뀌어 열람을 취소했습니다.');showArchive(data.archive);fileStatus.textContent='저장본을 읽기 전용으로 열었습니다.';return;}
    const data=await call(candidate,'reopen',{raw});if(readPageContext()!==origin)throw Error('화면이 바뀌어 열기를 취소했습니다.');const result=await resultFrom(data.request,data.result,data.engine);if(result.failure)throw Error('저장된 물장부 결과를 확인할 수 없습니다.');
    if(!await openRestored(data.request))throw Error('저장본 열기를 취소했습니다.');const previous=worker;worker=candidate;candidate=null;previous?.terminate();engineIdentity=data.engine;const current=readCurrent(),captured=binding(current),token=gate.begin();if(!jsonEqual(current.request,data.request)||!gate.complete(token,captured,result))throw Error('다시 연 원문과 기록이 다릅니다.');fileStatus.textContent='작품 저장본을 다시 열었습니다. 실행하지 않았습니다.';$('[data-water-save-status]').textContent=fileStatus.textContent;
  }catch(error){fileStatus.textContent=`열지 못했습니다. ${diagnosticText(error)}`;if(!fileStatus.checkVisibility())doc.dispatchEvent(new CustomEvent('ddn-water-file-failed',{detail:fileStatus.textContent}));}finally{candidate?.terminate();}}
  for(const [label,mode] of [['water.reopen','reopen'],['water.inspect','inspect']]){const b=doc.createElement('button'),picker=doc.createElement('input');b.type='button';b.dataset.displayKey=label;b.textContent=launchText(label);b.dataset.waterFileMode=mode;picker.type='file';picker.accept='.json,application/json';picker.hidden=true;picker.dataset.waterFileInput=mode;doc.body.append(picker);if(mode==='inspect')launch.append(b);/* 다시 열기는 "파일로 열기"가 맡는다. */b.onclick=()=>picker.click();picker.onchange=()=>{const f=picker.files[0];picker.value='';if(f)readFile(f,mode);};}
  $('[data-water-export]').onclick=()=>gate.exportCurrent(result=>{const url=URL.createObjectURL(new Blob([JSON.stringify(result,null,2)],{type:'application/json'}));const a=doc.createElement('a');a.href=url;a.download='물장부_현재결과.json';a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);});
  $('[data-water-note]').onclick=()=>{const state=gate.snapshot(),result=state.current??state.previous;if(!result)return;note.hidden=false;dialog.dataset.waterledgerRecord='true';render(state);if(!dialog.open)dialog.showModal();note.querySelector('[data-water-note-close]').focus();};
  narrow.addEventListener('change',refresh);
  doc.addEventListener('ddn-display-locale-change',()=>render(gate.snapshot()));window.addEventListener('pagehide',()=>worker?.terminate(),{once:true});
  return {run,refresh,paintRunStatus:()=>paintRunStatus(gate.snapshot())};
}
