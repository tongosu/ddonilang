#!/usr/bin/env python3
"""Verify the public Language SPEC committed with this checkout."""
from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path


def read_hash_rows(text: str) -> dict[str, str]:
    rows: dict[str, str] = {}
    for name, digest in re.findall(
        r"(?m)^\| `([^`\n]+)` \| `([0-9a-f]{64})` \|[ \t]*$", text
    ):
        if name in rows:
            raise ValueError(f"duplicate hash entry: {name}")
        rows[name] = digest
    return rows


def verify_json_seal(spec: Path, directory: Path, version: str) -> tuple[str, int]:
    seal_name = f"SPEC_SEAL_{version}.json"
    inventory_name = f"SPEC_CONTENT_SHA256_{version}.json"
    manifest_name = f"SPEC_MANIFEST_{version}.md"

    def read(path: Path, parent: Path) -> bytes:
        if path.is_symlink() or not path.resolve().is_relative_to(parent.resolve()):
            raise ValueError(f"public sealed path leaves its directory: {path.name}")
        return path.read_bytes()

    seal = json.loads(read(directory / seal_name, directory))
    if not isinstance(seal, dict) or seal.get("version") != version:
        raise ValueError("public JSON seal version mismatch")
    base = seal.get("base_version")
    if not isinstance(base, str) or not re.fullmatch(r"v\d+\.\d+\.\d+", base) or base == version:
        raise ValueError("invalid previous version in public seal")
    previous = spec / base
    if previous.resolve().parent != spec.resolve():
        raise ValueError("previous version directory is outside the public SPEC")
    inventory_bytes = read(directory / inventory_name, directory)
    for key, data in {
        "current_sha256": read(spec / "CURRENT.md", spec),
        "manifest_sha256": read(directory / manifest_name, directory),
        "inventory_sha256": inventory_bytes,
        "base_seal_sha256": read(previous / f"SPEC_SEAL_{base}.json", previous),
    }.items():
        if seal.get(key) != hashlib.sha256(data).hexdigest():
            raise ValueError(f"public JSON seal digest mismatch: {key}")

    files = {seal_name, inventory_name}
    inventory = json.loads(inventory_bytes)
    if not isinstance(inventory, list):
        raise ValueError("public inventory must be a list")
    for entry in inventory:
        name = entry.get("path") if isinstance(entry, dict) else None
        if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z0-9가-힣_][A-Za-z0-9가-힣_.-]*", name) or name in files:
            raise ValueError("invalid or duplicate public inventory path")
        content = read(directory / name, directory)
        if entry.get("bytes") != len(content) or entry.get("sha256") != hashlib.sha256(content).hexdigest():
            raise ValueError(f"public inventory digest or size mismatch: {name}")
        files.add(name)
    actual_files = {path.relative_to(directory).as_posix() for path in directory.rglob("*") if path.is_file() or path.is_symlink()}
    if manifest_name not in files or actual_files != files:
        raise ValueError("public directory membership differs from the JSON seal")
    return version, len(inventory)


def verify_public_spec(spec: Path) -> tuple[str, int]:
    current = (spec / "CURRENT.md").read_text(encoding="utf-8")
    current_line = next((line for line in current.splitlines() if line.startswith("현재 공개 ")), "")
    versions = re.findall(r"\[`?(v\d+\.\d+\.\d+)`?\]\(\./\1/SPEC_MANIFEST_\1\.md\)", current_line or current)
    if len(versions) != 1:
        raise ValueError("CURRENT must link to exactly one versioned manifest")
    version = versions[0]
    directory = spec / version
    if directory.resolve().parent != spec.resolve():
        raise ValueError("version directory is outside the public SPEC")
    manifest_name = f"SPEC_MANIFEST_{version}.md"
    if (directory / f"SPEC_SEAL_{version}.json").exists():
        return verify_json_seal(spec, directory, version)
    seal_name = f"SPEC_SHA256_{version}.md"
    manifest = (directory / manifest_name).read_text(encoding="utf-8")
    seal = (directory / seal_name).read_text(encoding="utf-8")
    seal_rows = read_hash_rows(seal)
    _, heading, members = manifest.partition("\n## public files\n")
    if not heading:
        raise ValueError("manifest has no public files section")
    public_rows = read_hash_rows(members.split("\n## ", 1)[0])
    counts = re.findall(r"(?m)^- file_count: (\d+)[ \t]*$", seal)
    if counts != [str(len(seal_rows))] or not public_rows:
        raise ValueError("public seal file count mismatch")
    if set(seal_rows) != {manifest_name} | set(public_rows) or manifest_name in public_rows:
        raise ValueError("manifest and seal list different files")

    paths = {
        path.relative_to(directory).as_posix(): path
        for path in directory.rglob("*")
        if path.is_file()
    }
    if set(paths) != {seal_name} | set(seal_rows):
        raise ValueError("public directory membership differs from the seal")
    for name, expected in seal_rows.items():
        path = paths[name]
        if path.is_symlink() or not path.resolve().is_relative_to(directory.resolve()):
            raise ValueError(f"public sealed path leaves the version directory: {name}")
        if name in public_rows and public_rows[name] != expected:
            raise ValueError(f"manifest and seal disagree: {name}")
        if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"public file digest mismatch: {name}")

    tree = "\n".join(f"{name}\0{digest}" for name, digest in sorted(public_rows.items()))
    expected_tree = hashlib.sha256(tree.encode("utf-8")).hexdigest()
    if f"| public content tree sha256 | `{expected_tree}` |" not in manifest:
        raise ValueError("public content tree digest mismatch")
    return version, len(seal_rows)


def main() -> int:
    try:
        version, count = verify_public_spec(Path(__file__).resolve().parents[1] / "publish/spec")
    except (OSError, ValueError) as error:
        print(f"public Language SPEC seal failed: {error}", file=sys.stderr)
        return 1
    print(f"public Language SPEC seal verified: {version}, {count} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
