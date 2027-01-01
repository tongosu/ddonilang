// Korean display only. A final digit is read in Korean, a Latin letter by its Korean name.
export function nameParticle(name,closed,open){
 const last=Array.from(name.normalize('NFC')).pop()??'';
 const code=last.codePointAt(0)-0xAC00;
 const jong=code>=0&&code<11172?code%28:0;
 const liquid=jong===8||/[ㄹ178lr]/iu.test(last);
 const final=jong!==0||/[ㄱ-ㅎ013678flmnrsxz]/iu.test(last);
 return final&&!(closed==='으로'&&liquid)?closed:open;
}
export function adjustNameParticles(text){
 const pairs=[['으로','로'],['이라는','라는'],['이','가'],['을','를'],['은','는'],['과','와']];
 return text.replace(/‘([^’\n]+)’(으로|이라는|라는|이|가|을|를|은|는|과|와|로)(?=\s|[.,!?;:]|$)/gu,
  (all,name,particle)=>{
    const pair=pairs.find(p=>p.includes(particle));
    return '‘'+name+'’'+nameParticle(name,...pair);
  });
}
// 사람용 안내만 구성합니다. 진단·원문·증거·위치·실행 결과를 수정하지 않습니다.
const words = [{"id":"02","codes":["E_PARSE"],"contains":["파싱 실패: )"],"category":"온전하지 않음","what":"닫는 괄호가 없습니다.","why":"","how":"괄호 안 식을 확인하고 ')'를 붙이세요."},{"id":"39","codes":["E_PARSE"],"contains":["문장 종결: 짝이 없는 `)`"],"category":"온전하지 않음","what":"짝이 없는 ‘)’가 있습니다.","why":"","how":"앞에 ‘(’가 빠졌는지 보세요. 빠진 것이 없으면 이 ‘)’를 지우세요."},{"id":"40","codes":["E_PARSE"],"contains":["문장 종결: 짝이 없는 `]`"],"category":"온전하지 않음","what":"짝이 없는 ‘]’가 있습니다.","why":"","how":"앞에 ‘[’가 빠졌는지 보세요. 빠진 것이 없으면 이 ‘]’를 지우세요."},{"id":"03","codes":["E_PARSE"],"contains":["문장 종결"],"category":"온전하지 않음","what":"문장이 여기서 끝나지 않고 다른 말이 이어집니다.","why":"","how":"이 자리 앞에 빠진 기호나 이름이 있는지 보세요. 새 이름은 ‘이름 := 값.’으로 만듭니다."},{"id":"04","codes":["E_PARSE"],"contains":["파싱 실패: 표현식"],"category":"온전하지 않음","what":"값이나 계산식이 필요합니다.","why":"","how":"표시된 자리와 앞 문장의 식을 확인하세요."},{"id":"05","codes":["E_PARSE"],"contains":["알 수 없는 문자"],"category":"온전하지 않음","what":"이 자리의 기호를 읽을 수 없습니다.","why":"또니랑 문법에서 쓰지 않는 기호입니다.","how":"표시된 기호를 확인하세요."},{"id":"06","codes":["E_PARSE"],"contains":["문자열이 닫히지"],"category":"온전하지 않음","what":"글을 끝내는 따옴표가 없습니다.","why":"글의 시작과 끝을 따옴표로 표시해야 합니다.","how":"글의 끝에 닫는 따옴표를 붙이세요."},{"id":"07","codes":["E_CHECK_UNKNOWN_NAME","E_STATIC_VALIDATION"],"contains":["정의되지 않은 이름입니다"],"category":"모름","what":"사용한 이름을 찾지 못했습니다.","why":"","how":"이름의 철자와 앞선 정의를 확인하세요."},{"id":"08","codes":["E_RUNTIME_EXECUTION"],"contains":["0으로 나눌 수 없습니다"],"category":"온전하지 않음","what":"0으로 나눌 수 없습니다.","why":"","how":"나누는 값이 0이 되는 조건을 확인하세요."},{"id":"09","codes":["E_CHECK_TYPE_MISMATCH"],"contains":["피연산자 형식이 맞지"],"category":"온전하지 않음","what":"연산에 쓰인 값의 씨가 맞지 않습니다.","why":"","how":"연산에 맞는 씨의 값을 사용하세요."},{"id":"10","codes":["E_PARSE"],"contains":["같은 지역 범위에 같은 이름"],"category":"온전하지 않음","what":"이미 있는 이름입니다.","why":"","how":"값을 바꾸려면 ‘<-’를 쓰고, 새로 담으려면 다른 이름을 쓰세요."},{"id":"11","codes":["E_PARSE"],"contains":["E_FIXED64_LITERAL_RANGE"],"category":"온전하지 않음","what":"이 수 표기를 읽거나 표현할 수 없습니다.","why":"허용 범위를 벗어났거나 10진 표기가 잘못됐습니다.","how":"수의 크기와 소수점 표기를 확인하세요."},{"id":"15","codes":["E_CALL_REQUIRED_PIN_MISSING"],"contains":["E_CALL_REQUIRED_PIN_MISSING"],"category":"온전하지 않음","what":"필수 받는자리의 값이 빠졌습니다.","why":"호출한 정의는 필수 값을 모두 받아야 합니다.","how":"정의에 적힌 받는자리와 호출에서 빠진 값을 확인하세요."},{"id":"16","codes":["E_PARSE"],"contains":["해당하는 핀이 없습니다"],"category":"모름","what":"이 조사에 맞는 받는자리가 없습니다.","why":"호출한 정의에서 이 조사에 대응하는 받는자리를 찾지 못했습니다.","how":"정의의 받는자리 이름과 조사를 확인하세요."},{"id":"17","codes":["E_RUNTIME_TYPE_MISMATCH"],"contains":["E_RUNTIME_TYPE_MISMATCH"],"category":"온전하지 않음","what":"받는자리와 전달된 값의 씨가 다릅니다.","why":"","how":"받는자리에 맞는 씨의 값을 사용하세요."},{"id":"21","codes":["E_PARSE"],"contains":["을 찾을 수 없습니다","핀 '"],"category":"모름","what":"정의에 없는 받는자리입니다.","why":"","how":"정의에 적힌 받는자리 이름을 확인하세요."},{"id":"22","codes":["E_PARSE_CALL_PIN_DUPLICATE"],"contains":["인자가 중복되었습니다"],"category":"온전하지 않음","what":"같은 받는자리에 값이 두 번 있습니다.","why":"","how":"겹친 지정을 하나로 정리하세요."},{"id":"24","codes":["E_PARSE"],"contains":["E_SUM_MATCH_EXHAUSTIVE_REQUIRED"],"category":"온전하지 않음","what":"갈래 선택을 끝까지 확인할 수 없습니다.","why":"'아니면'이 없으면 선언된 모든 갈래를 한 번씩 다뤄야 합니다.","how":"빠지거나 겹친 갈래를 확인하세요."},{"id":"25","codes":["E_PARSE"],"contains":["E_SUM_BRANCH_UNKNOWN"],"category":"모름","what":"선언되지 않은 갈래입니다.","why":"이 고름씨에 그 갈래가 없습니다.","how":"고름씨에 적힌 갈래 이름을 확인하세요."},{"id":"30","codes":["E_RUNTIME_EXECUTION"],"contains":["E_ROOT_BINDING_TYPE_MISMATCH"],"category":"온전하지 않음","what":"다시 넣을 값의 씨와 단위가 맞지 않습니다.","why":"","how":"기대하는 씨와 단위에 맞는 값을 사용하세요."},{"id":"31","codes":["E_PARSE"],"contains":["를 알 수 없습니다. 핀 고정"],"category":"모름","what":"등록된 내용에서 단위를 찾지 못했습니다.","why":"이 단위 이름을 이 판에서 확인할 수 없습니다.","how":"단위 이름과 철자를 확인하세요."},{"id":"37","codes":["E_MODEL_RUN_PIN_UNKNOWN_CANDIDATE","E_MODEL_FRONTDOOR"],"contains":["알 수 없는 풀기 고정 핀: 푸는법"],"category":"아직 지원하지 않음","what":"이 풀이 지정은 아직 쓸 수 없습니다.","why":"이 표기는 정해져 있지만 아직 만들지 않았습니다.","how":"지금은 이 예제의 실행을 보류하세요."},{"id":"14","codes":["E_WORK_COST_REGISTRY_MISSING_CANDIDATE"],"contains":["E_WORK_COST_REGISTRY_MISSING_CANDIDATE"],"category":"","what":"이 호출을 실행할 준비 정보가 없습니다.","why":"","how":"호출한 셈씨 이름과 실행 안내를 확인하세요."},{"id":"19","codes":["E_TYPE_MISMATCH"],"contains":["선언씨"],"category":"","what":"받는자리에 적힌 씨를 확인할 수 없습니다.","why":"","how":"정의에 적힌 씨 이름을 확인하세요."},{"id":"33","codes":["E_PARSE","E_SELECTION_BOUNDS"],"contains":["CHARIM_INDEX_OUT_OF_RANGE"],"category":"","what":"자리 번호가 차림 범위를 벗어났습니다.","why":"","how":"차림의 크기와 자리 번호를 확인하세요."},{"id":"34","codes":["E_CHECK_TYPE_MISMATCH","E_STATIC_VALIDATION"],"contains":["차림 위치는 수여야 합니다"],"category":"","what":"차림의 자리 번호는 수여야 합니다.","why":"","how":"자리 번호에 수를 사용하세요."},{"id":"38","codes":["E_RUNTIME_EXECUTION"],"contains":["FATAL:CHARIM_INDEX_OUT_OF_RANGE"],"category":"","what":"자리 번호가 차림 범위를 벗어났습니다.","why":"","how":"차림의 크기와 자리 번호를 확인하세요."},{"id":"44","codes":["E_PARSE"],"contains":["파싱 실패: 파라미터"],"category":"온전하지 않음","what":"여는 괄호의 짝이 없는 것 같습니다.","why":"","how":"식 끝에 ')'를 붙였는지, 셈씨 머리의 받는자리를 바르게 적었는지 확인하세요."},{"id":"45","codes":["E_PARSE"],"contains":["파싱 실패: ]"],"category":"온전하지 않음","what":"대괄호 안을 여기까지만 읽었습니다.","why":"","how":"값 사이에는 쉼표를 넣고, 끝에는 ']'를 붙이세요. 수에 붙은 글자가 있으면 빼세요."},{"id":"46","codes":["E_PARSE"],"contains":["파싱 실패: 씨앗 종류"],"category":"온전하지 않음","what":"‘:’ 뒤에는 씨가 와야 합니다.","why":"","how":"이름에 값을 담을 때는 ‘점수 := 3.’처럼 ‘:=’를 쓰세요."},{"id":"47","codes":["E_PARSE"],"contains":["파싱 실패: 타입"],"category":"온전하지 않음","what":"‘:’ 뒤에는 씨가 와야 합니다.","why":"","how":"이름에 값을 담을 때는 ‘점수 := 3.’처럼 ‘:=’를 쓰세요."},{"id":"48","codes":["E_PARSE"],"contains":["파싱 실패: . ("],"category":"온전하지 않음","what":"여기에 마침표(.)가 필요합니다.","why":"","how":"마침표가 빠졌거나, 이름이나 씨를 띄어 쓴 것인지 보세요."},{"id":"49","codes":["E_PARSE"],"contains":["파싱 실패: { ("],"category":"온전하지 않음","what":"여기에 ‘{’가 필요합니다.","why":"","how":"할 일은 ‘{’와 ‘}’로 감쌉니다. ‘아니면’에 조건을 달려면 ‘아니면 (조건)이면 { … }’으로 적으세요."},{"id":"50","codes":["E_PARSE"],"contains":["파싱 실패: 차림 원소"],"category":"온전하지 않음","what":"대괄호 안에 값이 빠진 자리가 있습니다.","why":"","how":"쉼표가 하나 더 있는지 보세요."},{"id":"51","codes":["E_PARSE"],"contains":["파싱 실패: 넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요"],"category":"온전하지 않음","what":"넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요.","why":"","how":""}];
const firstLine=d=>d.message.split(/\r?\n/)[0];
function named(value){if(typeof value!=='string')return null;const m=/^Named\("([^"\n]+)"\)$/.exec(value);return m?m[1]:value.includes('(')||value.includes('{')?null:value;}
export function diagnosticExcerpt(d,context){
 const path=d?.source_path??d?.path,span=d?.source_span??d?.span;
 if(!context||typeof context.sourceText!=='string'||context.sourcePath!==path||!span||span.encoding&&span.encoding!=='utf-8-byte'||!Number.isSafeInteger(span.start)||!Number.isSafeInteger(span.end)||span.start<0||span.end<=span.start)return null;
 const bytes=new TextEncoder().encode(context.sourceText);if(span.end>bytes.length)return null;
 try{return new TextDecoder('utf-8',{fatal:true}).decode(bytes.slice(span.start,span.end));}catch{return null;}
}
export function diagnosticPrefix(d,context){
 if(!diagnosticExcerpt(d,context))return null;
 const span=d.source_span??d.span;
 try{const before=new TextDecoder('utf-8',{fatal:true}).decode(new TextEncoder().encode(context.sourceText).slice(0,span.start));return before.slice(before.lastIndexOf('\n')+1)||null;}catch{return null;}
}
// 중급에서 하는 실수의 안내. 엔진이 한 말과 그 줄을 보고 고칠 길을 적는다. 고칠 길이 하나로 정해지지 않으면 둘을 함께 적는다.
// 한 줄: [엔진의 말, (잡은 말, 그 줄, 원문)=>[알릴 것, 고칠 길] 또는 null]. 줄은 {앞, 뒤}로 나눈 틀린 자리이고, 원문은 없을 수 있다.
const 이름꼴='[^\\s:(){}\\[\\],.]+',글자=s=>s.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
const 붙=(말,있,없)=>'‘'+말+'’'+nameParticle(말,있,없);
const 씨는=(원문,이름,씨)=>typeof 원문==='string'&&new RegExp(`(?:^|[\\s{])${글자(이름)}:${씨}\\s*:=`,'u').test(원문);
const pointed=[
 [/resource=call_depth, actual=\d+, limit=(\d+)/,m=>[`셈씨나 움직씨를 부른 것이 ${m[1]}겹을 넘었습니다.`,'제 이름을 다시 부르는 글이면 멈추는 조건과 ‘마침.’이 있는지, 부를 때마다 멈추는 쪽으로 값이 바뀌는지 보세요. 바르게 적었는데도 많이 부른다면 되풀이로 바꾸세요.']],
 [/'([^']+)' 결과 자리를 채우지 않고/,m=>[`‘${m[1]}’의 답을 담지 않고 끝나는 길이 있습니다.`,`셈씨의 답은 셈씨와 같은 이름에 담습니다. 조건이 거짓일 때도 ‘${m[1]} <- …’가 있는지 보세요.`]],
 [/자기 결과 자리 이름을 지역 결속으로/,(m,줄)=>{const n=new RegExp(`^(${이름꼴})(?::${이름꼴})?\\s*:=`,'u').exec(줄?.뒤??'')?.[1];return [n?`${붙(n,'은','는')} 답을 담는 자리라 이미 있습니다.`:'셈씨와 같은 이름은 답을 담는 자리라 이미 있습니다.','‘:=’ 대신 ‘<-’를 쓰세요.'];}],
 [/E_MOVEMENT_NO_RESULT: 움직씨 `([^`]+)`/,m=>[`${붙(m[1],'은','는')} 답을 내지 않는 움직씨라 값처럼 쓸 수 없습니다.`,`부르는 줄을 따로 적으세요. 바뀐 값은 다음 줄에서 그 이름으로 보세요.`]],
 [/마침은 이름 있는 셈씨·움직씨 본문에서/,()=>['‘마침.’은 셈씨나 움직씨 안에서만 씁니다.','정의 안에 적었다면 머리에 ‘셈씨’나 ‘움직씨’가 빠졌는지 보세요. 예: ‘(줄:바른수) 칸수:바른수:셈씨 := { … }.’']],
 [/인자 수가 너무 많습니다/,()=>['받는 것보다 많은 값을 넣었습니다.','정의의 머리에 적은 받는자리의 수를 보고, 남는 값을 빼세요.']],
 [/^([^\s.]+?)[은는] 인자 (\d+)개를 받습니다/,m=>[`‘${m[1]}’에 넣을 값은 ${m[2]}개입니다.`,m[1]==='자르기'?'글과 자를 말을 함께 넣으세요. 예: ‘(줄, " ") 자르기’':'앞의 소괄호에 넣은 값의 수를 확인하세요.']],
 [/문장 종결(?: \(|$|: 일본어 표시 명령)/,(m,줄,원문)=>{
  if(!줄)return null;
  if(typeof 원문==='string'&&!원문.startsWith('#!日本語')&&(/^(?:なら|でなければ|について|に対して|かつ|または|の間|ごとに|[ぁ-ゖ]|表示)/u.test(줄.뒤)||/^文章/u.test(줄.뒤)||/(?:なら|でなければ|について|ごとに|の間)\s*$/u.test(줄.앞)))return ['일본어로 쓴 글의 첫 줄이 빠졌습니다.','글의 맨 첫 줄에 ‘#!日本語’를 적으세요.'];
  if(/(?:^|\))인동안\s*$/u.test(줄.앞)||/^인동안/u.test(줄.뒤))return ['‘인 동안’은 띄어 씁니다.','예: ‘(차례 < 4)인 동안 { … }.’'];
  const 쉼=숫자쉼표(줄);if(쉼)return 쉼;
  const 조건=/^\s*(\([^()]*\)\s*[^\s(){}]+?)이면\s*$/u.exec(줄.앞)?.[1];
  if(조건&&줄.뒤.startsWith('{'))return ['조건 전체를 소괄호로 감쌉니다.',`예: ‘(${조건})이면 { … }’`];
  const 보냄=/^\s*\(([^()]+)\)\s*$/u.exec(줄.앞)?.[1];
  if(보냄&&/^\(.*\)\s*~>/u.test(줄.뒤))return ['보내는 이 뒤에 ‘의’가 필요합니다.',`예: ‘(${보냄})의 ${줄.뒤.trim()}’`];
  return null;}],
 [/파싱 실패: \. \(/,(m,줄)=>줄?숫자쉼표(줄):null],
 [/정의되지 않은 이름입니다: ([^\s]+) \(`<-`와 `->`는/,(m,줄,원문)=>씨는(원문,m[1],'임자')?[`${붙(m[1],'은','는')} 임자입니다.`,`알림을 보낼 때는 ‘->’가 아니라 ‘~>’를 씁니다. 예: ‘(보내는이)의 (() 알림) ~> ${m[1]}.’`]:null],
 [/unknown receiver identity (.+)$/,(m,줄,원문)=>{const L=typeof 원문==='string'?[...원문.matchAll(new RegExp(`(?:^|\\n)\\s*(${이름꼴}):임자\\s*:=`,'gu'))].map(x=>`‘${x[1]}’`):[];return [`${붙(m[1],'이라는','라는')} 임자가 없습니다.`,L.length?`‘~>’ 뒤에 적은 이름을 확인하세요. 있는 임자: ${L.join(', ')}`:'‘~>’ 뒤에 적은 이름을 확인하세요.'];}],
 [/^async send outside owner context requires an explicit sender/,()=>['알림을 누가 보내는지 적지 않았습니다.','‘~>’ 앞에 보내는 이를 적으세요. 예: ‘(문)의 (() 문열림) ~> 종.’']],
 [/E_ORDINARY_CALLABLE_NO_MATCH: effective_set=(\S+) candidates=(.+)$/u,m=>{const 씨들=받는씨(m[2]);return [`‘${m[1]}’에 넣은 값을 받을 수 있는 정의가 없습니다.`,(씨들?`‘${m[1]}’에 넣을 수 있는 값: ${씨들.join(' 또는 ')}. `:'')+'넣은 값의 씨와 개수를 보세요. 묶음씨의 값이면 ‘값.칸’처럼 칸을 골라 넣으세요.'];}],
 [/두 값으로 어떤 셈을 할 수 있는지 정할 수 없습니다 \(왼쪽: (.+), 오른쪽: (.+)\)/u,(m,줄,원문,전체,자리글)=>{const r=안만든이름(원문,자리글,m[1],m[2]);if(!r)return null;
  return r.칸?[`${붙(r.이름,'은','는')} 알림에 실려 온 값입니다.`,`받은 알림의 이름을 앞에 붙이세요. 예: ‘${r.칸}’`]:[`이름을 찾지 못했습니다: ‘${r.이름}’.`,'철자가 맞는지, 이 이름을 만들었는지 확인하세요.'];}],
 [/정의되지 않은 변수: ([^\s(]+)/,(m,줄,원문)=>씨는(원문,m[1],'알림씨')?[`${붙(m[1],'은','는')} 알림씨입니다.`,`앞에 실을 값을 소괄호로 적으세요. 실을 값이 없으면 ‘(() ${m[1]})’`]:null],
 [/E_REACTION_OWNER/,()=>['‘받으면’이 붙은 움직씨는 임자 안에만 적습니다.','둘러싼 이름에 ‘임자’가 빠졌는지 보세요. 예: ‘종:임자 := { … }.’']],
 [/schema 성분 이름/,(m,줄)=>/:(?:셈씨|움직씨)/u.test(줄?.뒤??'')?['임자 안에는 알림을 받는 움직씨만 적습니다.','알림을 받는 일이면 ‘(받은:문열림) 울리기:움직씨 {문열림을 받으면} := { … }.’처럼 적으세요. 다른 셈씨와 움직씨는 임자 밖에 적으세요.']:null],
 [/E_CONDITION_SINGLE/,()=>['조건에는 참거짓을 내는 식을 하나만 적습니다.','하나만 맞아도 되면 ‘또는’, 둘 다 맞아야 하면 ‘그리고’로 이으세요.']],
 [/(?:수 종류의 정적 공급을 확정할 수 없습니다|이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다): (?:차림이나 짝맞춤에서 꺼낸 값의 씨를|연산의 유일한 수 서명)/,(m,줄,원문,전체,자리글)=>{
  const 식=원문식(전체)??자리글,쉼=/([^\s()\[\],+*\/%-]+)\[([^\[\],"]+),([^\[\],"]+)\]/u.exec(식??'');
  if(쉼&&쉼[1]!=='차림')return [`한 대괄호에 칸을 둘 적었습니다: ‘${쉼[0]}’.`,`차림 안의 차림이면 칸마다 대괄호를 씁니다. 예: ‘${쉼[1]}[${쉼[2].trim()}][${쉼[3].trim()}]’`];
  for(const x of blank(식??'').matchAll(/([^\s()\[\],+*\/%-]+)\[\s*(\d+)\s*\]/gu)){const 칸들=차림모양(원문,x[1]);
   if(칸들?.수&&Number(x[2])>=칸들.수)return [`‘${x[1]}[${x[2]}]’ 칸은 없습니다.`,칸들.수===1?`‘${x[1]}’에는 0번 칸만 있습니다.`:`‘${x[1]}’의 칸은 0번부터 ${칸들.수-1}번까지입니다.`];}
  if(!/꺼낸 값의 씨를/.test(m[0]))return null;
  const 꺼냄=/([^\s()\[\],+*\/%-]+)\[[^\[\]]+\]/u.exec(식??'');if(!꺼냄)return null;
  const 바꿈=`‘((${꺼냄[0]}) 바른수)’, 소수면 ‘((${꺼냄[0]}) 숫자로) 나눔수로’`,글=typeof 원문==='string'&&new RegExp(`(?:^|[\\s{])${글자(꺼냄[1])}(?::[^:=\\n]+)?\\s*(?::=|<-)[^\\n]*\\)\\s*자르기\\s*\\.`,'u').test(원문);
  if(글)return [`‘${꺼냄[0]}’로 꺼낸 값은 글이라 셈할 수 없습니다.`,`먼저 수로 바꾸세요: ${바꿈}`];
  if(typeof 원문==='string'&&new RegExp(`(?:^|[\\s{])${글자(꺼냄[1])}\\s*:=\\s*차림\\[\\s*-?\\d`,'u').test(원문))return null;
  return [`‘${꺼냄[0]}’의 씨를 알 수 없어 셈할 수 없습니다.`,`수라면 담는 이름에 씨를 적으세요. 예: ‘${꺼냄[1]}:(바른수)차림’, 단위가 있으면 ‘${꺼냄[1]}:(바른수@m)차림’. 글이라면 먼저 수로 바꾸세요: ${바꿈}`];}],
 [/선택 범위는 반열림 범위여야/,(m,줄,원문)=>{const 범=typeof 원문==='string'?/\[\s*(\d+)\s*\.\.=\s*(\d+)\s*\]/u.exec(blank(원문)):null;return ['차림의 칸을 고를 때는 ‘..=’를 쓰지 않습니다.',범?`‘..<’로 적으세요. 뒤의 수는 들어가지 않습니다. 예: ‘[${범[1]}..<${Number(범[2])+1}]’`:'‘..<’로 적으세요. 뒤의 수는 들어가지 않습니다. 예: ‘점수들[1..<3]’'];}],
 [/^정수 정수 문자열 형식이/,()=>['이 글은 바른수로 바꿀 수 없습니다.','숫자만 있어야 합니다. ‘1,200’의 쉼표나 ‘1200원’의 ‘원’은 빼세요. 소수라면 ‘(("1.5") 숫자로) 나눔수로’처럼 바꾸세요.']],
 [/^정수 정수 문자열이 비었습니다/,()=>['빈 글은 바른수로 바꿀 수 없습니다.','수로 바꿀 글에 숫자가 들어 있는지 보세요.']],
 [/길잡이말\(#\.\.\.\)은 더 이상/,(m,줄,원문)=>typeof 원문==='string'&&(원문.match(/^[ \t]*#!日本語/gmu)??[]).length>1?['‘#!日本語’를 두 번 적었습니다.','맨 첫 줄에 한 번만 남기세요.']:['‘#’으로 시작하는 줄은 쓰지 않습니다.','글에 남기는 쪽지는 ‘//’ 뒤에 적으세요. 돌릴 마디의 수는 ‘설정 { 마디수: 5. }.’처럼 적습니다.']],
 [/^(?:파싱 실패: )?E_FRONTDOOR_LEGACY_HEADER_FORBIDDEN/,()=>['‘#’으로 시작하는 줄은 쓰지 않습니다.','글에 남기는 쪽지는 ‘//’ 뒤에 적으세요. 돌릴 마디의 수는 ‘설정 { 마디수: 5. }.’처럼 적습니다.']],
 [/E_MULTILANG_HEADER_UNSUPPORTED/,()=>['첫 줄에 적은 말은 아직 쓸 수 없습니다.','일본어로 쓴 글이면 첫 줄에 ‘#!日本語’를 적고, 한국어로 쓴 글이면 첫 줄을 지우세요.']],
 [/E_MULTILANG_FULLWIDTH_SYNTAX: 全角の「(.+?)」を半角の「(.+?)」に/u,m=>[`‘${m[1]}’는 전각 글자라 여기서 쓸 수 없습니다.`,`반각 ‘${m[2]}’${/[036]$/u.test(m[2])?'으로':'로'} 바꾸세요.`]],
 [/^나눔수는 인자 2개/,()=>['‘나눔수’는 분자와 분모 둘을 받습니다. 예: ‘(1, 2) 나눔수’','수 하나를 바꿀 때는 ‘(값) 나눔수로’, 소수로 적은 글을 바꿀 때는 ‘((글) 숫자로) 나눔수로’라고 적으세요.']],
 [/E_MULTILANG_HEADER_NOT_FIRST/,()=>['‘#!日本語’는 글의 맨 앞에 한 번만 적습니다.','그 앞에 있는 빈칸이나 빈 줄, 다른 글을 지우세요.']],
 [/다축 선택 대상은 텐서여야/,()=>['한 대괄호에 칸을 둘 적었습니다.','차림 안의 차림이면 칸마다 대괄호를 씁니다. 예: ‘기온[1][0]’']],
 [/나눗셈의 답은 나누어떨어져도 나눔수입니다\. 바른수 자리에/,(m,줄,원문,전체,자리글)=>{const 식=원문식(전체)??자리글;return ['나눗셈의 답은 나눔수라서 바른수 자리에 바로 담을 수 없습니다.',`나누어떨어지지 않으면 담는 이름의 씨를 ‘나눔수’로 적고, 나누어떨어지면 ‘(6 / 2) 바른수로’처럼 적으세요.${식?` (원문: ${식})`:''}`];}],
 [/변환할 수 크기 또는 수의 씨가/,()=>['수로 바꿀 수 없는 값입니다.','글이라면 숫자만 들어 있는지 보고 ‘((글) 숫자로) 나눔수로’처럼 바꾸세요. ‘1/2’처럼 빗금이 든 글은 바꿀 수 없습니다.']],
 [/피연산자 형식이 맞지 않습니다: 차림 ([-+*\/%]) 차림/,()=>['차림끼리는 바로 셈할 수 없습니다.','수가 나올 때까지 칸을 고르세요. 예: ‘점수들[0]’, 차림 안의 차림이면 ‘기온[1][0]’']],
 [/E_CALL_TAIL_NO_SEED: (?:셈씨나 움직씨의 이름을 찾지 못했습니다: )?'([^']+)'/,m=>[`${붙(m[1],'이라는','라는')} 셈씨나 움직씨를 찾지 못했습니다.`,m[1]==='포함하면'?'‘((글, 찾을말) 포함하나)이면’처럼 적으세요.':'이름의 철자를 확인하세요.']],
 [/FATAL:FORMULA_SYNTAX/,()=>['수식을 읽을 수 없습니다.','곱하기는 ‘3*x’처럼 ‘*’를 꼭 적습니다. 괄호의 짝과 끝에 남은 기호도 보세요.']],
 [/^풀기는 수식값 인자가 필요합니다/,()=>['풀기에는 수식을 넣어야 합니다.','큰따옴표나 소괄호가 아니라 중괄호로 만듭니다. 예: ‘식 := 수식{3*x + 1}.’']],
 [/^풀기: 주입 키가 누락되었습니다: (.+?)(?: \(\d+:\d+\))?$/,m=>{const L=m[1].split(', ');return [`수식의 ${L.map(x=>`‘${x}’`).join(', ')}에 넣을 값이 없습니다.`,`예: ‘(${L.map((x,i)=>`${x}=${i+3}`).join(', ')})인 식 풀기’`];}],
 [/더하기의 (왼쪽|오른쪽)에는 ([^ ]+) 값이 필요한데 들어온 값은 ([^ ]+)입니다/,m=>[`더하기의 ${m[1]}에는 ‘${m[2]}’ 값이 필요한데 ‘${m[3]}’ 값이 들어왔습니다.`, '두 값의 씨를 맞추세요. 글과 수를 이어 쓰려면 수를 글로 바꾸세요. 예: ((3) 글로)']],
 [/^풀기: (?:주입 키가 여분입니다:|수식에 없는 이름에 값을 주었습니다\. 빼야 할 이름:) (.+?)(?: \(\d+:\d+\))?$/,m=>[`수식에 없는 이름에 값을 넣었습니다: ‘${m[1]}’.`,'수식에 적은 이름을 확인하세요.']],
 [/파싱 실패: \) \(/,(m,줄,원문)=>{
  if(!줄||!/^풀기/u.test(줄.뒤))return null;
  const 값=/\(([^()=]+=[^()]*)\)\s+(\S+)\s*$/u.exec(줄.앞);
  if(값)return ['넣을 값 뒤에 ‘인’이 필요합니다.',`예: ‘(${값[1]})인 ${값[2]} 풀기’`];
  const 적힘=/([^\s\d][^\s]*)\s*$/u.exec(줄.앞.replace(/^.*\(/u,''))?.[1],식=적힘??'식';
  const 속=typeof 원문==='string'?new RegExp(`(?:^|[\\s{])${글자(식)}\\s*:=\\s*수식\\{([^}]*)\\}`,'u').exec(원문)?.[1]:null,이름들=[...new Set(속?.match(/[A-Za-z_]\w*/gu)??['x'])].slice(0,3);
  return ['수식에 넣을 값이 없습니다.',`넣을 값을 앞에 적으세요. 예: ‘(${이름들.map((x,i)=>`${x}=${i+3}`).join(', ')})인 ${식} 풀기’`];}],
 [/넣을 값을 앞에, 셈씨 이름을 뒤에 적으세요/,(m,줄)=>{if(!줄||!/(?:^|[\s(=])수식$/u.test(줄.앞))return null;const 안=/^\(([^()]*)\)/u.exec(줄.뒤)?.[1];return ['수식은 중괄호로 적습니다.',`예: ‘수식{${안??'3*x + 1'}}’`];}],
 [/^공개하지 않은 이름입니다: ([^\s.]+)\.([^\s.]+)/,m=>['분포','선형','상수','적분','진자','시간'].includes(m[1])?[`‘${m[1]}’에 ${붙(m[2],'이라는','라는')} 이름이 없습니다.`,'이름의 철자를 확인하세요.']:[`‘${m[1]}’ 모듬이 ${붙(m[2],'을','를')} 드러내지 않았습니다.`,`이름이 맞는지 보고, 맞다면 그 모듬의 머리 파일 맨 위에 ‘(${m[2]}=${m[2]}) 드러냄.’을 적으세요. 이미 ‘드러냄’이 있으면 그 괄호에 더하세요.`]],
 [/이 모듬에서 정의되지 않은 호출 이름입니다: ([^\s.]+)/,m=>[`이 모듬에서 ${붙(m[1],'을','를')} 찾지 못했습니다.`,`다른 모듬에 있으면 앞에 모듬 이름을 붙이세요. 예: ‘계산.${m[1]}’. 이 모듬에 있으면 철자를 확인하세요.`]],
 [/시작은 같은 모듈의 인자 없는 움직씨/,()=>['작품머리의 ‘시작’에 적은 움직씨를 찾지 못했습니다.','‘정의=’ 뒤의 이름이 그 모듬에 있는 움직씨인지, 받는자리가 없는 움직씨인지 확인하세요.']],
 [/E_RD457_IMPORT_TARGET_UNKNOWN(?:: `쓰임`에 적은 모듬 `([^`]+)`)?/,m=>[m[1]?`‘쓰임’에 적은 모듬 ‘${m[1]}’을(를) 찾지 못했습니다.`:'‘쓰임’에 적은 모듬을 찾지 못했습니다.','작품머리의 ‘모듬’ 차림에 그 모듬이 있는지, 이름이 같은지 확인하세요.']],
 [/E_RD457_EXPORT_TARGET_PRIVATE_OR_UNKNOWN(?:: `드러냄`에 적은 `([^`]+)`)?/,m=>[m[1]?`‘드러냄’에 적은 이름 ‘${m[1]}’이(가) 이 모듬에 없습니다.`:'‘드러냄’에 적은 이름이 이 모듬에 없습니다.','‘=’ 뒤의 이름을 이 모듬에 만들었는지, 철자가 맞는지 확인하세요.']],
 [/project root 밖으로 해소되는/,()=>['작품머리에 적은 파일을 작품 폴더 안에서 찾지 못했습니다.','‘머리’와 ‘원문’에 적은 파일 이름을 확인하세요.']],
 [/`채비`의 이름 도입에는/,()=>['채비 안에서는 ‘:=’로 이름을 만듭니다.','예: ‘점수:바른수 := 0.’ 만든 뒤에 채비 밖에서 바꿀 때는 ‘<-’를 씁니다.']],
];
// 겹친 정의가 저마다 받는 씨. 이름 하나로 적힌 씨만 읽고, 모르면 null
function 받는씨(글){const 낱=글.split(/\|(?=[^|()]+\()/u).map(x=>[...x.matchAll(/:Named\("([^"]+)"\)/gu)].map(y=>y[1]).join(', '));return 낱.every(Boolean)&&!/:(?!Named\(")/u.test(글)?[...new Set(낱)]:null;}
// ‘미공급’인 쪽이 이름 하나이고 글 어디에도 만든 곳이 없을 때만 그 이름을 짚는다. 알림의 칸이면 ‘받은.칸’도 낸다
function 안만든이름(원문,식,왼,오른){
 if(typeof 원문!=='string'||typeof 식!=='string')return null;
 const 이름=오른==='미공급'?new RegExp('[-+*/%]\\s*('+NAME+')$','u').exec(식)?.[1]:왼==='미공급'?new RegExp('^('+NAME+')\\s*[-+*/%]','u').exec(식)?.[1]:null;if(!이름)return null;
 const 빈=blank(원문),낱='(?<![\\p{L}\\p{N}_.])'+글자(이름)+'(?![\\p{L}\\p{N}_])',알림=[...빈.matchAll(new RegExp('\\(([^()]*)\\)\\s*('+NAME+')\\s*:\\s*알림씨','gu'))],나머지=알림.reduce((t,x)=>t.replace(x[0],''),빈);
 if(new RegExp(낱+'\\s*(?::|\\|->|<-)|->\\s*'+낱+'|[(,]\\s*'+낱+'\\s*[,)]','u').test(나머지))return null;
 const 실림=알림.filter(x=>new RegExp(낱+'\\s*:','u').test(x[1]));if(!실림.length)return {이름,칸:null};
 const 받=[...빈.matchAll(new RegExp('\\(\\s*('+NAME+')\\s*:\\s*('+실림.map(x=>글자(x[2])).join('|')+')\\s*\\)','gu'))];return 받.length&&new Set(받.map(x=>x[1])).size===1?{이름,칸:받[0][1]+'.'+이름}:null;
}
// 한 번만 만들고 바꾸지 않은 차림의 칸 수와, 칸 안에 차림이 몇 겹 더 있는지. ‘ㄴ := ㄱ.’으로 옮겨 담은 것은 한 번 따라간다. 모르면 null
function 차림모양(원문,이름,옮김=true){
 if(typeof 원문!=='string')return null;
 const 빈=blank(원문),앞='(?<![\\p{L}\\p{N}_.])'+글자(이름),만듦=[...빈.matchAll(new RegExp(앞+'(?:\\s*:[^:=\\n{}]*)?\\s*:=\\s*','gu'))];
 if(만듦.length!==1||[...빈.matchAll(new RegExp(앞+'\\s*:','gu'))].length!==1||new RegExp(앞+'\\s*(?:<-|\\+<-)','u').test(빈)||new RegExp('->\\s*'+글자(이름)+'(?![\\p{L}\\p{N}_])','u').test(빈))return null;
 let i=만듦[0].index+만듦[0][0].length;const 뒤=빈.slice(i),따름=new RegExp('^('+NAME+')\\s*\\.','u').exec(뒤);
 if(따름)return 옮김?차림모양(원문,따름[1],false):null;
 const 시작=/^차림\s*\[/u.exec(뒤);if(!시작)return null;
 const 처음=i+=시작[0].length;let 깊이=1,수=1,끝쉼=true;
 for(;i<빈.length&&깊이>0;i++){const c=빈[i];if('[({'.includes(c))깊이++;else if('])}'.includes(c))깊이--;else if(c===','&&깊이===1){수++;끝쉼=true;continue;}if(깊이>0&&!/\s/u.test(c))끝쉼=false;}
 return 깊이?null:{수:끝쉼?수-1:수,겹:(/^(?:\s*차림\s*\[)+/u.exec(빈.slice(처음))?.[0].match(/\[/gu)??[]).length};
}
function 원문식(전체){const m=/원문=(".*")\)\s*$/su.exec(전체??'');if(!m)return null;try{const t=JSON.parse(m[1]).replace(/\s+/gu,' ').trim();return t.length>60?null:t;}catch{return null;}}
// 0,5와 1,000처럼 수 안에 적은 쉼표
function 숫자쉼표(줄){const a=/(?:^|[^\d.\p{L}_])(\d+)$/u.exec(줄.앞)?.[1],b=/^,(\d+)(?!\d|[.,]\d)/u.exec(줄.뒤)?.[1];if(!a||!b)return null;return ['수 안에는 쉼표를 쓰지 않습니다.',b.length===3&&a!=='0'?`큰 수는 ‘${a}${b}’처럼 붙여 적고, 소수는 ‘${a}.${b}’처럼 점으로 적으세요.`:`소수는 점으로 적습니다. 예: ‘${a}.${b}’`];}
function pointedWords(d,context){
 const L=d.message.split(/\r?\n/),자리=L.length===3?/^(\s*)\^+\s*$/u.exec(L[2]):null,글=자리?[...L[1]]:null;
 const 줄=자리?{앞:글.slice(0,자리[1].length).join(''),뒤:글.slice(자리[1].length).join('')}:null,원문=typeof context?.sourceText==='string'?context.sourceText:null;
 const 쪽=context?sourceSpot({source:context.file??context.sourceText,span:context.span??d.source_span??d.span})?.part:null,자리글=쪽&&쪽.trim().length<=60?쪽.replace(/\s+/gu,' ').trim():null;
 for(const [말,짓기] of pointed){const m=말.exec(L[0]);const r=m&&짓기(m,줄,원문,d.message,자리글);if(r)return Object.freeze({id:'중급',category:'',what:r[0],why:'',how:r[1],facts:Object.freeze([]),fragment:diagnosticExcerpt(d,context),prefix:diagnosticPrefix(d,context)});}
 return null;
}
// 중급에서 자주 하는 실수의 안내. 거부된 줄(본), 자리의 앞뒤(앞·뒤), 원문으로 가린다. 못 가리면 null을 내고 아래의 표를 그대로 쓴다.
// hint는 {source, span}이다. source는 틀린 글이 든 파일 하나의 글, span은 그 글에서의 자리다. 없으면 진단에 든 줄만 본다.
const NAME='[\\p{L}_][\\p{L}\\p{N}_]*',UNIT='(?:m\\/s\\^2|m\\/s|mol|min|rad|cm|mm|km|ms|kg|m|s|h|g|N|K)(?![\\p{L}\\p{N}_])',NUMBER='\\d+(?:\\.\\d+)?(?:@[A-Za-z]+(?:\\/s(?:\\^2)?)?)?';
// 앞말의 끝소리에 맞춰 조사를 고른다. 따옴표는 건너뛴다. 로마자는 끝소리를 모르니 둘째 것을 쓴다.
const josa=붙;
const seen=(pattern,text)=>new RegExp(pattern,'u').exec(text);
// 글과 풀이글의 속을 같은 길이의 빈칸으로 바꾼다.
const blank=text=>text.replace(/"(?:\\.|[^"\\])*"|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//gu,part=>part[0]==='"'?'"'+part.slice(1,-1).replace(/[^\n]/gu,char=>' '.repeat(char.length))+'"':part.replace(/[^\n]/gu,char=>' '.repeat(char.length)));
function sourceSpot(hint){
 const span=hint?.span,text=hint?.source;if(typeof text!=='string')return null;
 if(!span||!Number.isSafeInteger(span.start)||!Number.isSafeInteger(span.end)||span.start<0||span.end<span.start)return {text,start:null,end:null,part:null};
 const bytes=new TextEncoder().encode(text);if(span.end>bytes.length)return {text,start:null,end:null,part:null};
 const read=(a,b)=>new TextDecoder().decode(bytes.slice(a,b)),start=read(0,span.start).length,part=read(span.start,span.end);
 return {text,start,end:start+part.length,part};
}
const lineOf=(text,at)=>text.slice(0,at).split('\n').length;
// 짝맞춤을 만드는 소괄호마다 값들을 쉼표로 나눈다.
function pairLists(text){
 const clean=blank(text),lists=[];
 for(const found of clean.matchAll(/\)\s*짝맞춤/gu)){
  let depth=0,open=-1;const cuts=[];
  for(let i=found.index;i>=0;i--){const c=clean[i];if(')]}'.includes(c))depth++;else if('([{'.includes(c)){depth--;if(depth===0){open=i;break}}else if(c===','&&depth===1)cuts.unshift(i);}
  if(open<0)continue;
  const edges=[open,...cuts,found.index],items=edges.slice(1).map((end,i)=>text.slice(edges[i]+1,end).trim());
  if(items.some(item=>item))lists.push({at:open,items});
 }
 return lists;
}
// 맨 위와 채비에서 ‘:=’로 만든 이름. from부터 to까지는 보지 않는다.
function outerNames(clean,from,to){
 const names=[],setups=[],levels=[];let depth=0;
 for(const found of clean.matchAll(/(?<![\p{L}\p{N}_])채비\s*\{/gu)){let open=1,i=found.index+found[0].length;const begin=i;for(;i<clean.length&&open>0;i++){if(clean[i]==='{')open++;else if(clean[i]==='}')open--;}setups.push([begin,i]);}
 for(const c of clean){if('{(['.includes(c))depth++;else if('})]'.includes(c))depth--;for(let i=0;i<c.length;i++)levels.push(depth);}
 for(const found of clean.matchAll(new RegExp('(?<![\\p{L}\\p{N}_.])('+NAME+')(?:\\s*:[^:=\\n{}]*)?\\s*:=','gu'))){
  const at=found.index;if(at>=from&&at<to||/:\s*(?:셈씨|움직씨|묶음씨|고름씨|알림씨|임자)\s*:=$/u.test(found[0]))continue;
  if(levels[at]===0||levels[at]===1&&setups.some(([a,b])=>at>=a&&at<b))names.push(found[1]);
 }
 return [...new Set(names)];
}
function learnerParse(first,message,spot){
 const where=/\((\d+):(\d+)\)\r?\n([^\n]*)\r?\n\s*\^\s*$/u.exec(message);if(!where)return null;
 const letters=Array.from(where[3]),before=letters.slice(0,where[2]-1).join(''),after=letters.slice(where[2]-1).join('');let f;
 const ends=/^파싱 실패: 문장 종결/u.test(first),closes=/^파싱 실패: \) /u.test(first);
 if(ends||closes){
  if((f=seen('(?:^|[^\\p{L}\\p{N}_.])(\\d+(?:\\.\\d+)?)\\s*$',before))){const unit=seen('^'+UNIT,after);if(unit)return ['단위는 수 뒤에 ‘@’를 붙여 적습니다.','예: ‘'+f[1]+'@'+unit[0]+'’'];}
  if(/^(?:이나|거나)\s/u.test(after))return ['‘'+after.slice(0,2)+'’로는 조건을 잇지 못합니다.','둘 가운데 하나만 맞아도 되면 ‘또는’으로 이으세요.'];
  if(/^이고\s/u.test(after))return ['‘이고’로는 조건을 잇지 못합니다.','둘 다 맞아야 하면 ‘그리고’로 이으세요.'];
 }
 if(ends){
  if(/\)\s*이\s+될\s+$/u.test(before)&&/^때/u.test(after))return ['‘될때’는 붙여 씁니다.','예: ‘(조건)이 될때 { … }.’'];
  if(/\)\s*될\s*때\s*$/u.test(before)&&after[0]==='{')return ['조건 뒤에 ‘이’가 빠졌습니다.','예: ‘(조건)이 될때 { … }.’'];
  if(/에\s+따라서\s*$/u.test(before)&&after[0]==='{')return ['‘에 따라서’가 아니라 ‘에 따라’로 적습니다.','‘서’를 빼세요.'];
  if(/에\s+(?:대해서|관해서?)\s*$/u.test(before)&&after[0]==='{'||/^관해/u.test(after))return ['‘에 대해’로 적습니다.','예: ‘(값) 차림에 대해 { … }.’'];
  if(/^\s*\([^()]*\)\s*\S/u.test(before)&&(/에서\s*$/u.test(before)&&after[0]==='{'||/^에서\s*\{/u.test(after)))return ['하나씩 꺼내어 할 때는 ‘에서’가 아니라 ‘에 대해’로 적습니다.','예: ‘(값) 차림에 대해 { … }.’'];
  if(/^안\s+되면/u.test(after))return ['‘안되면’은 붙여 씁니다.','예: ‘(값) 이름 안되면 { … }.’'];
  if((f=/(?:^|[\s{])(먼저|내내|마치면)\s+$/u.exec(before))&&after[0]!=='(')return ['‘'+f[1]+'’ 뒤의 약속은 소괄호로 감쌉니다.','예: ‘'+f[1]+' (조건) 아니면 물림.’'];
  if((f=seen('('+NAME+')\\s*\\[[^\\[\\]]*\\]\\s*$',before))&&after.startsWith(':='))return ['칸의 값을 바꿀 때는 ‘:=’가 아니라 ‘<-’를 씁니다.','예: ‘'+f[0].trim()+' <- 값.’'];
 }
 if(closes){
  if((f=seen('\\(('+NUMBER+')\\s+$',before))){const word=seen('^('+NAME+')\\s*\\)',after);if(word)return ['수 ‘'+f[1]+'’ 뒤에 '+josa(word[1],'을','를')+' 바로 적어 읽지 못했습니다.',''+josa(word[1],'이','가')+' 셈씨면 수를 한 번 더 소괄호로 감싸세요: ‘(('+f[1]+') '+word[1]+')’. 받는 조사를 정한 셈씨면 수에 조사를 붙여도 됩니다.'];}
  if((f=/\((\d+(?:\.\d+)?)$/u.exec(before))){const word=seen('^(에서|부터|까지|으로|의|을|를|은|는|이|가|에|로|와|과)('+NAME+')\\s*\\)',after);if(word)return [josa(f[1]+word[1]+word[2],'을','를')+' 모두 붙여 적어 읽지 못했습니다.',''+josa(word[1],'이','가')+' 조사면 그 뒤를 띄우세요: ‘('+f[1]+word[1]+' '+word[2]+')’'];}
  if((f=seen('\\((\\([^()]*\\)\\s+'+NAME+')\\s+$',before))){const word=seen('^('+NAME+')\\s*\\)',after);if(word&&word[1]!=='풀기'){const near=seen(NAME+'$',f[1])[0];return ['‘'+near+'’ 뒤에 '+josa(word[1],'이','가')+' 이어져 읽지 못했습니다.','셈씨를 이어 부르는 것이면 먼저 부르는 것을 소괄호로 감싸세요: ‘(('+f[1]+') '+word[1]+')’. 한 이름을 띄어 쓴 것이면 붙이세요: ‘'+near+word[1]+'’'];}}
 }
 if(first.includes('넣을 값을 앞에')&&first.includes('((0 - 3) 절댓값)')&&after[0]==='('){
  if((f=/(?:^|[\s{])(먼저|내내|마치면)\s*$/u.exec(before)))return ['‘'+f[1]+' (…)’ 뒤에 지키지 못했을 때의 말이 빠졌습니다.','예: ‘'+f[1]+' (조건) 아니면 물림.’'];
  if((f=seen('('+NAME+')\\.('+NAME+')$',before)))return ['‘'+f[0]+'’ 바로 뒤에 ‘(’가 올 수 없습니다.','고름씨의 갈래를 고르는 것이면 ‘$’를 붙이세요: ‘'+f[1]+'.$'+f[2]+'(…)’. 셈씨를 부르는 것이면 값을 앞에 적으세요: ‘((값) '+f[0]+')’'];
  if((f=seen('(?:^|[^\\p{L}\\p{N}_.])('+NAME+')$',before))&&!/^(?:수식|글무늬|차림|모음)$/u.test(f[1]))return ['‘'+f[1]+'’ 바로 뒤에 ‘(’가 올 수 없습니다.','곱하려면 ‘'+f[1]+' * (…)’로 적으세요. '+josa(f[1],'이','가')+' 차림이면 ‘'+f[1]+'[1]’, 셈씨면 ‘((값) '+f[1]+')’로 적습니다.'+(/[(,]\s*$/u.test(before.slice(0,-f[1].length))?' 값에 이름을 붙이는 것이면 ‘'+f[1]+'=(…)’입니다.':'')];
 }
 if(/^파싱 실패: 고름씨 값 이름/u.test(first)&&(f=seen('\\$('+NAME+')\\(\\s*$',before))){
  const made=f[1]==='잘됨'?['값']:f[1]==='안됨'?['까닭']:spot&&seen('\\$'+f[1]+'\\(\\s*('+NAME+')\\s*:',blank(spot.text)),field=made?made[made.length-1]:'이름';
  return after[0]===')'?['‘$'+f[1]+'’에 넣을 값이 없습니다.','예: ‘$'+f[1]+'('+field+'=값)’']:['‘$'+f[1]+'’에 넣는 값에는 이름을 붙입니다.','예: ‘$'+f[1]+'('+field+'=값)’'];
 }
 if(/^파싱 실패: 고름씨 소유자/u.test(first)&&(f=seen('^\\$('+NAME+')',after))){
  const made=spot&&seen('('+NAME+')\\s*:\\s*고름씨\\s*:=\\s*\\{[^{}]*\\$'+f[1]+'(?![\\p{L}\\p{N}_])',blank(spot.text));
  return ['갈래 ‘$'+f[1]+'’ 앞에 고름씨 이름이 빠졌습니다.',/^(?:잘됨|안됨)$/u.test(f[1])?'맡긴 일의 답을 받는 것이면 ‘안되면 { … }’으로 받으세요.':made?'‘'+made[1]+'.$'+f[1]+'’로 적으세요.':'‘고름씨이름.$'+f[1]+'’처럼 적으세요.'];
 }
 if(/^파싱 실패: := \(/u.test(first)&&(f=/:\s*(셈씨|움직씨|묶음씨|고름씨|알림씨)\s*$/u.exec(before))){
  if(after[0]==='{')return ['‘'+f[1]+'’ 뒤에 ‘:=’가 빠졌습니다.','‘'+f[1]+' := { … }.’로 적으세요.'];
  if(after[0]==='.')return ['‘'+f[1]+'’ 뒤가 비었습니다.','‘'+f[1]+' := { }.’처럼 중괄호까지 적으세요.'];
 }
 if(/^파싱 실패: 표현식/u.test(first)){
  if(/(?:^|[\s{])(?:먼저|내내|마치면)\s*\(.*\)\s*아니면\s+[\p{L}_]+\s*$/u.test(before)&&/^\s*[.}]/u.test(after))return ['약속의 ‘아니면’ 뒤에는 ‘물림’을 적습니다.','예: ‘아니면 물림.’ 까닭을 붙이려면 ‘아니면 "까닭"으로 물림.’'];
  if(/<>\s*$/u.test(before)||/<$/u.test(before)&&after[0]==='>')return ['‘<>’는 쓰지 않습니다.','다른지 볼 때는 ‘!=’를 쓰세요.'];
 }
 if(first.includes('E_PACK_MIXED_SHAPE')&&seen('^'+NAME+'\\s*=(?!=)',after))return ['한 소괄호 안에 ‘:’와 ‘=’가 섞였습니다.','셈씨나 묶음씨에 값을 넣을 때는 모두 ‘이름=값’으로, 이름 없는 묶음을 만들 때는 모두 ‘이름:값’으로 적으세요.'];
 if(first.includes('E_CONDITION_SINGLE')){
  if((f=/^\(\s*("[^"]*")\s+(막?눌렸나)/u.exec(after)))return ['‘'+f[2]+'’에 넣는 글쇠 이름은 소괄호로 감쌉니다.','‘(('+f[1]+') '+f[2]+')’로 적으세요.'];
  const inside=blank(after).split(/\)\s*(?:이면|인\s+동안|이\s+될때)/u)[0];
  if((f=/\s(이나|거나)\s/u.exec(inside)))return ['‘'+f[1]+'’로는 조건을 잇지 못합니다.','둘 가운데 하나만 맞아도 되면 ‘또는’으로 이으세요.'];
  if(/\s이고\s/u.test(inside))return ['‘이고’로는 조건을 잇지 못합니다.','둘 다 맞아야 하면 ‘그리고’로 이으세요.'];
  if(spot)for(const pair of inside.matchAll(new RegExp('('+NAME+') +(?=('+NAME+'))','gu'))){const joined=pair[1]+pair[2];if(seen('(?<![\\p{L}\\p{N}_])'+joined+'(?![\\p{L}\\p{N}_])',blank(spot.text)))return [josa(pair[1]+' '+pair[2],'이','가')+' 띄어져 있어 이름으로 읽지 못했습니다.','‘'+joined+'’처럼 붙여 적으세요.'];}
 }
 return null;
}
function learnerWords(d,hint){
 const message=d.message,first=message.split(/\r?\n/u)[0],said=first.replace(/^(?:파싱 실패: )?(?:E_[A-Z0-9_]+: )?/u,''),spot=sourceSpot(hint);let f;
 // 웹 엔진은 자리를 따로 주지 않을 때가 있다. 그때는 진단에 적힌 원문을 찾는다.
 if(spot&&spot.part===null&&(f=/원문=(".*")\)\s*$/su.exec(message))){try{const part=JSON.parse(f[1]),at=spot.text.indexOf(part);if(part&&at>=0){spot.part=part;spot.start=at;spot.end=at+part.length;}}catch{}}
 if((f=/E_RUNTIME_TYPE_MISMATCH\]?:? (?:핀|필드)=(.+?)( 결과)? 기대=(\S+) 실제=([^\s.]+)(?:\. (.+?))?(?: 선언 `[^`]*`)?(?: \(\d+:\d+\))?$/u.exec(first))){
  const kind=word=>/^Named\("([^"]+)"\)$/u.exec(word)?.[1]??(/[(){}"]/u.test(word)?null:word),want=kind(f[3]),got=kind(f[4]);
  if(want&&got){
   const number=/^(?:바른수|나눔수|셈수|수)(?:@|$)/u,what=f[2]?'‘'+f[1]+'’의 답은 ‘'+want+'’로 정했는데 ‘'+got+'’ 값이 담겼습니다.':(f[1]==='차림 원소'?'이 차림':'‘'+f[1]+'’')+'에는 ‘'+want+'’ 값이 들어가야 하는데 ‘'+got+'’ 값이 들어왔습니다.';
   if(f[5])return [what,f[5].replace(/([^.!?])$/u,'$1.')];
   if(got==='글'&&number.test(want))return [what,'수를 적은 것이면 큰따옴표를 빼세요. 이름에 담긴 값을 넣으려면 따옴표 없이 그 이름을 적으세요.'];
   if(want==='글'&&number.test(got))return [what,'글로 넣으려면 큰따옴표로 감싸세요.'];
   return [what,f[2]?'머리에 적은 답의 씨나 담는 값을 고치세요.':'넣는 값이나 정해 둔 씨를 고치세요.'];
  }
 }
 if((f=/E_SEMSSI_WORLD_WRITE: .*?셈씨 `([^`]+)`/u.exec(first)))return ['셈씨 ‘'+f[1]+'’에서 세계의 값을 바꾸려고 했습니다.','셈씨는 답만 냅니다. 답만 필요하면 세계의 값을 바꾸는 줄이나 움직씨를 부르는 줄을 빼세요. 세계의 값을 꼭 바꿔야 하면 머리의 ‘셈씨’를 ‘움직씨’로 고치세요.'];
 if((f=/핀 '([^']+)'을 찾을 수 없습니다/u.exec(first))){
  const call=spot?.part&&/\)\s*([\p{L}_][\p{L}\p{N}_]*)\s*\)?\s*$/u.exec(spot.part),head=call&&seen('(?:^|[\\n.}])\\s*\\(([^()]*)\\)\\s*'+call[1]+'\\s*:',blank(spot.text)),names=head?[...head[1].matchAll(new RegExp('('+NAME+')\\s*:','gu'))].map(m=>m[1]):[];
  return ['부를 때 적은 이름 '+josa(f[1],'과','와')+' 같은 받는자리가 없습니다.',names.length?'‘'+call[1]+'’의 받는자리는 '+names.map(n=>'‘'+n+'’').join(', ')+'입니다. ‘'+f[1]+'=’를 그 이름으로 고치세요.':'정의의 머리에 적힌 받는자리 이름을 확인하고 똑같이 적으세요.'];
 }
 if((f=/단위 차원이 다릅니다: (\S+) vs (\S+)/u.exec(first))){
  if(f[1]!=='1'&&f[2]!=='1')return ['‘@'+f[1]+'’ 단위와 ‘@'+f[2]+'’ 단위는 서로 다른 것을 잽니다.','이 둘은 더하거나 빼거나 견줄 수 없습니다. 단위를 맞게 적었는지 보세요.'];
  const unit=f[1]==='1'?f[2]:f[1];return ['단위가 없는 수와 ‘@'+unit+'’ 단위가 붙은 값은 더하거나 빼거나 견줄 수 없습니다.',seen('^'+UNIT+'$',unit)?'단위가 없는 쪽에도 ‘2@'+unit+'’처럼 단위를 붙이세요.':'두 쪽의 단위를 같게 하세요.'];
 }
 if((f=/^(또는|그리고)의 피연산자는 참거짓이어야 합니다: (\S+)/u.exec(said)))return ['‘'+f[1]+'’의 양쪽에는 참인지 거짓인지 가릴 수 있는 식이 와야 하는데, 한쪽이 ‘'+f[2]+'’입니다.','양쪽 모두 무엇과 견주는지 적으세요. 예: ‘'+(f[1]==='또는'?'위치 == 0 또는 위치 == 5':'위치 >= 0 그리고 위치 <= 5')+'’'];
 if((f=/^채우기: 주입 키가 누락되었습니다: (.+)$/u.exec(said)))return ['글무늬의 ‘{'+f[1]+'}’ 자리에 넣을 값이 없습니다.','넣는 값의 이름을 글무늬 속 이름과 똑같이 적으세요.'];
 if(first.startsWith('E_ROOT_PROGRAM_ABORTED'))return ['약속을 지키지 못해 일이 물렸고, 받아 주는 곳이 없어 멈췄습니다.','넣는 값이 약속에 맞는지 보세요. 부르는 곳에 ‘(값) 이름 안되면 { … }.’처럼 그때 할 일을 적으면 멈추지 않습니다.'];
 if(d.code==='E_SELECTION_KEY_MISSING'||first.startsWith('E_SELECTION_KEY_MISSING')){
  f=spot?.part&&seen('^('+NAME+')\\s*\\[\\s*("[^"]*"|-?\\d+|'+NAME+')\\s*\\]$',spot.part);
  if(!f)return ['짝맞춤에 그 열쇠가 없습니다.','열쇠를 똑같이 적었는지 보세요. 없을 수도 있으면 ‘(짝맞춤, 열쇠) 찾기’를 쓰세요.'];
  const text=f[2][0]==='"',count=/^-?\d/u.test(f[2]);
  return [text||count?'짝맞춤 ‘'+f[1]+'’에 '+josa(f[2],'이라는','라는')+' 열쇠가 없습니다.':'짝맞춤 ‘'+f[1]+'’에 ‘'+f[2]+'’에 담긴 열쇠가 없습니다.',(count?'짝맞춤의 대괄호에는 몇째인지가 아니라 열쇠를 적습니다. ':'')+'없을 수도 있으면 ‘(('+f[1]+', '+f[2]+') 찾기)’를 쓰세요.'];
 }
 if((f=/^이 셈씨에서 바깥 실행값 '([^']+)'을 직접 읽을 수 없습니다/u.exec(said)))return ['셈씨 안에서는 맨 위에서 만든 '+josa(f[1],'을','를')+' 읽을 수 없습니다.','‘채비 { … }’에서 만들거나, 받는자리로 넘겨 받으세요.'];
 if((f=seen('^정의되지 않은 변수: ('+NAME+') \\((\\d+):(\\d+)\\)$',said))&&spot){
  const before=blank(spot.text).split('\n').slice(0,f[2]).join('\n'),head=[...before.matchAll(/:\s*셈씨\s*:=/gu)].pop();
  if(head&&!/\}\s*\./u.test(before.slice(head.index).split('\n').slice(0,-1).join('\n'))&&outerNames(blank(spot.text),0,0).includes(f[1]))return ['셈씨 안에서는 맨 위에서 만든 '+josa(f[1],'을','를')+' 읽을 수 없습니다.','‘채비 { … }’에서 만들거나, 받는자리로 넘겨 받으세요.'];
 }
 if(first.startsWith('E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED')&&spot?.part&&(f=seen('('+NAME+')(?:\\s*:[^:={}]+)?:\\s*셈씨\\s*:=',spot.part))){
  const body=blank(spot.part),used=outerNames(blank(spot.text),spot.start,spot.end).filter(name=>seen('(?:^|[^\\p{L}\\p{N}_.])'+name+'(?![\\p{L}\\p{N}_])',body)&&!seen('(?:^|[^\\p{L}\\p{N}_.])'+name+'\\s*:',body));
  if(used.length===1)return ['다른 셈씨에 넘겨 쓰는 셈씨 ‘'+f[1]+'’에서는 바깥의 '+josa(used[0],'을','를')+' 읽을 수 없습니다.',josa(used[0],'을','를')+' ‘'+f[1]+'’ 안에서 만들어 쓰세요. ‘채비’에 만든 것도 읽지 못합니다.'];
 }
 if(first.includes('두 값의 씨를 함께 쓸 수 없습니다')||first.includes('원문 입력 owner가 필요합니다')){
  const text=spot?.text;
  if(text){
   const clean=blank(text),act=spot.part&&seen('^\\([^()]*\\)\\s*('+NAME+')\\s*:\\s*움직씨\\s*:=',spot.part);
   if(act&&seen('(?:<-|:=)\\s*\\([^()]*\\)\\s*'+act[1]+'(?![\\p{L}\\p{N}_])',clean))return ['움직씨 '+josa(act[1],'은','는')+' 답을 내지 않아 이름에 담을 수 없습니다.','담지 말고 ‘(값) '+act[1]+'.’처럼 부르기만 하세요.'];
   const lists=pairLists(text),odd=lists.find(list=>list.items.length%2===1);
   if(odd)return [lineOf(text,odd.at)+'줄의 짝맞춤에 넣은 것이 '+odd.items.length+'개라 짝이 맞지 않습니다.','열쇠와 값을 번갈아 적었는지 보세요. 하나가 빠졌거나 더 있습니다.'];
   for(const made of clean.matchAll(new RegExp('('+NAME+'):\\s*\\(([^(),]+),\\s*(바른수|나눔수|셈수)\\)\\s*짝맞춤','gu'))){
    const list=lists.find(list=>list.at>made.index+made[0].length),wrong=list?.items.find((item,i)=>i%2===1&&/^"[^"]*"$/u.test(item));
    if(wrong)return [lineOf(text,list.at)+'줄을 보세요. ‘'+made[1]+'’의 값은 ‘'+made[3]+'’로 정했는데 '+josa(wrong,'은','는')+' 글입니다.','그 자리에 수를 적으세요.'];
   }
  }
  if(first.includes('owner가 필요합니다')){
   if(spot&&spot.start!==null){const 줄글=blank(spot.text).slice(blank(spot.text).lastIndexOf('\n',spot.start-1)+1,spot.end),칸=new RegExp('('+NAME+')((?:\\[[^\\[\\],]+\\])+)\\s*<-\\s*(-?[\\d.]+)$','u').exec(줄글),남은=칸?(차림모양(spot.text,칸[1])?.겹??0)+1-칸[2].match(/\[/gu).length:0;
    if(남은>0)return ['‘'+칸[1]+칸[2]+'’은 차림이라 수 하나를 담을 수 없습니다.','바꿀 칸까지 고르세요. 예: ‘'+칸[1]+칸[2]+'[0]'.repeat(남은)+' <- '+칸[3]+'.’'];}
   const part=/원문="((?:[^"\\]|\\.)*)"\)/u.exec(first)?.[1]?.replace(/\\"/gu,'"').replace(/\\n\s*/gu,' ');return ['여기에서 쓰는 수의 씨를 정할 수 없어 셈하지 못했습니다'+(part&&part.length<=40?': ‘'+part+'’':'')+'.','소수와 바른수가 섞였는지 보세요. 답을 처음 이름에 담는 곳에서 ‘이름 := (…) 나눔수로.’처럼 ‘나눔수로’를 붙여 보세요.'];}
 }
 if(first.includes('모듬에 선언되어 있지 않습니다'))return ['작품머리에 적지 않은 파일이 있습니다.','작품머리의 ‘모듬’ 차림에 빠진 모듬이 없는지, 파일 이름이 같은지 확인하세요.'];
 if(first.includes('원문이 입력 집합에 없습니다'))return ['작품머리에 적은 파일을 작품 폴더 안에서 찾지 못했습니다.','‘머리’와 ‘원문’에 적은 파일 이름을 확인하세요.'];
 if(said==='정수 값이 필요합니다'&&spot&&(f=seen('\\(\\s*("[^"]*")\\s*,\\s*('+NAME+')\\s*\\)\\s*찾기',spot.text)))return ['‘찾기’에는 짝맞춤을 먼저, 열쇠를 뒤에 적습니다.','‘('+f[2]+', '+f[1]+') 찾기’로 적으세요.'];
 if((f=seen('정의되지 않은 이름입니다: ('+NAME+')',first))){
  const name=f[1];
  if(/^(?:Arrow(?:Up|Down|Left|Right)|Space|Enter|Escape|Tab)$/u.test(name))return ['글쇠 이름은 글이라 큰따옴표로 감쌉니다.','예: ‘("'+name+'") 눌렸나’'];
  if(spot&&spot.start!==null&&spot.part===name){
   const clean=blank(spot.text),rest=clean.slice(spot.end),edge='(?:^|[^\\p{L}\\p{N}_.])';
   if((f=seen(edge+name+'(?:\\s*:[^:={}]+)?:\\s*(셈씨|움직씨)\\s*:=',clean))){
    const sort=seen('^\\s*,\\s*('+NAME+'|차림\\s*\\[[^\\[\\]]*\\])\\s*\\)\\s*정렬',rest);
    if(f[1]==='셈씨'&&sort)return ['‘정렬’에는 차림을 먼저, 셈씨를 뒤에 적습니다.','‘('+sort[1]+', '+name+') 정렬’로 적으세요.'];
    return [josa(name,'은','는')+' '+f[1]+'라서 이름만 적으면 값이 되지 않습니다.','넣을 값을 앞에 적어 부르세요. 예: ‘((값) '+name+')’'];
   }
   if(!seen(edge+name+'(?:\\s*:[^=\\n{}()]*)?\\s*:=',clean.slice(0,spot.start))&&!first.includes('<-')){
    let depth=0;
    for(let i=0;i<rest.length&&depth>=0;i++){
     if('{(['.includes(rest[i]))depth++;else if('})]'.includes(rest[i]))depth--;
     else if(depth===0&&seen('^[\\s.}]'+name+'(?:\\s*:[^=\\n{}()]*)?\\s*:=',rest.slice(i,i+name.length+60)))return [josa(name,'을','를')+' 만드는 줄이 이 줄보다 아래에 있습니다.','쓰기 전에 만들도록 그 줄을 위로 옮기세요.'];
    }
   }
  }
 }
 return d.code.startsWith('E_')||/^파싱 실패: /u.test(first)?learnerParse(first,message,spot):null;
}
export function diagnosticWordsKo(d,context){
 const result=wordsForDisplay(d,context);
 return result?Object.freeze({...result,what:adjustNameParticles(result.what),why:adjustNameParticles(result.why),how:adjustNameParticles(result.how)}):null;
}
function wordsForDisplay(d,context){
 const unitAdvice=typeof d?.message==='string'&&d.message.match(/(단위 뒤 연산자는 양쪽을 띄우세요|단위가 있는 값은 아직 거듭제곱할 수 없습니다)[.] ([^\n]+)/u);
 if(unitAdvice)return Object.freeze({id:'단위',category:'',what:unitAdvice[1]+'.',why:'',how:unitAdvice[2],facts:Object.freeze([]),fragment:diagnosticExcerpt(d,context),prefix:diagnosticPrefix(d,context)});
 if(!d||typeof d.code!=='string'||typeof d.message!=='string')return null;
 let own=null;try{own=learnerWords(d,typeof context?.sourceText==='string'?{source:context.file??context.sourceText,span:context.span??d.source_span??d.span}:null);}catch{}
 if(own)return Object.freeze({id:'중급',category:'',what:own[0],why:'',how:own[1],facts:Object.freeze([]),fragment:diagnosticExcerpt(d,context),prefix:diagnosticPrefix(d,context)});
 const near=pointedWords(d,context);if(near)return near;
 const row=words.find(r=>(r.codes.includes(d.code)||(r.id==='19'&&d.code==='E_PARSE'&&d.message.startsWith('E_TYPE_MISMATCH:')))&&r.contains.every(s=>d.message.includes(s)));if(!row)return null;
 let {what,why,how}=row;const facts=[],m=firstLine(d);let expected=named(d.expected),actual=named(d.actual),pin=typeof d.offending_field==='string'?d.offending_field:null;
 const capture=re=>re.exec(m)?.[1]??null;
 const fragment=diagnosticExcerpt(d,context);
 if(row.id==='17'){expected??=capture(/기대=Named\("([^"]+)"\)/);actual??=capture(/실제=Named\("([^"]+)"\)/);pin??=capture(/핀=([^\s]+)/);}
 if(row.id==='30'){const pair=/\(기대: ([^,]+), 실제: ([^)]+)\)/.exec(m);expected??=pair?.[1]??null;actual??=pair?.[2]??null;const name=capture(/'([^']+)'의 재결속/);if(name)facts.push(['이름',name]);}
 if(row.id==='34'){expected='수';actual=capture(/차림 위치는 수여야 합니다: ([^\s]+)/);pin='자리 번호';}
 {const said=/^(-?\d+번 칸은 없습니다\.) (차림에 값이 .+?\.)(?: \(FATAL:CHARIM_INDEX_OUT_OF_RANGE|$)/.exec(m);if(said){what=said[1];how=said[2];}}
 if(expected&&actual&&['17','30','34'].includes(row.id))what=`기대한 씨는 ‘${expected}’이고 들어온 씨는 ‘${actual}’입니다.`;
 if(row.id==='37')pin??=capture(/알 수 없는 풀기 고정 핀: ([^\s]+)/);
 if(pin)facts.push(['받는자리',pin]);
 if(row.id==='09'){const value=capture(/피연산자 형식이 맞지 않습니다: (.+?)(?: \(|$)/);if(value)facts.push(['들어온 씨',value]);}
 if(row.id==='07'){const name=capture(/정의되지 않은 이름입니다: ([^\s]+)/);if(name)what=`이름을 찾지 못했습니다: ‘${name}’.`;const hint=capture(/정의되지 않은 이름입니다: [^\s]+ \((?!\d+:\d+\))([^\n]+?)\)(?: \(\d+:\d+\))?(?:\n|$)/);if(hint)how=hint.replace(/`([^`]+)`/g,'‘$1’')+(/[.!?]$/.test(hint)?'':'.');}
 if(['15','21','22'].includes(row.id)){const p=pin??capture(row.id==='15'?/필수 인자 '([^']+)'/:/핀 '([^']+)'/);if(p&&!pin)facts.push(['받는자리',p]);if(p&&row.id==='21')what=`받는자리 ‘${p}’를 찾지 못했습니다.`;if(p&&row.id==='22')what=`받는자리 ‘${p}’에 값이 두 번 있습니다.`;}
 if(row.id==='16'){const value=capture(/조사 '([^']+)'/);if(value)facts.push(['확인할 조사',value]);}
 if(row.id==='25'){const name=capture(/`([^`]+)` 갈래가 선언되지/);if(name)what=`선언에 없는 갈래입니다: ‘${name}’.`;}
 if(row.id==='31'){const value=capture(/단위 '([^']+)'/);if(value)facts.push(['확인할 단위',value]);}
 if(row.id==='05'&&fragment&&!fragment.includes('\n'))what=`또니랑에서 쓰지 않는 기호입니다: ‘${fragment}’.`;
 if(row.id==='05'){const hint=capture(/(`[^`]+`[을를] `[^`]+`(?:으)?로 바꿔 주세요)/);if(hint)how=hint.replace(/`([^`]+)`/g,'‘$1’')+'.';}
 if(row.id==='03'){const hint=capture(/문장 종결: (.*`[^`]+`를 쓰세요)/);if(hint){what='이 말은 값을 보이는 문장으로 읽히지 않습니다.';how=hint.replace(/`([^`]+)`/g,'‘$1’')+'.';}}
 if(row.id==='51'){const e=capture(/예: `(.+?)`/),list=/^\(\((.+)\) 차림\)$/.exec(e??'');if(list){what='차림은 대괄호로 만듭니다.';how=`예: ‘차림[${list[1]}]’`;}else how=(e?`예: ‘${e}’`:'')+(e?.includes('절댓값')?' 차림의 칸을 고르려면 ‘점수들[1]’처럼 대괄호를 쓰세요.':'');}
 if(row.id==='14'){const value=capture(/resource=runtime_builtin:([^,;\s]+)/);if(value)facts.push(['확인할 호출',value]);}
 if(row.id==='19'){const value=capture(/선언씨 ([^,\s)]+)/);if(value)facts.push(['확인할 씨',value]);}
 if(row.id==='33'){const value=capture(/위치 ([^\s]+)가 범위 밖/);if(value)what=`차림 범위를 벗어난 자리 번호입니다: ‘${value}’.`;}
 return Object.freeze({id:row.id,category:row.category,what,why,how,facts:Object.freeze(facts),fragment,prefix:diagnosticPrefix(d,context)});
}
export function diagnosticWordsText(d,context){const w=diagnosticWordsKo(d,context);if(!w)return null;return [w.category?`${w.category} · ${w.what}`:w.what,w.why?`이유 · ${w.why}`:null,...w.facts.map(([k,v])=>`${k} · ${v}`),w.how?`고침 제안 · ${w.how}`:null,w.prefix?`앞 원문\n${w.prefix}`:null,w.fragment?`이 자리\n${w.fragment}\n^`:null].filter(Boolean).join('\n');}
function errorDiagnostic(value){if(typeof value!=='string')return null;try{return JSON.parse(value);}catch{const code=['E_MODEL_FRONTDOOR','E_WORK_COST_REGISTRY_MISSING_CANDIDATE'].find(c=>value.startsWith(c+':'));return code?{code,message:value}:null;}}
export function diagnosticWordsErrorText(value,context){if(value==='FATAL:CHARIM_INDEX_OUT_OF_RANGE'){const r=words.find(r=>r.id==='38');return `${r.what}\n고침 제안 · ${r.how}\n진단 번호 · ${value}`;}const d=errorDiagnostic(value),text=diagnosticWordsText(d,context);return text?`${text}\n진단 번호 · ${d.code}`:null;}
export function diagnosticRecoveryText(value){const w=diagnosticWordsKo(errorDiagnostic(value));return w?.id==='37'?'':'원문을 고친 뒤 다시 실행하세요.';}
