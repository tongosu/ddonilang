# Ddonilang V1 support summary

[한국어 — full table](STATUS.md) · English · [日本語](STATUS.ja.md)

In V1, “supported” means that we verified the uses covered by the course material. Other uses of the same feature may fall outside the verified scope.

## What you can do

- Write and run the course examples, including arithmetic, comparisons, functions, branches, loops, and lists.
- Read and write CSV and JSON text with the bundled functions. Use [the full support table](STATUS.md) for the exact call names and examples.
- Use the verified interface translations and some Japanese programs with the Japanese profile.
- Work with fixed-size vectors and square matrices in the verified cases. Standard tensor functions are outside V1.

## What is still unavailable

- Very small or large quantities with units. In the base unit, values run from −2147483648 to 2147483647.99999999976716935634613037109375 in steps of 2⁻³². A nonzero value that rounds to zero or overflows raises an error. For values outside this range, calculate with exact fractions and record the unit separately.

- Chained conditions. Put a new condition inside the else block.
- Interactive input during a run. Set values before running, or enter them one line at a time with the persistent single-line context.
- General file reads. To read a project asset, declare and seal it in the project asset list, then use `자료.열기` in a project run.
- Catching runtime errors. Check for conversion failures, zero divisors, and out-of-range indexes before the operation.
- Counting or splitting text by user-perceived characters. Length and splitting with an empty separator use Unicode code points. Prepare a list already split into characters if you need that count.

The first update adds 12 intermediate chapters. The remaining library modules are planned for a later update.
