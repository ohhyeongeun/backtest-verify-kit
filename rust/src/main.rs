//! CLI entry point for `btverify`.
//! Exit codes: 0 = pass, 1 = mismatch/issues found, 2 = input/IO error.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use btverify::prices::check_prices;
use btverify::reference::crosscheck;
use btverify::table::{compare_csv, read_csv};
use btverify::{BtVerifyError, VERSION};

#[derive(Parser)]
#[command(
    name = "btverify",
    version = VERSION,
    about = "백테스트 결과 검증 도구 (Rust CLI)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 기대 CSV와 실제 CSV 비교
    Table {
        expected: PathBuf,
        actual: PathBuf,
        /// 행을 맞출 열(쉼표로 구분). 없으면 행 순서
        #[arg(long, default_value = "")]
        key: String,
        /// 상대 허용 오차
        #[arg(long, default_value_t = 1e-9)]
        rtol: f64,
        /// 절대 허용 오차
        #[arg(long, default_value_t = 0.0)]
        atol: f64,
        /// HTML 보고서를 저장할 경로
        #[arg(long)]
        html: Option<PathBuf>,
        /// JSON 형식으로 출력
        #[arg(long)]
        json: bool,
    },
    /// 가격 CSV 이상값 검사
    Prices {
        file: PathBuf,
        #[arg(long = "date-col", default_value = "date")]
        date_col: String,
        /// 하루 변동 경고 기준(0.5 = 50%)
        #[arg(long = "max-jump", default_value_t = 0.5)]
        max_jump: f64,
        #[arg(long = "max-gap-days", default_value_t = 10)]
        max_gap_days: i64,
        /// JSON 형식으로 출력
        #[arg(long)]
        json: bool,
    },
    /// 독립 기준 지표와 CSV 값 대조
    Reference {
        /// 지표 이름 (returns, sma, bollinger_upper, bollinger_lower, macd, rsi, volatility)
        indicator: String,
        /// 가격 CSV 경로
        prices_file: PathBuf,
        /// 비교할 지표 값 CSV 경로
        ours_file: PathBuf,
        #[arg(long = "price-col", default_value = "close")]
        price_col: String,
        #[arg(long = "value-col", default_value = "value")]
        value_col: String,
        #[arg(long, default_value_t = 20)]
        window: usize,
        #[arg(long, default_value_t = 0)]
        skip: usize,
        #[arg(long, default_value_t = 1e-9)]
        rtol: f64,
        #[arg(long, default_value_t = 1e-9)]
        atol: f64,
        #[arg(long)]
        json: bool,
    },
}

fn read_numeric_column(path: &PathBuf, col: &str) -> Result<Vec<f64>, BtVerifyError> {
    let rows = read_csv(path)?;
    let mut out = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let Some(raw) = row.get(col) else {
            return Err(BtVerifyError::Validation(format!(
                "열이 없습니다: {col} ({})",
                path.display()
            )));
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("nan") {
            out.push(f64::NAN);
        } else {
            let val: f64 = trimmed.parse().map_err(|_| {
                BtVerifyError::Validation(format!(
                    "{}행 {col}: 숫자가 아님: '{raw}'",
                    idx + 1
                ))
            })?;
            out.push(val);
        }
    }
    Ok(out)
}

fn run(cli: Cli) -> Result<u8, BtVerifyError> {
    match cli.command {
        Commands::Table {
            expected,
            actual,
            key,
            rtol,
            atol,
            html,
            json,
        } => {
            let keys: Vec<String> = key
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let report = compare_csv(&expected, &actual, &keys, rtol, atol)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report)
                        .map_err(|e| BtVerifyError::Validation(e.to_string()))?
                );
            } else {
                println!("{}", report.to_text(20));
            }
            if let Some(html_path) = html {
                fs::write(html_path, report.to_html())?;
            }
            Ok(if report.ok() { 0 } else { 1 })
        }
        Commands::Prices {
            file,
            date_col,
            max_jump,
            max_gap_days,
            json,
        } => {
            let rows = read_csv(&file)?;
            let issues = check_prices(&rows, &date_col, max_jump, max_gap_days)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&issues)
                        .map_err(|e| BtVerifyError::Validation(e.to_string()))?
                );
            } else if issues.is_empty() {
                println!("문제를 찾지 못함");
            } else {
                println!("문제 {}개", issues.len());
                for issue in issues.iter().take(50) {
                    println!("  {issue}");
                }
                if issues.len() > 50 {
                    println!("  ... 외 {}개", issues.len() - 50);
                }
            }
            Ok(if issues.is_empty() { 0 } else { 1 })
        }
        Commands::Reference {
            indicator,
            prices_file,
            ours_file,
            price_col,
            value_col,
            window,
            skip,
            rtol,
            atol,
            json,
        } => {
            let prices = read_numeric_column(&prices_file, &price_col)?;
            let ours = read_numeric_column(&ours_file, &value_col)?;
            let report = crosscheck(&indicator, &prices, &ours, window, skip, rtol, atol)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report)
                        .map_err(|e| BtVerifyError::Validation(e.to_string()))?
                );
            } else {
                println!("{}", report.to_text(20));
            }
            Ok(if report.ok() { 0 } else { 1 })
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("오류: {err}");
            ExitCode::from(2)
        }
    }
}
