# Ddonilang (또니랑) Web v1.6.0 — supported features

The new Windows version is in preparation. In v1.5.0, the 작업대 command cannot open the browser. You can use Semglim directly on the web.

Semglim v1.6.0 is available on the web. The water-ledger example supports data import and calculation. Changes since v1.4.0 are listed in the [release note (Korean)](docs/guide/v1.5_공개노트.md). Supported older saves, including those from v1.4.0, can be opened read-only but not resumed; undefined names in recovery blocks are reported before execution. Cost table revision 74 retains the coefficients. See the [Language SPEC v0.12.0](publish/spec/v0.12.0/README.md) and [feature coverage](publish/spec/v0.12.0/지원현황.md) for the precise scope.

- Exact arithmetic with arbitrary-size integers and rationals within resource limits; supported quantities and single-radical exact values, fraction/decimal display intent, explicit approximation, and revised standard rounding.
- Sample variance, standard deviation and correlation (undefined for zero variance), bounded recursion, named pins, explicit result recovery, registered data, tables and bar charts, and supported save/reopen and resume paths.
- Korean, English and Japanese web screens; experimental Japanese source execution and source storage, notebook calculation and source-location diagnostics. Japanese support has not been reviewed by native speakers.

Known limits: general symbolic calculation, complete exact-number resource protection, decimal-place conversion, reference identity comparison, full 62-level call support, generic table/multiple-view integration are not complete. CLI `--version` displays the product version `1.5.0`.

[Updating v1.2 source](publish/spec/v0.12.0/원문이관.md)
