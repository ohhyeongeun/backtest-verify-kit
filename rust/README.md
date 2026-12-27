# btverify (Rust)

High-performance Rust CLI and library port of `backtest-verify-kit`.

## Features

- **`btverify table`**: Cell-by-cell CSV comparison with key matching, `rtol`/`atol` tolerances, UTF-8 BOM handling, standalone escaped HTML reports, and optional `--json` output.
- **`btverify prices`**: Price CSV sanity checks (duplicate/reversed dates, calendar gaps, missing/non-numeric values, non-positive prices, negative volume, OHLC range consistency, daily jump alerts).
- **`btverify reference`**: Zero-network independent reference indicator crosschecks (`returns`, `sma`, `bollinger_upper`, `bollinger_lower`, `macd`, `rsi`, `volatility`).
- **Parallel verification (`rayon`)**: `btverify::lookahead::check_lookahead` evaluates truncation cuts concurrently and `btverify::reference::crosscheck_batch` runs multi-indicator verification in parallel.

Exit codes match the Python CLI: `0` (pass), `1` (mismatch/issues found), `2` (input/I/O error).

## Build & Test

```bash
cargo test
cargo build --release
```

## Usage

```bash
./target/release/btverify prices prices.csv --max-jump 0.3
./target/release/btverify table expected.csv actual.csv --key date,ticker --rtol 1e-6 --html report.html
./target/release/btverify reference sma prices.csv my_sma.csv --window 20
```
