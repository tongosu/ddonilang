import {projectAuthoritativeSourceAnalysis} from './source_readiness.js';

// Use the same accepted analysis as the diagnostics panel, never the editor's spelling.
export function worldNamesText(snapshot, request, locale = 'ko') {
  const result = projectAuthoritativeSourceAnalysis(snapshot, {
    expectedAnalysisGeneration: request.analysis_generation,
    expectedSourceProfileIdentity: request.source_profile_identity,
    sourceText: request.source_text
  });
  const names = result.new_world_names;
  if (!result.ready || result.stale || !Array.isArray(names)) return '';
  const [title, empty] = ({
    ko: ['새 세계 이름', '없음'], en: ['New world names', 'None'], ja: ['新しい世界の名前', 'なし']
  })[locale] ?? ['새 세계 이름', '없음'];
  return title + ' · ' + (names.length ? names.join(', ') : empty);
}

let generation = 0;
export async function inspectWorldNames(bridge, source, path, profile, locale) {
  const request = {source_text:source, path, source_profile_identity:profile, analysis_generation:++generation};
  const snapshot = await bridge.sourceAnalysis(request);
  const items = snapshot.diagnostics.filter(item => item.severity === 'warning' && item.code.startsWith('W_'));
  const line = worldNamesText(snapshot, request, locale);
  // The checker reports an empty list; a lesson only shows names it introduces.
  return {items, line, bookLine: snapshot.new_world_names?.length ? line : ''};
}

export function showWorldNames(row, line) {
  row.textContent = line;
  row.hidden = !line;
}
