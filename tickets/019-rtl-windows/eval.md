# 019 - RTL on Windows: evaluate two routes - Eval

## Setup

Fresh Windows x64 VM without WSL, MSYS2, Visual Studio or other compilers.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | route A prototype runs `blink.v` with `--clock-hz 50000000` | `led` edges at n x 20000000 ps, 0 ps tolerance, or the failure reason is recorded |
| C2 | R2 | positive | route B prototype, same run | same edges, or the failure reason is recorded |
| C3 | R3 | positive | read the decision file | size, first and repeat run time, licences and duties, user installs, for both routes |
| C4 | R1, R2 | negative | run either prototype on the fresh VM | nothing besides the prototype folder had to be installed |
| C5 | R4 | negative | `git diff dev` | no change outside `decisions/open/` and this ticket folder |

## Required tests

- none on `dev` (no product code).

## Done when

- The decision file is on `dev` and Henry has been asked.
