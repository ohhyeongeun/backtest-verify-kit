"""기대 표와 실제 표를 칸 단위로 비교한다."""

from __future__ import annotations

import csv
import html
import math
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path


@dataclass(frozen=True)
class Difference:
    kind: str  # "값", "빠진 행", "추가된 행", "빠진 열", "추가된 열"
    key: tuple[str, ...]
    column: str = ""
    expected: str = ""
    actual: str = ""


@dataclass
class TableReport:
    rows_compared: int = 0
    cells_compared: int = 0
    differences: list[Difference] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not self.differences and self.rows_compared > 0

    def to_text(self, limit: int = 20) -> str:
        head = f"{'일치' if self.ok else '불일치'}: 행 {self.rows_compared}개, 칸 {self.cells_compared}개 비교, 차이 {len(self.differences)}개"
        lines = [head]
        if self.rows_compared == 0:
            lines.append("  겹치는 행이 없어 아무 값도 비교하지 못했습니다")
        for d in self.differences[:limit]:
            where = " / ".join(d.key)
            if d.kind == "값":
                lines.append(f"  [{where}] {d.column}: 기대 {d.expected!r}, 실제 {d.actual!r}")
            else:
                lines.append(f"  {d.kind}: {d.column or where}")
        if len(self.differences) > limit:
            lines.append(f"  ... 외 {len(self.differences) - limit}개")
        return "\n".join(lines)

    def to_html(self) -> str:
        """모든 값을 이스케이프한 독립 HTML 보고서 (Zero-JS CSP Hardened)."""
        e = html.escape
        kind_counts = {
            "값": sum(1 for d in self.differences if d.kind == "값"),
            "빠진 행": sum(1 for d in self.differences if d.kind == "빠진 행"),
            "추가된 행": sum(1 for d in self.differences if d.kind == "추가된 행"),
            "열": sum(1 for d in self.differences if d.kind in ("빠진 열", "추가된 열")),
        }

        def _row_cls(kind: str) -> str:
            if kind == "값":
                return "k-val"
            if kind == "빠진 행":
                return "k-miss"
            if kind == "추가된 행":
                return "k-add"
            return "k-col"

        def _delta_badge(exp_s: str, act_s: str) -> str:
            x, y = _number(exp_s), _number(act_s)
            if x is None or y is None or not (math.isfinite(x) and math.isfinite(y)):
                return ""
            diff = y - x
            return f" <span class='delta'>{diff:+.6g}</span>"

        rows = "".join(
            f"<tr class='{_row_cls(d.kind)}'><td><span class='tag {_row_cls(d.kind)}'>{e(d.kind)}</span></td>"
            f"<td class='mono'>{e(' / '.join(d.key))}</td><td class='mono'>{e(d.column)}</td>"
            f"<td class='mono exp'>{e(d.expected)}</td>"
            f"<td class='mono act'>{e(d.actual)}{_delta_badge(d.expected, d.actual) if d.kind == '값' else ''}</td></tr>"
            for d in self.differences
        )
        summary = e(self.to_text(limit=0).splitlines()[0])
        status_cls = "ok" if self.ok else "bad"
        status_txt = "PASS · 일치" if self.ok else f"FAIL · 차이 {len(self.differences):,}건"
        style = (
            ":root{--bg:#f4f7fb;--sf:#fff;--soft:#eef3fa;--ink:#111827;--mute:#5b6b88;--line:#d8e1ef;"
            "--ok:#16a34a;--bad:#dc2626;--warn:#d97706;--acc:#2563eb}"
            "@media(prefers-color-scheme:dark){:root{--bg:#0b1020;--sf:#121a2e;--soft:#192440;"
            "--ink:#e8eefc;--mute:#94a3c4;--line:#253456;--ok:#22c55e;--bad:#f87171;--warn:#fbbf24;--acc:#4f8cff}}"
            "*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);"
            "font:14.5px/1.55 system-ui,'Noto Sans KR',sans-serif}"
            "main{max-width:1080px;margin:0 auto;padding:28px 20px 64px}"
            ".hero{background:var(--sf);border:1px solid var(--line);border-radius:14px;padding:20px 24px;margin-bottom:18px}"
            ".top{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:10px}"
            "h1{margin:0;font-size:22px}.badge{padding:4px 12px;border-radius:999px;font-size:12.5px;font-weight:700}"
            ".badge.ok{background:rgba(22,163,74,.14);color:var(--ok)}.badge.bad{background:rgba(220,38,38,.14);color:var(--bad)}"
            ".kpis{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:10px;margin-top:16px}"
            ".kpi{background:var(--soft);border:1px solid var(--line);border-radius:10px;padding:10px 14px}"
            ".kpi span{display:block;font-size:12px;color:var(--mute)}.kpi b{font-size:20px}"
            ".panel{background:var(--sf);border:1px solid var(--line);border-radius:14px;padding:16px 18px}"
            ".fbox input{position:absolute;opacity:0;pointer-events:none}"
            ".fbar{display:flex;flex-wrap:wrap;gap:8px;margin-bottom:14px}"
            ".fbar label{cursor:pointer;padding:5px 12px;border-radius:999px;font-size:12.5px;font-weight:600;"
            "background:var(--soft);border:1px solid var(--line);color:var(--mute)}"
            "#fa:checked~.fbar label[for=fa],#fv:checked~.fbar label[for=fv],"
            "#fm:checked~.fbar label[for=fm],#fp:checked~.fbar label[for=fp],"
            "#fc:checked~.fbar label[for=fc]{background:var(--acc);color:#fff;border-color:var(--acc)}"
            "#fv:checked~table tbody tr:not(.k-val),#fm:checked~table tbody tr:not(.k-miss),"
            "#fp:checked~table tbody tr:not(.k-add),#fc:checked~table tbody tr:not(.k-col){display:none}"
            "table{border-collapse:collapse;width:100%;font-size:13.5px}"
            "th,td{border-bottom:1px solid var(--line);padding:8px 10px;text-align:left;vertical-align:top}"
            "th{color:var(--mute);font-size:12px;font-weight:600}"
            ".mono{font-family:ui-monospace,Consolas,Menlo,monospace;font-size:12.5px}"
            ".tag{padding:2px 8px;border-radius:999px;font-size:11.5px;font-weight:700}"
            ".tag.k-val{background:rgba(217,119,6,.15);color:var(--warn)}"
            ".tag.k-miss{background:rgba(220,38,38,.14);color:var(--bad)}"
            ".tag.k-add{background:rgba(37,99,235,.14);color:var(--acc)}"
            ".tag.k-col{background:var(--soft);color:var(--mute)}"
            ".delta{display:inline-block;margin-left:6px;padding:1px 6px;border-radius:5px;"
            "background:rgba(220,38,38,.12);color:var(--bad);font-size:11.5px}"
        )
        return (
            '<!doctype html><html lang="ko"><head><meta charset="utf-8">'
            '<meta name="viewport" content="width=device-width,initial-scale=1">'
            '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'">'
            f"<title>표 비교 결과</title><style>{style}</style></head><body><main>"
            f"<header class='hero'><div class='top'><h1>표 비교 검증 보고서</h1>"
            f"<span class='badge {status_cls}'>{status_txt}</span></div>"
            f"<p style='color:var(--mute);margin:8px 0 0'>{summary}</p>"
            f"<div class='kpis'>"
            f"<div class='kpi'><span>비교한 행</span><b>{self.rows_compared:,}</b></div>"
            f"<div class='kpi'><span>비교한 칸</span><b>{self.cells_compared:,}</b></div>"
            f"<div class='kpi'><span>값 차이</span><b>{kind_counts['값']:,}</b></div>"
            f"<div class='kpi'><span>행·열 누락/추가</span><b>{len(self.differences) - kind_counts['값']:,}</b></div>"
            f"</div></header>"
            "<section class='panel'><div class='fbox'>"
            "<input type='radio' name='dk' id='fa' checked>"
            "<input type='radio' name='dk' id='fv'>"
            "<input type='radio' name='dk' id='fm'>"
            "<input type='radio' name='dk' id='fp'>"
            "<input type='radio' name='dk' id='fc'>"
            "<div class='fbar'>"
            f"<label for='fa'>전체 ({len(self.differences)})</label>"
            f"<label for='fv'>값 ({kind_counts['값']})</label>"
            f"<label for='fm'>빠진 행 ({kind_counts['빠진 행']})</label>"
            f"<label for='fp'>추가된 행 ({kind_counts['추가된 행']})</label>"
            f"<label for='fc'>열 차이 ({kind_counts['열']})</label>"
            "</div>"
            "<table><thead><tr><th>종류</th><th>행</th><th>열</th><th>기대</th><th>실제</th></tr></thead>"
            f"<tbody>{rows}</tbody></table></div></section></main></body></html>"
        )


def _number(text: str) -> float | None:
    # 파이썬은 "1_000"도 숫자로 읽지만 CSV에서는 글자로 본다.
    if "_" in text:
        return None
    try:
        return float(text)
    except ValueError:
        return None


def _same(a: str, b: str, rtol: float, atol: float) -> bool:
    if a == b:
        return True
    x, y = _number(a), _number(b)
    if x is None or y is None:
        return False
    if math.isnan(x) or math.isnan(y):
        return math.isnan(x) and math.isnan(y)
    return math.isclose(x, y, rel_tol=rtol, abs_tol=atol)


def _index(rows: Iterable[Mapping[str, object]], key: Sequence[str], label: str) -> dict[tuple[str, ...], dict[str, str]]:
    out: dict[tuple[str, ...], dict[str, str]] = {}
    for i, row in enumerate(rows):
        if None in row or any(v is None for v in row.values()):
            raise ValueError(f"{label}: {i + 1}번째 행의 칸 수가 머리줄과 다릅니다")
        clean = {str(c).strip(): str(v).strip() for c, v in row.items()}
        absent = [c for c in key if c not in clean]
        if absent:
            raise ValueError(f"{label}: 키 열이 없습니다: {', '.join(absent)}")
        k = tuple(clean[c] for c in key) if key else (f"{i + 1}행",)
        if k in out:
            raise ValueError(f"{label}: 키가 겹칩니다: {' / '.join(k)}")
        out[k] = clean
    return out


def compare_rows(
    expected: Iterable[Mapping[str, object]],
    actual: Iterable[Mapping[str, object]],
    key: Sequence[str] = (),
    rtol: float = 1e-9,
    atol: float = 0.0,
) -> TableReport:
    """key로 행을 맞춰 비교한다. key가 없으면 행 순서로 맞춘다."""
    if not (rtol >= 0 and atol >= 0):
        raise ValueError("허용 오차는 0 이상이어야 합니다")
    exp, act = _index(expected, key, "기대 표"), _index(actual, key, "실제 표")
    report = TableReport()
    ecols = list(dict.fromkeys(c for r in exp.values() for c in r))
    acols = list(dict.fromkeys(c for r in act.values() for c in r))
    if exp and act:
        report.differences += [Difference("빠진 열", (), c) for c in ecols if c not in acols]
        report.differences += [Difference("추가된 열", (), c) for c in acols if c not in ecols]
    shared = [c for c in ecols if c in acols and c not in key]
    for k, row in exp.items():
        if k not in act:
            report.differences.append(Difference("빠진 행", k))
            continue
        report.rows_compared += 1
        for c in shared:
            report.cells_compared += 1
            a, b = row.get(c, ""), act[k].get(c, "")
            if not _same(a, b, rtol, atol):
                report.differences.append(Difference("값", k, c, a, b))
    report.differences += [Difference("추가된 행", k) for k in act if k not in exp]
    return report


def read_csv(path: str | Path) -> list[dict[str, str]]:
    with Path(path).open(encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        header = [c.strip() for c in reader.fieldnames or []]
        if not header:
            raise ValueError(f"빈 파일입니다: {path}")
        if len(set(header)) != len(header):
            raise ValueError(f"열 이름이 겹칩니다: {path}")
        reader.fieldnames = header
        return list(reader)


def compare_csv(
    expected: str | Path, actual: str | Path, key: Sequence[str] = (), rtol: float = 1e-9, atol: float = 0.0
) -> TableReport:
    return compare_rows(read_csv(expected), read_csv(actual), key, rtol, atol)
