# 또니랑 첫 예제

Windows CLI 묶음을 사용할 때는 ZIP을 빈 폴더에 풀고, PowerShell에서 그 폴더로 이동해 실행합니다.

```powershell
.\ddonilang.exe 실행 .\examples\00_first_result.ddn --글판 v1-core-v25
```

소스에서 실행할 때는 저장소 루트에서 다음 명령을 사용합니다.

```shell
cargo run --release --locked --manifest-path tools/common-cli/Cargo.toml -p ddonirang-tool --bin ddonilang --no-default-features -- 실행 publish/examples/00_first_result.ddn --글판 v1-core-v25
```

첫 예제의 수치 출력은 순서대로 `23`, `15`, `8`입니다. [언어 사양](publish/spec/CURRENT.md)과 [라이선스 범위](LICENSE_SCOPE.md)를 함께 볼 수 있습니다.

문제를 제보할 때는 판 이름, 재현에 필요한 원문, 기대 결과, 실제 결과를 알려 주세요. [이슈 등록](https://github.com/tongosu/ddonilang/issues)
