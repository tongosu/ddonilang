#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
pub mod ai_prompt;
#[cfg(not(target_arch = "wasm32"))]
pub mod ai_extract_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod alrim_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod bogae_bundle_workflow;
#[doc(hidden)]
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
pub mod bogae_bdl;
#[doc(hidden)]
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
pub mod bogae_edit_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod bogae_playback_workflow;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
mod bogae_web_drawlist;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
mod bogae_console_drawlist;
#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod canon_artifacts;
pub mod canon;
#[doc(hidden)]
pub mod fixed_trapezoid;
pub mod grid_path;
pub mod grid_pieces;
pub mod grid_rows;
pub mod random_bag;
#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub mod state_transition_failure_report;
pub mod bogae_composition;
pub mod bogae_projection;
pub mod bogae_time;
pub mod output_display;
pub(crate) mod replay_evidence;
mod attached_call_hint;
mod branch_names;
mod condition_hooks;
pub mod bogae_recipe;
pub mod scene_value;
mod dependency_tool;
pub mod authored_project;
pub mod authored_bogae;
pub mod completion;
pub mod corpus_authoring;
pub mod corpus_csv;
#[cfg(not(target_arch = "wasm32"))]
pub mod cert_workflow;
pub mod currentline_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod dataset_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod repl_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod replay_diff;
pub mod ddn_runtime;
pub mod math_notebook;
pub mod linear_problem;
pub mod result_place;
pub mod deterministic_debug;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod storage_observation;
#[cfg(not(target_arch = "wasm32"))]
pub mod dotbogi_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod bdl_packet;
#[cfg(not(target_arch = "wasm32"))]
pub mod observation_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod asset_manifest;
#[cfg(not(target_arch = "wasm32"))]
pub mod tensor_artifact;
#[cfg(not(target_arch = "wasm32"))]
pub mod goal_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod latency_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod safety_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod scan_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod intent_workflow;
pub mod input_tape;
pub mod input_tape_v3;
pub mod logical_input_tape;
pub mod manipulation_input;
pub mod input_receipt;
pub mod host_resource;
#[cfg(not(target_arch = "wasm32"))]
pub mod live_input;
pub mod geoul_snapshot;
#[cfg(not(target_arch = "wasm32"))]
pub mod geoul_bundle;
#[cfg(not(target_arch = "wasm32"))]
pub mod geoul_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod goap_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod world_diff_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod workshop_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod heal_workflow;
pub mod help_card;
pub mod help_check;
#[cfg(not(target_arch = "wasm32"))]
pub mod story_timeline_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod train_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod eval_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod edu_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod evolve_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod evolving_universe_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod gateway_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod imitation_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod infer_workflow;
#[cfg(not(target_arch = "wasm32"))]
mod source_decoding;
mod logical_source_path;
pub mod proof_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod reward_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod symbolic_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod swarm_workflow;
pub mod domain_evidence_manifest;
pub mod file_meta;
mod fixed64_boundary;
pub mod gate0_registry;
#[cfg(not(target_arch = "wasm32"))]
pub mod gaji_seal_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod gaji_plan_workflow;
pub mod local_project;
pub mod lint;
pub mod lsp;
pub use lsp::diagnostics;
pub mod diagnostic_display;
pub use lsp::hover;
pub mod model_runtime;
pub mod module_directive_analysis;
pub mod name_binding;
#[cfg(not(target_arch = "wasm32"))]
pub mod numeric_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod nurigym_workflow;
pub mod preprocess;
pub mod primary_view;
pub mod project_authoring;
// RD-663 shared identity owner, selected from its fixed predecessor lineage.
pub mod project_snapshot_identity;
pub(crate) mod project_revision_envelope_supply;
pub(crate) mod project_revision_envelope;
pub(crate) mod source_snapshot_admission;
pub(crate) mod saved_definition_identity;
pub(crate) mod snapshot_v2_durable_transaction;
pub(crate) mod snapshot_v2_host_bridge;
pub(crate) mod registered_atom_contract;
pub(crate) mod subject_reference_owner;
pub(crate) mod tuple_saved_type_plan;
pub(crate) mod numeric_constraint_plan;
pub(crate) mod function_call_graph;
mod state_machine_binding;
#[cfg(not(target_arch = "wasm32"))]
pub mod patch_workflow;
mod reproduction_identity;
pub mod runtime_surface;
pub mod sealed_domain_dataset;
#[cfg(not(target_arch = "wasm32"))]
pub mod seulgi_bundle_workflow;
#[cfg(test)]
mod self_contained_test_sources;
pub mod source_analysis;
#[cfg(not(target_arch = "wasm32"))]
pub mod state_trace_wire;
#[cfg(not(target_arch = "wasm32"))]
pub mod source_frontdoor_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod social_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod test_workflow;
pub mod unit_wire;
mod basic_tensor_element_type_identity;
pub mod work_cost;
#[cfg(not(target_arch = "wasm32"))]
pub mod workbench_host;
#[cfg(not(target_arch = "wasm32"))]
pub mod warp_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod universe_workflow;

#[cfg(feature = "wasm")]
pub mod wasm_api;
#[cfg(not(target_arch = "wasm32"))]
pub mod artifact_output;
#[cfg(not(target_arch = "wasm32"))]
pub mod docset_workflow;
#[cfg(not(target_arch = "wasm32"))]
pub mod gaji_lock_workflow;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
pub mod gaji_registry;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
#[doc(hidden)]
pub mod gaji_local_deploy;
#[cfg(not(target_arch = "wasm32"))]
pub mod paths;

// Retained adapters that call a shared workflow must use the same JSON value
// identity as that workflow. This is an internal Rust API, not a public wire
// contract.
pub use serde_json;

mod native_source_observation;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod cert;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod proof_cli;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod detjson;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod management_cli;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
mod schema;

#[cfg(not(target_arch = "wasm32"))]
pub mod worker_protocol;

#[cfg(not(target_arch = "wasm32"))]
pub mod native_worker;

#[cfg(any(not(target_arch = "wasm32"), feature = "wasm"))]
pub mod native_run_request;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod runtime_proof;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod latency_cli;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
#[doc(hidden)]
pub mod open_policy_file;

#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
#[doc(hidden)]
pub mod open_replay_log;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
#[doc(hidden)]
pub mod legacy_solveplan;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
#[doc(hidden)]
pub mod legacy_eco_diagnostics;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
mod bogae_cli_artifact;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod canon_cli;

// Shared existing lifecycle selection; internal Rust consumer transport.
pub mod runtime_lifecycle;

pub mod runtime_initial_state;
pub mod runtime_compatibility_number;

#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
#[doc(hidden)]
pub mod runtime_compatibility_unit;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub mod ssot_lineage;
#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub(crate) mod replay_admission;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub(crate) mod replay_observation;

#[cfg(all(not(target_arch="wasm32"),feature="internal-tools"))]
pub(crate) mod replay_branch_common;

#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
pub mod cli_terminal;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
pub mod eco;
#[cfg(all(not(target_arch = "wasm32"), feature = "internal-tools"))]
mod eco_atomic_wire;
