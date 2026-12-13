# 옛 알림 원문의 V25 실행 경계

기존 선언 순서 원문 `tests/pack/lang_consistency_v1/c23_receive_hooks_same_rank_decl_order_run/input.ddn`을 공식 `ddonilang`의 `v1-core-v25`로 실행한다. 옛 정의 표지 `=`에서 `E_V25_DEFINITION_MIGRATION_REQUIRED`가 나고 실행 출력은 없어야 한다.

기존 rank·대기열 검사와 출력 `12345`는 옛 실행기 계약의 기록이다. RD-293·RD-445의 현행 알림 실행 순서와 오류 후 상태는 별도 제품 검사에서 판정한다.

실행 명령은 `python tests/run_alrim_dispatch_runtime_contract_selftest.py`다.
