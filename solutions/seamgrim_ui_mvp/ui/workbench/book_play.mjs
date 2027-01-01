import {LogicalActionInput} from '../runtime/logical_action_input.js';
import {dropInput,prepareArrows} from './drop_play.mjs';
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
 const count=(japanese?/(?:^|[^\p{L}\p{N}_])ステップ数\s*[:=]\s*(\d+)/u:/(?:^|[^\p{L}\p{N}_])마디수\s*[:=]\s*(\d+)/u).exec(block)?.[1];
 return {count:count===undefined?undefined:Number(count),profile:japanese?'v1-core-v25-ja-base-r1':'v1-core-v25'};
}
// 엔진이 준 까닭과 자리를 보인다. 까닭이 없는 실패만 word.error로 둔다. files는 여러 파일 쪽의 파일들이다.
// live는 그사이 다시 돌리지 않았는지 묻는다.
// Apply only to confirmed engine diagnostics, never to a guess from the source.
function bookAdvice(own,source,lang){
 const index=lang==='en'?1:lang==='ja'?2:0;
 const lines=own.split(/\r?\n/);
 if(lines[0]==='파싱 실패: 문장 종결'){
   if(source?.trim()==='첫 거리 := 3.'&&lines[1]?.startsWith('이름에는 빈칸을 넣지 않습니다. 첫거리처럼 붙여 쓰세요.'))return ["한 이름이라면 빈칸을 빼고 첫거리처럼 붙여 쓰세요.","If this is one name, remove the space and write 첫거리.","一つの名前なら、空白を取って「첫거리」と続けて書きましょう。"][index];
   if(source?.trim()==='3 x 4 보여주기.'&&lines[1]?.startsWith('곱하려면 x 대신 *를 쓰세요. 3 * 4 보여주기.'))return ["3과 4를 곱하려면 x 대신 *를 쓰세요.","To multiply 3 by 4, use * instead of x.","3と4を掛けるなら、x の代わりに * を使いましょう。"][index];
 }
 const diagnosis=lines[0].replace(/^파싱 실패: NAME-LINT-01: /u,'')
   .replace(/^E_RENDEZVOUS_PRODUCT_OPEN: /u,'')
   .replace(/^E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: /u,'')
   .replace(/ \(\d+:\d+\)$/u,'');
 const messages=[
   ["도 단위가 든 차림의 합계는 구할 수 없습니다. 도끼리 더할 때는 +를 쓰세요.","You cannot sum a list containing angles in degrees. Use + to add angles in degrees.","度を単位とする値を含むリストの合計は求められません。度どうしの加算には + を使ってください。"],
   ["동기 알림(<~~, ~~>)은 실행할 수 없습니다.","Synchronous notifications (<~~, ~~>) cannot be executed.","同期通知（<~~, ~~>）は実行できません。"],
   ["도 단위가 있는 값의 크기는 견줄 수 없습니다.","You cannot compare the magnitudes of values in degrees.","度を単位とする値の大小は比較できません。"],
   ["도 단위에 이 연산을 쓸 수 없습니다.","This operation cannot be used with degrees.","度を単位とする値にはこの演算を使えません。"],
   ["도를 씨 이름으로 쓸 수 없습니다. 각도 값에 30@도처럼 단위를 붙이세요.","You cannot use 도 as a type name. Add the unit to the angle, as in 30@도.","型名に 도 は使えません。30@도 のように角度の値に単位を付けてください。"]
 ];
 return messages.find(row=>row[0]===diagnosis)?.[index];
}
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
 text=bookAdvice(own,whole,lang)??text;
 const told=document.createElement('span');told.style.whiteSpace='pre-wrap';
 told.textContent=text.replace(/^파싱 실패: /u,'').replace(/ \(FATAL:[^()]*(?:\([^()]*\))?\)$/u,'');
 view.replaceChildren(told);
 if(typeof whole!=='string')return;
 if(!span){
   // A runtime promise failure carries the clause, but may not carry a byte span.
   const clause=/^E_ROOT_PROGRAM_ABORTED: 물림: (마치면 [^\r\n]+)$/u.exec(own)?.[1];
   if(!clause)return;
   const lines=whole.split(/\r?\n/u);
   const matches=lines.flatMap((line,i)=>line.trim()===clause?[i]:[]);
   if(matches.length!==1)return;
   const number=matches[0]+1;
   const label=lang==='ko'?number+'줄':lang==='ja'?number+'行':'line '+number;
   view.append('\n\n'+label+'\n'+lines[number-1]);
   return;
 }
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
 const trial=await dropInput(sourceText);
 const names=sourceProfileIdentity==='v1-core-v25-ja-base-r1'
   ? ['上','左','下','右','空白'] : ['위','왼쪽','아래','오른쪽','띄어쓰기'];
 const binding=trial ? JSON.parse(trial.bindingJson) : {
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
 if(!trial){
   binding.channels=Object.fromEntries(names.map(name=>[name,'Control']));
   binding.initial_held=Object.fromEntries(names.map(name=>[name,false]));
 }
 const request={sourceText,sourceProfileIdentity,authoredProjectJson,bindingJson:JSON.stringify(binding)};
 const bindingJson=await bridge.bindLogicalSource(request);
 const session=await bridge.createLogicalSession({...request,bindingJson});
 try{
   const actions=trial ? JSON.parse(trial.actionsJson).actions : names.map((action_id,i)=>({action_id,input_snapshot:{last_key:keys[i]}}));
   const input=new LogicalActionInput({session,channels:binding.channels,initialHeld:binding.initial_held,
     actionMap:{schema:'ddn.input_action_map.v1',actions},maxEvents:128});
   const mapped=keys.map(key=>actions.find(a=>a.input_snapshot.last_key===key)?.action_id);
   return {session,input,names:mapped,request:{...request,bindingJson}};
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
 run.dataset.bookPlay='';
 run.textContent=word.play;view.tabIndex=0;view.setAttribute('role','status');
 let bridge,session,actions,active=false,busy=false,epoch=0;
 const queue=[],earlyKeys=[];let starting=false;
 // Only ordinary edge-triggered games need a neutral step between identical taps.
 const needsRelease=!logical && /(?:^|[^\p{L}\p{N}_])막눌렸나(?![\p{L}\p{N}_])/u.test(
   page.글.replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//gu,' '));
 let previousKey='';
 const replayButton=document.createElement('button');
 replayButton.type='button';replayButton.textContent=word.replayInput;
 replayButton.hidden=true;
 let recording=null;
 const finishInput=async(current)=>{
   if(!actions || queue.length || actions.input.events.length)throw Error(word.pendingInput);
   const input=actions.input;
   active=false;
   const sealed=await input.seal();
   if(current!==epoch)return;
   if(input.finishNotice?.excluded_input_count!=='0')throw Error(word.pendingInput);
   recording={request:actions.request,bytes:Uint8Array.from(sealed.tape_bytes),summary:sealed.summary};
   session.close();session=actions=null;
 };
 replayButton.onclick=async()=>{
   if(run.disabled||busy||queue.length)return;
   const current=epoch;
   run.disabled=replayButton.disabled=true;
   try{
     if(!recording)await finishInput(current);
     if(current!==epoch||!recording)return;
     const result=await bridge.replayLogicalInput({...recording.request,tapeBytes:recording.bytes,allowPartial:false});
     if(current!==epoch)return;
     if(result.state_hash!==recording.summary.state_hash||result.madi_count!==recording.summary.madi_count)
       throw Error(word.error);
     warn(word.equal+' · '+result.madi_count);
   }catch(error){
     if(current===epoch){close();run.disabled=false;warn(String(error.message??error))}
   }finally{if(current===epoch){run.disabled=replayButton.disabled=false}}
 };
 if(logical)log.append(replayButton);

 let output='',notice='';
 const show=()=>{view.textContent=[output,notice].filter(Boolean).join('\n')};
 const warn=message=>{notice=message;show()};
 const {count,profile}=bookSettings(page.글);
 const close=()=>{
   epoch++;active=busy=false;queue.length=earlyKeys.length=0;starting=false;previousKey='';
   if(logical)session?.close();
   else bridge?.cancelExecution('book');
   session=actions=null;recording=null;replayButton.hidden=true;
 };
 window.addEventListener('pagehide',close,{once:true});
 // 다음 마디의 글이나 멈춘 까닭으로 바뀌기 앞에, 보이던 글을 지난 출력에 남긴다.
 const keepLast=()=>{if(output)history.textContent+=output+'\n'};
 const step=async(key)=>{
   if(!active)return;
   if(queue.length>=(actions?128:24)){warn(word.queueFull);return}
   queue.push(key);if(starting){queue.push(...earlyKeys.splice(0));starting=false;}
   if(busy)return;
   busy=true;
   const current=epoch;
   try{
     while(queue.length&&current===epoch){
       let k=queue.shift();
       if(needsRelease&&k&&k===previousKey){
         queue.unshift(k);
         k='';
       }
       const i=keys.indexOf(k);
       const input={keys:i>=0?1<<i:0,lastKey:i>=0?k:'',px:0,py:0};
       let stopped=false;
       if(actions&&typeof k==='object')actions.input.receive(k,k.released);
       else if(actions&&i>=0)actions.input.activateControl(actions.names[i]);
       const state=await runHostStep(()=>actions?actions.input.step():session.step({n:1,input}),()=>{
         stopped=true;
         if(actions)actions.input.loseInput('놀이가 멈췄습니다.');
         else bridge.cancelExecution('book');
       })
         .catch(error=>{throw stopped?Error('stop'):error});
       if(current!==epoch)return;
       previousKey=typeof k==='string'?k:'';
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
       const tables=state.public_observation_table_projection?.tables??[];
       const observed=tables.flatMap(table=>table.rows.filter(row=>row.committed_madi===tick)
         .map(row=>row.cells.map((cell,j)=>table.columns[j].label+' · '+(cell.value_text??cell.value_canon)).join('\n')));
       output=text||observed.join('\n');
       showCancelledOutput(view,state,document.documentElement.lang);
       const ended=state.done===true;
       const atLimit=tick+1>=(count??128);
       if(ended||atLimit){
         if(queue.length&&!notice)notice=word.pendingInput;
         if(ended)notice=[word.workEnded,notice].filter(Boolean).join('\n');
         else if(atLimit){
           const lang=document.documentElement.lang;
           const limit=lang==='en'?'Reached the '+(count??128)+'-step limit.'
             :lang==='ja'?(count??128)+'ステップの上限に達しました。'
             :'정한 '+(count??128)+'마디가 끝났어요.';
           notice=[limit,notice].filter(Boolean).join('\n');
         }
         for(const button of pad.children)button.disabled=true;
       }
       show();
       if(ended||atLimit){
         if(actions&&!queue.length&&!actions.input.events.length)await finishInput(current);
         else close();
         break;
       }
     }
   }catch(error){if(current===epoch){close();keepLast();const now=epoch;await showError(view,error,page.글,word,()=>now===epoch,project?.files)}}
   finally{if(current===epoch)busy=false}
 };
 const start=async(seed,early=null)=>{
   if(run.disabled)return;
   const pending=early??(logical?prepareArrows(page.글,run):null);
   close();const current=epoch;
   replayButton.disabled=false;
   currentSeed=seed;
   fresh.hidden=true;log.open=false;
   for(const button of pad.children)button.disabled=false;
   starting=!logical;view.focus({preventScroll:true});run.disabled=true;output=notice=view.textContent=history.textContent='';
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
       actions=opened;session=opened.session;replayButton.hidden=false;
       Array.from(pad.children).forEach((b,i)=>{b.hidden=!actions.names[i];});
     }else{
       const vm=await bridge.createSession(artifact?{projectRuntimeArtifactText:artifact,sourceProfileIdentity:profile}
         :{ddnSourceText:page.글,sourceProfileIdentity:profile,sourcePath:'쪽.ddn',
           ...(seed===null?{}:{seedU64:seed})});
       if(!artifact)await vm.updateLogic(page.글);
       if(current!==epoch)return;
       session=vm;
     }
     active=true;run.textContent=original===null?word.again:word.restart;
     pending?.stop();
     if(actions)for(const [event,released] of pending?.events??[])actions.input.receive(event,released);
     else {
       const earlier=[];
       for(const [event,released] of pending?.events??[]){
         const key=event.key===' '?'Space':event.key;
         if(!released&&!event.repeat&&keys.includes(key)&&earlier.length<24)earlier.push(key);
       }
       earlyKeys.unshift(...earlier);
       if(earlyKeys.length>24){earlyKeys.length=24;warn(word.queueFull)}
     }
     const first=step('');await first;
     if(current===epoch&&active&&document.activeElement===view){
       const box=view.getBoundingClientRect(),top=window.visualViewport?.offsetTop??0;
       const bottom=top+(window.visualViewport?.height??innerHeight);
       const controls=pad.getBoundingClientRect();
       const start=Math.min(box.top,controls.top);
       const reserve=compact.matches?Math.min(120,(bottom-top)/6):0;
       const end=Math.max(box.bottom,controls.bottom)+reserve;
       const delta=start<top?start-top-8:end>bottom?Math.min(end-bottom+8,Math.max(0,start-top-8)):0;
       if(delta)window.scrollBy({top:delta,behavior:'instant'});
     }
   }catch(error){if(current===epoch){close();const now=epoch;await showError(view,error,page.글,word,()=>now===epoch,project?.files)}}
   finally{pending?.stop();run.disabled=false}
 };
 run.stopPlay=close;
 run.startPlay=early=>{run.hidden=true;return start(original,early)};
 run.onclick=()=>start(original);
 fresh.onclick=()=>{
   if(!fresh.hidden&&!run.disabled) return start(nextBookSeed(original,currentSeed));
 };
 keys.forEach((key,i)=>{
   const b=document.createElement('button');
   b.textContent=['↑','←','↓','→',word.keys[4]][i];b.setAttribute('aria-label',word.keys[i]);
   b.style.minWidth='44px';b.style.minHeight='44px';b.onclick=()=>{if(!actions||actions.names[i])step(key)};pad.append(b);
 });
 const receive=(key,released,repeat=false)=>{
   if(queue.length>=128){close();warn(word.inputLost);return}
   step({key,released,repeat});
 };
 const held=key=>{
   const pending=queue.filter(item=>item?.key===key);
   return pending.length?!pending.at(-1).released:actions.input.held[actions.names[keys.indexOf(key)]];
 };
 view.onkeydown=e=>{
   const key=e.key===' '?'Space':e.key;
   if((!active&&!starting)||e.isComposing||e.ctrlKey||e.altKey||e.metaKey||!keys.includes(key))return;
   if(actions&&!actions.names[keys.indexOf(key)])return;
   e.preventDefault();
   if(!actions){if(!e.repeat){if(starting){if(earlyKeys.length<24)earlyKeys.push(key);else warn(word.queueFull)}else step(key)}return}
   if(e.keyCode===229||held(key)!==e.repeat)return;
   receive(key,false,e.repeat);
 };
 view.onkeyup=e=>{
   const key=e.key===' '?'Space':e.key;
   if(!active||!actions||e.isComposing||e.keyCode===229||!keys.includes(key))return;
   if(actions.names[keys.indexOf(key)]&&held(key))receive(key,true);
 };
 view.onblur=()=>{
   if(active&&actions&&keys.some(held)){
     close();warn(word.focusLost);
   }
 };
 const savedNote=document.createElement('p');
 savedNote.textContent=({
   ko:'공책에는 글만 남아요. 다시 열면 처음부터 놀아요.',
   en:'The notebook keeps the code, not your progress. Reopening starts the game over.',
   ja:'ノートにはコードだけが残ります。開き直すと最初から始まります。'
 })[document.documentElement.lang]??'공책에는 글만 남아요. 다시 열면 처음부터 놀아요.';
 pad.className='book-pad';
 host.append(savedNote,run,view,names,pad,log);
 const compact=matchMedia('(max-width:600px)');
 const placePad=()=>{
   if(compact.matches)view.before(pad);
   else names.after(pad);
 };
 placePad();
 compact.addEventListener('change',placePad);
 window.addEventListener('pagehide',()=>compact.removeEventListener('change',placePad),{once:true});
}
