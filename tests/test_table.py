import pytest

from btverify.cli import main
from btverify.table import compare_csv, compare_rows


def test_key_match_ignores_row_order_and_rounding():
    a = [{"d": "1", "v": "0.1"}, {"d": "2", "v": "5"}]
    b = [{"d": "2", "v": "5.0"}, {"d": "1", "v": "0.10000000000000001"}]
    assert compare_rows(a, b, ["d"]).ok


def test_reports_values_rows_and_columns():
    r = compare_rows([{"d": 1, "v": 1, "x": 1}, {"d": 2, "v": 2, "x": 1}], [{"d": 1, "v": 1.1, "y": 1}, {"d": 3, "v": 2, "y": 1}], ["d"])
    assert sorted(d.kind for d in r.differences) == sorted(["값", "빠진 행", "추가된 행", "빠진 열", "추가된 열"])


def test_nan_blank_and_text_are_not_confused():
    assert compare_rows([{"v": "nan"}], [{"v": "NaN"}]).ok
    assert not compare_rows([{"v": "nan"}], [{"v": "0"}]).ok
    assert not compare_rows([{"v": ""}], [{"v": "0"}]).ok
    assert not compare_rows([{"v": "1_000"}], [{"v": "1000"}]).ok


def test_empty_tables_never_pass():
    assert not compare_rows([], []).ok


def test_duplicate_key_and_bad_tolerance_are_errors():
    with pytest.raises(ValueError, match="겹칩니다"):
        compare_rows([{"d": 1}, {"d": 1}], [{"d": 1}], ["d"])
    with pytest.raises(ValueError, match="허용 오차"):
        compare_rows([{"d": 1}], [{"d": 1}], rtol=float("nan"))


def test_html_escapes_untrusted_cells():
    page = compare_rows([{"v": "a"}], [{"v": "<img src=x onerror=alert(1)>"}]).to_html()
    assert "<img" not in page and "&lt;img" in page


def test_cli_exit_codes(tmp_path, capsys):
    a, b, out = tmp_path / "a.csv", tmp_path / "b.csv", tmp_path / "r.html"
    a.write_text("\ufeffd, v\n1,2\n", encoding="utf-8")
    b.write_text("d,v\n1,3\n", encoding="utf-8")
    assert main(["table", str(a), str(a), "--key", "d"]) == 0
    assert main(["table", str(a), str(b), "--key", "d", "--html", str(out)]) == 1
    assert out.exists()
    assert main(["table", str(a), str(tmp_path / "none.csv")]) == 2
    b.write_text("d,v\n1,2,3\n", encoding="utf-8")
    with pytest.raises(ValueError, match="칸 수"):
        compare_csv(a, b)
