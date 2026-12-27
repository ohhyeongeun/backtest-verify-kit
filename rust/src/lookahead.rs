//! Parallel look-ahead bias detection using `rayon`.
//!
//! A signal at time `t` must depend only on data up to `t`. If truncating the input
//! to length `cut` changes any output at index `i < cut`, the signal has look-ahead bias.

use std::collections::BTreeSet;

use rayon::prelude::*;
use serde::Serialize;

use crate::table::is_close;
use crate::BtVerifyError;

/// A detected look-ahead leak at a specific truncation point.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Leak {
    /// Index where the signal value changed.
    pub index: usize,
    /// Prefix length shown to the signal function.
    pub cut: usize,
    /// Value produced on the full dataset.
    pub full: Option<f64>,
    /// Value produced on the truncated dataset.
    pub truncated: Option<f64>,
}

/// Summary report of look-ahead testing.
#[derive(Debug, Clone, Serialize)]
pub struct LookaheadReport {
    pub cuts_tested: usize,
    pub values_compared: usize,
    pub leaks: Vec<Leak>,
}

impl LookaheadReport {
    pub fn ok(&self) -> bool {
        self.leaks.is_empty() && self.values_compared > 0
    }

    pub fn to_text(&self) -> String {
        if self.ok() {
            return format!(
                "누출이 발견되지 않음: 자른 지점 {}곳, 값 {}개 비교",
                self.cuts_tested, self.values_compared
            );
        }
        if self.leaks.is_empty() {
            return "판정 불가: 비교할 유효한 값이 없습니다".to_string();
        }
        let x = &self.leaks[0];
        format!(
            "미래 데이터 누출: 자른 지점 {}곳 가운데 {}곳에서 값이 바뀜\n  첫 사례: {}번째 값이 전체 데이터로는 {}, 앞 {}개만 보면 {}",
            self.cuts_tested,
            self.leaks.len(),
            x.index,
            format_opt(x.full),
            x.cut,
            format_opt(x.truncated),
        )
    }
}

fn format_opt(v: Option<f64>) -> String {
    match v {
        None => "None".to_string(),
        Some(x) if x.is_nan() => "NaN".to_string(),
        Some(x) => format!("{x}"),
    }
}

fn is_missing(v: Option<f64>) -> bool {
    match v {
        None => true,
        Some(x) => x.is_nan(),
    }
}

fn same_opt(a: Option<f64>, b: Option<f64>, rtol: f64, atol: f64) -> bool {
    if is_missing(a) || is_missing(b) {
        return is_missing(a) && is_missing(b);
    }
    match (a, b) {
        (Some(x), Some(y)) => is_close(x, y, rtol, atol),
        _ => false,
    }
}

/// Evaluate `signal` on full data and in parallel on truncated prefixes via `rayon`.
///
/// Mirrors `btverify.lookahead.check_lookahead`:
/// - Verifies length matches input length.
/// - Runs `signal(data)` twice to reject non-deterministic signals.
/// - Evaluates up to `max_cuts` evenly spaced truncation points (always including `n - 1`).
pub fn check_lookahead<T, F>(
    signal: F,
    data: &[T],
    cuts: Option<&[usize]>,
    max_cuts: usize,
    rtol: f64,
    atol: f64,
) -> Result<LookaheadReport, BtVerifyError>
where
    T: Sync,
    F: Fn(&[T]) -> Vec<Option<f64>> + Sync,
{
    let n = data.len();
    if n < 2 {
        return Err(BtVerifyError::Validation(
            "데이터가 두 개 이상 필요합니다".to_string(),
        ));
    }

    let full = signal(data);
    if full.len() != n {
        return Err(BtVerifyError::Validation(format!(
            "신호 길이({})가 데이터 길이({n})와 다릅니다",
            full.len()
        )));
    }
    let again = signal(data);
    if again.len() != n {
        return Err(BtVerifyError::Validation(format!(
            "신호 길이({})가 데이터 길이({n})와 다릅니다",
            again.len()
        )));
    }
    if full
        .iter()
        .zip(again.iter())
        .any(|(&a, &b)| !same_opt(a, b, rtol, atol))
    {
        return Err(BtVerifyError::Validation(
            "같은 데이터인데 결과가 달라집니다. 난수 씨앗을 고정하세요".to_string(),
        ));
    }

    let cut_points: Vec<usize> = match cuts {
        None => {
            if max_cuts < 1 {
                return Err(BtVerifyError::Validation(
                    "max_cuts는 1 이상이어야 합니다".to_string(),
                ));
            }
            let count = max_cuts.min(n - 1);
            let mut set = BTreeSet::new();
            for i in 0..count {
                set.insert(n - 1 - (i * (n - 1)) / count);
            }
            set.into_iter().collect()
        }
        Some(slice) => {
            if slice.is_empty() || slice.iter().any(|&c| c < 1 || c >= n) {
                return Err(BtVerifyError::Validation(format!(
                    "자르는 지점은 1 이상 {} 이하여야 합니다",
                    n - 1
                )));
            }
            slice.to_vec()
        }
    };

    // Run each cut evaluation in parallel with rayon, preserving cut order.
    let results: Result<Vec<(usize, Option<Leak>)>, BtVerifyError> = cut_points
        .par_iter()
        .map(|&cut| {
            let part = signal(&data[..cut]);
            if part.len() != cut {
                return Err(BtVerifyError::Validation(format!(
                    "신호 길이({})가 데이터 길이({cut})와 다릅니다",
                    part.len()
                )));
            }
            let mut compared = 0usize;
            let mut found: Option<Leak> = None;
            for (i, (&a, &b)) in full.iter().take(cut).zip(part.iter()).enumerate() {
                if is_missing(a) && is_missing(b) {
                    continue;
                }
                compared += 1;
                if found.is_none() && !same_opt(a, b, rtol, atol) {
                    found = Some(Leak {
                        index: i,
                        cut,
                        full: a,
                        truncated: b,
                    });
                }
            }
            Ok((compared, found))
        })
        .collect();

    let per_cut = results?;
    let mut values_compared = 0usize;
    let mut leaks = Vec::new();
    for (cmp, leak) in per_cut {
        values_compared += cmp;
        if let Some(l) = leak {
            leaks.push(l);
        }
    }

    Ok(LookaheadReport {
        cuts_tested: cut_points.len(),
        values_compared,
        leaks,
    })
}
