// 자동 사본을 이 브라우저에 두는 일만 한다. 화면과 실행을 모른다.
const databaseName = 'seamgrim-work-copies';
export const copyFormat = 'seamgrim.work-copy.v0-trial';
export const copyFileFormat = 'seamgrim.work-copy-file.v0-trial';
export const copyLimits = Object.freeze({ copyBytes: 8 * 1024 * 1024, automaticPerWork: 20, totalBytes: 64 * 1024 * 1024 });
const encoder = new TextEncoder();
export async function sha256(text) {
  return [...new Uint8Array(await crypto.subtle.digest('SHA-256', encoder.encode(text)))]
    .map(byte => byte.toString(16).padStart(2, '0')).join('');
}
const contentText = copy => JSON.stringify([copy.profile, copy.root, copy.entry,
  copy.files.map(file => [file.path, file.role, file.sha256])]);
const failure = (code, message) => Object.assign(new Error(message), { copyCode: code });

/** 원문과 잠금글을 한 덩이로 묶는다. */
export async function makeCopy({ line, title, reason, profile, root, entry, files, lock, missing, version }) {
  const copy = { format: copyFormat, id: crypto.randomUUID(), line, title, reason, name: '', at: Date.now(), version,
    profile, root, entry, lock, missing: [...missing],
    files: await Promise.all([...files].sort((a, b) => a.path < b.path ? -1 : 1).map(async file =>
      ({ path: file.path, role: file.role, source: file.source, sha256: await sha256(file.source) }))) };
  copy.sha256 = await sha256(contentText(copy));
  copy.bytes = encoder.encode(JSON.stringify(copy)).length;
  return copy;
}

/** 읽은 사본이 남길 때와 글자까지 같은지 본다. */
export async function copyIsIntact(copy) {
  if (copy?.format !== copyFormat || !Array.isArray(copy.files) || !copy.files.length) return false;
  for (const file of copy.files) {
    if (typeof file?.source !== 'string' || await sha256(file.source) !== file.sha256) return false;
  }
  return copy.files.some(file => file.path === copy.entry) && await sha256(contentText(copy)) === copy.sha256;
}

let database;
function open() {
  database ??= new Promise((resolve, reject) => {
    const request = indexedDB.open(databaseName, 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore('copies', { keyPath: 'id' }).createIndex('line', 'line');
      request.result.createObjectStore('lines', { keyPath: 'key' });
    };
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error('blocked'));
    request.onsuccess = () => {
      request.result.onversionchange = () => { request.result.close(); database = null; };
      resolve(request.result);
    };
  }).catch(error => { database = null; throw error; });
  return database;
}
async function transact(stores, mode, action) {
  const db = await open();
  return new Promise((resolve, reject) => {
    let result, stopped;
    const transaction = db.transaction(stores, mode, mode === 'readwrite' ? { durability: 'strict' } : undefined);
    transaction.oncomplete = () => resolve(result);
    transaction.onabort = transaction.onerror = () => reject(stopped ?? transaction.error ?? new Error('aborted'));
    const stop = error => { stopped = error; try { transaction.abort(); } catch { reject(error); } };
    try { action(transaction, value => { result = value; }, stop); } catch (error) { stop(error); }
  });
}
const readAll = () => transact('copies', 'readonly', (transaction, done) => {
  const request = transaction.objectStore('copies').getAll();
  request.onsuccess = () => done(request.result);
});
export const listCopies = async () => (await readAll()).sort((a, b) => b.at - a.at);
export const readCopy = id => transact('copies', 'readonly', (transaction, done) => {
  const request = transaction.objectStore('copies').get(id);
  request.onsuccess = () => done(request.result);
});

/** 넣기와 오래된 것 빼기를 한 거래로 묶는다. 탭이 둘이어도 개수가 맞는다. */
export async function storeCopy(copy, limits = copyLimits) {
  if (copy.bytes > limits.copyBytes) throw failure('large', 'copy too large');
  const outcome = await transact('copies', 'readwrite', (transaction, done, stop) => {
    const store = transaction.objectStore('copies'), request = store.getAll();
    request.onsuccess = () => { try {
      const all = request.result, own = all.filter(item => item.line === copy.line).sort((a, b) => b.at - a.at);
      if (own[0]?.sha256 === copy.sha256) { done({ stored: false, copy: own[0] }); return; }
      const surplus = own.filter(item => !item.name).slice(limits.automaticPerWork - 1);
      const gone = new Set(surplus.map(item => item.id));
      const used = all.reduce((sum, item) => sum + (gone.has(item.id) ? 0 : item.bytes ?? 0), 0);
      if (used + copy.bytes > limits.totalBytes) throw failure('full', 'copy store full');
      for (const item of surplus) store.delete(item.id);
      store.add(copy);
      done({ stored: true, copy });
    } catch (error) { stop(error); } };
  });
  // 바로 앞 사본과 같아서 넣지 않았어도, 그 사본이 멀쩡할 때만 남아 있다고 말한다.
  if (!await copyIsIntact(await readCopy(outcome.copy.id))) {
    if (outcome.stored) { await removeCopy(outcome.copy.id).catch(() => {}); throw failure('mismatch', 'copy readback mismatch'); }
    await transact('copies', 'readwrite', transaction => { transaction.objectStore('copies').add(copy); });
    if (!await copyIsIntact(await readCopy(copy.id))) throw failure('mismatch', 'copy readback mismatch');
    return { stored: true, copy };
  }
  return outcome;
}
export const removeCopy = id => transact('copies', 'readwrite', transaction => { transaction.objectStore('copies').delete(id); });
export const nameCopy = (id, name) => transact('copies', 'readwrite', transaction => {
  const store = transaction.objectStore('copies'), request = store.get(id);
  request.onsuccess = () => { if (request.result) store.put({ ...request.result, name }); };
});
/** 보관함에서 다시 연 작품이 같은 줄기를 잇게 적는다. */
export const rememberLine = (key, line) => transact('lines', 'readwrite', transaction => { transaction.objectStore('lines').put({ key, line }); });
export const findLine = async key => (await transact('lines', 'readonly', (transaction, done) => {
  const request = transaction.objectStore('lines').get(key);
  request.onsuccess = () => done(request.result);
}))?.line ?? null;

export async function copyFileText(copy) {
  const body = JSON.stringify(copy);
  return JSON.stringify({ format: copyFileFormat, sha256: await sha256(body), body }, null, 1);
}
export async function readCopyFile(text) {
  let file;
  try { file = JSON.parse(text); } catch { throw failure('notCopyFile', 'not a copy file'); }
  if (file?.format !== copyFileFormat || typeof file.body !== 'string') throw failure('notCopyFile', 'not a copy file');
  if (await sha256(file.body) !== file.sha256) throw failure('broken', 'copy file changed');
  const copy = JSON.parse(file.body);
  if (!await copyIsIntact(copy)) throw failure('broken', 'copy file changed');
  return copy;
}
