const paths = {"/ui/wasm/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.96cff88e9acf7d23f2ccb6422d838056fa0492b81a8c8cd724e2394ffb5762bd.js","/ui/wasm/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.b18c9762ecf8a358afcd17e9178d1550c7a1677b057c1fa8bcc5449e5366256c.detjson","/ui/wasm/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.fd93022727f239a35f73122c1d3628c36cef91935918287c65b4b6f6e60440b6.wasm","/ui/wasm/starter/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.a778c8fabe3d413c6b7c281a703519336da9184e85b56a02d85705e88a77e7a9.js","/ui/wasm/starter/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.47bf45baa7f13d46cf6eabe0f815bcb25f306b14f4e22175fe2410ea9175a2f8.detjson","/ui/wasm/starter/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.fbc721552c26194962c6d2c1218cceea206d0f7489e0fefebcece075bb055088.wasm","/ui/wasm_ddn_wrapper.js":"/ui/wasm_ddn_wrapper.7fc386ea0d29fbfaed355ed1cd5e124f03e151d0e8744d5d8c15673acf0b4fe7.js"};
export const starterVerificationInputs = ["/ui/wasm/fixed/ddonirang_tool.manifest.47bf45baa7f13d46cf6eabe0f815bcb25f306b14f4e22175fe2410ea9175a2f8.detjson","/ui/wasm/fixed/ddonirang_tool.a778c8fabe3d413c6b7c281a703519336da9184e85b56a02d85705e88a77e7a9.js","/ui/wasm_ddn_wrapper.7fc386ea0d29fbfaed355ed1cd5e124f03e151d0e8744d5d8c15673acf0b4fe7.js"];
const immutablePaths = new Set(Object.values(paths));
const localOrigin = new URL(import.meta.url).origin;
const storageName = 'seamgrim-verified-engine-v1';
export const primaryRuntime = {"bytes":11115896,"path":"/ui/wasm/fixed/ddonirang_tool_bg.fbc721552c26194962c6d2c1218cceea206d0f7489e0fefebcece075bb055088.wasm","sha256":"fbc721552c26194962c6d2c1218cceea206d0f7489e0fefebcece075bb055088"};
const starterStore = 'seamgrim-verified-engine-body-v1';
const starterSlot = 'primary';
const starterHint = 'seamgrim.verified-engine-body.v1';

function accessStarterStore(mode, action) {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open(starterStore, 1);
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      reject(new Error('The optional engine cache did not respond.'));
    }, 300);
    const finish = (callback, value) => {
      clearTimeout(timer);
      callback(value);
    };
    opening.onupgradeneeded = () => opening.result.createObjectStore('artifacts');
    opening.onerror = () => finish(reject, opening.error);
    opening.onblocked = () => finish(reject, new Error('The optional engine cache is busy.'));
    opening.onsuccess = () => {
      const db = opening.result;
      if (timedOut) {
        db.close();
        return;
      }
      try {
        const transaction = db.transaction('artifacts', mode);
        transaction.onabort = transaction.onerror = () => {
          db.close();
          finish(reject, transaction.error);
        };
        const result = action(transaction.objectStore('artifacts'));
        transaction.oncomplete = () => {
          db.close();
          finish(resolve, result.result);
        };
      } catch (error) {
        db.close();
        finish(reject, error);
      }
    };
  });
}

function forgetStarterHint() {
  try {
    const hints = globalThis.localStorage;
    if (hints?.getItem(starterHint) === primaryRuntime.sha256) hints.removeItem(starterHint);
  } catch { /* Browser preferences can disable optional storage. */ }
}

async function starterDigestMatches(bytes) {
  if (bytes.byteLength !== primaryRuntime.bytes || !globalThis.crypto?.subtle) return false;
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  const sha256 = Array.from(hash, octet => octet.toString(16).padStart(2, '0')).join('');
  return sha256 === primaryRuntime.sha256;
}

async function readStoredStarter() {
  try {
    if (globalThis.localStorage?.getItem(starterHint) !== primaryRuntime.sha256) return null;
    const stored = await accessStarterStore('readonly', cache => cache.get(starterSlot));
    if (stored?.sha256 === primaryRuntime.sha256 && stored.body instanceof ArrayBuffer
        && await starterDigestMatches(stored.body)) {
      return new Response(stored.body, {headers: {'Content-Type': 'application/wasm'}});
    }
    forgetStarterHint();
  } catch {
    forgetStarterHint();
  }
  return null;
}

async function rememberVerifiedStarter(body) {
  try {
    const hints = globalThis.localStorage;
    if (!hints || hints.getItem(starterHint) === primaryRuntime.sha256) return;
    await accessStarterStore('readwrite', cache => cache.put({sha256: primaryRuntime.sha256, body}, starterSlot));
    hints.setItem(starterHint, primaryRuntime.sha256);
  } catch { /* The disposable engine cache is optional. */ }
}

export function immutableRuntimeURL(input) {
  const url = new URL(input, import.meta.url);
  return url.origin === localOrigin && Object.hasOwn(paths, url.pathname)
    ? new URL(paths[url.pathname], url) : null;
}
export function fetchImmutableRuntime(input, options = {}) {
  return readRuntime(input, options, response => response);
}

export function fetchImmutableRuntimeBytes(input, options = {}) {
  return readRuntime(input, options, async response => ({
    response,
    bytes: response.ok ? await response.arrayBuffer() : null,
  }));
}

async function readRuntime(input, options, consume) {
  const url = new URL(input, import.meta.url);
  const fixed = url.origin === localOrigin && immutablePaths.has(url.pathname);
  if (fixed && url.pathname.endsWith('.wasm')) {
    try {
      const hit = await (await caches.open(storageName)).match(url);
      if (hit) return await consume(hit);
    } catch { /* A browser may disable optional cache storage. */ }
    if (url.pathname === primaryRuntime.path) {
      const stored = await readStoredStarter();
      if (stored) return await consume(stored);
    }
  }
  if (fixed) {
    try {
      return await consume(await fetch(url, {...options, cache: 'force-cache'}));
    } catch (error) {
      if (options.signal?.aborted) throw error;
      // A cache write can fail after headers, while the consumer reads the body.
      // Retry without HTTP cache, then leave the artifact hash checks to the loader.
    }
  }
  return consume(await fetch(url, {...options, cache: 'no-store'}));
}
export async function storeVerifiedPrimaryRuntime(bytes, onVerified) {
  if (!await starterDigestMatches(bytes)) return;
  onVerified(bytes.buffer);
  void rememberVerifiedStarter(bytes.buffer);
  try {
    const cache = await caches.open(storageName);
    const url = new URL(primaryRuntime.path, import.meta.url);
    if (!await cache.match(url)) {
      await cache.put(url, new Response(bytes, {headers: {'Content-Type': 'application/wasm'}}));
    }
  } catch { /* Use the standard HTTP response when storage is unavailable. */ }
}
