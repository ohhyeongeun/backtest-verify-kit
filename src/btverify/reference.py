"""GS Quant을 독립 기준으로 지표를 대조한다(선택 설치).

계정이나 네트워크가 필요 없는 gs_quant.timeseries 함수만 쓴다.
"""

from __future__ import annotations

import math
from collections.abc import Sequence
from datetime import date, timedelta

from btverify.table import TableReport, compare_rows

INDICATORS = ("returns", "sma", "bollinger_upper", "bollinger_lower", "macd", "rsi", "volatility")


def reference(name: str, prices: Sequence[float], window: int = 20) -> list[float]:
    """GS Quant 값. 창이 다 차지 않은 앞부분은 NaN으로 채운다. 변동성은 0.2 = 20%."""
    if name not in INDICATORS:
        raise ValueError(f"모르는 지표: {name}. 가능한 값: {', '.join(INDICATORS)}")
    try:
        import gs_quant.timeseries as ts
        import pandas as pd
    except ImportError as exc:
        raise RuntimeError('GS Quant이 필요합니다: pip install --only-binary=:all: "gs-quant==2.5.1"') from exc

    days, day = [], date(2000, 1, 3)
    while len(days) < len(prices):
        if day.weekday() < 5:
            days.append(day)
        day += timedelta(days=1)
    s = pd.Series([float(p) for p in prices], index=days)
    w = ts.Window(window, 0)
    first = window - 1
    if name == "returns":
        out, first = ts.returns(s, 1), 1
    elif name == "sma":
        out = ts.moving_average(s, w)
    elif name.startswith("bollinger"):
        out = ts.bollinger_bands(s, w, 2).iloc[:, 1 if name.endswith("upper") else 0]
    elif name == "macd":
        out, first = ts.macd(s, 12, 26, 1), 0
    elif name == "rsi":
        out, first = ts.relative_strength_index(s, window), window
    else:
        out, first = ts.volatility(s, w) / 100, window
    values = [float(v) for v in out.reindex(days)]
    return [v if i >= first else math.nan for i, v in enumerate(values)]


def crosscheck(
    name: str,
    prices: Sequence[float],
    ours: Sequence[float],
    window: int = 20,
    skip: int = 0,
    rtol: float = 1e-9,
    atol: float = 1e-9,
) -> TableReport:
    """우리 값과 GS Quant 값을 비교한다. 둘 다 있는 구간만 보며 앞의 skip개는 건너뛴다."""
    if len(ours) != len(prices):
        raise ValueError(f"지표 길이({len(ours)})가 가격 길이({len(prices)})와 다릅니다")
    pairs = [
        (i, r, float(o))
        for i, (r, o) in enumerate(zip(reference(name, prices, window), ours))
        if i >= skip and not math.isnan(r) and o is not None and not math.isnan(float(o))
    ]
    return compare_rows(
        [{"위치": i, name: r} for i, r, _ in pairs], [{"위치": i, name: o} for i, _, o in pairs], ["위치"], rtol, atol
    )
