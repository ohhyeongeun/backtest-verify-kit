# Rattle Formal Verification Pilot (`backtest-verify-kit`)

> **Disclaimer:** These `.rt` / `.antt` files are **uncompiled experimental stubs** following `anthropics/rattle` research-preview syntax (x86-64 Linux only, unmaintained research preview). For high-speed execution, use the zero-dependency Rust engine in `../rust/`.

## Verified Invariant Targets

1. **OHLC Consistency (`ohlc_valid`)**: Positive prices with `low <= open, close <= high`.
2. **Strict Date Monotonicity & Gap Bound (`date_step_status`)**: Distinguishes duplicate (`1`), reversed (`2`), gap-exceeded (`3`), and valid (`0`) timestamps.
3. **Integer Basis-Point Jump Guard (`jump_exceeds_bps`)**: Overflow-safe jump detection without floating-point rounding drift.
4. **Lookahead Causality (`prefix_causal_match`)**: Truncating future data must leave past signal values within tolerance.
