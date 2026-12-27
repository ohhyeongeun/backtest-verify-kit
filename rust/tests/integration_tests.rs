use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use btverify::lookahead::check_lookahead;
use btverify::prices::check_prices;
use btverify::reference::{crosscheck, crosscheck_batch};
use btverify::table::{compare_csv, compare_rows, RowRecord};
use tempfile::tempdir;

fn sample_data() -> Vec<f64> {
    (0..120)
        .map(|i| 100.0 + ((i * 37) % 11) as f64 + (i as f64) * 0.1)
        .collect()
}

fn sma(xs: &[f64], n: usize) -> Vec<Option<f64>> {
    (0..xs.len())
        .map(|i| {
            if i + 1 < n {
                None
            } else {
                let sum: f64 = xs[i + 1 - n..=i].iter().sum();
                Some(sum / (n as f64))
            }
        })
        .collect()
}

// ---------- Lookahead tests (mirrors tests/test_lookahead.py) ----------

#[test]
fn test_causal_signal_passes() {
    let data = sample_data();
    let r = check_lookahead(|xs| sma(xs, 5), &data, None, 50, 1e-9, 1e-12).unwrap();
    assert!(r.ok());
    assert_eq!(r.cuts_tested, 50);
}

#[test]
fn test_common_leaks_are_found() {
    let data = sample_data();

    // 1. Normalized by global max
    let r1 = check_lookahead(
        |xs| {
            let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            xs.iter().map(|&x| Some(x / max)).collect()
        },
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap();
    assert!(!r1.leaks.is_empty() && !r1.ok());

    // 2. Next value diff
    let r2 = check_lookahead(
        |xs| {
            (0..xs.len())
                .map(|i| Some(if i + 1 < xs.len() { xs[i + 1] - xs[i] } else { 0.0 }))
                .collect()
        },
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap();
    assert!(!r2.leaks.is_empty() && !r2.ok());

    // 3. Global mean centering
    let r3 = check_lookahead(
        |xs| {
            let mean = xs.iter().sum::<f64>() / (xs.len() as f64);
            xs.iter().map(|&x| Some(x - mean)).collect()
        },
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap();
    assert!(!r3.leaks.is_empty() && !r3.ok());

    // 4. Centered rolling mean
    let r4 = check_lookahead(
        |xs| {
            (0..xs.len())
                .map(|i| {
                    let lo = i.saturating_sub(2);
                    let hi = (i + 3).min(xs.len());
                    let slice = &xs[lo..hi];
                    Some(slice.iter().sum::<f64>() / (slice.len() as f64))
                })
                .collect()
        },
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap();
    assert!(!r4.leaks.is_empty() && !r4.ok());

    // 5. shift(-1)
    let r5 = check_lookahead(
        |xs| {
            (0..xs.len())
                .map(|i| if i + 1 < xs.len() { Some(xs[i + 1]) } else { None })
                .collect()
        },
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap();
    assert!(!r5.leaks.is_empty() && !r5.ok());
}

#[test]
fn test_all_missing_is_not_a_pass() {
    let data = sample_data();
    let r = check_lookahead(|xs| vec![None; xs.len()], &data, None, 50, 1e-9, 1e-12).unwrap();
    assert!(!r.ok());
}

#[test]
fn test_rejects_wrong_length_nondeterministic_and_bad_cuts() {
    let data = sample_data();

    let err_len = check_lookahead(
        |xs| xs[1..].iter().copied().map(Some).collect(),
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap_err();
    assert!(err_len.to_string().contains("길이"));

    let counter = AtomicUsize::new(0);
    let err_rand = check_lookahead(
        |xs| {
            let c = counter.fetch_add(1, Ordering::SeqCst) as f64;
            xs.iter().map(|&x| Some(x + c)).collect()
        },
        &data,
        None,
        50,
        1e-9,
        1e-12,
    )
    .unwrap_err();
    assert!(err_rand.to_string().contains("난수"));

    let err_cuts = check_lookahead(|xs| sma(xs, 5), &data, Some(&[120]), 50, 1e-9, 1e-12).unwrap_err();
    assert!(err_cuts.to_string().contains("자르는 지점"));
}

// ---------- Price tests (mirrors tests/test_prices.py) ----------

fn price_row(d: &str, o: &str, h: &str, lo: &str, c: &str, v: &str) -> RowRecord {
    RowRecord::from_pairs([
        ("date", d),
        ("open", o),
        ("high", h),
        ("low", lo),
        ("close", c),
        ("volume", v),
    ])
}

#[test]
fn test_prices_clean_data() {
    let rows = vec![
        price_row("2026-01-02", "10", "12", "9", "11", "10"),
        price_row("2026-01-05", "11", "12", "10", "11", "0"),
    ];
    assert!(check_prices(&rows, "date", 0.5, 10).unwrap().is_empty());
}

#[test]
fn test_prices_finds_problems() {
    let base = price_row("2026-01-02", "10", "12", "9", "11", "10");
    let cases = vec![
        (price_row("2026-01-02", "11", "12", "10", "11", "10"), "날짜가 같음"),
        (price_row("2026-01-01", "11", "12", "10", "11", "10"), "거꾸로"),
        (price_row("2026-03-02", "11", "12", "10", "11", "10"), "비어 있음"),
        (price_row("2026-01-05", "11", "12", "10", "", "10"), "비어 있음"),
        (price_row("2026-01-05", "11", "12", "10", "x", "10"), "숫자가 아님"),
        (price_row("2026-01-05", "11", "12", "0", "11", "10"), "0 이하"),
        (price_row("2026-01-05", "11", "9", "10", "11", "10"), "저가보다 낮음"),
        (price_row("2026-01-05", "11", "12", "10", "13", "10"), "벗어남"),
        (price_row("2026-01-05", "110", "120", "100", "110", "10"), "변동"),
        (price_row("2026-01-05", "11", "12", "10", "11", "-1"), "음수"),
        (price_row("어제", "11", "12", "10", "11", "10"), "읽을 수 없음"),
    ];
    for (bad, expected_msg) in cases {
        let issues = check_prices(&[base.clone(), bad], "date", 0.5, 10).unwrap();
        assert!(
            issues.iter().any(|i| i.message.contains(expected_msg)),
            "expected '{expected_msg}' in {issues:?}"
        );
    }
}

// ---------- Table tests (mirrors tests/test_table.py) ----------

#[test]
fn test_key_match_ignores_row_order_and_rounding() {
    let a = vec![
        RowRecord::from_pairs([("d", "1"), ("v", "0.1")]),
        RowRecord::from_pairs([("d", "2"), ("v", "5")]),
    ];
    let b = vec![
        RowRecord::from_pairs([("d", "2"), ("v", "5.0")]),
        RowRecord::from_pairs([("d", "1"), ("v", "0.10000000000000001")]),
    ];
    let r = compare_rows(&a, &b, &["d".to_string()], 1e-9, 0.0).unwrap();
    assert!(r.ok());
}

#[test]
fn test_reports_values_rows_and_columns() {
    let a = vec![
        RowRecord::from_pairs([("d", "1"), ("v", "1"), ("x", "1")]),
        RowRecord::from_pairs([("d", "2"), ("v", "2"), ("x", "1")]),
    ];
    let b = vec![
        RowRecord::from_pairs([("d", "1"), ("v", "1.1"), ("y", "1")]),
        RowRecord::from_pairs([("d", "3"), ("v", "2"), ("y", "1")]),
    ];
    let r = compare_rows(&a, &b, &["d".to_string()], 1e-9, 0.0).unwrap();
    let mut kinds: Vec<&str> = r.differences.iter().map(|d| d.kind.as_str()).collect();
    kinds.sort();
    let mut expected = vec!["값", "빠진 행", "추가된 행", "빠진 열", "추가된 열"];
    expected.sort();
    assert_eq!(kinds, expected);
}

#[test]
fn test_nan_blank_and_text_are_not_confused() {
    let r1 = compare_rows(
        &[RowRecord::from_pairs([("v", "nan")])],
        &[RowRecord::from_pairs([("v", "NaN")])],
        &[],
        1e-9,
        0.0,
    )
    .unwrap();
    assert!(r1.ok());

    let r2 = compare_rows(
        &[RowRecord::from_pairs([("v", "nan")])],
        &[RowRecord::from_pairs([("v", "0")])],
        &[],
        1e-9,
        0.0,
    )
    .unwrap();
    assert!(!r2.ok());

    let r3 = compare_rows(
        &[RowRecord::from_pairs([("v", "")])],
        &[RowRecord::from_pairs([("v", "0")])],
        &[],
        1e-9,
        0.0,
    )
    .unwrap();
    assert!(!r3.ok());

    let r4 = compare_rows(
        &[RowRecord::from_pairs([("v", "1_000")])],
        &[RowRecord::from_pairs([("v", "1000")])],
        &[],
        1e-9,
        0.0,
    )
    .unwrap();
    assert!(!r4.ok());
}

#[test]
fn test_empty_tables_never_pass() {
    assert!(!compare_rows(&[], &[], &[], 1e-9, 0.0).unwrap().ok());
}

#[test]
fn test_duplicate_key_and_bad_tolerance_are_errors() {
    let dup = vec![
        RowRecord::from_pairs([("d", "1")]),
        RowRecord::from_pairs([("d", "1")]),
    ];
    let err1 = compare_rows(&dup, &[RowRecord::from_pairs([("d", "1")])], &["d".to_string()], 1e-9, 0.0)
        .unwrap_err();
    assert!(err1.to_string().contains("겹칩니다"));

    let err2 = compare_rows(
        &[RowRecord::from_pairs([("d", "1")])],
        &[RowRecord::from_pairs([("d", "1")])],
        &[],
        f64::NAN,
        0.0,
    )
    .unwrap_err();
    assert!(err2.to_string().contains("허용 오차"));
}

#[test]
fn test_html_escapes_untrusted_cells() {
    let page = compare_rows(
        &[RowRecord::from_pairs([("v", "a")])],
        &[RowRecord::from_pairs([("v", "<img src=x onerror=alert(1)>")])],
        &[],
        1e-9,
        0.0,
    )
    .unwrap()
    .to_html();
    assert!(!page.contains("<img"));
    assert!(page.contains("&lt;img"));
}

// ---------- Reference indicator tests (mirrors tests/test_reference.py) ----------

fn synthetic_prices() -> Vec<f64> {
    (0..400)
        .map(|i| {
            let fi = i as f64;
            let noise = (((i * 7919) % 13) as f64 - 6.0) / 6.0;
            100.0 * (0.0003 * fi + 0.05 * (fi / 7.0).sin() + 0.01 * noise).exp()
        })
        .collect()
}

#[test]
fn test_reference_indicators_and_parallel_crosscheck() {
    let p = synthetic_prices();
    let n = p.len();
    let window = 20usize;

    let mut ret = vec![f64::NAN; n];
    for i in 1..n {
        ret[i] = p[i] / p[i - 1] - 1.0;
    }

    let mut mean = vec![f64::NAN; n];
    let mut sd = vec![f64::NAN; n];
    let mut pstdev = vec![f64::NAN; n];
    for i in (window - 1)..n {
        let s = &p[i + 1 - window..=i];
        let m = s.iter().sum::<f64>() / (window as f64);
        mean[i] = m;
        let ss: f64 = s.iter().map(|&x| (x - m) * (x - m)).sum();
        sd[i] = (ss / ((window - 1) as f64)).sqrt();
        pstdev[i] = (ss / (window as f64)).sqrt();
    }

    let boll_up: Vec<f64> = mean.iter().zip(&sd).map(|(&m, &s)| m + 2.0 * s).collect();
    let boll_lo: Vec<f64> = mean.iter().zip(&sd).map(|(&m, &s)| m - 2.0 * s).collect();

    let ema_fn = |span: usize| {
        let alpha = 2.0 / ((span as f64) + 1.0);
        let mut out = vec![p[0]];
        for &x in &p[1..] {
            let prev = *out.last().unwrap();
            out.push(prev + alpha * (x - prev));
        }
        out
    };
    let macd: Vec<f64> = ema_fn(12)
        .into_iter()
        .zip(ema_fn(26))
        .map(|(a, b)| a - b)
        .collect();

    let mut vol = vec![f64::NAN; n];
    for i in window..n {
        let s = &ret[i + 1 - window..=i];
        let m = s.iter().sum::<f64>() / (window as f64);
        let ss: f64 = s.iter().map(|&x| (x - m) * (x - m)).sum();
        vol[i] = (ss / ((window - 1) as f64)).sqrt() * 252.0_f64.sqrt();
    }

    let batch = crosscheck_batch(
        &p,
        &[
            ("returns", &ret),
            ("sma", &mean),
            ("bollinger_upper", &boll_up),
            ("bollinger_lower", &boll_lo),
            ("macd", &macd),
            ("volatility", &vol),
        ],
        window,
        0,
        1e-9,
        1e-9,
    )
    .unwrap();
    for (name, report) in batch {
        assert!(report.ok(), "{name}: {}", report.to_text(20));
        assert!(report.rows_compared >= 380);
    }

    // Wrong formula (population stdev instead of sample stdev) must be caught
    let wrong: Vec<f64> = mean
        .iter()
        .zip(&pstdev)
        .map(|(&m, &s)| m + 2.0 * s)
        .collect();
    assert!(!crosscheck("bollinger_upper", &p, &wrong, window, 0, 1e-9, 1e-9)
        .unwrap()
        .ok());

    // RSI warmup check
    let rsi_w = 14usize;
    let mut gain = Vec::new();
    let mut loss = Vec::new();
    for i in 1..n {
        gain.push((p[i] - p[i - 1]).max(0.0));
        loss.push((p[i - 1] - p[i]).max(0.0));
    }
    let mut g = gain[..rsi_w].iter().sum::<f64>() / (rsi_w as f64);
    let mut l = loss[..rsi_w].iter().sum::<f64>() / (rsi_w as f64);
    let mut rsi_ours = vec![f64::NAN; rsi_w];
    rsi_ours.push(100.0 - 100.0 / (1.0 + g / l));
    for i in rsi_w..gain.len() {
        g = (g * ((rsi_w - 1) as f64) + gain[i]) / (rsi_w as f64);
        l = (l * ((rsi_w - 1) as f64) + loss[i]) / (rsi_w as f64);
        rsi_ours.push(100.0 - 100.0 / (1.0 + g / l));
    }
    assert!(crosscheck("rsi", &p, &rsi_ours, rsi_w, 300, 1e-6, 1e-9)
        .unwrap()
        .ok());
}

// ---------- CLI integration tests ----------

#[test]
fn test_cli_table_and_prices_exit_codes() {
    let dir = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_btverify");

    // Table CLI tests (including UTF-8 BOM and column count mismatch)
    let a = dir.path().join("a.csv");
    let b = dir.path().join("b.csv");
    let html_out = dir.path().join("r.html");
    fs::write(&a, "\u{feff}d, v\n1,2\n").unwrap();
    fs::write(&b, "d,v\n1,3\n").unwrap();

    let s0 = Command::new(bin)
        .args(["table", a.to_str().unwrap(), a.to_str().unwrap(), "--key", "d"])
        .status()
        .unwrap();
    assert_eq!(s0.code(), Some(0));

    let s1 = Command::new(bin)
        .args([
            "table",
            a.to_str().unwrap(),
            b.to_str().unwrap(),
            "--key",
            "d",
            "--html",
            html_out.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert_eq!(s1.code(), Some(1));
    assert!(html_out.exists());

    let s2 = Command::new(bin)
        .args([
            "table",
            a.to_str().unwrap(),
            dir.path().join("none.csv").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert_eq!(s2.code(), Some(2));

    fs::write(&b, "d,v\n1,2,3\n").unwrap();
    let err = compare_csv(&a, &b, &[], 1e-9, 0.0).unwrap_err();
    assert!(err.to_string().contains("칸 수"));

    // Prices CLI tests
    let p = dir.path().join("p.csv");
    fs::write(&p, "date,SPY\n2026-01-02,100\n2026-01-05,101\n").unwrap();
    assert_eq!(
        Command::new(bin)
            .args(["prices", p.to_str().unwrap()])
            .status()
            .unwrap()
            .code(),
        Some(0)
    );

    fs::write(&p, "date,SPY\n2026-01-02,100\n2026-01-05,10\n").unwrap();
    assert_eq!(
        Command::new(bin)
            .args(["prices", p.to_str().unwrap()])
            .status()
            .unwrap()
            .code(),
        Some(1)
    );

    fs::write(&p, "").unwrap();
    assert_eq!(
        Command::new(bin)
            .args(["prices", p.to_str().unwrap()])
            .status()
            .unwrap()
            .code(),
        Some(2)
    );
}
