"""백테스트에 넣기 전 가격 CSV의 흔한 오류를 찾는다."""

from __future__ import annotations

import math
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from datetime import date

from btverify.table import _number


@dataclass(frozen=True)
class Issue:
    row: int  # 머리줄을 뺀 1부터 시작하는 행 번호
    column: str
    message: str

    def __str__(self) -> str:
        return f"{self.row}행 {self.column}: {self.message}"


def check_prices(
    rows: Iterable[Mapping[str, str]],
    date_col: str = "date",
    max_jump: float = 0.5,
    max_gap_days: int = 10,
) -> list[Issue]:
    """날짜 열 하나와 가격 열 여러 개로 된 표를 검사한다(volume 열은 0을 허용)."""
    if max_jump <= 0 or max_gap_days < 1:
        raise ValueError("max_jump는 0보다 크고 max_gap_days는 1 이상이어야 합니다")
    rows = list(rows)
    if not rows:
        raise ValueError("행이 없습니다")
    if date_col not in rows[0]:
        raise ValueError(f"날짜 열이 없습니다: {date_col}")
    issues: list[Issue] = []
    last_day: date | None = None
    last_price: dict[str, float] = {}
    for i, row in enumerate(rows, 1):
        if None in row or any(v is None for v in row.values()):
            issues.append(Issue(i, "행", "칸 수가 머리줄과 다름"))
            continue
        try:
            day = date.fromisoformat(row[date_col].strip()[:10])
        except ValueError:
            issues.append(Issue(i, date_col, f"날짜를 읽을 수 없음: {row[date_col]!r}"))
        else:
            if last_day is not None:
                if day == last_day:
                    issues.append(Issue(i, date_col, "앞 행과 날짜가 같음"))
                elif day < last_day:
                    issues.append(Issue(i, date_col, "날짜가 거꾸로 감"))
                elif (day - last_day).days > max_gap_days:
                    issues.append(Issue(i, date_col, f"{(day - last_day).days}일이 비어 있음"))
            last_day = day
        got: dict[str, float] = {}
        for col, raw in row.items():
            if col == date_col:
                continue
            value = _number(raw.strip())
            if value is None or not math.isfinite(value):
                issues.append(Issue(i, col, "값이 비어 있음" if not raw.strip() else f"숫자가 아님: {raw!r}"))
                continue
            got[col.lower()] = value
            if col.lower() == "volume":
                if value < 0:
                    issues.append(Issue(i, col, "거래량이 음수"))
                continue
            if value <= 0:
                issues.append(Issue(i, col, f"가격이 0 이하: {value:g}"))
                continue
            before = last_price.get(col)
            if before is not None and abs(value / before - 1) > max_jump:
                issues.append(Issue(i, col, f"하루에 {value / before - 1:+.0%} 변동 (분할·오타 확인)"))
            last_price[col] = value
        if "high" in got and "low" in got:
            if got["high"] < got["low"]:
                issues.append(Issue(i, "high", "고가가 저가보다 낮음"))
            else:
                for c in ("open", "close"):
                    if c in got and not got["low"] <= got[c] <= got["high"]:
                        issues.append(Issue(i, c, "저가와 고가 범위를 벗어남"))
    return issues
