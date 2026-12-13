#!/usr/bin/env node

import {
  buildCommittedSemanticViewPayload,
  orderedObservationsFromWasmState,
  stableSemanticJson,
} from "../solutions/seamgrim_ui_mvp/ui/workbench/semantic_view_payload.js";

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function wasmState(tick, theta, omega, energy) {
  return {
    tick_id: tick,
    state_hash: `blake3:state_${tick}`,
    channels: [
      { key: "theta", dtype: "num", role: "state" },
      { key: "omega", dtype: "num", role: "state" },
      { key: "energy", dtype: "num", role: "state" },
    ],
    row: [theta, omega, energy],
  };
}

const run = {
  run_id: "run_semantic",
  source_hash: "sha256:source",
  frames: [
    {
      frame_id: 0,
      madi: 0,
      state_hash: "blake3:state_0",
      source_hash: "sha256:source",
      wasm_state: wasmState(0, 0.5, 0, 1.2),
    },
    {
      frame_id: 1,
      madi: 1,
      state_hash: "blake3:state_1",
      source_hash: "sha256:source",
      wasm_state: wasmState(1, 0.48, -0.1, 1.2),
    },
  ],
};

const project = { id: "pendulum", primaryView: "pendulum" };
const primaryConfig = { primary_view: "pendulum", role: "primary", mode: "ddn-main" };
const first = buildCommittedSemanticViewPayload({ project, run, frame: run.frames[1], viewConfig: primaryConfig });
const repeated = buildCommittedSemanticViewPayload({ project, run, frame: run.frames[1], viewConfig: primaryConfig });

assert(stableSemanticJson(first) === stableSemanticJson(repeated), "same frame and view config must produce byte-equivalent semantic payloads");
assert(first.semantic_payload_hash === repeated.semantic_payload_hash, "same frame and view config hash mismatch");
assert(first.committed_frame.run_id === "run_semantic", "committed run identity missing");
assert(first.committed_frame.frame_id === 1 && first.committed_frame.madi === 1, "committed frame identity mismatch");
assert(first.committed_frame.state_hash === "blake3:state_1", "committed state hash mismatch");
assert(first.ordered_observations.map((row) => row.name).join(",") === "theta,omega,energy", "observation order changed");
assert(first.view_binding.resolved_channels.join(",") === "theta,omega,energy", "pendulum binding resolution mismatch");
assert(first.committed_trajectory.length === 2, "committed trajectory did not include both frames");

const overlay = buildCommittedSemanticViewPayload({
  project,
  run,
  frame: run.frames[1],
  viewConfig: { ...primaryConfig, role: "overlay" },
});
assert(overlay.semantic_payload_hash !== first.semantic_payload_hash, "view config change did not change semantic payload hash");
assert(overlay.committed_frame.state_hash === first.committed_frame.state_hash, "view config changed runtime state hash");
assert(overlay.view_config.participates_in_state_hash === false, "view config must remain outside runtime state hash");

const observations = orderedObservationsFromWasmState(wasmState(2, 0.4, -0.2, 1.19));
assert(observations.every((row) => row.state_hash_participation === true), "runtime observations must be marked state-derived");

console.log("seamgrim_workbench_semantic_view_payload: ok");
