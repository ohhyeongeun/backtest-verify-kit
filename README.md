# backtest-verify-kit

백테스트 결과를 믿어도 되는지 확인하는 작은 파이썬 도구입니다. 전략을 만들어 주지는 않고, 이미 만든 계산이 틀리지 않았는지 봅니다.

| 검사 | 찾는 것 |
|---|---|
| `check_lookahead` | 신호가 아직 오지 않은 데이터를 썼는지 |
| `btverify prices` | 가격 CSV의 중복·역순 날짜, 빈 값, 0 이하 가격, 고가·저가 모순, 급변 |
| `btverify table` | 저장해 둔 기대 결과와 새 결과의 차이(허용 오차, HTML 보고서) |
| `crosscheck` | 내 지표 값이 GS Quant 계산과 같은지(선택 설치) |

기본 기능은 파이썬 3.10 이상만 있으면 되고 다른 패키지가 필요 없습니다. 데이터를 밖으로 보내지 않습니다.

## 설치

```bash
pip install git+https://github.com/ohhyeongeun/backtest-verify-kit
```

GS Quant 대조까지 쓰려면:

```bash
pip install "backtest-verify-kit[gs] @ git+https://github.com/ohhyeongeun/backtest-verify-kit"
```

## 미래 데이터 누출 찾기

데이터를 중간에서 자르고 다시 계산합니다. 자르기 전과 값이 다르면 그 신호는 미래를 본 것입니다.

```python
from btverify import check_lookahead

def signal(prices):
    return [p / max(prices) for p in prices]   # 전체 기간 최고가를 씀

print(check_lookahead(signal, prices).to_text())
```

list, NumPy 배열, pandas Series와 DataFrame을 넣을 수 있습니다. 직접 돌려 보려면 `python examples/find_leak.py`.

## CSV 검사

```bash
btverify prices prices.csv --max-jump 0.3
btverify table expected.csv actual.csv --key date,ticker --rtol 1e-6 --html report.html
```

종료 코드는 통과 0, 문제 발견 1, 입력 오류 2라서 GitHub Actions에 바로 넣을 수 있습니다.

## GS Quant과 대조

```python
from btverify.reference import crosscheck

print(crosscheck("sma", prices, my_sma, window=20).to_text())
```

`returns`, `sma`, `bollinger_upper`, `bollinger_lower`, `macd`(12·26 선), `rsi`, `volatility`(연율, 0.2 = 20%)를 지원합니다. 골드만삭스 계정은 필요 없습니다. RSI는 첫 평균을 잡는 방식이 라이브러리마다 달라 `skip=300, rtol=1e-6`처럼 앞부분을 건너뛰고 비교하세요.

## 한계

- 누출이 발견되지 않았다는 것은 검사한 지점에서 값이 바뀌지 않았다는 뜻입니다. 나중에 정정된 재무 자료, 상장폐지 종목이 빠진 목록처럼 데이터 자체에 섞인 미래 정보는 찾지 못합니다.
- GS Quant과 값이 같다는 것은 계산식이 같다는 뜻이지 전략이 돈을 번다는 뜻이 아닙니다.
- 투자 권유가 아닙니다.

## 출처와 라이선스

코드는 [MIT](LICENSE)입니다. 표 비교 기능은 [Tablasco](https://github.com/goldmansachs/tablasco)(Apache-2.0)가 하는 일을 참고해 새로 작성했으며 코드를 가져오지 않았습니다. [GS Quant](https://github.com/goldmansachs/gs-quant)(Apache-2.0)은 포함하지 않고 선택 설치로만 씁니다. 골드만삭스와 관계없는 개인 프로젝트입니다.
