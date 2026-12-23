import {createRuntimeBridgeV1} from '../../ui/runtime/runtime_bridge.js';
import {createAuthoredCompositionHost,renderAuthoredBogae} from '../../ui/workbench/authored_bogae_renderer.js';
import {createAuthoredSourceStorage} from '../../ui/workbench/persistence/authored_source_save.js';
import {nativeSourceAvailable,sourceStorageErrorMessage} from '../../ui/runtime/native_source_transport.js';

const $=id=>document.getElementById(id),bridge=createRuntimeBridgeV1(),storage=createAuthoredSourceStorage(bridge);
$('teacher-guide').hidden=new URLSearchParams(window.location.search).get('view')==='student';
const canvas=$('canvas'),ctx=canvas.getContext('2d'),host=createAuthoredCompositionHost(paint);
const key='ddn.course.revenue.source-locators.r1';
let artifact='',savedArtifact='',locator='',report=null,epoch=0,busy=false,disposed=false,records=[];
try{const parsed=JSON.parse(localStorage.getItem(key)??'[]');records=Array.isArray(parsed)?parsed.filter(row=>typeof row?.locator==='string'&&typeof row?.label==='string'):[];}catch{}
function update(){
  $('run').disabled=busy||!artifact;$('save').disabled=busy||!artifact||!report;
  $('open').disabled=busy||!$('saved').value;$('saved').disabled=busy;
}
function showRecords(){
  const prior=$('saved').value,last=new Map();
  records.forEach((row,index)=>{let id;try{id=JSON.parse(row.locator).native_source_project_id;}catch{}last.set(id??index,index);});
  $('saved').replaceChildren(new Option('작품 선택',''));
  for(const index of last.values())$('saved').append(new Option('마지막 '+records[index].label,String(index)));
  if([...$('saved').options].some(option=>option.value===prior))$('saved').value=prior;
  update();
}
function clear(){report=null;host.reset();ctx.clearRect(0,0,canvas.width,canvas.height);delete $('stage').dataset.stateHash;delete canvas.dataset.renderer;$('toolbar').replaceChildren();$('list').replaceChildren();document.querySelectorAll('#stage .authored-side-dock,#stage [data-authored-side-edge]').forEach(node=>node.remove());$('range').hidden=true;}
function sampleTable(){
  const source=report.public_observation_table_projection;
  const table=source.tables[0],labels=['실험','가격','판매수량','매출','개당비용','고정비용','총비용','이익','가격효과','수량효과','매출변화','분해잔차','탄력분자','탄력분모','구간판정','탄력성비율','검토범위안'];
  if(source.tables.length!==1||JSON.stringify(table.columns.map(column=>column.label))!==JSON.stringify(labels)||table.rows.length!==2||table.rows.some(row=>row.cells.length!==17||row.cells.some(cell=>cell.status!=='present')))throw new Error('이 수업의 가격·매출·이익 열 계약과 결과가 다릅니다.');
  if(table.rows.some(row=>row.cells[16].value_canon!=='참'))throw new Error('비교가격은0~5 정수, 비교개당비용은0·1·2로 복원하세요.');
  const chosen=table.rows;
  if(chosen[0].cells[0].value_text!=='A'||chosen[1].cells[0].value_text!=='B')throw new Error('A/B 순서가 다릅니다.');
  const node=(tag,text)=>{const element=document.createElement(tag);element.textContent=text??'';return element;};
  for(const panel of $('stage').querySelectorAll('.authored-side-table')){
    const grid=node('table'),caption=node('caption','A/B · 모형 가격·수량·금액');grid.append(caption);
    const head=node('thead'),header=node('tr');['실험','가격','판매수','매출','이익'].forEach(label=>header.append(node('th',label)));head.append(header);grid.append(head);
    const body=node('tbody');for(const row of chosen){const line=node('tr');[0,1,2,3,7].forEach(index=>line.append(node('td',row.cells[index].value_text)));body.append(line);}grid.append(body);
    const selected=node('dl');selected.className='selected-values';
    for(const [label,index] of [['B 개당비용',4],['B 고정비용',5],['B 총비용',6],['가격 효과',8],['수량 효과',9],['매출 변화',10],['분해 잔차',11],['중간점 탄력성 |ε|',15],['구간 판정',14]])selected.append(node('dt',label),node('dd',chosen[1].cells[index].value_text));
    panel.replaceChildren(grid,selected);
  }
}
function paint(){if(!report||disposed)return;host.render({projectId:JSON.parse(artifact).authored_identity.logical_dependency_id,wasmState:report,list:$('list'),stage:$('stage'),toolbar:$('toolbar'),canvas});sampleTable();ctx.clearRect(0,0,canvas.width,canvas.height);const rendered=renderAuthoredBogae(ctx,canvas.width,canvas.height,report,{hidden:host.hidden,camera:host.camera,selectedRelationIds:host.selectedRelationIds});canvas.dataset.renderer=rendered?.data_source??'';$('stage').dataset.stateHash=report.state_hash;}
function fail(error){clear();$('status').textContent='계산·보관을 완료하지 못함';$('error').textContent=sourceStorageErrorMessage(error);$('diagnostic').hidden=false;}
function start(){const ticket=++epoch;busy=true;$('diagnostic').hidden=true;update();return()=>{if(disposed||ticket!==epoch)throw new Error('편집 전의 오래된 응답은 적용하지 않습니다.');};}
async function sync(unchanged){const current=JSON.parse(artifact),file=current.source_snapshot.files.find(row=>row.path==='main.ddn');if(file.text===$('source').value)return;const snapshot=structuredClone(current.source_snapshot);snapshot.files.find(row=>row.path==='main.ddn').text=$('source').value;const changed=await bridge.authoredProjectOperation({operation:'update',text:JSON.stringify({original_json:artifact,source_snapshot:snapshot})});unchanged();artifact=changed;}
$('source').addEventListener('input',()=>{epoch++;busy=false;clear();$('status').textContent='아직 계산하지 않음';$('save-status').textContent='수정 원문은 아직 보관하지 않음';update();});
$('saved').addEventListener('change',update);
$('run').addEventListener('click',async()=>{
  if(busy||!artifact)return;const unchanged=start();clear();$('status').textContent='계산 중';
  try{await sync(unchanged);unchanged();const current=artifact;
    const project=JSON.parse(await bridge.authoredProjectOperation({operation:'source_project',text:current}));unchanged();
    const prepared=await bridge.prepareProjectLink(project,'',true,false);unchanged();
    const result=await bridge.runSummaryWithSourceProfile({sourceText:prepared.linked_execution_source,sourcePath:prepared.target_path,requestedTicks:1,sourceProfileIdentity:'v1-core-v25',authoredArtifactText:current});unchanged();
    if(result.public_observation_table_projection?.run?.status!=='completed'||result.bogae_projection?.status!=='ready')throw new Error('완료된 계산과 원문 그림을 받지 못했습니다.');
    report=result;paint();$('range').hidden=true;$('status').textContent='현재 원문 계산 완료';
  }catch(error){try{unchanged();fail(error);}catch{}}
  finally{try{unchanged();busy=false;update();}catch{}}
});
$('save').addEventListener('click',async()=>{
  if(busy||!report)return;const unchanged=start(),current=artifact;
  try{if(!await nativeSourceAvailable())throw new Error('Native 작업대에서 원문을 보관하세요. 브라우저 저장으로 바꾸지 않았습니다.');unchanged();
    const saved=await storage.save(current,unchanged,{previousArtifactText:savedArtifact,retainedLocator:locator});unchanged();
    if(!saved?.locator)throw new Error('Native 원문 보관 완료 응답이 없습니다.');
    locator=saved.locator;savedArtifact=current;const record={label:'보관 '+new Date().toLocaleString('ko-KR'),locator};
    records.push(record);try{localStorage.setItem(key,JSON.stringify(records));}catch{throw new Error('Native에는 보관했지만 이 주소의 보관 목록을 기록하지 못했습니다.');}
    showRecords();$('saved').value=String(records.length-1);$('save-status').textContent='원문 보관 완료 · Native 확인';
  }catch(error){try{unchanged();$('save-status').textContent='보관 완료를 확인하지 못함';$('error').textContent=sourceStorageErrorMessage(error);$('diagnostic').hidden=false;}catch{}}
  finally{try{unchanged();busy=false;update();}catch{}}
});
$('open').addEventListener('click',async()=>{
  const record=records[Number($('saved').value)];if(busy||!record)return;const unchanged=start();clear();$('status').textContent='보관 원문을 여는 중';
  try{const selected=JSON.parse(record.locator);if(typeof selected.native_source_project_id!=='string')throw new Error('Native 원문 보관 위치가 아닙니다.');
    const opened=await storage.reopen(selected.native_source_project_id,unchanged,selected);unchanged();
    artifact=opened;savedArtifact=opened;locator=JSON.stringify(selected);const source=JSON.parse(opened).source_snapshot.files.find(row=>row.path==='main.ddn');if(!source)throw new Error('main.ddn이 없습니다.');
    $('source').value=source.text;$('status').textContent='원문만 열림 · 계산 필요';$('save-status').textContent='Native 원문 확인 · 과거 결과 없음';
  }catch(error){try{unchanged();fail(error);}catch{}}
  finally{try{unchanged();busy=false;update();}catch{}}
});
const canvasRegion=document.querySelector('.canvas-wrap');canvasRegion.tabIndex=0;canvasRegion.setAttribute('role','region');canvasRegion.setAttribute('aria-label','판매와 매출 그림');
const observer=new ResizeObserver(entries=>{for(const {contentRect} of entries){if(contentRect.width<80)continue;const width=Math.max(600,Math.floor(contentRect.width)),height=Math.round(width*19/21);if(canvas.width!==width||canvas.height!==height){canvas.width=width;canvas.height=height;paint();}}});observer.observe(canvasRegion);
try{const response=await fetch('매출.작품.json');if(!response.ok)throw new Error('작품 원문을 열지 못했습니다.');artifact=await response.text();$('source').value=JSON.parse(artifact).source_snapshot.files.find(row=>row.path==='main.ddn').text;$('status').textContent='아직 계산하지 않음';showRecords();}catch(error){fail(error);}
window.addEventListener('pagehide',()=>{disposed=true;epoch++;host.reset();observer.disconnect();});
