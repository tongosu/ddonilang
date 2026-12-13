#!/usr/bin/env python3
import argparse
import os
import subprocess
from pathlib import Path

def collect_ddn_files(root: Path):
    targets = [
        root / "docs" / "guides" / "examples",
        root / "docs" / "EXAMPLES",
    ]
    out = []
    for base in targets:
        if not base.exists():
            continue
        for path in base.rglob("*.ddn"):
            out.append(path)
    return sorted(out)

def run_check(ddonilang: str, path: Path, profile: str, source: str):
    cmd = [ddonilang, "canon", str(path), "--글판", profile]
    proc = subprocess.run(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode == 0 and source.rstrip() != proc.stdout.rstrip():
        return 1, "", "E_CANON_CHECK_MISMATCH 정본 불일치"
    return proc.returncode, "", proc.stderr

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=".", help="repo root")
    ap.add_argument("--ddonilang", default=os.environ.get("DDN_PUBLIC_CLI_BIN") or "ddonilang",
                    help="공용 ddonilang 실행물 경로")
    ap.add_argument("--source-profile", default="v1-core-v25", help="검사할 원문 글판")
    args = ap.parse_args()

    root = Path(args.root).resolve()
    files = collect_ddn_files(root)
    if not files:
        print("E_CANON_CHECK 대상 파일이 없습니다.")
        return 2

    failures = []
    skipped = []
    for path in files:
        text = path.read_text(encoding="utf-8", errors="replace")
        if "CANON:SKIP" in text:
            skipped.append(path)
            continue
        try:
            code, out, err = run_check(args.ddonilang, path, args.source_profile, text)
        except OSError as error:
            print(f"E_COMMON_CLI_UNAVAILABLE: {error}")
            return 2
        if code != 0:
            failures.append((path, out, err))

    if failures:
        print("E_CANON_CHECK 실패: 정본 불일치 또는 파싱 오류")
        for path, out, err in failures:
            print(f"- {path}")
            if err.strip():
                print(err.rstrip())
            if out.strip():
                print(out.rstrip())
        return 1

    if skipped:
        print(f"canon_check_skipped={len(skipped)}")
        for path in skipped:
            print(f"- {path}")

    print(f"canon_check_ok={len(files) - len(skipped)}")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
