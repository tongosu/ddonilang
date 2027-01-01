/* tslint:disable */
/* eslint-disable */

/**
 * A one-use handoff between authored VMs in this host instance.
 */
export class DdnAuthoredMadiHandoff {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Protect the issued packet with the browser host's non-exportable key.
     * Hosts should retain the key in their origin's private storage.
     */
    protect_browser_archive(key: CryptoKey): Promise<any>;
    protect_ordinary_browser_archive(key: CryptoKey): Promise<any>;
    /**
     * Remove the packet for host storage while retaining the original seal.
     */
    take_packet(): Uint8Array;
}

/**
 * Single-file direct input. No saved-project, frontend queue or result
 * evidence methods are exposed by this read/recording owner.
 */
export class DdnCompactLogicalInputVm {
    free(): void;
    [Symbol.dispose](): void;
    constructor(source: string, binding_json: string, source_profile_identity?: string | null);
    observation_json(madi: number): string;
    seal_json(): string;
    step_json(snapshot_json: string): string;
}

/**
 * Live logical input uses the same transactional session as file replay.
 * Device mapping remains outside this VM; no raw-key/default-input fallback.
 */
export class DdnLogicalInputVm {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Host input loss is explicit failure, not a manufactured Release event.
     */
    abort_input(message: string): void;
    accept_authored_madi_handoff(handoff: DdnAuthoredMadiHandoff): void;
    /**
     * Reattach bytes from host storage with the still-live issuing witness.
     * A byte array by itself cannot grant continuation.
     */
    accept_authored_madi_packet(handoff: DdnAuthoredMadiHandoff, packet: Uint8Array): void;
    static bind_authored_project_json(authored: string, binding_json: string, source_profile_identity?: string | null): string;
    static bind_source_json(source: string, binding_json: string, source_profile_identity?: string | null): string;
    /**
     * Existing complete-state request bytes, paired with the RD-686 carrier.
     * IndexedDB confirmation and Native durable receipts remain separate.
     */
    export_project_checkpoint(parent: Uint8Array, revision: Uint8Array): Uint8Array;
    /**
     * Existing source-bound carrier only; not a committed durable receipt.
     */
    export_saved_project(parent: Uint8Array, revision: Uint8Array): string;
    failed_prefix_v3_json(): string;
    finish_notice_json(): string;
    finish_pending_json(packet: string): string;
    /**
     * Explicit project admission preserves modules and the named Start.
     * No linked-text fallback or durable browser receipt is manufactured.
     */
    static from_authored_project(authored: string, binding_json: string, source_profile_identity?: string | null): DdnLogicalInputVm;
    /**
     * Existing source-bound carrier only; not a committed durable receipt.
     */
    static from_saved_project_checkpoint(artifact: string, checkpoint: Uint8Array, parent: Uint8Array, revision: Uint8Array, binding_json: string, source_profile_identity?: string | null): DdnLogicalInputVm;
    /**
     * Transfer the pending continuation out of this VM. The old VM can no
     * longer advance, and the receiving VM must reopen the same checkpoint.
     */
    hand_off_authored_madi(): DdnAuthoredMadiHandoff;
    constructor(source: string, binding_json: string, source_profile_identity?: string | null);
    /**
     * Poll one authored madi. A pause retains its staged continuation in
     * this VM, and the same input resumes it without committing another madi.
     */
    poll_authored_madi_json(snapshot_json: string): string;
    preview_finish_pending_json(packet: string): string;
    register_input_producer_json(): string;
    result_identity_json(): string;
    seal_json(): string;
    /**
     * Run one budget-limited batch of authored input. On pause the caller
     * can export the accepted project checkpoint and submit only the suffix.
     */
    step_authored_work_slice_json(snapshots_json: string): string;
    step_json(snapshot_json: string): string;
    /**
     * Single-file logical input only. The authenticated recording and
     * full summary remain owned by the same VM, not by the delta.
     */
    step_json_delta_candidate(snapshot_json: string): string;
    stop_recording_v3_json(): string;
    summary_json(): string;
    /**
     * Display projection only. The shared accepted world is never mutated.
     */
    view_json(): string;
}

/**
 * WO15 provisional typed value intake; the V1 logical VM is unchanged.
 */
export class DdnManipulationVm {
    free(): void;
    [Symbol.dispose](): void;
    abort_input(message: string): void;
    static bind_source_json(source: string, binding_json: string): string;
    failed_prefix_v3_json(): string;
    finish_notice_json(): string;
    finish_pending_json(packet: string): string;
    constructor(source: string, binding_json: string);
    register_input_producer_json(): string;
    seal_json(): string;
    step_json(snapshot_json: string): string;
    stop_recording_v3_json(): string;
    summary_json(): string;
    view_json(): string;
}

export class DdnWasmVm {
    free(): void;
    [Symbol.dispose](): void;
    accept_ordinary_madi_handoff(handoff: DdnAuthoredMadiHandoff): void;
    add_view_prefix(prefix: string): void;
    apply_currentline_cell(source: string, context_json?: string | null): any;
    /**
     * Execute a cell in isolation and return its committed context.
     */
    apply_currentline_cell_with_source_profile(source: string, source_profile_identity: string, context_json?: string | null): any;
    clear_ai_injections(): void;
    clear_debug_plan(): any;
    clear_view_prefixes(): void;
    columns(): any;
    configure_authored_bogae(artifact_json: string): void;
    configure_bogae_entry(name: string): void;
    configure_debug_plan(plan_json: string): any;
    configure_project_assets(project_source_json: string): string;
    /**
     * Transient binary companion input. Successful preparation does not grant
     * an AssetRef, a physical identity, rights, public image admission or storage.
     */
    configure_project_assets_binary(project_source_json: string, binary_files: Map<any, any>): Map<any, any>;
    /**
     * Bind the entry selected by the explicit work-root linker. Call again
     * after installing a replacement program; no filename or name inference.
     */
    configure_project_entry(name: string): void;
    export_saved_project_artifact_json(expected_parent_hex: string, revision_hex: string): string;
    /**
     * Canonical textual admission for a Workbench frame duration.  JavaScript
     * carries only this decimal text and the returned Q31.32 pair; the
     * numeric conversion itself remains owned by Fixed64.
     */
    fixed64_from_decimal_v1(decimal: string): any;
    /**
     * Explicit project execution retains exactly the captures that this VM
     * executes. Saving does not reread source or allocate replacement ordinals.
     */
    static from_authored_project_json(artifact_json: string): DdnWasmVm;
    static from_native_project_json(authored: string, restore_only?: boolean | null): DdnWasmVm;
    /**
     * Only an explicit Run action requests consumption. Selection JSON is
     * untrusted locator data; the Native protected owner issues the permit.
     */
    static from_native_project_json_for_new_run(authored: string, selection_json: string): DdnWasmVm;
    /**
     * Read-only source+registration restoration. No world, issuer or Start.
     */
    static from_nominal_source_artifact_json(artifact_json: string, source: string, source_path: string, profile: string): DdnWasmVm;
    /**
     * Restores into a separate candidate. The host supplies the revision pair
     * selected from its storage lineage; neither value is taken from the file.
     * A failure leaves every existing VM untouched.
     */
    static from_saved_project_artifact_json(artifact_json: string, expected_parent_hex: string, revision_hex: string): DdnWasmVm;
    get_build_info(): string;
    get_configured_madi(): bigint;
    get_debug_source_identity_json(): string;
    get_execution_mode_decision_json(): string;
    /**
     * The screen reads this separately from the structured state and any
     * saved snapshot. Output rows retain the identity of the committed log.
     */
    get_human_output_display_json(): string;
    get_input_state_json(): any;
    get_parse_warnings(): any;
    /**
     * Presentation only: the screen reads these after a committed step.
     * Alerts are not ordinary output or part of the saved world.
     */
    get_promise_alerts_json(): string;
    get_state_hash(): string;
    get_state_json(): any;
    /**
     * Transfer a pending ordinary madi using the same protected packet owner as
     * authored logical input. The issuing runner cannot advance afterwards.
     */
    hand_off_ordinary_madi(): DdnAuthoredMadiHandoff;
    inject_ai_action(key: string, value_json: string): void;
    is_native_source_bound(): boolean;
    native_source_selection_json(): string;
    constructor(source: string);
    static new_with_mode(source: string, mode: string): DdnWasmVm;
    static new_with_source_path(source: string, source_path: string): DdnWasmVm;
    /**
     * Poll a single ordinary madi. A paused response keeps the committed world
     * unchanged; a later poll supplies the same input and resumes its candidate.
     */
    poll_step_one(): any;
    reset(keep_params?: boolean | null): any;
    restore_state(state_json: string): any;
    run_ticks(count: number): any;
    save_native_source_checkpoint(authored: string): string;
    set_dt_fixed64_v1(dt_high_i32: number, dt_low_u32: number): any;
    set_input_fixed64_v1(keys_pressed: number, last_key_name: string, pointer_x_i32: number, pointer_y_i32: number, dt_high_i32: number, dt_low_u32: number): any;
    set_keys_pressed(keys_pressed: number): void;
    set_last_key_name(last_key_name: string): void;
    set_param(key: string, value: any): any;
    /**
     * Same exact value as writing this decimal in the source: 0.2 stays 1/5.
     * The Fixed64 setters below can only hold its nearest binary fraction.
     */
    set_param_decimal_v1(key: string, decimal: string): any;
    set_param_fixed64(key: string, raw_i64: bigint): any;
    set_param_fixed64_str(key: string, raw_i64: string): any;
    set_pointer(pointer_x_i32: number, pointer_y_i32: number): void;
    set_rng_seed(seed: bigint): void;
    step_one(): any;
    /**
     * Trial only. Existing clients continue using the full step response.
     * The complete committed state is available through get_state_json.
     */
    step_one_delta_candidate(): any;
    /**
     * Trial only. This caller accepts final fixed-list patches rather than
     * every intermediate cell write. Never switch modes on a suspended step.
     */
    step_one_final_cells_candidate(): any;
    /**
     * The ordinary frame keeps every published operation in state.patch.
     * Owners outside the ordinary path keep their existing response contract.
     */
    step_one_single_candidate(): any;
    step_one_with_input_fixed64_v1(keys_pressed: number, last_key_name: string, pointer_x_i32: number, pointer_y_i32: number, dt_high_i32: number, dt_low_u32: number): any;
    /**
     * Trial input path. Use the same setter and the same delta commit as
     * the input-free candidate. Do not change the existing full entry.
     */
    step_one_with_input_fixed64_v1_delta_candidate(keys_pressed: number, last_key_name: string, pointer_x_i32: number, pointer_y_i32: number, dt_high_i32: number, dt_low_u32: number): any;
    update_logic(source: string): void;
    update_logic_with_mode(source: string, mode: string): void;
    update_logic_with_source_path(source: string, source_path: string): void;
    update_logic_with_source_profile(source: string, source_profile_identity: string, source_path?: string | null): void;
    /**
     * `update_logic_with_source_profile` for a project's linked source, with
     * the start its linker named. This engine may not be the one that linked
     * the source, so the caller hands the start over with it. Binding the
     * entry stays `configure_project_entry`'s work.
     */
    update_logic_with_source_profile_and_project_entry(source: string, source_profile_identity: string, source_path: string | null | undefined, project_entry: string): void;
}

export function authored_logical_input_record_v3(authored: string, request_json: string, source_profile_identity?: string | null): string;

export function authored_logical_input_replay_v3(authored: string, tape: Uint8Array, binding_json: string, allow_partial?: boolean | null, source_profile_identity?: string | null): string;

export function authored_project_operation(operation: string, artifact_json: string): string;

export function logical_input_record(source: string, request_json: string, source_profile_identity?: string | null): string;

/**
 * Host snapshot recording and replay use the same Rust executor as Native.
 * These entrypoints do not accept old tape versions or raw device inputs.
 */
export function logical_input_record_v3(source: string, request_json: string, source_profile_identity?: string | null): string;

export function logical_input_replay(source: string, tape: Uint8Array, binding_json: string, source_profile_identity?: string | null): string;

export function logical_input_replay_v3(source: string, tape: Uint8Array, binding_json: string, allow_partial?: boolean | null, source_profile_identity?: string | null): string;

export function manipulation_input_record(source: string, request_json: string): string;

export function manipulation_input_record_v3(source: string, request_json: string): string;

export function manipulation_input_replay(source: string, tape: Uint8Array, binding_json: string): string;

export function manipulation_input_replay_v3(source: string, tape: Uint8Array, binding_json: string, allow_partial?: boolean | null): string;

export function manipulation_value_raw(text: string): string;

/**
 * Authenticated archive bytes recreate an opaque witness. The receiving VM
 * still checks the independent, reconstructed parent and the original input.
 */
export function open_browser_madi_archive(archive: Uint8Array, key: CryptoKey): Promise<any>;

export function open_ordinary_browser_madi_archive(archive: Uint8Array, key: CryptoKey): Promise<any>;

export function wasm_apply_maegim_source_edit(source: string, source_path: string, control_name: string, value_text: string): string;

export function wasm_build_info(): string;

export function wasm_canon_alrim_plan(source: string): string;

export function wasm_canon_block_editor_plan(source: string): string;

export function wasm_canon_ddn(source: string): string;

/**
 * 명시적 supported source profile용 내부 candidate canon entry다.
 * stable public WASM API 또는 V1 membership을 선언하지 않는다.
 */
export function wasm_canon_ddn_with_source_profile(source: string, source_profile_identity: string): string;

export function wasm_canon_exec_policy_map(source: string): string;

export function wasm_canon_flat_json(source: string): string;

export function wasm_canon_maegim_plan(source: string): string;

export function wasm_canon_maegim_source_plan(source: string, source_path: string): string;

/**
 * Product-private original ordinary recording comparison. Native custody
 * must be checked separately; no VM, End, restore, or ReplayVerified leaks.
 */
export function wasm_compare_general_original_recording_json(bundle_bytes: Uint8Array): string;

export function wasm_corpus_columns_json(request_json: string): string;

export function wasm_corpus_csv_intake_json(request_json: string): string;

export function wasm_corpus_evidence_json(request_json: string): string;

export function wasm_corpus_review_json(request_json: string): string;

export function wasm_corpus_seal_json(request_json: string): string;

export function wasm_corpus_sources_json(request_json: string): string;

export function wasm_deterministic_debug_json(operation: string, input_json: string): string;

export function wasm_diagnostic_display_ja_json(diagnostic_json: string): string;

export function wasm_discover_project_root_json(request_json: string): string;

export function wasm_execution_envelope_json(source: string, requested_ticks: number): string;

/**
 * Existing Tape V1 bytes only; no full-input receipt file replay format.
 */
export function wasm_export_input_tape_v1(receipts_json: string, madi_hz: number): Uint8Array;

export function wasm_gaji_extraction_plan_json(request_json: string): string;

export function wasm_gaji_lifecycle_plan_json(request_json: string): string;

/**
 * 낱말 카드의 자료. 원문만 읽고 아무것도 돌리지 않는다.
 */
export function wasm_help_cards_json(source: string, source_path: string): string;

/**
 * 낱말 하나의 `예`와 `틀린예`를 버리는 세계에서 돌린 카드.
 */
export function wasm_help_check_json(source: string, source_path: string, word: string): string;

export function wasm_historical_async_migration_evidence_json(source: string, source_path: string): string;

export function wasm_local_gaji_artifact_json(request_json: string): string;

/**
 * Same original-source observation producer used by Native. Not Proof.
 */
export function wasm_math_notebook_observe(source: string, path: string): string;

/**
 * Whole authored source adapter for the existing M6 explicit recheck callback.
 */
export function wasm_math_notebook_observe_project(artifact: string): string;

/**
 * Explicit project model observer; no fallback or proof admission.
 */
export function wasm_math_notebook_observe_project_model(artifact: string, model_kind: string): string;

/**
 * Stored candidate execution evidence verifier. It never executes a fallback
 * backend and returns a structured fail-closed verdict for content tampering.
 */
export function wasm_model_execution_verify_json(report_json: string): string;

/**
 * 검사 전용 candidate projection이다. persistent public wire/ABI가 아니다.
 */
export function wasm_model_ir_candidate_json(source: string): string;

export function wasm_model_prepared_state_json(source: string, source_path: string): string;

/**
 * Owner-approved bounded backend execution. The JSON wire remains a
 * versioned candidate and is not a public stable ABI.
 */
export function wasm_model_run_candidate_json(source: string): string;

/**
 * Source labels are provenance only; they never participate in backend
 * selection. This candidate API lets project/CLI parity bind the same label.
 */
export function wasm_model_run_candidate_json_with_source_file(source: string, source_file: string): string;

/**
 * Additive internal candidate carrier for lexer-backed RD-457 metadata.
 * It deliberately does not alter the established source-analysis v1 export.
 */
export function wasm_module_directive_analysis_snapshot_json(request_json: string): string;

export function wasm_normalize_project_source_json(source_json: string): string;

/**
 * Whole authored artifact observation; saved success is never accepted.
 */
export function wasm_observe_algebra_project_json(artifact: string): string;

/**
 * Explicit observation opt-in. Default verification API remains unchanged.
 */
export function wasm_observe_algebra_source_json(source: string, source_path: string): string;

/**
 * Read-only observations from the same conditional source checker.
 * This response never issues an unconditional theorem or a saved receipt.
 */
export function wasm_observe_assumption_source_json(source: string, source_path: string): string;

export function wasm_observe_linear_problem_json(source: string, source_path: string, target_json: string): string;

export function wasm_observe_linear_targets_json(source: string, source_path: string): string;

export function wasm_preprocess_source(source: string): string;

/**
 * Returns the bounded runtime-artifact primary-view decision for one run.
 * This is a candidate product ABI for the primary-only wave; callers must
 * render only a selected artifact and surface diagnostics for absent/ambiguous.
 */
export function wasm_primary_view_decision_json(source: string, requested_ticks: number): string;

export function wasm_project_authoring_completion_json(request_json: string): string;

export function wasm_project_authoring_definition_json(request_json: string): string;

export function wasm_project_authoring_hover_json(request_json: string): string;

export function wasm_project_authoring_references_json(request_json: string): string;

export function wasm_project_authoring_rename_preview_json(request_json: string): string;

export function wasm_project_authoring_snapshot_json(request_json: string): string;

export function wasm_project_edit_plan_json(request_json: string): string;

export function wasm_project_execution_recipe_json(request_json: string): string;

export function wasm_project_export_text_json(request_json: string): string;

export function wasm_project_gaji_lock_json(source_json: string): string;

export function wasm_project_graph_json(source_json: string): string;

export function wasm_project_prepare_link_json(source_json: string, target: string, inspect_graph: boolean, inspect_lock: boolean): string;

export function wasm_project_run_summary_json(source_json: string, target: string, inspect_graph: boolean, inspect_lock: boolean): string;

/**
 * RuntimeBridge/Workbench local-project variant of the same shared
 * host-resource invocation algorithm used by the native product frontdoor.
 */
export function wasm_project_run_summary_with_host_resources_json(source_json: string, target: string, inspect_graph: boolean, inspect_lock: boolean, host_resource_request_json: string): string;

export function wasm_project_source_sha256_json(source_json: string): string;

export function wasm_project_symbols_json(source_json: string): string;

/**
 * For the editor: the same names and links, without running the work.
 */
export function wasm_project_symbols_without_run_json(source_json: string): string;

export function wasm_publish_local_gotgan_json(request_json: string): string;

/**
 * Recorded source readback only. No fresh registration/capture, VM, world,
 * runtime restoration, host first-use authority or publication capability.
 */
export function wasm_restore_recorded_source_revision(payload_utf8: string, envelope: Uint8Array, project: Uint8Array, parent: Uint8Array, revision: Uint8Array, integrity: Uint8Array, profile: Uint8Array, pesi: Uint8Array): string;

export function wasm_run_roles_with_source_profile_json(source: string, source_path: string, requested_ticks: number, source_profile_identity: string): string;

export function wasm_run_summary_json(source: string, source_path: string, requested_ticks: number, fresh_inputs_json?: string | null): string;

export function wasm_run_summary_with_authored_bogae_json(source: string, source_path: string, requested_ticks: number, source_profile: string, artifact_json: string, receipts_json?: string | null, param_overrides_json?: string | null): string;

/**
 * Typed host-resource request entrypoint for RuntimeBridge/Workbench.
 */
export function wasm_run_summary_with_bogae_entry_json(source: string, source_path: string, requested_ticks: number, source_profile: string, entry: string): string;

/**
 * A project's linked source run with the start its linker named
 * (`prepare_link.target`). See `run_summary_from_linked_source_with_project_entry`.
 */
export function wasm_run_summary_with_source_profile_and_project_entry_json(source: string, source_path: string, requested_ticks: number, source_profile_identity: string, project_entry: string): string;

/**
 * Typed host-resource request entrypoint for RuntimeBridge/Workbench.
 * The bridge supplies sealed text payloads for record or a sealed transcript
 * for replay; it never interprets their semantic identity itself.
 */
export function wasm_run_summary_with_source_profile_host_resources_json(source: string, source_path: string, requested_ticks: number, source_profile_identity: string, host_resource_request_json: string): string;

/**
 * Typed host-resource request entrypoint for RuntimeBridge/Workbench.
 */
export function wasm_run_summary_with_source_profile_input_receipts_json(source: string, source_path: string, requested_ticks: number, source_profile_identity: string, receipts_json: string, param_overrides_json?: string | null, bogae_entry?: string | null): string;

export function wasm_run_summary_with_source_profile_json(source: string, source_path: string, requested_ticks: number, source_profile_identity: string): string;

export function wasm_run_summary_with_source_profile_tape_v1_json(source: string, source_path: string, source_profile_identity: string, tape_bytes: Uint8Array): string;

export function wasm_search_local_gotgan_json(request_json: string): string;

export function wasm_source_analysis_snapshot_json(request_json: string): string;

/**
 * Observation-only summary; this JSON cannot be imported as proof authority.
 */
export function wasm_verify_assumption_source_json(source: string, source_path: string): string;

export function wasm_verify_local_gaji_artifact_json(artifact_json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_ddnauthoredmadihandoff_free: (a: number, b: number) => void;
    readonly __wbg_ddncompactlogicalinputvm_free: (a: number, b: number) => void;
    readonly __wbg_ddnlogicalinputvm_free: (a: number, b: number) => void;
    readonly __wbg_ddnmanipulationvm_free: (a: number, b: number) => void;
    readonly __wbg_ddnwasmvm_free: (a: number, b: number) => void;
    readonly authored_logical_input_record_v3: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly authored_logical_input_replay_v3: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => void;
    readonly authored_project_operation: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnauthoredmadihandoff_protect_browser_archive: (a: number, b: number, c: number) => void;
    readonly ddnauthoredmadihandoff_protect_ordinary_browser_archive: (a: number, b: number, c: number) => void;
    readonly ddnauthoredmadihandoff_take_packet: (a: number, b: number) => void;
    readonly ddncompactlogicalinputvm_new: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly ddncompactlogicalinputvm_observation_json: (a: number, b: number, c: number) => void;
    readonly ddncompactlogicalinputvm_seal_json: (a: number, b: number) => void;
    readonly ddncompactlogicalinputvm_step_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_abort_input: (a: number, b: number, c: number) => void;
    readonly ddnlogicalinputvm_accept_authored_madi_handoff: (a: number, b: number, c: number) => void;
    readonly ddnlogicalinputvm_accept_authored_madi_packet: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnlogicalinputvm_bind_authored_project_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly ddnlogicalinputvm_bind_source_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly ddnlogicalinputvm_export_project_checkpoint: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnlogicalinputvm_export_saved_project: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnlogicalinputvm_failed_prefix_v3_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_finish_notice_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_finish_pending_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_from_authored_project: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly ddnlogicalinputvm_from_saved_project_checkpoint: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number) => void;
    readonly ddnlogicalinputvm_hand_off_authored_madi: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_new: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly ddnlogicalinputvm_poll_authored_madi_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_preview_finish_pending_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_register_input_producer_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_result_identity_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_seal_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_step_authored_work_slice_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_step_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_step_json_delta_candidate: (a: number, b: number, c: number, d: number) => void;
    readonly ddnlogicalinputvm_stop_recording_v3_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_summary_json: (a: number, b: number) => void;
    readonly ddnlogicalinputvm_view_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_abort_input: (a: number, b: number, c: number) => void;
    readonly ddnmanipulationvm_bind_source_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnmanipulationvm_failed_prefix_v3_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_finish_notice_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_finish_pending_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnmanipulationvm_new: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnmanipulationvm_register_input_producer_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_seal_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_step_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnmanipulationvm_stop_recording_v3_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_summary_json: (a: number, b: number) => void;
    readonly ddnmanipulationvm_view_json: (a: number, b: number) => void;
    readonly ddnwasmvm_accept_ordinary_madi_handoff: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_add_view_prefix: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_apply_currentline_cell: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnwasmvm_apply_currentline_cell_with_source_profile: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
    readonly ddnwasmvm_clear_ai_injections: (a: number) => void;
    readonly ddnwasmvm_clear_debug_plan: (a: number) => number;
    readonly ddnwasmvm_clear_view_prefixes: (a: number) => void;
    readonly ddnwasmvm_columns: (a: number) => number;
    readonly ddnwasmvm_configure_authored_bogae: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_configure_bogae_entry: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_configure_debug_plan: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_configure_project_assets: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_configure_project_assets_binary: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnwasmvm_configure_project_entry: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_export_saved_project_artifact_json: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnwasmvm_fixed64_from_decimal_v1: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_from_authored_project_json: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_from_native_project_json: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_from_native_project_json_for_new_run: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnwasmvm_from_nominal_source_artifact_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly ddnwasmvm_from_saved_project_artifact_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly ddnwasmvm_get_build_info: (a: number, b: number) => void;
    readonly ddnwasmvm_get_configured_madi: (a: number) => bigint;
    readonly ddnwasmvm_get_debug_source_identity_json: (a: number, b: number) => void;
    readonly ddnwasmvm_get_execution_mode_decision_json: (a: number, b: number) => void;
    readonly ddnwasmvm_get_human_output_display_json: (a: number, b: number) => void;
    readonly ddnwasmvm_get_input_state_json: (a: number) => number;
    readonly ddnwasmvm_get_parse_warnings: (a: number) => number;
    readonly ddnwasmvm_get_promise_alerts_json: (a: number, b: number) => void;
    readonly ddnwasmvm_get_state_hash: (a: number, b: number) => void;
    readonly ddnwasmvm_get_state_json: (a: number) => number;
    readonly ddnwasmvm_hand_off_ordinary_madi: (a: number, b: number) => void;
    readonly ddnwasmvm_inject_ai_action: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnwasmvm_is_native_source_bound: (a: number) => number;
    readonly ddnwasmvm_native_source_selection_json: (a: number, b: number) => void;
    readonly ddnwasmvm_new: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_new_with_mode: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnwasmvm_new_with_source_path: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnwasmvm_poll_step_one: (a: number, b: number) => void;
    readonly ddnwasmvm_reset: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_restore_state: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_run_ticks: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_save_native_source_checkpoint: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_set_dt_fixed64_v1: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_set_input_fixed64_v1: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly ddnwasmvm_set_keys_pressed: (a: number, b: number) => void;
    readonly ddnwasmvm_set_last_key_name: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_set_param: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly ddnwasmvm_set_param_decimal_v1: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnwasmvm_set_param_fixed64: (a: number, b: number, c: number, d: number, e: bigint) => void;
    readonly ddnwasmvm_set_param_fixed64_str: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnwasmvm_set_pointer: (a: number, b: number, c: number) => void;
    readonly ddnwasmvm_set_rng_seed: (a: number, b: bigint) => void;
    readonly ddnwasmvm_step_one: (a: number, b: number) => void;
    readonly ddnwasmvm_step_one_delta_candidate: (a: number, b: number) => void;
    readonly ddnwasmvm_step_one_final_cells_candidate: (a: number, b: number) => void;
    readonly ddnwasmvm_step_one_single_candidate: (a: number, b: number) => void;
    readonly ddnwasmvm_step_one_with_input_fixed64_v1: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly ddnwasmvm_step_one_with_input_fixed64_v1_delta_candidate: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly ddnwasmvm_update_logic: (a: number, b: number, c: number, d: number) => void;
    readonly ddnwasmvm_update_logic_with_mode: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnwasmvm_update_logic_with_source_path: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly ddnwasmvm_update_logic_with_source_profile: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
    readonly ddnwasmvm_update_logic_with_source_profile_and_project_entry: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => void;
    readonly logical_input_record: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly logical_input_record_v3: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly logical_input_replay: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly logical_input_replay_v3: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => void;
    readonly manipulation_input_record: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly manipulation_input_record_v3: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly manipulation_input_replay: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly manipulation_input_replay_v3: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
    readonly manipulation_value_raw: (a: number, b: number, c: number) => void;
    readonly open_browser_madi_archive: (a: number, b: number, c: number, d: number) => void;
    readonly open_ordinary_browser_madi_archive: (a: number, b: number, c: number) => void;
    readonly wasm_apply_maegim_source_edit: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly wasm_build_info: (a: number) => void;
    readonly wasm_canon_alrim_plan: (a: number, b: number, c: number) => void;
    readonly wasm_canon_block_editor_plan: (a: number, b: number, c: number) => void;
    readonly wasm_canon_ddn: (a: number, b: number, c: number) => void;
    readonly wasm_canon_ddn_with_source_profile: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_canon_exec_policy_map: (a: number, b: number, c: number) => void;
    readonly wasm_canon_flat_json: (a: number, b: number, c: number) => void;
    readonly wasm_canon_maegim_plan: (a: number, b: number, c: number) => void;
    readonly wasm_canon_maegim_source_plan: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_compare_general_original_recording_json: (a: number, b: number, c: number) => void;
    readonly wasm_corpus_columns_json: (a: number, b: number, c: number) => void;
    readonly wasm_corpus_csv_intake_json: (a: number, b: number, c: number) => void;
    readonly wasm_corpus_evidence_json: (a: number, b: number, c: number) => void;
    readonly wasm_corpus_review_json: (a: number, b: number, c: number) => void;
    readonly wasm_corpus_seal_json: (a: number, b: number, c: number) => void;
    readonly wasm_corpus_sources_json: (a: number, b: number, c: number) => void;
    readonly wasm_deterministic_debug_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_diagnostic_display_ja_json: (a: number, b: number, c: number) => void;
    readonly wasm_discover_project_root_json: (a: number, b: number, c: number) => void;
    readonly wasm_execution_envelope_json: (a: number, b: number, c: number, d: number) => void;
    readonly wasm_export_input_tape_v1: (a: number, b: number, c: number, d: number) => void;
    readonly wasm_gaji_extraction_plan_json: (a: number, b: number, c: number) => void;
    readonly wasm_gaji_lifecycle_plan_json: (a: number, b: number, c: number) => void;
    readonly wasm_help_cards_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_help_check_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly wasm_historical_async_migration_evidence_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_local_gaji_artifact_json: (a: number, b: number, c: number) => void;
    readonly wasm_math_notebook_observe: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_math_notebook_observe_project: (a: number, b: number, c: number) => void;
    readonly wasm_math_notebook_observe_project_model: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_model_execution_verify_json: (a: number, b: number, c: number) => void;
    readonly wasm_model_ir_candidate_json: (a: number, b: number, c: number) => void;
    readonly wasm_model_prepared_state_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_model_run_candidate_json: (a: number, b: number, c: number) => void;
    readonly wasm_model_run_candidate_json_with_source_file: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_module_directive_analysis_snapshot_json: (a: number, b: number, c: number) => void;
    readonly wasm_normalize_project_source_json: (a: number, b: number, c: number) => void;
    readonly wasm_observe_algebra_project_json: (a: number, b: number, c: number) => void;
    readonly wasm_observe_algebra_source_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_observe_assumption_source_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_observe_linear_problem_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly wasm_observe_linear_targets_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_preprocess_source: (a: number, b: number, c: number) => void;
    readonly wasm_primary_view_decision_json: (a: number, b: number, c: number, d: number) => void;
    readonly wasm_project_authoring_completion_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_authoring_definition_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_authoring_hover_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_authoring_references_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_authoring_rename_preview_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_authoring_snapshot_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_edit_plan_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_execution_recipe_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_export_text_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_gaji_lock_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_graph_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_prepare_link_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly wasm_project_run_summary_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly wasm_project_run_summary_with_host_resources_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly wasm_project_source_sha256_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_symbols_json: (a: number, b: number, c: number) => void;
    readonly wasm_project_symbols_without_run_json: (a: number, b: number, c: number) => void;
    readonly wasm_publish_local_gotgan_json: (a: number, b: number, c: number) => void;
    readonly wasm_restore_recorded_source_revision: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number, o: number, p: number, q: number) => void;
    readonly wasm_run_roles_with_source_profile_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
    readonly wasm_run_summary_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
    readonly wasm_run_summary_with_authored_bogae_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number) => void;
    readonly wasm_run_summary_with_bogae_entry_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => void;
    readonly wasm_run_summary_with_source_profile_and_project_entry_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => void;
    readonly wasm_run_summary_with_source_profile_host_resources_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number) => void;
    readonly wasm_run_summary_with_source_profile_input_receipts_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number, m: number, n: number) => void;
    readonly wasm_run_summary_with_source_profile_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => void;
    readonly wasm_run_summary_with_source_profile_tape_v1_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly wasm_search_local_gotgan_json: (a: number, b: number, c: number) => void;
    readonly wasm_source_analysis_snapshot_json: (a: number, b: number, c: number) => void;
    readonly wasm_verify_assumption_source_json: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasm_verify_local_gaji_artifact_json: (a: number, b: number, c: number) => void;
    readonly __wasm_bindgen_func_elem_1705: (a: number, b: number) => void;
    readonly __wasm_bindgen_func_elem_1706: (a: number, b: number, c: number, d: number) => void;
    readonly __wbindgen_export: (a: number, b: number) => number;
    readonly __wbindgen_export2: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export3: (a: number) => void;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export4: (a: number, b: number, c: number) => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
