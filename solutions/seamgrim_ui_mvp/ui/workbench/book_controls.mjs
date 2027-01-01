const 책매김꼴=/([\p{L}\p{N}_]+)(?::[\p{L}\p{N}_]+)?\s*:=\s*(?<open>\()?(?<value>-?\d+(?:\.\d+)?)(?<close>\))?\s*(?:매김|調整)\s*\{\s*(?:범위|範囲)\s*(?<delimiter>[:=])\s*(-?\d+(?:\.\d+)?)\.\.=?\s*(-?\d+(?:\.\d+)?)\.\s*(?:간격|刻み)\s*\k<delimiter>\s*(\d+(?:\.\d+)?)\.?\s*\}/gu;
// 글과 주석 안의 예시는 선언이 아니다. 원문의 줄과 위치는 그대로 둔다.
function 매김검사(글){
 const 가림=글.replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//gu,s=>s.replace(/[^\n]/g,' '));
 const marks=[],issues=[];
 const 선언=[...가림.matchAll(/(?<![\p{L}\p{N}_])(?:매김|調整)\s*\{/gu)];
 if(!선언.length)return {marks,issues};
 const 읽은곳=new Set();
 const 줄시작=[0];
 for(const 줄끝 of 가림.matchAll(/\n/g))줄시작.push(줄끝.index+1);
 const 줄찾기=위치=>{
  let 밑=0,위=줄시작.length;
  while(밑+1<위){
   const 중간=Math.floor((밑+위)/2);
   if(줄시작[중간]<=위치)밑=중간;
   else 위=중간;
  }
  return 밑;
 };
 for(const m of 가림.matchAll(책매김꼴)){
  if(!!m.groups.open!==!!m.groups.close)continue;
  const 위치=m.index+m[0].search(/(?:매김|調整)\s*\{/u);
  읽은곳.add(위치);
  // 한국어 등호 꼴은 괄호가 필요하다. 엔진의 정확한 안내를 그대로 보인다.
  if(!m.groups.open&&m.groups.delimiter==="="&&m[0].includes("매김"))continue;
  const 밑=+m[6],위=+m[7],값=+m.groups.value,간격=+m[8];
  if(![밑,위,값,간격].every(Number.isFinite)||밑>위||간격<=0){
   issues.push({줄:줄찾기(위치),kind:'markSyntax'});
  }else if(값<밑||값>위){
   issues.push({줄:줄찾기(위치),kind:'markOutside'});
  }else{
   const 시작=m.index+m[0].indexOf(m.groups.value,m[0].indexOf(':=')+2);
   const 줄=줄찾기(시작);
   marks.push({줄,이름:m[1],값:m.groups.value,밑,위,간격:m[8],자리:시작-줄시작[줄]});
  }
 }
 for(const d of 선언)if(!읽은곳.has(d.index))issues.push({줄:줄찾기(d.index),kind:'markSyntax'});
 return {marks,issues};
}
const 매김찾=글=>매김검사(글).marks;
function 값넣(글,v){
 if(!v)return 글;
 const L=글.split('\n');
 const marks=매김찾(글);
 // 같은 줄의 앞 값이 길어져도 뒤 값의 원래 위치가 바뀌지 않게 한다.
 for(let i=marks.length-1;i>=0;i--){
  const m=marks[i];
  if(v[i]!=null)L[m.줄]=L[m.줄].slice(0,m.자리)+v[i]+L[m.줄].slice(m.자리+m.값.length);
 }
 return L.join('\n');
}
export {매김검사,매김찾,값넣};
