import { buildGraphPreviewHtml } from '../../components/graph_preview.js';

function committedTimeSeries(result) {
  const execution = result?.engine_state?.model_execution;
  if (execution?.status !== 'completed' || execution.atomic_commit !== 'committed') return null;
  const time = execution.time_execution;
  const samples = execution.committed_state?.temporal_samples;
  if (!time || !Array.isArray(samples) || !samples.length || time.sample_count !== samples.length) return null;
  const clock = [time.definition_identity, time.axis_owner, time.time_unit, time.initial_time_raw, time.numeric_profile_identity];
  if ([...clock, time.request_identity, time.source_hash].some(value => typeof value !== 'string' || !value)
      || !Number.isSafeInteger(time.numeric_profile_version)) return null;
  const rows = new Map();
  for (const s of samples) {
    if (s?.definition_identity !== time.definition_identity || s.axis_owner !== time.axis_owner || s.canonical_time_unit !== time.time_unit
        || s.request_identity !== time.request_identity || s.source_hash !== time.source_hash || typeof s.time_raw !== 'string'
        || !/^(0|-?[1-9]\d*)$/.test(s.time_raw) || rows.has(s.time_raw) || typeof s.time_text !== 'string' || !Array.isArray(s.raw_fields)) return null;
    const fields = new Map();
    for (const field of s.raw_fields) {
      if (![field?.declaration_owner, field?.name, field?.type, field?.unit, field?.value_text].every(value => typeof value === 'string')
          || fields.has(field.declaration_owner)) return null;
      fields.set(field.declaration_owner, field);
    }
    const axis = fields.get(time.axis_owner);
    if (axis && (axis.unit !== time.time_unit
        || (axis.q32_raw_decimal !== undefined && axis.q32_raw_decimal !== s.time_raw))) return null;
    fields.delete(time.axis_owner);
    rows.set(s.time_raw, { time: s.time_text, fields });
  }
  return { clock: [...clock, time.numeric_profile_version], rows };
}

export function compareModelTimeSamples(baseResult, selectedResult, { includeGraph = false } = {}) {
  const base = committedTimeSeries(baseResult), selected = committedTimeSeries(selectedResult);
  if (!base || !selected || base.clock.some((value, i) => value !== selected.clock[i])) return null;
  for (const [rawTime, row] of base.rows) {
    const counterpart = selected.rows.get(rawTime);
    if (counterpart && counterpart.time !== row.time) return null;
  }
  const fields = new Map();
  for (const row of base.rows.values()) {
    for (const [owner, field] of row.fields) {
      if (!fields.has(owner)) fields.set(owner, field);
    }
  }
  const times = [...new Set([...base.rows.keys(), ...selected.rows.keys()])].sort((a, b) => BigInt(a) < BigInt(b) ? -1 : 1);
  return [...fields.values()].flatMap(field => {
    const rows = times.map(time => {
      const left = base.rows.get(time), right = selected.rows.get(time);
      return { timeRaw: time, time: (left ?? right).time, left: left?.fields.get(field.declaration_owner), right: right?.fields.get(field.declaration_owner) };
    });
    const values = rows.flatMap(row => [row.left, row.right]).filter(Boolean);
    if (!rows.some(row => row.left && row.right) || values.some(value => value.name !== field.name || value.type !== field.type || value.unit !== field.unit)) return [];
    const comparison = { name: field.name, unit: field.unit, rows: rows.map(row => ({ time: row.time, base: row.left?.value_text, selected: row.right?.value_text })) };
    if (includeGraph && base.clock[4] === 'DDN-SOLVER-FIXED64-V1') comparison.graph = modelComparisonGraph(rows);
    return [comparison];
  });
}
function modelComparisonGraph(rows) {
  const raw = value => {
    if (typeof value !== 'string' || !/^(0|-?[1-9]\d{0,18})$/.test(value)) return null;
    const integer = BigInt(value);
    return integer >= -9223372036854775808n && integer <= 9223372036854775807n ? integer : null;
  };
  const series = ['left', 'right'].map(side => rows.filter(row => row[side]).map(row => ({
    x: raw(row.timeRaw), y: raw(row[side].q32_raw_decimal), value: row[side].value_text,
  })));
  const points = series.flat();
  if (points.some(point => point.x === null || point.y === null)) return null;
  const ymin = points.reduce((a, b) => a.y <= b.y ? a : b);
  const ymax = points.reduce((a, b) => a.y >= b.y ? a : b);
  const xmin = raw(rows[0].timeRaw), xmax = raw(rows.at(-1).timeRaw);
  if (xmin === null || xmax === null) return null;
  const scale = (n, lo, hi) => lo === hi ? 0.5 : Number((n - lo) * 65536n / (hi - lo)) / 65536;
  return {
    axis: { x_min: 0, x_max: 1, y_min: 0, y_max: 1 },
    series: series.map(points => ({ points: points.map(p => ({ x: scale(p.x, xmin, xmax), y: scale(p.y, ymin.y, ymax.y) })) })),
    timeBounds: [rows[0].time, rows.at(-1).time],
    valueBounds: [ymin.value, ymax.value],
  };
}

export function buildRecordedModelComparison(baseline, selected) {
  if (baseline === selected || baseline?.mode !== 'execute' || selected?.mode !== 'execute') return [];
  return (compareModelTimeSamples(baseline.result, selected.result, { includeGraph:true }) ?? [])
    .filter(field => field.graph)
    .map(field => {
      // Keep the original series index for each union-grid time. The graph
      // renderer leaves gaps where a point is missing instead of joining over it.
      const series = field.graph.series.map((row, index) => {
        const side = index === 0 ? 'base' : 'selected';
        let pointIndex = 0;
        return { ...row, points:field.rows.map(sample => sample[side] === undefined ? null : row.points[pointIndex++]) };
      });
      return { ...field, graph:{ ...field.graph, series } };
    });
}

export function mountRecordedModelComparison(root, baseline, selected) {
  const fields = buildRecordedModelComparison(baseline, selected);
  if (!fields.length) return;
  const section = document.createElement('section');
  section.setAttribute('aria-label', '같은 시각의 모형 표본 비교');
  const label = document.createElement('label');
  label.textContent = '비교할 관찰값 ';
  const select = document.createElement('select');
  fields.forEach(({name, unit}, index) => select.add(new Option(unit ? name + ' @' + unit : name, String(index))));
  label.append(select);
  const graph = document.createElement('div');
  const bounds = document.createElement('p');
  const legend = document.createElement('p');
  legend.textContent = '파란 점은 기준 기록, 주황 테두리는 선택 기록의 실제 표본입니다. 비어 있는 시각을 가로질러 선을 잇지 않습니다.';
  const render = () => {
    const field = fields[Number(select.value)];
    graph.innerHTML = buildGraphPreviewHtml(field.graph, { width: 520, height: 200, maxSeries: 2 });
    const svg = graph.querySelector('[role="img"]');
    if (!svg) return;
    svg.setAttribute('aria-label', field.name + (field.unit ? ' @' + field.unit : '') + '의 기준·선택 기록 표본');
    svg.querySelectorAll('.runtime-graph-axis').forEach(axis => axis.setAttribute('stroke', 'currentColor'));
    for (const [series, color] of [['a', '#1d4ed8'], ['b', '#b45309']]) {
      for (const line of svg.querySelectorAll('.runtime-graph-line--' + series)) {
        line.setAttribute('fill', 'none');
        line.setAttribute('stroke', color);
        line.setAttribute('stroke-width', '2');
      }
      for (const point of svg.querySelectorAll('.runtime-graph-point--' + series)) {
        point.setAttribute('fill', series === 'a' ? color : 'none');
        point.setAttribute('stroke', color);
        if (series === 'b') {
          point.setAttribute('r', '5');
          point.setAttribute('stroke-width', '2');
        }
      }
    }
    bounds.textContent = '시각 ' + field.graph.timeBounds.join(' ~ ') + ' · 값 ' + field.graph.valueBounds.join(' ~ ');
  };
  select.addEventListener('change', render);
  render();
  section.append(label, graph, legend, bounds);
  root.append(section);
}
