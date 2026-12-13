#!/usr/bin/env python
from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from _pack_golden_paths import pack_golden_scratch_root
from _run_pack_golden_impl import build_public_cli_cmd


ROOT = Path(__file__).resolve().parents[1]
PROFILE = "v1-core-v25"
EXPECTED = "E_V1_BLOCK_EDITOR_PLAN_UNSUPPORTED: 블록 편집 계획은 V1에서는 지원 안 함"
SOURCE = """
채비 {
  x:수 <- 1.
}.

고르기:
  x < 10 인 경우 {
    x 보여주기.
  }
  모든 경우 다룸.
"""


def native_diagnostic(input_path: Path) -> str:
    result = subprocess.run(
        build_public_cli_cmd(
            ROOT,
            ["canon", str(input_path), "--source-profile", PROFILE, "--emit", "block-editor-plan-json"],
        ),
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=180,
    )
    if result.returncode != 2 or result.stdout.strip():
        raise ValueError(f"official CLI published a plan or returned the wrong exit: {result.returncode}")
    return result.stderr.strip()


def wasm_diagnostic(input_path: Path) -> str:
    wasm_dir = Path(os.environ.get("DDN_WASM_DIR") or ROOT / "solutions/seamgrim_ui_mvp/ui/wasm").resolve()
    script = """
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const [wasmDir, input] = process.argv.slice(1);
const binding = await import(pathToFileURL(join(wasmDir, "ddonirang_tool.js")).href);
const bytes = await readFile(join(wasmDir, "ddonirang_tool_bg.wasm"));
await binding.default({ module_or_path: bytes });
const source = await readFile(input, "utf8");
try {
  binding.wasm_canon_block_editor_plan(source);
} catch (error) {
  console.log(JSON.stringify(String(error?.message ?? error)));
}
"""
    result = subprocess.run(
        ["node", "--input-type=module", "-e", script, str(wasm_dir), str(input_path)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=120,
    )
    if result.returncode or not result.stdout.strip():
        raise ValueError(f"WASM did not reject the plan: {result.stderr.strip()}")
    return json.loads(result.stdout)


def main() -> int:
    try:
        with TemporaryDirectory(prefix="block-editor-v1-", dir=pack_golden_scratch_root()) as directory:
            source = Path(directory) / "input.ddn"
            source.write_bytes(SOURCE.encode("utf-8"))
            native = native_diagnostic(source)
            wasm = wasm_diagnostic(source)
        if native != EXPECTED or wasm != EXPECTED:
            raise ValueError(f"diagnostic mismatch: Native={native!r} WASM={wasm!r}")
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"[block-editor-v1-boundary] fail: {error}")
        return 1
    print(f"[block-editor-v1-boundary] ok Native/WASM {EXPECTED}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
