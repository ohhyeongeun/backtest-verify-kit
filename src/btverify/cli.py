"""명령줄 도구. 종료 코드: 0 통과, 1 문제 발견, 2 입력 오류."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from btverify import __version__
from btverify.prices import check_prices
from btverify.table import compare_csv, read_csv


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="btverify", description="백테스트 결과 검증 도구")
    p.add_argument("--version", action="version", version=__version__)
    sub = p.add_subparsers(dest="command", required=True)

    t = sub.add_parser("table", help="기대 CSV와 실제 CSV 비교")
    t.add_argument("expected")
    t.add_argument("actual")
    t.add_argument("--key", default="", help="행을 맞출 열(쉼표로 구분). 없으면 행 순서")
    t.add_argument("--rtol", type=float, default=1e-9, help="상대 허용 오차")
    t.add_argument("--atol", type=float, default=0.0, help="절대 허용 오차")
    t.add_argument("--html", help="HTML 보고서를 저장할 경로")

    c = sub.add_parser("prices", help="가격 CSV 이상값 검사")
    c.add_argument("file")
    c.add_argument("--date-col", default="date")
    c.add_argument("--max-jump", type=float, default=0.5, help="하루 변동 경고 기준(0.5 = 50%%)")
    c.add_argument("--max-gap-days", type=int, default=10)

    a = p.parse_args(argv)
    try:
        if a.command == "table":
            key = [k.strip() for k in a.key.split(",") if k.strip()]
            report = compare_csv(a.expected, a.actual, key, a.rtol, a.atol)
            print(report.to_text())
            if a.html:
                Path(a.html).write_text(report.to_html(), encoding="utf-8")
            return 0 if report.ok else 1
        issues = check_prices(read_csv(a.file), a.date_col, a.max_jump, a.max_gap_days)
        print(f"문제 {len(issues)}개" if issues else "문제를 찾지 못함")
        for issue in issues[:50]:
            print(f"  {issue}")
        if len(issues) > 50:
            print(f"  ... 외 {len(issues) - 50}개")
        return 1 if issues else 0
    except (OSError, ValueError) as exc:
        print(f"오류: {exc}", file=sys.stderr)
        return 2
