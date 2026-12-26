//! Independent reference technical indicators and crosscheck verification.
//!
//! Implements the exact mathematical formulas verified against GS Quant in
//! `tests/test_reference.py`, with zero network calls.

use rayon::prelude::*;

use crate::table::{compare_rows, RowRecord, TableReport};
use crate::BtVerifyError;

pub const INDICATORS: &[&str] = &[
    "returns",
    "sma",
    "bollinger_upper",
    "bollinger_lower",
    "macd",
    "rsi",
    "volatility",
];

fn sample_mean(slice: &[f64]) -> f64 {
    slice.iter().sum::<f64>() / (slice.len() as f64)
}

fn sample_stdev(slice: &[f64]) -> f64 {
    let n = slice.len();
    if n < 2 {
        return f64::NAN;
    }
    let mean = sample_mean(slice);
    let var = slice.iter().map(|&x| (x - mean) * (x - mean)).sum::<f64>() / ((n - 1) as f64);
    var.sqrt()
}

fn ema(xs: &[f64], n: usize) -> Vec<f64> {
    if xs.is_empty() {
        return Vec::new();
    }
    let alpha = 2.0 / ((n as f64) + 1.0);
    let mut out = Vec::with_capacity(xs.len());
    out.push(xs[0]);
    for &x in &xs[1..] {
        let prev = *out.last().unwrap();
        out.push(prev + alpha * (x - prev));
    }
    out
}

/// Compute a reference indicator series matching `btverify.reference.reference`.
///
/// Leading warmup positions are filled with `f64::NAN`.
/// `volatility` is annualized (e.g. `0.2` = 20%).
pub fn reference_indicator(
    name: &str,
    prices: &[f64],
    window: usize,
) -> Result<Vec<f64>, BtVerifyError> {
    if !INDICATORS.contains(&name) {
        return Err(BtVerifyError::Validation(format!(
            "모르는 지표: {name}. 가능한 값: {}",
            INDICATORS.join(", ")
        )));
    }
    if window < 1 {
        return Err(BtVerifyError::Validation(
            "window는 1 이상이어야 합니다".to_string(),
        ));
    }

    let n = prices.len();
    let mut out = vec![f64::NAN; n];

    match name {
        "returns" => {
            for i in 1..n {
                out[i] = prices[i] / prices[i - 1] - 1.0;
            }
        }
        "sma" => {
            if n >= window {
                for i in (window - 1)..n {
                    out[i] = sample_mean(&prices[i + 1 - window..=i]);
                }
            }
        }
        "bollinger_upper" | "bollinger_lower" => {
            let sign = if name == "bollinger_upper" { 1.0 } else { -1.0 };
            if n >= window && window >= 2 {
                for i in (window - 1)..n {
                    let slice = &prices[i + 1 - window..=i];
                    out[i] = sample_mean(slice) + sign * 2.0 * sample_stdev(slice);
                }
            }
        }
        "macd" => {
            let fast = ema(prices, 12);
            let slow = ema(prices, 26);
            for i in 0..n {
                out[i] = fast[i] - slow[i];
            }
        }
        "rsi" => {
            if n > window {
                let mut gains = Vec::with_capacity(n - 1);
                let mut losses = Vec::with_capacity(n - 1);
                for i in 1..n {
                    let diff = prices[i] - prices[i - 1];
                    gains.push(diff.max(0.0));
                    losses.push((-diff).max(0.0));
                }
                let w = window as f64;
                let mut g: f64 = gains[..window].iter().sum::<f64>() / w;
                let mut l: f64 = losses[..window].iter().sum::<f64>() / w;
                out[window] = if l == 0.0 {
                    100.0
                } else {
                    100.0 - 100.0 / (1.0 + g / l)
                };
                for idx in window..gains.len() {
                    g = (g * (w - 1.0) + gains[idx]) / w;
                    l = (l * (w - 1.0) + losses[idx]) / w;
                    out[idx + 1] = if l == 0.0 {
                        100.0
                    } else {
                        100.0 - 100.0 / (1.0 + g / l)
                    };
                }
            }
        }
        "volatility" => {
            if n > window && window >= 2 {
                let mut rets = Vec::with_capacity(n);
                rets.push(f64::NAN);
                for i in 1..n {
                    rets.push(prices[i] / prices[i - 1] - 1.0);
                }
                let scale = 252.0_f64.sqrt();
                for i in window..n {
                    out[i] = sample_stdev(&rets[i + 1 - window..=i]) * scale;
                }
            }
        }
        _ => unreachable!(),
    }

    Ok(out)
}

/// Compare user-computed indicator values against the independent reference implementation.
pub fn crosscheck(
    name: &str,
    prices: &[f64],
    ours: &[f64],
    window: usize,
    skip: usize,
    rtol: f64,
    atol: f64,
) -> Result<TableReport, BtVerifyError> {
    if ours.len() != prices.len() {
        return Err(BtVerifyError::Validation(format!(
            "지표 길이({})가 가격 길이({})와 다릅니다",
            ours.len(),
            prices.len()
        )));
    }
    let ref_vals = reference_indicator(name, prices, window)?;

    let mut exp_rows = Vec::new();
    let mut act_rows = Vec::new();

    for (i, (&r, &o)) in ref_vals.iter().zip(ours.iter()).enumerate() {
        if i >= skip && !r.is_nan() && !o.is_nan() {
            let pos = i.to_string();
            exp_rows.push(RowRecord::from_pairs([
                ("위치".to_string(), pos.clone()),
                (name.to_string(), format!("{r:.17e}")),
            ]));
            act_rows.push(RowRecord::from_pairs([
                ("위치".to_string(), pos),
                (name.to_string(), format!("{o:.17e}")),
            ]));
        }
    }

    compare_rows(&exp_rows, &act_rows, &["위치".to_string()], rtol, atol)
}

/// Run multiple indicator crosschecks in parallel using `rayon`.
pub fn crosscheck_batch<'a>(
    prices: &[f64],
    cases: &[(&'a str, &'a [f64])],
    window: usize,
    skip: usize,
    rtol: f64,
    atol: f64,
) -> Result<Vec<(&'a str, TableReport)>, BtVerifyError> {
    cases
        .par_iter()
        .map(|&(name, ours)| {
            let report = crosscheck(name, prices, ours, window, skip, rtol, atol)?;
            Ok((name, report))
        })
        .collect()
}
