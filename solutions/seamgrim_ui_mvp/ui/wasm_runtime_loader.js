import { immutableRuntimeURL, fetchImmutableRuntime, fetchImmutableRuntimeBytes } from './runtime_asset_urls.mjs';
import { parseGuideMetaHeader } from "./components/guide_meta.js";

const MODULE_BASE_URL = import.meta.url;

export function stripMetaHeader(text) {
  const parsed = parseGuideMetaHeader(text);
  return String(parsed?.body ?? "");
}

function normalizeStatusLines(lines) {
  if (Array.isArray(lines)) return lines;
  if (typeof lines === "string") return [lines];
  return [];
}

function canRequireWasmArtifactManifest() {
  return (typeof window !== "undefined" || typeof WorkerGlobalScope !== "undefined")
    && typeof fetch === "function" && Boolean(globalThis.crypto?.subtle);
}

function urlWithCacheBust(url, cacheBust) {
  const out = new URL(String(url), MODULE_BASE_URL);
  const fixed = immutableRuntimeURL(out);
  if (fixed) return fixed.href;
  const token = String(cacheBust ?? "").trim();
  if (token) {
    out.searchParams.set("v", token);
  }
  return out.href;
}

function resolveModuleUrl(modulePath) {
  return new URL(String(modulePath ?? "./wasm/ddonirang_tool.js"), MODULE_BASE_URL);
}

function resolveArtifactManifestUrl(modulePath, artifactManifestPath) {
  if (artifactManifestPath) {
    return new URL(String(artifactManifestPath), MODULE_BASE_URL);
  }
  const moduleUrl = resolveModuleUrl(modulePath);
  return new URL("ddonirang_tool.manifest.detjson", moduleUrl);
}

function bytesToHex(bytes) {
  return [...new Uint8Array(bytes)].map((value) => value.toString(16).padStart(2, "0")).join("");
}

async function sha256HexFromBuffer(buffer) {
  if (!globalThis.crypto?.subtle) {
    throw new Error("crypto.subtle API가 없어 WASM 산출물 해시를 검증할 수 없습니다.");
  }
  return bytesToHex(await globalThis.crypto.subtle.digest("SHA-256", buffer));
}

async function sha256HexFromText(text) {
  const encoded = new TextEncoder().encode(String(text ?? ""));
  return sha256HexFromBuffer(encoded);
}

const RAW_BYTES_SHA256_MODE = "raw_bytes_sha256";
const CRLF_TO_LF_SHA256_MODE = "crlf_to_lf_then_sha256";

function canonicalizeCrLfBuffer(buffer) {
  const input = new Uint8Array(buffer);
  const output = new Uint8Array(input.length);
  let write = 0;
  for (let read = 0; read < input.length; read += 1) {
    if (input[read] === 13 && input[read + 1] === 10) continue;
    output[write] = input[read];
    write += 1;
  }
  return output.slice(0, write);
}

function makeArtifactDiag(code, message, detail = "") {
  return {
    code,
    message,
    detail: String(detail ?? ""),
  };
}

async function sha256HexForMode(buffer, mode, field) {
  if (mode === RAW_BYTES_SHA256_MODE) return sha256HexFromBuffer(buffer);
  if (mode === CRLF_TO_LF_SHA256_MODE) {
    return sha256HexFromBuffer(canonicalizeCrLfBuffer(buffer));
  }
  throw makeArtifactDiag(
    "E_WASM_ARTIFACT_MANIFEST_INVALID",
    "WASM 산출물 manifest의 해시 모드가 올바르지 않습니다.",
    `${field}:${mode}`,
  );
}

async function fetchArrayBufferOrThrow(url, code, message) {
  let artifact;
  try {
    artifact = await fetchImmutableRuntimeBytes(url);
  } catch (err) {
    throw makeArtifactDiag(code, message, err?.message ?? String(err ?? ""));
  }
  if (!artifact.response.ok) {
    const { status, statusText } = artifact.response;
    throw makeArtifactDiag(code, message, [status, statusText].join(" ").trim());
  }
  return artifact.bytes;
}

async function fetchJsonOrThrow(url, code, message) {
  let response;
  try {
    response = await fetchImmutableRuntime(url);
  } catch (err) {
    throw makeArtifactDiag(code, message, err?.message ?? String(err ?? ""));
  }
  if (!response.ok) {
    throw makeArtifactDiag(code, message, `${response.status} ${response.statusText}`.trim());
  }
  try {
    return await response.json();
  } catch (err) {
    throw makeArtifactDiag("E_WASM_ARTIFACT_MANIFEST_INVALID", "WASM 산출물 manifest를 해석할 수 없습니다.", err?.message ?? String(err ?? ""));
  }
}

async function verifyWasmArtifactManifest({
  modulePath,
  cacheBust,
  artifactManifestPath = null,
  suppliedWasm = null,
} = {}) {
  const moduleUrl = resolveModuleUrl(modulePath);
  const manifestUrl = resolveArtifactManifestUrl(modulePath, artifactManifestPath);
  const bindingUrl = urlWithCacheBust(moduleUrl.href, cacheBust);
  const readBinding = () => fetchArrayBufferOrThrow(
    bindingUrl,
    "E_WASM_ARTIFACT_JS_FETCH_FAILED",
    "WASM JS 바인딩을 검증용으로 불러오지 못했습니다.",
  );
  const binding = immutableRuntimeURL(moduleUrl)
    ? readBinding().then(bytes => ({ bytes }), error => ({ error }))
    : null;
  const manifest = await fetchJsonOrThrow(
    urlWithCacheBust(manifestUrl.href, cacheBust),
    "E_WASM_ARTIFACT_MANIFEST_FETCH_FAILED",
    "WASM 산출물 manifest를 불러오지 못했습니다.",
  );
  if (!manifest || typeof manifest !== "object" || manifest.schema !== "ddn.wasm_artifact_manifest.v1") {
    throw makeArtifactDiag(
      "E_WASM_ARTIFACT_MANIFEST_INVALID",
      "WASM 산출물 manifest 형식이 올바르지 않습니다.",
      String(manifest?.schema ?? ""),
    );
  }
  const artifactId = String(manifest.artifact_id ?? "").trim();
  const expectedJs = String(manifest.js_binding_sha256 ?? "").trim();
  const expectedWasm = String(manifest.wasm_sha256 ?? "").trim();
  const jsHashMode = String(manifest.js_binding_hash_mode ?? RAW_BYTES_SHA256_MODE).trim();
  const wasmHashMode = String(manifest.wasm_hash_mode ?? RAW_BYTES_SHA256_MODE).trim();
  if (!artifactId || !/^[0-9a-f]{64}$/i.test(expectedJs) || !/^[0-9a-f]{64}$/i.test(expectedWasm)) {
    throw makeArtifactDiag(
      "E_WASM_ARTIFACT_MANIFEST_INVALID",
      "WASM 산출물 manifest의 해시 필드가 올바르지 않습니다.",
      artifactId,
    );
  }
  if (
    ![RAW_BYTES_SHA256_MODE, CRLF_TO_LF_SHA256_MODE].includes(jsHashMode)
    || wasmHashMode !== RAW_BYTES_SHA256_MODE
  ) {
    throw makeArtifactDiag(
      "E_WASM_ARTIFACT_MANIFEST_INVALID",
      "WASM 산출물 manifest의 해시 모드가 올바르지 않습니다.",
      `js_binding_hash_mode:${jsHashMode} wasm_hash_mode:${wasmHashMode}`,
    );
  }
  const bindingResult = binding ? await binding : { bytes: await readBinding() };
  if (bindingResult.error) throw bindingResult.error;
  const jsBuffer = bindingResult.bytes;
  const wasmUrl = new URL(String(manifest.js_wasm_reference ?? "ddonirang_tool_bg.wasm"), moduleUrl);
  const wasmBuffer = suppliedWasm instanceof ArrayBuffer ? suppliedWasm : await fetchArrayBufferOrThrow(
    urlWithCacheBust(wasmUrl.href, cacheBust),
    "E_WASM_ARTIFACT_WASM_FETCH_FAILED",
    "WASM 바이너리를 검증용으로 불러오지 못했습니다.",
  );
  const actualJs = await sha256HexForMode(jsBuffer, jsHashMode, "js_binding_hash_mode");
  const actualWasm = await sha256HexForMode(wasmBuffer, wasmHashMode, "wasm_hash_mode");
  if (actualJs !== expectedJs || actualWasm !== expectedWasm) {
    throw makeArtifactDiag(
      "E_WASM_ARTIFACT_HASH_MISMATCH",
      "WASM 산출물 해시가 manifest와 일치하지 않습니다.",
      `js:${actualJs.slice(0, 16)}/${expectedJs.slice(0, 16)} wasm:${actualWasm.slice(0, 16)}/${expectedWasm.slice(0, 16)}`,
    );
  }
  const fingerprint = `sha256:${await sha256HexFromText(JSON.stringify({
    artifact_id: artifactId,
    js: expectedJs,
    js_hash_mode: jsHashMode,
    wasm: expectedWasm,
    wasm_hash_mode: wasmHashMode,
    source_tree: String(manifest.source_tree_sha256 ?? ""),
  }))}`;
  return {
    manifest,
    fingerprint,
    wasmBuffer,
    jsBuffer,
  };
}

export function createWasmLoader({
  cacheBust = Date.now(),
  modulePath = "./wasm/ddonirang_tool.js",
  wrapperPath = "./wasm_ddn_wrapper.js",
  artifactManifestPath = null,
  artifactManifestRequired = canRequireWasmArtifactManifest(),
  prefetchedWasm = null,
  moduleFactory = null,
  loadVerifiedModule = null,
  wrapperFactory = null,
  vmFactory = null,
  fallbackSource = "",
  setStatus,
  clearStatusError,
  loadingStatus = "status: wasm loading...",
  missingExportMessage = "DdnWasmVm export missing",
  formatReadyStatus,
  formatFallbackStatus,
  onModuleState = null,
  requiredExports = [],
} = {}) {
  let modulePromise=null,moduleState=null;
  const moduleId=new URL(modulePath,MODULE_BASE_URL).pathname;
  function publishModule(status,reason=null){
    moduleState={moduleId,moduleUrl:new URL(modulePath,MODULE_BASE_URL).href,status,reason,artifactFingerprint:lastArtifactFingerprint};
    try{onModuleState?.(structuredClone(moduleState));}catch{}
  }
  let vmClient = null;
  let lastBuildInfo = "";
  let lastBuildInfoDiag = null;
  let lastInitDiag = null;
  let lastPreprocessed = "";
  let lastPreprocessDiag = null;
  let lastArtifactManifest = null;
  let lastArtifactFingerprint = "";
  let lastArtifactDiag = null;

  function withCacheBust(path) {
    const sep = path.includes("?") ? "&" : "?";
    return `${path}${sep}v=${cacheBust}`;
  }

  function wasmBinaryUrlForModule(path) {
    const moduleUrl = new URL(String(path), import.meta.url);
    // Initialize exactly the binary that the actual manifest verification read.
    // Generated bindings may retain a different sibling name after packaging.
    const binaryUrl = lastArtifactManifest?.js_wasm_reference
      ? new URL(String(lastArtifactManifest.js_wasm_reference),moduleUrl) : new URL(moduleUrl);
    if(!lastArtifactManifest?.js_wasm_reference)binaryUrl.pathname=binaryUrl.pathname.replace(/\.js$/, "_bg.wasm");
    binaryUrl.searchParams.set("v", String(cacheBust));
    return binaryUrl.href;
  }

  function reset() {
    modulePromise=null;moduleState=null;
    vmClient = null;
    lastBuildInfo = "";
    lastBuildInfoDiag = null;
    lastInitDiag = null;
    lastPreprocessed = "";
    lastPreprocessDiag = null;
    lastArtifactManifest = null;
    lastArtifactFingerprint = "";
    lastArtifactDiag = null;
  }

  async function loadModule() {
    if (loadVerifiedModule) {
      const {module, manifest, fingerprint, buildInfo} = await loadVerifiedModule();
      lastArtifactManifest = manifest;
      lastArtifactFingerprint = fingerprint;
      lastBuildInfo = buildInfo;
      return module;
    }
    let wasmModule;
    let verifiedWasm;
    let verifiedStarterBinding;
    if (artifactManifestRequired) {
      const suppliedWasm = prefetchedWasm;
      prefetchedWasm = null;
      try {
        const artifact = await verifyWasmArtifactManifest({
          modulePath,
          cacheBust,
          artifactManifestPath,
          suppliedWasm,
        });
        verifiedWasm = artifact.wasmBuffer;
        if (typeof WorkerGlobalScope !== "undefined" && globalThis instanceof WorkerGlobalScope && modulePath === "./wasm/starter/ddonirang_tool.js") {
          verifiedStarterBinding = artifact.jsBuffer;
        }
        lastArtifactManifest = artifact.manifest;
        lastArtifactFingerprint = artifact.fingerprint;
        lastArtifactDiag = null;
      } catch (err) {
        const diag = err && typeof err === "object" && "code" in err
          ? err
          : makeArtifactDiag(
            "E_WASM_ARTIFACT_VERIFY_FAILED",
            "WASM 산출물 검증에 실패했습니다.",
            err?.message ?? String(err ?? ""),
          );
        lastArtifactManifest = null;
        lastArtifactFingerprint = "";
        lastArtifactDiag = diag;
        lastInitDiag = diag;
          const failure=new Error(`${diag.message}${diag.detail ? ` ${diag.detail}` : ""}`);
          failure.code=diag.code;
          failure.detail=diag.detail;
          throw failure;
      }
    }
    try {
      if (typeof moduleFactory === "function") {
        wasmModule = await moduleFactory({
          modulePath,
          cacheBust,
        });
      } else {
        if (verifiedStarterBinding) {
          const verifiedUrl = URL.createObjectURL(new Blob([verifiedStarterBinding], { type: "text/javascript" }));
          try {
            wasmModule = await import(verifiedUrl);
          } finally {
            URL.revokeObjectURL(verifiedUrl);
          }
        } else {
          wasmModule = await import(immutableRuntimeURL(resolveModuleUrl(modulePath))?.href ?? withCacheBust(modulePath));
        }
      }
    } catch (err) {
      lastInitDiag = {
        code: "E_WASM_LOADER_MODULE_LOAD_FAILED",
        message: "wasm module 로드에 실패했습니다.",
        detail: String(err?.message ?? err ?? ""),
      };
      throw err;
    }
    if (typeof wasmModule.default === "function") {
      try {
        // Manifest verification already supplies the exact binary bytes.
        // Unverified development loaders keep their existing URL handling.
        await wasmModule.default({
          module_or_path: verifiedWasm ?? wasmBinaryUrlForModule(modulePath),
        });
      } catch (err) {
        lastInitDiag = {
          code: "E_WASM_LOADER_MODULE_INIT_FAILED",
          message: "wasm module 초기화에 실패했습니다.",
          detail: String(err?.message ?? err ?? ""),
        };
        throw err;
      }
    }

    const { DdnWasmVm } = wasmModule;
    if (typeof wasmModule.wasm_build_info === "function") {
      try {
        lastBuildInfo = String(wasmModule.wasm_build_info() ?? "");
        lastBuildInfoDiag = null;
      } catch (err) {
        lastBuildInfo = "";
        lastBuildInfoDiag = {
          code: "E_WASM_BUILD_INFO_CALL_FAILED",
          message: "wasm_build_info 호출에 실패했습니다.",
          detail: String(err?.message ?? err ?? ""),
        };
      }
    }

    if (typeof DdnWasmVm !== "function") {
      lastInitDiag = {
        code: "E_WASM_LOADER_EXPORT_MISSING",
        message: "DdnWasmVm export가 없습니다.",
        detail: String(missingExportMessage ?? ""),
      };
      throw new Error(missingExportMessage);
    }

    for(const name of requiredExports){if(typeof wasmModule[name]!=='function')throw Object.assign(new Error(name+' export 누락'),{code:'E_WASM_LOADER_EXPORT_MISSING'});}
    return wasmModule;
  }
  function ensureModule() {
    if(modulePromise){if(moduleState)publishModule(moduleState.status,moduleState.reason);return modulePromise;}
    publishModule('loading');
    modulePromise=loadModule().then(value=>{publishModule('ready');return value;},error=>{
      const diag=lastInitDiag??lastArtifactDiag;
      publishModule('failed',{code:String(error?.code??diag?.code??'E_WASM_INITIALIZATION_FAILED'),message:String(error?.message??diag?.message??error),detail:String(error?.detail??diag?.detail??'')});
      throw error;
    });
    return modulePromise;
  }

  async function ensure(source) {
    if (vmClient) return vmClient;

    if (typeof setStatus === "function") {
      setStatus(normalizeStatusLines(loadingStatus));
    }
    if (typeof clearStatusError === "function") {
      clearStatusError();
    }

    const fixedWrapper = !wrapperFactory && immutableRuntimeURL(resolveModuleUrl(wrapperPath));
    const wrapperLoading = fixedWrapper
      ? import(fixedWrapper.href).then(value => ({ value }), error => ({ error }))
      : null;
    const wasmModule=await ensureModule();
    const {DdnWasmVm}=wasmModule;
    let wrapper;
    try {
      if (typeof wrapperFactory === "function") {
        wrapper = await wrapperFactory({
          wrapperPath,
          cacheBust,
        });
      } else if (wrapperLoading) {
        const result = await wrapperLoading;
        if (result.error) throw result.error;
        wrapper = result.value;
      } else {
        wrapper = await import(withCacheBust(wrapperPath));
      }
    } catch (err) {
      lastInitDiag = {
        code: "E_WASM_LOADER_WRAPPER_LOAD_FAILED",
        message: "wasm wrapper 로드에 실패했습니다.",
        detail: String(err?.message ?? err ?? ""),
      };
      throw err;
    }
    if (typeof wrapper?.DdnWasmVmClient !== "function") {
      lastInitDiag = {
        code: "E_WASM_LOADER_WRAPPER_EXPORT_MISSING",
        message: "DdnWasmVmClient export가 없습니다.",
        detail: String(wrapperPath ?? ""),
      };
      throw new Error("DdnWasmVmClient export missing");
    }
    const sourceText = vmFactory ? String(source ?? "") : stripMetaHeader(source);
    const prepareSourceText = (rawSource) => {
      const text = String(rawSource ?? "");
      if (typeof wasmModule.wasm_preprocess_source !== "function") {
        lastPreprocessed = text;
        lastPreprocessDiag = {
          code: "E_WASM_PREPROCESS_API_MISSING",
          message: "wasm_preprocess_source API가 없습니다.",
          detail: "",
        };
        return text;
      }
      try {
        const prepared = String(wasmModule.wasm_preprocess_source(text) ?? text);
        lastPreprocessed = prepared;
        lastPreprocessDiag = null;
        return prepared;
      } catch (err) {
        lastPreprocessed = text;
        lastPreprocessDiag = {
          code: "E_WASM_PREPROCESS_CALL_FAILED",
          message: "wasm_preprocess_source 호출에 실패했습니다.",
          detail: String(err?.message ?? err ?? ""),
        };
        return text;
      }
    };
    const usingFallback = !vmFactory && !sourceText.trim();
    const sourceToLoad = vmFactory ? "" : usingFallback ? String(fallbackSource ?? "") : sourceText;
    let vm;
    try {
      // The binding has a legacy constructor for creating an empty VM.
      // Pass every non-empty source through the shared V25 frontdoor below.
      vm = vmFactory ? await vmFactory(wasmModule) : new DdnWasmVm("");
    } catch (err) {
      lastInitDiag = {
        code: "E_WASM_LOADER_VM_CONSTRUCT_FAILED",
        message: "DdnWasmVm 생성에 실패했습니다.",
        detail: String(err?.message ?? err ?? ""),
      };
      throw err;
    }
    try {
      vmClient = new wrapper.DdnWasmVmClient(vm);
    } catch (err) {
      lastInitDiag = {
        code: "E_WASM_LOADER_CLIENT_CONSTRUCT_FAILED",
        message: "DdnWasmVmClient 생성에 실패했습니다.",
        detail: String(err?.message ?? err ?? ""),
      };
      throw err;
    }
    vmClient.wasmModule = wasmModule;
    lastInitDiag = null;
    vmClient.prepareSourceText = prepareSourceText;
    if (sourceToLoad.trim()) {
      try {
        vmClient.updateLogicWithSourceProfile(sourceToLoad, "v1-core-v25");
      } catch (err) {
        vmClient = null;
        vm.free?.();
        lastInitDiag = {
          code: "E_WASM_LOADER_CLIENT_UPDATELOGIC_FAILED",
          message: "글판에 맞춰 원문을 불러오지 못했습니다.",
          detail: String(err?.message ?? err ?? ""),
        };
        throw err;
      }
    }
    if (usingFallback) {
      if (typeof setStatus === "function") {
        const lines =
          typeof formatFallbackStatus === "function"
            ? formatFallbackStatus({ cacheBust, buildInfo: lastBuildInfo })
            : ["status: wasm ready (fallback)"];
        setStatus(normalizeStatusLines(lines));
      }
      return vmClient;
    }

    let buildInfo = lastBuildInfo;
    if (!buildInfo && typeof vm.get_build_info === "function") {
      try {
        buildInfo = String(vm.get_build_info() ?? "");
        lastBuildInfoDiag = null;
      } catch (err) {
        buildInfo = `build_info error: ${String(err?.message ?? err)}`;
        lastBuildInfoDiag = {
          code: "E_WASM_VM_BUILD_INFO_CALL_FAILED",
          message: "vm.get_build_info 호출에 실패했습니다.",
          detail: String(err?.message ?? err ?? ""),
        };
      }
    }
    lastBuildInfo = String(buildInfo ?? "");

    if (typeof setStatus === "function") {
      const lines =
        typeof formatReadyStatus === "function"
          ? formatReadyStatus({
            cacheBust,
            buildInfo,
            artifactManifest: lastArtifactManifest,
            artifactFingerprint: lastArtifactFingerprint,
          })
          : [
            [
              buildInfo ? `status: wasm ready | ${buildInfo}` : "status: wasm ready",
              lastArtifactManifest?.artifact_id ? `manifest=${lastArtifactManifest.artifact_id}` : "",
              lastArtifactFingerprint ? `fingerprint=${lastArtifactFingerprint.slice(0, 23)}` : "",
            ].filter(Boolean).join(" | "),
          ];
      setStatus(normalizeStatusLines(lines));
    }
    return vmClient;
  }

  return {
    ensure,
    ensureModule,
    getModuleState:()=>moduleState?structuredClone(moduleState):null,
    reset,
    getLastBuildInfo: () => lastBuildInfo,
    getLastBuildInfoDiag: () => (lastBuildInfoDiag ? { ...lastBuildInfoDiag } : null),
    getLastInitDiag: () => (lastInitDiag ? { ...lastInitDiag } : null),
    getLastPreprocessed: () => lastPreprocessed,
    getLastPreprocessDiag: () => (lastPreprocessDiag ? { ...lastPreprocessDiag } : null),
    getLastArtifactManifest: () => (lastArtifactManifest ? { ...lastArtifactManifest } : null),
    getLastArtifactFingerprint: () => lastArtifactFingerprint,
    getLastArtifactDiag: () => (lastArtifactDiag ? { ...lastArtifactDiag } : null),
    getCacheBust: () => cacheBust,
  };
}
