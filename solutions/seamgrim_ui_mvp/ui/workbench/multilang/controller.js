// 다국어 소비자. parser/registry/type/identity/저장 wire를 정의하지 않는다.
// runtimeBridge는 기존 RuntimeBridge 메서드를 그대로 사용한다.
// persistence는 dev가 기존 원문 저장/열기에 결속해야 하는 소비자 콜백이다.
import {copyRoles, commonRolesFor} from "../../runtime/role_evidence.mjs";
const SCHEMA = 'ddn.source_analysis_snapshot.candidate.v1';
const clone = value => structuredClone(value);
const validDocument = doc => doc && typeof doc.sourceText === 'string'
  && typeof doc.path === 'string' && doc.path.length > 0
  && (doc.sourceProfileIdentity === null || typeof doc.sourceProfileIdentity === 'string');

export function createMultilangController({runtimeBridge, persistence = null} = {}) {
  const slots = {ko: slot(), ja: slot()};
  const listeners = new Set();
  const pendingOperations = new WeakMap();
  let locale = 'ko';
  let disposed = false;
  function slot() { return {generation:0, documentEpoch:0, status:'idle', document:null,
    analysis:null, result:null, preparation:null, savedReceipt:null, error:null, executionDiagnostic:null, busy:false}; }
  function current(language) {
    if (disposed) throw new Error('닫힌 다국어 패널입니다.');
    if (!Object.hasOwn(slots, language)) throw new TypeError('원문 말씨는 ko/ja만 지원합니다.');
    return slots[language];
  }
  function snapshot() {
    const view = clone({locale, slots, comparison:slots.ko.document?.limitedRole ? 'limited_callable' : 'supplier_required'});
    for (const key of Object.keys(slots)) copyRoles(slots[key].result, view.slots[key].result);
    for (const item of Object.values(view.slots)) {
      // receipt 호환 읽기는 재열기 위치만 뜻한다. 현재 원문/분석/저장 성공을 나타내지 않는다.
      item.receipt = item.savedReceipt?.receipt ?? null;
      const saved = item.savedReceipt?.document;
      item.savedContentMatches = Boolean(saved && item.document
        && saved.sourceText === item.document.sourceText && saved.path === item.document.path
        && saved.sourceProfileIdentity === item.document.sourceProfileIdentity);
    }
    return view;
  }
  function notify() { for (const listener of listeners) listener(snapshot()); }
  function setDocument(language, document, {recheckOnly = false, replaceDocument = false} = {}) {
    const item = current(language);
    if (!validDocument(document)) throw new TypeError('원문, 파일 경로, 명시한 실행 규칙이 필요합니다.');
    if (typeof recheckOnly !== 'boolean') throw new TypeError('재검사 선택은 참/거짓이어야 합니다.');
    if (typeof replaceDocument !== 'boolean' || (replaceDocument && recheckOnly)) {
      throw new TypeError('새 문서 교체는 참/거짓이며 재검사와 함께 지정할 수 없습니다.');
    }
    if (recheckOnly && (!item.document || document.sourceText !== item.document.sourceText
        || document.path !== item.document.path
        || document.sourceProfileIdentity !== item.document.sourceProfileIdentity)) {
      throw new Error('새 자료로 다시 검사하려면 원문, 경로, 실행 규칙이 같아야 합니다.');
    }
    // 진행 중 save/open 콜백의 실제 부작용은 취소할 수 없다. 중복 요청은 계속 잠근다.
    // 외부 profile/DDL/의존 변경은 host가 명시 통지한다. receipt는 재열기 위치일 뿐 분석 유효성 아님.
    // 같은 칸의 편집은 저장본을 보존한다. host의 작품 전환은 같은 경로라도 replaceDocument:true다.
    const replacement = replaceDocument || !item.document || document.path !== item.document.path
      || document.sourceProfileIdentity !== item.document.sourceProfileIdentity;
    Object.assign(item, {generation:item.generation + 1, document:clone(document),
      documentEpoch:item.documentEpoch + (replacement ? 1 : 0),
      analysis:null, result:null, preparation:null, savedReceipt:replacement ? null : item.savedReceipt,
      error:null, executionDiagnostic:null, status:recheckOnly ? 'recheck_required' : 'edited'});
    // The consumer depends on this exact original, including A -> B -> A edits.
    if (language === 'ko' && (document.limitedRole || item.document?.limitedRole)
        && slots.ja.document?.limitedRole) {
      const consumer = slots.ja;
      Object.assign(consumer,{generation:consumer.generation+1,analysis:null,result:null,
        preparation:null,error:null,executionDiagnostic:null,status:'recheck_required'});
    }
    notify();
  }
  function clearDocument(language, {invalidatePending = false} = {}) {
    const item=current(language);
    if (typeof invalidatePending !== 'boolean') throw new TypeError('invalidatePending must be boolean');
    if (item.busy && !invalidatePending) throw new Error('진행 중인 문서를 교체할 수 없습니다.');
    pendingOperations.delete(item);
    Object.assign(item,slot(),{generation:item.generation+1,documentEpoch:item.documentEpoch+1});notify();
  }
  async function perform(language, pending, operation, {allowEmpty = false} = {}) {
    const item = current(language);
    if (item.busy) return {status:'busy'};
    if (!item.document || (!allowEmpty && item.document.sourceText.length === 0)) return {status:'empty'};
    const generation = item.generation;
    const documentEpoch = item.documentEpoch;
    const document = clone(item.document);
    const operationToken = {};
    pendingOperations.set(item, operationToken);
    item.busy = true; item.status = pending; item.error = null; item.executionDiagnostic = null;
    // A new explicit execution replaces the prior attempt's visible output.
    // Save/reopen do not erase an unrelated completed execution.
    if (pending === 'running') item.result = null;
    notify();
    const fresh = () => !disposed && item.generation === generation;
    try {
      const answer = await operation(document, generation, item);
      // 저장만 과거 세대의 성공을 보관한다. 현재 원문·분석은 건드리지 않고 문서 교체면 버린다.
      const retained = !disposed && item.documentEpoch === documentEpoch && typeof answer.retainSaved === 'function';
      if (retained) answer.retainSaved(item);
      if (!fresh()) return {status:retained ? 'saved_previous' : 'stale'};
      if (answer.commit) answer.commit(item);
      item.status = answer.status;
      return {status:answer.status};
    } catch (error) {
      if (!fresh()) return {status:'stale'};
      item.status = ['unsupported','supply_missing'].includes(error?.presentationStatus) ? error.presentationStatus : 'failed';
      item.error = String(error?.message ?? error);
      // Worker supplies this machine diagnostic from the same failed request.
      // It remains separate from SourceAnalysis and from translated guidance.
      let diagnostic = error?.diagnostic;
      // Authored update/prepare already returns ExecutionDiagnostic JSON on its
      // existing machine wire. Consume only that whole-project checking reply;
      // never extract positions from prose, saved replies, or a later analysis.
      if (!diagnostic && pending === 'checking' && document.projectPreparation === true
          && typeof error?.message === 'string') {
        try {
          const value = JSON.parse(error.message);
          if (error.code == null || error.code === value?.code) diagnostic = value;
        } catch { /* Legacy/non-machine failures keep their original message. */ }
      }
      if (['checking', 'running'].includes(pending) && diagnostic && typeof diagnostic === 'object'
          && /^E_[A-Z0-9_]+$/u.test(diagnostic.code) && typeof diagnostic.message === 'string'
          && typeof diagnostic.phase === 'string' && typeof diagnostic.source_path === 'string'
          && Object.hasOwn(diagnostic, 'source_span')) {
        const source = diagnostic.source_path === document.path ? document.sourceText
          : document.projectPreparation === true ? runtimeBridge.readOtherSource?.(document, diagnostic.source_path) : null;
        const span = diagnostic.source_span;
        const byteLength = typeof source === 'string' ? new TextEncoder().encode(source).length : -1;
        // Some same-attempt product refusals have no source location. Preserve that absence.
        if ((span === null && (byteLength >= 0 || diagnostic.source_path === '')) || (Number.isSafeInteger(span?.start) && Number.isSafeInteger(span?.end)
            && span.start >= 0 && span.end >= span.start && span.end <= byteLength)) {
          item.executionDiagnostic = clone(diagnostic);
        }
      }
      return {status:item.status};
    } finally {
      // A detached request must not clear a newer project's pending operation.
      if (pendingOperations.get(item) === operationToken) {
        pendingOperations.delete(item);
        item.busy = false;
        if (!disposed) notify();
      }
    }
  }
  function analyze(language) {
    const item = current(language);
    if (!item.busy) {
      item.analysis=null;item.result=null;item.preparation=null;
      // Explicit re-registration can issue a new owner binding even with identical bytes.
      if(language==='ko' && item.document?.limitedRole==='original' && slots.ja.document?.limitedRole) {
        Object.assign(slots.ja,{generation:slots.ja.generation+1,analysis:null,result:null,
          preparation:null,error:null,executionDiagnostic:null,status:'recheck_required'});
      }
    }
    return perform(language, 'checking', async (document, generation) => {
      if (document.projectPreparation === true) {
        if (typeof runtimeBridge?.prepareSelectedProject !== 'function') return {status:'supply_missing'};
        const prepared=clone(await runtimeBridge.prepareSelectedProject({document:clone(document),generation}));
        if (!prepared || typeof prepared.sourceArtifactText!=='string' || !prepared.sourceArtifactText) {
          throw new Error('E_MULTILANG_PREPARED_SOURCE_REQUIRED: 실제 작품 준비 응답이 필요합니다.');
        }
        return {status:'prepared',commit:target=>{target.preparation=prepared;target.analysis=null;target.result=null;}};
      }
      if (document.limitedRole) {
        const original=slots.ko.preparation;
        const operation=document.limitedRole==='original' ? runtimeBridge?.prepareLimitedOriginal
          : runtimeBridge?.prepareLimitedConsumer;
        if (typeof operation!=='function') return {status:'supply_missing'};
        if (document.limitedRole==='consumer' && !original) return {status:'original_required'};
        const prepared=clone(await operation({document:clone(document),generation,original:clone(original)}));
        if (!prepared || typeof prepared.sourceArtifactText!=='string' || !prepared.sourceArtifactText) {
          throw new Error('E_MULTILANG_PREPARED_SOURCE_REQUIRED: 실제 제품 준비 응답이 필요합니다.');
        }
        // Product preparation is not a fabricated SourceAnalysisSnapshot.
        return {status:'prepared',commit:target=>{target.preparation=prepared;target.analysis=null;target.result=null;}};
      }
      if (!document.sourceProfileIdentity || typeof runtimeBridge?.sourceAnalysis !== 'function') {
        return {status:'supply_missing'};
      }
      const answer = clone(await runtimeBridge.sourceAnalysis({source_text:document.sourceText,
        path:document.path, source_profile_identity:document.sourceProfileIdentity,
        analysis_generation:generation}));
      // 분석 결과의 identity는 생산자 값만 보존한다. 한·일 identity 일치 요구 없음.
      if (answer.schema !== SCHEMA || answer.analysis_generation !== generation
          || answer.source_profile_identity !== document.sourceProfileIdentity
          || typeof answer.source_revision_identity !== 'string' || !answer.source_revision_identity
          || !['ACCEPTED','REJECTED','UNSUPPORTED'].includes(answer.outcome) || !Array.isArray(answer.diagnostics)
          || (answer.outcome === 'ACCEPTED' && answer.diagnostics.some(d => d.severity === 'error'))) {
        throw new Error('검사 결과의 판본, 편집 시점, 실행 규칙 또는 상태가 맞지 않습니다.');
      }
      return {status:answer.outcome === 'ACCEPTED' ? 'accepted' : answer.outcome === 'UNSUPPORTED' ? 'unsupported' : 'rejected',
        commit:item => { item.analysis = answer; item.result = null; }};
    });
  }
  function run(language) {
    const item = current(language);
    if (item.document?.limitedRole==='original') return Promise.resolve({status:'original_registered'});
    if (item.document?.projectPreparation === true ? !item.preparation : item.document?.limitedRole ? !item.preparation : item.analysis?.outcome !== 'ACCEPTED') {
      return Promise.resolve({status:'analysis_required'});
    }
    return perform(language, 'running', async document => {
      if (document.projectPreparation === true) {
        if (typeof runtimeBridge?.runSelectedProject !== 'function') return {status:'supply_missing'};
        const result=clone(await runtimeBridge.runSelectedProject({document:clone(document),preparation:clone(item.preparation)}));
        return {status:'completed',commit:target=>{target.result=result;}};
      }
      if (document.limitedRole==='consumer') {
        if (typeof runtimeBridge?.runLimitedConsumer!=='function') return {status:'supply_missing'};
        const result=clone(await runtimeBridge.runLimitedConsumer({document:clone(document),preparation:clone(item.preparation)}));
        return {status:'completed',commit:target=>{target.result=result;}};
      }
      if (typeof runtimeBridge?.runSummaryWithSourceProfile !== 'function') return {status:'supply_missing'};
      const answer = await runtimeBridge.runSummaryWithSourceProfile({sourceText:document.sourceText,
        sourcePath:document.path, requestedTicks:1, sourceProfileIdentity:document.sourceProfileIdentity,
        includeExecutionRoles:true});
      const result = copyRoles(answer, clone(answer));
      // completed는 응답 수신 표시다. runtime 결과나 typed 실패값을 성공으로 재분류하지 않는다.
      return {status:'completed', commit:target => { target.result = result; }};
    });
  }
  function save(language) {
    if (current(language).document?.limitedRole) return Promise.resolve({status:'unsupported'});
    return perform(language, 'saving', async (document, generation, item) => {
      const documentEpoch = item.documentEpoch;
      if (typeof persistence?.saveDocument !== 'function') return {status:'supply_missing'};
      const receipt = clone(await persistence.saveDocument(clone(document)));
      if (receipt == null) throw new Error('원문 저장 응답이 없습니다.');
      return {status:receipt.recheckRequired===true?'recheck_required':'saved', commit:target=>{
        if(receipt.recheckRequired===true){target.analysis=null;target.result=null;target.preparation=null;}
      }, retainSaved:target => {
        target.savedReceipt = {receipt, generation, documentEpoch, document:clone(document)};
      }};
    });
  }
  async function reopen(language) {
    const item = current(language);
    if (item.savedReceipt === null) return {status:'save_required'};
    const receipt = clone(item.savedReceipt.receipt);
    let reopened = null;
    let openedGeneration = null;
    const answer = await perform(language, 'reopening', async () => {
      if (typeof persistence?.openDocument !== 'function') return {status:'supply_missing'};
      reopened = clone(await persistence.openDocument(receipt));
      if (!validDocument(reopened)) throw new Error('저장본에 원문, 파일 경로 또는 실행 규칙이 빠져 있습니다.');
      return {status:'edited', commit:target => {
        target.document = reopened; target.generation += 1;
        openedGeneration = target.generation;
        target.analysis = null; target.result = null; target.preparation = null; target.error = null; target.executionDiagnostic = null;
      }};
    }, {allowEmpty:true});
    // 재열기만으로 실행하지 않는다. 이전 분석은 폐기하고 공통 생산자에게 새로 검사한다.
    if (answer.status === 'edited' && !disposed && item.generation === openedGeneration) return analyze(language);
    return answer;
  }
  return Object.freeze({snapshot, commonRolesFor, setDocument, clearDocument, analyze, run, save, reopen,
    setLocale(value) {
      if (!['ko','ja'].includes(value)) throw new TypeError('표시 언어는 ko/ja만 지원합니다.');
      locale = value; notify();
    },
    subscribe(listener) { listeners.add(listener); listener(snapshot()); return () => listeners.delete(listener); },
    dispose() { disposed = true; listeners.clear(); },
  });
}
