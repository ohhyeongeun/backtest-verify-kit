//! High-speed, zero-dependency Rust price CSV validator for `backtest-verify-kit`.
//!
//! Mirrors `btverify.prices.check_prices`:
//! - Duplicate / reversed / excessive-gap ISO dates (`YYYY-MM-DD`)
//! - Empty / non-numeric / non-finite values
//! - Non-positive prices (while allowing volume == 0, rejecting volume < 0)
//! - Single-day jump spikes exceeding `max_jump`
//! - OHLC bounds (`low <= open, close <= high`)

use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub row: usize,
    pub column: String,
    pub message: String,
}

/// Howard Hinnant's civil-from-days inverse: converts `YYYY-MM-DD` to days since 1970-01-01.
pub fn parse_iso_days(s: &str) -> Option<i64> {
    let b = s.trim().as_bytes();
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i64 = std::str::from_utf8(&b[0..4]).ok()?.parse().ok()?;
    let m: i64 = std::str::from_utf8(&b[5..7]).ok()?.parse().ok()?;
    let d: i64 = std::str::from_utf8(&b[8..10]).ok()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn check_prices_csv<R: BufRead>(
    reader: R,
    date_col: &str,
    max_jump: f64,
    max_gap_days: i64,
) -> Result<(usize, Vec<Issue>), String> {
    let mut lines = reader.lines();
    let header_line = lines
        .next()
        .ok_or_else(|| "빈 파일입니다".to_string())?
        .map_err(|e| e.to_string())?;
    let header_clean = header_line.trim_start_matches('\u{feff}');
    let headers: Vec<String> = header_clean.split(',').map(|s| s.trim().to_string()).collect();
    let headers_lower: Vec<String> = headers.iter().map(|s| s.to_ascii_lowercase()).collect();

    let date_idx = headers
        .iter()
        .position(|h| h == date_col)
        .ok_or_else(|| format!("날짜 열이 없습니다: {date_col}"))?;

    let col_open = headers_lower.iter().position(|h| h == "open");
    let col_high = headers_lower.iter().position(|h| h == "high");
    let col_low = headers_lower.iter().position(|h| h == "low");
    let col_close = headers_lower.iter().position(|h| h == "close");
    let is_vol: Vec<bool> = headers_lower.iter().map(|h| h == "volume").collect();

    let mut issues = Vec::new();
    let mut last_day: Option<i64> = None;
    let mut last_price: Vec<Option<f64>> = vec![None; headers.len()];
    let mut row_count = 0usize;

    for (idx, line_res) in lines.enumerate() {
        let row_num = idx + 1;
        let line = line_res.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        row_count += 1;
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() != headers.len() {
            issues.push(Issue {
                row: row_num,
                column: "행".into(),
                message: "칸 수가 머리줄과 다름".into(),
            });
            continue;
        }

        let raw_date = cols[date_idx].trim();
        match parse_iso_days(raw_date) {
            None => issues.push(Issue {
                row: row_num,
                column: headers[date_idx].clone(),
                message: format!("날짜를 읽을 수 없음: {raw_date:?}"),
            }),
            Some(day) => {
                if let Some(prev) = last_day {
                    if day == prev {
                        issues.push(Issue {
                            row: row_num,
                            column: headers[date_idx].clone(),
                            message: "앞 행과 날짜가 같음".into(),
                        });
                    } else if day < prev {
                        issues.push(Issue {
                            row: row_num,
                            column: headers[date_idx].clone(),
                            message: "날짜가 거꾸로 감".into(),
                        });
                    } else if day - prev > max_gap_days {
                        issues.push(Issue {
                            row: row_num,
                            column: headers[date_idx].clone(),
                            message: format!("{}일이 비어 있음", day - prev),
                        });
                    }
                }
                last_day = Some(day);
            }
        }

        let mut vals: Vec<Option<f64>> = vec![None; headers.len()];
        for (c, raw) in cols.iter().enumerate() {
            if c == date_idx {
                continue;
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                issues.push(Issue {
                    row: row_num,
                    column: headers[c].clone(),
                    message: "값이 비어 있음".into(),
                });
                continue;
            }
            if trimmed.contains('_') {
                issues.push(Issue {
                    row: row_num,
                    column: headers[c].clone(),
                    message: format!("숫자가 아님: {trimmed:?}"),
                });
                continue;
            }
            let Ok(v) = trimmed.parse::<f64>() else {
                issues.push(Issue {
                    row: row_num,
                    column: headers[c].clone(),
                    message: format!("숫자가 아님: {trimmed:?}"),
                });
                continue;
            };
            if !v.is_finite() {
                issues.push(Issue {
                    row: row_num,
                    column: headers[c].clone(),
                    message: format!("숫자가 아님: {trimmed:?}"),
                });
                continue;
            }
            vals[c] = Some(v);
            if is_vol[c] {
                if v < 0.0 {
                    issues.push(Issue {
                        row: row_num,
                        column: headers[c].clone(),
                        message: "거래량이 음수".into(),
                    });
                }
                continue;
            }
            if v <= 0.0 {
                issues.push(Issue {
                    row: row_num,
                    column: headers[c].clone(),
                    message: format!("가격이 0 이하: {v}"),
                });
                continue;
            }
            if let Some(prev) = last_price[c] {
                let chg = v / prev - 1.0;
                if chg.abs() > max_jump {
                    issues.push(Issue {
                        row: row_num,
                        column: headers[c].clone(),
                        message: format!("하루에 {:+.0}% 변동 (분할·오타 확인)", chg * 100.0),
                    });
                }
            }
            last_price[c] = Some(v);
        }

        if let (Some(hi_i), Some(lo_i)) = (col_high, col_low) {
            if let (Some(hi), Some(lo)) = (vals[hi_i], vals[lo_i]) {
                if hi < lo {
                    issues.push(Issue {
                        row: row_num,
                        column: "high".into(),
                        message: "고가가 저가보다 낮음".into(),
                    });
                } else {
                    for (name, ci) in [("open", col_open), ("close", col_close)] {
                        if let Some(idx_c) = ci {
                            if let Some(v) = vals[idx_c] {
                                if v < lo || v > hi {
                                    issues.push(Issue {
                                        row: row_num,
                                        column: name.into(),
                                        message: "저가와 고가 범위를 벗어남".into(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok((row_count, issues))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: btverify-rs <prices.csv> [--max-jump 0.5] [--max-gap-days 10]");
        std::process::exit(1);
    }
    let path = &args[0];
    let max_jump: f64 = args
        .iter()
        .position(|a| a == "--max-jump")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.5);
    let max_gap_days: i64 = args
        .iter()
        .position(|a| a == "--max-gap-days")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);

    let file = File::open(path).unwrap_or_else(|e| {
        eprintln!("Failed to open {path}: {e}");
        std::process::exit(1);
    });
    let t0 = Instant::now();
    let (rows, issues) = check_prices_csv(BufReader::with_capacity(64 * 1024, file), "date", max_jump, max_gap_days)
        .unwrap_or_else(|e| {
            eprintln!("Error: {e}");
            std::process::exit(1);
        });
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "btverify-rs: validated {rows} rows in {:.4}s ({:.0} rows/s) -> {} issues",
        dt,
        rows as f64 / dt.max(1e-6),
        issues.len()
    );
    for iss in issues.iter().take(10) {
        println!("  {}행 {}: {}", iss.row, iss.column, iss.message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_detects_ohlc_jump_and_date_errors() {
        let csv = "date,open,high,low,close,volume\n\
                   2026-01-02,100,105,99,104,1000\n\
                   2026-01-02,104,106,101,105,500\n\
                   2026-01-01,105,102,103,104,0\n\
                   2026-01-20,250,260,240,255,-1\n";
        let (rows, issues) = check_prices_csv(Cursor::new(csv), "date", 0.5, 10).unwrap();
        assert_eq!(rows, 4);
        assert!(issues.iter().any(|i| i.message.contains("날짜가 같음")));
        assert!(issues.iter().any(|i| i.message.contains("거꾸로")));
        assert!(issues.iter().any(|i| i.message.contains("고가가 저가보다 낮음")));
        assert!(issues.iter().any(|i| i.message.contains("비어 있음")));
        assert!(issues.iter().any(|i| i.message.contains("거래량이 음수")));
    }
}
