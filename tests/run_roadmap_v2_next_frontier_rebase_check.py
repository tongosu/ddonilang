#!/usr/bin/env python3
"""Validate ROADMAP_V2_NEXT_FRONTIER_REBASE_V1."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DOC = ROOT / "ROADMAP_V2_NEXT_FRONTIER_REBASE_V1.md"
REPORT = ROOT / "docs" / "status" / "roadmap_v2" / "NEXT_FRONTIER_REBASE_REPORT_20260608.md"
DEV_SUMMARY = ROOT / "docs" / "context" / "all" / "DEV_SUMMARY.md"
PROJECT_STATUS = ROOT / "docs" / "status" / "PROJECT_STATUS.md"
CHANGELOG = ROOT / "docs" / "status" / "CHANGELOG.md"
MATRIX = ROOT / "docs" / "context" / "roadmap" / "ROADMAP_V2_GANADA_MILESTONE_MATRIX_20260426.md"
PACK = ROOT / "tests" / "pack" / "roadmap_v2_next_frontier_rebase_v1"
CONTRACT = PACK / "contract.detjson"
NEXT_FRONTIER = PACK / "next_frontier.detjson"


def fail(message: str) -> None:
    print(f"[roadmap-v2-next-frontier-rebase] FAIL: {message}", file=sys.stderr)
    raise SystemExit(1)


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def read_json(path: Path) -> dict:
    try:
        payload = json.loads(read(path))
    except json.JSONDecodeError as exc:
        fail(f"{path.relative_to(ROOT)} invalid JSON: {exc}")
    if not isinstance(payload, dict):
        fail(f"{path.relative_to(ROOT)} must be a JSON object")
    return payload


def require_file(path: Path) -> None:
    if not path.is_file():
        fail(f"missing file: {path.relative_to(ROOT)}")


def require_tokens(path: Path, tokens: list[str]) -> None:
    text = read(path)
    missing = [token for token in tokens if token not in text]
    if missing:
        fail(f"{path.relative_to(ROOT)} missing {missing}")


def run(args: list[str], *, timeout: float | None = None) -> subprocess.CompletedProcess[str]:
    proc = subprocess.run(
        args,
        cwd=ROOT,
        text=True,
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=timeout,
    )
    if proc.returncode != 0:
        print(proc.stdout, end="")
        fail(f"command failed: {' '.join(args)}")
    return proc


def check_files() -> None:
    for path in [
        DOC,
        REPORT,
        DEV_SUMMARY,
        PROJECT_STATUS,
        CHANGELOG,
        MATRIX,
        PACK / "README.md",
        PACK / "input.ddn",
        PACK / "golden.jsonl",
        CONTRACT,
        NEXT_FRONTIER,
        ROOT / "ROADMAP_V2_NA2_UNIT_RANDOM_EVENT_REBASE_V1.md",
        ROOT / "ROADMAP_V2_NA2_EVENT_MINIMUM_CLOSURE_REBASE_V1.md",
        ROOT / "STD_EVENT_MINIMUM_CLOSURE_V1.md",
        ROOT / "STD_CORE_GRID_UNIT_CLOSURE_V1.md",
        ROOT / "STD_RANDOM_BAG_MINIMUM_V1.md",
        ROOT / "tests" / "pack" / "std_event_minimum_closure_v1" / "contract.detjson",
        ROOT / "tests" / "run_roadmap_v2_na2_unit_random_event_rebase_check.py",
        ROOT / "tests" / "run_roadmap_v2_na2_event_minimum_closure_rebase_check.py",
        ROOT / "tests" / "run_std_event_minimum_closure_check.py",
    ]:
        require_file(path)


def check_docs() -> None:
    shared = [
        "ROADMAP_V2_NEXT_FRONTIER_REBASE_V1",
        "ROADMAP_V2_NA2_MATRIX_STATUS_RECONCILIATION_V1",
        "ROADMAP_V2 next frontier rebase 4/4 = 100%",
        "ROADMAP_V2 행렬 닫힘-동작: 37/90 = 41%",
        "ROADMAP_V2 pack evidence 참고값: 58/90 = 64%",
        "Studio-local 초장기 계획: 9/18 = 50%",
        "닫힘-문서",
        "runtime_claim:false",
        "product_code_change:false",
        "product_ui_change:false",
        "matrix_closure_claim:false",
        "roadmap_matrix_increment:false",
        "broad_na2_implementation:false",
        "docs_ssot_change:false",
    ]
    for path in [DOC, REPORT, DEV_SUMMARY]:
        require_tokens(path, shared)
    require_tokens(PROJECT_STATUS, ["ROADMAP_V2_NEXT_FRONTIER_REBASE_V1", "37/90 = 41%", "58/90 = 64%", "9/18 = 50%"])
    require_tokens(CHANGELOG, ["ROADMAP_V2 next frontier rebase", "ROADMAP_V2_NA2_MATRIX_STATUS_RECONCILIATION_V1"])


def check_payloads() -> None:
    contract = read_json(CONTRACT)
    expected_contract = {
        "schema": "ddn.pack.contract.v1",
        "pack": "roadmap_v2_next_frontier_rebase_v1",
        "kind": "roadmap_v2_next_frontier_rebase",
        "runtime_claim": False,
        "product_code_change": False,
        "product_ui_change": False,
        "closed_by": "ROADMAP_V2_NEXT_FRONTIER_REBASE_V1",
        "matrix_closure_claim": False,
        "matrix_closure_tier": "닫힘-문서",
        "roadmap_matrix_increment": False,
        "current_stage": "ROADMAP_V2 next frontier rebase",
        "current_stage_closed": 4,
        "current_stage_total": 4,
        "current_stage_percent": 100,
        "roadmap_v2_matrix_behavior_closed": 37,
        "roadmap_v2_matrix_behavior_total": 90,
        "roadmap_v2_matrix_behavior_percent": 41,
        "roadmap_v2_pack_evidence_reference_closed": 58,
        "roadmap_v2_pack_evidence_reference_total": 90,
        "roadmap_v2_pack_evidence_reference_percent": 64,
        "studio_local_super_long_closed": 9,
        "studio_local_super_long_total": 18,
        "studio_local_super_long_percent": 50,
        "selected_next_work": "ROADMAP_V2_NA2_MATRIX_STATUS_RECONCILIATION_V1",
        "selected_coordinate": "나-2",
        "rejected_broad_work": "ROADMAP_V2_NA2_UNIT_RANDOM_EVENT_IMPLEMENTATION_V1",
        "requires_docs_ssot_clean": True,
    }
    for key, expected in expected_contract.items():
        if contract.get(key) != expected:
            fail(f"contract {key}={contract.get(key)!r}, expected {expected!r}")

    frontier = read_json(NEXT_FRONTIER)
    if frontier.get("schema") != "ddn.roadmap_v2.next_frontier_rebase.v1":
        fail("next_frontier schema mismatch")
    if frontier.get("selected_next_work") != "ROADMAP_V2_NA2_MATRIX_STATUS_RECONCILIATION_V1":
        fail("next_frontier selected_next_work mismatch")
    if frontier.get("selected_coordinate") != "나-2":
        fail("next_frontier selected_coordinate mismatch")
    claims = frontier.get("claims")
    if not isinstance(claims, dict):
        fail("next_frontier claims must be object")
    for key in [
        "runtime_claim",
        "product_code_change",
        "product_ui_change",
        "matrix_closure_claim",
        "roadmap_matrix_increment",
        "broad_na2_implementation",
        "docs_ssot_change",
    ]:
        if claims.get(key) is not False:
            fail(f"next_frontier claim {key}={claims.get(key)!r}")
    progress = frontier.get("progress")
    if not isinstance(progress, dict):
        fail("next_frontier progress must be object")
    for key in [
        "current_stage_closed",
        "current_stage_total",
        "current_stage_percent",
        "roadmap_v2_matrix_behavior_closed",
        "roadmap_v2_matrix_behavior_total",
        "roadmap_v2_matrix_behavior_percent",
        "roadmap_v2_pack_evidence_reference_closed",
        "roadmap_v2_pack_evidence_reference_total",
        "roadmap_v2_pack_evidence_reference_percent",
        "studio_local_super_long_closed",
        "studio_local_super_long_total",
        "studio_local_super_long_percent",
    ]:
        if progress.get(key) != expected_contract[key]:
            fail(f"next_frontier progress {key}={progress.get(key)!r}")


def check_matrix_transition() -> None:
    text = read(MATRIX)
    for line in text.splitlines():
        if "| 2마루 닫힘마루 | std_unit/random/event 닫힘 |" in line:
            if "닫힘-동작" in line:
                require_file(ROOT / "ROADMAP_V2_NA2_MATRIX_STATUS_RECONCILIATION_V1.md")
                require_file(ROOT / "tests" / "run_roadmap_v2_na2_matrix_status_reconciliation_check.py")
                require_file(
                    ROOT / "tests"
                    / "pack"
                    / "roadmap_v2_na2_matrix_status_reconciliation_v1"
                    / "reconciliation.detjson"
                )
            return
    fail("missing 나-2 matrix row")


def check_forbidden_claims() -> None:
    forbidden = [
        "18/18 = 100%",
        "90/90 = 100%",
        "ROADMAP_V2 행렬 닫힘-동작: 38/90",
        '"roadmap_v2_matrix_behavior_closed": 38',
        '"roadmap_matrix_increment": true',
        '"matrix_closure_claim": true',
        '"product_ui_change": true',
        '"product_code_change": true',
        '"runtime_claim": true',
        '"broad_na2_implementation": true',
    ]
    for path in [DOC, REPORT, PACK / "README.md", CONTRACT, NEXT_FRONTIER]:
        text = read(path)
        present = [token for token in forbidden if token in text]
        if present:
            fail(f"{path.relative_to(ROOT)} contains forbidden claim: {present}")
    if "selected_next_work\": \"ROADMAP_V2_NA2_UNIT_RANDOM_EVENT_IMPLEMENTATION_V1\"" in read(NEXT_FRONTIER):
        fail("broad NA2 implementation must not be selected")


def check_gates() -> None:
    run([sys.executable, "tests/run_pack_golden.py", "roadmap_v2_next_frontier_rebase_v1"], timeout=120)
    run([sys.executable, "tests/run_roadmap_v2_na2_unit_random_event_rebase_check.py"], timeout=240)
    run([sys.executable, "tests/run_roadmap_v2_na2_event_minimum_closure_rebase_check.py"], timeout=240)
    run([sys.executable, "tests/run_std_event_minimum_closure_check.py"], timeout=240)
    proc = run(["git", "status", "--short", "--", "docs/ssot"], timeout=60)
    status_lines = [line for line in proc.stdout.splitlines() if line.strip() and not line.startswith("warning:")]
    if status_lines:
        fail(f"docs/ssot changed:\n{proc.stdout}")


def main() -> None:
    check_files()
    check_docs()
    check_payloads()
    check_matrix_transition()
    check_forbidden_claims()
    check_gates()
    print("[roadmap-v2-next-frontier-rebase] OK")


if __name__ == "__main__":
    main()
