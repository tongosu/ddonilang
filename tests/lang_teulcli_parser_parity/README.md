# 공용 CLI 정본화 표면 검사

## Stable Contract

공용 관리 CLI의 `canon --emit ddn`을 실행해 정본 원문과 경고를 고정한다. 실행 등록과 정본화는 `tools/common-cli/tool/src/canon_cli.rs`와 `tools/common-cli/tool/src/canon/`가 맡는다.

- `채비:`는 `채비 {`로 정본화하고 `W_BLOCK_HEADER_COLON_DEPRECATED`를 낸다.
- `보개장면`은 `보개마당`으로 정본화하고 `W_BOGAE_MADANG_ALIAS_DEPRECATED`를 낸다.
- `구성`은 `짜임`으로 정본화하고 `W_JJAIM_ALIAS_DEPRECATED`를 낸다.
- `채비` 선언값의 `조건 { ... }`은 `매김`으로 정본화한다.
- 훅 별칭은 `(시작)할때`·`(매마디)마다`로 정본화한다.
- `(3마디)마다`는 유지한다. 콜론을 넣은 입력은 원문 통과 경고 `W_CANON_PASSTHROUGH`를 확인한다.

검사 명령은 `python tests/run_lang_teulcli_parser_parity_selftest.py`다. 상위 표면 계약은 `tests/lang_surface_family/README.md`에 연결돼 있다.

- 상위 목록 검사 `python tests/run_lang_surface_family_selftest.py`
- 상위 실행 검사 `python tests/run_lang_surface_family_contract_selftest.py`
