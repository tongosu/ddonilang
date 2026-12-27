// 예전 모습의 결과를 이 브라우저에 두는 일만 한다. 원문(seamgrim-work-copies)과 저장소를 나누어,
// 결과가 망가지거나 자리가 모자라도 원문은 다치지 않게 한다.
import { sha256 } from './work_copies_store.mjs';
const databaseName = 'seamgrim-work-copy-results', storeName = 'results';
export const resultFormat = 'seamgrim.work-copy-result.v0-trial';
export const resultLimits = Object.freeze({ resultBytes: 256 * 1024, perCopy: 10, totalBytes: 8 * 1024 * 1024 });
const encoder = new TextEncoder();

let database;
function open() {
  database ??= new Promise((resolve, reject) => {
    const request = indexedDB.open(databaseName, 1);
    // 열쇠는 [사본 번호, 때, 크기, 결과 번호]다. 글을 읽지 않고도 오래된 것과 크기를 안다.
    request.onupgradeneeded = () => { request.result.createObjectStore(storeName); };
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error('blocked'));
    request.onsuccess = () => {
      request.result.onversionchange = () => { request.result.close(); database = null; };
      resolve(request.result);
    };
  }).catch(error => { database = null; throw error; });
  return database;
}
async function transact(mode, action) {
  const db = await open();
  return new Promise((resolve, reject) => {
    let result;
    const transaction = db.transaction(storeName, mode);
    transaction.oncomplete = () => resolve(result);
    transaction.onabort = transaction.onerror = () => reject(transaction.error ?? new Error('aborted'));
    action(transaction.objectStore(storeName), value => { result = value; });
  });
}
const ofCopy = copyId => IDBKeyRange.bound([copyId], [copyId, []]);
const byAge = (a, b) => a[1] - b[1];

export const resultKeys = () => transact('readonly', (store, done) => {
  const request = store.getAllKeys();
  request.onsuccess = () => done(request.result);
});
export const removeResultsOf = copyId => transact('readwrite', store => { store.delete(ofCopy(copyId)); });

/** 주인인 사본이 없어진 결과를 지운다. keys는 사본 목록보다 먼저 읽은 것이어야 다른 탭이 막 넣은 것을 지우지 않는다. */
export async function sweepResults(keys, copyIds) {
  const alive = new Set(copyIds), orphans = keys.filter(key => !alive.has(key[0]));
  if (orphans.length) await transact('readwrite', store => { for (const key of orphans) store.delete(key); });
}
/** 오래된 결과를 절반 지운다. 지운 것이 없으면 0. */
export const dropOldResults = () => transact('readwrite', (store, done) => {
  const request = store.getAllKeys();
  request.onsuccess = () => {
    const old = request.result.sort(byAge).slice(0, Math.ceil(request.result.length / 2));
    for (const key of old) store.delete(key);
    done(old.length);
  };
});
/** 브라우저의 자리가 모자라면 결과부터 지우고 다시 해 본다. 원문은 지우지 않는다. */
export async function withRoom(action) {
  for (;;) {
    try { return await action(); } catch (error) {
      if (error?.name !== 'QuotaExceededError' || !await dropOldResults().catch(() => 0)) throw error;
    }
  }
}

export async function storeResult(result, limits = resultLimits) {
  const body = JSON.stringify(result), bytes = encoder.encode(body).length;
  if (bytes > limits.resultBytes) throw new Error('result too large');
  const record = { format: resultFormat, body, sha256: await sha256(body) }, key = [result.copyId, result.at, bytes, result.id];
  await withRoom(() => transact('readwrite', store => {
    const request = store.getAllKeys();
    request.onsuccess = () => {
      const all = request.result.sort(byAge), own = all.filter(item => item[0] === result.copyId);
      const gone = new Set(own.slice(0, Math.max(0, own.length - limits.perCopy + 1)));
      let used = bytes + all.reduce((sum, item) => sum + (gone.has(item) ? 0 : item[2]), 0);
      for (const item of all) {
        if (used <= limits.totalBytes) break;
        if (!gone.has(item)) { gone.add(item); used -= item[2]; }
      }
      for (const item of gone) store.delete(item);
      store.put(record, key);
    };
  }));
}

/** 사본 하나의 결과들. 남길 때와 글자가 다르거나 다른 원문의 것이면 result가 null이다. 값을 지어 채우지 않는다. */
export async function readResults(copy) {
  const rows = await transact('readonly', (store, done) => {
    const found = [], request = store.openCursor(ofCopy(copy.id));
    request.onsuccess = () => {
      const cursor = request.result;
      if (!cursor) { done(found); return; }
      found.push([cursor.key, cursor.value]);
      cursor.continue();
    };
  });
  return Promise.all(rows.map(async ([key, record]) => {
    let result = null;
    try {
      if (record.format === resultFormat && await sha256(record.body) === record.sha256) {
        const read = JSON.parse(record.body);
        if (read.id === key[3] && read.copyId === copy.id && read.copySha256 === copy.sha256) result = read;
      }
    } catch { /* 읽지 못한 것은 null로 둔다. */ }
    return { id: key[3], at: key[1], result };
  }));
}
