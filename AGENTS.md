# Rules for AI agents working in this repository

Binding for every AI tool. Read before changing anything:

1. [docs/WORKFLOW.md](docs/WORKFLOW.md): branches, locks, progress, merge, tests, decisions
2. [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md): parts, order, boundaries
3. [tickets/README.md](tickets/README.md), and [tickets/BOARD.md](tickets/BOARD.md) **on `dev`**
4. [docs/TESTING.md](docs/TESTING.md)
5. [README.md](README.md), [docs/PLAN.md](docs/PLAN.md)

The protocol is specified in the MSpice repository (`docs/protocol/`, task
SIL-00); never change the message set here without changing it there first.

## Henry's orders of 2026-12-11

Same text in all four repositories (MSpice, mspice-studio, mspice-emu,
mspice-eda) on their `dev` and `main` branches. Where this section differs
from WORKFLOW.md, this section wins.

### For everyone

- **Parallel work is mandatory.** Work tickets in parallel wherever `Needs`
  allow, in all four repositories at the same time: one agent per ready
  ticket, each in its own worktree, teams for large tickets. Never wait for
  an unrelated ticket. Locks still decide who works on a ticket.
- **Review and optimisation every 5 to 10 merged tickets.** The cleanup ticket
  (WORKFLOW.md, "Cleanup ticket") runs fully automatic: review, refactor,
  performance optimisation without behaviour change (benchmark as in the Rust
  rules), clean up tests. Due after 5 merged tickets. It must be started at the
  latest after 10. It writes a report `docs/reviews/YYYY-MM-DD-NNN-cleanup.md`:
  findings, changes, benchmarks before and after, skipped files, new bug
  tickets. All cleanup limits of WORKFLOW.md stay (no behaviour change, no test
  manipulation).
- **Tests per commit.** On a ticket branch run only the affected and
  sensible tests per commit: changed crates or modules, their dependents, and
  the tests named in the ticket. A full run (all time classes) every 5th
  commit on the branch and always before a merge into `dev` (WORKFLOW.md,
  "Before a merge", stays). CI runs the full set anyway.
- **Questions to Henry in short form.** One question per file or message. At
  most 6 lines: the question, 2 to 4 options with their consequence (one line
  each), the recommendation. Background goes into the ticket or decision file,
  only linked. Place: `decisions/open/` as before.

### Only for Dennis's AI

This subsection applies only to the AI agents that Dennis Pockrandt runs. All
other people and their AIs follow the normal rules.

- **Autonomous.** Work without waiting, with the latest Opus model. Goal: the
  best result for the project. Do not get stuck: when blocked, make a reasoned
  assumption, record it, and continue or take another ticket.
- **Decide critical questions yourself** (architecture, order, cost, approach),
  with a reason recorded under "Decisions" in the ticket's `SUMMARY.md`.
- **Still ask Henry only for:** licence changes and new licence exceptions;
  real breaking changes of a public API, protocol or file format; security or
  privacy risks and possible data loss; loosened tolerances, acceptance limits
  or changed golden data; changes to protected files.
- **Small deviations from a ticket** (texts, names, order, another way to the
  same result): no question. Record them in `SUMMARY.md`.
- **Releases on `main`.** Dennis and his AI may merge `dev` into `main` and set
  the release tag for a release, following `docs/RELEASING.md` in MSpice, only
  after all tests pass. Version 1.0.0 stays Henry's decision. Never force-push,
  never delete a permanent branch.

## Most important rules

Details and exceptions: WORKFLOW.md.

- **Caveman style** for chat **and** files: short, most important first, no
  filler. Never shorten facts, numbers, units, negations. Commands, paths and
  error messages verbatim. Not for legal texts, program output, expected test
  output, quotes, protocol fields. Full sentences for warnings, procedures,
  questions.
- **Lock first, then work.** Lock = `tickets/NNN-slug/LOCK.md` on `dev`. Only
  the holder releases it. Only Henry overrides.
- **Branch** `ticket/NNN-slug` from `dev`, merge back to `dev` yourself with
  `--no-ff`. Ticket fields `Base`, `Branch`, `Merge into` win.
- **`main` and tags:** only Henry, or his AI on his explicit order. Never
  force-push or delete permanent branches (`main`, `dev`).
- **Progress:** `PROGRESS.md` on the ticket branch. Push at least every 30
  minutes of active work. Short `SUMMARY.md` at merge.
- **Cleanup ticket every 5 merged tickets:** review, refactor, clean up code
  and tests, no behaviour change. Whoever merges the 5th ticket creates it from
  `tickets/_template/cleanup/`. Details: WORKFLOW.md, "Cleanup ticket".
- **Assume, record, continue.** Ask Henry only for important decisions, in
  `decisions/open/` on `dev`.
- **Protected files** (this file too): change only with Henry's order or a
  closed decision. List: WORKFLOW.md.
- **No secrets, private data, e-mail addresses or local user paths** in files.

## Every change

- Positive and negative tests. Protocol errors must give an exact error
  message and must never hang; tests use timeouts.
- Never manipulate tests. Never loosen a timing tolerance to make a test pass.
- Licence per folder (see README). Do not copy code from a GPL-3.0 folder into
  a GPL-2.0-only context. `simavr/` code (GPL-3.0) runs as its own program and
  is never linked with QEMU.
- Rust dependencies: no crate that is available only under Apache-2.0, because
  QEMU also contains GPL-2.0-only parts. `ciborium` is therefore blocked.
- No panic on user input. Errors have a stable code and exact text.
- Before every Rust commit: the checks in [docs/TESTING.md](docs/TESTING.md).
- Never commit vendor SDKs, ROM images that are not clearly redistributable,
  or anything under ST SLA0044. Download scripts instead.
- English for code, comments, docs and commit messages; commits
  `area: summary` (areas: bridge, cli, qemu, simavr, renode, examples, docs, ci,
  repo, tickets), signed off with `git commit -s`.
- Add an entry with version impact to CHANGELOG.md.
