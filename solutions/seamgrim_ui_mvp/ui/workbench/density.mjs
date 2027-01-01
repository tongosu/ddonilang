const el=s=>document.querySelector(s);
const input=el('input[type=file]'),note=el('#note'),section=el('section'),day=el('#day'),lane=el('#lane'),canvas=el('canvas');
const ctx=canvas.getContext('2d');
let ticks=[],count=0,min=0,max=0;
function paint(){
 const t=ticks[day.valueAsNumber-1];if(!t)return;
 const start=Number(lane.value),all=start<0,first=all?0:start,rows=all?count/10:10;
 const w=canvas.width=canvas.clientWidth,h=canvas.height=canvas.clientHeight;
 const bins=new Uint16Array(w*h),sick=new Uint16Array(w*h),pixels=ctx.createImageData(w,h);
 let shown=0,ill=0;
 for(let j=0;j<count;j++){
  const group=Math.floor(t.ids[j]/10);
  if(group<first||group>=first+rows)continue;
  const x=Math.floor(18+(t.positions[j]-min)/(max-min)*(w-36)),y=Math.floor(18+(group-first)/rows*(h-36));
  const k=y*w+x;bins[k]++;shown++;if(t.remaining_days[j]>0){sick[k]++;ill++}
 }
 for(let k=0;k<bins.length;k++)if(bins[k]){
  const n=bins[k];pixels.data[k*4]=Math.round(215*sick[k]/n);pixels.data[k*4+1]=45;
  pixels.data[k*4+2]=Math.round(190*(1-sick[k]/n));pixels.data[k*4+3]=Math.min(255,80+35*n);
 }
 ctx.putImageData(pixels,0,0);
 note.textContent=t.day+'일 · '+shown.toLocaleString()+'명 / 전체 '+count.toLocaleString()+'명 · 아픈 사람 '+ill.toLocaleString()+'명 · 같은 칸에 모인 사람이 많을수록 진하게, 아픈 비율이 높을수록 빨갛게';
}
input.onchange=async()=>{
 section.hidden=true;ticks=[];
 try{
  const rows=(await input.files[0].text()).trim().split(/\r?\n/).map(JSON.parse);
  const record=rows.find(r=>r.id==='10000_0');
  const data=record.result.ticks;
  if(!data.length||data.length>100||data.some(t=>t.ids.length!==10000||t.positions.length!==10000||t.remaining_days.length!==10000||t.ids.some((id,i)=>id!==i)||t.positions.some(x=>!Number.isSafeInteger(x))||t.remaining_days.filter(n=>n>0).length!==t.ill_count))throw Error('record');
  ticks=data;count=10000;min=Math.min(...ticks.map(t=>Math.min(...t.positions)))-1;max=Math.max(...ticks.map(t=>Math.max(...t.positions)))+1;
  day.max=String(ticks.length);day.value='1';lane.replaceChildren(new Option('전체','-1'));
  for(let i=0;i<count/10;i+=10)lane.add(new Option((i+1)+'~'+(i+10)+'번 골목',String(i)));
  section.hidden=false;paint();
 }catch{ticks=[];section.hidden=true;note.textContent='만 명의 위치와 남은 병일이 있는 기록을 열어 주세요.'}
};
day.oninput=lane.onchange=paint;
canvas.onclick=e=>{
 if(!ticks.length)return;
 const group=Math.floor((e.offsetY-18)/(canvas.height-36)*count/10);
 if(group>=0&&group<count/10){lane.value=Number(lane.value)<0?String(Math.floor(group/10)*10):'-1';paint()}
};
window.addEventListener('resize',paint);
