# Ddonilang v1.7.0 — supported features

Open notebooks in [Semglim on the web](https://www.ddonilang.org/en/) or run source files with the [Windows CLI](https://github.com/tongosu/ddonilang/releases/download/v1.7.0/ddonilang-v1-windows-x64.zip). The examples and limits below describe this release. See the [language specification v0.12.0](publish/spec/v0.12.0/README.md) for the language rules.

## Learning with notebooks

The Learn shelf has 12 beginner notebooks and 22 intermediate notebooks, 14 in Part 1 and 8 in Part 2. Subjects has one notebook each for elementary school, middle school, high school and university. These notebooks are in Korean. In Intermediate Part 1, Chapter 14, select Play and use the arrow keys to reach the star in the maze.

## Running programs and reading results

- Decimal and fractional arithmetic is exact. `0.5 보여주기.` prints `0.5`. With `--구조출력`, the JSON field `output_log_texts` contains `1/2`.
- By default, rounding gives 3 for 2.5 and −3 for −2.5. To round a tie to the nearest even number, use `(수=2.5, 방식=#가까운짝수) 반올림`. The result is 2.
- A module can group several files and export selected names for other modules to import. Circular imports are rejected.
- A failed promise can undo changes made by an operation. In Intermediate Part 1, Chapter 11, an account starts with three coins. If you spend four, `마치면 (잔액 >= 0) 아니면 물림.` rolls back the operation and three coins remain. Spending two leaves one.

## Languages and limits

The Semglim interface is available in Korean, English and Japanese. Programs can use Korean or the experimental Japanese source profile. For Japanese, put `#!日本語` on the first line and pass `--source-profile v1-core-v25-ja-base-r1` to the CLI. Use `(ステップ)ごと` to repeat an operation at each step. Japanese drawing commands and an English source profile are unavailable. The Japanese interface and vocabulary have not been reviewed by native speakers.

Source saved in v1.6.0 opens unchanged. If it uses older syntax, Semglim shows what to update. A run saved partway may not resume in a different version. Open it in the version that saved it, or run the program again.

## Updating older programs

- Replace `해보고 안되면 { … }` with `안되면 { … }`. Remove `까닭에 따라` and read `까닭` inside the block. In `해보고 안되면 그대로둠`, remove only `해보고`.
- Put promises beginning with `먼저` at the start of the body. Moving one there changes when it is checked. Rename any identifier called `안되면`.
- Known issue. A value defined outside the step loop with `수 := (100 / 20) 바른수로.` may be rejected in arithmetic inside `(매마디)마다`. Define it with `수 := 0.` first, then assign the value on the next line with `수 <- (100 / 20) 바른수로.`.

**Known issues** · Converting `("0.1") 숫자로` with `나눔수로` gives a value different from `1/10`. Write `1/10` directly for the exact value. A formula can return an approximation without `≈`. For the exact square root of 2, use `((2) 제곱근)`. For an integer stored in a variable, use `길이 * 1@m` instead of `길이@m` to avoid rounding. Pausing and resuming a large project on Windows may require more than 4 GB of free memory. Available page file space and virtual address space also matter. On Windows, error messages, summary files and `--구조출력` output can include the full path of the folder. Checks using a full path can also show it on error. Remove it before sharing. `작품자료 원문저장` needs an existing empty folder given as a full path. A value converted outside the step loop may be rejected inside `(매마디)마다`. Put it in `채비 { … }` instead. A program that uses a built-in module such as `상수` or `진자` stops if you also choose a graph such as `좌표선`. Remove every line that chooses the graph, such as `그래프 := …`, and keep `내보임`.
