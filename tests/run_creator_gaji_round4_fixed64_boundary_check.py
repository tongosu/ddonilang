#!/usr/bin/env python
from __future__ import annotations

import hashlib
import json
import re
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "tests" / "pack" / "creator_gaji_round4_fixed64_boundary_v1"
EVIDENCE = PACK / "r4_evidence.detjson"
COMMON = ROOT / "tools" / "common-cli"
R4_ARTIFACT_COMMIT = "662b58c90"
WEB_WASM_DIR = "solutions/seamgrim_ui_mvp/ui/wasm"
FLOAT_TOKEN = re.compile(r"(?<![A-Za-z0-9_])f(?:32|64)(?![A-Za-z0-9_])")


def fail(code: str, message: str) -> int:
    print(f"{code}: {message}")
    return 1


def canonical_text_bytes(data: bytes) -> bytes:
    return data.replace(b"\r\n", b"\n")


def git_blob(path: str) -> bytes:
    return subprocess.check_output(
        ["git", "show", f"{R4_ARTIFACT_COMMIT}:{WEB_WASM_DIR}/{path}"],
        cwd=ROOT,
        stderr=subprocess.PIPE,
        timeout=60,
    )


def sha256(data: bytes, *, text: bool = False) -> str:
    return hashlib.sha256(canonical_text_bytes(data) if text else data).hexdigest()


def source(path: str) -> str:
    return (COMMON / path).read_text(encoding="utf-8")


def main() -> int:
    evidence = json.loads(EVIDENCE.read_text(encoding="utf-8"))
    if evidence.get("schema") != "ddn.creator_gaji_round4_fixed64_boundary.evidence.v1":
        return fail("E_R4_SCHEMA", repr(evidence.get("schema")))

    core_fixed = source("core/src/fixed64.rs")
    for forbidden in ("from_f64_lossy", "SCALE_F64", "FIXED64_LINT_ALLOW"):
        if forbidden in core_fixed:
            return fail("E_R4_CORE_FLOAT_API", forbidden)
    for required in ("pub fn from_ratio", "pub fn parse_decimal", "fn parse_decimal_raw"):
        if required not in core_fixed:
            return fail("E_R4_CORE_DECIMAL_API", required)

    for path in (COMMON / "core" / "src").rglob("*.rs"):
        if path.name == "fixed64_lint_gate.rs":
            continue
        text = path.read_text(encoding="utf-8")
        if FLOAT_TOKEN.search(text) or "FIXED64_LINT_ALLOW" in text:
            return fail("E_R4_CORE_FLOAT_TOKEN", str(path.relative_to(ROOT)))

    lang_text = "\n".join(path.read_text(encoding="utf-8") for path in (COMMON / "lang" / "src").rglob("*.rs"))
    if "from_f64_lossy" in lang_text or "SCALE_F64" in lang_text or FLOAT_TOKEN.search(lang_text):
        return fail("E_R4_LANG_FLOAT_BOUNDARY", "lang still owns a binary float conversion")
    for path, required in {
        "lang/src/parser/expressions.rs": "Fixed64::parse_decimal_exact(&t.raw)",
        "lang/src/runtime.rs": "Fixed64::parse_decimal(trimmed)",
        "tool/src/edu_workflow.rs": "(frac_digits << 32) / scale",
        "tool/src/ddn_runtime/numeric_values.rs": "Fixed64::parse_decimal(text)",
        "tool/src/unit_wire.rs": "JsonValue::String(s) => Fixed64::parse_decimal(s)",
    }.items():
        if required not in source(path):
            return fail("E_R4_DECIMAL_PATH", f"{path}: {required}")

    adapter = source("tool/src/fixed64_boundary.rs")
    for required in ("trait Fixed64FloatBoundary", "const SCALE_F64", "fn from_f64_lossy"):
        if required not in adapter:
            return fail("E_R4_TOOL_ADAPTER", required)
    if "Fixed64FloatBoundary" not in source("tool/src/ddn_runtime.rs"):
        return fail("E_R4_TOOL_ADAPTER_IMPORT", "tool/src/ddn_runtime.rs")
    if "JsonValue::Number(n) => reject_binary_json_number(n)" not in source("tool/src/unit_wire.rs"):
        return fail("E_R4_JSON_BOUNDARY", "generic JSON numbers must not enter Fixed64")
    reward = source("tool/src/nurigym_workflow.rs")
    if "Fixed64::from_f64_lossy" in reward or "fn fixed64_from_reward_weight(value: f64)" not in reward:
        return fail("E_R4_REWARD_BOUNDARY", "reward weight boundary not explicit")

    vectors = evidence.get("determinism_vectors", {})
    if vectors.get("determinism_vector_v1") != [
        6442450944,
        2147483648,
        -2147483648,
        2147483648,
        8589934592,
        2147483648,
        0,
    ]:
        return fail("E_R4_DETERMINISM_VECTOR", repr(vectors.get("determinism_vector_v1")))
    if vectors.get("decimal_raw", {}).get("3.14") != 13486197309:
        return fail("E_R4_DECIMAL_VECTOR", repr(vectors.get("decimal_raw")))
    if vectors.get("ratio_raw", {}).get("27315/100") != 1173170316902:
        return fail("E_R4_RATIO_VECTOR", repr(vectors.get("ratio_raw")))

    state_hash = evidence.get("state_hash_invariant", {})
    if state_hash.get("result") != "PASS" or state_hash.get("committed_fixture_tests") != 12:
        return fail("E_R4_STATE_HASH", repr(state_hash))
    tests = evidence.get("tests", [])
    if len(tests) != 8 or any(row.get("result") != "PASS" for row in tests):
        return fail("E_R4_TESTS", repr(tests))

    try:
        manifest_bytes = git_blob("ddonirang_tool.manifest.detjson")
        wasm = git_blob("ddonirang_tool_bg.wasm")
        js_binding = git_blob("ddonirang_tool.js")
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
        return fail("E_R4_HISTORICAL_ARTIFACT", f"missing archived product at {R4_ARTIFACT_COMMIT}")
    manifest = json.loads(manifest_bytes)
    artifact = evidence.get("wasm_artifact", {})
    comparisons = {
        "source_file_count": manifest.get("source_file_count"),
        "source_tree_sha256": manifest.get("source_tree_sha256"),
        "wasm_sha256": sha256(wasm),
        "wasm_size": len(wasm),
        "js_binding_sha256": sha256(js_binding, text=True),
        "manifest_sha256": sha256(manifest_bytes, text=True),
    }
    for key, actual in comparisons.items():
        if artifact.get(key) != actual:
            return fail("E_R4_HISTORICAL_ARTIFACT", f"{key}: {artifact.get(key)!r} != {actual!r}")
    if manifest.get("wasm_sha256") != artifact.get("wasm_sha256"):
        return fail("E_R4_WASM_MANIFEST", repr(manifest.get("wasm_sha256")))
    for key in ("source_hash_mode", "js_binding_hash_mode", "wasm_hash_mode"):
        if manifest.get(key) != artifact.get(key):
            return fail("E_R4_WASM_HASH_MODE", f"{key}: {manifest.get(key)!r}")

    claims = evidence.get("claims", {})
    for key, expected in {
        "r4_complete": True,
        "r0_through_r7_complete": False,
        "overall_goal_complete": False,
        "external_creator_pilot_success_count": 0,
        "docs_ssot_change": False,
    }.items():
        if claims.get(key) != expected:
            return fail("E_R4_CLAIM", f"{key}={claims.get(key)!r}")
    ssot = subprocess.run(
        ["git", "status", "--short", "--", "docs/ssot"],
        cwd=ROOT,
        text=True,
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=60,
    )
    if ssot.returncode or ssot.stdout.strip():
        return fail("E_R4_SSOT_DIRTY", ssot.stdout.strip())
    print("[creator-gaji-round4-fixed64-boundary-v1] OK common-boundary archived-r4-wasm")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
