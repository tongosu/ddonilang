#!/usr/bin/env python
from __future__ import annotations

import json
from pathlib import Path


README_PATH = Path("tests/bogae_alias_viewer_family/README.md")
ALIAS_FAMILY_README = Path("tests/bogae_alias_family/README.md")
WEB_VIEWER_README = Path("tests/pack/bogae_web_viewer_v1/README.md")
WEB_VIEWER_GOLDEN = Path("tests/pack/bogae_web_viewer_v1/golden.jsonl")
WEB_OUT_README = Path("tests/pack/bogae_web_out_determinism/README.md")
SANITY_GATE = Path("tests/run_ci_sanity_gate.py")

POINTERS = (
    "`tests/bogae_alias_viewer_family/README.md`",
    "`python tests/run_bogae_alias_viewer_family_selftest.py`",
)

README_SNIPPETS = (
    "## Stable Contract",
    "`tests/bogae_alias_family/README.md`",
    "`tests/pack/bogae_web_viewer_v1/README.md`",
    "`tests/pack/bogae_web_out_determinism/README.md`",
    "`python tests/run_bogae_alias_viewer_family_selftest.py`",
    "`python tests/run_pack_golden.py bogae_web_viewer_v1`",
    "`python tests/run_ci_sanity_gate.py --profile core_lang`",
)


def fail(message: str) -> int:
    print(f"[bogae-alias-viewer-family-selftest] fail: {message}")
    return 1


def ensure_snippets(path: Path, snippets: tuple[str, ...]) -> None:
    text = path.read_text(encoding="utf-8")
    for snippet in snippets:
        if snippet not in text:
            raise ValueError(f"missing snippet in {path}: {snippet}")


def ensure_pointers(path: Path) -> None:
    text = path.read_text(encoding="utf-8")
    for pointer in POINTERS:
        if pointer not in text:
            raise ValueError(f"missing pointer in {path}: {pointer}")


def load_jsonl(path: Path) -> list[dict]:
    return [
        json.loads(line)
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]


def main() -> int:
    try:
        ensure_snippets(README_PATH, README_SNIPPETS)
        ensure_pointers(ALIAS_FAMILY_README)
        ensure_pointers(WEB_VIEWER_README)
        ensure_pointers(WEB_OUT_README)
        ensure_snippets(
            SANITY_GATE,
            (
                '"bogae_alias_viewer_family_selftest"',
                '[py, "tests/run_bogae_alias_viewer_family_selftest.py"]',
            ),
        )

        rows = {row["id"]: row for row in load_jsonl(WEB_VIEWER_GOLDEN)}
        if set(rows) != {"v25_scene_projection", "v25_retired_web_flag_rejected", "v25_retired_export_flag_rejected"}:
            raise ValueError(f"{WEB_VIEWER_GOLDEN}: unexpected case set")
        scene = rows["v25_scene_projection"]
        projection = scene["expected_meta_fields"]["bogae_projection"]
        view = projection["candidates"][0]["artifact"]["view"]
        if (
            projection.get("status") != "ready"
            or projection.get("persistent_identity") is not False
            or view.get("kind") != "scene"
            or [element.get("kind") for element in view.get("elements", [])] != ["polygon", "text"]
        ):
            raise ValueError(f"{WEB_VIEWER_GOLDEN}: missing temporary scene projection")
        for row in rows.values():
            if row.get("cli_binary") != "public" or "v1-core-v25" not in row.get("cmd", []):
                raise ValueError(f"{WEB_VIEWER_GOLDEN}: expected public V25 CLI")
        for case in ("v25_retired_web_flag_rejected", "v25_retired_export_flag_rejected"):
            if rows[case].get("expected_error_code") != "E_CLI_OPTION_UNKNOWN" or rows[case].get("exit_code") != 2:
                raise ValueError(f"{WEB_VIEWER_GOLDEN}: retired option must be rejected")
    except ValueError as exc:
        return fail(str(exc))

    print("[bogae-alias-viewer-family-selftest] ok scenes=1 retired_options=2")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
