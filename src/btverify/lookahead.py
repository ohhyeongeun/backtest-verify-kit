"""미래 데이터 누출(look-ahead bias) 검사.

t 시점의 신호는 t까지의 데이터만으로 정해져야 한다. 데이터를 t에서 자르고
다시 계산했을 때 t까지의 신호가 바뀌면, 그 함수는 미래를 본 것이다.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import Any


@dataclass(frozen=True)
class Leak:
    index: int  # 값이 달라진 위치
    cut: int  # 이 개수만큼만 보여 줬을 때 드러남
    full: Any
    truncated: Any


@dataclass(frozen=True)
class LookaheadReport:
    cuts_tested: int
    values_compared: int
    leaks: tuple[Leak, ...]

    @property
    def ok(self) -> bool:
        return not self.leaks and self.values_compared > 0

    def to_text(self) -> str:
        if self.ok:
            return f"누출이 발견되지 않음: 자른 지점 {self.cuts_tested}곳, 값 {self.values_compared}개 비교"
        if not self.leaks:
            return "판정 불가: 비교할 유효한 값이 없습니다"
        x = self.leaks[0]
        return (
            f"미래 데이터 누출: 자른 지점 {self.cuts_tested}곳 가운데 {len(self.leaks)}곳에서 값이 바뀜\n"
            f"  첫 사례: {x.index}번째 값이 전체 데이터로는 {x.full!r}, 앞 {x.cut}개만 보면 {x.truncated!r}"
        )


def _head(data: Any, n: int) -> Any:
    return data.iloc[:n] if hasattr(data, "iloc") else data[:n]


def _values(result: Any, n: int) -> list[Any]:
    out = list(result.tolist() if hasattr(result, "tolist") else result)
    if len(out) != n:
        raise ValueError(f"신호 길이({len(out)})가 데이터 길이({n})와 다릅니다")
    return out


def _missing(v: Any) -> bool:
    return v is None or (isinstance(v, float) and math.isnan(v))


def _same(a: Any, b: Any, rtol: float, atol: float) -> bool:
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(_same(x, y, rtol, atol) for x, y in zip(a, b))
    if _missing(a) or _missing(b):
        return _missing(a) and _missing(b)
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return math.isclose(a, b, rel_tol=rtol, abs_tol=atol)
    return bool(a == b)


def check_lookahead(
    signal: Callable[[Any], Sequence[Any]],
    data: Any,
    cuts: Sequence[int] | None = None,
    max_cuts: int = 50,
    rtol: float = 1e-9,
    atol: float = 1e-12,
) -> LookaheadReport:
    """signal(data)를 전체 데이터와 잘린 데이터로 각각 계산해 비교한다.

    data는 list, NumPy 배열, pandas Series/DataFrame처럼 앞에서부터 자를 수 있으면 된다.
    signal은 데이터와 같은 길이를 돌려주고, 같은 입력에 같은 값을 내야 한다.
    """
    n = len(data)
    if n < 2:
        raise ValueError("데이터가 두 개 이상 필요합니다")
    full = _values(signal(data), n)
    again = _values(signal(data), n)
    if any(not _same(a, b, rtol, atol) for a, b in zip(full, again)):
        raise ValueError("같은 데이터인데 결과가 달라집니다. 난수 씨앗을 고정하세요")
    if cuts is None:
        if max_cuts < 1:
            raise ValueError("max_cuts는 1 이상이어야 합니다")
        # 마지막 n-1을 항상 포함해 한 칸짜리 누출도 볼 수 있게 한다.
        count = min(max_cuts, n - 1)
        cuts = sorted({n - 1 - (i * (n - 1)) // count for i in range(count)})
    if not cuts or any(not 1 <= c < n for c in cuts):
        raise ValueError(f"자르는 지점은 1 이상 {n - 1} 이하여야 합니다")

    leaks, compared = [], 0
    for cut in cuts:
        part = _values(signal(_head(data, cut)), cut)
        found = None
        for i, (a, b) in enumerate(zip(full, part)):
            if _missing(a) and _missing(b):
                continue
            compared += 1
            if found is None and not _same(a, b, rtol, atol):
                found = Leak(i, cut, a, b)
        if found:
            leaks.append(found)
    return LookaheadReport(len(cuts), compared, tuple(leaks))
