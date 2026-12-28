const 책매김꼴=/([\p{L}\p{N}_]+)(?::[\p{L}\p{N}_]+)?\s*:=\s*\((-?\d+(?:\.\d+)?)\)\s*(?:매김|調整)\s*\{\s*(?:범위|範囲):\s*(-?\d+(?:\.\d+)?)\.\.(-?\d+(?:\.\d+)?)\.\s*(?:간격|刻み):\s*(\d+(?:\.\d+)?)\.?\s*\}/gu;
const 매김찾=t=>t.split('\n').flatMap((l,줄)=>/^\s*\/\//.test(l)?[]:[...l.matchAll(책매김꼴)].map(m=>({줄,이름:m[1],값:m[2],밑:+m[3],위:+m[4],간격:m[5],자리:m.index+m[0].indexOf('(')+1})));
function 값넣(글,v){if(!v)return 글;const L=글.split('\n');매김찾(글).forEach((m,i)=>{if(v[i]!=null)L[m.줄]=L[m.줄].slice(0,m.자리)+v[i]+L[m.줄].slice(m.자리+m.값.length)});return L.join('\n')}

export {매김찾,값넣};
