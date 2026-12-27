import {createRuntimeBridgeV1} from '../../ui/runtime/runtime_bridge.js';
import {createAuthoredCompositionHost,renderAuthoredBogae} from '../../ui/workbench/authored_bogae_renderer.js';

const byId=id=>document.getElementById(id),bridge=createRuntimeBridgeV1();
const canvas=byId('lab-canvas'),context=canvas.getContext('2d');
const stage=byId('lab-stage'),status=byId('lab-status'),run=byId('lab-run'),choice=byId('b-cell');
let artifact='',b='1',report=null,epoch=0,busy=false,disposed=false;
const host=createAuthoredCompositionHost(paint);
function clear(){report=null;host.reset();context.clearRect(0,0,canvas.width,canvas.height);delete canvas.dataset.renderer;delete stage.dataset.stateHash;}
function paint(){
  if(!report||disposed)return;
  const source=JSON.parse(artifact);
  host.render({projectId:source.authored_identity.logical_dependency_id,wasmState:report,
    list:byId('lab-list'),stage,toolbar:byId('lab-toolbar'),canvas});
  context.clearRect(0,0,canvas.width,canvas.height);
  const rendered=renderAuthoredBogae(context,canvas.width,canvas.height,report,
    {hidden:host.hidden,camera:host.camera,selectedRelationIds:host.selectedRelationIds});
  canvas.dataset.renderer=rendered?.data_source??'';stage.dataset.stateHash=report.state_hash;
}
const observer=new ResizeObserver(entries=>{
  for(const {contentRect} of entries){
    if(contentRect.width<72)continue;
    const size=Math.floor(contentRect.width);
    if(canvas.width!==size||canvas.height!==size){canvas.width=size;canvas.height=size;paint();}
  }
});
observer.observe(document.querySelector('.lab-canvas-scroll'));
choice.addEventListener('change',async()=>{
  const next=choice.value,ticket=++epoch;busy=true;run.disabled=true;choice.disabled=true;clear();status.textContent='원문 수정 중';
  try{
    const source_snapshot=structuredClone(JSON.parse(artifact).source_snapshot);
    const main=source_snapshot.files.find(file=>file.path==='main.ddn'),needle=`나칸:셈수 := (${b}.0 셈수로).`;
    if(!['0','1'].includes(next)||main.text.split(needle).length!==2)throw new Error('이 수업의 수정 자리를 찾지 못했습니다.');
    main.text=main.text.replace(needle,`나칸:셈수 := (${next}.0 셈수로).`);
    const updated=await bridge.authoredProjectOperation({operation:'update',text:JSON.stringify({original_json:artifact,source_snapshot})});
    if(disposed||epoch!==ticket)return;
    artifact=updated;b=next;status.textContent='아직 계산하지 않음';
  }catch(error){if(!disposed&&epoch===ticket){choice.value=b;status.textContent=String(error.message??error);}}
  finally{if(!disposed&&epoch===ticket){busy=false;run.disabled=false;choice.disabled=false;}}
});
run.addEventListener('click',async()=>{
  if(busy||!artifact)return;const ticket=++epoch,current=artifact;busy=true;run.disabled=true;clear();status.textContent='계산 중';
  try{
    const project=JSON.parse(await bridge.authoredProjectOperation({operation:'source_project',text:current}));
    const prepared=await bridge.prepareProjectLink(project,'',true,false);
    const result=await bridge.runSummaryWithSourceProfile({sourceText:prepared.linked_execution_source,sourcePath:prepared.target_path,
      requestedTicks:1,sourceProfileIdentity:'v1-core-v25',authoredArtifactText:current});
    if(disposed||epoch!==ticket||artifact!==current)return;
    if(result.public_observation_table_projection?.run?.status!=='completed'||result.bogae_projection?.status!=='ready')throw new Error('완료된 관찰과 DDN 그림을 받지 못했습니다.');
    report=result;paint();status.textContent='현재 원문 계산 완료';
  }catch(error){if(!disposed&&epoch===ticket){clear();status.textContent=String(error.message??error);}}
  finally{if(!disposed&&epoch===ticket){busy=false;run.disabled=false;}}
});
try{
  const response=await fetch('예제/행렬실험.작품.json');if(!response.ok)throw new Error('작품 원문을 열지 못했습니다.');
  artifact=await response.text();status.textContent='아직 계산하지 않음';run.disabled=false;choice.disabled=false;
}catch(error){status.textContent=String(error.message??error);}
window.addEventListener('pagehide',()=>{disposed=true;epoch++;host.reset();observer.disconnect();});
