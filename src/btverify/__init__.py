"""백테스트 결과를 믿어도 되는지 확인하는 작은 검증 도구."""

from btverify.lookahead import Leak, LookaheadReport, check_lookahead
from btverify.prices import Issue, check_prices
from btverify.table import Difference, TableReport, compare_csv, compare_rows

__version__ = "0.1.0"
__all__ = [
    "Difference",
    "Issue",
    "Leak",
    "LookaheadReport",
    "TableReport",
    "check_lookahead",
    "check_prices",
    "compare_csv",
    "compare_rows",
]
