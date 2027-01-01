import {
  createWasmLoader,
  stripMetaHeader,
} from "../wasm_page_common.js";
import { createNativeExecutionBranch } from './native_execution_branch.js';
import { nativeSourceAvailable } from './native_source_transport.js';
import { preprocessDdnText } from "./ddn_preprocess.js";
import {
  inspectNativeObservationManifest,
} from "./observation_manifest_contract.js";

export function hasReadOnlySpace3Projection(projection, {includeAuthored = false} = {}) {
  const readOnlyView = view => view?.schema === 'ddn.scene_space3_projection.v1'
    || (view?.kind === 'scene' && view.spatial_profile === 'space3');
  const readOnlyOwner = owner => readOnlyView(owner?.view)
    || (Array.isArray(owner?.relations)
      && owner.relations.some(relation => readOnlyView(relation?.view)));
  return Array.isArray(projection?.candidates)
    && projection.candidates.some(candidate => readOnlyOwner(candidate?.artifact)
      || (includeAuthored && readOnlyOwner(candidate?.authored_artifact)));
}

export function checkSpace3WorldSave(state, {observedHistory = false} = {}) {
  const history = state?.state?.snapshot_v2?.scene_history?.frames;
  if (observedHistory || hasReadOnlySpace3Projection(state?.bogae_projection)
    || (Array.isArray(history) && history.some(frame => hasReadOnlySpace3Projection(frame?.projection)))) {
    throw new Error('E_PROJECT_RUNTIME_SPACE3_DURABILITY_UNSUPPORTED: 3D 보기는 읽기 전용입니다. 마지막 저장 상태는 그대로입니다.');
  }
}

const INERT_SUPPORTED_PROFILE_BOOTSTRAP_SOURCE = "1 보여주기.";

function normalizeStatusLines(lines) {
  if (Array.isArray(lines)) return lines;
  if (typeof lines === "string") return [lines];
  return [];
}

function normalizeWasmModulePath(wasmUrl) {
  if (typeof wasmUrl !== "string" || !wasmUrl.trim()) {
    return "../wasm/ddonirang_tool.js";
  }
  if (wasmUrl.endsWith(".js")) return wasmUrl;
  return "../wasm/ddonirang_tool.js";
}

function buildParseWarningsReadDiag(code, message, detail = "") {
  return [
    {
      code,
      message,
      detail: String(detail ?? ""),
      span: { start: 0, end: 0 },
    },
  ];
}

function normalizeParseWarningRow(raw) {
  const row = raw && typeof raw === "object" ? raw : {};
  const spanRaw = row.span && typeof row.span === "object" ? row.span : {};
  const startNum = Number(spanRaw.start);
  const endNum = Number(spanRaw.end);
  return {
    code: String(row.code ?? "W_WASM_PARSE_WARNING_UNKNOWN"),
    message: String(row.message ?? ""),
    detail: String(row.detail ?? ""),
    span: {
      start: Number.isFinite(startNum) ? startNum : 0,
      end: Number.isFinite(endNum) ? endNum : 0,
    },
  };
}

function buildRuntimeDiag(code, message, detail = "") {
  return {
    code,
    message,
    detail: String(detail ?? ""),
  };
}

function requireNativeObservationManifest(payload, operation) {
  const inspected = inspectNativeObservationManifest(payload, operation);
  if (inspected.status !== "available") {
    const diagnostic = inspected.diagnostic;
    const error = new Error(`${diagnostic.code}: ${diagnostic.message}`);
    error.name = "ObservationManifestContractError";
    error.code = diagnostic.code;
    error.phase = diagnostic.phase;
    error.outcome = diagnostic.outcome;
    error.detail = diagnostic.detail;
    throw error;
  }
  return inspected.manifest;
}

function requireTypedFrameInput(input) {
  if (!input || typeof input !== "object" || Array.isArray(input)) {
    throw new Error("typed frame input is required");
  }
  const hasOwn = (key) => Object.prototype.hasOwnProperty.call(input, key);
  if (
    !hasOwn("keys") ||
    !hasOwn("lastKey") ||
    !hasOwn("px") ||
    !hasOwn("py") ||
    !hasOwn("dtText") ||
    !Number.isInteger(input.keys) ||
    input.keys < 0 ||
    typeof input.lastKey !== "string" ||
    !Number.isFinite(input.px) ||
    !Number.isFinite(input.py) ||
    typeof input.dtText !== "string" ||
    !input.dtText.trim()
  ) {
    throw new Error("typed frame input is invalid");
  }
  return input;
}

export class WasmVmHandle {
  #stepAdmission = null;
  constructor({
    loader,
    defaultSourceText = "",
    seedU64 = undefined,
    sourceProfileIdentity = "",
    sourcePath = "",
    projectEntryName = "",
    bogaeEntryName = "",
    authoredArtifactText = "",
    sourceBoundProject = false,
  } = {}) {
    this.loader = loader;
    this.defaultSourceText = String(defaultSourceText ?? "");
    // Keep exact u64 values through the JS/WASM boundary.
    if (seedU64 == null) this.seedU64 = null;
    else {
      if (!["number", "bigint", "string"].includes(typeof seedU64)
          || !/^(0|[1-9]\d{0,19})$/u.test(String(seedU64))
          || (typeof seedU64 === "number" && !Number.isSafeInteger(seedU64))
          || BigInt(seedU64) > 0xffffffffffffffffn) throw new RangeError("E_SEED_U64");
      this.seedU64 = BigInt(seedU64);
    }
    this.sourceProfileIdentity = String(sourceProfileIdentity ?? "");
    this.sourcePath = String(sourcePath ?? "");
    this.projectEntryName = String(projectEntryName ?? "");
    this.bogaeEntryName = String(bogaeEntryName ?? "");
    this.authoredArtifactText = String(authoredArtifactText ?? "");
    this.sourceBoundProject = sourceBoundProject;
    this.client = null;
    this.lastSourceText = "";
    this.lastBodyText = "";
    this.lastPragmas = [];
    this.lastDiags = [];
    this.lastObservationManifest = null;
    this.lastExecutionModeDecision = null;
    this.lastConfiguredMadi = 0;
    this.lastParseWarnings = [];
    this.lastRuntimeDiags = [];
  }

  addRuntimeDiag(code, message, detail = "") {
    this.lastRuntimeDiags = [
      ...this.lastRuntimeDiags,
      buildRuntimeDiag(code, message, detail),
    ];
  }

  addOperationFailureDiag(error, fallbackCode, fallbackMessage) {
    this.addRuntimeDiag(
      String(error?.code ?? fallbackCode),
      String(error?.message ?? fallbackMessage),
      String(error?.detail ?? ""),
    );
  }

  async ensureClientForOp(sourceText, code, message) {
    try {
      return await this.ensureClient(sourceText);
    } catch (err) {
      this.addRuntimeDiag(code, message, err?.message ?? String(err ?? ""));
      throw err;
    }
  }

  preprocess(sourceText) {
    const source = String(sourceText ?? this.lastSourceText ?? this.defaultSourceText);
    const pre = preprocessDdnText(source);
    const bodyText = stripMetaHeader(pre.bodyText ?? "");
    this.lastSourceText = source;
    this.lastBodyText = bodyText;
    this.lastPragmas = Array.isArray(pre.pragmas) ? pre.pragmas : [];
    this.lastDiags = Array.isArray(pre.diags) ? pre.diags : [];
    return {
      bodyText: this.lastBodyText,
      pragmas: this.lastPragmas,
      diags: this.lastDiags,
    };
  }

  async ensureClient(sourceText) {
    this.#stepAdmission = null;
    if(this.closed)throw new Error('E_RUNTIME_SESSION_CLOSED: 닫힌 실행은 다시 사용할 수 없습니다.');
    const pre = this.preprocess(sourceText);
    // A supported-profile VM must be constructed from the loader's inert
    // fallback, then explicitly populated through the same Rust V25 path as
    // the native frontdoor. Passing V25 text to the legacy constructor would
    // create a private parser boundary before the profile-aware update.
    const client = await this.loader.ensure(
      this.sourceProfileIdentity ? INERT_SUPPORTED_PROFILE_BOOTSTRAP_SOURCE : pre.bodyText,
    );
    this.client = client;
    this.lastRuntimeDiags = [];
    if (this.seedU64 !== null) {
      if (typeof client?.setRngSeed === "function") {
        try {
          client.setRngSeed(this.seedU64);
        } catch (err) {
          this.addRuntimeDiag(
            "E_WASM_SET_RNG_SEED_FAILED",
            "setRngSeed 호출에 실패했습니다.",
            err?.message ?? String(err ?? ""),
          );
        }
      } else {
        this.addRuntimeDiag(
          "E_WASM_SET_RNG_SEED_API_MISSING",
          "setRngSeed API가 없어 시드를 적용할 수 없습니다.",
        );
      }
      this.seedU64 = null;
    }
    this.lastParseWarnings = this.readParseWarnings(client);
    this.refreshExecutionContractForSource(client, this.lastSourceText);
    return client;
  }

  readExecutionModeDecision(client = this.client) {
    if (!client || typeof client.executionModeDecisionParsed !== "function") {
      return null;
    }
    const decision = client.executionModeDecisionParsed();
    return decision && typeof decision === "object" ? decision : null;
  }

  readExecutionContractForSource(client = this.client, sourceText = this.lastSourceText) {
    const executionEnvelope = client?.wasmModule?.wasm_execution_envelope_json;
    const fallbackConfiguredMadi = typeof client?.configuredMadi === "function"
      ? Number(client.configuredMadi())
      : 0;
    // A3-P11: the project frontdoor already owns the admitted source closure.
    // Re-parsing its text here would allocate a different source admission.
    if (this.sourceBoundProject || typeof executionEnvelope !== "function") {
      return {
        decision: this.readExecutionModeDecision(client),
        configuredMadi: Number.isFinite(fallbackConfiguredMadi) ? Math.max(0, Math.floor(fallbackConfiguredMadi)) : 0,
      };
    }
    try {
      const parsed = JSON.parse(executionEnvelope(String(sourceText ?? ""), 1));
      const decision = parsed?.execution_mode_decision;
      const configuredMadi = Number(parsed?.configured_madi ?? 0);
      return {
        decision: decision && typeof decision === "object"
          ? decision
          : this.readExecutionModeDecision(client),
        configuredMadi: Number.isFinite(configuredMadi) ? Math.max(0, Math.floor(configuredMadi)) : 0,
      };
    } catch (_) {
      return {
        decision: this.readExecutionModeDecision(client),
        configuredMadi: Number.isFinite(fallbackConfiguredMadi) ? Math.max(0, Math.floor(fallbackConfiguredMadi)) : 0,
      };
    }
  }

  refreshExecutionContractForSource(client = this.client, sourceText = this.lastSourceText) {
    const contract = this.readExecutionContractForSource(client, sourceText);
    this.lastExecutionModeDecision = contract.decision;
    this.lastConfiguredMadi = contract.configuredMadi;
    return contract;
  }

  readParseWarnings(client) {
    if (!client || typeof client !== "object") {
      return buildParseWarningsReadDiag(
        "E_WASM_PARSE_WARNINGS_CLIENT_MISSING",
        "parse warnings를 읽을 client가 없습니다.",
      );
    }
    if (typeof client.parseWarningsParsed !== "function") {
      return buildParseWarningsReadDiag(
        "E_WASM_PARSE_WARNINGS_API_MISSING",
        "parseWarningsParsed API가 없습니다.",
      );
    }
    try {
      const warnings = client.parseWarningsParsed();
      if (!Array.isArray(warnings)) {
        return buildParseWarningsReadDiag(
          "E_WASM_PARSE_WARNINGS_PAYLOAD_INVALID",
          "parseWarningsParsed 결과가 배열이 아닙니다.",
          typeof warnings,
        );
      }
      return warnings.map(normalizeParseWarningRow);
    } catch (err) {
      return buildParseWarningsReadDiag(
        "E_WASM_PARSE_WARNINGS_READ_FAILED",
        "parseWarningsParsed 호출에 실패했습니다.",
        err?.message ?? String(err ?? ""),
      );
    }
  }

  consumeNativeObservationManifest(payload, operation) {
    const manifest = requireNativeObservationManifest(payload, operation);
    this.lastObservationManifest = manifest;
    return payload;
  }

  captureNativeObservationManifest(payload, operation) {
    const inspected = inspectNativeObservationManifest(payload, operation);
    this.lastObservationManifest = inspected.status === "available" ? inspected.manifest : null;
    return payload;
  }

  async updateLogic(ddnSourceText) {
    const client = await this.ensureClientForOp(
      ddnSourceText,
      "E_WASM_UPDATE_ENSURE_FAILED",
      "updateLogic 진입을 위한 wasm client 준비에 실패했습니다.",
    );
    if (this.sourceBoundProject) {
      if (String(ddnSourceText ?? "") !== this.defaultSourceText) {
        throw new Error("E_PROJECT_RUNTIME_SOURCE_CHANGED: 원문이 바뀌었습니다. 갱신한 명시 작품으로 새 실행을 시작하세요.");
      }
      // The Rust project frontdoor already compiled the exact captured closure.
      // A second text compilation here would discard its saved source owner.
      return client.getStateParsed();
    }
    try {
      if (this.sourceProfileIdentity) {
        if (typeof client.updateLogicWithSourceProfile !== "function") {
          throw new Error("E_WASM_SOURCE_PROFILE_API_MISSING");
        }
        // A linked project is read as a project only when its start is handed
        // over with the source; the linked text itself does not name it.
        client.updateLogicWithSourceProfile(this.lastSourceText, this.sourceProfileIdentity, this.sourcePath || undefined, this.projectEntryName);
      } else {
        client.updateLogic(this.lastBodyText);
      }
      // Updating source installs a new runner, so bind the formal root entry
      // again after every edit/restart. Standalone documents have no entry.
      if (this.projectEntryName) {
        if (typeof client.configureProjectEntry !== "function") {
          throw new Error("E_WASM_PROJECT_ENTRY_API_MISSING: 프로젝트 시작 정의 실행 기능이 없습니다.");
        }
        client.configureProjectEntry(this.projectEntryName);
      }
      if (this.authoredArtifactText) client.configureAuthoredBogae(this.authoredArtifactText);
      else if (this.bogaeEntryName) client.configureBogaeEntry(this.bogaeEntryName);
    } catch (err) {
      this.addRuntimeDiag(
        "E_WASM_UPDATELOGIC_FAILED",
        "updateLogic 호출에 실패했습니다.",
        err?.message ?? String(err ?? ""),
      );
      throw err;
    }
    this.lastParseWarnings = this.readParseWarnings(client);
    this.refreshExecutionContractForSource(client, this.lastSourceText);
    try {
      // A source update commits typed source/profile state before any frame
      // exists. Observation manifests belong to executed frame projection, so
      // requiring one here incorrectly blocks a valid V25 single-file Run.
      this.lastObservationManifest = null;
      return client.getStateParsed();
    } catch (err) {
      this.addOperationFailureDiag(
        err,
        "E_WASM_GETSTATE_AFTER_UPDATE_FAILED",
        "updateLogic 이후 상태 조회에 실패했습니다.",
      );
      throw err;
    }
  }

  async reset({ keepParams = false } = {}) {
    const client =
      this.client ??
      (await this.ensureClientForOp(
        this.defaultSourceText,
        "E_WASM_RESET_ENSURE_FAILED",
        "reset 진입을 위한 wasm client 준비에 실패했습니다.",
    ));
    try {
      // Reset likewise establishes a pre-execution state; the first executed
      // frame remains the fail-closed observation-manifest boundary.
      this.lastObservationManifest = null;
      return client.resetParsed(Boolean(keepParams));
    } catch (err) {
      this.addOperationFailureDiag(
        err,
        "E_WASM_RESET_FAILED",
        "resetParsed 호출에 실패했습니다.",
      );
      throw err;
    }
  }

  async step({ n = null, input = null, sourceText = null, observeSource = null, displayOnly = false } = {}) {
    const source = sourceText ?? this.lastSourceText ?? this.defaultSourceText;
    const previous = this.#stepAdmission;
    this.#stepAdmission = null;
    // Reuse only the already admitted, unchanged single-file session.
    const repeat = n === 1 && typeof source === "string" && !this.closed &&
      !this.sourceBoundProject && this.seedU64 === null && this.client &&
      previous?.client === this.client && previous.source === source &&
      source === this.lastSourceText && previous.profile === this.sourceProfileIdentity &&
      previous.path === this.sourcePath && previous.entry === this.projectEntryName;
    const client = repeat ? this.client : await this.ensureClientForOp(
      source, "E_WASM_STEP_ENSURE_FAILED",
      "step 진입을 위한 wasm client 준비에 실패했습니다.",
    );
    if (repeat) this.lastRuntimeDiags = [];
    const configuredMadi =
      n === null || n === undefined
        ? (typeof client.configuredMadi === "function" ? client.configuredMadi() : 0)
        : 0;
    const countRaw = Number(configuredMadi > 0 ? configuredMadi : n);
    const count = Number.isFinite(countRaw) && countRaw > 0 ? Math.floor(countRaw) : 1;
    let state = null;
    const hasFrameInput = input !== null && input !== undefined;
    try {
      if (displayOnly && !hasFrameInput && !observeSource && count === 1
          && !this.hasNativeSource() && typeof client.stepOneDisplayParsed === "function") {
        state = client.stepOneDisplayParsed();
      } else if (!hasFrameInput && count === 1 && typeof client.stepOneParsed === "function") {
        state = client.stepOneParsed(observeSource);
      } else if (!hasFrameInput && typeof client.runTicksParsed === "function") {
        state = client.runTicksParsed(count);
      } else {
        let frameInput = null;
        if (hasFrameInput) {
          // The actual value comes from common Rust through the existing state API.
          const hostDt = client.inputStateParsed?.()?.alpha_host_dt;
          if (typeof hostDt !== "string" || !hostDt) {
            throw new Error("E_ALPHA_HOST_DT_POLICY_MISSING: WASM에 알파 시간간격 계약이 없습니다");
          }
          if ((input.dtText != null && input.dtText !== hostDt)
              || (input.dt != null && input.dt !== Number(hostDt))) {
            throw new Error("E_ALPHA_HOST_DT_CONFLICT: 알파 호스트 시간간격과 다른 입력입니다");
          }
          frameInput = requireTypedFrameInput({ ...input, dtText: hostDt });
        }
        if (frameInput && typeof client.stepOneWithInputFixed64V1Parsed !== "function") {
          throw new Error("typed frame input API is unavailable");
        }
        for (let i = 0; i < count; i += 1) {
          if (frameInput) {
            if (typeof client.fixed64FromDecimalV1Parsed !== "function") {
              throw new Error("fixed64_from_decimal_v1 API is unavailable");
            }
            const admitted = client.fixed64FromDecimalV1Parsed(frameInput.dtText);
            const pair = admitted?.value;
            if (!admitted?.ok || !Number.isInteger(pair?.high_i32) || !Number.isInteger(pair?.low_u32)) {
              throw new Error("E_FIXED64_UNREPRESENTABLE_CONVERSION");
            }
            state = client.stepOneWithInputFixed64V1Parsed(
              frameInput.keys,
              frameInput.lastKey,
              frameInput.px,
              frameInput.py,
              pair.high_i32,
              pair.low_u32,
          );
          } else {
            state = client.stepOneParsed();
          }
        }
      }
    } catch (err) {
      this.addRuntimeDiag(
        "E_WASM_STEP_FAILED",
        "stepOne 호출에 실패했습니다.",
        String(err?.message ?? err ?? ""),
      );
      throw err;
    }
    try {
      // A valid non-visual V25 single-file run has no observation manifest.
      // Preserve its typed state/result rather than manufacturing a visual
      // projection failure; observed programs still retain their manifest.
      const result = this.captureNativeObservationManifest(state, "step");
      if (n === 1 && !this.sourceBoundProject && !this.closed && this.client === client) {
        this.#stepAdmission = {client, source, profile: this.sourceProfileIdentity,
          path: this.sourcePath, entry: this.projectEntryName};
      }
      return result;
    } catch (err) {
      this.addOperationFailureDiag(
        err,
        "E_WASM_STEP_STATE_ATTACH_FAILED",
        "step 결과 상태 부착에 실패했습니다.",
      );
      throw err;
    }
  }

  async columns() {
    const client =
      this.client ??
      (await this.ensureClientForOp(
        this.defaultSourceText,
        "E_WASM_COLUMNS_ENSURE_FAILED",
        "columns 진입을 위한 wasm client 준비에 실패했습니다.",
      ));
    let payload;
    try {
      payload = client.columnsParsed();
    } catch (err) {
      this.addRuntimeDiag(
        "E_WASM_COLUMNS_FAILED",
        "columnsParsed 호출에 실패했습니다.",
        err?.message ?? String(err ?? ""),
      );
      throw err;
    }
    try {
      return this.consumeNativeObservationManifest(payload, "columns");
    } catch (err) {
      this.addOperationFailureDiag(
        err,
        "E_WASM_COLUMNS_ATTACH_FAILED",
        "columns 결과 상태 부착에 실패했습니다.",
      );
      throw err;
    }
  }

  async setParam({ key, value } = {}) {
    const client =
      this.client ??
      (await this.ensureClientForOp(
        this.defaultSourceText,
        "E_WASM_SET_PARAM_ENSURE_FAILED",
        "setParam 진입을 위한 wasm client 준비에 실패했습니다.",
      ));
    try {
      if (typeof value === "number") {
        if (!Number.isFinite(value)) throw new TypeError("조절값은 유한한 수여야 합니다.");
        // Rust owns decimal admission, exactly as for DDN numeric literals.
        // BigInt below only reassembles the returned signed raw carrier.
        const admitted = client.fixed64FromDecimalV1Parsed(String(value));
        const pair = admitted?.value;
        if (!admitted?.ok || !Number.isInteger(pair?.high_i32)
          || pair.high_i32 < -2147483648 || pair.high_i32 > 2147483647
          || !Number.isInteger(pair?.low_u32) || pair.low_u32 < 0 || pair.low_u32 > 4294967295) {
          throw new TypeError("Rust 수치 조절값 해석 결과가 올바르지 않습니다.");
        }
        const raw = (BigInt(pair.high_i32) << 32n) | BigInt(pair.low_u32);
        return client.setParamFixed64StringParsed(String(key ?? ""), raw.toString());
      }
      return client.setParamParsed(String(key ?? ""), value);
    } catch (err) {
      this.addRuntimeDiag(
        "E_WASM_SET_PARAM_FAILED",
        "setParamParsed 호출에 실패했습니다.",
        err?.message ?? String(err ?? ""),
      );
      throw err;
    }
  }

  async getStateHash() {
    const client =
      this.client ??
      (await this.ensureClientForOp(
        this.defaultSourceText,
        "E_WASM_STATE_HASH_ENSURE_FAILED",
        "getStateHash 진입을 위한 wasm client 준비에 실패했습니다.",
      ));
    try {
      return client.getStateHash();
    } catch (err) {
      this.addRuntimeDiag(
        "E_WASM_STATE_HASH_FAILED",
        "getStateHash 호출에 실패했습니다.",
        err?.message ?? String(err ?? ""),
      );
      throw err;
    }
  }

  async getStateJson(options) {
    const client =
      this.client ??
      (await this.ensureClientForOp(
        this.defaultSourceText,
        "E_WASM_GET_STATE_JSON_ENSURE_FAILED",
        "getStateJson 진입을 위한 wasm client 준비에 실패했습니다.",
      ));
    try {
      if (options?.replayFrame !== undefined) return client.getReplayFrame(options.replayFrame);
      return this.captureNativeObservationManifest(client.getStateParsed(), "get_state");
    } catch (err) {
      this.addOperationFailureDiag(
        err,
        "E_WASM_GET_STATE_JSON_FAILED",
        "getStateParsed 호출에 실패했습니다.",
      );
      throw err;
    }
  }

  hasNativeSource() {
    return this.client?.vm?.is_native_source_bound?.() === true;
  }

  nativeSourceSelection() {
    const text=this.client?.vm?.native_source_selection_json?.();
    return text ? JSON.parse(text) : null;
  }

  async saveNativeCheckpoint(authoredText) {
    if (!this.hasNativeSource()) return null;
    // Read from the same live VM immediately before requesting its checkpoint.
    // The Native writer still owns durable admission for every entry point.
    const state = this.client.getStateParsed();
    checkSpace3WorldSave(state);
    return JSON.parse(this.client.vm.save_native_source_checkpoint(authoredText));
  }

  // Byte transport is not asset identity/rights or public image admission.
  async configureProjectAssetsBinary(projectSourceJson, binaryFiles) {
    if (this.closed) throw new Error('E_RUNTIME_SESSION_CLOSED: 닫힌 실행은 다시 사용할 수 없습니다.');
    if (this.sourceBoundProject) throw new Error('E_PROJECT_BINARY_ASSETS_LIFECYCLE: 저장 작품의 자산 소유를 교체할 수 없습니다.');
    const client = this.client ?? await this.ensureClient(this.defaultSourceText);
    const configure = client?.vm?.configure_project_assets_binary;
    if (typeof configure !== 'function') throw new Error('E_WASM_BINARY_ASSET_API_MISSING: 바이너리 입력 실행기가 필요합니다.');
    return configure.call(client.vm, projectSourceJson, binaryFiles);
  }

  async exportSavedProjectArtifact(parentHex, revisionHex) {
    const client = this.client ?? await this.ensureClient(this.defaultSourceText);
    return client.exportSavedProjectArtifact(parentHex, revisionHex);
  }

  close() {
    this.client?.vm?.free();
    this.client=null;
    this.closed=true;
    return null;
  }

  getParseWarnings() {
    return Array.isArray(this.lastParseWarnings) ? [...this.lastParseWarnings] : [];
  }

  getExecutionModeDecision() {
    return this.lastExecutionModeDecision && typeof this.lastExecutionModeDecision === "object"
      ? { ...this.lastExecutionModeDecision }
      : null;
  }

  getConfiguredMadi() {
    const value = Number(this.lastConfiguredMadi ?? 0);
    return Number.isFinite(value) && value > 0 ? Math.floor(value) : 0;
  }

  getDebugInfo() {
    return {
      buildInfo: this.loader.getLastBuildInfo?.() ?? "",
      buildInfoDiag: this.loader.getLastBuildInfoDiag?.() ?? null,
      initDiag: this.loader.getLastInitDiag?.() ?? null,
      artifactManifest: this.loader.getLastArtifactManifest?.() ?? null,
      artifactFingerprint: this.loader.getLastArtifactFingerprint?.() ?? "",
      artifactDiag: this.loader.getLastArtifactDiag?.() ?? null,
      preprocessed: this.loader.getLastPreprocessed?.() ?? this.lastBodyText ?? "",
      preprocessDiag: this.loader.getLastPreprocessDiag?.() ?? null,
      pragmas: this.lastPragmas,
      diags: this.lastDiags,
      parseWarnings: this.getParseWarnings(),
      runtimeDiags: Array.isArray(this.lastRuntimeDiags) ? [...this.lastRuntimeDiags] : [],
      observationManifest: this.lastObservationManifest,
      executionModeDecision: this.getExecutionModeDecision(),
      configuredMadi: this.getConfiguredMadi(),
      cacheBust: this.loader.getCacheBust?.() ?? null,
    };
  }

  invalidate() {
    this.client = null;
    this.lastSourceText = "";
    this.lastBodyText = "";
    this.lastPragmas = [];
    this.lastDiags = [];
    this.lastObservationManifest = null;
    this.lastExecutionModeDecision = null;
    this.lastConfiguredMadi = 0;
    this.lastParseWarnings = [];
    this.lastRuntimeDiags = [];
    this.loader.reset();
  }
}

export async function createWasmVm({
  wasmUrl = "./wasm/ddonirang_tool.js",
  ddnSourceText = "",
  seedU64 = undefined,
  sourceProfileIdentity = "",
  sourcePath = "",
  projectEntryName = "",
  bogaeEntryName = "",
  authoredArtifactText = "",
  onModuleState = null,
  loadVerifiedModule = null,
  projectRuntimeArtifactText = "",
  nativeSourceRequested = false,
  nativeSourceNewRun = false,
  nativeSourceRestoreOnly = false,
  nativeSourceSelectionJson = '',
  nominalSourceArtifactText = "",
  savedProjectArtifactText = "",
  expectedParentRevisionHex = "",
  historyRevisionHex = "",
  cacheBust = Date.now(),
  setStatus = null,
  clearStatusError = null,
  missingExportMessage = "DdnWasmVm export missing",
  formatReadyStatus = null,
  formatFallbackStatus = null,
} = {}) {
  if (nativeSourceRestoreOnly && (!projectRuntimeArtifactText || !nativeSourceRequested || nativeSourceNewRun)) {
    throw new Error("E_PROJECT_RUNTIME_MODE: 실행 상태 복원에는 Native 저장 작품이 필요합니다.");
  }
  if ([projectRuntimeArtifactText,savedProjectArtifactText,nominalSourceArtifactText].filter(Boolean).length>1) {
    throw new Error("E_PROJECT_RUNTIME_MODE: 새 실행과 저장 실행을 함께 지정할 수 없습니다.");
  }
  if (savedProjectArtifactText && seedU64 !== undefined) {
    throw new Error("E_PROJECT_RUNTIME_SEED_OVERRIDE: 복원 실행의 난수 씨앗을 바꿀 수 없습니다.");
  }
  const sourceBoundProject = Boolean(projectRuntimeArtifactText || savedProjectArtifactText || nominalSourceArtifactText);
  // Without a local Native host the browser VM runs a fresh authored project itself.
  const nativeHost = projectRuntimeArtifactText && !nativeSourceRequested ? await nativeSourceAvailable().catch(() => true) : nativeSourceRequested;
  const vmFactory = !sourceBoundProject ? null : (module) => {
    if(nominalSourceArtifactText){
      if(typeof module.DdnWasmVm?.from_nominal_source_artifact_json!=='function')throw new Error('E_NOMINAL_SOURCE_RUNTIME_MISSING');
      return module.DdnWasmVm.from_nominal_source_artifact_json(nominalSourceArtifactText,ddnSourceText,sourcePath,sourceProfileIdentity);
    }
    // A saved Native locator chooses a transport, never a VM permission. The
    // shared Rust/Native source owner still admits the actual project/frame.
    if(projectRuntimeArtifactText&&(nativeSourceRequested||nativeHost&&module.authored_project_operation?.('source_probe',JSON.stringify({artifact_json_utf8:projectRuntimeArtifactText}))==='true')){
      if(typeof module.DdnWasmVm?.from_native_project_json!=='function')throw new Error('E_NATIVE_SOURCE_RUNTIME_MISSING');
      if(nativeSourceNewRun){
        if(typeof module.DdnWasmVm.from_native_project_json_for_new_run!=='function')throw new Error('E_NATIVE_SOURCE_NEW_RUN_API_MISSING');
        return module.DdnWasmVm.from_native_project_json_for_new_run(projectRuntimeArtifactText,nativeSourceSelectionJson);
      }
      if (nativeSourceRestoreOnly && module.DdnWasmVm.from_native_project_json.length < 2) {
        throw new Error('E_NATIVE_SOURCE_RESTORE_API_MISSING: 실행 상태 복원 실행기가 필요합니다.');
      }
      return module.DdnWasmVm.from_native_project_json(projectRuntimeArtifactText,nativeSourceRestoreOnly ? true : undefined);
    }
    const name = savedProjectArtifactText ? "from_saved_project_artifact_json" : "from_authored_project_json";
    if (typeof module.DdnWasmVm?.[name] !== "function") {
      throw new Error("E_PROJECT_RUNTIME_RESTORE_API_MISSING: 이 WASM에는 명시 작품 실행 저장 기능이 없습니다.");
    }
    return savedProjectArtifactText
      ? module.DdnWasmVm[name](savedProjectArtifactText, expectedParentRevisionHex, historyRevisionHex)
      : module.DdnWasmVm[name](projectRuntimeArtifactText);
  };
  const modulePath = normalizeWasmModulePath(wasmUrl);
  const loader = createWasmLoader({
    vmFactory,
    cacheBust,
    onModuleState,
    loadVerifiedModule,
    modulePath,
    wrapperPath: "./wasm_ddn_wrapper.js",
    setStatus: (lines) => {
      if (typeof setStatus === "function") {
        setStatus(normalizeStatusLines(lines));
      }
    },
    clearStatusError: typeof clearStatusError === "function" ? clearStatusError : undefined,
    missingExportMessage,
    formatReadyStatus,
    formatFallbackStatus,
  });
  const handle = new WasmVmHandle({
    loader,
    defaultSourceText: ddnSourceText,
    seedU64,
    sourceProfileIdentity,
    sourcePath,
    projectEntryName,
    bogaeEntryName,
    authoredArtifactText,
    sourceBoundProject,
  });
  if (sourceBoundProject || String(ddnSourceText ?? "").trim()) {
    await handle.ensureClient(ddnSourceText);
  }
  // Only the actual Worker-held Native-bound VM can supply this parent.
  // madi/hash are selectors; the retained Native Rust owner verifies them.
  handle.acquireOwnedBranch=async ({madi,stateHash,onAcquisition}={})=>{
    if(handle.closed||!handle.hasNativeSource()||!projectRuntimeArtifactText)
      throw new Error('E_EXECUTION_BRANCH_OWNER: 보유한 실행 부모가 필요합니다.');
    const actual=await handle.getStateJson();
    const run=actual?.public_observation_table_projection?.run?.run_id;
    if(typeof run!=='string'||!run)throw new Error('E_EXECUTION_BRANCH_OWNER: 실제 부모 실행 출처가 없습니다.');
    return createNativeExecutionBranch({authoredProjectJson:projectRuntimeArtifactText,parentRunId:run,madi,stateHash,
      executionModeDecision:handle.getExecutionModeDecision(),executionSource:handle.lastSourceText||handle.defaultSourceText,onAcquisition});
  };
  return handle;
}
