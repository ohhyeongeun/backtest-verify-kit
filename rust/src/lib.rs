//! High-performance backtest verification toolkit.
//!
//! Provides four verification modules with parity to the Python `btverify` package:
//! - [`table`]: Cell-by-cell CSV/table comparison with numeric tolerances and HTML reporting.
//! - [`prices`]: Price CSV validation (dates, gaps, non-positive values, OHLC consistency, jumps).
//! - [`lookahead`]: Parallel look-ahead bias detection using `rayon`.
//! - [`reference`]: Independent reference indicator formulas and crosschecking.

pub mod lookahead;
pub mod prices;
pub mod reference;
pub mod table;

use std::fmt;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Unified error type for input, I/O, and validation errors.
#[derive(Debug)]
pub enum BtVerifyError {
    Io(std::io::Error),
    Csv(csv::Error),
    Validation(String),
}

impl fmt::Display for BtVerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BtVerifyError::Io(e) => write!(f, "{e}"),
            BtVerifyError::Csv(e) => write!(f, "{e}"),
            BtVerifyError::Validation(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for BtVerifyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BtVerifyError::Io(e) => Some(e),
            BtVerifyError::Csv(e) => Some(e),
            BtVerifyError::Validation(_) => None,
        }
    }
}

impl From<std::io::Error> for BtVerifyError {
    fn from(err: std::io::Error) -> Self {
        BtVerifyError::Io(err)
    }
}

impl From<csv::Error> for BtVerifyError {
    fn from(err: csv::Error) -> Self {
        BtVerifyError::Csv(err)
    }
}

pub use lookahead::{check_lookahead, Leak, LookaheadReport};
pub use prices::{check_prices, Issue};
pub use reference::{crosscheck, crosscheck_batch, reference_indicator, INDICATORS};
pub use table::{compare_csv, compare_rows, read_csv, Difference, TableReport};
