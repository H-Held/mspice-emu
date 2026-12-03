# Rules for AI agents working in this repository

Binding for every AI tool. Read before changing anything:

1. [docs/WORKFLOW.md](docs/WORKFLOW.md): branches, locks, progress, merge, tests, decisions
2. [docs/PRODUCT_PLAN.md](docs/PRODUCT_PLAN.md): parts, order, boundaries
3. [tickets/README.md](tickets/README.md), and [tickets/BOARD.md](tickets/BOARD.md) **on `dev`**
4. [docs/TESTING.md](docs/TESTING.md)
5. [README.md](README.md), [docs/PLAN.md](docs/PLAN.md)

The protocol is specified in the MSpice repository (`docs/protocol/`, task
SIL-00); never change the message set here without changing it there first.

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
