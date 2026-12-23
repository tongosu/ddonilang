const paths = {"/ui/wasm/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.2fd0342298c7ca67f6682bcc74368646802477f2d23fbc6c974895c1c30adfc5.js","/ui/wasm/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.5be27c48e0dc9b498335bff2f9f6f970ae4b2c4062c93b560ad08a71f7a48c52.detjson","/ui/wasm/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.86c9bbf2d7dda98a6eee3378e1dbd3f4dae1726de4551a7b3f219a3d224538cf.wasm","/ui/wasm/starter/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.c45aea5ea7ee593a8e8b57875236a65dc0deb09b4744f0a58ca690c3ae6c1ed3.js","/ui/wasm/starter/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.8d445ff756407b867a3d72131dd5fc93b9b616a1892363ae69b6e8f7f974268c.detjson","/ui/wasm/starter/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.440e7ff2570987c838d7f518cdd26e0f04edc50134cae96186c0ce3fccc2b8d7.wasm","/ui/wasm_ddn_wrapper.js":"/ui/wasm_ddn_wrapper.4e2db2d511646f6e3bed607a0595c92387ce4ef1b7f1d31a3b9f3eec4eec3591.js"};
export const starterVerificationInputs = ["/ui/wasm/fixed/ddonirang_tool.manifest.8d445ff756407b867a3d72131dd5fc93b9b616a1892363ae69b6e8f7f974268c.detjson","/ui/wasm/fixed/ddonirang_tool.c45aea5ea7ee593a8e8b57875236a65dc0deb09b4744f0a58ca690c3ae6c1ed3.js","/ui/wasm_ddn_wrapper.4e2db2d511646f6e3bed607a0595c92387ce4ef1b7f1d31a3b9f3eec4eec3591.js"];
const immutablePaths = new Set(Object.values(paths));
const localOrigin = new URL(import.meta.url).origin;
const storageName = 'seamgrim-verified-engine-v1';
export const primaryRuntime = {"bytes":10848096,"path":"/ui/wasm/fixed/ddonirang_tool_bg.440e7ff2570987c838d7f518cdd26e0f04edc50134cae96186c0ce3fccc2b8d7.wasm","sha256":"440e7ff2570987c838d7f518cdd26e0f04edc50134cae96186c0ce3fccc2b8d7"};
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
