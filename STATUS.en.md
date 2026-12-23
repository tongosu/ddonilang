# Ddonilang (또니랑) v1.3.0 — supported features

The v1.3.0 product includes the Windows CLI and the web workbench. See the [Language SPEC v0.12.0](publish/spec/v0.12.0/README.md) and [feature coverage](publish/spec/v0.12.0/지원현황.md) for the precise scope.

- Exact arithmetic with arbitrary-size integers and rationals within resource limits; supported quantities and single-radical exact values, fraction/decimal display intent, explicit approximation, and revised standard rounding.
- Sample variance, standard deviation and correlation (undefined for zero variance), bounded recursion, named pins, explicit result recovery, registered data, tables and bar charts, and supported save/reopen and resume paths.
- Korean, English and Japanese web screens; experimental Japanese source execution and source storage, notebook calculation and source-location diagnostics. Japanese support has not been reviewed by native speakers.

Known limits: general symbolic calculation, complete exact-number resource protection, decimal-place conversion, reference identity comparison, full 62-level call support, generic table/multiple-view integration, and old-save viewing are not complete. Undefined names in recovery blocks still need the v1.4 check. CLI `--version` currently displays the internal crate version `0.1.0`. The product version is v1.3.0.

[Updating v1.2 source](publish/spec/v0.12.0/원문이관.md)
