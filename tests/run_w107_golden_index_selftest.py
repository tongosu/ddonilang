#!/usr/bin/env python3
from __future__ import annotations

import json
import os
import re
import sys
from datetime import datetime, timezone
from pathlib import Path


SCRIPT_TAG = "w107-golden-index-selfcheck"
PROGRESS_ENV_KEY = "DDN_W107_GOLDEN_INDEX_SELFCHECK_PROGRESS_JSON"
CASE_DIR_RE = re.compile(r"W107_([CG]\d{2})_[a-z0-9_]+")
DIGEST_RE = re.compile(r"[0-9a-f]{64}")
SNAPSHOT_PATH = Path(__file__).resolve().parent / "pack" / "diag_contract_seulgi_hook" / "w107_index_snapshot.detjson"
CASE_CODE_RE = re.compile(r"^[CG]\d{2}$")
ALLOWED_COMMANDS = {"canon", "run"}
ALLOWED_CLASSIFICATIONS = {"canon_success", "run_success"}
EXPECTED_CODES = {"C01"} | {f"G{i:02d}" for i in range(1, 54)}
EXPECTED_INACTIVE_DIRS = {"W107_G28_contract_execute_age2_observed_typed_stale_blocked"}


def fail(detail: str) -> int:
    print(f"[{SCRIPT_TAG}] fail: {detail}")
    return 1


def write_progress_snapshot(
    path_text: str,
    *,
    status: str,
    current_probe: str,
    last_completed_probe: str,
    active_cases: int,
    inactive_cases: int,
    index_codes: int,
) -> None:
    if not str(path_text).strip():
        return
    out = Path(path_text)
    out.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "schema": "ddn.ci.w107_golden_index_selfcheck.progress.v1",
        "generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "status": status,
        "current_case": "-",
        "last_completed_case": "-",
        "current_probe": current_probe,
        "last_completed_probe": last_completed_probe,
        "active_cases": int(active_cases),
        "inactive_cases": int(inactive_cases),
        "index_codes": int(index_codes),
    }
    out.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def validate_success_expectation(*, case_dir: str, command: str, classification: str, spec: object) -> None:
    if not isinstance(spec, dict):
        raise ValueError(f"{case_dir}: spec root must be an object")
    expect = spec.get("expect")
    if not isinstance(expect, dict):
        raise ValueError(f"{case_dir}: expect must be an object")
    if expect.get("exit") != 0:
        raise ValueError(f"{case_dir}: success classification must have expect.exit=0")

    if classification == "canon_success":
        if command != "canon":
            raise ValueError(f"{case_dir}: canon_success requires command=canon")
        return

    if classification == "run_success":
        if command != "run":
            raise ValueError(f"{case_dir}: run_success requires command=run")
        if "state_hash" not in expect or str(expect.get("state_hash")).strip() == "ABSENT":
            raise ValueError(f"{case_dir}: run_success requires non-ABSENT expect.state_hash")
        if "trace_hash" not in expect or str(expect.get("trace_hash")).strip() == "ABSENT":
            raise ValueError(f"{case_dir}: run_success requires non-ABSENT expect.trace_hash")
        return

    raise ValueError(f"{case_dir}: unsupported classification={classification}")


def read_snapshot() -> dict:
    snapshot = json.loads(SNAPSHOT_PATH.read_text(encoding="utf-8"))
    if not isinstance(snapshot, dict) or snapshot.get("schema") != "ddn.ci.w107_index_snapshot.v1":
        raise ValueError("snapshot schema mismatch")
    if not DIGEST_RE.fullmatch(str(snapshot.get("source_index_sha256", ""))):
        raise ValueError("source index hash missing or malformed")
    if not re.fullmatch(r"[0-9a-f]{40}", str(snapshot.get("source_commit", ""))):
        raise ValueError("source commit missing or malformed")
    return snapshot


def read_inventory(snapshot: dict) -> tuple[dict[str, dict], set[str]]:
    rows = snapshot.get("fixture_inventory")
    if not isinstance(rows, list):
        raise ValueError("fixture_inventory must be a list")
    active = {}
    inactive = set()
    active_codes = set()
    for item in rows:
        if not isinstance(item, dict) or "spec" not in item:
            raise ValueError("invalid fixture inventory row")
        name = item.get("case_dir")
        match = CASE_DIR_RE.fullmatch(name) if isinstance(name, str) else None
        if not match or name in active or name in inactive:
            raise ValueError(f"invalid or duplicate inventory case: {name!r}")
        spec = item["spec"]
        if spec is None:
            inactive.add(name)
            continue
        code = match.group(1)
        if code in active_codes:
            raise ValueError(f"duplicate active code: {code}")
        if not isinstance(spec, dict) or not DIGEST_RE.fullmatch(str(item.get("spec_sha256", ""))):
            raise ValueError(f"invalid fixture expectations or hash: {name}")
        active[name] = spec
        active_codes.add(code)
    return active, inactive


def read_index(snapshot: dict, inactive: set[str]) -> list:
    info = snapshot.get("index_metadata")
    if not isinstance(info, dict) or info.get("schema") != "ddn.teul_cli.golden_index.v1" or info.get("walk") != 107:
        raise ValueError("original index metadata mismatch")
    declared = info.get("inactive_case_dirs")
    if declared != sorted(EXPECTED_INACTIVE_DIRS) or inactive != EXPECTED_INACTIVE_DIRS:
        raise ValueError("inactive cases mismatch")
    cases = snapshot.get("index_cases")
    if not isinstance(cases, list) or not cases:
        raise ValueError("index_cases must be a nonempty list")
    return cases


def validate_case(row: object, active: dict[str, dict], codes: set[str], names: set[str]) -> None:
    if not isinstance(row, dict):
        raise ValueError("index case must be an object")
    code, name = row.get("code"), row.get("case_dir")
    command, classification = row.get("command"), row.get("classification")
    if not isinstance(code, str) or not CASE_CODE_RE.fullmatch(code):
        raise ValueError(f"invalid case code: {code!r}")
    if not isinstance(name, str) or not name.startswith(f"W107_{code}_") or name not in active:
        raise ValueError(f"case name does not match its code or active fixture: {name!r}")
    if code in codes or name in names:
        raise ValueError(f"duplicate index case: {code} {name}")
    if not isinstance(command, str) or command not in ALLOWED_COMMANDS or active[name].get("command") != command:
        raise ValueError(f"command mismatch for {name}")
    if not isinstance(classification, str) or classification not in ALLOWED_CLASSIFICATIONS:
        raise ValueError(f"invalid classification for {name}")
    validate_success_expectation(case_dir=name, command=command, classification=classification, spec=active[name])
    codes.add(code)
    names.add(name)


def main() -> int:
    progress_path = (
        os.environ.get(PROGRESS_ENV_KEY, "").strip()
        or os.environ.get("DDN_W107_GOLDEN_INDEX_SELFTEST_PROGRESS_JSON", "").strip()
    )
    active, inactive, indexed_codes, indexed_names = {}, set(), set(), set()
    probe, last = "scan_case_root", "-"

    def progress(status: str) -> None:
        write_progress_snapshot(
            progress_path, status=status, current_probe=probe, last_completed_probe=last,
            active_cases=len(active), inactive_cases=len(inactive), index_codes=len(indexed_codes),
        )

    try:
        progress("running")
        snapshot = read_snapshot()
        active, inactive = read_inventory(snapshot)
        probe, last = "read_index_json", probe
        progress("running")
        probe, last = "validate_index_meta", probe
        cases = read_index(snapshot, inactive)
        probe, last = "validate_case_specs", probe
        progress("running")
        for row in cases:
            validate_case(row, active, indexed_codes, indexed_names)
        probe, last = "validate_index_coverage", probe
        progress("running")
        if indexed_codes != EXPECTED_CODES or indexed_names != set(active):
            raise ValueError("index coverage differs from the W107 fixture inventory")
    except (OSError, ValueError) as exc:
        progress("failed")
        return fail(str(exc))

    probe, last = "-", probe
    progress("completed")
    print(
        f"[{SCRIPT_TAG}] ok active_cases={len(active)} "
        f"inactive_cases={len(inactive)} index_codes={len(indexed_codes)}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
