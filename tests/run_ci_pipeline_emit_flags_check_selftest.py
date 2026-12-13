#!/usr/bin/env python
from run_ci_pipeline_emit_flags_check import WORKFLOW, check_workflow


def main() -> None:
    text = WORKFLOW.read_text(encoding="utf-8")
    assert check_workflow(text) == []
    changed = text.replace("--locked", "", 1)
    assert check_workflow(changed) == ["Build public ddonilang: missing --locked"]
    changed = text.replace("      - name: Public Language SPEC seal",
                           "      - name: Incorrect seal step")
    assert check_workflow(changed) == ["Public Language SPEC seal: expected one step, found 0"]
    print("[ci-pipeline-emit-flags-check-selftest] ok")


if __name__ == "__main__":
    main()
