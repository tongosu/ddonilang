# 또니랑 v1.11.1


This release brings together the changes from v1.8 through v1.11. Keep your original programs and saves. Run a copy from the beginning first.

## Check existing programs first

- **Signals arrive later.** A signal sent during a step is received after the sender finishes, within the same step. Immediately after sending, you see the value before the receiver acts. A top-level call delivers its signal at the end of the statement. Two signals are delivered in order.
- **Group fractions and units.** Write `(1/3)@m` instead of `1/3@m`, and `2@(m*rad)` instead of `2@m*rad`. Leave spaces around multiplication of values. `3@m * 2@s` gives `6@(m*s)`. In v1.7.0, `1/3@m` gave `1/3@1/m`. Check old results. Leave spaces around multiplication and division after a unit. Change `2@m*3` to `2@m * 3` and `10@m /2` to `10@m / 2`.
- `철수 의 (나이)` now stops. Older versions could silently use another value named `나이`. Write `철수.나이` and check the old result.
- **Adding Celsius or Fahrenheit temperatures stops the program.** This also applies to a sum of temperatures. Use the mean instead. `기온들 := 차림[20@C, 10@C]. 기온들의 평균 보여주기.` gives 15°C, or 288.15@K.
- **Update conditions and settings.** Use `(조건)인 동안` instead of `{ 조건 }인 동안`, and `설정 { 마디수: 3. }.` instead of `설정 { 마디수 3. }.`. To test a condition each step, use `(매마디)마다 { (조건)이면 { … }. }.`.
- **Call an action with no return value separately.** Use `(2) 붓기. 물 보여주기.` to see the changed value. A bare calculation such as `물 + 1.` stops. Display or store its result.
- Rename any new binding called `없으면` and update its uses. Keep text out of numeric lists, use each map key once and list externally callable names in `드러냄`.

### Changes in results

In the extracted v1.7.0 web archive, open pages 2, 5 and 7 of `공책/중급2부_02장.공책`. The table shows four steps of each original program. The current book starts with five steps.

|Page|v1.7.0|v1.11|
|---|---|---|
|2|0, 1, 1, 1|0, 0, 1, 1|
|5|0, 2, 2, 2|0, 0, 2, 2|
|7|0, 1, 1, 2|0, 0, 1, 1|

Converting `0.5` to text now gives `0.5`. A fraction written as `1/2` stays a fraction. `(1@m / 3)` displays as `(1/3)@m`. When another action passes a failure on, a reason such as `작음` now includes its variant, `까닭.$안됨(작음)`. Check text comparisons and keys.

## New features

- `3번 되풀이 { 5 보여주기. }.` prints 5 three times. `(ㄱ) ((1, 4) 범위짓기)에 대해 { ㄱ 보여주기. }.` prints 1, 2, 3.
- First run `장부 := ("쌀", 2) 짝맞춤.` `((장부, "쌀") 찾기) 없으면 0` uses 0 only when the key is absent. Use a dot to read or update a record field.
- `2@m ^ 2` gives 4 square metres. `2@m^2` means 2 square metres. `(30@도) 사인` gives exactly 1/2.
- **Loops run faster.** In a Windows test, summing 1 through 16,000 took about 0.24 seconds, down from 2.6 seconds.
- In formulas, `sqrt(1/100)` gives exactly 1/10 and appears as `0.1`. Windows displays `sqrt(2)` as ≈1.4142135623730951. With x set to 1/10²⁰, `1+sqrt(x)` gives 1.0000000001.
- On Windows, `ddonilang 실행 글.ddn` works without a language option. Start Japanese programs with `#!日本語`. Programs use Korean or trial Japanese support.

- Unknown settings and adjustment fields now stop execution. Correct the name or remove the field. Use an integer for the end of a range. For 글바꾸기, count from zero and keep the index below the length of the text.
- For an explicitly typed `(나눔수)차림`, convert an integer with `(1) 나눔수로` before adding it. Applying a unit twice or directly changing a value in another module can stop execution.
- A step stops if a signal handler rolls back or a chain of signals triggers more than 1,000 successive signals in that step.
- **Some rounded results now appear as fractions or square roots.** For example, `0.166667` appears as `1/6` and `0.707107` as `√(1/2)`. Comparing `1@g` multiplied by 1000 with `1@kg` gives true.
- **Convert decimals read from text with 셈수로 before using tangent, arctangent or direction.** `(("0.5") 숫자로) 탄젠트` stops. Write `((("0.5") 숫자로) 셈수로) 탄젠트`.
- Find an older book you edited under 「전에 쓰던 책」 on the shelf. The new book opens separately. English guidance is available only on the web. The Windows command line supports Korean and Japanese messages. Some Japanese messages still appear in Korean. The older book keeps its original explanations. In part 2 of the intermediate course, chapter 2, the displayed result can differ from the old answer.

## Known issues

- Very small values can stop formula evaluation. With x=3, `sqrt(x)*sqrt(x)` displays as ≈2.9999999999999996 on Windows. Web logs may omit ≈.
- Converting different maps to text can give the same label, [짝맞춤].
- Ignoring a failure can produce repeated alerts without line numbers. Handle it with `안되면`. Some messages may remain in Korean on the Japanese interface.
- A run paused in v1.7.0 cannot resume in v1.11 because the execution conditions differ. Finish it in the older version or run a copy from the start.
- A save cannot resume under a different cost table or execution conditions. Use the original version to replay it. Long fractions may prevent saving even after computation finishes.
- Comparing a decimal read from text with an integer may stop execution. Run `(((글="0.5") 숫자로) 나눔수로 == 0) 보여주기.` to compare as a fraction. The result is 거짓 (false).
- Putting fields in parentheses before a named type declaration can display empty values or make different values compare equal. Put fields in braces and use 인 when creating a value.
- Reopening a saved world can fail when you call the web engine directly and change a slider value every step. This did not occur when saving and reopening source text in Semglim.


[안내](docs/guide/README.md) · [v0.12.0](publish/spec/v0.12.0/README.md) · [LICENSE_SCOPE](LICENSE_SCOPE.md)
