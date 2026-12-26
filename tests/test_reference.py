import itertools
import math
import socket
import statistics

import pytest

from btverify.reference import crosscheck

P = [100 * math.exp(0.0003 * i + 0.05 * math.sin(i / 7) + 0.01 * ((i * 7919) % 13 - 6) / 6) for i in range(400)]


@pytest.fixture(autouse=True)
def gs_without_network(monkeypatch):
    pytest.importorskip("gs_quant")

    def blocked(*args, **kwargs):
        raise AssertionError("네트워크를 쓰면 안 됩니다")

    monkeypatch.setattr(socket.socket, "connect", blocked)
    monkeypatch.setattr(socket, "getaddrinfo", blocked)


def roll(f, xs, n=20):
    return [math.nan if i < n - 1 else f(xs[i - n + 1 : i + 1]) for i in range(len(xs))]


def ema(xs, n):
    out = [xs[0]]
    for x in xs[1:]:
        out.append(out[-1] + 2 / (n + 1) * (x - out[-1]))
    return out


RET = [math.nan] + [b / a - 1 for a, b in itertools.pairwise(P)]


def test_independent_formulas_match():
    mean = roll(statistics.fmean, P)
    sd = roll(statistics.stdev, P)
    vol = [math.nan if i < 20 else statistics.stdev(RET[i - 19 : i + 1]) * 252**0.5 for i in range(len(P))]
    cases = {
        "returns": RET,
        "sma": mean,
        "bollinger_upper": [m + 2 * s for m, s in zip(mean, sd)],
        "bollinger_lower": [m - 2 * s for m, s in zip(mean, sd)],
        "macd": [a - b for a, b in zip(ema(P, 12), ema(P, 26))],
        "volatility": vol,
    }
    for name, ours in cases.items():
        r = crosscheck(name, P, ours)
        assert r.ok, f"{name}: {r.to_text()}"
        assert r.rows_compared >= 380


def test_wrong_formula_is_caught():
    wrong = [m + 2 * s for m, s in zip(roll(statistics.fmean, P), roll(statistics.pstdev, P))]
    assert not crosscheck("bollinger_upper", P, wrong).ok


def test_rsi_after_warmup():
    n, gain, loss = 14, [], []
    for a, b in itertools.pairwise(P):
        gain.append(max(b - a, 0))
        loss.append(max(a - b, 0))
    g, x = sum(gain[:n]) / n, sum(loss[:n]) / n
    out = [math.nan] * n + [100 - 100 / (1 + g / x)]
    for a, b in zip(gain[n:], loss[n:]):
        g, x = (g * (n - 1) + a) / n, (x * (n - 1) + b) / n
        out.append(100 - 100 / (1 + g / x))
    assert crosscheck("rsi", P, out, window=n, skip=300, rtol=1e-6).ok
