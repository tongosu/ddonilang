(()=>{'use strict';
const 만=(t,c,x)=>{const e=document.createElement(t);if(c)e.className=c;if(x!=null)e.textContent=x;return e},$=x=>document.getElementById(x);

const {글,결과}=globalThis.또니랑첫답;
let loading;
const engineURL=new URL('../engine.js',document.currentScript.src).href;
function 엔진받기(){
  if(globalThis.또니랑엔진)return Promise.resolve(globalThis.또니랑엔진);
  if(loading)return loading;
  const notice=$('띠글');
  notice.setAttribute('role','status');
  notice.textContent='Loading engine';
  loading=new Promise((resolve,reject)=>{
    const script=만('script');
    script.src=engineURL;
    script.onload=()=>{
      if(!globalThis.또니랑엔진)return reject(Error('Could not open the engine.'));
      notice.textContent='';
      resolve(globalThis.또니랑엔진);
    };
    script.onerror=()=>reject(Error('Could not load the engine. Try again.'));
    document.head.append(script);
  }).catch(error=>{loading=null;notice.textContent=error.message;throw error});
  return loading;
}
const 엔진={async 돌리기(...args){return (await 엔진받기()).돌리기(...args)}};
let 줄=Promise.resolve();const 차례=f=>줄=줄.then(f,f);
const 수=t=>{const m=/^(-?\d+)\/(\d+)$/.exec(t);return m?m[1]/m[2]:Number(t)},짧=t=>/^-?\d+\/1$/.test(t)?t.slice(0,-2):t;
function 칸(틀){const 그=틀.dataset.그림,굴=만('div','굴'),속=만('div','속'),s=만('textarea'),o=만('pre'),못=만('p','못');못.setAttribute('role','status');s.spellcheck=false;s.setAttribute('wrap','off');s.setAttribute('aria-label','Editable Ddonilang program');s.value=글[틀.dataset.글];속.append(s,o);굴.append(속);const [앞글,...뒷글]=글[틀.dataset.글].split('\n\n('),뒤=뒷글.length?'\n\n('+뒷글.join('\n\n('):'';s.value=앞글;const 아래=만('p','아래답'),뜻=만('details','뜻');if(뒤){뜻.append(만('summary',null,'What these words mean'),만('pre',null,뒤.trim()))}else 뜻.hidden=true;let 판=null;
 if(그){const 둘=만('div','둘'),왼=만('div');판=만('div','그림');왼.append(굴,못);틀.dataset.먼저?둘.append(판,왼):둘.append(왼,판);틀.append(둘)}else 틀.append(굴,아래,못,뜻);
 let 처음답=null;if(틀.dataset.견줌){const 줄=만('div','견줌'),b=만('button',null,'Run again and compare'),말=만('p');말.setAttribute('role','status');줄.append(b,말);굴.parentElement.append(줄);b.onclick=()=>{const 앞=답,t=s.value;if(!앞||돈!==t||탈){말.textContent='Run the program first.';return}b.disabled=true;말.textContent='Running…';차례(async()=>{try{const r=await 엔진.돌리기({마디수:앞.length},{'작품.ddn':t}),새=r.마디들.map(x=>x.출력),같=새.filter((m,i)=>JSON.stringify(m)===JSON.stringify(앞[i])).length;말.textContent=같===앞.length&&새.length===앞.length?`${앞.length} steps all match.`:`${앞.length} steps, ${같} match.`;틀기()}catch(e){말.textContent='Could not run again.'}b.disabled=false})};s.addEventListener('input',()=>말.textContent='')}
 const 첫=결과[틀.dataset.글];
 const 안내=raw=>{
  const line=String(raw??'').split('\n')[0].replace(/^[A-Z][A-Z0-9_]+:\s*/,'');
  const unit=/단위 차원이 다릅니다:\s*([^\s]+) vs ([^\s]+)/.exec(line);
  if(unit)return 'The units have different dimensions: '+unit[1]+' / '+unit[2];
  if(/재결속 형식이 맞지 않습니다:\s*기대 수, 실제 글/.test(line))return 'Expected a number, but got text.';
  if(/^파싱 실패/.test(line))return 'Check the parentheses and final period. The faded result is from before your edit.';
  return 'Could not run. Check the expression and the value types.';
 };
 let 돈=s.value,답=첫.답??null,탈=첫.탈?안내(첫.탈):'',번=0,기다,때=0,시계;
 const 쓰기=()=>{const L=s.value.split('\n'),맞=답&&돈===s.value,zs=돈.split('\n').flatMap((l,i)=>(!돈.startsWith('#!日本語')&&틀.dataset.글.startsWith('토끼')?/(?<!보여)주기\.$/:/ (보여주기|表示)\./).test(l)?[i]:[]);o.replaceChildren();틀.classList.toggle('묵',!맞||!!탈);
  L.forEach((l,i)=>{const g=/(-?\d+(?:\.\d+)?)(?=\)?\s*(?:매김|調整))/.exec(l);if(g){o.append(l.slice(0,g.index));const b=만('span','수',g[1]);b.tabIndex=0;b.setAttribute('role','slider');b.setAttribute('aria-label','Drag to change the number');b.setAttribute('aria-valuenow',g[1]);끌(b,i,+g[1],l);o.append(b,l.slice(g.index+g[1].length))}else o.append(l);
   const k=zs.indexOf(i);if(답&&!그&&k>=0&&L.length===돈.split('\n').length&&답.every(m=>m.length===zs.length)){const v=만('span','값');답.slice(0,8).forEach(m=>v.append(만('span',null,짧(m[k]))));o.append(v)}o.append('\n')});if(답&&!그&&!o.querySelector('.값')&&맞&&!탈)o.append(만('span','값 끝값','→ '+답.flat().map(짧).join(' ')));못.textContent=탈.replace(/ \(\d+:\d+\).*/s,'');아래.replaceChildren();if(답&&!그&&맞&&!탈&&굴.scrollWidth>굴.clientWidth+4){답.flat().slice(0,8).forEach(x=>아래.append(만('span',null,짧(x))));o.querySelectorAll('.값').forEach(v=>{v.hidden=true;v.setAttribute('aria-hidden','true')})}};
 const 돌=()=>{const 나=++번,t=s.value;차례(async()=>{if(나!==번)return;let r;try{r=await 엔진.돌리기({},{'작품.ddn':t+뒤})}catch(e){r={됨:false,까닭:String(e.message??e)}}if(나!==번)return;if(r.됨){답=r.마디들.map(x=>x.출력);돈=t;탈='';if(그)틀기()}else 탈=안내(r.탈?.글??r.까닭);쓰기()})};
 const 고침=()=>{번++;쓰기();clearTimeout(기다);기다=setTimeout(돌,220)};s.oninput=고침;
 function 끌(b,i,v0,l){l=s.value.split('\n').slice(i).join('\n')+' ';const r=/(?:범위|範囲)[:=]\s*(-?[\d.]+?)\.\.(-?[\d.]+?)\.\s/.exec(l),d=/(?:간격|刻み)[:=]\s*(\d+(?:\.\d+)?)\./.exec(l),자=(d[1].split('.')[1]??'').length;const 놓=v=>{v=Math.max(+r[1],Math.min(+r[2],v)).toFixed(자);const L=s.value.split('\n'),새=L[i].replace(/(-?\d+(?:\.\d+)?)(?=\)?\s*(?:매김|調整))/,v);if(새!==L[i]){L[i]=새;s.value=L.join('\n');고침()}};
  b.onpointerdown=e=>{e.preventDefault();const x=e.clientX,mv=q=>놓(v0+Math.round((q.clientX-x)/16)*+d[1]),up=()=>{removeEventListener('pointermove',mv);removeEventListener('pointerup',up);removeEventListener('pointercancel',up)};addEventListener('pointermove',mv);addEventListener('pointerup',up);addEventListener('pointercancel',up)};b.onkeydown=e=>{const k={ArrowLeft:-1,ArrowDown:-1,ArrowRight:1,ArrowUp:1}[e.key];if(k){e.preventDefault();놓(v0+k*+d[1]);o.querySelector('.수')?.focus()}}}
 function 틀기(){clearInterval(시계);const 조용=matchMedia('(prefers-reduced-motion:reduce)').matches;때=조용?답.length-1:0;그려();if(!조용)시계=setInterval(()=>{if(때<답.length-1){때++;그려()}else clearInterval(시계)},45)}
 function 그려(){const n=답.map(m=>수(m[0])),W=틀.dataset.먼저?640:520,H=틀.dataset.먼저?330:300,X=i=>14+i/(n.length-1)*(W-28),Y=v=>H-26-v/100*(H-52),p=a=>a.map(([x,y])=>x.toFixed(1)+','+y.toFixed(1)).join(' '),모=n.map((v,i)=>[X(i),Y(v)]);판.innerHTML=`<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Ball height at each step"><path d="M0 ${H-14}H${W}" stroke="#1c2321" stroke-width="2"/><polyline points="${p(모)}" fill="none" stroke="#d5d8d0" stroke-width="2"/><polyline points="${p(모.slice(0,때+1))}" fill="none" stroke="#1c5d4a" stroke-width="3" stroke-linejoin="round"/><circle cx="${모[때][0]}" cy="${모[때][1]}" r="11" fill="#c4521b"/></svg>`}
 if(!그){let 폭=굴.clientWidth;new ResizeObserver(()=>{if(폭!==굴.clientWidth){폭=굴.clientWidth;쓰기()}}).observe(굴);document.fonts?.ready.then(()=>쓰기())} 쓰기();if(그&&답)틀기();return 돌}document.querySelectorAll('main .칸').forEach(칸);
$('말').onchange=e=>{location.href=e.target.value};
})();

