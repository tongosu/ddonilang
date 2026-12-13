#!/usr/bin/env python
from __future__ import annotations

import json
import subprocess
from shutil import copyfile
import tempfile
from pathlib import Path

from _run_pack_golden_impl import ensure_common_cli_bin, prepare_recording_project

ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "tests" / "pack" / "seamgrim_projectile_representation_pair_v1"
LESSON = ROOT / "solutions" / "seamgrim_ui_mvp" / "lessons" / "rep_phys_projectile_xy_v1"
PAIR = LESSON / "representation_pair.detjson"
DECLARATIVE = LESSON / "projectile_seum_s2.ddn"
SOLVEPLAN = LESSON / "projectile_seum_s2.solveplan.detjson"
EXPLICIT = LESSON / "lesson.ddn"


def fail(code: str, message: str) -> int:
    print(f"{code}: {message}")
    return 1


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def run(cmd: list[str], *, cwd: Path = ROOT, timeout: int = 300) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=cwd,
        text=True,
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=timeout,
    )


def check_contract_and_pair() -> int:
    required = [
        PACK / "README.md",
        PACK / "contract.detjson",
        PACK / "input.ddn",
        PACK / "golden.jsonl",
        PAIR,
        DECLARATIVE,
        SOLVEPLAN,
        EXPLICIT,
        ROOT / "tests" / "seamgrim_projectile_representation_pair_runner.mjs",
    ]
    missing = [str(path.relative_to(ROOT)) for path in required if not path.exists()]
    if missing:
        return fail("E_REP_PAIR_MISSING", repr(missing))
    contract = json.loads(read(PACK / "contract.detjson"))
    for key in ("runtime_claim", "same_tickplan_claim", "same_observables_claim", "same_state_hash_claim", "declarative_runtime_claim", "docs_ssot_change"):
        if contract.get(key) is not False:
            return fail("E_REP_PAIR_CONTRACT_OVERCLAIM", f"{key}={contract.get(key)!r}")
    if contract.get("equivalence_class") != "teaching_pair":
        return fail("E_REP_PAIR_CONTRACT_CLASS", repr(contract.get("equivalence_class")))
    if contract.get("state_hash_integration") != "manifest_field_only_pending_tonni_confirmation":
        return fail("E_REP_PAIR_HASH_BOUNDARY", repr(contract.get("state_hash_integration")))

    pair = json.loads(read(PAIR))
    expected_false = ["same_tickplan_claim", "same_observables_claim", "same_state_hash_claim"]
    if pair.get("schema") != "ddn.seamgrim.representation_pair.v1" or pair.get("equivalence_class") != "teaching_pair":
        return fail("E_REP_PAIR_SCHEMA", repr(pair))
    if any(pair.get(key) is not False for key in expected_false):
        return fail("E_REP_PAIR_OVERCLAIM", repr({key: pair.get(key) for key in expected_false}))
    if pair.get("equivalence_status") != "not_asserted" or pair.get("right", {}).get("runtime_execution") != "not_landed":
        return fail("E_REP_PAIR_RUNTIME_BOUNDARY", repr(pair.get("right")))
    if pair.get("right", {}).get("solveplan_path") != SOLVEPLAN.relative_to(ROOT).as_posix():
        return fail("E_REP_PAIR_SOLVEPLAN_INPUT", repr(pair.get("right")))
    review = pair.get("review_boundary", {})
    if review != {
        "human_can_compare_meaning": True,
        "declarative_runtime_can_execute_world": False,
        "observable_equivalence_verified": False,
        "automatic_promotion_forbidden": True,
    }:
        return fail("E_REP_PAIR_REVIEW_BOUNDARY", repr(review))
    return 0


def run_teaching_source(cli: Path, source: Path, project: Path, *args: str) -> subprocess.CompletedProcess[str]:
    copyfile(source, project / source.name)
    return run(
        [str(cli), "run-closed-project-default", source.name, "--trace-tier", "T-PATCH", *args],
        cwd=project, timeout=180,
    )


def check_solveplan(cli: Path, project: Path) -> int:
    expected_bytes = SOLVEPLAN.read_bytes().replace(b"\r\n", b"\n")
    generated: list[bytes] = []
    for index in range(2):
        out = project / f"solveplan_{index}.detjson"
        proc = run_teaching_source(cli, DECLARATIVE, project, "--solveplan-out", out.name)
        if proc.returncode != 0 or not out.exists():
            return fail("E_REP_PAIR_SOLVEPLAN_RUN", proc.stdout.strip())
        generated.append(out.read_bytes())
    if generated[0] != generated[1] or generated[0] != expected_bytes:
        return fail("E_REP_PAIR_SOLVEPLAN_BYTES", "generated SolvePlan differs from the tracked LF golden")

    artifact = json.loads(expected_bytes.decode("utf-8"))
    pair = json.loads(read(PAIR))
    summary = pair.get("solveplan_summary", {})
    if artifact.get("schema") != summary.get("schema") or artifact.get("stage") != summary.get("stage") or artifact.get("method") != summary.get("method"):
        return fail("E_REP_PAIR_SOLVEPLAN_SUMMARY", repr(summary))
    if len(artifact.get("relations", [])) != summary.get("relation_count") or len(artifact.get("lowering", {}).get("state_slots", [])) != summary.get("state_slot_count"):
        return fail("E_REP_PAIR_SOLVEPLAN_COUNTS", repr(summary))
    if artifact.get("diagnostics") != [] or summary.get("diagnostic_count") != 0:
        return fail("E_REP_PAIR_SOLVEPLAN_DIAGNOSTICS", repr(artifact.get("diagnostics")))
    return 0


def check_explicit_runtime(cli: Path, project: Path) -> int:
    expected_card = json.loads(read(ROOT / "tests" / "pack" / "onmungchi_10_worlds_pilot_v1" / "cards" / "physics_projectile_v1.detjson"))
    expected_hash = expected_card.get("execution_evidence", {}).get("state_hash")
    hashes: list[str] = []
    for _ in range(2):
        proc = run_teaching_source(cli, EXPLICIT, project, "--madi", "240")
        if proc.returncode != 0:
            return fail("E_REP_PAIR_EXPLICIT_RUN", proc.stdout.strip())
        try:
            summary = json.loads(proc.stdout)
        except json.JSONDecodeError:
            return fail("E_REP_PAIR_EXPLICIT_SUMMARY", proc.stdout.strip())
        state_hash = summary.get("state_hash")
        if summary.get("ticks_run") != 240 or not isinstance(state_hash, str) or not state_hash.startswith("blake3:"):
            return fail("E_REP_PAIR_EXPLICIT_SUMMARY", repr((summary.get("ticks_run"), state_hash)))
        hashes.append(state_hash)
    if len(set(hashes)) != 1 or hashes[0] != expected_hash:
        return fail("E_REP_PAIR_EXPLICIT_DETERMINISM", f"{hashes} != {expected_hash}")
    return 0


def run_gate(cmd: list[str], code: str, timeout: int) -> int:
    proc = run(cmd, timeout=timeout)
    return fail(code, proc.stdout.strip()) if proc.returncode != 0 else 0


def main() -> int:
    rc = check_contract_and_pair()
    if rc:
        return rc
    cli = ensure_common_cli_bin(ROOT)
    with tempfile.TemporaryDirectory(prefix="ddn_projectile_pair_") as tmp:
        project = Path(tmp)
        prepare_recording_project(ROOT, project, "projectile-teaching", trace_tier="T-PATCH")
        for check in (check_solveplan, check_explicit_runtime):
            rc = check(cli, project)
            if rc:
                return rc
    gates = [
        (["node", "tests/seamgrim_projectile_representation_pair_runner.mjs"], "E_REP_PAIR_BROWSER", 150),
        (["python", "tests/run_pack_golden.py", "seamgrim_projectile_representation_pair_v1", "sim_ode_vector_v1"], "E_REP_PAIR_GOLDEN", 300),
        (["python", "tests/run_declarative_closure_g3_s2_check.py"], "E_REP_PAIR_G3", 600),
    ]
    for cmd, code, timeout in gates:
        rc = run_gate(cmd, code, timeout)
        if rc:
            return rc
    docs = run(["git", "status", "--short", "--", "docs/ssot"], timeout=60)
    if docs.returncode != 0 or docs.stdout.strip():
        return fail("E_REP_PAIR_SSOT_DIRTY", docs.stdout.strip())
    print("[seamgrim-projectile-representation-pair-v1] OK comparison-behavior-closed declarative-runtime-open")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
