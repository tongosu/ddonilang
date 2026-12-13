#!/usr/bin/env python
from __future__ import annotations

from pathlib import Path


REQUIRED_TOKEN_MAP = {
    "tools/common-cli/tool/src/management_cli.rs": [
        "Local(crate::gaji_local_deploy::GajiLocalCommands)",
    ],
    "tools/common-cli/tool/src/gaji_local_deploy.rs": [
        "Self::Install {",
        "Self::Update {",
        "Self::Vendor {",
        '#[arg(long = "verify-registry")]',
        '#[arg(long = "strict-registry")]',
        '#[arg(long = "registry-audit-log")]',
        '#[arg(long = "verify-registry-audit")]',
        '#[arg(long = "registry-audit-verify-out")]',
        '#[arg(long = "frozen-lockfile")]',
        '"--verify-registry requires --registry-index"',
        '"--strict-registry requires --registry-index"',
        '"--verify-registry-audit requires --registry-audit-log"',
        '.get("registry_audit")',
        '"frozen-lockfile requires registry_snapshot(snapshot_id/index_root_hash)"',
        '"registry_snapshot.snapshot_id is missing"',
    ],
    "tools/common-cli/tool/src/gaji_registry.rs": [
        "pub const VERIFY_DUPLICATE_RESOLUTION_POLICY",
        '"ddn.registry.verify_report.v1"',
        '"ddn.registry.audit_verify_report.v1"',
        '"ddn.registry.verify_report_source_provenance.v1"',
        '"ddn.registry.audit_verify_report_source_provenance.v1"',
        '"source_hash"',
        '"source_provenance"',
        '"frozen-lockfile requires ddn.lock registry_snapshot(snapshot_id/index_root_hash)"',
    ],
}


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    missing: list[str] = []

    for rel_path, tokens in REQUIRED_TOKEN_MAP.items():
        target = root / rel_path
        if not target.exists():
            print(f"missing target: {target}")
            return 1
        text = target.read_text(encoding="utf-8")
        for token in tokens:
            if token not in text:
                missing.append(f"{rel_path}::{token}")

    if missing:
        print("gaji registry strict/audit check failed:")
        for token in missing[:16]:
            print(f" - missing token: {token}")
        return 1

    print("gaji registry strict/audit check ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
