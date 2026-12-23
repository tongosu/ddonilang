import {createRuntimeBridgeV1} from '../../ui/runtime/runtime_bridge.js';
import {LogicalActionInput} from '../../ui/runtime/logical_action_input.js';
import {createAuthoredCompositionHost,renderAuthoredBogae} from '../../ui/workbench/authored_bogae_renderer.js';
import {createMazeNativeStorage,mazeStorageFailureMessage,mazeStorageRecoveryRequired} from './storage.mjs';
const $=id=>document.getElementById(id),bridge=createRuntimeBridgeV1();
$('teacher-guide').hidden=new URLSearchParams(window.location.search).get('view')==='student';
const source=$('source'),start=$('start'),status=$('status'),game=$('game'),canvas=$('canvas'),ctx=canvas.getContext('2d');
const host=createAuthoredCompositionHost(paint);let session=null,input=null,report=null,binding=null,template=null,actions=null,epoch=0,serial=Promise.resolve(),detach=null;
const storage=createMazeNativeStorage(bridge),locatorKey='ddn.course.collision.native-locators.r1';
let rootText='',artifact='',locator='',busy=false,recoveryNeeded=false;
const controls=[$('save'),$('reopen'),$('resume'),$('saved'),$('storage-error'),$('download')];
// These controls retain focus without admitting their navigation as play input.
for(const control of controls)for(const type of ['keydown','keyup'])control.addEventListener(type,event=>{
  if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(event.key))event.stopImmediatePropagation();
});
const readLocators=()=>{const value=JSON.parse(localStorage.getItem(locatorKey)||'[]');if(!Array.isArray(value))throw new Error('저장 위치 목록을 읽지 못했습니다.');return value;};
function clearStorageError(){$('storage-error').hidden=true;$('storage-diagnostic').textContent='';}
function showStorageError(error,targetLocator=locator){
  if(mazeStorageRecoveryRequired(error)&&targetLocator){
    const target=JSON.parse(targetLocator).native_source_project_id,current=locator?JSON.parse(locator).native_source_project_id:null;
    if(target===current)recoveryNeeded=true;
    rememberLocator(targetLocator,false,true);
  }
  $('save-status').textContent=mazeStorageFailureMessage(error);$('storage-diagnostic').textContent=String(error.message??error);$('storage-error').hidden=false;
}
function refreshLocators(selected=''){
  const select=$('saved');select.replaceChildren(new Option('저장본 선택',''));
  for(const entry of readLocators())select.append(new Option(entry.label,entry.project));
  select.value=selected;$('reopen').disabled=!select.value||busy;
}
function rememberLocator(value,progressSaved,recoveryRequired=false){
  const project=JSON.parse(value).native_source_project_id,entries=readLocators();
  const entry={project,label:'블록 '+project.slice(0,8)+(recoveryRequired?' · 복구 확인 필요':progressSaved?'':' · 원문만'),locator:value,progress_saved:progressSaved,recovery_required:recoveryRequired};
  const index=entries.findIndex(item=>item.project===project);if(index<0)entries.push(entry);else entries[index]=entry;
  localStorage.setItem(locatorKey,JSON.stringify(entries));refreshLocators(project);
}
const directions=[...document.querySelectorAll('[data-key]')];
const enableDirections=enabled=>directions.forEach(button=>button.disabled=!enabled||report?.resources?.value_json?.고정됨===true);
enableDirections(false);
function clear(){report=null;host.reset();ctx.clearRect(0,0,canvas.width,canvas.height);document.querySelectorAll('#stage .authored-side-dock,#stage [data-authored-side-edge]').forEach(el=>el.remove());$('list').replaceChildren();$('toolbar').replaceChildren();$('raw-data').replaceChildren();delete game.dataset.stateHash;}
function stop(){epoch++;detach?.();detach=null;input?.loseInput('원문 또는 시작 조건을 변경했습니다.');session?.close();session=null;input=null;enableDirections(false);$('save').disabled=true;clear();}
function attach(){detach=input.attach(game,{controls});}
function install(candidate,{nextMadi=0,held=binding.initial_held}={}){
  session=candidate;input=new LogicalActionInput({session,channels:binding.channels,initialHeld:held,actionMap:actions,maxEvents:32,nextMadi});
  attach();serial=Promise.resolve();enableDirections(true);$('save').disabled=false;$('resume').disabled=true;
}
async function bindArtifact(current){const raw=await bridge.bindLogicalSource({authoredProjectJson:current,bindingJson:JSON.stringify(template)});return typeof raw==='string'?JSON.parse(raw):raw;}
function paint(){
  if(!report)return;
  host.render({projectId:binding.source_revision,wasmState:report,list:$('list'),stage:$('stage'),toolbar:$('toolbar'),canvas});
  for(const list of document.querySelectorAll('#stage .authored-side-table dl'))if(list.querySelector('dt')?.textContent==='위치')$('raw-data').replaceChildren(list);
  ctx.clearRect(0,0,canvas.width,canvas.height);
  const rendered=renderAuthoredBogae(ctx,canvas.width,canvas.height,report,{hidden:host.hidden,camera:host.camera,selectedRelationIds:host.selectedRelationIds});
  canvas.dataset.renderer=rendered?.data_source??'';game.dataset.stateHash=report.state_hash;
}
function present(result){
  if(result.public_observation_table_projection?.run?.status!=='completed')throw new Error('완료된 이동 결과가 없습니다.');
  report=result;paint();
  const row=result.public_observation_table_projection.tables[0].rows.at(-1);
  status.textContent=row.cells[4].value_text;
  enableDirections(Boolean(input)&&!busy&&!recoveryNeeded);
}
function submit(){
  const ticket=epoch,current=input;if(!current||busy||recoveryNeeded)return;
  serial=serial.then(async()=>{if(ticket!==epoch)return;const result=await current.step();if(ticket===epoch)present(result);})
    .catch(error=>{if(ticket===epoch){clear();enableDirections(false);status.textContent=String(error.message??error);}});
}
start.addEventListener('click',async()=>{
  if(busy)return;stop();clearStorageError();const ticket=epoch;start.disabled=true;status.textContent='원문 검사 중';
  try{
    const createdArtifact=await bridge.authoredProjectOperation({operation:'create',text:JSON.stringify({source_profile:'v1-core-v25',module_name:'',
      source_snapshot:{root_path:'root.ddn',entry_path:'블록.ddn',files:[{path:'root.ddn',text:rootText},{path:'블록.ddn',text:source.value}]}})});
    const registered=await bridge.authoredProjectOperation({operation:'register_bogae',text:JSON.stringify({original_json:createdArtifact,module_name:'앱',source_path:'블록.ddn',composition_definition:'블록짜임',make_entry:true})});
    if(ticket!==epoch)return;artifact=registered;locator='';recoveryNeeded=false;binding=await bindArtifact(artifact);
    if(ticket!==epoch)return;
    const created=await bridge.createLogicalSession({authoredProjectJson:artifact,bindingJson:JSON.stringify(binding)});
    if(ticket!==epoch){created.close();return;}session=created;
    install(created);submit();game.focus();$('save-status').textContent='새 작품 · 아직 저장하지 않음';
  }catch(error){if(ticket===epoch){clear();status.textContent=String(error.message??error);}}
  finally{if(ticket===epoch)start.disabled=false;}
});
for(const type of ['keydown','keyup'])game.addEventListener(type,event=>{
  if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(event.key))submit();
});
for(const button of directions){
  const receive=(event,released=false)=>{if(!input||busy||recoveryNeeded)return;try{input.receive({key:button.dataset.key,repeat:event.repeat===true},released);submit();}catch(error){clear();status.textContent=String(error.message??error);}};
  button.addEventListener('pointerdown',event=>{if(event.button!==0)return;event.preventDefault();button.setPointerCapture(event.pointerId);receive(event);});
  button.addEventListener('pointerup',event=>{if(event.button!==0)return;receive(event,true);});
  button.addEventListener('pointercancel',()=>{input?.loseInput('누르는 중 입력이 끊겼습니다.');clear();enableDirections(false);status.textContent='입력이 끊겼습니다. 처음부터 다시 시작하세요.';});
  for(const type of ['keydown','keyup'])button.addEventListener(type,event=>{if(event.key==='Enter'||event.key===' '){event.preventDefault();receive(event,type==='keyup');}});
}
source.addEventListener('input',()=>{stop();artifact='';locator='';$('resume').disabled=true;start.disabled=false;status.textContent='원문이 바뀌었습니다. 새 블록로 시작하세요.';});
source.addEventListener('focus',()=>{if(input){stop();status.textContent='편집 중 · 실행하지 않음';}});
const showLostInput=()=>queueMicrotask(()=>{if(input?.failure){clear();enableDirections(false);status.textContent='입력이 끊겼습니다. 처음부터 다시 시작하세요.';}});
game.addEventListener('focusout',showLostInput);window.addEventListener('blur',showLostInput);
function lockControls(value){
  busy=value;source.disabled=value;start.disabled=value;controls.forEach(el=>el.disabled=value);
  if(value)enableDirections(false);
  if(!value){$('save').disabled=!input||Boolean(input.failure)||recoveryNeeded;$('resume').disabled=!artifact||!locator||Boolean(input)||recoveryNeeded;$('reopen').disabled=!$('saved').value;}
  if(!value)enableDirections(Boolean(input)&&!input.failure&&!recoveryNeeded);
}
$('saved').addEventListener('change',()=>{$('reopen').disabled=!$('saved').value||busy;});
$('save').addEventListener('click',async()=>{
  if(busy||!session||!input||!artifact||recoveryNeeded)return;
  const current=input,currentSession=session,currentArtifact=artifact,ticket=epoch,currentText=source.value;
  const unchanged=()=>{if(epoch!==ticket||input!==current||session!==currentSession||artifact!==currentArtifact||source.value!==currentText)throw new Error('저장 중 원문이나 입력 실행이 바뀌었습니다.');};
  if(current.failure||Object.values(current.held).some(Boolean)){$('save-status').textContent='누른 키와 버튼을 모두 뗀 뒤 다시 저장하세요.';return;}
  let frozen=true;detach?.();detach=null;clearStorageError();lockControls(true);enableDirections(false);$('save-status').textContent='저장 중 · 완료 확인 전';
  try{
    await serial;unchanged();
    if(current.failure||current.inFlight||current.events.length||Object.values(current.held).some(Boolean))throw new Error('누른 키와 버튼을 모두 뗀 뒤 다시 저장하세요.');
    detach?.();detach=null;frozen=true;
    const result=await storage.save({artifact:currentArtifact,locator,session:currentSession,binding,unchanged,onSourceSaved:value=>{unchanged();locator=value;rememberLocator(value,false);}});unchanged();
    locator=result.locator;rememberLocator(locator,true);$('save-status').textContent='진행 저장 완료 · Native 확인';
  }catch(error){showStorageError(error);}
  finally{lockControls(false);if(epoch===ticket&&input===current&&!current.failure&&!recoveryNeeded){if(frozen)attach();enableDirections(true);}}
});
$('reopen').addEventListener('click',async()=>{
  if(busy)return;const entry=readLocators().find(value=>value.project===$('saved').value);if(!entry)return;
  const ticket=epoch,currentText=source.value,retained=input,retainedSession=session,selected=$('saved').value;
  const unchanged=()=>{if(ticket!==epoch||source.value!==currentText||$('saved').value!==selected)throw new Error('재열기 중 원문이나 선택이 바뀌었습니다.');};
  if(retained&&(retained.failure||Object.values(retained.held).some(Boolean))){showStorageError(new Error('누른 키와 버튼을 모두 뗀 뒤 저장본을 여세요.'));return;}
  detach?.();detach=null;
  clearStorageError();lockControls(true);$('save-status').textContent='저장 원문 확인 중';
  try{
    await serial;unchanged();
    if(retained&&(retained.failure||retained.inFlight||retained.events.length))throw new Error('아직 처리 중인 입력이 있습니다. 한 마디가 끝난 뒤 저장본을 여세요.');
    const opened=await storage.open(entry.locator,unchanged);unchanged();
    const parsed=JSON.parse(opened.artifact),root=parsed.source_snapshot?.files.find(file=>file.path===parsed.source_snapshot.root_path);
    const main=parsed.source_snapshot?.files.find(file=>file.path===parsed.source_snapshot.entry_path);
    if(!root||!main||parsed.source_snapshot.root_path!=='root.ddn'||parsed.source_snapshot.entry_path!=='블록.ddn')throw new Error('이 수업의 뿌리·본문 저장본이 아닙니다.');
    const expected=await bindArtifact(opened.artifact);unchanged();
    stop();artifact=opened.artifact;locator=opened.locator;rootText=root.text;source.value=main.text;binding=expected;recoveryNeeded=false;
    status.textContent='원문 열림 · 아직 실행하지 않음';$('save-status').textContent=entry.progress_saved===false?'원문만 저장된 항목 · 진행은 아직 확인하지 않음':'저장 원문 확인 · 이어하기를 누르세요.';
  }catch(error){showStorageError(error,entry.locator);}
  finally{lockControls(false);if(input===retained&&session===retainedSession&&epoch===ticket&&retained&&!retained.failure&&!recoveryNeeded){attach();enableDirections(true);}}
});
$('resume').addEventListener('click',async()=>{
  if(busy||!artifact||!locator||input||recoveryNeeded)return;
  const ticket=epoch,current=artifact;const unchanged=()=>{if(epoch!==ticket||artifact!==current||input)throw new Error('복원 중 선택 원문이 바뀌었습니다.');};
  clearStorageError();lockControls(true);$('save-status').textContent='저장한 입력·세계 검증 중';let candidate=null;
  try{
    candidate=await storage.resume({artifact:current,binding,unchanged});unchanged();
    install(candidate.session,{nextMadi:candidate.nextMadi,held:candidate.held});present(candidate.summary);candidate=null;
    $('save-status').textContent='진행 복원 완료 · 이어서 이동하세요.';game.focus();
  }catch(error){candidate?.session.close();showStorageError(error);}
  finally{lockControls(false);}
});
$('download').addEventListener('click',()=>{const url=URL.createObjectURL(new Blob([source.value],{type:'text/plain;charset=utf-8'}));const a=document.createElement('a');a.href=url;a.download='블록.ddn';a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);});
const resize=new ResizeObserver(entries=>{const width=Math.floor(entries[0].contentRect.width);if(width<72)return;canvas.width=width;canvas.height=Math.round(width*6/5);paint();});resize.observe(document.querySelector('.canvas-wrap'));
try{
  const read=async name=>{const r=await fetch(name);if(!r.ok)throw new Error('수업 파일을 열지 못했습니다: '+name);return r;};
  source.value=await(await read('블록.ddn')).text();rootText=await(await read('root.ddn')).text();template=await(await read('project-binding.json')).json();actions=await(await read('action_map.json')).json();refreshLocators();status.textContent='실행 전';start.disabled=false;
}catch(error){status.textContent=String(error.message??error);}
window.addEventListener('pagehide',()=>{stop();resize.disconnect();});
