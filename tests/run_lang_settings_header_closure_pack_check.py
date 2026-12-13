#!/usr/bin/env python
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "tests" / "pack" / "lang_settings_header_closure_v1"


def fail(detail: str) -> int:
    print(f"check=lang_settings_header_closure_pack detail={detail}")
    return 1


def run_cmd(cmd: list[str]) -> tuple[int, str]:
    proc = subprocess.run(
        cmd,
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=600,
    )
    detail = proc.stderr.strip() or proc.stdout.strip() or f"returncode={proc.returncode}"
    return proc.returncode, detail


def main() -> int:
    required = [
        PACK / "README.md",
        PACK / "contract.detjson",
        PACK / "input.ddn",
        PACK / "legacy_boim.ddn",
        PACK / "observation.ddn",
        PACK / "golden.jsonl",
    ]
    missing = [str(path.relative_to(ROOT)) for path in required if not path.exists()]
    if missing:
        return fail("missing:" + ",".join(missing))
    contract = json.loads((PACK / "contract.detjson").read_text(encoding="utf-8"))
    if contract.get("schema") != "ddn.lang_settings_header_closure.pack.contract.v1":
        return fail("schema")
    cases = contract.get("cases")
    if cases != [
        "c01_settings_header_stripped",
        "c02_legacy_boim_forbidden",
        "c03_observation_surface_accepted",
    ]:
        return fail("contract_cases")

    golden_rows = [
        json.loads(line)
        for line in (PACK / "golden.jsonl").read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    if [row.get("id") for row in golden_rows] != cases:
        return fail("golden_case_ids")
    for row in golden_rows:
        args = row.get("cmd", [])
        if (
            row.get("cli_binary") != "public"
            or args[:1] != ["canon"]
            or args[-2:] != ["--source-profile", "v1-core-v25"]
        ):
            return fail(f"golden_route:{row['id']}")
    if golden_rows[1].get("expected_error_code") != "E_BOIM_LEGACY_REMOVED":
        return fail("golden_c02_rejection")
    rc, detail = run_cmd([sys.executable, "tests/run_pack_golden.py", PACK.name])
    if rc != 0:
        return fail(detail)

    print("lang settings header closure pack check ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
