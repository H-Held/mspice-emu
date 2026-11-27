# Rules for AI agents working in this repository

Read this file, [README.md](README.md) and [docs/PLAN.md](docs/PLAN.md) first.
The protocol is specified in the MSpice repository (`docs/protocol/`, task
SIL-00); never change the message set here without changing it there.

## Branches

`main` (stable, maintainers only), `dev` (integration through pull requests),
`stage/<E-number>-<slug>` for work on one stage. Never push to `main` or `dev`
directly, never force-push shared branches.

## Every change

- Positive and negative tests. Protocol errors must give an exact error
  message and must never hang; tests use timeouts.
- Licence per folder (see README). Do not copy code from a GPL-3.0 folder into
  a GPL-2.0-only context.
- Never commit vendor SDKs, ROM images that are not clearly redistributable,
  or anything under ST SLA0044. Download scripts instead.
- English for code, comments, docs and commit messages; commits
  `area: summary` (areas: bridge, qemu, simavr, renode, examples, docs, ci,
  repo), signed off with `git commit -s`.
- Never loosen a timing tolerance to make a test pass.

## Handoff

Keep `handoff/<topic>.md` (not committed) current after every finished step:
state, verified commands with results, open problems, next step.
