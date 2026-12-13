#!/usr/bin/env python
from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _run_pack_golden_impl import build_public_cli_cmd


ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "tests" / "pack" / "lang_flow_hook_interaction_v1"
PROFILE = "v1-core-v25"
NORMAL_CASES = {
    1: {"원천": 2, "중간": 4, "최종": 5},
    2: {"원천": 3, "중간": 6, "최종": 7},
}
REJECTIONS = {
    "duplicate.ddn": "E_DERIVED_DUPLICATE",
    "cycle.ddn": "E_DERIVED_CYCLE",
    "scope.ddn": "E_DERIVED_SCOPE",
    "condition.ddn": "E_V25_IF_SURFACE",
}


def run_case(source: Path, ticks: int, summary: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        build_public_cli_cmd(ROOT, [
            "실행", str(source), "--글판", PROFILE,
            "--마디수", str(ticks), "--요약파일", str(summary),
        ]),
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=240,
    )


def read_diagnostic(result: subprocess.CompletedProcess[str]) -> dict:
    # The default Cargo entry can emit build warnings ahead of the CLI JSON.
    for stream in (result.stderr, result.stdout):
        lines = stream.splitlines()
        for index, line in enumerate(lines):
            if not line.startswith("{"):
                continue
            try:
                payload = json.loads("\n".join(lines[index:]))
            except json.JSONDecodeError:
                continue
            if isinstance(payload, dict):
                return payload
    raise ValueError(f"공용 CLI 진단 JSON 없음: {(result.stderr or result.stdout).strip()}")


def verify_pack(pack: Path) -> None:
    cases = pack / "cases_v25"
    with tempfile.TemporaryDirectory(prefix="derived_v25_") as tmp:
        scratch = Path(tmp)
        for ticks, expected in NORMAL_CASES.items():
            summary = scratch / f"settled-{ticks}.detjson"
            result = run_case(cases / "topology.ddn", ticks, summary)
            if result.returncode != 0:
                raise ValueError(f"topology.ddn/{ticks}: {(result.stderr or result.stdout).strip()}")
            payload = json.loads(summary.read_text(encoding="utf-8"))
            if payload.get("source_profile_identity") != PROFILE or payload.get("ticks_run") != ticks:
                raise ValueError(f"topology.ddn/{ticks}: 실행 문맥이 다릅니다")
            values = payload["resources"]["value_json"]
            actual = {name: values[name] for name in expected}
            if actual != expected:
                raise ValueError(f"topology.ddn/{ticks}: {actual!r} != {expected!r}")

        for filename, expected in REJECTIONS.items():
            summary = scratch / f"{Path(filename).stem}-rejected.detjson"
            result = run_case(cases / filename, 1, summary)
            if result.returncode != 1 or summary.exists():
                raise ValueError(
                    f"{filename}: 거부 종료값·결과 경계가 다릅니다. "
                    f"종료={result.returncode}, 결과={summary.exists()}"
                )
            diagnostic = read_diagnostic(result)
            rows = diagnostic.get("diagnostics", [diagnostic])
            if not any(
                row.get("code") == expected
                or row.get("message", "").startswith((f"{expected}:", f"파싱 실패: {expected}:"))
                for row in rows
            ):
                raise ValueError(f"{filename}: {expected} 진단 없음. 관측={rows!r}")


def main() -> int:
    parser = argparse.ArgumentParser(description="공용 V25 지속 파생 그래프 검사")
    parser.add_argument("--pack", type=Path, default=PACK)
    args = parser.parse_args()
    try:
        verify_pack(args.pack.resolve())
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
        print(f"[lang-flow-hook-pack-check] {error}", file=sys.stderr)
        return 1
    print(f"[lang-flow-hook-pack-check] V25 정상 {len(NORMAL_CASES)}·거부 {len(REJECTIONS)} 통과")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
