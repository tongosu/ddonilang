// Optional private A.5 evidence. Older query producers remain usable as scoped
// evidence; absent/partial owned evidence never becomes an empty language set.
async function validateOwnedSources(result, artifactText) {
  const owned = result.owned_source_languages;
  if (owned === undefined) return;
  const fail = () => {throw new Error('E_OWNED_SOURCE_LANGUAGE_RESPONSE_CONTEXT');};
  if (!owned || owned.scope !== 'owned_ddn_sources' || typeof owned.complete !== 'boolean') fail();
  if (!owned.complete) {
    if (owned.languages !== null || owned.count !== null || !Array.isArray(owned.files)
        || owned.files.length !== 0 || typeof owned.error !== 'string' || !owned.error) fail();
    return;
  }
  const envelope = JSON.parse(artifactText);
  const project = JSON.parse(JSON.parse(envelope.project_payload_utf8).authored_project_json_utf8);
  if (result.project_content_sha256 !== project.content_sha256) fail();
  const expected = new Map();
  const add = (path, kind, id) => {
    const rows = project.source_snapshot.files.filter(file => file.path === path);
    if (expected.has(path) || rows.length !== 1 || !/^[0-9a-f]{64}$/u.test(id ?? '')) fail();
    expected.set(path, {kind, id, text: rows[0].text});
  };
  if (project.source_snapshot.root_path) add(project.source_snapshot.root_path, 'root', result.project_hex);
  for (const module of project.authored_identity.modules) {
    for (const path of module.sources) add(path, 'module', module.id);
  }
  if (!expected.size || !Array.isArray(owned.files) || owned.files.length !== expected.size
      || !Array.isArray(owned.languages) || !owned.languages.length
      || owned.count !== owned.languages.length
      || new Set(owned.languages).size !== owned.languages.length) fail();
  const paths = new Set(), names = new Set();
  for (const row of owned.files) {
    const file = expected.get(row.path);
    if (!file || paths.has(row.path) || row.owner_kind !== file.kind || row.owner_id !== file.id
        || typeof row.canonical_name !== 'string' || !row.canonical_name) fail();
    const first = file.text.split(/\r?\n/u, 1)[0];
    const selectedName = first.startsWith('#!') ? first.slice(2) : '한국어';
    if (row.canonical_name !== selectedName) fail();
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(file.text));
    const hash = Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
    if (row.source_sha256 !== hash) fail();
    paths.add(row.path); names.add(row.canonical_name);
  }
  if (names.size !== owned.count || [...names].some(name => !owned.languages.includes(name))) fail();
}

// Read-only consumer for the current checked source revision. Menu policy stays with its owner.
export function createProjectLanguageSupport({runtimeBridge, readSelection}) {
  let selection = null;
  let generation = 0;
  let disposed = false;
  let state = {status: 'unknown', reason: 'source_revision_required'};

  function current() {
    if (disposed) return null;
    const value = readSelection();
    if (!value || typeof value.sourceArtifactText !== 'string' || !value.sourceArtifactText
        || value.sourceArtifactText.length > 8_000_000
        || !/^[0-9a-f]{64}$/u.test(value.projectHex ?? '')
        || !/^(?:[0-9a-f]{2})+$/u.test(value.revisionHex ?? '')) return null;
    try {
      // This DTO comparison only rejects a dirty editor. Rust remains the admission owner.
      const envelope = JSON.parse(value.sourceArtifactText);
      const payload = JSON.parse(envelope.project_payload_utf8);
      const project = JSON.parse(payload.authored_project_json_utf8);
      const saved = project.source_snapshot;
      const edited = value.sourceSnapshot;
      if (project.source_profile !== value.sourceProfileIdentity
          || !saved || !edited || saved.entry_path !== edited.entry_path
          || (saved.root_path ?? null) !== (edited.root_path ?? null)
          || !Array.isArray(saved.files) || !Array.isArray(edited.files)
          || saved.files.length !== edited.files.length
          || !saved.files.every((file, index) => file.path === edited.files[index].path
            && file.text === edited.files[index].text)) return null;
    } catch {
      return null;
    }
    return {sourceArtifactText: value.sourceArtifactText,
      projectHex: value.projectHex, revisionHex: value.revisionHex,
      sourceProfileIdentity: value.sourceProfileIdentity};
  }
  function same(a, b) {
    return a === b || Boolean(a && b && a.projectHex === b.projectHex
      && a.revisionHex === b.revisionHex && a.sourceArtifactText === b.sourceArtifactText);
  }
  function synchronize() {
    const next = current();
    if (!same(next, selection)) {
      selection = next;
      generation += 1;
      state = {status: 'unknown', reason: 'source_revision_required'};
    }
    return selection;
  }
  function getState() {
    synchronize();
    return structuredClone(state);
  }
  async function refresh() {
    const captured = synchronize();
    const request = ++generation;
    if (!captured) return getState();
    state = {status: 'loading'};
    try {
      const raw = await runtimeBridge.authoredProjectOperation({
        operation: 'source_language_support',
        text: JSON.stringify({source_artifact_utf8: captured.sourceArtifactText,
          project_hex: captured.projectHex, revision_hex: captured.revisionHex}),
      });
      const result = JSON.parse(raw);
      const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(captured.sourceArtifactText));
      const hash = Array.from(new Uint8Array(digest), value => value.toString(16).padStart(2, '0')).join('');
      if (result.project_hex !== captured.projectHex || result.revision_hex !== captured.revisionHex
          || result.source_profile !== captured.sourceProfileIdentity
          || result.source_artifact_sha256 !== hash || result.complete !== false
          || result.total_language_count !== null || !Array.isArray(result.verified_languages)
          || result.verified_languages.length === 0
          || result.verified_languages.some(name => typeof name !== 'string' || !name)
          || new Set(result.verified_languages).size !== result.verified_languages.length
          || result.verified_language_count !== result.verified_languages.length
          || !Array.isArray(result.evidence) || result.evidence.length === 0
          || result.evidence.some(row => !result.verified_languages.includes(row.canonical_name)
            || !['source_syntax', 'module_public_callables'].includes(row.scope))
          || result.verified_languages.some(name => !result.evidence.some(row => row.canonical_name === name))) {
        throw new Error('E_LANGUAGE_SUPPORT_RESPONSE_CONTEXT');
      }
      await validateOwnedSources(result, captured.sourceArtifactText);
      if (request === generation && same(synchronize(), captured)) {
        state = {...structuredClone(result), status: 'verified'};
      }
    } catch (error) {
      if (request === generation && same(synchronize(), captured)) {
        state = {status: 'unavailable', error: String(error?.message ?? error)};
      }
    }
    return getState();
  }
  function dispose() {
    disposed = true;
    selection = null;
    generation += 1;
    state = {status: 'unknown', reason: 'disposed'};
  }
  return {getState, refresh, dispose};
}
