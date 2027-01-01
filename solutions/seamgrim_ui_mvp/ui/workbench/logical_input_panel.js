import { mountCoursePlay } from './course_play_panel.mjs';
import { createRuntimeBridgeV1 } from '../runtime/runtime_bridge.js';
import { LogicalActionInput } from '../runtime/logical_action_input.js';
import { PlayClock, timedInput, trial, padWorldPoint, worldRawAt } from '../runtime/play_clock.mjs';
import { dropView, paintDrop, dropExperiment } from './drop_play.mjs';
const TimedInput = timedInput(LogicalActionInput);
import { checkSpace3WorldSave, hasReadOnlySpace3Projection } from '../runtime/wasm_vm_runtime.js';
import { createNativeLogicalFinishBarrier,recoverNativeLogicalFinish } from '../runtime/native_recording_finish.js';
import { nativeSourceAvailable,nativeSourceRequest,sourceStorageErrorMessage } from '../runtime/native_source_transport.js';
import { renderSpace2dCanvas2d } from '../wasm_page_common.js';
import { createAuthoredCompositionHost, renderAuthoredBogae } from './authored_bogae_renderer.js';

// The committed logical response can carry an explicit draw list without a
// Bogae composition. Never reconstruct shapes from world resources.
export function committedLogicalSpace2d(value) {
  const meta=value?.view_meta;
  if (!Array.isArray(meta?.draw_list) || !meta.draw_list.length) return null;
  const width=Number(meta.canvas_width),height=Number(meta.canvas_height);
  if (!Number.isFinite(width)||!Number.isFinite(height)||width<=0||height<=0) return null;
  return {drawlist:meta.draw_list,camera:{x_min:0,x_max:width,y_min:0,y_max:height}};
}

// Explicit, run-local Alpha2 contract intake. No source sniffing, project
// metadata defaults, new persisted schema, or Alpha1 execution replacement.
export function installLogicalInputPanel({ parent, readSource, readAuthoredProject = () => null, prepareEditorSource = null, readEditorSourceKey = null, prepareNativeNewRun = async () => null, prepareNativeNewRecord = null, onNativeCheckpoint = () => {}, openExample, onStateChange = () => {}, playbackControls = [], inputRegion = null, viewControls = [], onPresentation = null, valueControlsParent = null, coursePlay = null, playTiming = {} }) {
  const panel = document.createElement('details');
  panel.id = 'logical-input-panel';
  panel.style.cssText = 'margin:12px;padding:12px;border:1px solid #888;border-radius:8px';
  panel.innerHTML = `<summary>입력 기록</summary>
    <div data-field="region" tabindex="0" aria-label="논리 행동 입력 영역">
      <button data-action="start">현재 원문으로 새로 시작</button>
      <button data-action="step">입력 한 걸음</button>
      <button data-action="play">계속 흐르기</button>
      <button data-action="pause">일시정지</button>
      <button data-action="seal">기록 마치기·저장</button>
      <button data-action="stop">실행 닫기</button>
      <p>이 영역 안에서 지정한 키를 누르세요. 영역 밖으로 초점을 옮기면 입력 손실로 중단됩니다.</p>
      <div class="authored-view-toolbar" data-field="view-toolbar"></div>
      <div class="bogae-stage" data-field="view-stage">
        <div class="canvas-wrap"><canvas data-field="canvas" width="240" height="480" tabindex="0" hidden aria-label="원문이 만든 그림과 논리 입력 영역"></canvas></div>
      </div>
      <div data-field="view-list" hidden></div>
    </div>
    <label>기록 불러오기 <input data-field="replay" type="file"></label>
    <label><input data-field="partial-replay" type="checkbox"> 중단된 기록 끝까지만 재생</label>
    <p data-field="feedback" role="status"></p>
    <div data-field="value-controls" hidden></div>
    <details data-field="advanced"><summary>고급 설정</summary>
      <p>입력 방식, 키 배치, 실행 기록을 확인하거나 바꿀 수 있습니다. 바꾸면 현재 실행이 끝납니다.
      기록은 시험용 V3 형식으로 저장합니다. 마치고 저장하면 성공한 마디까지만 남습니다. 중단한 기록은 끝까지 재생할 수 없습니다. 옛 형식 자동 변환과 글자 입력은 지원하지 않습니다.</p>
      <button data-action="stop-recording">미완 기록으로 중단·저장</button>
      <button data-action="verify-receipt" hidden>저장한 완료 기록 재현 확인</button>
      <button data-action="recover-finish" hidden>마치기 중단 확인·복구</button>
      <button data-action="new-record" hidden>저장한 시점에서 새 기록</button>
      <label>미리 정한 입력 요청으로 기록 <input data-field="finite-request" type="file" accept=".json,application/json"></label>
      <p>현재 글과 입력 방식에 맞는 JSON 파일의 모든 마디를 실행해 V3 기록을 저장합니다. 중단한 기록을 완료로 바꾸지는 않습니다.</p>
      <button data-action="open-tetris" ${typeof openExample==='function'?'':'hidden'}>새 테트리스 작업</button>
      <button data-action="tetris-contract">테트리스 입력 방식</button>
      <button data-action="bind-source">현재 글에 입력 다시 연결</button>
      <p data-field="contract-summary" style="overflow-wrap:anywhere">입력 방식을 선택하지 않았습니다.</p>
      <details data-field="contract-editor"><summary>입력 방식 편집</summary>
        <label>입력 방식(JSON) <textarea data-field="binding" rows="4"></textarea></label>
        <label>키 배치(action_map.v1) <textarea data-field="actions" rows="4"></textarea></label>
        <label>한 마디 사건 용량 <input data-field="capacity" type="number" min="1" step="1"></label>
      </details>
      <details><summary>실행 결과·영수증</summary><pre data-field="result"></pre></details>
    </details>`;
  panel.querySelectorAll('textarea').forEach(node => { node.style.cssText = 'display:block;width:100%;box-sizing:border-box'; });
  parent.append(panel);
  // Live controls belong next to the scene, not inside the record/settings drawer.
  const valueControls = panel.querySelector('[data-field="value-controls"]');
  if (valueControlsParent) valueControlsParent.append(valueControls);
  const field = name => name === 'value-controls' ? valueControls : panel.querySelector(`[data-field="${name}"]`);
  if (onPresentation) {
    for (const action of ['open-tetris','tetris-contract']) panel.querySelector(`[data-action="${action}"]`).remove();
    for (const name of ['view-stage','view-list','view-toolbar']) field(name).style.display='none';
    field('region').querySelector('p').hidden=true; // The official project presents its own key guide.
  }
  const bridge = createRuntimeBridgeV1();
  let host = null, session = null, source = '', bindingJson = '', actionsJson = '', capacityText = '';
  let timer = null, running = false, busy = false, settling = false, generation = 0, inFlightPump = null;
  let boundSource = null;
  let boundStandaloneContext = null, dropTrial = false, dropFinished = false, experiment = false;
  let startingDrop = null, sourceTrial = false;
  // On narrow screens the preview is not focusable until the first frame.
  // Only the active trial and its own controls may receive these first arrows.
  function firstArrow(event) {
    if (!sourceTrial || dropFinished || (!startingDrop && !running) ||
        event.defaultPrevented || event.isComposing || event.altKey || event.ctrlKey || event.metaKey ||
        !['ArrowLeft','ArrowUp','ArrowDown','ArrowRight'].includes(event.key) ||
        document.querySelector('dialog[open]')) return;
    const body = event.target === document.body;
    // Focus can move from the run control to the admitted preview during startup.
    const target=event.target;
    const admitted=target===inputRegion || playbackControls.includes(target) || viewControls.includes(target);
    if (!body && !(startingDrop && admitted)) return;
    const released = event.type === 'keyup';
    if (startingDrop) {
      event.stopImmediatePropagation();
      startingDrop.push([{key:event.key,repeat:event.repeat,timeStamp:event.timeStamp},released]);
    } else {
      try { if (!host?.receive(event,released)) return; }
      catch (error) { pause(); show(String(error)); }
    }
    event.preventDefault();
  }
  if (inputRegion) {
    // The preview loads a fixed first-screen bundle, not the standalone shell stylesheet.
    const dropStyle = document.createElement('style');
    dropStyle.textContent = `
      .sg-screen .workbench-layout .bogae-panel[data-drop-view] > .bogae-stage {
        height:auto; min-height:0; block-size:auto; flex:0 0 auto;
      }
      .sg-screen .workbench-layout .bogae-panel[data-drop-view] .bogae-stage > .canvas-wrap {
        aspect-ratio:840/392; width:100%; max-width:100%; height:auto; margin:0;
      }
      .sg-screen .workbench-layout .bogae-panel[data-drop-view] .semantic-view-contract {display:none;}
    `;
    panel.append(dropStyle);
    document.addEventListener('keydown',firstArrow,true);
    document.addEventListener('keyup',firstArrow,true);
  }
  let authoredSource = null, boundAuthoredSource = null;
  // Editor-local source material is admitted by the existing Rust producer.
  // It never grants a Native world, once-permit or recording receipt.
  let editorSource = null, editorEvidence = null;
  function readExecutionArtifact() {
    if (!editorSource) return readAuthoredProject() || null;
    if (readEditorSourceKey?.() !== editorSource.contextKey)
      throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 편집 원문·의존 파일이 바뀌었습니다. 새로 실행하세요.');
    return editorSource.authoredProjectJson;
  }

  // Performance hint only. Native still admits its current owner and checks
  // the original result and complete finish candidate before publication.
  let nativeCheckpointSummary = null;
  const stableCheckpoint = value => JSON.stringify(value,(_key,part)=>part&&typeof part==='object'&&!Array.isArray(part)
    ?Object.fromEntries(Object.entries(part).sort(([a],[b])=>a<b?-1:a>b?1:0)):part);
  const checkpointMatches = summary => nativeCheckpointSummary!==null&&nativeCheckpointSummary===stableCheckpoint(summary);
  const typedBinding = json => JSON.parse(json).source_profile==='v1-core-v25-manipulation-alpha4-provisional';
  function renderValueControls(binding) {
    panel.querySelector('[data-action="verify-receipt"]').hidden=Boolean(editorSource)||!boundAuthoredSource||typedBinding(JSON.stringify(binding));
    panel.querySelector('[data-action="recover-finish"]').hidden=Boolean(editorSource)||!boundAuthoredSource||typedBinding(JSON.stringify(binding));
    panel.querySelector('[data-action="new-record"]').hidden=Boolean(editorSource)||!boundAuthoredSource||typedBinding(JSON.stringify(binding))||typeof prepareNativeNewRecord!=='function';
    const controls=field('value-controls');controls.replaceChildren();
    const controlNames=Object.entries(binding.channels).filter(([,contract])=>contract==='Control'||contract.kind==='Control').map(([name])=>name);
    if (sourceTrial) controlNames.sort((a,b)=>['왼쪽','위','아래','오른쪽'].indexOf(a)-['왼쪽','위','아래','오른쪽'].indexOf(b));
    controls.hidden=!controlNames.length&&binding.source_profile!=='v1-core-v25-manipulation-alpha4-provisional';
    if(controls.hidden)return;
    const controlGeneration=generation,controlHost=host;
    for(const channel of controlNames) {
      const button=document.createElement('button');button.type='button';
      button.textContent=channel;button.dataset.controlChannel=channel;
      button.addEventListener('click',event=>{
        try {
          if(generation!==controlGeneration||host!==controlHost||!host)throw new Error('E_LOGICAL_INPUT_SESSION: 현재 실행의 조작을 사용하세요.');
          unchanged();host.activateControl(channel,event.timeStamp);
          field('feedback').textContent=`${channel}: 다음 마디에 적용합니다.`;
        } catch(error) {
          if(generation!==controlGeneration||host!==controlHost)return;
          pause();field('feedback').textContent=String(error);
        }
      });
      controls.append(button);
    }
    const decimal=raw=>Number(BigInt(raw))/4294967296;
    const admit=(channel, phase, raw, timeStamp)=>{
      if(generation!==controlGeneration || host!==controlHost)return;
      if(!host){field('feedback').textContent='▶로 먼저 실행하세요.';return;}
      try {
        unchanged();
        host.receiveValue(channel,{phase,raw},timeStamp);
      } catch(error) {
        host.loseInput(String(error));field('feedback').textContent=String(error);
      }
    };
    for(const [channel,contract] of Object.entries(binding.channels)) {
      if(contract.kind==='Number') {
        const label=document.createElement('label');label.textContent=channel;
        const slider=document.createElement('input');slider.type='range';slider.dataset.manipulationChannel=channel;
        slider.min='0';slider.max='1';slider.step='any';slider.value='0';
        const worldValue=raw=>{slider.setAttribute('aria-valuetext',String(decimal(raw)));};
        worldValue(contract.domain.min_raw);
        slider.addEventListener('input',event=>{
          const raw=worldRawAt(contract.domain,slider.valueAsNumber);
          worldValue(raw);admit(channel,'Set',raw,event.timeStamp);
        });
        label.append(slider);controls.append(label);
      } else if(contract.kind==='Coordinate') {
        const pad=document.createElement('canvas');pad.width=240;pad.height=140;pad.tabIndex=0;pad.dataset.manipulationChannel=channel;
        pad.style.cssText='display:block;max-width:100%;border:1px solid #738577;touch-action:none';
        pad.setAttribute('aria-label',`${channel} 좌표 조작`);
        const context=pad.getContext('2d');context.fillStyle='#215b8b';context.fillText(`${channel} · 누르고 끌기`,10,20);
        let pointer=null;
        const send=(event,phase)=>{
          const rect=pad.getBoundingClientRect();
          const ratios=[Math.max(0,Math.min(1,(event.clientX-rect.left)/rect.width)),Math.max(0,Math.min(1,1-(event.clientY-rect.top)/rect.height))];
          const raw=padWorldPoint(contract.axes,rect,event.clientX,event.clientY);
          const texts=raw.map(value=>String(decimal(value)));
          admit(channel,phase,raw,event.timeStamp);
          context.clearRect(0,0,pad.width,pad.height);context.fillText(`${channel} (${texts.join(', ')})`,10,20);
          context.beginPath();context.arc(ratios[0]*pad.width,(1-ratios[1])*pad.height,5,0,Math.PI*2);context.fill();
        };
        pad.addEventListener('pointerdown',event=>{if(pointer!==null)return;pointer=event.pointerId;pad.setPointerCapture(pointer);send(event,'Begin');});
        pad.addEventListener('pointermove',event=>{if(pointer===event.pointerId)send(event,'Move');});
        pad.addEventListener('pointerup',event=>{if(pointer!==event.pointerId)return;send(event,'End');pointer=null;});
        pad.addEventListener('pointercancel',()=>{
          pointer=null;
          if(generation===controlGeneration&&host===controlHost)host?.loseInput('끌기 입력이 취소됐습니다.');
        });
        controls.append(pad);
      }
    }
  }
  let committedView = null;
  let observedSpace3 = false;
  const hasObservedSpace3 = value => hasReadOnlySpace3Projection(value?.bogae_projection, {includeAuthored:true});
  const compositionHost = createAuthoredCompositionHost(() => renderView(committedView));
  function renderView(value) {
    if (onPresentation) {
      onPresentation(value, generation);
      const view = dropTrial && dropView(value);
      if (view && inputRegion) {
        inputRegion.closest('.bogae-panel')?.setAttribute('data-drop-view','');
        paintDrop(inputRegion, view);
        if (running && document.activeElement === document.body && inputRegion.getClientRects().length)
          inputRegion.focus({preventScroll:true});
      }
      return;
    }
    const canvas = field('canvas');
    if (value?.bogae_projection) {
      canvas.hidden = false;
      compositionHost.render({projectId:'logical-input-session',wasmState:value,
        list:field('view-list'),stage:field('view-stage'),toolbar:field('view-toolbar'),canvas});
      const ctx = canvas.getContext('2d');
      ctx.clearRect(0,0,canvas.width,canvas.height);
      const model = renderAuthoredBogae(ctx,canvas.width,canvas.height,value,compositionHost);
      canvas.dataset.renderSource = model?.data_source ?? '';
      canvas.dataset.committedStateHash = value.state_hash ?? value.frame?.state_hash ?? '';
      return;
    }
    const space2d = committedLogicalSpace2d(value);
    canvas.hidden = !space2d;
    canvas.dataset.renderSource = space2d ? 'rust_legacy_drawlist' : '';
    if (space2d) renderSpace2dCanvas2d({canvas,space2d,yAxisDown:true,pad:0,showViewMetrics:false});
  }
  const show = (value, draw = true) => {
    if(editorSource && value?.frame && editorEvidence)editorEvidence.lastCommitted=structuredClone(value);
    field('result').textContent = typeof value === 'string' ? value : JSON.stringify(value, null, 2);
    field('feedback').textContent = (editorSource?'편집판 임시 입력 실행 · 저장본·진행·Native 영수증은 바꾸지 않습니다. ':'') + (typeof value === 'string' ? sourceStorageErrorMessage(value)
      : value?.replay_notice ? value.replay_notice
      : value?.frame ? `마디 ${value.frame.input.madi} 계산을 마쳤습니다.`
      : `실행 상태: ${value?.outcome ?? '준비'} · 계산한 마디 ${value?.madi_count ?? 0}`);
    const acceptedSummary = value?.madi_count > 0 && value?.outcome !== 'ABORTED'
      && (value?.bogae_projection || committedLogicalSpace2d(value));
    if (value?.frame || acceptedSummary) { committedView = value; if (draw) renderView(value); }
    else if(committedView&&Number.isSafeInteger(value?.madi_count)&&value.madi_count>0
      &&Number.isSafeInteger(committedView.frame?.input?.madi)&&value.madi_count===committedView.frame.input.madi+1
      &&typeof value.state_hash==='string'&&value.state_hash===(committedView.state_hash??committedView.frame?.state_hash)) {
      // A finish summary has no drawing projection. Its matching accepted
      // count/hash confirms the already displayed frame; do not erase it or
      // invent a replacement world just to show the recording receipt.
      renderView(committedView);
    }
    else if (committedView && (typeof value === 'string' || value?.outcome === 'ABORTED')) {
      // A diagnostic is not a replacement committed frame. Keep the last
      // successful world projection while reporting the abort above. Explicit
      // close/start/project changes reset committedView in close(), so this
      // never carries another execution's picture into its successor.
    }
    else {
      compositionHost.reset(); committedView = null;
      onPresentation?.(null, generation);
      field('canvas').hidden = true;
      field('canvas').dataset.renderSource = '';
    }
  };
  function pause() {
    const wasRunning = running;
    running = false;
    if (host?.clock) host.clock.active = false;
    clearTimeout(timer);
    timer = null;
    if (wasRunning && committedView) renderView(committedView);
    onStateChange();
  }
  async function pauseAndSettle() {
    settling = true;
    try { pause(); if(inFlightPump) await inFlightPump; }
    finally { settling = false; onStateChange(); }
  }
  function standaloneContextCurrent() {
    return boundStandaloneContext===null || readEditorSourceKey?.()===boundStandaloneContext;
  }
  function ownsCurrentSource() {
    return boundSource!==null && readSource()===boundSource && standaloneContextCurrent()
      && (!editorSource || readEditorSourceKey?.()===editorSource.contextKey);
  }
  function unchanged() {
    if (!standaloneContextCurrent() || readSource() !== source || readExecutionArtifact() !== authoredSource || field('binding').value !== bindingJson
      || field('actions').value !== actionsJson || field('capacity').value !== capacityText) {
      host?.loseInput('글, 입력 방식, 키 배치 또는 입력 개수 한도가 바뀌었습니다. 새로 시작하세요.');
      throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 글, 입력 방식, 키 배치 또는 입력 개수 한도가 바뀌었습니다.');
    }
  }
  async function close() {
    pause(); generation++;
    observedSpace3 = false;
    nativeCheckpointSummary=null;
    valueControls.replaceChildren(); valueControls.hidden = true;
    compositionHost.reset(); committedView = null;
    onPresentation?.(null, generation);
    const retained=host, old=session;host=null;session=null;
    dropFinished = experiment = false;
    inputRegion?.closest('.bogae-panel')?.removeAttribute('data-drop-view');
    retained?.detach?.();
    try { await retained?.finishBarrier?.close?.(); }
    finally { if(old)await old.close(); }
  }
  function requireOpenPlay() {
    if (dropFinished) throw new Error('놀이가 끝났습니다. 새로 시작하거나 원문을 다시 여세요.');
  }
  async function step(flow = false) {
    requireOpenPlay();
    if (!host) throw new Error('E_LOGICAL_INPUT_SESSION: 먼저 새로 시작하세요.');
    unchanged();
    const token = generation;
    const result = await host.step();
    if (token !== generation) return null;
    unchanged();
    observedSpace3 ||= hasObservedSpace3(result);
    if (dropTrial && result.frame.input.madi === 0) {
      experiment = dropExperiment(result.frame);
      if (host.clock) host.clock.experiment = experiment;
    }
    dropFinished = dropTrial && dropView(result)?.done === true;
    if (dropFinished) {
      pause();
      // The finished game no longer accepts input. Tab to the record menu must not invalidate it.
      host.detach?.();
    }
    const draw = !flow || !running || host.clock.position(performance.now()) < host.madi + 1;
    show(result, draw);
    const late = host.clock?.late.at(-1);
    field('feedback').textContent += dropFinished ? ' · 놀이 끝' : running ? (sourceTrial ? ` · 계속 흐르기 · 시험용 초당 ${host.clock.rate}마디` : ' · 계속 흐르기') : ' · 입력 한 걸음';
    const presses = result.frame.input.events?.filter(item=>item.event?.kind==='Press' && typeof item.channel==='string') ?? [];
    if (presses.length>1 && !flow) field('feedback').textContent += ' · ' + presses.map(item=>item.channel).join(' → ');
    if (experiment) field('feedback').textContent += ' · 실험';
    if (late) field('feedback').textContent += ` · 늦은 키: ${late.wanted+1} → ${late.applied+1}마디${late.arrival?' (도착 기준)':''}`;
    if (host.clock?.arrivalMadi === result.frame.input.madi && !(late?.arrival && late.applied === host.clock.arrivalMadi))
      field('feedback').textContent += ' · 키 시각은 도착 기준';
    return result;
  }
  async function pump(token) {
    if (!running || token !== generation) return;
    const clock = host.clock;
    try {
      for (let i = 0; i < trial.batch && running && token === generation; i++) {
        const plan = clock.schedule(performance.now(), host.madi);
        if (plan.stop) {
          pause();
          field('feedback').textContent = '계산이 밀려 놀이를 멈췄습니다. 한 걸음씩 진행하거나 다시 재생하세요.';
          return;
        }
        if (!plan.due) {
          timer = setTimeout(() => pump(token), plan.wait);
          return;
        }
        const pending = step(true);
        inFlightPump = pending;
        try { await pending; }
        finally { if (inFlightPump === pending) inFlightPump = null; }
        if (token === generation && clock.slowed) field('feedback').textContent += ' · 실험 속도를 낮췄습니다.';
      }
      if (running && token === generation) timer = setTimeout(() => pump(token), 0);
    } catch (error) {
      if (token !== generation) return;
      pause();
      show(String(error));
    }
  }
  async function execute(action) {
    if (action === 'pause') { await pauseAndSettle(); return; }
    if (busy) throw new Error('E_LOGICAL_INPUT_STEP_BUSY: 앞 작업이 끝난 뒤 다시 누르세요.');
    busy = true;
    onStateChange(); // Disable execution before the asynchronous contract bind.
    try {
      if (action === 'tetris-contract' || action === 'bind-source' || action === 'open-tetris') {
        const readAsset = async name => {
          const response = await fetch(new URL(`../../samples/${name}`, import.meta.url));
          if (!response.ok) throw new Error(`E_LOGICAL_INPUT_CONTRACT_LOAD: 입력 방식 파일을 읽지 못했습니다 (${response.status}).`);
          return response.text();
        };
        const exampleSource = action==='open-tetris' ? await readAsset('alpha2_logical_tetris.ddn') : null;
        await close();
        if(exampleSource!==null) {
          if(typeof openExample!=='function') throw new Error('E_LOGICAL_INPUT_EXAMPLE: 새 작업을 여는 입구가 없습니다.');
          await openExample(exampleSource);
        }
        const chosenSource = readSource(), captureKey=readEditorSourceKey?.() ?? null, captureGeneration=generation;
        boundSource=null;boundAuthoredSource=null;boundStandaloneContext=null;
        const preparedEditor=prepareEditorSource ? await prepareEditorSource() : null;
        if (captureGeneration!==generation || readSource()!==chosenSource || (readEditorSourceKey?.() ?? null)!==captureKey)
          throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 준비 중 원문·작품이 바뀌었습니다. 다시 실행하세요.');
        if(preparedEditor && (typeof preparedEditor.authoredProjectJson!=='string' || !preparedEditor.authoredProjectJson
            ||preparedEditor.contextKey!==captureKey))throw new Error('E_LOGICAL_INPUT_EDITOR_CAPTURE: 고정 편집판을 확인하지 못했습니다.');
        editorSource=preparedEditor;
        panel.dataset.executionKind=editorSource?'temporary_editor':'admitted';
        const chosenAuthoredSource = readExecutionArtifact();
        const standaloneContext=action==='bind-source'&&!preparedEditor&&!chosenAuthoredSource
          &&captureKey?.startsWith('direct-ddn:')?captureKey:null;
        const originalBinding = field('binding').value;
        const originalActions = field('actions').value, originalCapacity = field('capacity').value;
        let chosenBinding = originalBinding, chosenActions = null;
        if (action === 'tetris-contract' || action === 'open-tetris') {
          [chosenBinding, chosenActions] = await Promise.all([
            readAsset('alpha2_logical_tetris.binding.json'), readAsset('alpha2_logical_tetris.action_map.json'),
          ]);
          JSON.parse(chosenActions);
        }
        if(chosenAuthoredSource && typedBinding(chosenBinding))throw new Error('E_MANIPULATION_PROJECT_UNSUPPORTED: 여러 파일 조작 입력은 아직 지원하지 않습니다.');
        const prepared = await bridge[typedBinding(chosenBinding)?'bindManipulationSource':'bindLogicalSource']({sourceText:chosenSource,bindingJson:chosenBinding,authoredProjectJson:chosenAuthoredSource});
        if ((standaloneContext!==null&&(captureGeneration!==generation||readEditorSourceKey?.()!==standaloneContext))
          || readSource() !== chosenSource || readExecutionArtifact() !== chosenAuthoredSource || field('binding').value !== originalBinding
          || field('actions').value !== originalActions || field('capacity').value !== originalCapacity) {
          throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 입력을 연결하는 동안 글이나 입력 방식이 바뀌었습니다. 다시 선택하세요.');
        }
        const bound = JSON.parse(prepared);
        field('binding').value = JSON.stringify(bound, null, 2);
        boundSource = chosenSource;
        boundAuthoredSource = chosenAuthoredSource;
        boundStandaloneContext = standaloneContext;
        dropTrial = sourceTrial = false;
        if (chosenActions !== null) {field('actions').value=chosenActions;field('capacity').value='128';}
        field('contract-summary').textContent = `${editorSource?'편집판 임시 입력 · ':''}${bound.source_profile} · 화면 ${bound.madi_hz}마디/초 · 세계 dt=1 · 원문 ${bound.source_revision}`;
        field('result').textContent='현재 글에 입력을 연결했습니다. 아직 실행 전입니다. 위의 ▶를 눌러 시작하세요.';
        field('feedback').textContent='';
        renderValueControls(bound);
      } else if (action === 'start') {
        await close();
        source = readSource(); bindingJson = field('binding').value;
        if(editorSource)editorEvidence={kind:'temporary_editor_evidence',sourceText:source,authoredProjectJson:editorSource.authoredProjectJson,bindingJson,currentEditorDifferent:false,lastCommitted:null};
        authoredSource = readExecutionArtifact();
        actionsJson = field('actions').value; capacityText = field('capacity').value;
        const binding = JSON.parse(bindingJson);
        const actionMap = JSON.parse(actionsJson);
        const maxEvents = Number(capacityText);
        const typed=typedBinding(bindingJson);
        if(authoredSource!==boundAuthoredSource)throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 현재 글에 입력을 다시 연결하세요.');
        if(typed && authoredSource)throw new Error('E_MANIPULATION_PROJECT_UNSUPPORTED: 여러 파일 조작 입력은 아직 지원하지 않습니다.');
        // Native consumes the protected once-permit before a fresh WASM VM.
        // It records the explicit initial empty-input tick, not an old run.
        const nativeSummary=!editorSource&&!typed&&authoredSource ? await prepareNativeNewRun(authoredSource,binding) : null;
        unchanged();
        session = await bridge[typed?'createManipulationSession':'createLogicalSession']({ sourceText:source, bindingJson, authoredProjectJson:authoredSource });
        try {
          unchanged();
          if(nativeSummary){
            if(nativeSummary.outcome==='ABORTED'||nativeSummary.madi_count!==1||nativeSummary.frames?.length!==1)
              throw new Error('E_NATIVE_SOURCE_NEW_LOGICAL_INPUTS');
            const first = await session.step(nativeSummary.frames[0].input);unchanged();
            observedSpace3 ||= hasObservedSpace3(first);
            const stable=value=>JSON.stringify(value,(_key,part)=>part&&typeof part==='object'&&!Array.isArray(part)
              ?Object.fromEntries(Object.entries(part).sort(([a],[b])=>a<b?-1:a>b?1:0)):part);
            if(stable(await session.summary())!==stable(nativeSummary))throw new Error('E_NATIVE_SOURCE_LOGICAL_REPLAY_MISMATCH');
            nativeCheckpointSummary=stableCheckpoint(nativeSummary);
          }
          const channels=typed?Object.fromEntries(Object.entries(binding.channels).filter(([,value])=>value.kind==='Control').map(([name])=>[name,'Control'])):binding.channels;
          const finishGeneration=generation,finishSession=session;
          const finishUnchanged=()=>{unchanged();if(generation!==finishGeneration||session!==finishSession)
            throw new Error('E_NATIVE_FINISH_SESSION_CHANGED: 기록 생산자가 바뀌었습니다.');};
          host = new TimedInput({ session, channels, initialHeld:binding.initial_held, actionMap, maxEvents, valueChannels:typed?binding.channels:null,nextMadi:nativeSummary?1:0,
            finishBarrier:!editorSource&&!typed&&authoredSource?createNativeLogicalFinishBarrier({authored:authoredSource,binding,unchanged:finishUnchanged,onCheckpoint:onNativeCheckpoint,checkpointMatches,
              onProgress:message=>{finishUnchanged();field('feedback').textContent=message;}}):null });
          renderValueControls(binding);
          host.attach(inputRegion ?? field('region'), { controls: [...playbackControls,...viewControls,
            panel.querySelector('summary'), field('advanced').querySelector(':scope > summary'), panel.querySelector('[data-action="seal"]'),
            panel.querySelector('[data-action="verify-receipt"]'),
            panel.querySelector('[data-action="recover-finish"]'),
            panel.querySelector('[data-action="new-record"]'),
            panel.querySelector('[data-action="stop-recording"]'),
            field('value-controls'),
            ...(inputRegion ? [field('region')] : []), coursePad?.region] });
        } catch (error) { await close(); throw error; }
        const summary = await session.summary();
        unchanged();
        show(summary);
        return summary.madi_count;
      } else if (action === 'step') { await pauseAndSettle(); return await step(); }
      else if (action === 'play') {
        requireOpenPlay();
        if (!host) throw new Error('E_LOGICAL_INPUT_SESSION: 먼저 새로 시작하세요.');
        unchanged(); await pauseAndSettle(); unchanged();
        const clock = new PlayClock(JSON.parse(bindingJson), dropTrial ? {...playTiming, experiment} : playTiming);
        clock.pending = host.clock?.pending ?? [];
        clock.late = host.clock?.late ?? [];
        host.clock = clock;
        clock.begin(performance.now(), host.madi);
        running = true;
        field('feedback').textContent = `계속 흐르기 · ${sourceTrial ? "시험용 " : ""}초당 ${clock.rate}마디 · ${clock.speed}배`;
        void pump(generation);
      } else if (action === 'seal') {
        await pauseAndSettle(); unchanged();
        if (!host) throw new Error('E_LOGICAL_INPUT_SESSION: 먼저 새로 시작하세요.');
        const token = generation;
        const record = await host.seal();
        if (token !== generation) return;
        unchanged();
        const url = URL.createObjectURL(new Blob([Uint8Array.from(record.tape_bytes)], {type:'application/octet-stream'}));
        const link = document.createElement('a'); link.href = url; link.download = 'input-v3-complete.bin'; link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000); show(record.summary);
        const count=host.finishNotice?.excluded_input_count;
        field('feedback').textContent=count && count!=='0'
          ?`기록을 마쳤습니다. 처리되지 않은 입력 ${count}개는 기록에 넣지 않았습니다.`
          :'성공한 마디까지 기록을 마쳤습니다. 작품 저장은 별도입니다.';
      } else if (action === 'new-record') {
        if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판은 Native 세계·완료 기록이 아닙니다.');
        await pauseAndSettle();
        // A cold source/contract selection has no live producer yet. Validate
        // that selection, not the empty prior run's binding. An existing run
        // still has to pass its own unchanged check before it can be closed.
        if(host||session)unchanged();
        if(host&&!host.stopped)throw new Error('E_NEW_RECORD_CLOSE_REQUIRED: 먼저 기록을 마치거나 실행을 닫은 뒤 선택하세요.');
        if(typeof prepareNativeNewRecord!=='function')throw new Error('E_NEW_RECORD_UNSUPPORTED');
        const selected=readAuthoredProject(),selectedSource=readSource();
        const selectedBinding=field('binding').value,selectedActions=field('actions').value,selectedCapacity=field('capacity').value;
        const binding=JSON.parse(selectedBinding);
        if(!selected||typedBinding(selectedBinding))throw new Error('E_NEW_RECORD_UNSUPPORTED');
        const requireSelection=()=>{
          if(readSource()!==selectedSource||readAuthoredProject()!==selected
            ||boundSource!==selectedSource||boundAuthoredSource!==selected
            ||field('binding').value!==selectedBinding||field('actions').value!==selectedActions||field('capacity').value!==selectedCapacity)
            throw new Error('E_NEW_RECORD_SOURCE_CHANGED: 선택한 글이나 입력 방식이 바뀌었습니다.');
        };
        requireSelection();
        await close();const token=generation;
        const record=await prepareNativeNewRecord(selected,binding);
        requireSelection();if(generation!==token)throw new Error('E_NEW_RECORD_SOURCE_CHANGED');
        const prepared=await panel.logicalExecution.prepareStoredCheckpoint(record);
        try{await prepared.publish();}catch(error){await prepared.close();throw error;}
        field('feedback').textContent='끝난 기록을 보존하고 실제 저장 시점에서 새 기록을 시작했습니다. ▶로 계속하세요.';
      } else if (action === 'recover-finish') {
        if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판은 Native 세계·완료 기록이 아닙니다.');
        await pauseAndSettle();
        // Preserve live/unsaved execution. Only the user can explicitly close it.
        if(host||session)throw new Error(`E_NATIVE_FINISH_RECOVERY_CLOSE_REQUIRED: 현재 실행은 보존했습니다. 먼저 ${onPresentation?'입력 창을 닫고 상단 ■ 중지':'‘실행 닫기’'}를 누른 뒤 확인·복구하세요.`);
        const selected=readAuthoredProject(),selectedSource=readSource(),token=generation;
        const selectedBinding=field('binding').value,selectedActions=field('actions').value,selectedCapacity=field('capacity').value;
        const requireSelection=()=>{
          if(host||session||token!==generation||readAuthoredProject()!==selected||readSource()!==selectedSource
              ||boundAuthoredSource!==selected||boundSource!==selectedSource||field('binding').value!==selectedBinding
              ||field('actions').value!==selectedActions||field('capacity').value!==selectedCapacity)
            throw new Error('E_NATIVE_FINISH_RECOVERY_SOURCE_CHANGED: 선택한 작품이나 입력 방식이 바뀌었습니다. 복구 결과를 현재 화면에 게시하지 않았습니다.');
        };
        requireSelection();
        if(!selected||typedBinding(selectedBinding))throw new Error('E_NATIVE_FINISH_RECOVERY_UNSUPPORTED: 저장한 작품과 입력 방식을 먼저 선택하세요.');
        const recovered=await recoverNativeLogicalFinish({authored:selected,binding:JSON.parse(selectedBinding),unchanged:requireSelection});
        requireSelection();
        // Display exact original bytes as text, not a resumed world/VM or HTML.
        field('result').textContent=recovered.original_output_json_utf8;
        const excluded=recovered.notice.excluded_input_count;
        field('feedback').textContent=`저장한 원래 완료 응답을 확인했습니다. 새 실행이나 입력 재처리는 하지 않았습니다. 제외 입력 ${excluded}개.`
          +(recovered.original_failure===null?'':` 원래 실패: ${recovered.original_failure}`);
      } else if (action === 'verify-receipt') {
        if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판은 Native 세계·완료 기록이 아닙니다.');
        await pauseAndSettle();
        const selected=readAuthoredProject(),selectedSource=readSource(),token=generation,originalHost=host;
        const selectedBinding=field('binding').value,selectedActions=field('actions').value,selectedCapacity=field('capacity').value;
        const requireSelection=()=>{
          // A cold reader has no live session's source/action snapshots yet.
          // Use its explicit current binding, never synthesize a started VM.
          if(originalHost)unchanged();
          if(token!==generation||host!==originalHost||readAuthoredProject()!==selected||readSource()!==selectedSource
              ||boundAuthoredSource!==selected||boundSource!==selectedSource||field('binding').value!==selectedBinding
              ||field('actions').value!==selectedActions||field('capacity').value!==selectedCapacity)
            throw new Error('E_NATIVE_RECEIPT_SOURCE_CHANGED: 선택한 글이나 입력 방식이 바뀌었습니다.');
        };
        requireSelection();
        if(!selected||typedBinding(selectedBinding)||!await nativeSourceAvailable())
          throw new Error('E_NATIVE_RECEIPT_UNSUPPORTED: Native에 저장한 논리 입력 완료 기록만 확인할 수 있습니다.');
        requireSelection();
        const verified=originalHost?.finishBarrier?.verifyReceipt
          ?await originalHost.finishBarrier.verifyReceipt()
          :await nativeSourceRequest('logical_verify_receipt',selected,
            {input_request:{binding:JSON.parse(selectedBinding),snapshots:[]}});
        requireSelection();
        if(verified.status!=='REPLAY_VERIFIED'||typeof verified.result_identity!=='string'||!/^sha256:[0-9a-f]{64}$/u.test(verified.result_identity))
          throw new Error('E_NATIVE_RECEIPT_REJECTED: 완료 기록의 재현을 확인하지 못했습니다.');
        field('feedback').textContent='재현 확인: 저장한 완료 기록과 원래 결과가 같습니다. 현재 실행·세계·입력은 바꾸지 않았습니다.';
        field('result').textContent=JSON.stringify({status:verified.status,result_identity:verified.result_identity},null,2);
      } else if (action === 'stop-recording') {
        await pauseAndSettle(); unchanged();
        if (!host) throw new Error('E_LOGICAL_INPUT_SESSION: 먼저 새로 시작하세요.');
        const token = generation;
        const record = await host.stopRecording();
        if (token !== generation) return;
        unchanged();
        const url = URL.createObjectURL(new Blob([Uint8Array.from(record.tape_bytes)], {type:'application/octet-stream'}));
        const link = document.createElement('a'); link.href = url; link.download = `input-v3-${record.outcome.toLowerCase()}.bin`; link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000); show(record.summary);
        field('feedback').textContent=record.outcome==='ABORTED'
          ?host.nativeStopStored
            ?'실패 전 입력과 Native의 실제 실패 기록을 보존했습니다. 성공 기록이 아니며 정상 재생할 수 없습니다.'
            :'실패 전까지 확정된 입력을 파일에 보존했습니다. 성공 기록이 아니며 정상 재생할 수 없습니다. Native 실패 기록은 확인되지 않았습니다.'+(host.nativeStopFailure?' '+host.nativeStopFailure:'')
          :host.nativeStopStored
            ?'미완 기록과 Native 저장 경계를 보존했습니다. 정상 완료나 정상 재생 성공은 아닙니다.'
            :'기록을 명시적으로 중단해 미완 기록 파일로 저장했습니다. 정상 재생할 수 없습니다. 작품 저장은 별도입니다.';
      } else if (action === 'stop') { await close(); show('실행을 닫았습니다.'); }
    } finally { busy = false; onStateChange(); }
  }
  panel.querySelectorAll('[data-action]').forEach(button => button.addEventListener('click', () => {
    execute(button.dataset.action).catch(error => { pause(); show(String(error)); });
  }));
  field('replay').addEventListener('change', async () => {
    if (busy || running) { field('replay').value = ''; show('E_LOGICAL_INPUT_STEP_BUSY: 실행을 닫고 파일을 여세요.'); return; }
    busy = true;
    const allowPartial=field('partial-replay').checked;
    field('partial-replay').disabled=true;
    try {
      const file = field('replay').files[0]; if (!file) return;
      if (file.size > 67108864) throw new Error('E_LOGICAL_INPUT_SIZE: 입력 기록의 크기 한도를 넘었습니다.');
      const replaySource = readSource(), replayBinding = field('binding').value, token = generation;
      const replayAuthored=readExecutionArtifact();
      const requireCurrent = () => {
        if (generation !== token || readSource() !== replaySource || field('binding').value !== replayBinding || readExecutionArtifact()!==replayAuthored || field('partial-replay').checked!==allowPartial) {
          throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 재생 도중 글이나 입력 방식이 바뀌었습니다. 다시 파일을 여세요.');
        }
      };
      const tapeBytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      requireCurrent();
      if (new TextDecoder().decode(Uint8Array.from(tapeBytes.slice(0, 18))) === "DDN_INPUT_TAPE_V2\n") {
        throw new Error("이 웹 화면은 V2 입력 기록을 재생할 수 없습니다. 기록을 만든 프로그램에서 열어 주세요.");
      }
      if(typedBinding(replayBinding)&&replayAuthored)throw new Error('E_MANIPULATION_PROJECT_UNSUPPORTED: 여러 파일 조작 입력은 지원하지 않습니다.');
      const summary = await bridge[typedBinding(replayBinding)?'replayManipulationInput':'replayLogicalInput']({sourceText:replaySource, bindingJson:replayBinding, tapeBytes,authoredProjectJson:replayAuthored,allowPartial});
      requireCurrent();
      // Admit in a private Rust candidate first. Invalid/unchecked Incomplete/Aborted
      // files must not close the user's current VM or clear its scene.
      const committedGeneration=generation+1;
      await close();
      if(generation!==committedGeneration || readSource()!==replaySource || field('binding').value!==replayBinding || readExecutionArtifact()!==replayAuthored || field('partial-replay').checked!==allowPartial) {
        throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 재생 게시 전에 작품이 바뀌었습니다.');
      }
      show(summary);
    } catch (error) { show(String(error)); }
    finally { field('replay').value = ''; field('partial-replay').disabled=false; busy = false; onStateChange(); }
  });
  field('finite-request').addEventListener('change',async()=>{
    if(busy||running){field('finite-request').value='';show('E_LOGICAL_INPUT_STEP_BUSY: 일시정지한 뒤 입력 요청을 여세요.');return;}
    busy=true;
    try{
      const file=field('finite-request').files[0];if(!file)return;
      if(file.size>67108864)throw new Error('E_INPUT_TAPE_V3: 입력 요청 크기 한도를 넘었습니다.');
      const originalSource=readSource(),expectedBinding=field('binding').value,originalProject=readExecutionArtifact(),token=generation;
      const current=()=>{
        if(generation!==token||readSource()!==originalSource||field('binding').value!==expectedBinding||readExecutionArtifact()!==originalProject)
          throw new Error('E_LOGICAL_INPUT_BINDING_CHANGED: 기록 도중 글이나 입력 방식이 바뀌었습니다.');
      };
      const requestJson=await file.text();current();
      const record=await bridge.recordFiniteInput({sourceText:originalSource,requestJson,bindingJson:expectedBinding,
        authoredProjectJson:originalProject,manipulation:typedBinding(expectedBinding)});
      current();
      // No candidate, download or VM replacement escapes an admission error.
      const url=URL.createObjectURL(new Blob([Uint8Array.from(record.tape_bytes)],{type:'application/octet-stream'}));
      const link=document.createElement('a');link.href=url;link.download='input-v3-complete.bin';link.click();
      setTimeout(()=>URL.revokeObjectURL(url),1000);
      field('feedback').textContent='미리 정한 입력 요청의 모든 마디를 기록했습니다. 현재 세계에는 반영하지 않았습니다.';
    }catch(error){field('feedback').textContent=String(error);}
    finally{field('finite-request').value='';busy=false;onStateChange();}
  });
  panel.addEventListener('toggle', () => {
    if (!onPresentation && !panel.open && host) { pause(); host.loseInput('입력 영역을 접었습니다. 새로 시작하세요.'); show('입력 영역을 접어 실행이 중단됐습니다.'); }
  });
  function focusPlaybackInput() {
    const region = inputRegion ?? field('region');
    region.focus();
    if (region.ownerDocument.activeElement === region) return;
    // If the preview cannot take focus, stay in an existing admitted control.
    viewControls.find(control => control?.matches('button:not(:disabled)')
      && control.getClientRects().length)?.focus();
  }
  let courseRecord = null;
  const courseContext = () => ({
    sourceText: readSource(), bindingJson: field('binding').value,
    authoredProjectJson: readExecutionArtifact(), sourceKey: readEditorSourceKey?.(),
  });
  const sameCourse = (context) => coursePlay.active() && ownsCurrentSource()
    && JSON.stringify(context) === JSON.stringify(courseContext());
  async function ensureCourse() {
    if (!coursePlay.active() || busy || running || settling) {
      throw new Error('먼저 현재 실행을 일시정지해 주세요.');
    }
    if (!ownsCurrentSource()) await coursePlay.prepare();
    const context = courseContext();
    if (!sameCourse(context)) throw new Error('현재 작품의 입력을 준비하지 못했습니다.');
    return context;
  }
  async function finishedCourse() {
    const context = await ensureCourse();
    if ((!host || host.stopped) && courseRecord && sameCourse(courseRecord.context)) return courseRecord;
    if (!host || !committedView?.frame) throw new Error('행동을 한 마디 이상 실행해 주세요.');
    unchanged();
    const token = generation;
    const record = await host.seal();
    if (token !== generation || !sameCourse(context)) throw new Error('기록하는 동안 작품이 바뀌었습니다.');
    if (host.finishNotice?.excluded_input_count !== '0') {
      throw new Error('아직 계산하지 않은 입력이 있어 다시 틀 수 없습니다.');
    }
    courseRecord = {context, bytes: Uint8Array.from(record.tape_bytes), summary: record.summary};
    return courseRecord;
  }
  async function playCourseRecording(context, bytes, recorded) {
    const token = generation;
    const result = await bridge.replayLogicalInput({...context, tapeBytes: bytes, allowPartial:false});
    if (token !== generation || !sameCourse(context)) throw new Error('재생하는 동안 작품이 바뀌었습니다.');
    if (!Number.isSafeInteger(result.madi_count) || result.madi_count < 1
        || !/^blake3:[0-9a-f]{64}$/.test(result.state_hash ?? '')
        || (recorded && (result.state_hash !== recorded.state_hash || result.madi_count !== recorded.madi_count))) {
      throw new Error('기록과 같은 마지막 상태를 확인하지 못했습니다.');
    }
    // Complete-only replay has already checked every original input and accepted
    // world digest in Rust, including a file opened in a fresh browser.
    const message = '같은 결과 · ' + result.madi_count + '마디';
    show({...result,replay_notice:message});
    return {message, result};
  }
  const coursePad = coursePlay && mountCoursePlay({
    anchor: coursePlay.anchor, canvas: inputRegion, active: coursePlay.active, reveal: coursePlay.reveal,
    actionLabel: coursePlay.actionLabel,
    step: async key => {
      const context = await ensureCourse();
      if (!host || host.stopped || host.failure) await execute('start');
      if (!sameCourse(context)) throw new Error('실행을 준비하는 동안 작품이 바뀌었습니다.');
      const channel = host.keyToChannel.get(key);
      if (channel) host.activateControl(channel);
      else if (!['Enter', ' '].includes(key)) throw new Error('이 작품은 해당 방향을 받지 않습니다.');
      const result = await execute('step');
      if (!sameCourse(context)) throw new Error('계산하는 동안 작품이 바뀌었습니다.');
      return '마디 ' + result.frame.input.madi + ' 계산을 마쳤어요.';
    },
    replay: async () => {
      const record = await finishedCourse();
      return (await playCourseRecording(record.context, record.bytes, record.summary)).message;
    },
    save: async () => {
      const record = await finishedCourse();
      const url = URL.createObjectURL(new Blob([record.bytes], {type:'application/octet-stream'}));
      const link = document.createElement('a');
      link.href = url; link.download = 'input-v3-complete.bin'; link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      return '입력 기록을 내려받았어요.';
    },
    open: async file => {
      if (file.size > 67108864) throw new Error('입력 기록의 크기 한도를 넘었습니다.');
      if (host && !host.stopped) throw new Error('현재 판을 마치거나 닫은 뒤 기록을 열어 주세요.');
      const context = await ensureCourse();
      const token = generation;
      const bytes = new Uint8Array(await file.arrayBuffer());
      if (token !== generation || !sameCourse(context)) throw new Error('기록을 읽는 동안 작품이 바뀌었습니다.');
      if (new TextDecoder().decode(bytes.slice(0, 18)) === "DDN_INPUT_TAPE_V2\n") {
        throw new Error("이 웹 화면은 V2 입력 기록을 재생할 수 없습니다. 기록을 만든 프로그램에서 열어 주세요.");
      }
      const {message, result} = await playCourseRecording(context, bytes, null);
      courseRecord = {context, bytes, summary:result};
      return message;
    },
  });
  panel.logicalExecution = {
    refreshCoursePlay: () => coursePad?.refresh(),
    closeViewDialog(dialog) {
      // Closing an admitted view drawer is a deliberate local focus transfer,
      // not loss of world input. Detach only across this synchronous UI move;
      // real blur/pagehide/visibility loss still aborts the logical run.
      const retained=host,target=inputRegion??field('region');
      if(!retained){dialog.close();return;}
      retained.detach?.();
      try{dialog.close();focusPlaybackInput();}
      finally{retained.attach(target,{controls:[...playbackControls,...viewControls,
        panel.querySelector('summary'),panel.querySelector('[data-action="seal"]'),field('value-controls'),
        field('advanced').querySelector(':scope > summary'),panel.querySelector('[data-action="recover-finish"]'),
        ...(inputRegion?[field('region')]:[])]});}
    },
    async captureStorageContext() {
      if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판의 입력 실행은 Native 세계 저장이 아닙니다. 원문 저장을 사용하세요.');
      await pauseAndSettle();
      if(!session||!authoredSource||!host||host.failure||typedBinding(bindingJson))
        throw new Error('E_PROJECT_RUNTIME_LOGICAL: 정상 논리 입력 프로젝트 실행이 필요합니다.');
      unchanged();
      if(host.events.length||host?.clock?.pending.length||host.inFlight)throw new Error('E_LOGICAL_INPUT_PENDING: 전달하지 않은 입력을 먼저 한 마디 처리하세요.');
      const retained=session,token=generation,position=host.madi;
      const held=JSON.stringify(host.held);
      const requireCurrent=()=>{
        unchanged();
        if(token!==generation||session!==retained||running||host?.failure||host?.madi!==position
          ||host?.events.length||host?.clock?.pending.length||host?.inFlight||JSON.stringify(host?.held)!==held)
          throw new Error('E_PROJECT_RUNTIME_CHANGED: 저장 중 입력이나 실행이 바뀌었습니다.');
      };
      return {unchanged:requireCurrent,rememberNativeCheckpoint(value){
        requireCurrent();
        if(value?.kind!=='native_logical_world'||!value.summary)throw new Error('E_NATIVE_SOURCE_LOGICAL_SAVE_MISMATCH');
        nativeCheckpointSummary=stableCheckpoint(value.summary);
      },async export(parent,revision){
        requireCurrent();const artifact=await retained.exportSavedProjectArtifact(parent,revision);requireCurrent();
        const checkpoint=await retained.exportProjectCheckpoint(parent,revision);requireCurrent();
        return {artifact,checkpoint};
      },summary:()=>retained.summary(),async inputRequest(){
        requireCurrent();const summary=await retained.summary();requireCurrent();
        // A later planar view does not replace earlier committed scene history.
        checkSpace3WorldSave(summary, {observedHistory:observedSpace3});
        if(!Array.isArray(summary.frames)||summary.outcome==='ABORTED'||summary.madi_count!==summary.frames.length)
          throw new Error('E_NATIVE_SOURCE_LOGICAL_INPUTS: 정상 처리한 논리 입력만 저장할 수 있습니다.');
        return {binding:JSON.parse(bindingJson),snapshots:structuredClone(summary.frames.map(frame=>frame.input))};
      }};
    },
    storageInputBinding(){
      if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판의 입력 실행은 Native 세계 저장이 아닙니다. 원문 저장을 사용하세요.');
      if(!boundAuthoredSource||readAuthoredProject()!==boundAuthoredSource||readSource()!==boundSource||typedBinding(field('binding').value))
        throw new Error('E_PROJECT_RUNTIME_LOGICAL: 현재 작품에서 쓸 입력 방식을 먼저 선택하세요.');
      return JSON.parse(field('binding').value);
    },
    async prepareStoredCheckpoint(record) {
      if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판에 저장 세계를 자동 복원하지 않습니다.');
      // Expected binding belongs to the selected project, never to the capsule.
      const selectedSource=readSource(),selectedAuthored=readAuthoredProject()||null;
      const selectedBinding=field('binding').value,selectedActions=field('actions').value,selectedCapacity=field('capacity').value;
      const token=generation;
      const previousSession=session,previousHost=host,previousMadi=host?.madi;
      const previousHeld=JSON.stringify(host?.held);
      if(!selectedAuthored||!selectedBinding||typedBinding(selectedBinding)
        ||selectedSource!==boundSource||selectedAuthored!==boundAuthoredSource)
        throw new Error('E_PROJECT_RUNTIME_LOGICAL: 현재 작품에서 쓸 입력 방식을 먼저 선택하세요.');
      const requireCurrent=()=>{
        if(token!==generation||session!==previousSession||host!==previousHost||host?.madi!==previousMadi
          ||running||host?.inFlight||host?.events.length||host?.clock?.pending.length||host?.failure||JSON.stringify(host?.held)!==previousHeld
          ||readSource()!==selectedSource||(readAuthoredProject()||null)!==selectedAuthored
          ||field('binding').value!==selectedBinding||field('actions').value!==selectedActions||field('capacity').value!==selectedCapacity)
          throw new Error('E_PROJECT_RUNTIME_CHANGED: 복원 중 작품이나 입력 방식이 바뀌었습니다.');
      };
      const bytes=hex=>Uint8Array.from(hex.match(/../g)??[],pair=>parseInt(pair,16));
      const nativeSummary=record.native_logical_summary;
      const candidate=await bridge.createLogicalSession({sourceText:selectedSource,bindingJson:selectedBinding,authoredProjectJson:selectedAuthored,
        ...(nativeSummary?{}:{savedCheckpoint:{artifact_text:record.artifact_text,checkpoint_bytes:record.checkpoint_bytes,
          parent_bytes:bytes(record.parent_hex),revision_bytes:bytes(record.revision_hex)}})});
      try {
        let replayObservedSpace3 = false;
        if(nativeSummary){
          if(!Array.isArray(nativeSummary.frames)||nativeSummary.outcome==='ABORTED'||nativeSummary.frames.length!==nativeSummary.madi_count)
            throw new Error('E_NATIVE_SOURCE_LOGICAL_INPUTS: 검증된 Native 입력 이력이 필요합니다.');
          // This is a fresh WASM presentation replay, never a conversion of
          // Native receipt history into a browser checkpoint/Native permit.
          for(const frame of nativeSummary.frames){
            requireCurrent();
            const frameResult = await candidate.step(frame.input);
            replayObservedSpace3 ||= hasObservedSpace3(frameResult);
          }
        }
        requireCurrent();const summary=await candidate.summary();requireCurrent();
        if(nativeSummary){
          const stable=value=>JSON.stringify(value,(_key,part)=>part&&typeof part==='object'&&!Array.isArray(part)
            ?Object.fromEntries(Object.entries(part).sort(([a],[b])=>a<b?-1:a>b?1:0)):part);
          if(stable(summary)!==stable(nativeSummary))throw new Error('E_NATIVE_SOURCE_LOGICAL_REPLAY_MISMATCH: Native와 화면의 입력·세계·출력이 다릅니다. 기존 화면을 보존했습니다.');
        }
        const displaySummary=await candidate.summary({includeView:true});requireCurrent();
        const binding=JSON.parse(selectedBinding),last=summary.frames?.at(-1)?.input;
        if(!last||summary.outcome==='ABORTED'||last.madi+1!==summary.madi_count)
          throw new Error('E_PROJECT_RUNTIME_LOGICAL: 완료된 마디와 실제 입력이 필요합니다.');
        const nextHost=new TimedInput({session:candidate,channels:binding.channels,initialHeld:last.held,
          actionMap:JSON.parse(selectedActions),maxEvents:Number(selectedCapacity),nextMadi:summary.madi_count,
          finishBarrier:createNativeLogicalFinishBarrier({authored:selectedAuthored,binding,onCheckpoint:onNativeCheckpoint,checkpointMatches,
            onProgress:message=>{if(session===candidate&&host===nextHost)field('feedback').textContent=message;},unchanged:()=>{
            unchanged();if(session!==candidate||host!==nextHost)
              throw new Error('E_NATIVE_FINISH_SESSION_CHANGED: 다시 연 기록 생산자가 바뀌었습니다.');
          }})});
        return {summary,close:()=>candidate.close(),publish:()=>{
          requireCurrent();
          if(running||host?.inFlight||host?.events.length||host?.clock?.pending.length)
            throw new Error('E_LOGICAL_INPUT_PENDING: 현재 실행을 일시정지하고 입력 처리를 마치세요.');
          nextHost.attach(inputRegion??field('region'),{controls:[...playbackControls,...viewControls,
            panel.querySelector('summary'),field('advanced').querySelector(':scope > summary'),panel.querySelector('[data-action="seal"]'),field('value-controls'),
            panel.querySelector('[data-action="verify-receipt"]'),
            panel.querySelector('[data-action="recover-finish"]'),
            panel.querySelector('[data-action="new-record"]'),
            ...(inputRegion?[field('region')]:[])]});
          const old=session;host?.detach?.();pause();generation++;
          source=selectedSource;authoredSource=selectedAuthored;bindingJson=selectedBinding;
          actionsJson=selectedActions;capacityText=selectedCapacity;session=candidate;host=nextHost;
          observedSpace3 = replayObservedSpace3 || hasObservedSpace3(summary);
          nativeCheckpointSummary=nativeSummary?stableCheckpoint(summary):null;
          renderValueControls(binding);show(displaySummary);onStateChange();
          return old?.close();
        }};
      }catch(error){await candidate.close();throw error;}
    },
    async exportSavedProjectArtifact(parent,revision) {
      if(editorSource)throw new Error('E_LOGICAL_EDITOR_SOURCE_ONLY: 편집판의 입력 실행은 Native 세계 저장이 아닙니다. 원문 저장을 사용하세요.');
      await pauseAndSettle();
      if(!session || !authoredSource || host?.failure)throw new Error('E_PROJECT_RUNTIME_LOGICAL: 정상 프로젝트 실행을 먼저 시작하세요.');
      unchanged();const token=generation;
      const artifact=await session.exportSavedProjectArtifact(parent,revision);
      unchanged();
      if(token!==generation)throw new Error('E_PROJECT_RUNTIME_CHANGED: 저장 중 실행이 바뀌었습니다.');
      return artifact;
    },
    editorSnapshot:()=>editorEvidence?structuredClone(editorEvidence):null,
    async resetForProject() {
      await close();
      boundSource = null; boundStandaloneContext = null; source = ''; bindingJson = ''; actionsJson = ''; capacityText = '';
      authoredSource = null; boundAuthoredSource = null; editorSource=null;panel.dataset.executionKind='not_selected';editorEvidence=null;
      panel.querySelector('[data-action="verify-receipt"]').hidden=true;
      panel.querySelector('[data-action="recover-finish"]').hidden=true;
      panel.querySelector('[data-action="new-record"]').hidden=true;
      for (const name of ['binding','actions','capacity','replay','finite-request']) field(name).value = '';
      field('partial-replay').checked=false;
      field('partial-replay').disabled=false;
      field('contract-summary').textContent = '입력 방식을 선택하지 않았습니다.';
      field('result').textContent = ''; field('feedback').textContent = '';
      panel.open = false;
      panel.closest('dialog')?.close();
      onStateChange();
    },
    receiveValue(channel,payload) {
      if(!host)throw new Error('E_MANIPULATION_SESSION: ▶로 조작 실행을 먼저 시작하세요.');
      host.receiveValue(channel,payload);
    },
    async selectContract({bindingJson,actionsJson,capacity,reveal=true,trial=null}) {
      await close();
      field('binding').value=bindingJson;
      field('actions').value=actionsJson;
      field('capacity').value=String(capacity);
      panel.open=reveal;
      await execute('bind-source');
      dropTrial = trial === 'drop' && ownsCurrentSource();
      // Binding renders the controls before the trial is confirmed.
      sourceTrial = dropTrial || (trial === 'source' && ownsCurrentSource());
      if (sourceTrial) renderValueControls(JSON.parse(field('binding').value));
    },
    ownsCurrentSource,
    ownsBoundStandaloneSource: () => boundStandaloneContext!==null && ownsCurrentSource(),
    contextChanged() {
      if(boundSource===null || ownsCurrentSource())return Promise.resolve();
      const pending=close(),closedGeneration=generation;
      boundSource=null;boundStandaloneContext=null;boundAuthoredSource=null;editorSource=null;
      field('feedback').textContent='원문·의존 파일이 바뀌어 이전 입력 실행과 표시를 폐기했습니다. 명시 실행하세요.';
      if(editorEvidence){editorEvidence.currentEditorDifferent=true;field('result').textContent=JSON.stringify(editorEvidence,null,2);}
      return pending.catch(error=>{if(generation===closedGeneration)throw error;});
    },
    status: () => ({ running, temporary:Boolean(editorSource), busy:busy || settling, started: Boolean(host), failed: Boolean(host?.failure) }),
    async command(action,early=[]) {
      if (!onPresentation) panel.open = true;
      try {
        // Move focus within the admitted region before disabling a clicked
        // playback button; disabling a focused node may emit focusout(null).
        if (host) focusPlaybackInput();
        if (action === 'primary') {
          if (host?.stopped) throw new Error('E_INPUT_RECORDING_STOPPED: 기록을 중단했습니다. 새로 시작하거나 저장된 작품을 다시 여세요.');
          if (running) return await execute('pause');
          requireOpenPlay();
          if (sourceTrial && inputRegion) startingDrop = early;
          if (!host || host.failure) await execute('start');
          if (inputRegion) focusPlaybackInput();
          else field('canvas').hidden ? field('region').focus() : field('canvas').focus();
          if (startingDrop) {
            for (const [event,released] of startingDrop) host.receive(event,released);
            startingDrop = null;
          }
          await execute('play');
        } else if(action==='step' && !host && ownsCurrentSource()) {
          const committed=await execute('start');
          if(inputRegion)focusPlaybackInput();
          // A protected Native new run has already committed its first empty tick.
          if(committed===0)await execute('step');
        } else await execute(action);
      } catch (error) { pause(); show(String(error)); }
      finally { startingDrop = null; onStateChange(); }
    },
  };
  if (playbackControls.length) {
    for (const action of ['start','play','pause','step','stop']) panel.querySelector(`[data-action="${action}"]`).hidden = true;
  }
  return panel;
}
