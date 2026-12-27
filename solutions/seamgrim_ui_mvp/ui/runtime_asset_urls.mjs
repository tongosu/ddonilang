const paths = {"/ui/wasm/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.7c912cb6eaf82cbfd34840e5dad99398e1673d31e3694a0dacef3d4c5a1fc0f0.js","/ui/wasm/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.4ce0317764abe54da36d3f5b43a6cfaa09ca51453891af997120e3b8ca41f427.detjson","/ui/wasm/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.d4fd392941ec92b4a621b670b4a9ea4d6c94664aa927d17f2bbc334ece5a2452.wasm","/ui/wasm/starter/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.126adadba430f3d4732233bb7efba3307dbbdbcc46ebac8d13169f0770a3791e.js","/ui/wasm/starter/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.54edefa32361aa6401810fd97befeee8b73b0a8cdb4856542fcfa85a7dd9a1a6.detjson","/ui/wasm/starter/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.7e0b032f0eb8df58716a98f55a99a67051277060c48a64af6c06ded8040d793f.wasm","/ui/wasm_ddn_wrapper.js":"/ui/wasm_ddn_wrapper.4e2db2d511646f6e3bed607a0595c92387ce4ef1b7f1d31a3b9f3eec4eec3591.js"};
export const starterVerificationInputs = ["/ui/wasm/fixed/ddonirang_tool.manifest.54edefa32361aa6401810fd97befeee8b73b0a8cdb4856542fcfa85a7dd9a1a6.detjson","/ui/wasm/fixed/ddonirang_tool.126adadba430f3d4732233bb7efba3307dbbdbcc46ebac8d13169f0770a3791e.js","/ui/wasm_ddn_wrapper.4e2db2d511646f6e3bed607a0595c92387ce4ef1b7f1d31a3b9f3eec4eec3591.js"];
const immutablePaths = new Set(Object.values(paths));
const localOrigin = new URL(import.meta.url).origin;
const storageName = 'seamgrim-verified-engine-v1';
export const primaryRuntime = {"bytes":11359097,"path":"/ui/wasm/fixed/ddonirang_tool_bg.7e0b032f0eb8df58716a98f55a99a67051277060c48a64af6c06ded8040d793f.wasm","sha256":"7e0b032f0eb8df58716a98f55a99a67051277060c48a64af6c06ded8040d793f"};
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
