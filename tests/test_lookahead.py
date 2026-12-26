import pytest

from btverify import check_lookahead

DATA = [100 + (i * 37 % 11) + i * 0.1 for i in range(120)]


def sma(xs, n=5):
    return [None if i < n - 1 else sum(xs[i - n + 1 : i + 1]) / n for i in range(len(xs))]


def test_causal_signal_passes():
    r = check_lookahead(sma, DATA)
    assert r.ok and r.cuts_tested == 50


@pytest.mark.parametrize(
    "leaky",
    [
        lambda xs: [x / max(xs) for x in xs],  # 전체 최댓값으로 정규화
        lambda xs: [xs[i + 1] - x if i + 1 < len(xs) else 0.0 for i, x in enumerate(xs)],  # 다음 값
        lambda xs: [x - sum(xs) / len(xs) for x in xs],  # 전체 평균
        lambda xs: [sum(xs[max(0, i - 2) : i + 3]) / len(xs[max(0, i - 2) : i + 3]) for i in range(len(xs))],  # 가운데 평균
        lambda xs: [xs[i + 1] if i + 1 < len(xs) else None for i in range(len(xs))],  # shift(-1)
    ],
)
def test_common_leaks_are_found(leaky):
    r = check_lookahead(leaky, DATA)
    assert r.leaks and not r.ok


def test_all_missing_is_not_a_pass():
    assert not check_lookahead(lambda xs: [None] * len(xs), DATA).ok


def test_rejects_wrong_length_random_and_bad_cuts():
    import random

    with pytest.raises(ValueError, match="길이"):
        check_lookahead(lambda xs: xs[1:], DATA)
    with pytest.raises(ValueError, match="난수"):
        check_lookahead(lambda xs: [random.random() for _ in xs], DATA)
    with pytest.raises(ValueError, match="자르는 지점"):
        check_lookahead(sma, DATA, cuts=[120])


def test_pandas_and_numpy_inputs():
    pd = pytest.importorskip("pandas")
    s = pd.Series(DATA)
    assert check_lookahead(lambda x: x.rolling(5).mean(), s).ok
    assert check_lookahead(lambda x: x.shift(-1), s).leaks
    assert check_lookahead(lambda df: df["p"].pct_change(), s.to_frame("p")).ok
    assert check_lookahead(lambda x: x / x.max(), s.to_numpy()).leaks
