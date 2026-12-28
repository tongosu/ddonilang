import {runHostStep} from '../runtime/host_step_watchdog.js';
import {bookText} from './book_text.mjs';
import {renderAuthoredBogae} from './authored_bogae_renderer.js';
import {createRuntimeBridgeV1} from '../runtime/runtime_bridge.js';
import {playPage,bookSettings,showError} from './book_play.mjs';
import {매김찾,값넣} from './book_controls.mjs';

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
async function calculate(source){
 const {count=1,profile}=bookSettings(source);
 if(!Number.isSafeInteger(count)||count<1||count>128)throw Error('count');
 const bridge=createRuntimeBridgeV1();
 let session,stopped=false;
 try{
  const project=bookProject(source);
  if(project){
    const text=JSON.stringify({source_profile:profile,module_name:'',source_snapshot:project});
    const projectRuntimeArtifactText=await bridge.authoredProjectOperation({operation:'create',text});
    session=await bridge.createSession({projectRuntimeArtifactText,sourceProfileIdentity:profile});
  }else{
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
   const rows=display.rows?.filter(row=>row.madi===result.tick_id);
   const tables=result.public_observation_table_projection?.tables??[];
   const observations=tables.flatMap(table=>table.rows.filter(row=>row.committed_madi===result.tick_id)
     .map(row=>row.cells.map((cell,j)=>({name:table.columns[j].label,value:cell.value_text}))));
   const human=result.human_output_display;
   const labels=new Map();
   if(human?.state_hash===result.state_hash&&human.schema==='ddn.human-output-display.v1'){
     for(const row of human.rows??[]){
       if(row.madi===result.tick_id&&typeof row.text==='string')labels.set(row.line_no,row.text);
     }
   }
   const text=rows?rows.map(row=>labels.get(row.line_no)??row.text):display.texts??[];

   steps.push({hash:result.state_hash,text:text.join('\n'),observations,projection:result.bogae_projection});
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
  if(/눌렸나/u.test(page.글.replace(/\/\/[^\n]*/gu,''))){
    playPage(page,article,word);
    continue;
  }
  const code=element('pre',page.글);
  const toggle=element('button',word.show);
  code.hidden=true;toggle.setAttribute('aria-expanded','false');
  toggle.onclick=()=>{code.hidden=!code.hidden;toggle.setAttribute('aria-expanded',String(!code.hidden))};
  const result=element('pre',word.busy);
  result.tabIndex=0;result.setAttribute('role','status');
  article.append(result,toggle,code);
  if(!page.글.trim()){result.textContent='';continue}
  const marks=매김찾(page.글),values={};
  let baseline,token=0;
  const graph=element('canvas');graph.width=520;graph.height=200;graph.style.maxWidth='100%';graph.hidden=true;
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
    try{
      const source=값넣(page.글,values);
      const steps=await calculate(source);
      if(mine!==token)return;
      baseline??=steps;
      slider.max=String(steps.length);slider.value=slider.max;
      mirror.hidden=slider.hidden=steps.length<2;
      slider.oninput=()=>{
        const i=Number(slider.value)-1;
        const projection=steps[i].projection;
        const view=projection?.candidates?.[0]?.artifact?.view;
        if(projection?.status==='ready'&&view?.kind==='scene'){
          // 좁은 화면에서는 그림판을 작게 잡아 글자가 덜 줄어들게 한다.
          const narrow=article.clientWidth<420;
          graph.width=narrow?480:640;graph.height=narrow?300:400;graph.hidden=false;
          graph.setAttribute('aria-label',word.figure);
          drawScene(graph,projection,view);
        }else plot(graph,source===page.글?[steps]:[baseline,steps],i);
        renderTables(table,steps,i);
        choice.refresh();
        result.textContent=steps.slice(0,i+1).map((step,index)=>{
          const before=source!==page.글?baseline[index]?.text+' → ':'';
          return word.step+' '+(index+1)+'\n'+before+step.text;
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
      graph.hidden=true;table.replaceChildren();choice.refresh();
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
 title.className='book-table-title';
 detail.append(title);
 root.append(graph,detail,table);
 return {root,refresh(){
   const both=!graph.hidden&&!!table.childElementCount;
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
function renderTables(host,steps,index){
 host.replaceChildren();
 for(const rows of groupRows(steps,index).values()){
   const table=element('table');
   const head=table.createTHead().insertRow();
   rows[0].cells.forEach(cell=>head.append(element('th',cell.name)));
   const body=table.createTBody();
   for(const {cells,step} of rows){
     const row=body.insertRow();
     if(steps.length>1&&step===index){
       row.setAttribute('aria-current','step');
       row.style.fontWeight='bold';
     }
     for(const cell of cells)row.append(element('td',observationLabel(cell.value)));
   }
   host.append(table);
 }
}
function drawScene(canvas,projection,view){
 const ctx=canvas.getContext('2d');
 const ink=getComputedStyle(canvas).color;
 const rendered=renderAuthoredBogae(ctx,canvas.width,canvas.height,{bogae_projection:projection},{overlayStyle:{color:ink}});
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
function plot(canvas,runs,index){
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
     const points=seriesRows[k].map(row=>{
       const value=row?.[j]?.value;
       if(!value)return NaN;
       const [n,d=1]=String(value).split('/');
       return Number(n)/Number(d);
     });
     if(points.every(Number.isFinite))series.push({name:cell.name,points,color,previous:run!==runs.at(-1)});
   }
 }
 canvas.hidden=!series.length||rows.length<2;
 if(canvas.hidden)return;
 const all=series.flatMap(s=>s.points);
 const ctx=canvas.getContext('2d'),lo=Math.min(...all),hi=Math.max(...all);
 const visible=series.filter(s=>!s.previous);
 canvas.height=226+visible.length*22;
 const x=i=>48+455*i/Math.max(1,rows.length-1);
 const y=n=>170-(n-lo)*140/(hi-lo||1);
 ctx.font='17px system-ui';
 ctx.fillStyle=ink;
 ctx.fillText(String(lo),4,175);if(hi!==lo)ctx.fillText(String(hi),4,30);
 ctx.fillText(first[0].name,42,216);
  const xLabels=rows.map(row=>observationLabel(row.cells[0].value));
 ctx.fillText(xLabels[0]??'',x(0),193);
 const lastLabel=xLabels.at(-1)??'';
 const rightEdge=canvas.width-Math.ceil(ctx.measureText(lastLabel).width);
 ctx.fillText(lastLabel,Math.min(x(xLabels.length-1)-10,rightEdge),193);
 for(const s of series){
   ctx.beginPath();ctx.setLineDash(s.previous?[6,4]:[]);
   ctx.strokeStyle=s.color;ctx.lineWidth=3;
   s.points.forEach((n,i)=>ctx.lineTo(x(i),y(n)));ctx.stroke();
   if(!s.previous&&index>=0){
     ctx.beginPath();ctx.fillStyle=s.color;ctx.arc(x(index),y(s.points[index]),7,0,Math.PI*2);ctx.fill();
   }
 }
 visible.forEach((s,i)=>{ctx.fillStyle=s.color;ctx.fillText(s.name,20,241+i*22)});
 canvas.setAttribute('aria-label',visible.map(s=>s.name).join(' · '));
}
