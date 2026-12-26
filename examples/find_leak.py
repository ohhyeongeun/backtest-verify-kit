"""미래를 보는 신호와 보지 않는 신호를 나란히 검사하는 예제."""

from btverify import check_lookahead

prices = [100 + (i * 37 % 11) + i * 0.1 for i in range(200)]


def normalized_by_whole_period(xs):
    return [x / max(xs) for x in xs]  # 아직 오지 않은 최고가까지 쓴다


def normalized_by_past(xs):
    return [x / max(xs[: i + 1]) for i, x in enumerate(xs)]


for signal in (normalized_by_whole_period, normalized_by_past):
    print(signal.__name__)
    print(check_lookahead(signal, prices).to_text(), end="\n\n")
