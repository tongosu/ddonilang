#!/usr/bin/env python
from __future__ import annotations

import subprocess
from pathlib import Path

from _run_pack_golden_impl import build_common_cli_lib_test_cmd


ROOT = Path(__file__).resolve().parents[1]
TEST_PREFIX = "work_cost::tests::every_"
CHECKS = (
    "work_cost::tests::every_static_runtime_dispatch_arm_has_a_work_cost_rule",
    "work_cost::tests::every_stdlib_overload_row_has_an_exact_cost_ledger_entry",
)


def main() -> int:
    result = subprocess.run(
        build_common_cli_lib_test_cmd(ROOT, TEST_PREFIX),
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if result.returncode:
        print(result.stdout)
        print(result.stderr)
        return result.returncode

    passed = set(result.stdout.splitlines())
    missing = [name for name in CHECKS if f"test {name} ... ok" not in passed]
    if missing:
        print("builtin sync check failed: missing test results")
        for name in missing:
            print(f" - {name}")
        return 1

    print(f"builtin sync check ok: shared registry checks={len(CHECKS)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
