#!/usr/bin/env node

import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { buildCommittedSemanticViewPayload } from "../solutions/seamgrim_ui_mvp/ui/workbench/semantic_view_payload.js";
import { buildSemanticRenderModel } from "../solutions/seamgrim_ui_mvp/ui/workbench/semantic_view_renderer.js";

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function frame(frameId, values, { resources = {}, viewMeta = {} } = {}) {
  const entries = Object.entries(values);
  return {
    frame_id: frameId,
    madi: frameId + 1,
    state_hash: `blake3:frame_${frameId}`,
    source_hash: "sha256:semantic_renderer",
    wasm_state: {
      channels: entries.map(([key, value]) => ({ key, dtype: typeof value === "number" ? "num" : "str", role: "state" })),
      row: entries.map(([, value]) => value),
      resources: { value_json: { ...values, ...resources } },
      view_meta: viewMeta,
    },
  };
}

function payloadFor(primaryView, frames, activeIndex = frames.length - 1, role = "primary") {
  const run = { run_id: `run_${primaryView}`, source_hash: "sha256:semantic_renderer", frames };
  return buildCommittedSemanticViewPayload({
    project: { id: primaryView, primaryView },
    run,
    frame: frames[activeIndex],
    viewConfig: { primary_view: primaryView, role, mode: "ddn-main" },
  });
}

const pendulumPrimary = buildSemanticRenderModel(payloadFor("pendulum", [
  frame(0, { theta: 0.25, omega: -0.1, energy: 1.4, L: 2 }),
]));
const pendulumOverlay = buildSemanticRenderModel(payloadFor("pendulum", [
  frame(0, { theta: 0.25, omega: -0.1, energy: 1.4, L: 2 }),
], 0, "overlay"));
assert(pendulumPrimary.status === "ready", "pendulum renderer did not resolve committed theta");
assert(pendulumPrimary.current.theta === 0.25, "pendulum used a non-committed theta");
assert(Math.abs(pendulumPrimary.current.physical_bob.x - 2 * Math.sin(0.25)) < 1e-12, "pendulum bob x was not derived from committed theta/L");
assert(Math.abs(pendulumPrimary.current.physical_bob.y + 2 * Math.cos(0.25)) < 1e-12, "pendulum bob y was not derived from committed theta/L");
assert(JSON.stringify(pendulumOverlay.overlay.normalized_bob) === JSON.stringify(pendulumPrimary.current.normalized_bob), "pendulum overlay left the primary coordinate system");
assert(pendulumPrimary.labels.some((row) => row.key === "omega" && row.value === -0.1), "pendulum committed omega label missing");

const projectileFrames = [
  frame(0, { t: 0, x: 0, y: 0, vx: 8, vy: 15 }),
  frame(1, { t: 1, x: 0.8, y: 1.5, vx: 8, vy: 14.02 }),
  frame(2, { t: 2, x: 1.6, y: 2.902, vx: 8, vy: 13.04 }),
];
const projectilePayload = payloadFor("projectile", projectileFrames, 1);
const projectile = buildSemanticRenderModel(projectilePayload);
assert(projectile.status === "ready", "projectile renderer did not resolve committed x/y");
assert(projectile.current.x === 0.8 && projectile.current.y === 1.5, "projectile current point was not the active committed frame");
assert(projectile.trajectory.length === 2, "projectile trajectory included a future committed frame beyond the active cursor");
assert(projectile.trajectory.at(-1).state_hash === "blake3:frame_1", "projectile trajectory did not end at the active committed frame");
assert(projectile.labels.some((row) => row.key === "vy" && row.value === 14.02), "projectile committed velocity label missing");

const board = [
  [".", ".", "."],
  [".", "O", "."],
  [".", ".", "."],
];
const gridPayload = payloadFor("grid", [
  frame(6, { tick: 7 }, {
    resources: { board, piece: { x: 1, y: 1 } },
    viewMeta: {
      space2d: {
        camera: { x_min: 0, x_max: 3, y_min: 0, y_max: 3 },
        drawlist: [{ kind: "circle", x: 1.5, y: 1.5, r: 0.25 }],
      },
    },
  }),
]);
const grid = buildSemanticRenderModel(gridPayload);
assert(grid.status === "ready", "grid renderer ignored committed board/view geometry");
assert(grid.tick === 7, "grid renderer did not use committed tick");
assert(grid.position.x === 1 && grid.position.y === 1, "grid renderer did not use committed piece position");
assert(grid.geometry_source === "committed_view_meta_or_drawlist", "grid renderer geometry was not committed runtime data");

const line = buildSemanticRenderModel(payloadFor("line", [frame(0, { a: 2, b: 1, x: 2, y: 5 })]));
assert(line.status === "ready" && line.current.x === 2 && line.current.y === 5, "static graph did not use committed result point");
assert(line.labels.map((row) => row.key).join(",") === "x,y,a,b", "static graph semantic labels missing");

const awaiting = buildSemanticRenderModel(buildCommittedSemanticViewPayload({
  project: { id: "empty", primaryView: "pendulum" },
  viewConfig: { primary_view: "pendulum", role: "primary", mode: "ddn-main" },
}));
assert(awaiting.status === "awaiting_committed_frame", "pre-run preview fabricated a runtime frame");

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const workbenchSource = await fs.readFile(path.join(root, "solutions/seamgrim_ui_mvp/ui/workbench/workbench.js"), "utf8");
for (const forbidden of ["theta = 0.52", "projectileParamsFromSource", "projectilePoints", "readDdnSetupNumber", "grid session tick 0"]) {
  assert(!workbenchSource.includes(forbidden), `forbidden renderer shortcut remains: ${forbidden}`);
}

console.log("seamgrim_workbench_semantic_view_renderer: ok");
