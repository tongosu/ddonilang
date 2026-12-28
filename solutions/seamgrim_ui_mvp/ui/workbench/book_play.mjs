import {runHostStep} from '../runtime/host_step_watchdog.js';
import {createRuntimeBridgeV1} from '../runtime/runtime_bridge.js';
const keys=['ArrowUp','ArrowLeft','ArrowDown','ArrowRight','Space'];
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
 let text=own.split('\n')[0];
 try{
   const {easyDiagnostic,loadEasyDiagnostics}=await import('./diagnostic_display.js');
   await loadEasyDiagnostics();
   const inner=/^(E_[A-Z0-9_]+):\s/u.exec(own)?.[1];
   text=easyDiagnostic(error.code==='E_PARSE'&&inner?inner:error.code,own,lang)||text;
 }catch{}
 if(!live())return;
 const told=document.createElement('span');told.style.whiteSpace='pre-wrap';
 told.textContent=text.replace(/^파싱 실패: /u,'').replace(/ \(FATAL:[^()]*(?:\([^()]*\))?\)$/u,'');
 view.replaceChildren(told);
 const span=error.source_span,file=files?.find(f=>f.path===error.source_path),whole=file?file.text:files?null:source;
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
export function playPage(page,host,word){
 const run=document.createElement('button'),view=document.createElement('pre');
 const pad=document.createElement('div'),log=document.createElement('details');
 const title=document.createElement('summary'),history=document.createElement('pre');
 title.textContent=word.past;log.append(title,history);
 run.textContent=word.play;view.tabIndex=0;view.setAttribute('role','status');
 let bridge,session,active=false,busy=false,epoch=0;
 const queue=[];
 const {count,profile}=bookSettings(page.글);
 const close=()=>{
   epoch++;active=busy=false;queue.length=0;
   bridge?.cancelExecution('book');session=null;
 };
 window.addEventListener('pagehide',close,{once:true});
 const step=async(key)=>{
   if(!active||queue.length>=128)return;
   queue.push(key);
   if(busy)return;
   busy=true;
   const current=epoch;
   try{
     while(queue.length&&current===epoch){
       const k=queue.shift(),i=keys.indexOf(k);
       const input={keys:i>=0?1<<i:0,lastKey:i>=0?k:'',px:0,py:0};
       let stopped=false;
       const state=await runHostStep(()=>session.step({n:1,input}),()=>{stopped=true;bridge.cancelExecution('book')})
         .catch(error=>{throw stopped?Error('stop'):error});
       if(current!==epoch)return;
       const human=state.human_output_display;
       const labels=new Map();
       if(human?.state_hash===state.state_hash&&human.schema==='ddn.human-output-display.v1'){
         for(const row of human.rows??[]){
           if(row.madi===state.tick_id&&typeof row.text==='string')labels.set(row.line_no,row.text);
         }
       }
       const text=state.output_display?.rows?.filter(x=>x.madi===state.tick_id)
         .map(x=>labels.get(x.line_no)??x.text).join('\n')??'';
       history.textContent+=view.textContent?view.textContent+'\n':'';
       view.textContent=text;
       if(state.tick_id+1>=(count??128)){close();break}
     }
   }catch(error){if(current===epoch){close();const now=epoch;await showError(view,error,page.글,word,()=>now===epoch)}}
   finally{if(current===epoch)busy=false}
 };
 run.onclick=async()=>{
   close();const current=epoch;
   run.disabled=true;view.textContent='';history.textContent='';
   bridge=createRuntimeBridgeV1();
   try{
     const vm=await bridge.createSession({ddnSourceText:page.글,sourceProfileIdentity:profile,sourcePath:'쪽.ddn'});
     await vm.updateLogic(page.글);
     if(current!==epoch)return;
     session=vm;active=true;run.textContent=word.again;
     await step('');view.focus({preventScroll:true});
   }catch(error){if(current===epoch){close();const now=epoch;await showError(view,error,page.글,word,()=>now===epoch)}}
   finally{run.disabled=false}
 };
 keys.forEach((key,i)=>{
   const b=document.createElement('button');
   b.textContent=['↑','←','↓','→',word.keys[4]][i];b.setAttribute('aria-label',word.keys[i]);
   b.style.minWidth='44px';b.style.minHeight='44px';b.onclick=()=>step(key);pad.append(b);
 });
 view.onkeydown=e=>{
   const key=e.key===' '?'Space':e.key;
   if(!active||e.isComposing||e.ctrlKey||e.altKey||e.metaKey||!keys.includes(key))return;
   e.preventDefault();if(!e.repeat)step(key);
 };
 host.append(run,view,pad,log);
}
