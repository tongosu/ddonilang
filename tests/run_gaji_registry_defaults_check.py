#!/usr/bin/env python
from __future__ import annotations

import re
from pathlib import Path


DECLARATIONS = "tools/common-cli/tool/src/gaji_local_deploy.rs"
COMMANDS = ("Install", "Update", "Vendor")
OPT_IN_FLAGS = ("strict-registry", "frozen-lockfile", "deny-yanked-locked")


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    target = root / DECLARATIONS
    if not target.is_file():
        print(f"missing target: {target}")
        return 1
    text = target.read_text(encoding="utf-8")
    missing = []
    for command in COMMANDS:
        declaration = re.search(rf"(?ms)^    {command} \{{\n(.*?)^    \}},", text)
        for flag in OPT_IN_FLAGS:
            # Clap derives an opt-in flag from a bare bool field.
            field = flag.replace("-", "_")
            pattern = rf'^\s*#\[arg\(long = "{flag}"\)\]\s*{field}: bool,\s*$'
            if declaration is None or not re.search(pattern, declaration[1], re.MULTILINE):
                missing.append(f"{DECLARATIONS}::{command} --{flag}")

    if missing:
        print("gaji registry defaults check failed:")
        for token in missing[:16]:
            print(f" - missing token: {token}")
        return 1

    print("gaji registry defaults check ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
