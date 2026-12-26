import pytest

from btverify import check_prices
from btverify.cli import main


def row(d, o, h, lo, c, v="10"):
    return {"date": d, "open": o, "high": h, "low": lo, "close": c, "volume": v}


def test_clean_data():
    assert check_prices([row("2026-01-02", "10", "12", "9", "11"), row("2026-01-05", "11", "12", "10", "11", "0")]) == []


@pytest.mark.parametrize(
    ("bad", "message"),
    [
        (row("2026-01-02", "11", "12", "10", "11"), "날짜가 같음"),
        (row("2026-01-01", "11", "12", "10", "11"), "거꾸로"),
        (row("2026-03-02", "11", "12", "10", "11"), "비어 있음"),
        (row("2026-01-05", "11", "12", "10", ""), "비어 있음"),
        (row("2026-01-05", "11", "12", "10", "x"), "숫자가 아님"),
        (row("2026-01-05", "11", "12", "0", "11"), "0 이하"),
        (row("2026-01-05", "11", "9", "10", "11"), "저가보다 낮음"),
        (row("2026-01-05", "11", "12", "10", "13"), "벗어남"),
        (row("2026-01-05", "110", "120", "100", "110"), "변동"),
        (row("2026-01-05", "11", "12", "10", "11", "-1"), "음수"),
        (row("어제", "11", "12", "10", "11"), "읽을 수 없음"),
    ],
)
def test_finds_problem(bad, message):
    issues = check_prices([row("2026-01-02", "10", "12", "9", "11"), bad])
    assert any(message in i.message for i in issues)


def test_cli(tmp_path):
    f = tmp_path / "p.csv"
    f.write_text("date,SPY\n2026-01-02,100\n2026-01-05,101\n", encoding="utf-8")
    assert main(["prices", str(f)]) == 0
    f.write_text("date,SPY\n2026-01-02,100\n2026-01-05,10\n", encoding="utf-8")
    assert main(["prices", str(f)]) == 1
    f.write_text("", encoding="utf-8")
    assert main(["prices", str(f)]) == 2
