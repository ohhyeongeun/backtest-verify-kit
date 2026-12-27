//! Price CSV sanity checks before running a backtest.

use std::collections::HashMap;
use std::fmt;

use serde::Serialize;

use crate::table::{parse_number, RowRecord};
use crate::BtVerifyError;

/// A single anomaly detected in price data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// 1-based data row number (excluding header).
    pub row: usize,
    pub column: String,
    pub message: String,
}

impl Issue {
    pub fn new(row: usize, column: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            row,
            column: column.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}행 {}: {}", self.row, self.column, self.message)
    }
}

/// Minimal Gregorian calendar date (`YYYY-MM-DD`) supporting exact day differences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SimpleDate {
    days_since_epoch: i64,
}

impl SimpleDate {
    fn parse_iso(s: &str) -> Option<Self> {
        let trimmed = s.trim();
        let prefix = trimmed.get(..10)?;
        let bytes = prefix.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let year: i32 = prefix[0..4].parse().ok()?;
        let month: u32 = prefix[5..7].parse().ok()?;
        let day: u32 = prefix[8..10].parse().ok()?;

        if !(1..=12).contains(&month) || day < 1 {
            return None;
        }
        let max_day = days_in_month(year, month);
        if day > max_day {
            return None;
        }
        Some(Self {
            days_since_epoch: days_from_civil(year as i64, month as i64, day as i64),
        })
    }

    fn days_since(self, earlier: Self) -> i64 {
        self.days_since_epoch - earlier.days_since_epoch
    }
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant's civil-to-days algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + (day as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

fn format_general(v: f64) -> String {
    if v == 0.0 {
        "0".to_string()
    } else if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// Validate a price table with one date column and one or more price/volume columns.
pub fn check_prices(
    rows: &[RowRecord],
    date_col: &str,
    max_jump: f64,
    max_gap_days: i64,
) -> Result<Vec<Issue>, BtVerifyError> {
    if !(max_jump > 0.0 && max_jump.is_finite()) || max_gap_days < 1 {
        return Err(BtVerifyError::Validation(
            "max_jump는 0보다 크고 max_gap_days는 1 이상이어야 합니다".to_string(),
        ));
    }
    if rows.is_empty() {
        return Err(BtVerifyError::Validation("행이 없습니다".to_string()));
    }
    if rows[0].get(date_col).is_none() {
        return Err(BtVerifyError::Validation(format!(
            "날짜 열이 없습니다: {date_col}"
        )));
    }

    let mut issues = Vec::new();
    let mut last_day: Option<SimpleDate> = None;
    let mut last_price: HashMap<String, f64> = HashMap::new();

    for (idx, row) in rows.iter().enumerate() {
        let row_num = idx + 1;
        if row.length_mismatch {
            issues.push(Issue::new(row_num, "행", "칸 수가 머리줄과 다름"));
            continue;
        }

        let raw_date = row.get(date_col).unwrap_or("");
        match SimpleDate::parse_iso(raw_date) {
            None => {
                issues.push(Issue::new(
                    row_num,
                    date_col,
                    format!("날짜를 읽을 수 없음: '{raw_date}'"),
                ));
            }
            Some(day) => {
                if let Some(prev) = last_day {
                    if day == prev {
                        issues.push(Issue::new(row_num, date_col, "앞 행과 날짜가 같음"));
                    } else if day < prev {
                        issues.push(Issue::new(row_num, date_col, "날짜가 거꾸로 감"));
                    } else {
                        let gap = day.days_since(prev);
                        if gap > max_gap_days {
                            issues.push(Issue::new(
                                row_num,
                                date_col,
                                format!("{gap}일이 비어 있음"),
                            ));
                        }
                    }
                }
                last_day = Some(day);
            }
        }

        let mut got: HashMap<String, f64> = HashMap::new();
        for (col, raw) in &row.fields {
            if col == date_col {
                continue;
            }
            let trimmed = raw.trim();
            let value = parse_number(trimmed);
            match value {
                Some(v) if v.is_finite() => {
                    let col_lower = col.to_lowercase();
                    got.insert(col_lower.clone(), v);
                    if col_lower == "volume" {
                        if v < 0.0 {
                            issues.push(Issue::new(row_num, col.as_str(), "거래량이 음수"));
                        }
                        continue;
                    }
                    if v <= 0.0 {
                        issues.push(Issue::new(
                            row_num,
                            col.as_str(),
                            format!("가격이 0 이하: {}", format_general(v)),
                        ));
                        continue;
                    }
                    if let Some(&before) = last_price.get(col) {
                        let change = v / before - 1.0;
                        if change.abs() > max_jump {
                            let pct = (change * 100.0).round() as i64;
                            let sign = if pct >= 0 { "+" } else { "" };
                            issues.push(Issue::new(
                                row_num,
                                col.as_str(),
                                format!("하루에 {sign}{pct}% 변동 (분할·오타 확인)"),
                            ));
                        }
                    }
                    last_price.insert(col.clone(), v);
                }
                _ => {
                    let msg = if trimmed.is_empty() {
                        "값이 비어 있음".to_string()
                    } else {
                        format!("숫자가 아님: '{raw}'")
                    };
                    issues.push(Issue::new(row_num, col.as_str(), msg));
                }
            }
        }

        if let (Some(&high), Some(&low)) = (got.get("high"), got.get("low")) {
            if high < low {
                issues.push(Issue::new(row_num, "high", "고가가 저가보다 낮음"));
            } else {
                for c in ["open", "close"] {
                    if let Some(&val) = got.get(c) {
                        if !(low <= val && val <= high) {
                            issues.push(Issue::new(row_num, c, "저가와 고가 범위를 벗어남"));
                        }
                    }
                }
            }
        }
    }

    Ok(issues)
}
