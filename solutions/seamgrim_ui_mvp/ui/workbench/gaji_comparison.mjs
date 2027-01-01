// A comparison is evidence, never a request to install a different branch.
const messages = {
  same: '견준 답이 같습니다. 지금 판을 유지합니다.',
  different: '견준 답이 다릅니다. 지금 판을 유지합니다.',
  incomplete: '견주기를 마치지 못했습니다. 지금 판을 유지합니다.',
  stopped: '견주기를 멈췄습니다. 지금 판을 유지합니다.'
};
function canonical(value) {
  if (Array.isArray(value)) return value.map(canonical);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(Object.keys(value).sort().map(key => [key, canonical(value[key])]));
}
function validComparison(report) {
  const text = value => typeof value === 'string' && value.trim().length > 0;
  if (messages[report.status] !== report.line ||
      !['alias','gaji_id','current_version','candidate_version'].every(key => text(report[key])) ||
      !['source_sha256','candidate_source_sha256','lock_sha256','candidate_lock_sha256']
        .every(key => text(report[key]) && /^[0-9a-f]{64}$/u.test(report[key])) ||
      report.current_version === report.candidate_version ||
      !Number.isSafeInteger(report.example_count) || report.example_count < report.examples.length ||
      !report.unseen.every(text) || !Object.hasOwn(report,'work')) return false;
  const valid = result => result?.final_row && typeof result.final_row === 'object' &&
    !Array.isArray(result.final_row) && Array.isArray(result.texts) && result.texts.every(v => typeof v === 'string') &&
    Array.isArray(result.rows) && text(result.state_hash) && /^blake3:[0-9a-f]{64}$/u.test(result.state_hash) &&
    (Object.keys(result.final_row).length > 0 || result.texts.length > 0 || result.rows.length > 0);
  let different = false;
  const pair = value => {
    if (!valid(value?.before)) return false;
    if (value.after === null) return report.status === 'stopped';
    if (!valid(value.after)) return false;
    const equal = ['final_row','texts','rows'].every(key =>
      JSON.stringify(canonical(value.before[key])) === JSON.stringify(canonical(value.after[key])));
    different ||= !equal;
    return value.equal === equal;
  };
  if (!report.examples.every((example,index) => example?.index === index && pair(example)) ||
      (report.work !== null && !pair(report.work))) return false;
  const complete = report.example_count > 0 && report.examples.length === report.example_count &&
    report.work !== null && !report.unseen.length && !report.error;
  if (report.status === 'same') return complete && !different;
  if (report.status === 'different') return different;
  return report.status === 'stopped' || (!different && !complete);
}

export function comparisonView(report) {
  if (report?.schema !== 'ddn.gaji_comparison.v1' || report.changed !== false ||
      !['same','different','incomplete','stopped'].includes(report.status) ||
      typeof report.line !== 'string' || !report.line.trim() || /[\r\n]/u.test(report.line) ||
      !Array.isArray(report.examples) || !Array.isArray(report.unseen) || !validComparison(report))
    throw new Error('가지 견주기 결과 파일을 확인하세요.');
  const lines = [
    `${report.alias} · ${report.current_version} → ${report.candidate_version}`,
    `원문: ${report.source_sha256} → ${report.candidate_source_sha256}`,
    `잠금: ${report.lock_sha256} → ${report.candidate_lock_sha256}`
  ];
  const pair = (title, value) => {
    lines.push(title);
    for (const [key, label] of [['before','지금 판'],['after','새 판']]) {
      const result = value?.[key];
      lines.push(result ? `${label}: ${JSON.stringify(result)}` : `${label}: 확인하지 못함`);
    }
  };
  for (const example of report.examples) pair(`예 ${example.index + 1}`, example);
  pair('작품', report.work);
  for (const item of report.unseen) lines.push(`미확인: ${item}`);
  if (report.error) lines.push(JSON.stringify(report.error));
  return { line: report.line, detail: lines.join('\n') };
}

export function connectComparison(container) {
  const file = container.querySelector('input');
  const summary = container.querySelector('summary');
  const text = container.querySelector('pre');
  let request = 0;
  file.addEventListener('change', async () => {
    const selected = file.files[0];
    if (!selected) return;
    const token = ++request;
    file.value = '';
    text.textContent = '';
    try {
      const view = comparisonView(JSON.parse(await selected.text()));
      if (token !== request) return;
      summary.textContent = view.line;
      text.textContent = view.detail;
      container.open = false;
    } catch {
      if (token === request) summary.textContent = '가지 견주기 결과 파일을 확인하세요.';
    }
  });
}
