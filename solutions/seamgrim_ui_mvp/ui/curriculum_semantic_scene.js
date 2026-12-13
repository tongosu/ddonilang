export const CURRICULUM_SEMANTIC_SCENE_SCHEMA = "seamgrim.curriculum_semantic_scene.v0";

function asObject(value) {
  return value && typeof value === "object" && !Array.isArray(value) ? value : {};
}

function asArray(value) {
  return Array.isArray(value) ? value : [];
}

function asText(value, fallback = "") {
  const text = String(value ?? "").trim();
  return text || fallback;
}

function listText(values = []) {
  return asArray(values).map((item) => String(item ?? "").trim()).filter(Boolean);
}

function selectorValue(value) {
  return String(value ?? "").replaceAll("\\", "\\\\").replaceAll('"', '\\"');
}

function sortDeep(value) {
  if (Array.isArray(value)) return value.map((item) => sortDeep(item));
  if (value && typeof value === "object") {
    const out = {};
    Object.keys(value)
      .filter((key) => value[key] !== undefined && typeof value[key] !== "function")
      .sort()
      .forEach((key) => {
        out[key] = sortDeep(value[key]);
      });
    return out;
  }
  return value;
}

function controlAnchorRows(values = [], controlValues = {}) {
  const current = asObject(controlValues);
  return listText(values).map((name) => {
    const resolved = Object.prototype.hasOwnProperty.call(current, name);
    return {
      anchor_id: `control.${name}`,
      kind: "control",
      name,
      a11y_label: `조절값 ${name}`,
      target_selector: `[data-control-name="${selectorValue(name)}"]`,
      binding: {
        source: "slider_panel",
        resolved,
        value: resolved ? current[name] : null,
      },
      state_hash_participation: false,
    };
  });
}

function observationAnchorRows(values = [], observationRows = []) {
  const rows = asArray(observationRows).filter((row) => row && typeof row === "object");
  const byId = new Map(rows.map((row) => [asText(row.id), row]));
  return listText(values).map((name) => {
    const row = byId.get(name) ?? null;
    return {
      anchor_id: `observation.${name}`,
      kind: "observation",
      name,
      a11y_label: `관찰값 ${name}`,
      target_selector: `[data-observation-id="${selectorValue(name)}"]`,
      binding: {
        source: "committed_observation_payload",
        resolved: Boolean(row),
        value: row?.value ?? null,
        unit: asText(row?.unit),
        delta: row?.delta ?? null,
        role: asText(row?.role),
        source_ref: asText(row?.source_ref),
      },
      state_hash_participation: false,
    };
  });
}

function primaryViewBinding(primaryView, primaryViewMode) {
  const requested = asText(primaryView);
  const mode = asText(primaryViewMode);
  const selector = mode === "graph"
    ? "#run-main-graph-host"
    : (mode === "space2d" || mode === "debug-fallback")
      ? "#canvas-bogae"
      : "";
  return {
    requested,
    mode,
    target_selector: selector,
    resolved: Boolean(requested && mode && selector),
  };
}

export function buildCurriculumSemanticSceneV0(
  lesson = null,
  { controlValues = null, observationRows = null, primaryViewMode = "" } = {},
) {
  const row = asObject(lesson);
  const card = asObject(row.curriculumCard);
  const display = asObject(card.display);
  const lessonId = asText(row.id, asText(card.lesson_id, "custom"));
  const controls = listText(card.allowed_controls);
  const observations = listText(card.allowed_observations);
  const concepts = listText(display.core_concepts);
  const anchors = [
    ...controlAnchorRows(controls, controlValues),
    ...observationAnchorRows(observations, observationRows),
  ];
  const resolvedCount = anchors.filter((anchor) => anchor.binding?.resolved === true).length;
  const viewBinding = primaryViewBinding(card.primary_view, primaryViewMode);
  return sortDeep({
    schema: CURRICULUM_SEMANTIC_SCENE_SCHEMA,
    scene_id: `semantic_scene.${lessonId}`,
    lesson_id: lessonId,
    world_id: asText(card.world_id, lessonId),
    primary_view: asText(card.primary_view, ""),
    semantic_scene_claim: "teaching_overlay_with_runtime_bindings",
    concept_labels: concepts,
    anchors,
    primary_view_binding: viewBinding,
    runtime_binding: {
      expected_count: anchors.length,
      resolved_count: resolvedCount,
      complete: anchors.length > 0 && resolvedCount === anchors.length && viewBinding.resolved,
      observation_source: "seamgrim.observation_payload.v1",
      control_source: "slider_panel",
    },
    reading_order: [
      "prediction_prompt",
      "control_anchors",
      "primary_view",
      "observation_anchors",
      "explanation_prompt",
    ],
    prompts: {
      prediction: asText(card.prediction_prompt, ""),
      explanation: asText(card.inquiry_prompt, ""),
    },
    boundaries: {
      state_hash_participation: false,
      world_state_storage: false,
      semantic_runtime_completion_claim: false,
      control_observation_binding_claim: true,
      accessibility_name_claim: true,
    },
  });
}

export function summarizeCurriculumSemanticScene(scene = null) {
  const row = asObject(scene);
  const anchors = asArray(row.anchors);
  const controlCount = anchors.filter((anchor) => anchor.kind === "control").length;
  const observationCount = anchors.filter((anchor) => anchor.kind === "observation").length;
  const resolved = Number(row?.runtime_binding?.resolved_count ?? 0);
  const expected = Number(row?.runtime_binding?.expected_count ?? anchors.length);
  return `의미 장면: 조절 ${controlCount} · 관찰 ${observationCount} · 연결 ${resolved}/${expected}`;
}
