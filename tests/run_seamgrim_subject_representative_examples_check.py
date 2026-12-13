#!/usr/bin/env python
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import json
import re
import subprocess
from pathlib import Path

from run_seamgrim_frontdoor_strict_all_check import PLAN_EMITS, PROFILE, public_cli, require_success, run

TARGETS = [
    {
        "pack_id": "edu_seamgrim_rep_econ_supply_demand_tax_v1",
        "lesson_id": "rep_econ_supply_demand_tax_v1",
        "subject": "econ",
        "required_views": ["graph", "text"],
    },
    {
        "pack_id": "edu_seamgrim_rep_math_function_line_v1",
        "lesson_id": "rep_math_function_line_v1",
        "subject": "math",
        "required_views": ["graph", "table", "text"],
    },
    {
        "pack_id": "edu_seamgrim_rep_phys_projectile_xy_v1",
        "lesson_id": "rep_phys_projectile_xy_v1",
        "subject": "physics",
        "required_views": ["space2d", "graph", "text"],
    },
    {
        "pack_id": "edu_seamgrim_rep_cs_linear_search_timeline_v1",
        "lesson_id": "rep_cs_linear_search_timeline_v1",
        "subject": "cs",
        "required_views": ["table", "graph", "text"],
    },
    {
        "pack_id": "edu_seamgrim_rep_science_phase_change_timeline_v1",
        "lesson_id": "rep_science_phase_change_timeline_v1",
        "subject": "science",
        "required_views": ["graph", "text"],
    },
]

LEGACY_HEADER_PATTERNS = [
    re.compile(r"^\s*#\s*이름\s*:", re.IGNORECASE),
    re.compile(r"^\s*#\s*설명\s*:", re.IGNORECASE),
    re.compile(r"^\s*#\s*말씨\s*:", re.IGNORECASE),
    re.compile(r"^\s*#\s*그래프\s*:", re.IGNORECASE),
    re.compile(r"^\s*#\s*조종\s*:", re.IGNORECASE),
    re.compile(r"^\s*#\s*required_views\s*:", re.IGNORECASE),
]

LEGACY_BOIM_PATTERN = re.compile(r"^\s*보임\s*\{")


def fail(msg: str) -> int:
    print(f"check=seamgrim_subject_representative_examples detail={msg}")
    return 1


def has_legacy_header(text: str) -> int | None:
    for i, line in enumerate(text.splitlines(), start=1):
        if any(p.search(line) for p in LEGACY_HEADER_PATTERNS):
            return i
    return None


def has_legacy_boim_block(text: str) -> int | None:
    for i, line in enumerate(text.splitlines(), start=1):
        if LEGACY_BOIM_PATTERN.search(line):
            return i
    return None


def run_target_check(
    root: Path,
    target: dict[str, object],
    by_id: dict[str, dict[str, object]],
    cli: Path,
) -> dict[str, object]:
    pack_id = str(target["pack_id"])
    lesson_id = str(target["lesson_id"])
    expected_subject = str(target["subject"])
    expected_views = sorted(str(v) for v in target["required_views"])

    pack_lesson = root / "tests" / "pack" / pack_id / "lesson.ddn"
    if not pack_lesson.exists():
        return {"ok": False, "detail": f"pack_lesson_missing:{pack_id}"}

    mirror_lesson = root / "solutions" / "seamgrim_ui_mvp" / "lessons" / lesson_id / "lesson.ddn"
    if not mirror_lesson.exists():
        return {"ok": False, "detail": f"mirror_lesson_missing:{lesson_id}"}

    pack_source = pack_lesson.read_text(encoding="utf-8")
    mirror_source = mirror_lesson.read_text(encoding="utf-8")

    line = has_legacy_header(pack_source)
    if line is not None:
        return {"ok": False, "detail": f"legacy_header_pack:{pack_id}:{line}"}
    line = has_legacy_header(mirror_source)
    if line is not None:
        return {"ok": False, "detail": f"legacy_header_mirror:{lesson_id}:{line}"}

    line = has_legacy_boim_block(pack_source)
    if line is not None:
        return {"ok": False, "detail": f"legacy_boim_pack:{pack_id}:{line}"}
    line = has_legacy_boim_block(mirror_source)
    if line is not None:
        return {"ok": False, "detail": f"legacy_boim_mirror:{lesson_id}:{line}"}

    if pack_source != mirror_source:
        return {"ok": False, "detail": f"mirror_lesson_not_synced:{lesson_id}"}

    mirror_preset = root / "solutions" / "seamgrim_ui_mvp" / "lessons" / lesson_id / "inputs" / "preset_1.ddn"
    if not mirror_preset.exists():
        return {"ok": False, "detail": f"mirror_preset_missing:{lesson_id}"}
    preset_source = mirror_preset.read_text(encoding="utf-8")
    if has_legacy_header(preset_source) is not None:
        return {"ok": False, "detail": f"legacy_header_mirror_preset:{lesson_id}"}
    if has_legacy_boim_block(preset_source) is not None:
        return {"ok": False, "detail": f"legacy_boim_mirror_preset:{lesson_id}"}
    if preset_source != pack_source:
        return {"ok": False, "detail": f"mirror_preset_not_synced:{lesson_id}"}

    row = by_id.get(lesson_id)
    if not row:
        return {"ok": False, "detail": f"index_entry_missing:{lesson_id}"}

    ssot_pack = str(row.get("ssot_pack", "")).strip()
    if ssot_pack != pack_id:
        return {"ok": False, "detail": f"index_ssot_pack_mismatch:{lesson_id}:{ssot_pack}:{pack_id}"}
    subject = str(row.get("subject", "")).strip()
    if subject != expected_subject:
        return {"ok": False, "detail": f"index_subject_mismatch:{lesson_id}:{subject}:{expected_subject}"}
    source = str(row.get("source", "")).strip()
    if source != "representative_v1":
        return {"ok": False, "detail": f"index_source_mismatch:{lesson_id}:{source}:representative_v1"}
    required_views = row.get("required_views")
    if not isinstance(required_views, list):
        return {"ok": False, "detail": f"index_required_views_not_list:{lesson_id}"}
    normalized_views = sorted(str(v).strip() for v in required_views if str(v).strip())
    if normalized_views != expected_views:
        return {
            "ok": False,
            "detail": f"index_required_views_mismatch:{lesson_id}:{normalized_views}:{expected_views}",
        }

    profile = [pack_lesson, "--글판", PROFILE]
    try:
        checked = json.loads(require_success(run(cli, "check", *profile)))
        if checked["outcome"] != "ACCEPTED":
            raise ValueError(f"check: {checked['outcome']}")
        if not require_success(run(cli, "canon", *profile)).strip():
            raise ValueError("canon: empty canonical source")
        require_success(run(cli, "run", *profile, "--마디수", "1"))
        for emit, schema in PLAN_EMITS:
            plan = json.loads(require_success(run(cli, "canon", *profile, "--emit", emit)))
            if plan.get("schema") != schema:
                raise ValueError(f"{emit}: unexpected plan schema")
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        return {"ok": False, "detail": f"public_cli:{lesson_id}:{error}"}
    return {"ok": True, "detail": "", "checks": 3, "emits": len(PLAN_EMITS)}


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    try:
        cli = public_cli()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        return fail(f"public_cli:{error}")

    index_path = root / "solutions" / "seamgrim_ui_mvp" / "lessons" / "index.json"
    if not index_path.exists():
        return fail("index_missing")
    index_payload = json.loads(index_path.read_text(encoding="utf-8"))
    rows = index_payload.get("lessons")
    if not isinstance(rows, list):
        return fail("index_lessons_not_list")
    by_id = {str(r.get("id")): r for r in rows if isinstance(r, dict) and r.get("id")}

    with ThreadPoolExecutor(max_workers=len(TARGETS)) as pool:
        results = list(pool.map(lambda target: run_target_check(root, target, by_id, cli), TARGETS))
    failures = [str(result["detail"]) for result in results if not result["ok"]]
    if failures:
        return fail("\n".join(failures))
    checks = sum(int(result["checks"]) for result in results)
    emits = sum(int(result["emits"]) for result in results)

    print(
        f"check=seamgrim_subject_representative_examples status=ok lessons={len(TARGETS)} checks={checks} non_ddn_emits={emits}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
