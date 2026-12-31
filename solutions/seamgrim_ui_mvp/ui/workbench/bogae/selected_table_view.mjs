import {readXyPointLinks, pickXyPointLinks} from './xy/xy_point_links.mjs';
import {bindObservation, markObservation, markPoint} from './observation_link.mjs';
import {observationCellDisplay, observationRowsForDisplay} from '../authored_bogae_renderer.js';

const schema = 'ddn.public_observation_table_projection.v2';
const cellStates = new Set(['present', 'gap', 'missing', 'pruned']);
const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const rawText = value => value === undefined ? '미공급' : JSON.stringify(value, null, 2);

// Display admission only, never a scene validator/sealer or an observation
// table producer. Keep authored plane coordinates distinct from world units,
// persistent objects, trajectories and sample identities.
function inspectScene(view) {
  if (view?.kind !== 'scene') return null;
  const raw = value => typeof value === 'string' && value.length <= 20
    && /^-?(?:0|[1-9]\d*)$/.test(value)
    && BigInt(value) >= -9223372036854775808n && BigInt(value) <= 9223372036854775807n;
  const pair = value => Array.isArray(value) && value.length === 2 && value.every(raw);
  const supported = view.spatial_profile === 'plane2'
    && view.coordinate_encoding === 'fixed64_raw_decimal.v1'
    && pair(view.horizontal) && pair(view.vertical) && Array.isArray(view.elements)
    && view.elements.every(element => object(element) && (
      element.kind === 'circle' ? pair(element.center) && raw(element.radius)
      : element.kind === 'polygon' ? Array.isArray(element.vertices) && element.vertices.every(pair)
      : element.kind === 'text' ? pair(element.position) && typeof element.content === 'string'
      : false));
  return {kind: supported ? 'ready' : 'unsupported',
    message: supported ? '공급된 장면 좌표와 모양입니다.' : '이 장면의 좌표 표시를 지원하지 않습니다. 공급 원문을 확인하세요.'};
}

// Renderability only. Registration, observation ownership and sealing belong
// to the producer. In particular, the global full table is never a fallback.
function inspect(state) {
  const projection = state?.bogae_projection;
  if (!projection) return {kind: 'not_produced', message: '표 관측 공급 대기 · NOT_PRODUCED'};
  if (projection.status !== 'ready' || projection.diagnostic != null) {
    const rejected = projection.diagnostic != null || ['rejected', 'invalid', 'failed', 'error'].includes(projection.status);
    return {kind: rejected ? 'rejected' : 'unsupported',
      message: `공급 상태: ${projection.status ?? '미공급'} · ${rejected ? '거부된 관측' : '표시 미지원'}`,
      diagnostic: projection.diagnostic};
  }
  if (!Array.isArray(projection.candidates) || projection.candidates.length !== 1)
    return {kind: 'unsupported', message: '하나의 보기 후보가 필요합니다. · 표시 미지원'};
  const candidate = projection.candidates[0], artifact = candidate?.artifact;
  const views = [{scope: 'primary', label: '기본 보기', view: artifact?.view, resolvedMadi: artifact?.resolved_madi,
    timePolicy: artifact?.time_policy, ...inspectView(artifact?.view)}];
  if (artifact?.relations != null && !Array.isArray(artifact.relations))
    views.push({scope: 'relation', label: '관계 자료', kind: 'unsupported', message: '관계 자료 구조를 표시할 수 없습니다.'});
  else for (const [index, relation] of (artifact?.relations ?? []).entries()) {
    // Keep an unsupplied or unsupported owner visible alongside supported
    // views. Dropping it would make partial delivery look wholly supported.
    const outcome = !object(relation)
      ? {kind: 'unsupported', message: '관계 자료 구조를 표시할 수 없습니다.'}
      : relation.view == null
        ? {kind: 'not_produced', message: '이 관계의 보기가 아직 공급되지 않았습니다. · NOT_PRODUCED', diagnostic: relation.diagnostic}
        : inspectView(relation.view);
    views.push({scope: 'relation', label: `관계 보기: ${relation?.authored_name ?? relation?.kind ?? '이름 미공급'}`,
      index, relation, view: relation?.view, resolvedMadi: relation?.resolved_madi, timePolicy: relation?.time_policy, ...outcome});
  }
  // Each supplied view keeps its own projection, run and outcome. Never sort,
  // merge or borrow one view's table for another (even a primary relation).
  const kinds = new Set(views.map(view => view.kind));
  return {kind: kinds.size === 1 ? views[0].kind : 'mixed', candidate, views,
    message: views.length === 1 ? views[0].message : '보기별 공급 상태와 표를 확인하세요.'};
}

function suppliedTimeLabel(policy) {
  if (policy?.kind === 'fixed' && Number.isSafeInteger(policy.madi) && policy.madi >= 0)
    return '고정 ' + policy.madi + '마디';
  if (policy?.kind === 'relative' && Number.isSafeInteger(policy.offset)) {
    if (policy.offset === 0) return '현재 마디 기준';
    return '현재 마디 기준 ' + (policy.offset > 0 ? '+' : '') + policy.offset;
  }
  return policy?.kind === 'common' ? '공통 시간' : '';
}

function inspectView(view) {
  if (view == null) return {kind: 'not_produced', message: '이 보기가 아직 공급되지 않았습니다. · NOT_PRODUCED'};
  if (view?.kind === 'scene' && view.spatial_profile !== 'plane2')
    return {kind: 'unsupported', message: `장면 공간: ${view.spatial_profile ?? '미공급'} · 표 표시 미지원`};
  if (view?.kind === 'scene' && view.table_projection == null && inspectScene(view)?.kind === 'ready')
    return {kind: 'not_produced', message: '이 보기의 관측표는 미공급입니다. 장면 좌표는 별도로 확인할 수 있습니다. · NOT_PRODUCED'};
  if (view?.kind !== 'result_table' && !(view?.kind === 'scene' && view.table_projection != null))
    return {kind: 'unsupported', message: `보기 종류: ${view?.kind ?? '미공급'} · 표 표시 미지원`};
  const table = view.table_projection;
  if (!table) return {kind: 'not_produced', message: '이 보기의 표가 아직 공급되지 않았습니다. · NOT_PRODUCED'};
  if (table.schema !== schema)
    return {kind: 'unsupported', message: `표 형식: ${table.schema ?? '미공급'} · 표시 미지원`};
  if (table.presentation_state === 'no_opportunity')
    return {kind: 'no_opportunity', message: '공개 관측 기회가 없었습니다. · no_opportunity'};
  if (table.presentation_state === 'run_failed')
    return {kind: 'run_failed', message: '실행 실패가 공급됐습니다. · run_failed', diagnostic: table.diagnostic};
  if (table.presentation_state !== 'ready')
    return {kind: ['rejected', 'invalid', 'failed', 'error'].includes(table.presentation_state) ? 'rejected' : 'unsupported',
      message: `표 공급 상태: ${table.presentation_state ?? '미공급'} · 공급 원문 확인`,
      diagnostic: table.diagnostic};
  const malformed = !Array.isArray(table.tables) || table.tables.some(t => !object(t)
    || !Array.isArray(t.columns) || !t.columns.every(object) || !Array.isArray(t.rows)
    || t.rows.some(row => !object(row) || !Array.isArray(row.cells)
      || row.cells.length !== t.columns.length || !row.cells.every(object)
      || row.cells.some(cell => cell.status === 'present'
        && (!Object.hasOwn(cell, 'value_text') || !Object.hasOwn(cell, 'value_canon')))));
  if (malformed) return {kind: 'unsupported', message: '공급된 표의 열·행·셀 구조를 표시할 수 없습니다.'};
  if (table.tables.some(t => t.rows.some(row => row.cells.some(cell => !cellStates.has(cell.status)))))
    return {kind: 'unsupported', message: '지원하지 않는 관측 셀 상태가 있습니다. 원문을 확인하세요.'};
  return {kind: 'ready', message: '공급된 표 관측을 읽었습니다.',
    tables: table.tables};
}

// Primary summary cards use the same supplied view/table checks as the full
// inspector. The host supplies its already source/run-fenced snapshot; this
// function never reads another run, joins views or issues observation IDs.
export function renderSelectedTableSummary(root, state) {
  if (!root?.ownerDocument) throw new TypeError('표 관측 요약을 표시할 영역이 필요합니다.');
  const node = (parent, tag, text) => {
    const element = root.ownerDocument.createElement(tag);
    if (text !== undefined) element.textContent = text;
    parent.append(element);
    return element;
  };
  const result = inspect(state), primary = result.views?.[0];
  const outcome = primary ?? result;
  root.replaceChildren();
  Object.assign(root.dataset, {selectedTableSummaryState: outcome.kind,
    projectRunBound: 'false', traceSha256: '', semanticPayloadHash: '', rowCount: '0', committedStateHash: ''});
  const notice = text => {
    const card = node(root, 'span'); card.className = 'semantic-observation';
    card.dataset.observationStatus = outcome.kind;
    node(card, 'strong', '기본 보기 표 관측'); node(card, 'span', text);
  };
  if (outcome.kind !== 'ready') {
    notice(outcome.message);
    const diagnostic = outcome.diagnostic ?? result.diagnostic ?? primary?.view?.table_projection?.run?.failure;
    if (diagnostic !== undefined) {
      const raw = node(root, 'pre', rawText(diagnostic));
      raw.style.whiteSpace = 'pre-wrap'; raw.style.overflowWrap = 'anywhere';
    }
    return outcome.kind;
  }
  let count = 0;
  for (const table of primary.tables) {
    // Existing presentation mode only; label the actual supplied madi/event,
    // rather than presenting an older emission as a new current-frame value.
    for (const row of observationRowsForDisplay(table, 'current')) {
      for (const [index, cell] of row.cells.entries()) {
        const column = table.columns[index], card = node(root, 'span');
        card.className = 'semantic-observation';
        card.dataset.observationStatus = cell.status;
        card.dataset.observationSource = 'authored_table';
        card.dataset.stateHashParticipation = '0';
        node(card, 'strong', column.label ?? column.identity?.name ?? '이름 미공급');
        const shown = observationCellDisplay(cell, column);
        const value = node(card, 'span', `${cell.status === 'present' ? '화면 표시' : cell.status}: ${typeof shown === 'string' ? shown : rawText(shown)}`);
        value.style.whiteSpace = 'normal'; value.style.overflowWrap = 'anywhere';
        node(card, 'small', `공급 마디: ${row.committed_madi ?? '미공급'} · 사건: ${row.display_event_index ?? '미공급'} · 단위: ${column.unit === '' ? '미표기' : column.unit ?? '미공급'}`);
        const details = node(card, 'details');
        node(details, 'summary', '정확값·출처').style.minHeight = '32px';
        const {cells, ...metadata} = row, supplied = primary.view.table_projection;
        const raw = node(details, 'pre', rawText({column, row: metadata, cell,
          run: supplied.run, projection_hash: supplied.projection_hash, source_trace_hash: supplied.source_trace_hash}));
        raw.style.whiteSpace = 'pre-wrap'; raw.style.overflowWrap = 'anywhere';
        count++;
      }
    }
  }
  root.dataset.rowCount = String(count);
  if (!count) notice('이 기본 보기의 표에 표시할 공급 표본이 없습니다.');
  return outcome.kind;
}

export function mountSelectedTableView(root, {readState, subscribeState, onReveal, onReturnFocus, onMark} = {}) {
  if (!root?.ownerDocument || typeof readState !== 'function'
    || (subscribeState !== undefined && typeof subscribeState !== 'function')
    || (onReveal !== undefined && typeof onReveal !== 'function')
    || (onReturnFocus !== undefined && typeof onReturnFocus !== 'function'))
    throw new TypeError('표 관측을 읽을 표시 영역과 상태 연결이 필요합니다.');
  const document = root.ownerDocument;
  function node(parent, tag, text) {
    const element = document.createElement(tag);
    if (text !== undefined) element.textContent = text;
    parent.append(element);
    return element;
  }
  const container = node(root, 'section');
  container.dataset.selectedTableView = 'true';
  container.style.minWidth = '0';
  container.style.maxWidth = '100%';
  node(container, 'h3', '공급된 표 관측');
  const button = node(container, 'button', '표 관측 다시 읽기');
  button.type = 'button';
  button.style.minHeight = '44px';
  const status = node(container, 'p');
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');
  const pointChoices = node(container, 'div');
  pointChoices.setAttribute('role', 'group'); pointChoices.setAttribute('aria-label', '겹친 그래프 점의 관측행 선택');
  pointChoices.hidden = true;
  const content = node(container, 'div');
  let generation = 0, disposed = false, unsubscribe = null;
  let currentState = null, rowTargets = new WeakMap(), clearPointSelection = () => {};

  const tableObservers = [];
  const sourceDisclosures = [];
  function retireSourceDisclosures() {
    for (const retire of sourceDisclosures) retire();
    sourceDisclosures.length = 0;
  }
  function stopTableObservers() {
    for (const observer of tableObservers) observer.disconnect();
    tableObservers.length = 0;
  }

  function details(parent, label, value, deferred = false) {
    const disclosure = node(parent, 'details');
    node(disclosure, 'summary', label).style.minHeight = '32px';
    const pre = node(disclosure, 'pre', deferred ? '' : rawText(value));
    pre.style.whiteSpace = 'pre-wrap';
    pre.style.overflowWrap = 'anywhere';
    if (deferred) {
      const request = generation;
      disclosure.dataset.deferredSource = 'true';
      const onToggle = () => {
        let owner = disclosure;
        while (owner && owner !== content) owner = owner.parentNode;
        if (disposed || request !== generation || owner !== content || !disclosure.open) {
          pre.textContent = '';
          return;
        }
        pre.textContent = rawText(value);
      };
      disclosure.addEventListener('toggle', onToggle);
      sourceDisclosures.push(() => {
        disclosure.removeEventListener('toggle', onToggle);
        pre.textContent = '';
        value = undefined;
      });
    }
    return disclosure;
  }
  function renderTable(parent, table, index, request, targets, pointRows, chooseRow) {
    const rows = observationRowsForDisplay(table, 'history');
    const showPage = pageControls(parent, rows.length, `표 ${index + 1} 관측 행`, '행', request, renderRows);
    const controls = node(parent, 'div');
    controls.hidden = true;
    node(controls, 'p', '표를 가로로 밀거나 아래 버튼으로 처음·마지막 열을 보세요.');
    const first = node(controls, 'button', '표 처음 열');
    const last = node(controls, 'button', '표 마지막 열');
    const scroll = node(parent, 'div');
    for (const button of [first, last]) {
      button.type = 'button';
      button.style.minHeight = '44px';
    }
    first.onclick = () => { scroll.scrollLeft = 0; };
    last.onclick = () => { scroll.scrollLeft = scroll.scrollWidth - scroll.clientWidth; };
    scroll.style.overflow = 'auto';
    scroll.tabIndex = 0;
    scroll.setAttribute('role', 'region');
    scroll.setAttribute('aria-label', `표 ${index + 1} · 가로 스크롤`);
    const element = node(scroll, 'table');
    element.style.width = '100%';
    element.style.borderCollapse = 'collapse';
    const caption = node(element, 'caption');
    caption.style.textAlign = 'left';
    const head = node(node(element, 'thead'), 'tr');
    const rowHeading = node(head, 'th', '관측 행');
    rowHeading.setAttribute('scope', 'col');
    rowHeading.style.minWidth = '9rem';
    for (const column of table.columns) {
      const th = node(head, 'th');
      th.setAttribute('scope', 'col');
      th.style.minWidth = '9rem';
      th.style.textAlign = 'left';
      th.style.padding = '0.5rem';
      node(th, 'span', column.label ?? column.identity?.name ?? '이름 미공급');
      node(th, 'p', `타입: ${column.dtype ?? '미공급'}`);
      node(th, 'p', column.unit === '' ? '단위: 미표기'
        : `단위: ${column.unit === undefined ? '미공급' : rawText(column.unit)}`);
      details(th, '공급된 열 정보', column);
    }
    const body = node(element, 'tbody');
    function renderRows(start, end) {
      caption.textContent = `표 ${index + 1} · 공급 순서 · ${rows.length}행 · ${rows.length ? `${start + 1}–${end}` : '0'} 표시`;
      body.replaceChildren();
      for (let rowIndex = start; rowIndex < end; rowIndex++) {
        const row = rows[rowIndex];
        const tr = node(body, 'tr'), rowHead = node(tr, 'th');
        if (pointRows.has(row)) bindObservation(tr, () => {
          if (!disposed && request === generation && tr.parentNode === body) chooseRow(row);
        });
        rowHead.setAttribute('scope', 'row');
        rowHead.style.verticalAlign = 'top';
        rowHead.style.textAlign = 'left';
        rowHead.style.padding = '0.5rem';
        node(rowHead, 'span', `마디: ${row.committed_madi ?? '미공급'} · 표시 사건: ${row.display_event_index ?? '미공급'}`);
        const {cells, ...metadata} = row;
        details(rowHead, '공급된 행 출처', metadata);
        for (const [i, cell] of cells.entries()) {
          const td = node(tr, 'td');
          td.style.verticalAlign = 'top';
          td.style.padding = '0.5rem';
          td.style.borderTop = '1px solid currentColor';
          td.dataset.observationStatus = cell.status;
          node(td, 'p', cell.status === 'present' ? '화면 표시' : `관측 상태: ${cell.status}`);
          const displayed = observationCellDisplay(cell, table.columns[i]);
          const value = node(td, 'span', typeof displayed === 'string' ? displayed : rawText(displayed));
          value.style.whiteSpace = 'normal';
          value.style.overflowWrap = 'anywhere';
          details(td, '공급된 셀 원문', cell);
        }
      }
    }
    showPage(0);
    if (pointRows.size) for (const [rowIndex, row] of rows.entries()) {
      if (!pointRows.has(row)) continue;
      targets.set(row, (returnFocus) => {
        showPage(Math.floor(rowIndex / 50));
        const selected = body.children[rowIndex % 50];
        if (!selected) return false;
        const unmark = markObservation(selected);
        const heading = selected.children[0];
        heading.tabIndex = -1;
        heading.focus();
        selected.scrollIntoView?.({block: 'nearest'});
        let back = null;
        if (returnFocus?.ownerDocument === document && returnFocus.isConnected
            && typeof returnFocus.focus === 'function') {
          back = node(heading, 'button', '그래프 점 선택으로 돌아가기');
          back.type = 'button'; back.style.minHeight = '44px';
          back.addEventListener('click', () => {
            if (!disposed && request === generation && back.isConnected && returnFocus.isConnected) {
              onReturnFocus?.(returnFocus);
              if (!disposed && request === generation && returnFocus.isConnected) returnFocus.focus();
            }
          });
        }
        clearPointSelection = () => {
          unmark(); back?.remove();
        };
        return true;
      });
    }
    const ResizeObserver = document.defaultView?.ResizeObserver;
    if (ResizeObserver) {
      const observer = new ResizeObserver(() => {
        controls.hidden = scroll.scrollWidth <= scroll.clientWidth;
      });
      observer.observe(scroll);
      observer.observe(element);
      tableObservers.push(observer);
    } else {
      controls.hidden = false;
    }
    if (!rows.length) node(parent, 'p', '공급된 표에 표시할 행이 없습니다.');
  }
  // Internal paging of supplied arrays only. Controls stay mounted for focus;
  // invalidation and removal of an owning element retire its controls too.
  function pageControls(parent, count, label, noun, request, render, isCurrent = () => true) {
    const pageSize = 50, pageCount = Math.max(1, Math.ceil(count / pageSize));
    let page = 0;
    const navigation = pageCount > 1 ? node(parent, 'div') : null;
    let previous, next, pageInput, pageStatus;
    if (navigation) {
      navigation.setAttribute('role', 'group');
      navigation.setAttribute('aria-label', `${label} 페이지`);
      Object.assign(navigation.style, {display: 'flex', flexWrap: 'wrap', gap: '0.5rem', alignItems: 'center'});
      previous = node(navigation, 'button', `이전 ${noun}`);
      const inputLabel = node(navigation, 'label', '페이지 ');
      pageInput = node(inputLabel, 'input');
      pageInput.type = 'number'; pageInput.min = '1'; pageInput.max = String(pageCount); pageInput.step = '1';
      pageInput.setAttribute('aria-label', `${label} 페이지 · 1부터 ${pageCount}`);
      pageInput.style.width = '5rem'; pageInput.style.minHeight = '44px';
      next = node(navigation, 'button', `다음 ${noun}`);
      for (const control of [previous, next]) { control.type = 'button'; control.style.minHeight = '44px'; }
      pageStatus = node(navigation, 'span');
      pageStatus.setAttribute('role', 'status'); pageStatus.setAttribute('aria-live', 'polite');
    }
    function showPage(target) {
      if (disposed || request !== generation || !isCurrent()) return;
      const focusedControl = document.activeElement;
      page = Math.max(0, Math.min(pageCount - 1, target));
      const start = page * pageSize, end = Math.min(start + pageSize, count);
      if (navigation) {
        previous.disabled = page === 0; next.disabled = page === pageCount - 1;
        pageInput.value = String(page + 1);
        pageStatus.textContent = `${page + 1} / ${pageCount}페이지 · 전체 ${count}개`;
      }
      render(start, end);
      // Browsers drop focus when the activated boundary button is disabled.
      // Keep the reader in this pager, including at the first/last page.
      if (navigation && ((focusedControl === previous && previous.disabled)
        || (focusedControl === next && next.disabled))) pageInput.focus();
    }
    if (navigation) {
      previous.addEventListener('click', () => showPage(page - 1));
      next.addEventListener('click', () => showPage(page + 1));
      pageInput.addEventListener('change', () => {
        const target = Number(pageInput.value);
        if (Number.isInteger(target) && target >= 1 && target <= pageCount) showPage(target - 1);
        else pageInput.value = String(page + 1);
      });
    }
    return showPage;
  }
  function renderScene(parent, view, owner, request, linkedViews = [], pointLinks = [], choosePoint) {
    const pointsByElement = new Map(pointLinks.map(point => [point.elementIndex, point]));
    const result = inspectScene(view);
    if (!result) return;
    const section = node(parent, 'section');
    section.dataset.sceneGeometryState = result.kind;
    section.style.minWidth = '0';
    node(section, 'h4', '장면 좌표와 모양');
    node(section, 'p', result.message);
    details(section, '공급된 장면 설정과 출처', {identity: owner?.identity,
      resolved_madi: owner?.resolved_madi, time_policy: owner?.time_policy,
      spatial_profile: view.spatial_profile, coordinate_encoding: view.coordinate_encoding,
      horizontal: view.horizontal, vertical: view.vertical});
    if (result.kind !== 'ready') {
      details(section, '표시하지 못한 장면 원문', view);
      return;
    }
    node(section, 'p', '숫자는 화면 배치의 근사입니다. 각 행에서 정확한 공급 원문을 확인할 수 있습니다.');
    node(section, 'p', `공급 마디: ${owner?.resolved_madi ?? '미공급'}`);
    const showPage = pageControls(section, view.elements.length, '장면 요소', '요소', request, renderPage);
    const scroll = node(section, 'div');
    scroll.style.overflow = 'auto'; scroll.tabIndex = 0;
    scroll.setAttribute('role', 'region'); scroll.setAttribute('aria-label', '장면 요소 좌표 · 가로 스크롤');
    const table = node(scroll, 'table'); table.dataset.sceneGeometryTable = 'true';
    table.style.width = '100%'; table.style.borderCollapse = 'collapse';
    const caption = node(table, 'caption');
    const head = node(node(table, 'thead'), 'tr');
    for (const text of ['표시 요소', '화면 배치·내용', '공급 원문']) {
      const th = node(head, 'th', text); th.setAttribute('scope', 'col');
      th.style.textAlign = 'left'; th.style.padding = '0.5rem';
    }
    const approximate = raw => `≈ ${Number((Number(BigInt(raw)) / 4294967296).toFixed(6))}`;
    const pair = values => `(${values.map(approximate).join(', ')})`;
    const body = node(table, 'tbody');
    function renderPage(start, end) {
      const range = view.elements.length ? `${start + 1}–${end}` : '0';
      caption.textContent = `장면 요소 ${view.elements.length}개 · 공급 순서 · ${range} 표시`;
      body.replaceChildren();
      for (let index = start; index < end; index++) {
        const element = view.elements[index];
        const row = node(body, 'tr'), label = node(row, 'th');
        label.setAttribute('scope', 'row');
        label.textContent = `${index + 1} · ${{circle: '원', polygon: '다각형', text: '글'}[element.kind]}`;
        const shown = node(row, 'td');
        if (element.kind === 'circle') {
          node(shown, 'p', `중심: ${pair(element.center)}`);
          node(shown, 'p', `반지름: ${approximate(element.radius)}`);
        } else if (element.kind === 'polygon') {
          const verticesSection = node(shown, 'div');
          verticesSection.dataset.sceneVertices = 'true';
          const range = node(verticesSection, 'p');
          const showVertices = pageControls(verticesSection, element.vertices.length,
            `요소 ${index + 1} 꼭짓점`, '꼭짓점', request, (start, end) => {
              range.textContent = `꼭짓점 ${element.vertices.length}개 · 공급 순서 · ${element.vertices.length ? `${start + 1}–${end}` : '0'} 표시`;
              vertices.start = start + 1;
              vertices.replaceChildren();
              for (let i = start; i < end; i++) node(vertices, 'li', pair(element.vertices[i]));
            }, () => row.parentNode === body);
          const vertices = node(verticesSection, 'ol');
          showVertices(0);
        } else {
          node(shown, 'p', `자리: ${pair(element.position)}`);
          const text = node(shown, 'p', element.content);
          text.style.whiteSpace = 'pre-wrap'; text.style.overflowWrap = 'anywhere';
        }
        const point = pointsByElement.get(index);
        if (point && typeof choosePoint === 'function') {
          // Native buttons expose supplied addresses without taking game keys
          // or inferring a row from coincident coordinates/element order.
          const choose = node(shown, 'button', `이 점의 관측 행 · 표시 사건 ${point.displayEventIndex}`);
          choose.type = 'button'; choose.style.minHeight = '44px';
          choose.dataset.suppliedXyPointEvent = String(point.displayEventIndex);
          choose.addEventListener('click', () => {
            let owner = choose;
            while (owner && owner !== content) owner = owner.parentNode;
            if (disposed || request !== generation || owner !== content) return;
            choosePoint(point, choose);
          });
        }
        details(node(row, 'td'), '공급된 요소 원문', element);
        for (const link of linkedViews.filter(link => link.indices.includes(index))) {
          const button = node(shown, 'button', `돋보기: ${link.label}`);
          button.type = 'button'; button.style.minHeight = '44px';
          button.dataset.suppliedMagnifierRelation = link.relation.relation_id;
          button.addEventListener('click', () => {
            let owner = row;
            while (owner && owner !== content) owner = owner.parentNode;
            if (disposed || request !== generation || owner !== content) return;
            for (const previous of linkedViews) {
              previous.scope.removeAttribute?.('aria-current');
              previous.scope.style.outline = '';
            }
            link.scope.setAttribute('aria-current', 'true');
            link.scope.style.outline = '2px solid currentColor';
            link.scope.tabIndex = -1;
            link.scope.focus();
            link.scope.scrollIntoView?.({block: 'nearest'});
          });
        }
        for (const cell of row.children) {
          cell.style.verticalAlign = 'top'; cell.style.textAlign = 'left';
          cell.style.padding = '0.5rem'; cell.style.borderTop = '1px solid currentColor';
        }
      }
    }
    showPage(0);
  }
  async function refresh() {
    if (disposed) return null;
    const request = ++generation;
    currentState = null; rowTargets = new WeakMap();
    stopTableObservers(); retireSourceDisclosures();
    pointChoices.replaceChildren(); pointChoices.hidden = true;
    clearPointSelection(); clearPointSelection = () => {};
    content.replaceChildren();
    container.dataset.selectedTableState = 'loading';
    container.setAttribute('aria-busy', 'true');
    status.textContent = '현재 표 관측을 읽는 중입니다. 이전 표는 폐기했습니다.';
    try {
      const state = await readState();
      if (disposed || request !== generation) return null;
      const result = inspect(state);
      const fragment = document.createElement('div');
      if (result.diagnostic !== undefined) details(fragment, '공급된 진단', result.diagnostic);
      if (result.candidate !== undefined) details(fragment, '보기·표 원자료와 출처', result.candidate, true);
      const scopes = new Map((result.views ?? []).map(view => [view, node(fragment, 'section')]));
      const relations = result.candidate?.artifact?.relations ?? [];
      const primaryElements = result.candidate?.artifact?.view?.elements;
      // Only the producer's explicit primary-element selection links a row.
      // Labels, geometry equality and relation array positions are not targets.
      const links = (result.views ?? []).flatMap(view => {
        const relation = view.relation, indices = relation?.selection?.element_indices;
        const id = relation?.relation_id;
        if (relation?.kind !== 'magnifier' || relation.selection?.kind !== 'primary_scene_element.v1'
          || typeof id !== 'string' || !id || !Array.isArray(relations)
          || relations.filter(item => item?.relation_id === id).length !== 1
          || !Array.isArray(primaryElements) || !Array.isArray(indices) || !indices.length
          || !indices.every(index => Number.isInteger(index) && index >= 0 && index < primaryElements.length)
          || !(inspectScene(view.view)?.kind === 'ready' || ['ready', 'no_opportunity', 'run_failed'].includes(view.kind))) return [];
        return [{relation, indices, scope: scopes.get(view), label: relation.authored_name ?? '이름 미공급'}];
      });
      for (const view of result.views ?? []) {
        const scope = scopes.get(view);
        scope.dataset.selectedTableScope = view.scope;
        scope.dataset.selectedTableState = view.kind;
        if (view.index !== undefined) scope.dataset.suppliedRelationIndex = String(view.index);
        if (result.views.length > 1) node(scope, 'h4', view.label);
        node(scope, 'p', view.message);
        const run = view.view?.table_projection?.run;
        node(scope, 'p', `실행 공급 상태: ${run?.status ?? '미공급'}`);
        if (run?.failure != null) details(scope, '공급된 실행 실패', run.failure);
        if (view.relation !== undefined) details(scope, '공급된 관계 원문과 출처', view.relation, true);
        if (view.diagnostic !== undefined) details(scope, '공급된 진단', view.diagnostic);
        const targets = new Map();
        const pointLinks = view.kind === 'ready' ? readXyPointLinks(state, result.candidate, view.relation ?? null) ?? [] : [];
        const pointRows = new Set(pointLinks.map(point => point.row));
        if (view.kind === 'ready') {
          if (Number.isSafeInteger(view.resolvedMadi) && view.resolvedMadi >= 0) {
            const policy = suppliedTimeLabel(view.timePolicy);
            const time = node(scope, 'p', '표 보기 마디 ' + view.resolvedMadi + (policy ? ' · ' + policy : ''));
            time.dataset.tableViewMadi = String(view.resolvedMadi);
          }
          const chooseRow = row => {
            const matches = pointLinks.filter(point => point.row === row);
            if (matches.length !== 1) return;
            selectPoint({state, candidate: result.candidate, relation: view.relation ?? null,
              elementIndex: matches[0].elementIndex});
          };
          view.tables.forEach((table, i) => renderTable(scope, table, i, request, targets, pointRows, chooseRow));
        }
        if (view.view) rowTargets.set(view.view, targets);
        renderScene(scope, view.view, view.relation ?? result.candidate?.artifact, request,
          view.scope === 'primary' ? links : [], pointLinks,
          (point, returnFocus) => selectPoint({state, candidate: result.candidate,
            relation: view.relation ?? null, elementIndex: point.elementIndex, returnFocus}));
      }
      if (disposed || request !== generation) return null;
      content.replaceChildren(fragment);
      currentState = state;
      container.dataset.selectedTableState = result.kind;
      status.textContent = result.message;
      return result.kind;
    } catch (error) {
      if (disposed || request !== generation) return null;
      stopTableObservers(); retireSourceDisclosures();
      content.replaceChildren();
      container.dataset.selectedTableState = 'read_error';
      status.textContent = `표 관측을 읽거나 표시하지 못했습니다. ${error?.message ?? String(error)}`;
      return 'read_error';
    } finally {
      if (!disposed && request === generation) container.setAttribute('aria-busy', 'false');
    }
  }
  // Internal renderer callback only: require the exact displayed snapshot and
  // owner objects; never match by coordinates, labels, row offsets or madi.
  function selectPoint({state, candidate, relation = null, elementIndex, returnFocus} = {}) {
    if (disposed || !currentState || state !== currentState
        || !Number.isSafeInteger(elementIndex) || elementIndex < 0) return false;
    const links = readXyPointLinks(currentState, candidate, relation);
    const link = links?.find(point => point.elementIndex === elementIndex);
    const view = (relation ?? candidate?.artifact)?.view;
    const reveal = link && rowTargets.get(view)?.get(link.row);
    if (!reveal) return false;
    const request = generation;
    onReveal?.();
    if (disposed || request !== generation || state !== currentState) return false;
    // Only selection from the current chooser keeps that chooser as a return
    // target. Another supplied point retires its previous owner's options.
    let origin = returnFocus;
    while (origin && origin !== pointChoices) origin = origin.parentNode;
    if (origin !== pointChoices) {
      pointChoices.replaceChildren(); pointChoices.hidden = true;
    }
    clearPointSelection(); clearPointSelection = () => {};
    if (!reveal(returnFocus)) return false;
    const clearRow = clearPointSelection, clearPoint = markPoint(view, elementIndex);
    clearPointSelection = () => { clearRow(); clearPoint(); onMark?.(); };
    onMark?.();
    return true;
  }
  function selectCanvasPoint({state, candidate, relation = null, returnFocus, ...display} = {}) {
    if (disposed || !currentState || state !== currentState) return false;
    const hits = pickXyPointLinks(state, candidate, relation, display);
    if (!hits.length) return false;
    // A miss does not retire the current row or its live return target.
    pointChoices.replaceChildren(); pointChoices.hidden = true;
    if (hits.length === 1) return selectPoint({state, candidate, relation, elementIndex: hits[0].elementIndex, returnFocus});
    const request = generation;
    onReveal?.();
    if (disposed || request !== generation || state !== currentState) return false;
    // No new event is selected while an overlapping-point choice is pending.
    clearPointSelection(); clearPointSelection = () => {};
    pointChoices.hidden = false;
    node(pointChoices, 'p', '이 자리에 여러 관측점이 있습니다. 표시 사건을 골라 표 행을 확인하세요.');
    for (const hit of hits) {
      const choose = node(pointChoices, 'button', `마디 ${hit.row.committed_madi} · 표시 사건 ${hit.displayEventIndex}`);
      choose.type = 'button'; choose.style.minHeight = '44px';
      choose.addEventListener('click', () => {
        if (disposed || request !== generation || !choose.isConnected) return;
        selectPoint({state, candidate, relation, elementIndex: hit.elementIndex, returnFocus: choose});
      });
    }
    pointChoices.children[1].focus();
    return true;
  }
  function dispose() {
    if (disposed) return;
    disposed = true;
    ++generation;
    currentState = null; rowTargets = new WeakMap();
    stopTableObservers(); retireSourceDisclosures();
    pointChoices.replaceChildren(); pointChoices.hidden = true;
    clearPointSelection(); clearPointSelection = () => {};
    button.removeEventListener('click', onRead);
    try { unsubscribe?.(); } finally { container.remove(); }
  }
  function onRead() { void refresh(); }
  button.addEventListener('click', onRead);
  try {
    if (subscribeState) {
      unsubscribe = subscribeState(refresh);
      if (unsubscribe !== undefined && typeof unsubscribe !== 'function') {
        unsubscribe = null;
        throw new TypeError('표 관측 구독 해제 함수가 필요합니다.');
      }
    }
    void refresh();
  } catch (error) { dispose(); throw error; }
  return {refresh, selectPoint, selectCanvasPoint, dispose};
}
