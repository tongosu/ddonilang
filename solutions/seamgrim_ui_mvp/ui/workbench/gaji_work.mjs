// 가지를 작품에 넣고 빼는 셈. 화면도 저장도 모른다. 검사는 엔진(bridge)이 하고 앞 작품은 바꾸지 않는다.
const hash = async text => [...new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))]
  .map(byte => byte.toString(16).padStart(2, '0')).join('');
const fail = (code, detail = '') => { throw Object.assign(new Error(code), { gajiCode: code, detail }); };
const useLine = /^\(([^()\n]*=[^()\n]*)\)[ \t]*쓰임[ \t]*\.[ \t]*(?:\r?\n)?/mu;
const ownSource = file => file.role === 'ddn_source' && !file.path.startsWith('vendor/');

/** 목록과 받은 파일이 하나라도 다르면 쓰지 않는다. 엔진이 받는 것만으로는 모자라다. */
export async function readArtifact(item, text) {
  if (await hash(text) !== item.sha256) fail('changed');
  let artifact;
  try { artifact = JSON.parse(text); } catch { fail('changed'); }
  if (artifact.gaji_id !== item.name || artifact.version !== item.version || artifact.package_sha256 !== item.package) fail('changed');
  return artifact;
}

/** 핀 없는 움직씨가 시작할 수 있는 일이다. 여럿이면 사람이 고른다. */
export const startNames = text => [...text.matchAll(/^([^\s:()（）,.]+)[ \t]*:[ \t]*움직씨[ \t]*:=/gmu)].map(row => row[1]);

export function projectFromOneFile(path, text, start) {
  const root = path === '작품머리.ddn' ? '작품뿌리.ddn' : '작품머리.ddn', name = JSON.stringify(path);
  return { schema: 'ddn.virtual_project_source.v1', root_path: root, entry_path: path, files: [
    { path: root, role: 'root', utf8_text: `(글판="v25", 모듬=차림[(이름=앱, 머리=${name}, 원문=${name})], 시작=(모듈=앱, 정의=${start})) 얽음.\n` },
    { path, role: 'ddn_source', utf8_text: text }] };
}

const usesOf = text => {
  const found = useLine.exec(text);
  return found ? found[1].split(',').map(row => row.split('=').map(part => part.trim())) : [];
};
function writeUses(text, uses) {
  const line = uses.length ? `(${uses.map(row => row.join('=')).join(', ')}) 쓰임.\n` : '';
  return useLine.test(text) ? text.replace(useLine, () => line) : line + text;
}
/** 별칭이 원문에 있는 글자와 겹치면 말없이 틀릴 수 있어, 원문에 없는 것만 고른다. */
export function freeAlias(text) {
  for (const letter of 'ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ') if (!text.includes(letter)) return letter;
  return fail('alias');
}

const plain = source => ({ schema: 'ddn.virtual_project_source.v1', root_path: source.root_path, entry_path: source.entry_path, files: source.files });
async function plan(bridge, source, operation) {
  return (await bridge.planGajiLifecycle({ schema: 'ddn.gaji_lifecycle_plan.v1', source,
    expected_source_sha256: await bridge.projectSourceSha256(source), expected_lock_sha256: null, operation })).project_source;
}
async function relock(bridge, source) {
  const bare = { ...plain(source), files: source.files.filter(file => file.path !== 'ddn.lock') };
  const lock = await bridge.projectGajiLock(bare);
  return { ...bare, files: [...bare.files, { path: 'ddn.lock', role: 'lock', utf8_text: `${lock.trimEnd()}\n` }] };
}
const withText = (source, path, change) => ({ ...source, files: source.files.map(file => file.path === path ? { ...file, utf8_text: change(file.utf8_text) } : file) });

export const gajiIn = source => (source?.files ?? []).flatMap(file => {
  const id = /^vendor\/([^/]+)\/artifact\.detjson$/u.exec(file.path)?.[1];
  if (!id) return [];
  try { return [{ name: id, version: JSON.parse(file.utf8_text).version }]; } catch { return [{ name: id, version: '' }]; }
});

export async function addGaji(bridge, before, artifact, text = null) {
  const source = plain(before), name = artifact.gaji_id;
  if (gajiIn(source).some(row => row.name === name)) fail('already');
  const entry = source.files.find(file => file.path === source.entry_path)?.utf8_text ?? fail('entry');
  const alias = text === null ? freeAlias(entry) : '';
  const added = await plan(bridge, source, { kind: 'install', alias: name, artifact });
  return { alias, source: await relock(bridge, withText(added, source.entry_path,
    now => text ?? writeUses(now, [...usesOf(now), [alias, name]]))) };
}

/** 아직 부르는 줄이 있으면 빼지 않고 그 줄을 알려 준다. */
export async function removeGaji(bridge, before, name) {
  let source = plain(before);
  const calls = [];
  for (const file of source.files.filter(ownSource)) for (const [alias, id] of usesOf(file.utf8_text)) if (id === name)
    file.utf8_text.split('\n').forEach((line, index) => {
      const at = line.indexOf(alias + '.');
      if (at >= 0 && !/[\p{L}\p{N}_]/u.test(line[at - 1] ?? '') && !/^\s*\/\//u.test(line)) calls.push(`${file.path}:${index + 1}`);
    });
  if (calls.length) fail('inUse', calls.join(', '));
  for (const file of source.files.filter(ownSource)) if (usesOf(file.utf8_text).some(row => row[1] === name))
    source = withText(source, file.path, now => writeUses(now, usesOf(now).filter(row => row[1] !== name)));
  return plan(bridge, await relock(bridge, source), { kind: 'remove', alias: name });
}
