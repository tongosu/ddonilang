import {FIRST_STEPS_PROJECTS} from '../../ui/workbench/first_steps_catalog.js';

export const LESSONS=Object.freeze([
  {id:'motion',project:'v3_uniform_motion_notebook',title:'속도가 달라지면 언제 도착할까?',doc:'../../first_steps_v3/uniform_motion/index.html',teacher:'../../first_steps_v3/uniform_motion/교사용.md',question:'처음 위치1m에서 초당3/2m씩 이동하면 7m에 언제 도착할까?',assumptions:'한 방향의 위치를 다룬다. 속도는 일정하고 시간은0초 이상이다. 충돌·마찰·가속도는 계산하지 않는다.',units:'시각 s · 위치 m · 속도 m/s',source:'속력:나눔수 := 3 / 2.',change:'속력:나눔수 := 2.',head:['시각 (s)','A 위치 (m)','B 위치 (m)'],rows:[['0','1','1'],['2','4','5'],['4','7','9']],target:'목표7m: A는4초, B는3초.',task:'속력 한 줄만 고치고 처음 위치·목표·표본 시각은 유지한다. 계산 전에 B의 위치와 도달 시간을 예상한다.',model:'등속운동'},
  {id:'water',project:'v3_water_tank_notebook',title:'유량이 달라지면 언제 채워질까?',doc:'../../first_steps_v3/uniform_motion/water_tank/index.html',teacher:'../../first_steps_v3/uniform_motion/water_tank/교사용.md',question:'처음2L에서 분당3L가 들어오면 8L에 언제 도달할까?',assumptions:'유입은 일정하고 누수·유출·넘침은 없다. 용량 제한이나 실제 탱크 높이는 계산하지 않는다.',units:'제품 결과: 시각 s · 부피 m³ · 유량 m³/s. 1m³=1000L. 표본 입력은 분, 결과는 초다.',source:'유입:나눔수 := 1 / 20000.',change:'유입:나눔수 := 3 / 20000.',head:['시각 (s)','A 양 (m³)','B 양 (m³)'],rows:[['0','1/500','1/500'],['60','1/200','11/1000'],['120','1/125','1/50']],target:'목표8L=1/125m³: A는120초, B는40초.',task:'유입 한 줄만 고친다. B의 유량은9L/분이다. 60초의 양11L와 목표 도달 시간40초가 모순되지 않는 이유를 설명한다.',model:'물탱크'}
]);

const make=(tag,text)=>{const node=document.createElement(tag);node.textContent=text;return node;};
function link(parent,text,href){const a=make('a',text);a.href=href;a.target='_blank';a.rel='noopener';parent.append(a);}
function render(){
  const id=new URLSearchParams(location.hash.slice(1)).get('lesson');
  const lesson=LESSONS.find(row=>row.id===id)??LESSONS[0];
  const catalog=FIRST_STEPS_PROJECTS.find(row=>row.id===lesson.project);
  const steps=document.getElementById('steps');steps.replaceChildren();
  for(const row of LESSONS){const a=make('a',row.title);a.href='#lesson='+row.id;if(row.id===lesson.id)a.setAttribute('aria-current','step');steps.append(a);}
  const box=document.getElementById('lesson');box.replaceChildren(make('h2',lesson.title),make('p',lesson.question),make('p',lesson.assumptions),make('p',lesson.units));
  const actions=make('p','');actions.className='actions';link(actions,'수업 읽기',lesson.doc);link(actions,'교사용 해설',lesson.teacher);if(catalog)link(actions,'셈그림 작업대 열기','../../ui/workbench/index.html');box.append(actions);
  box.append(make('p',catalog?`작업대의 첫걸음 목록에서 ‘${catalog.title}’을 골라 내 버전으로 복제한다. 탐구 노트의 모형을 ‘${lesson.model}’으로 선택한 뒤 계산한다.`:'이 실행 사본에는 작품 목록 연결이 없습니다. 교재만 읽을 수 있습니다.'));
  box.append(make('h3','한 줄 바꾸기'),make('pre',lesson.source+'\n↓\n'+lesson.change),make('p',lesson.task),make('h3','예측과 대조할 값'));
  const table=document.createElement('table'),caption=make('caption','수업의 예상값 — 현재 실행 결과가 아닙니다.');table.append(caption);
  const header=document.createElement('thead'),tr=document.createElement('tr');for(const name of lesson.head){const th=make('th',name);th.scope='col';tr.append(th);}header.append(tr);table.append(header);
  const body=document.createElement('tbody');for(const row of lesson.rows){const tr=document.createElement('tr');for(const value of row)tr.append(make('td',value));body.append(tr);}table.append(body);box.append(table,make('p',lesson.target));
  document.getElementById('status').textContent='수업 '+(LESSONS.indexOf(lesson)+1)+' / '+LESSONS.length+' · 선택만 기억하며 학습 완료를 기록하지 않습니다.';
}
if(typeof document!=='undefined'){window.addEventListener('hashchange',render);render();}
