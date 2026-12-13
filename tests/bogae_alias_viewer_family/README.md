# Bogae Alias Viewer Family

## Stable Contract
- 이 계약면은 보개 alias family의 viewer/export downstream 소비면이다.
- 상위 family:
  - `tests/bogae_alias_family/README.md`
- 현행 실행 검사: `tests/pack/bogae_web_viewer_v1/README.md`
  - 공개 V25의 명시 보기 선택에서 다각형과 글을 담은 장면 투영을 확인한다.
  - 이전 웹 보기·내보내기 옵션은 공개 V25에서 거부한다.
- 이전 파일 내보내기 기록: `tests/pack/bogae_web_out_determinism/README.md`

## Checks
- `python tests/run_bogae_alias_viewer_family_selftest.py`
- `python tests/run_pack_golden.py bogae_web_viewer_v1`
- `python tests/run_ci_sanity_gate.py --profile core_lang`
