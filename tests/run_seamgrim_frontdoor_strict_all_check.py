#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
PROFILE = "v1-core-v25"
COURSE = Path("docs/guides/또니랑_프로젝트형교재_R3")
LESSONS = (
    (Path("publish/examples/00_first_result.ddn"), ["첫 결과", "23", "15", "8"]),
    (COURSE / "초급01/첫계산/01A_첫계산.ddn", ["7"]),
    (COURSE / "초급02/반올림/초급02_반올림.또니", ["3"]),
    (COURSE / "초급03/한마디/게임_앞으로이동.또니", ["1", "2", "3"]),
    (COURSE / "초급04/조건갈라지기/수학_영의경계.또니", ["1", "음수가 아님"]),
)
PLAN_EMITS = (
    ("guseong-flat-json", "ddn.guseong_flatten_plan.v1"),
    ("maegim-control-json", "ddn.maegim_control_plan.v1"),
)
UNSUPPORTED_PLANS = (
    ("alrim-plan-json", "E_V1_ALRIM_PLAN_UNSUPPORTED"),
    ("block-editor-plan-json", "E_V1_BLOCK_EDITOR_PLAN_UNSUPPORTED"),
)
ACTIVE_SOURCES = (
    "tests/pack/edu_seamgrim_rep_*/lesson.ddn",
    "tests/pack/edu_seamgrim_rep_*/inputs/*.ddn",
    "solutions/seamgrim_ui_mvp/lessons/rep_*/lesson.ddn",
    "solutions/seamgrim_ui_mvp/lessons/rep_*/inputs/*.ddn",
)
LEGACY_SOURCE_PATTERNS = (
    (
        "legacy_header_active_line",
        re.compile(
            r"^\s*#\s*(이름|설명|말씨|사투리|그래프|필수보기|required_views|필수보개|"
            r"control|조종|조절|layout_preset|physics_backend|교과)\s*:", re.IGNORECASE,
        ),
    ),
    ("legacy_boim_active_line", re.compile(r"^\s*보임\s*\{")),
)
WASM_COMPARE = """
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const [directory, profile, ...paths] = process.argv.slice(1);
const binding = readFileSync(join(directory, 'ddonirang_tool.js'));
const module = await import('data:text/javascript;base64,' + binding.toString('base64'));
module.initSync({module: readFileSync(join(directory, 'ddonirang_tool_bg.wasm'))});
const rows = paths.map(path => {
    const source = readFileSync(path, 'utf8');
    return [module.wasm_canon_ddn_with_source_profile(source, profile),
            JSON.parse(module.wasm_canon_flat_json(source)),
            JSON.parse(module.wasm_canon_maegim_source_plan(source, path))];
});
const source = readFileSync(paths[0], 'utf8');
const rejected = ['wasm_canon_alrim_plan', 'wasm_canon_block_editor_plan'].map(name => {
    try { module[name](source); } catch (error) { return String(error); }
    return '';
});
console.log(JSON.stringify({rows, rejected}));
"""


def run(*args: str | Path, timeout: int = 180) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        args, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", timeout=timeout,
    )


def public_cli() -> Path:
    if configured := os.environ.get("DDN_PUBLIC_CLI_BIN"):
        return Path(configured).resolve(strict=True)
    built = run(
        "cargo", "build", "--locked", "--offline", "--manifest-path", "tools/common-cli/Cargo.toml",
        "-p", "ddonirang-tool", "--bin", "ddonilang", "--no-default-features",
        "--message-format=json-render-diagnostics", timeout=600,
    )
    if built.returncode:
        raise ValueError(built.stderr.strip())
    for line in built.stdout.splitlines():
        event = json.loads(line)
        if event.get("reason") == "compiler-artifact" and event.get("executable"):
            if event["target"]["name"] == "ddonilang":
                return Path(event["executable"])
    raise ValueError("Cargo did not report the public CLI executable")


def require_success(result: subprocess.CompletedProcess[str]) -> str:
    if result.returncode or "W_CANON_" in result.stderr or "W_CANON_" in result.stdout:
        raise ValueError(f"{result.args}: {(result.stderr or result.stdout).strip()}")
    return result.stdout


def require_rejection(result: subprocess.CompletedProcess[str], diagnostic: str) -> None:
    if result.returncode == 0 or diagnostic not in result.stdout + result.stderr:
        raise ValueError(f"{result.args}: expected {diagnostic}, got {result.stdout}{result.stderr}")


def check_source(exe: Path, source: Path) -> None:
    checked = json.loads(require_success(run(exe, "check", source, "--글판", PROFILE)))
    if checked["outcome"] != "ACCEPTED":
        raise ValueError(f"{source}: {checked['outcome']}")


def check_lessons(exe: Path) -> list[list]:
    native = []
    for lesson, expected_output in LESSONS:
        source = ROOT / lesson
        profile = [source, "--글판", PROFILE]
        check_source(exe, source)
        executed = json.loads(require_success(run(exe, "run", *profile, "--구조출력")))
        if executed["output_display"]["texts"] != expected_output:
            raise ValueError(f"{lesson}: unexpected execution output")
        canonical = require_success(run(exe, "canon", *profile)).rstrip("\n")
        if not canonical:
            raise ValueError(f"{lesson}: empty canonical source")
        plans = []
        for emit, schema in PLAN_EMITS:
            plan = json.loads(require_success(run(exe, "canon", *profile, "--emit", emit)))
            if plan.get("schema") != schema:
                raise ValueError(f"{lesson}: unexpected {emit} schema")
            plans.append(plan)
        native.append([canonical, *plans])
    return native


def check_rejections(exe: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="seamgrim-frontdoor-v25-") as directory:
        legacy_header = Path(directory) / "header.ddn"
        legacy_header.write_text("#이름: 금지\n7 보여주기.\n", encoding="utf-8")
        for verb in ("check", "run", "canon"):
            require_rejection(run(exe, verb, legacy_header, "--글판", PROFILE), "E_FRONTDOOR_LEGACY_HEADER_FORBIDDEN")
        legacy_view = Path(directory) / "view.ddn"
        legacy_view.write_text("보임 { 값: 7. }.\n", encoding="utf-8")
        require_rejection(run(exe, "check", legacy_view, "--글판", PROFILE), "E_BOIM_LEGACY_REMOVED")
    source = ROOT / LESSONS[0][0]
    for verb in ("check", "run", "canon"):
        require_rejection(run(exe, verb, source, "--글판", PROFILE, "--compat-matic-entry"), "E_CLI_OPTION_UNKNOWN")
    require_rejection(run(exe, "run", source, "--글판", PROFILE, "--unsafe-compat"), "E_CLI_OPTION_UNKNOWN")
    for emit, diagnostic in (*UNSUPPORTED_PLANS, ("exec-policy-map-json", "E_CLI_OPTION_VALUE_INVALID")):
        result = run(exe, "canon", source, "--글판", PROFILE, "--emit", emit)
        require_rejection(result, diagnostic)
        if result.stdout.strip():
            raise ValueError(f"{emit}: rejected plan was published")


def check_wasm(directory: Path, native: list[list]) -> None:
    raw = require_success(run("node", "--input-type=module", "-e", WASM_COMPARE, directory, PROFILE, *[
        ROOT / source for source, _ in LESSONS
    ]))
    result = json.loads(raw)
    if len(result["rows"]) != len(LESSONS):
        raise ValueError("WASM omitted a lesson")
    for (path, _), expected, actual in zip(LESSONS, native, result["rows"], strict=True):
        actual[0] = actual[0].rstrip("\n")
        if actual != expected:
            raise ValueError(f"{path}: canonical source or plan differs between the public CLI and WASM")
    for (_, expected), actual in zip(UNSUPPORTED_PLANS, result["rejected"], strict=True):
        if expected not in actual:
            raise ValueError(f"WASM expected {expected}, got {actual}")


def scan_active_sources() -> tuple[int, list[str]]:
    paths = sorted({path for pattern in ACTIVE_SOURCES for path in ROOT.glob(pattern) if path.is_file()})
    findings = []
    for path in paths:
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
            for code, pattern in LEGACY_SOURCE_PATTERNS:
                if pattern.search(line):
                    findings.append(f"{code}:{path.relative_to(ROOT).as_posix()}:{number}")
    return len(paths), findings


def main() -> int:
    parser = argparse.ArgumentParser(description="셈그림 현행 교재의 공용 V1 진입 검사")
    parser.add_argument("--skip-wasm-parity", action="store_true")
    args = parser.parse_args()
    try:
        exe = public_cli()
        native = check_lessons(exe)
        check_rejections(exe)
        require_success(run(sys.executable, "-B", "tests/run_seamgrim_wasm_direct_only_check.py"))
        if args.skip_wasm_parity:
            wasm_status = "skipped"
        elif not os.environ.get("DDN_WASM_DIR") and os.environ.get("DDN_ASSUME_WASM_CANON_PARITY_PASSED") == "1":
            wasm_status = "assumed-pass"
        else:
            check_wasm(Path(os.environ.get("DDN_WASM_DIR", "solutions/seamgrim_ui_mvp/ui/wasm")).resolve(), native)
            wasm_status = "pass"
        scanned, findings = scan_active_sources()
        if not scanned:
            raise ValueError("active_line_scan_empty")
        if findings:
            raise ValueError(f"{len(findings)} legacy surface occurrences\n" + "\n".join(findings[:10]))
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        print(f"check=frontdoor_strict_all detail={error}", file=sys.stderr)
        return 1
    print(
        f"[frontdoor-strict-all] lessons={len(LESSONS)} plans={len(LESSONS) * len(PLAN_EMITS)} "
        f"active_line_scan={scanned} wasm_parity={wasm_status}"
    )
    print("seamgrim frontdoor strict-all check ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
