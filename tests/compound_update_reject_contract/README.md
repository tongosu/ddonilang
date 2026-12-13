# Compound Update Reject Contract

## Stable Contract
- 이 계약면은 AGE1 복합 갱신 문법의 거부 경계를 고정한다.
- canonical surface:
  - `+<-`
  - `-<-`
- forbidden surface:
  - `+=`
  - `-=`
- 현재 공개 명령은 `v1-core-v25` 글판을 명시한다.
- `+=`/`-=`에서 canon은 실패 위치와 허용 표기 `+<-`/`-<-`를 안내한다.
- 같은 원문을 run에 주면 성공 출력 없이 `E_PARSE`를 반환한다.
- 실행과 정본화가 같은 복합 갱신 표기를 거부하는지 함께 확인한다.

## Checks
- upstream family: `tests/lang_surface_family/README.md`
- `python tests/run_compound_update_reject_contract_selftest.py`
- `python tests/run_lang_surface_family_selftest.py`
- `python tests/run_pack_golden.py compound_update_basics`
- `python tests/run_ci_sanity_gate.py --profile core_lang`
