import {runHostStep} from '../runtime/host_step_watchdog.js';
import {showCancelledOutput} from './cancelled_output.mjs';
import {inspectWorldNames,showWorldNames} from './world_names.mjs';
import {bookText} from './book_text.mjs';
import {bindObservation,markObservation,nearestObservation} from './bogae/observation_link.mjs';
import {renderAuthoredBogae} from './authored_bogae_renderer.js';
import {createRuntimeBridgeV1} from '../runtime/runtime_bridge.js';
import {playPage,bookSettings,showError,bookOutputTexts} from './book_play.mjs';
import {매김검사,값넣} from './book_controls.mjs';

function element(name,text){
 const e=document.createElement(name);
 if(text!==undefined)e.textContent=text;
 return e;
}
function bookProject(source){
 const sections=source.split(/^\/\/ ─── ([^/\\\r\n]+\.ddn)\r?\n/gm);
 if(sections.length===1||sections[0].trim())return null;
 const files=[];
 for(let i=1;i<sections.length;i+=2)files.push({path:sections[i],text:sections[i+1]});
 const roots=files.filter(file=>/\)\s*얽음\./u.test(file.text));
 if(roots.length!==1||files.length<2)return null;
 const entry=files.find(file=>file!==roots[0]);
 return {entry_path:entry.path,root_path:roots[0].path,files};
}
// 일부라는 명시적 표시만 읽는다. 표의 길이와 화면 폭은 근거가 아니다.
function partialBookData(...items){
 return items.some(item=>item?.partial===true||item?.cut===true||item?.truncated===true);
}
function partialObservationData(tables){
 return tables.some(table=>partialBookData(table)||
   table.rows.some(row=>partialBookData(row)||row.cells.some(cell=>partialBookData(cell))));
}
function partialBookNotice(steps,index){
 return steps.slice(0,index+1).some(step=>step.partial===true);
}

function bookNotice(steps,index,word,details){
 const messages=[];
 if(steps[index]?.done===true)messages.push(word.workEnded);
 if(partialBookNotice(steps,index))messages.push(word.partialData);
 return [...messages,...details].filter(Boolean).join(' ');
}

async function calculate(source){
 const {count=1,profile}=bookSettings(source);
 if(!Number.isSafeInteger(count)||count<1||count>128)throw Error('count');
 const bridge=createRuntimeBridgeV1();
 let session,stopped=false,worldNames='';
 try{
  const project=bookProject(source);
  if(project){
    const text=JSON.stringify({source_profile:profile,module_name:'',source_snapshot:project});
    const projectRuntimeArtifactText=await bridge.authoredProjectOperation({operation:'create',text});
    session=await bridge.createSession({projectRuntimeArtifactText,sourceProfileIdentity:profile});
  }else{
    worldNames=(await inspectWorldNames(bridge,source,'쪽.ddn',profile,document.documentElement.lang)
      .catch(()=>({bookLine:''}))).bookLine;
    session=await bridge.createSession({ddnSourceText:source,sourcePath:'쪽.ddn',
      sourceProfileIdentity:profile});
    await session.updateLogic(source);
  }
  const steps=[];
  return await runHostStep(async()=>{
  for(let i=0;i<count;i++){
   const result=await session.step({n:1});
   const display=result.output_display??{};
   if(!result.state_hash)throw Error('result');
   const view=result.bogae_projection?.candidates?.[0]?.artifact?.view;
   const selected=view?.kind==='result_table'?view.table_projection:undefined;
   const tableSupply=selected??result.public_observation_table_projection;
   const tables=tableSupply?.tables??[];
   // 모형은 한 번에 끝난다. 엔진은 끝난 뒤의 번호를 주고, 표의 줄에는 그 실행의 마디를 적는다.
   const madi=result.model_execution?result.tick_id-1:result.tick_id;
   const observations=tables.flatMap(table=>table.rows.filter(row=>row.committed_madi===madi)
     .map(row=>row.cells.map((cell,j)=>({name:table.columns[j].label,value:cell.value_text}))));
   const text=bookOutputTexts(result,result.tick_id);
   steps.push({hash:result.state_hash,text:text.join('\n'),observations,worldNames,
     cancelled:result.cancelled_output_texts ? {state_hash:result.state_hash,tick_id:result.tick_id,
       cancelled_output_texts:result.cancelled_output_texts} : null,
     partial:partialBookData(result,display,tableSupply)||partialObservationData(tables),
     done:result.done===true,projection:result.bogae_projection,alerts:result.promise_alerts??[]});
   if(result.done===true)break;
  }
  return steps;
  },()=>{stopped=true;bridge.cancelExecution('book')});
 }catch(error){throw stopped?Error('stop'):error}
 finally{
  if(session&&!stopped)await session.close();
  bridge.cancelExecution('book');
 }
}
export async function displayBook(book,host,word){
 const check=[];
 for(const page of book.쪽들){
  const article=element('article');
  host.append(article);
  article.append(element('h2',page.구분??page.이름));
  if(Object.hasOwn(page,'구분'))continue;
  if(page.글쪽){
    article.append(bookText(page.글, page.이름));
    for(const [id,url] of Object.entries(page.그림들??{})){
      const image=element('img');image.alt=id;image.src=url;article.append(image);
    }
    continue;
  }
  if(bookSettings(page.글).misplacedHeader){
    const notice=element('p',word.headerFirst);
    notice.setAttribute('role','status');
    article.append(notice,element('pre',page.글));
    continue;
  }
  const visible=page.글.replace(/\/\/[^\n]*/gu,'');
  const tokens=page.글.replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//gu,' ');
  const japanese=bookSettings(page.글).profile==='v1-core-v25-ja-base-r1';
  const japanesePlay=japanese
    && /(?:^|[^\p{L}\p{N}_])キーが押されている(?![\p{L}\p{N}_])/u.test(tokens);
  const logical=japanese
    ? /(?:^|[^\p{L}\p{N}_])押したキー(?![\p{L}\p{N}_])/u.test(tokens)
    : /(?:^|[^\p{L}\p{N}_])누른키들(?![\p{L}\p{N}_])/u.test(tokens);
  if(/눌렸나/u.test(visible)||japanesePlay||logical){
    playPage(page,article,word,logical,bookProject(page.글));
    continue;
  }
  const code=element('pre',page.글);
  code.classList.add('book-source');
  const toggle=element('button',word.show);
  code.hidden=true;toggle.setAttribute('aria-expanded','false');
  toggle.onclick=()=>{code.hidden=!code.hidden;toggle.setAttribute('aria-expanded',String(!code.hidden))};
  const result=element('pre',word.busy);
  result.tabIndex=0;result.setAttribute('role','status');
  const names=element('p');names.hidden=true;
  article.append(result,names,toggle,code);
  if(!page.글.trim()){result.textContent='';continue}
  const {marks,issues}=매김검사(page.글),values={};
  if(issues.length){
    const warning=element('p',issues.map(({줄,kind})=>(줄+1)+'. '+word[kind]).join(' '));
    warning.setAttribute('role','status');
    result.before(warning);
  }
  let baseline,token=0;
  const graph=element('canvas');graph.width=520;graph.height=200;graph.style.maxWidth='100%';graph.hidden=true;
  const notice=element('p');
  notice.setAttribute('role','status');
  notice.style.overflowWrap='anywhere';
  notice.hidden=true;
  result.before(notice);
  const table=element('div');
  const choice=makeChoice(graph,table,word);
  table.style.cssText='max-width:100%;overflow-x:auto';
  const slider=element('input');slider.type='range';slider.min='1';slider.hidden=true;
  slider.setAttribute('aria-label',word.mirror+' · '+word.step);
  const run=element('button',word.rerun);
  run.disabled=true;
  const render=async()=>{
    const mine=++token,held=document.activeElement===run;
    run.disabled=true;result.textContent=word.busy;slider.hidden=true;
    showCancelledOutput(result,null);
    showWorldNames(names,'');
    notice.hidden=true;notice.textContent='';
    try{
      const source=값넣(page.글,values);
      const steps=await calculate(source);
      if(mine!==token)return;
      showWorldNames(names,steps[0]?.worldNames??'');
      baseline??=steps;
      slider.max=String(steps.length);slider.value=slider.max;
      mirror.hidden=slider.hidden=steps.length<2;
      slider.oninput=()=>{
        const i=Number(slider.value)-1;
        showCancelledOutput(result,steps[i].cancelled,document.documentElement.lang);
        const projection=steps[i].projection;
        const view=projection?.candidates?.[0]?.artifact?.view;
        const artifact=projection?.candidates?.[0]?.artifact;
        const messages=[];
        if(artifact?.relations?.some(row=>['overlay','side','magnifier'].includes(row.kind)))
          messages.push(word.extraViews);
        if(!view&&source.split('\n').some(line=>/^\s*\(.*\)\s*표준보기\.[^\s]+\.\s*$/u.test(line)))
          messages.push(word.unnamedView);
        if(view?.kind==='scene'&&view.elements?.some(dot=>dot.kind==='circle'&&dot.center?.length===2&&
          dot.center.some((value,j)=>{
            const bounds=j===0?view.horizontal:view.vertical;
            return bounds&&Number.isFinite(Number(value))&&
              (Number(value)<Number(bounds[0])||Number(value)>Number(bounds[1]));
          })))messages.push(word.outsideView);
        const summary=bookNotice(steps,i,word,messages);
        if(notice.textContent!==summary)notice.textContent=summary;
        notice.hidden=!summary;
        clearPlotLinks(graph);
        let draw;
        if(projection?.status==='ready'&&view?.kind==='scene'){
          // 좁은 화면에서는 그림판을 작게 잡아 글자가 덜 줄어들게 한다.
          const narrow=article.clientWidth<420;
          graph.width=narrow?480:640;graph.height=narrow?300:400;graph.hidden=false;
          graph.setAttribute('aria-label',word.figure);
          drawScene(graph,projection,view);
        }else if(view?.kind==='result_table')graph.hidden=true;
        else draw=key=>plot(graph,source===page.글?[steps]:[baseline,steps],i,key);
        const rows=renderTables(table,steps,i);
        if(draw)linkPlot(graph,rows,draw);
        choice.refresh();
        result.textContent=steps.slice(0,i+1).map((step,index)=>{
          const previous=baseline[index]?.text;
          const separator=previous?.includes('\n')||step.text.includes('\n')?' →\n':' → ';
          const before=source!==page.글&&previous!==undefined?previous+separator:'';
          return [word.step+' '+(index+1),...step.alerts,before+step.text].join('\n');
        }).join('\n');
      };
      slider.oninput();
      const media=matchMedia('(prefers-color-scheme:dark)');
      if(!graph.dataset.theme){
        graph.dataset.theme='yes';
        const redraw=()=>{if(graph.isConnected)slider.oninput();else media.removeEventListener('change',redraw)};
        media.addEventListener('change',redraw);
      }
    }catch(error){if(mine===token){
      clearPlotLinks(graph);graph.hidden=true;table.replaceChildren();choice.refresh();
      const source=값넣(page.글,values);
      await showError(result,error,source,word,()=>mine===token,bookProject(source)?.files);
    }}
    finally{if(mine===token){
      run.disabled=false;
      if(held&&document.activeElement===document.body)run.focus({preventScroll:true});
    }}
  };
  for(const [i,m] of marks.entries()){
    const label=element('label',m.이름+' '),input=element('input'),shown=element('output',m.값);
    Object.assign(input,{type:'range',min:m.밑,max:m.위,step:m.간격,value:m.값});
    input.setAttribute('aria-label',m.이름);
    input.oninput=()=>{values[i]=input.value;shown.textContent=input.value};
    label.append(shown,input);article.append(label);
  }
  const mirror=element('label',word.mirror);
  mirror.className='book-mirror';
  mirror.append(slider);
  result.before(choice.root);
  article.append(mirror);
  mirror.hidden=true;
  if(marks.length){run.onclick=render;article.append(run)}
  await render();
  check.push(async()=>{
    if(!baseline)throw Error('missing');
    const current=await calculate(page.글);
    if(current.length!==baseline.length||current.some((step,i)=>step.hash!==baseline[i].hash))throw Error('different');
    return current.length;
  });
 }
 if(!check.length)return;
 const verify=element('button',word.mirror+' · '+word.verify);
 const status=element('p');
 status.setAttribute('role','status');
 verify.onclick=async()=>{
   verify.disabled=true;
   status.textContent=word.busy;
   try{
     let count=0;
     for(const test of check)count+=await test();
     status.textContent=word.equal+' '+count;
   }catch{status.textContent=word.error}
   finally{verify.disabled=false}
 };
 const controls=element('div');
 controls.className='verify';
 const mirror=host.querySelector('label:has(input[aria-label])');
 if(mirror&&host.closest('.book-single'))controls.append(mirror);
 controls.append(verify,status);
 host.append(controls);
}

function makeChoice(graph,table,word){
 const root=element('section'),detail=element('details');
 const title=element('summary',word.table);
 root.setAttribute('role','group');
 root.setAttribute('aria-label',word.dataView);
 const heading=element('h3',word.dataView);
 root.append(heading);
 title.className='book-table-title';
 detail.append(title);
 root.append(graph,detail,table);
 root.hidden=true;
 return {root,refresh(){
   const both=!graph.hidden&&!!table.childElementCount;
   root.hidden=graph.hidden&&!table.childElementCount;
   detail.hidden=!both;
   table.hidden=!table.childElementCount;
   if(both)detail.append(table);
   else root.append(table);
 }};
}
function groupRows(steps,last){
 const groups=new Map();
 for(let i=0;i<=last;i++){
   for(const cells of steps[i].observations){
     const key=JSON.stringify(cells.map(cell=>cell.name));
     if(!groups.has(key))groups.set(key,[]);
     groups.get(key).push({cells,step:i});
   }
 }
 return groups;
}
function observationLabel(value){
 return /^-?\d+\/1$/u.test(value)?value.slice(0,-2):value;
}
function clearPlotLinks(graph){
 graph.onclick=graph.onkeydown=null;
 graph.removeAttribute('tabindex');
}
function linkPlot(graph,rows,draw){
 const points=draw();
 if(!points)return;
 const keys=[...new Set(points.map(p=>p.key))].filter(key=>rows.has(key));
 if(!keys.length)return;
 let current,clear;
 const select=key=>{
   const row=rows.get(key);
   if(!row||!keys.includes(key))return;
   clear?.();current=key;clear=markObservation(row);
   const detail=row.closest('details');
   if(detail)detail.open=true;
   draw(key);
   row.scrollIntoView?.({block:'nearest'});
 };
 for(const key of keys)bindObservation(rows.get(key),()=>select(key));
 graph.tabIndex=0;
 graph.onclick=event=>{
   const r=graph.getBoundingClientRect();
   if(!r.width||!r.height)return;
   const key=nearestObservation(points,(event.clientX-r.left)*graph.width/r.width,
     (event.clientY-r.top)*graph.height/r.height,10*graph.width/r.width);
   if(key)select(key);
 };
 graph.onkeydown=event=>{
   if(event.altKey||event.ctrlKey||event.metaKey||event.isComposing)return;
   const step={ArrowLeft:-1,ArrowRight:1,ArrowUp:-1,ArrowDown:1}[event.key];
   if(!step&&!['Enter',' '].includes(event.key))return;
   event.preventDefault();
   const i=keys.indexOf(current);
   select(keys[Math.min(keys.length-1,Math.max(0,i+(step??0)))]);
 };
}
function renderTables(host,steps,index){
 const targets=new Map();
 host.replaceChildren();
 for(const rows of groupRows(steps,index).values()){
   const table=element('table');
   const head=table.createTHead().insertRow();
   rows[0].cells.forEach(cell=>head.append(element('th',cell.name)));
   const body=table.createTBody();
   for(const {cells,step} of rows){
     const row=body.insertRow();
     targets.set(cells,row);
     if(steps.length>1&&step===index){
       row.setAttribute('aria-current','step');
       row.style.fontWeight='bold';
     }
     for(const cell of cells)row.append(element('td',observationLabel(cell.value)));
   }
   host.append(table);
 }
 return targets;
}
function drawScene(canvas,projection,view){
 const ctx=canvas.getContext('2d');
 const ink=getComputedStyle(canvas).color;
 // Bar scenes use the shared renderer's centered, measured labels.
 const elements=view.elements;
 const centeredBars=view.table_projection?.schema==='ddn.public_observation_table_projection.v2'
   &&elements[0]?.kind==='text'&&elements[1]?.kind==='polygon'
   &&elements.length>=5&&(elements.length-2)%3===0
   &&elements.slice(2).every((item,i)=>item.kind===(i%3===0?'polygon':'text'));
 const rendered=renderAuthoredBogae(ctx,canvas.width,canvas.height,{bogae_projection:projection},{
   overlayStyle:{color:ink},compactXY:centeredBars
 });
 // A single position marker can be much smaller than a screen pixel.
 if(rendered?.family!=='scene'||view.elements.length!==1||view.elements[0].kind!=='circle')return;
 const dot=view.elements[0];
 const [left,right]=view.horizontal.map(BigInt),[bottom,top]=view.vertical.map(BigInt);
 const scale=Math.min((canvas.width-36)/Number(right-left),(canvas.height-36)/Number(top-bottom));
 if(!Number.isFinite(scale)||scale<=0||Number(dot.radius)*scale>=8)return;
 const x=canvas.width/2+Number(BigInt(dot.center[0])-left)*scale-Number(right-left)*scale/2;
 const y=canvas.height/2-Number(BigInt(dot.center[1])-bottom)*scale+Number(top-bottom)*scale/2;
 ctx.save();ctx.fillStyle=ink;ctx.beginPath();ctx.arc(x,y,8,0,Math.PI*2);ctx.fill();ctx.restore();
}
function plotNumber(value){
 const [n,d=1]=String(value).split('/');
 return value?Number(n)/Number(d):NaN;
}
// The table below the graph keeps the exact values. These are only axis marks.
function plotLabels(lo,hi){
 const whole=n=>String(Math.trunc(Math.abs(n))).length;
 const text=(n,digits)=>String(Number.isInteger(n)?n:Number(n.toPrecision(Math.max(digits,whole(n)))));
 const far=(n,digits)=>Math.abs(Number(text(n,digits))-n)>(hi-lo)/50;
 let digits=4;
 while(digits<17&&lo!==hi&&(far(lo,digits)||far(hi,digits)))digits+=1;
 return [text(lo,digits),text(hi,digits)];
}
function plot(canvas,runs,index,selectedKey){
 const current=groupRows(runs.at(-1),runs.at(-1).length-1);
 const selected=[...current].find(([,rows])=>rows.length>=2&&rows[0].cells.length>=2);
 if(!selected){canvas.hidden=true;return}
 const [key,rows]=selected;
 const seriesRows=runs.map(run=>(groupRows(run,run.length-1).get(key)??[]).map(row=>row.cells));
 const first=rows[0].cells;
 index=rows.filter(row=>row.step<=index).length-1;
 const series=[];
 const ink=getComputedStyle(canvas).color;
 const dark=matchMedia('(prefers-color-scheme:dark)').matches;
 const colors=dark?['#91ddb8','#cbb2f5','#f4be86','#9dd8f6']:['#175c46','#714c9f','#9a4a1e','#355b6d'];
 for(const [j,cell] of first.entries()){
   if(j===0)continue;
   const color=cell.name.includes('파랑')?(dark?'#91c7ff':'#165bb1'):cell.name.includes('빨강')?(dark?'#ff9eaa':'#b42530'):colors[(j-1)%colors.length];
   for(const [k,run] of runs.entries()){
     if(seriesRows[k].length!==rows.length)continue;
     const points=seriesRows[k].map(row=>plotNumber(row?.[j]?.value));
     const places=seriesRows[k].map(row=>plotNumber(row?.[0]?.value));
     if(points.every(Number.isFinite))series.push({name:cell.name,points,places,cells:seriesRows[k],color,previous:run!==runs.at(-1)});
   }
 }
 canvas.hidden=!series.length||rows.length<2;
 if(canvas.hidden)return;
 const all=series.flatMap(s=>s.points);
 const ctx=canvas.getContext('2d'),lo=Math.min(...all),hi=Math.max(...all);
 const visible=series.filter(s=>!s.previous);
 canvas.height=226+visible.length*22;
 const [loText,hiText]=plotLabels(lo,hi);
 // Rows sit at their first value only while it keeps growing. A repeated or
 // returning value (or a name) has no single place, so those rows stay in order.
 const placed=series.every(s=>s.places.every((n,i)=>Number.isFinite(n)&&(i===0||n>s.places[i-1])));
 const near=placed?Math.min(...series.map(s=>s.places[0])):0;
 const far=placed?Math.max(...series.map(s=>s.places.at(-1))):Math.max(1,rows.length-1);
 ctx.font='17px system-ui';
 const left=Math.max(48,Math.ceil(Math.max(ctx.measureText(loText).width,ctx.measureText(hiText).width))+12);
 const x=(s,i)=>left+(503-left)*((placed?s.places[i]:i)-near)/(far-near);
 const y=n=>170-(n-lo)*140/(hi-lo||1);
 ctx.fillStyle=ink;
 ctx.fillText(loText,4,175);if(hi!==lo)ctx.fillText(hiText,4,30);
 ctx.fillText(first[0].name,42,216);
  const xLabels=rows.map(row=>observationLabel(row.cells[0].value));
 const main=visible[0]??series[0],most=(canvas.width-8-left)/2;
 const mark=(i,shift)=>{
   const at=x(main,i),wide=Math.min(most,ctx.measureText(xLabels[i]).width);
   ctx.fillText(xLabels[i],Math.max(4,Math.min(at-shift(wide),canvas.width-4-wide)),193,most);
 };
 const middle=wide=>wide/2,widest=Math.max(...xLabels.map(text=>ctx.measureText(text).width));
 // The end marks move inward to stay on the canvas, so they need half a width more.
 if(!placed&&Math.max(widest+8,widest*1.5)*(rows.length-1)<=503-left)rows.forEach((_,i)=>mark(i,middle));
 else{mark(0,()=>0);mark(rows.length-1,()=>10)}
 const links=[];
 for(const s of series){
   ctx.beginPath();ctx.setLineDash(s.previous?[6,4]:[2,3]);
   const radius=s.points.length>140?1.15:s.points.length>60?2:3.5;
   ctx.strokeStyle=s.color;ctx.lineWidth=1;ctx.globalAlpha=0.55;
   s.points.forEach((n,i)=>ctx.lineTo(x(s,i),y(n)));ctx.stroke();
   ctx.globalAlpha=1;ctx.fillStyle=s.color;
   // Each observation stays visible, even when several share a pixel.
   s.points.forEach((n,i)=>{
     ctx.beginPath();ctx.arc(x(s,i),y(n),radius,0,Math.PI*2);ctx.fill();
     if(!s.previous&&i<=index)links.push({key:s.cells[i],x:x(s,i),y:y(n)});
   });
   if(!s.previous&&index>=0){
     ctx.beginPath();ctx.fillStyle=s.color;ctx.arc(x(s,index),y(s.points[index]),7,0,Math.PI*2);ctx.fill();
   }
 }
 ctx.setLineDash([]);
 for(const point of links)if(point.key===selectedKey){
   ctx.beginPath();ctx.strokeStyle=ink;ctx.lineWidth=2;
   ctx.arc(point.x,point.y,10,0,2*Math.PI);ctx.stroke();
 }
 visible.forEach((s,i)=>{ctx.fillStyle=s.color;ctx.fillText(s.name,20,241+i*22)});
 canvas.setAttribute('aria-label',visible.map(s=>s.name).join(' · '));
 return links;
}
