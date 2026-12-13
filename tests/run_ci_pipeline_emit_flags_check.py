#!/usr/bin/env python
"""Check the shared CLI flags in the active GitHub Actions workflow."""
from __future__ import annotations

import argparse
import json
import os
import re
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github/workflows/seamgrim-ci.yml"
PROGRESS_ENV_KEY = "DDN_CI_PIPELINE_EMIT_FLAGS_PROGRESS_JSON"
SECTION = "github_static"
MANIFEST = "--manifest-path tools/common-cli/Cargo.toml"
REQUIRED = {
    "Build public ddonilang": ("cargo build", "--locked", MANIFEST, "--bin ddonilang"),
    "Build shared management CLI": (
        "cargo build", "--locked", MANIFEST, "--features internal-tools,v2-shared-modules",
        "--bin ddonirang-tool",
    ),
    "Export shared CLI paths": ("DDN_PUBLIC_CLI_BIN=", "DDN_COMMON_CLI_BIN=", "$env:GITHUB_ENV"),
    "Test official CLI entry points": ("cargo test", "--locked", MANIFEST, "--test p0_official_cli"),
    "Deploy Artifacts Check": ("python tests/run_seamgrim_deploy_artifacts_check.py",),
    "Public Language SPEC seal": ("python tools/check_public_language_spec.py",),
    "Public first-run example": ("$env:DDN_PUBLIC_CLI_BIN 실행", "publish/examples/00_first_result.ddn"),
}


def check_workflow(text: str) -> list[str]:
    headings = list(re.finditer(r"(?m)^ {6}- name: (.+)$", text))
    errors = []
    for name, required in REQUIRED.items():
        matches = [i for i, heading in enumerate(headings) if heading[1] == name]
        if len(matches) != 1:
            errors.append(f"{name}: expected one step, found {len(matches)}")
            continue
        index = matches[0]
        end = headings[index + 1].start() if index + 1 < len(headings) else len(text)
        body = text[headings[index].end():end]
        executable = "\n".join(line for line in body.splitlines() if not line.lstrip().startswith("#"))
        for token in required:
            if token not in executable:
                errors.append(f"{name}: missing {token}")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--github-workflow", type=Path, default=WORKFLOW)
    args = parser.parse_args()
    started = time.perf_counter()
    try:
        errors = check_workflow(args.github_workflow.read_text(encoding="utf-8"))
    except (OSError, UnicodeError) as error:
        errors = [str(error)]
    progress = os.environ.get(PROGRESS_ENV_KEY, "").strip()
    if progress:
        output = Path(progress)
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps({
            "schema": "ddn.ci.pipeline_emit_flags_progress.v1",
            "status": "fail" if errors else "pass",
            "current_section": "-",
            "last_completed_section": SECTION,
            "sections_completed": 1,
            "total_elapsed_ms": round((time.perf_counter() - started) * 1000),
        }, indent=2) + "\n", encoding="utf-8")
    if errors:
        for error in errors:
            print(f"[ci-pipeline-emit-flags-check] {error}")
        return 1
    print(f"[ci-pipeline-emit-flags-check] ok github={args.github_workflow}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
