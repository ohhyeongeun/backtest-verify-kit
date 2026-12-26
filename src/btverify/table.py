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
        """모든 값을 이스케이프한 독립 HTML 보고서."""
        e = html.escape
        rows = "".join(
            f"<tr><td>{e(d.kind)}</td><td>{e(' / '.join(d.key))}</td><td>{e(d.column)}</td>"
            f"<td>{e(d.expected)}</td><td>{e(d.actual)}</td></tr>"
            for d in self.differences
        )
        summary = e(self.to_text(limit=0).splitlines()[0])
        return (
            '<!doctype html><html lang="ko"><meta charset="utf-8">'
            '<meta name="viewport" content="width=device-width,initial-scale=1">'
            "<title>표 비교 결과</title><style>body{font:16px/1.5 system-ui;margin:1.5rem}"
            "table{border-collapse:collapse}td,th{border:1px solid #999;padding:.3rem .6rem;text-align:left}</style>"
            f"<h1>표 비교 결과</h1><p>{summary}</p>"
            "<table><thead><tr><th>종류</th><th>행</th><th>열</th><th>기대</th><th>실제</th></tr></thead>"
            f"<tbody>{rows}</tbody></table></html>"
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
