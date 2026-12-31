import {LogicalActionInput} from '../runtime/logical_action_input.js';
import {runHostStep} from '../runtime/host_step_watchdog.js';
import {showCancelledOutput} from './cancelled_output.mjs';
import {inspectWorldNames,showWorldNames} from './world_names.mjs';
import {createRuntimeBridgeV1} from '../runtime/runtime_bridge.js';
const keys=['ArrowUp','ArrowLeft','ArrowDown','ArrowRight','Space'];
// Human presentation is a sparse overlay. Match only the same world,
 // step and line, and never rewrite a number-looking string.
export function bookOutputTexts(state,tick,useFallback=true){
  const display=state.output_display??{};
  const rows=display.rows;
  if(!Array.isArray(rows))return useFallback&&Array.isArray(display.texts)?display.texts:[];
  const labels=new Map();
  const human=state.human_output_display;
  if(typeof state.state_hash==='string'&&state.state_hash
    &&human?.state_hash===state.state_hash&&human.schema==='ddn.human-output-display.v1'
    &&Array.isArray(human.rows)){
    for(const row of human.rows){
      if(row.madi===tick&&Number.isSafeInteger(row.line_no)&&typeof row.text==='string'){
        labels.set(row.line_no,row.text);
      }
    }
  }
  return rows.filter(row=>row.madi===tick).map(row=>labels.get(row.line_no)??row.text);
}

export function bookSettings(source){
 // J1의 표시는 첫 줄 전체와 일치해야 한다. 주석 속 표시는 글판을 바꾸지 않는다.
 const japanese=/^#!日本語(?:\r?\n|$)/u.test(source);
 const misplacedHeader=/^(?:[ \t]*(?:\/\/[^\r\n]*)?\r?\n)+#!日本語(?:\r?\n|$)/u.test(source);
 if(misplacedHeader)return {profile:'v1-core-v25-ja-base-r1',misplacedHeader:true};
 const clean=source.replace(/"(?:\\.|[^"\\])*"|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//gu,' ');
 const block=(japanese?/(?:^|[^\p{L}\p{N}_])設定\s*\{([^{}]*)\}/u:/(?:^|[^\p{L}\p{N}_])설정\s*\{([^{}]*)\}/u).exec(clean)?.[1]??'';
 const count=(japanese?/(?:^|[^\p{L}\p{N}_])ステップ数\s*:\s*(\d+)/u:/(?:^|[^\p{L}\p{N}_])마디수\s*:\s*(\d+)/u).exec(block)?.[1];
 return {count:count===undefined?undefined:Number(count),profile:japanese?'v1-core-v25-ja-base-r1':'v1-core-v25'};
}
// 엔진이 준 까닭과 자리를 보인다. 까닭이 없는 실패만 word.error로 둔다. files는 여러 파일 쪽의 파일들이다.
// live는 그사이 다시 돌리지 않았는지 묻는다.
export async function showError(view,error,source,word,live,files){
 if(error?.message==='stop'){view.textContent=word.stopped;return}
 if(error?.message==='count'){view.textContent='';const told=document.createElement('span');told.style.whiteSpace='pre-wrap';told.textContent=word.stepLimit;view.append(told);return}
 const own=error?.diagnosticMessage;
 if(typeof own!=='string'||!own){view.textContent=word.error;return}
 const lang=document.documentElement.lang||'ko';
 const span=error.source_span,file=files?.find(f=>f.path===error.source_path),whole=file?file.text:files?null:source;
 let text=own.split('\n')[0];
 try{
   const {easyDiagnostic,loadEasyDiagnostics}=await import('./diagnostic_display.js');
   await loadEasyDiagnostics();
   const inner=/^(E_[A-Z0-9_]+):\s/u.exec(own)?.[1];
   text=easyDiagnostic(error.code==='E_PARSE'&&inner?inner:error.code,own,lang,{source:typeof whole==='string'?whole:'',span:typeof whole==='string'?span:null,all:files?files.map(f=>f.text).join('\n'):source})||text;
 }catch{}
 if(!live())return;
 const told=document.createElement('span');told.style.whiteSpace='pre-wrap';
 told.textContent=text.replace(/^파싱 실패: /u,'').replace(/ \(FATAL:[^()]*(?:\([^()]*\))?\)$/u,'');
 view.replaceChildren(told);
 if(!span||typeof whole!=='string')return;
 // 자리는 UTF-8 바이트로 온다.
 const bytes=new TextEncoder().encode(whole),read=(a,b)=>new TextDecoder().decode(bytes.slice(a,b));
 if(span.end>bytes.length)return;
 const before=read(0,span.start),head=before.slice(before.lastIndexOf('\n')+1),number=before.split('\n').length;
 const spot=read(span.start,span.end).split(/\r?\n/u)[0],tail=read(span.start,bytes.length).slice(spot.length).split(/\r?\n/u)[0];
 const mark=document.createElement('mark');mark.textContent=spot||' ';
 const line=lang==='ko'?number+'줄':lang==='ja'?number+'行':'line '+number;
 view.append('\n\n'+(file?file.path+' · ':'')+line+'\n'+head,mark,tail);
}
async function createBookInput(bridge,sourceText,sourceProfileIdentity,authoredProjectJson=null){
 const names=sourceProfileIdentity==='v1-core-v25-ja-base-r1'
   ? ['上','左','下','右','空白'] : ['위','왼쪽','아래','오른쪽','띄어쓰기'];
 const binding={
  "source_profile": "v1-core-v25-logical-alpha2",
  "input_schema": "course.book.play.controls@1",
  "channel_registry": "course.book.play.channels@1",
  "initial_world": "blake3:352bd266dae53c6e6a29244011cfa029813d0ab8434b2a2b830a487d882832ba",
  "initial_rng": 7,
  "recording_policy": "course.book.play.recording@1",
  "integrity_policy": "ddn.logical_input_tape.v1",
  "madi_hz": 60,
  "dt_raw": 4294967296
};
 binding.source_revision='sha256:'+'0'.repeat(64);
 binding.channels=Object.fromEntries(names.map(name=>[name,'Control']));
 binding.initial_held=Object.fromEntries(names.map(name=>[name,false]));
 const request={sourceText,sourceProfileIdentity,authoredProjectJson,bindingJson:JSON.stringify(binding)};
 const bindingJson=await bridge.bindLogicalSource(request);
 const session=await bridge.createLogicalSession({...request,bindingJson});
 try{
   const actions=names.map((action_id,i)=>({action_id,input_snapshot:{last_key:keys[i]}}));
   const input=new LogicalActionInput({session,channels:binding.channels,initialHeld:binding.initial_held,
     actionMap:{schema:'ddn.input_action_map.v1',actions},maxEvents:128});
   return {session,input,names};
 }catch(error){session.close();throw error}
}
// project는 여러 파일 쪽일 때만 있다. 책으로 보기와 같은 묶음으로 돌린다.
// A run label or a tick seed is not the original seed.
export function firstBookSeed(state){
 // The ordinary step keeps only the verified first seed, not the raw history.
 const value=state?.first_rng_base_seed;
 if(state?.tick_id!==0||typeof value!=='string'||!/^(0|[1-9]\d{0,19})$/u.test(value))return null;
 return BigInt(value)<=0xffffffffffffffffn?value:null;
}
export function nextBookSeed(original,current,random=globalThis.crypto){
 const pair=random.getRandomValues(new Uint32Array(2));
 let value=(BigInt(pair[0])<<32n)|BigInt(pair[1]);
 while(String(value)===original||String(value)===current)value=BigInt.asUintN(64,value+1n);
 return String(value);
}

export function playPage(page,host,word,logical=false,project=null){
 const run=document.createElement('button'),view=document.createElement('pre');
 const names=document.createElement('p');names.hidden=true;
 const pad=document.createElement('div'),log=document.createElement('details');
 const title=document.createElement('summary'),history=document.createElement('pre');
 title.textContent=word.past;log.append(title,history);
 const fresh=document.createElement('button');
 fresh.type='button';fresh.textContent=word.newSeed;fresh.hidden=true;
 const canSeed=!logical&&!project;
 if(canSeed)log.append(fresh);
 let original=null,currentSeed=null;
 run.textContent=word.play;view.tabIndex=0;view.setAttribute('role','status');
 let bridge,session,actions,active=false,busy=false,epoch=0;
 const queue=[];
 let output='',notice='';
 const show=()=>{view.textContent=[output,notice].filter(Boolean).join('\n')};
 const warn=message=>{notice=message;show()};
 const {count,profile}=bookSettings(page.글);
 const close=()=>{
   epoch++;active=busy=false;queue.length=0;
   if(logical)session?.close();
   else bridge?.cancelExecution('book');
   session=actions=null;
 };
 window.addEventListener('pagehide',close,{once:true});
 // 다음 마디의 글이나 멈춘 까닭으로 바뀌기 앞에, 보이던 글을 지난 출력에 남긴다.
 const keepLast=()=>{if(output)history.textContent+=output+'\n'};
 const step=async(key)=>{
   if(!active)return;
   if(queue.length>=128){warn(word.queueFull);return}
   queue.push(key);
   if(busy)return;
   busy=true;
   const current=epoch;
   try{
     while(queue.length&&current===epoch){
       const k=queue.shift(),i=keys.indexOf(k);
       const input={keys:i>=0?1<<i:0,lastKey:i>=0?k:'',px:0,py:0};
       let stopped=false;
       if(actions&&i>=0)actions.input.activateControl(actions.names[i]);
       const state=await runHostStep(()=>actions?actions.input.step():session.step({n:1,input}),()=>{
         stopped=true;
         if(actions)actions.input.loseInput('놀이가 멈췄습니다.');
         else bridge.cancelExecution('book');
       })
         .catch(error=>{throw stopped?Error('stop'):error});
       if(current!==epoch)return;
       const tick=actions?state.frame.input.madi:state.tick_id;
       if(canSeed&&tick===0){
         const observed=firstBookSeed(state);
         if(currentSeed!==null&&observed!==currentSeed)throw Error(word.seedMismatch);
         original??=observed;
         currentSeed=observed;
         fresh.hidden=observed===null||!globalThis.crypto?.getRandomValues;
         if(original!==null)run.textContent=word.restart;
       }
       const text=bookOutputTexts(state,tick,actions).join('\n');
       keepLast();
       output=text;
       showCancelledOutput(view,state,document.documentElement.lang);
       const ended=state.done===true;
       const atLimit=tick+1>=(count??128);
       if(ended||atLimit){
         if(queue.length&&!notice)notice=word.pendingInput;
         if(ended)notice=[word.workEnded,notice].filter(Boolean).join('\n');
       }
       show();
       if(ended||atLimit){close();break}
     }
   }catch(error){if(current===epoch){close();keepLast();const now=epoch;await showError(view,error,page.글,word,()=>now===epoch,project?.files)}}
   finally{if(current===epoch)busy=false}
 };
 const start=async(seed)=>{
   if(run.disabled)return;
   close();const current=epoch;
   currentSeed=seed;
   fresh.hidden=true;log.open=false;
   run.disabled=true;output=notice=view.textContent=history.textContent='';
   showCancelledOutput(view,null);
   showWorldNames(names,'');
   bridge=createRuntimeBridgeV1();
   try{
     const artifact=project?await bridge.authoredProjectOperation({operation:'create',
       text:JSON.stringify({source_profile:profile,module_name:'',source_snapshot:project})}):null;
     if(current!==epoch)return;
     if(!artifact){
       const checked=await inspectWorldNames(bridge,page.글,'쪽.ddn',profile,document.documentElement.lang)
         .catch(()=>({bookLine:''}));
       if(current!==epoch)return;
       showWorldNames(names,checked.bookLine);
     }
     if(logical){
       const opened=await createBookInput(bridge,page.글,profile,artifact);
       if(current!==epoch){opened.session.close();return}
       actions=opened;session=opened.session;
     }else{
       const vm=await bridge.createSession(artifact?{projectRuntimeArtifactText:artifact,sourceProfileIdentity:profile}
         :{ddnSourceText:page.글,sourceProfileIdentity:profile,sourcePath:'쪽.ddn',
           ...(seed===null?{}:{seedU64:seed})});
       if(!artifact)await vm.updateLogic(page.글);
       if(current!==epoch)return;
       session=vm;
     }
     active=true;run.textContent=original===null?word.again:word.restart;
     await step('');view.focus({preventScroll:true});
   }catch(error){if(current===epoch){close();const now=epoch;await showError(view,error,page.글,word,()=>now===epoch,project?.files)}}
   finally{run.disabled=false}
 };
 run.onclick=()=>start(original);
 fresh.onclick=()=>{
   if(!fresh.hidden&&!run.disabled) return start(nextBookSeed(original,currentSeed));
 };
 keys.forEach((key,i)=>{
   const b=document.createElement('button');
   b.textContent=['↑','←','↓','→',word.keys[4]][i];b.setAttribute('aria-label',word.keys[i]);
   b.style.minWidth='44px';b.style.minHeight='44px';b.onclick=()=>step(key);pad.append(b);
 });
 const receive=(key,released)=>{
   if(queue.length>=128&&actions.input.events.length<actions.input.maxEvents){
     if(released){close();warn(word.inputLost)}
     else warn(word.queueFull);
     return;
   }
   try{
     if(actions.input.receive({key},released))step('');
   }catch(error){
     if(error!==actions.input.failure)throw error;
     close();warn(word.inputLost);
   }
 };
 view.onkeydown=e=>{
   const key=e.key===' '?'Space':e.key;
   if(!active||e.isComposing||e.ctrlKey||e.altKey||e.metaKey||!keys.includes(key))return;
   e.preventDefault();
   if(!actions){if(!e.repeat)step(key);return}
   if(e.keyCode===229||e.repeat||actions.input.held[actions.names[keys.indexOf(key)]])return;
   receive(key,false);
 };
 view.onkeyup=e=>{
   const key=e.key===' '?'Space':e.key;
   if(!active||!actions||e.isComposing||e.keyCode===229||!keys.includes(key))return;
   if(actions.input.held[actions.names[keys.indexOf(key)]])receive(key,true);
 };
 view.onblur=()=>{
   if(active&&actions&&Object.values(actions.input.held).some(Boolean)){
     close();warn(word.focusLost);
   }
 };
 host.append(run,view,names,pad,log);
}
