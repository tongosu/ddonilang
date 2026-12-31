const paths = {"/ui/wasm/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.c24638f56301af5eaf343b13246cd9c9ca07b3a7da66f89a72a0d0b9fe726d62.js","/ui/wasm/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.463ebf3008672e4a0ee13196270b711f1477b43b68546b88d26ced584a78981b.detjson","/ui/wasm/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.53d4adc98df57757ce797191a2c706b0005890e4d2ba71eaa02dc292b26792a9.wasm","/ui/wasm/starter/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.c24638f56301af5eaf343b13246cd9c9ca07b3a7da66f89a72a0d0b9fe726d62.js","/ui/wasm/starter/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.62c502ba4d89125acfbf6b039101bff4f56528a918c7ace3d8073a037b579828.detjson","/ui/wasm/starter/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.53d4adc98df57757ce797191a2c706b0005890e4d2ba71eaa02dc292b26792a9.wasm","/ui/wasm_ddn_wrapper.js":"/ui/wasm_ddn_wrapper.22506590276108d669b028c4fc11ac4c2706a8b91ef0e5442d68c22990e99235.js","/ui/runtime/wasm_vm_runtime.js":"/ui/runtime/wasm_vm_runtime.fad6556f25643df49ae48e866aea17dde70e15b561f34a88d504528617f237a4.js","/ui/runtime/runtime_bridge.js":"/ui/runtime/runtime_bridge.2bebee901866ec0d7f7fbc1acb4fbb5e5551ef5323477bb6215d8ceff749252e.js"};
export const starterVerificationInputs = ["/ui/wasm/fixed/ddonirang_tool.manifest.8d4c21bacf512c89213b86c671d7805a8f157bcc8b7d798ecd5f4138cc551199.detjson","/ui/wasm/fixed/ddonirang_tool.fa5f5b6c33e029f40002300dd480e8c6da729d90a665edbcbee1216e6e23fc85.js","/ui/wasm_ddn_wrapper.22506590276108d669b028c4fc11ac4c2706a8b91ef0e5442d68c22990e99235.js"];
const immutablePaths = new Set(Object.values(paths));
const localOrigin = new URL(import.meta.url).origin;
const storageName = 'seamgrim-verified-engine-v1';
export const primaryRuntime = {"bytes":20686595,"path":"/ui/wasm/fixed/ddonirang_tool_bg.e71e5120d35ea798be0fa1611a56b5c74af81efb2f2f942f8990945c6539a5ac.wasm","sha256":"e71e5120d35ea798be0fa1611a56b5c74af81efb2f2f942f8990945c6539a5ac"};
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
