#!/usr/bin/env python
from __future__ import annotations

import subprocess
import sys
from pathlib import Path


README_PATH = Path("tests/compound_update_reject_contract/README.md")
PACK_README = Path("tests/pack/compound_update_basics/README.md")
PACK_TESTS_README = Path("tests/pack/compound_update_basics/tests/README.md")
SANITY_GATE = Path("tests/run_ci_sanity_gate.py")

README_SNIPPETS = ("`+<-`", "`-<-`", "`+=`", "`-=`", "`E_PARSE`", "`v1-core-v25`")
PACK_README_SNIPPETS = ("`input_plus_equal.ddn`", "`input_minus_equal.ddn`", "`E_PARSE`")
PACK_TESTS_README_SNIPPETS = ("ddonilang canon", "ddonilang run", "--source-profile v1-core-v25")

SANITY_SNIPPETS = (
    '"compound_update_reject_contract_selftest"',
    '[py, "tests/run_compound_update_reject_contract_selftest.py"]',
)


def fail(message: str) -> int:
    print(f"[compound-update-reject-contract-selftest] fail: {message}")
    return 1


def ensure_snippets(path: Path, snippets: tuple[str, ...]) -> None:
    text = path.read_text(encoding="utf-8")
    for snippet in snippets:
        if snippet not in text:
            raise ValueError(f"missing snippet in {path}: {snippet}")


def run_pack_golden() -> None:
    proc = subprocess.run(
        [sys.executable, "-S", "tests/run_pack_golden.py", "compound_update_basics"],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        cwd=Path.cwd(),
    )
    if proc.returncode != 0:
        raise ValueError(
            "compound_update_basics golden failed: "
            f"stdout={proc.stdout.strip()} stderr={proc.stderr.strip()}"
        )


def main() -> int:
    try:
        ensure_snippets(README_PATH, README_SNIPPETS)
        ensure_snippets(PACK_README, PACK_README_SNIPPETS)
        ensure_snippets(PACK_TESTS_README, PACK_TESTS_README_SNIPPETS)
        ensure_snippets(SANITY_GATE, SANITY_SNIPPETS)
        run_pack_golden()
    except ValueError as exc:
        return fail(str(exc))

    print("[compound-update-reject-contract-selftest] ok pack=compound_update_basics rows=6")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
