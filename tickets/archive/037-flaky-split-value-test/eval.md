# 037 - Test value_split_but_completed_in_time_is_accepted fails on slow runners - Eval

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | review | Read `SUMMARY.md` | cause named with evidence |
| C2 | R2/R3 | positive | 200 runs of the test under load | 200 pass |
| C3 | R3 | negative | 017 partial-frame timeout test | unchanged and passes |
| C4 | R4 | positive | CI on dev | green on Linux, macOS, Windows |
