# Ddonilang V1 support summary

[한국어 — full table](STATUS.md) · English · [日本語](STATUS.ja.md)

In V1, “supported” means that we verified the uses covered by the course material. Other uses of the same feature may fall outside the verified scope.

## What you can do

- Calculate with exact decimals, ASCII exponent literals such as `1e-11`, and exact quantities with units. Use `셈수로` when you want a binary64 approximation.
- Write and run the course examples, including arithmetic, comparisons, functions, branches, loops, and lists.
- Read and write CSV and JSON text with the bundled functions. Use [the full support table](STATUS.md) for the exact call names and examples.
- Use the verified interface translations and some Japanese programs with the Japanese profile.
- Work with fixed-size vectors and square matrices in the verified cases. Standard tensor functions are outside V1.

## What is still unavailable

- Exact numerators and denominators are limited to 256 bits. A nonzero value that becomes zero during approximation raises a diagnostic.

- Interactive input during a run. Set values before running, or enter them one line at a time with the persistent single-line context.
- General file reads. To read a project asset, declare and seal it in the project asset list, then use `자료.열기` in a project run.
- Catching runtime errors. Check for conversion failures, zero divisors, and out-of-range indexes before the operation.
