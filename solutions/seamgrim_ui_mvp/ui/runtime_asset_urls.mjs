const paths = {"/ui/wasm/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.3de4277144915401ec9e341963c193651c426e4b3e5b5764fb69e76be546969e.js","/ui/wasm/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.f90214820d962505676b670bf1aaefce9951e15737dffac4558fd52231e4da88.detjson","/ui/wasm/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.ded67658e819d7240bb50b21949784cac703bdd6b50b688a7082fe4909b32175.wasm","/ui/wasm/starter/ddonirang_tool.js":"/ui/wasm/fixed/ddonirang_tool.3de4277144915401ec9e341963c193651c426e4b3e5b5764fb69e76be546969e.js","/ui/wasm/starter/ddonirang_tool.manifest.detjson":"/ui/wasm/fixed/ddonirang_tool.manifest.06bf811d6162fa9e4573e14a640514f7a59298b085506235eb5aa221bf501e24.detjson","/ui/wasm/starter/ddonirang_tool_bg.wasm":"/ui/wasm/fixed/ddonirang_tool_bg.ded67658e819d7240bb50b21949784cac703bdd6b50b688a7082fe4909b32175.wasm","/ui/wasm_ddn_wrapper.js":"/ui/wasm_ddn_wrapper.57184caa27e0d17fe2e37b7d2b2d0f6f15807e0640b0d01c9d29a84fd1a52e81.js","/ui/runtime/wasm_vm_runtime.js":"/ui/runtime/wasm_vm_runtime.106f76259a9a033eaf33e42a89204df6c0f2cf740f52a5b3d57930011d9417ee.js","/ui/runtime/runtime_bridge.js":"/ui/runtime/runtime_bridge.2bebee901866ec0d7f7fbc1acb4fbb5e5551ef5323477bb6215d8ceff749252e.js"};
export const starterVerificationInputs = ["/ui/wasm/fixed/ddonirang_tool.manifest.06bf811d6162fa9e4573e14a640514f7a59298b085506235eb5aa221bf501e24.detjson","/ui/wasm/fixed/ddonirang_tool.3de4277144915401ec9e341963c193651c426e4b3e5b5764fb69e76be546969e.js","/ui/wasm_ddn_wrapper.57184caa27e0d17fe2e37b7d2b2d0f6f15807e0640b0d01c9d29a84fd1a52e81.js"];
const immutablePaths = new Set(Object.values(paths));
const localOrigin = new URL(import.meta.url).origin;
const storageName = 'seamgrim-verified-engine-v1';
export const primaryRuntime = {"bytes":21076862,"path":"/ui/wasm/fixed/ddonirang_tool_bg.ded67658e819d7240bb50b21949784cac703bdd6b50b688a7082fe4909b32175.wasm","sha256":"ded67658e819d7240bb50b21949784cac703bdd6b50b688a7082fe4909b32175"};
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
    bytes: response.ok ? await runtimeBytes(response, input) : null,
  }));
}

async function readRuntime(input, options, consume) {
  const url = new URL(input, import.meta.url);
  const fixed = url.origin === localOrigin && immutablePaths.has(url.pathname);
  if (fixed && url.pathname.endsWith('.wasm')) {
    if(globalThis.navigator?.locks && typeof WorkerGlobalScope!=='undefined'&&globalThis instanceof WorkerGlobalScope){
      await navigator.locks.request('seamgrim-engine-warm',()=>{});
    }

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

// The book and the worker share the verified engine cache, not a second runtime.
let warming;
export function warmBookEngine(onBytes) {
  if (warming) return warming;
  const url=immutableRuntimeURL('../ui/wasm/ddonirang_tool_bg.wasm');
  const hash=url?.pathname.match(/\.([a-f0-9]{64})\.wasm$/)?.[1];
  if (!hash || !globalThis.crypto?.subtle || !globalThis.caches) return Promise.resolve();
  warming=(async()=>{
    const cache=await caches.open(storageName).catch(()=>null);
    if(!cache || await cache.match(url))return;
    const response=await fetchImmutableRuntime(url);
    if(!response.ok || !response.body)throw Error('engine download');
    const reader=response.body.getReader(),parts=[];
    let count=0;
    onBytes(0);
    for(;;){
      const {done,value}=await reader.read();
      if(done)break;
      parts.push(value);count+=value.byteLength;onBytes(count);
    }
    const blob=new Blob(parts,{type:'application/wasm'});
    const digest=await crypto.subtle.digest('SHA-256',await blob.arrayBuffer());
    if(Array.from(new Uint8Array(digest),x=>x.toString(16).padStart(2,'0')).join('')!==hash)
      throw Error('engine digest');
    await cache.put(url,new Response(blob)).catch(()=>{});
  })().finally(()=>{warming=null});
  return warming;
}

// Only a worker fetching an engine reports decoded bytes. The loader still verifies the digest.
async function runtimeBytes(response,input){
 if(typeof WorkerGlobalScope==='undefined'||!(globalThis instanceof WorkerGlobalScope)||
    !new URL(input,import.meta.url).pathname.endsWith('.wasm')||!response.body)
   return response.arrayBuffer();
 const reader=response.body.getReader(),chunks=[];
 let size=0,last=-Infinity;
 for(;;){
   const {done,value}=await reader.read();
   if(done)break;
   chunks.push(value);size+=value.byteLength;
   const now=performance.now();
   if(now-last>=1000){last=now;globalThis.postMessage({kind:'engineDownload',bytes:size,total:21076862});}
 }
 return new Blob(chunks).arrayBuffer();
}
