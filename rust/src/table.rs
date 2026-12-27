//! Cell-by-cell comparison between expected and actual tables / CSV files.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

use crate::BtVerifyError;

/// A single difference found between expected and actual tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Difference {
    /// One of `"값"`, `"빠진 행"`, `"추가된 행"`, `"빠진 열"`, `"추가된 열"`.
    pub kind: String,
    pub key: Vec<String>,
    pub column: String,
    pub expected: String,
    pub actual: String,
}

impl Difference {
    pub fn new(
        kind: impl Into<String>,
        key: Vec<String>,
        column: impl Into<String>,
        expected: impl Into<String>,
        actual: impl Into<String>,
    ) -> Self {
        Self {
            kind: kind.into(),
            key,
            column: column.into(),
            expected: expected.into(),
            actual: actual.into(),
        }
    }
}

/// Result of comparing two tables.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TableReport {
    pub rows_compared: usize,
    pub cells_compared: usize,
    pub differences: Vec<Difference>,
}

impl TableReport {
    pub fn ok(&self) -> bool {
        self.differences.is_empty() && self.rows_compared > 0
    }

    pub fn to_text(&self, limit: usize) -> String {
        let status = if self.ok() { "일치" } else { "불일치" };
        let head = format!(
            "{status}: 행 {}개, 칸 {}개 비교, 차이 {}개",
            self.rows_compared,
            self.cells_compared,
            self.differences.len()
        );
        let mut lines = vec![head];
        if self.rows_compared == 0 {
            lines.push("  겹치는 행이 없어 아무 값도 비교하지 못했습니다".to_string());
        }
        for d in self.differences.iter().take(limit) {
            let where_str = d.key.join(" / ");
            if d.kind == "값" {
                lines.push(format!(
                    "  [{where_str}] {}: 기대 '{}', 실제 '{}'",
                    d.column, d.expected, d.actual
                ));
            } else {
                let target = if !d.column.is_empty() {
                    &d.column
                } else {
                    &where_str
                };
                lines.push(format!("  {}: {target}", d.kind));
            }
        }
        if self.differences.len() > limit && limit > 0 {
            lines.push(format!("  ... 외 {}개", self.differences.len() - limit));
        }
        lines.join("\n")
    }

    /// Standalone HTML report with all values escaped.
    pub fn to_html(&self) -> String {
        let mut rows = String::new();
        for d in &self.differences {
            let key_joined = d.key.join(" / ");
            rows.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&d.kind),
                escape_html(&key_joined),
                escape_html(&d.column),
                escape_html(&d.expected),
                escape_html(&d.actual),
            ));
        }
        let summary_line = self
            .to_text(0)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string();
        format!(
            "<!doctype html><html lang=\"ko\"><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
             <title>표 비교 결과</title><style>body{{font:16px/1.5 system-ui;margin:1.5rem}}\
             table{{border-collapse:collapse}}td,th{{border:1px solid #999;padding:.3rem .6rem;text-align:left}}</style>\
             <h1>표 비교 결과</h1><p>{}</p>\
             <table><thead><tr><th>종류</th><th>행</th><th>열</th><th>기대</th><th>실제</th></tr></thead>\
             <tbody>{rows}</tbody></table></html>",
            escape_html(&summary_line)
        )
    }
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Parse a CSV cell as a floating-point number.
/// Rejects underscores (`"1_000"`) so they are treated as text, matching Python `btverify`.
pub(crate) fn parse_number(text: &str) -> Option<f64> {
    if text.contains('_') {
        return None;
    }
    text.parse::<f64>().ok()
}

/// Python `math.isclose(a, b, rel_tol=rtol, abs_tol=atol)` semantics.
pub(crate) fn is_close(a: f64, b: f64, rtol: f64, atol: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (a - b).abs();
    diff <= (rtol * a.abs().max(b.abs())).max(atol)
}

fn same_cell(a: &str, b: &str, rtol: f64, atol: f64) -> bool {
    if a == b {
        return true;
    }
    let (Some(x), Some(y)) = (parse_number(a), parse_number(b)) else {
        return false;
    };
    if x.is_nan() || y.is_nan() {
        return x.is_nan() && y.is_nan();
    }
    is_close(x, y, rtol, atol)
}

/// A parsed CSV table preserving header order and per-row values.
#[derive(Debug, Clone)]
pub struct RowTable {
    pub headers: Vec<String>,
    pub rows: Vec<RowRecord>,
}

/// A single row from a CSV or in-memory map.
#[derive(Debug, Clone)]
pub struct RowRecord {
    /// Ordered column -> value pairs.
    pub fields: Vec<(String, String)>,
    /// True if the CSV row had a different number of columns than the header.
    pub length_mismatch: bool,
}

impl RowRecord {
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            fields: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
            length_mismatch: false,
        }
    }

    pub fn from_map(map: &BTreeMap<String, String>) -> Self {
        Self {
            fields: map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            length_mismatch: false,
        }
    }

    pub fn get(&self, col: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == col)
            .map(|(_, v)| v.as_str())
    }
}

struct IndexedRows {
    order: Vec<Vec<String>>,
    map: HashMap<Vec<String>, HashMap<String, String>>,
    columns: Vec<String>,
}

fn index_rows(
    rows: &[RowRecord],
    key: &[String],
    label: &str,
) -> Result<IndexedRows, BtVerifyError> {
    let mut order: Vec<Vec<String>> = Vec::with_capacity(rows.len());
    let mut map: HashMap<Vec<String>, HashMap<String, String>> = HashMap::with_capacity(rows.len());
    let mut columns: Vec<String> = Vec::new();
    let mut seen_cols: HashSet<String> = HashSet::new();

    for (i, row) in rows.iter().enumerate() {
        if row.length_mismatch {
            return Err(BtVerifyError::Validation(format!(
                "{label}: {}번째 행의 칸 수가 머리줄과 다릅니다",
                i + 1
            )));
        }
        let mut clean = HashMap::with_capacity(row.fields.len());
        for (c, v) in &row.fields {
            let ck = c.trim().to_string();
            let cv = v.trim().to_string();
            if seen_cols.insert(ck.clone()) {
                columns.push(ck.clone());
            }
            clean.insert(ck, cv);
        }
        let absent: Vec<&str> = key
            .iter()
            .filter(|k| !clean.contains_key(k.as_str()))
            .map(|s| s.as_str())
            .collect();
        if !absent.is_empty() {
            return Err(BtVerifyError::Validation(format!(
                "{label}: 키 열이 없습니다: {}",
                absent.join(", ")
            )));
        }
        let k: Vec<String> = if key.is_empty() {
            vec![format!("{}행", i + 1)]
        } else {
            key.iter().map(|c| clean[c].clone()).collect()
        };
        if map.contains_key(&k) {
            return Err(BtVerifyError::Validation(format!(
                "{label}: 키가 겹칩니다: {}",
                k.join(" / ")
            )));
        }
        order.push(k.clone());
        map.insert(k, clean);
    }

    Ok(IndexedRows {
        order,
        map,
        columns,
    })
}

/// Compare two sets of rows, matching by `key` columns (or row order if `key` is empty).
pub fn compare_rows(
    expected: &[RowRecord],
    actual: &[RowRecord],
    key: &[String],
    rtol: f64,
    atol: f64,
) -> Result<TableReport, BtVerifyError> {
    if !(rtol >= 0.0 && atol >= 0.0) {
        return Err(BtVerifyError::Validation(
            "허용 오차는 0 이상이어야 합니다".to_string(),
        ));
    }

    let exp = index_rows(expected, key, "기대 표")?;
    let act = index_rows(actual, key, "실제 표")?;
    let mut report = TableReport::default();

    let ecols_set: HashSet<&str> = exp.columns.iter().map(|s| s.as_str()).collect();
    let acols_set: HashSet<&str> = act.columns.iter().map(|s| s.as_str()).collect();
    let key_set: HashSet<&str> = key.iter().map(|s| s.as_str()).collect();

    if !exp.map.is_empty() && !act.map.is_empty() {
        for c in &exp.columns {
            if !acols_set.contains(c.as_str()) {
                report
                    .differences
                    .push(Difference::new("빠진 열", vec![], c, "", ""));
            }
        }
        for c in &act.columns {
            if !ecols_set.contains(c.as_str()) {
                report
                    .differences
                    .push(Difference::new("추가된 열", vec![], c, "", ""));
            }
        }
    }

    let shared: Vec<&str> = exp
        .columns
        .iter()
        .map(|s| s.as_str())
        .filter(|c| acols_set.contains(c) && !key_set.contains(c))
        .collect();

    for k in &exp.order {
        let exp_row = &exp.map[k];
        let Some(act_row) = act.map.get(k) else {
            report
                .differences
                .push(Difference::new("빠진 행", k.clone(), "", "", ""));
            continue;
        };
        report.rows_compared += 1;
        for &c in &shared {
            report.cells_compared += 1;
            let a = exp_row.get(c).map(|s| s.as_str()).unwrap_or("");
            let b = act_row.get(c).map(|s| s.as_str()).unwrap_or("");
            if !same_cell(a, b, rtol, atol) {
                report
                    .differences
                    .push(Difference::new("값", k.clone(), c, a, b));
            }
        }
    }

    for k in &act.order {
        if !exp.map.contains_key(k) {
            report
                .differences
                .push(Difference::new("추가된 행", k.clone(), "", "", ""));
        }
    }

    Ok(report)
}

/// Read a UTF-8 (with optional UTF-8 BOM) CSV file into rows, preserving field mismatch metadata.
pub fn read_csv(path: impl AsRef<Path>) -> Result<Vec<RowRecord>, BtVerifyError> {
    let path_ref = path.as_ref();
    let mut raw = String::new();
    File::open(path_ref)?.read_to_string(&mut raw)?;
    // Strip UTF-8 BOM if present (matching Python encoding="utf-8-sig")
    let content = raw.strip_prefix('\u{feff}').unwrap_or(&raw);

    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .from_reader(content.as_bytes());

    let mut records = rdr.records();
    let Some(first_res) = records.next() else {
        return Err(BtVerifyError::Validation(format!(
            "빈 파일입니다: {}",
            path_ref.display()
        )));
    };
    let header_rec = first_res?;
    let header: Vec<String> = header_rec.iter().map(|s| s.trim().to_string()).collect();
    if header.is_empty() {
        return Err(BtVerifyError::Validation(format!(
            "빈 파일입니다: {}",
            path_ref.display()
        )));
    }
    let unique: HashSet<&str> = header.iter().map(|s| s.as_str()).collect();
    if unique.len() != header.len() {
        return Err(BtVerifyError::Validation(format!(
            "열 이름이 겹칩니다: {}",
            path_ref.display()
        )));
    }

    let mut out = Vec::new();
    for rec_res in records {
        let rec = rec_res?;
        let length_mismatch = rec.len() != header.len();
        let mut fields = Vec::with_capacity(header.len());
        for (i, h) in header.iter().enumerate() {
            let val = rec.get(i).unwrap_or("").to_string();
            fields.push((h.clone(), val));
        }
        out.push(RowRecord {
            fields,
            length_mismatch,
        });
    }

    Ok(out)
}

/// Compare two CSV files by optional key columns and numeric tolerances.
pub fn compare_csv(
    expected: impl AsRef<Path>,
    actual: impl AsRef<Path>,
    key: &[String],
    rtol: f64,
    atol: f64,
) -> Result<TableReport, BtVerifyError> {
    let exp = read_csv(expected)?;
    let act = read_csv(actual)?;
    compare_rows(&exp, &act, key, rtol, atol)
}
