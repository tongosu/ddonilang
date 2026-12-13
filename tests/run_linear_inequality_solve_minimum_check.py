#!/usr/bin/env python3
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _run_pack_golden_impl import build_public_cli_cmd


ROOT = Path(__file__).resolve().parents[1]


def fail(message: str) -> None:
    print(f"linear_inequality_solve_minimum_check: FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError:
        fail(f"missing required file: {path.relative_to(ROOT)}")


def require(path: str) -> Path:
    candidate = ROOT / path
    if not candidate.exists():
        fail(f"missing required path: {path}")
    return candidate


def require_contains(path: str, tokens: list[str]) -> None:
    text = read_text(ROOT / path)
    for token in tokens:
        if token not in text:
            fail(f"{path} missing token: {token}")


def require_docs_ssot_clean() -> None:
    result = subprocess.run(
        ["git", "--no-optional-locks", "status", "--short", "--", "docs/ssot"],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        fail(f"git status docs/ssot failed: {result.stderr.strip()}")
    if result.stdout.strip():
        fail(f"docs/ssot changed:\n{result.stdout}")


def run_pack() -> None:
    result = subprocess.run(
        [sys.executable, "tests/run_pack_golden.py", "linear_inequality_solve_minimum_v1"],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        fail(
            "run_pack_golden linear_inequality_solve_minimum_v1 failed\n"
            + result.stdout
            + result.stderr
        )


def run_unsupported_case() -> None:
    result = subprocess.run(
        build_public_cli_cmd(ROOT, [
            "run",
            "tests/pack/linear_inequality_solve_minimum_v1/input_unsupported.ddn",
            "--source-profile",
            "v1-core-v25",
        ]),
        cwd=ROOT,
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
        check=False,
    )
    if result.returncode != 1 or result.stdout:
        fail("nonlinear case must fail without publishing output")
    diagnostic = json.loads(result.stderr)
    if (diagnostic.get("code") != "E_RUNTIME_EXECUTION"
            or not diagnostic.get("message", "").startswith("E_LINEAR_INEQUALITY_NONLINEAR:")):
        fail("unsupported case did not emit E_LINEAR_INEQUALITY_NONLINEAR")


def main() -> None:
    pack = require("tests/pack/linear_inequality_solve_minimum_v1")
    require("tests/pack/constraint_solve_rebase_v1/golden.jsonl")
    require("tests/pack/polynomial_solve_minimum_v1/golden.jsonl")
    require_contains("tools/common-cli/lang/src/stdlib.rs", ["선형부등식.풀기", "linear_inequality_solve_minimum_v1"])
    require_contains("tools/common-cli/tool/src/ddn_runtime/builtin_calls.rs", ["builtin::선형부등식_풀기", "eval_linear_inequality_solve"])

    contract = json.loads(read_text(pack / "contract.detjson"))
    if contract.get("surface") != "선형부등식.풀기":
        fail("contract surface must be 선형부등식.풀기")
    if contract.get("scope") != "one_variable_linear_interval":
        fail("contract scope must be one_variable_linear_interval")
    if contract.get("overloads_bangjeongsikpulgi") is not False:
        fail("contract must not overload 방정식풀기")
    if contract.get("solver_internal_inequality_claim") is not False:
        fail("contract must not claim solver-internal inequality support")
    if any(contract.get(key) is not False for key in ("linear_programming_claim", "constraint_satisfaction_claim")):
        fail("contract must preserve the one-variable scope")
    if contract.get("target") != "ddonilang run --source-profile v1-core-v25":
        fail("contract target must be the public V25 CLI")
    if contract.get("next_recommended_item") != "STUDIO_NUMERIC_CURRICULUM_TRACK_V1":
        fail("next recommended item must be STUDIO_NUMERIC_CURRICULUM_TRACK_V1")

    golden_lines = [
        json.loads(line)
        for line in read_text(pack / "golden.jsonl").splitlines()
        if line.strip()
    ]
    if len(golden_lines) != 3:
        fail("golden must contain three supported cases")
    for case in golden_lines:
        cmd = case.get("cmd", [])
        if (case.get("cli_binary") != "public" or len(cmd) != 4 or cmd[0] != "run"
                or Path(cmd[1]).parent != pack.relative_to(ROOT)
                or cmd[2:] != ["--source-profile", "v1-core-v25"]):
            fail(f"golden must use the public V25 CLI: {case.get('id')}")
    expected_stdout = [
        ["(__종류: linear_inequality_solution, 변수: x, 상태: 구간, 상한: 4, 상한포함: 참, 제약개수: 2, 하한: 3, 하한포함: 참)", "3", "참", "4", "참"],
        ["(__종류: linear_inequality_solution, 변수: x, 상태: 공집합, 제약개수: 2)"],
        ["(__종류: linear_inequality_solution, 변수: x, 상태: 구간, 제약개수: 1, 하한: -3, 하한포함: 참)", "-3", "참"],
    ]
    stdout = [case.get("stdout") for case in golden_lines]
    if stdout != expected_stdout:
        fail(f"unexpected golden stdout: {stdout!r}")

    run_pack()
    run_unsupported_case()
    require_docs_ssot_clean()
    print("linear_inequality_solve_minimum_check: ok")


if __name__ == "__main__":
    main()
