import { uiMessage } from './display_locale.js';
const format = 'seamgrim.web-shelf.v1';
const maximumBytes = 1024 * 1024;
const namePattern = /^[^\u0000-\u001f]{1,100}$/u;
const archiveId = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/u;
const fileRole = /^[a-z][a-z_]{0,31}$/u;
const supportedProfiles = new Set(['v1-core-v25', 'v1-core-v25-ja-base-r1']);
const filePath = /^(?:[^/\\\u0000-\u001f]+\/)*[^/\\\u0000-\u001f]+\.(?:ddn|또니|toml|detjson|lock|json|csv|tsv|txt|md)$/iu;
const sourcePath = /\.(?:ddn|또니)$/iu;
const validPath = path => typeof path === 'string' && path.length <= 240 && filePath.test(path)
  && !path.split('/').some(part => part === '.' || part === '..');

export function shelfName(input) {
  const name = String(input ?? '').trim();
  if (!namePattern.test(name)) throw new Error('작품 이름을 1~100자로 입력하세요.');
  return name;
}

export function shelfSnapshot(value) {
  if (!supportedProfiles.has(value?.profile) || !Array.isArray(value.files)
      || value.files.length < 1 || value.files.length > 64) {
    throw new Error('지원하는 글판(v25 또는 일본어 J1)의 원문 파일을 1~64개 포함한 작품만 보관할 수 있습니다.');
  }
  const files = value.files.map(file => {
    if (!validPath(file?.path) || typeof file.source !== 'string') throw new Error(uiMessage('shelf.badFile', { path: String(file?.path ?? '') }));
    const role = file.role ?? (value.files.length === 1 ? 'main' : 'ddn_source');
    if (typeof role !== 'string' || !fileRole.test(role)) throw new Error('보관할 원문 파일의 역할을 확인하세요.');
    return { path: file.path, source: file.source, role };
  });
  if (new Set(files.map(file => file.path)).size !== files.length
      || !files.some(file => file.path === value.entry && sourcePath.test(file.path))) throw new Error('시작 원문 또는 파일 이름을 확인하세요.');
  const root = value.root ?? '';
  if ((files.length > 1 || root) && !files.some(file => file.path === root && file.role === 'root')) {
    throw new Error('여러 원문의 뿌리 파일을 확인하세요.');
  }
  const snapshot = { profile: value.profile, entry: value.entry, root, files };
  if (new TextEncoder().encode(JSON.stringify(snapshot)).length > maximumBytes) throw new Error('원문 묶음이 1 MiB를 넘습니다.');
  return snapshot;
}

// 자리가 모자란 것만 쉬운 말로 바꾼다. 다른 오류는 그대로 둔다.
const explained = error => error?.name === 'QuotaExceededError' ? new Error(uiMessage('shelf.full'), { cause: error }) : error;

let database;
function openShelf() {
  if (!database) database = new Promise((resolve, reject) => {
    const request = indexedDB.open('seamgrim-web-shelf', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('works', { keyPath: 'id' });
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error('다른 탭의 보관함을 닫고 다시 여세요.'));
    request.onsuccess = () => {
      request.result.onversionchange = () => { request.result.close(); database = null; };
      resolve(request.result);
    };
  }).catch(error => { database = null; throw explained(error); });
  return database;
}

async function operate(mode, action) {
  const db = await openShelf();
  return new Promise((resolve, reject) => {
    const transaction = db.transaction('works', mode);
    const store = transaction.objectStore('works');
    const request = action(store);
    transaction.oncomplete = () => resolve(request.result);
    transaction.onabort = transaction.onerror = () => reject(transaction.error ?? request.error);
  }).catch(error => { throw explained(error); });
}

export function listShelf() {
  return operate('readonly', store => store.getAll());
}

export function readShelfWork(id) {
  if (!archiveId.test(id)) throw new Error('보관 작품 주소를 확인하세요.');
  return operate('readonly', store => store.get(id));
}

export async function storeShelfWork(name, snapshot) {
  const row = { id: crypto.randomUUID(), name: shelfName(name), snapshot: shelfSnapshot(snapshot),
    modifiedAt: Date.now() };
  await operate('readwrite', store => store.add(row));
  return row;
}

const sameSource = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const numbered = /^(.*) \((\d+)\)$/u;
const freeName = (name, rows) => {
  const used = new Set(rows.map(row => row.name));
  let next = name;
  for (let count = 2; used.has(next); count += 1) next = name.slice(0, 100 - String(count).length - 3) + ` (${count})`;
  return next;
};
/** 글자까지 같은 것이 있으면 그것을 돌려주고, 이름만 같으면 (2), (3)…을 붙여 넣는다. */
export async function keepShelfWork(title, snapshot) {
  const name = shelfName(title), wanted = shelfSnapshot(snapshot), rows = await listShelf();
  const twin = rows.find(row => sameSource(row.snapshot, wanted)
    && (row.name === name || numbered.exec(row.name)?.[1] === name));
  if (twin) return { row: twin, already: true };
  return { row: await storeShelfWork(freeName(name, rows), snapshot), already: false };
}
/** 목록에서 알아볼 한 줄: 이름이 같은 묶음의 앞 것과 달라진 줄, 없으면 첫 원문 줄. */
export function shelfPreview(row, rows) {
  const lines = item => (item?.snapshot?.files?.find(file => file.path === item.snapshot.entry)?.source ?? '').split('\n').map(line => line.trim());
  const base = item => numbered.exec(item.name ?? '')?.[1] ?? item.name;
  const mine = lines(row), older = rows.filter(item => item.id !== row.id && base(item) === base(row)
    && (item.modifiedAt ?? 0) <= (row.modifiedAt ?? 0)).sort((a, b) => (b.modifiedAt ?? 0) - (a.modifiedAt ?? 0))[0];
  const before = new Set(older ? lines(older) : []);
  const line = mine.find(text => text && older && !before.has(text)) ?? mine.find(text => text && !text.startsWith('//') && !text.startsWith('#'));
  const letters = [...(line ?? '')];
  return { count: mine.filter(Boolean).length, line: letters.length > 60 ? letters.slice(0, 60).join('') + '…' : line ?? '' };
}

async function updateShelfWork(id, update) {
  if (!archiveId.test(id)) throw new Error('보관 작품 주소를 확인하세요.');
  const db = await openShelf();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('works', 'readwrite');
    const store = tx.objectStore('works');
    let found = false;
    const load = store.get(id);
    load.onsuccess = () => {
      if (load.result) {
        found = true;
        store.put(update(load.result));
      }
    };
    tx.oncomplete = () => found ? resolve() : reject(new Error('보관함에서 이미 지워진 작품입니다.'));
    tx.onabort = tx.onerror = () => reject(explained(tx.error));
  });
}

export function renameShelfWork(id, input) {
  const name = shelfName(input);
  return updateShelfWork(id, row => ({ ...row, name, modifiedAt: Date.now() }));
}

export function markShelfWorkOpened(id) {
  return updateShelfWork(id, row => ({ ...row, lastOpenedAt: Date.now() }));
}

export function deleteShelfWork(id) {
  return operate('readwrite', store => store.delete(id));
}

export function shelfFile(row) {
  const data = { format, name: shelfName(row.name), snapshot: shelfSnapshot(row.snapshot) };
  return new Blob([JSON.stringify(data, null, 0)], { type: 'application/json' });
}

export async function importShelfFile(file) {
  if (file.size > maximumBytes + 2048) throw new Error('보관 파일이 허용 크기를 넘습니다.');
  const text = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
  let value;
  try { value = JSON.parse(text); }
  catch { throw new Error('보관 파일 내용을 읽을 수 없습니다.'); }
  if (value?.format !== format) throw new Error('셈그림 보관함에서 내보낸 파일을 선택하세요.');
  // 같은 파일을 두 번 가져와도 목록에서 가를 수 있게 이름에 (2)를 붙인다.
  return storeShelfWork(freeName(shelfName(value.name), await listShelf()), value.snapshot);
}
