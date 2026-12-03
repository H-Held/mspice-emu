# Tickets

Format for all MSpice repositories. Rules for locks, progress, merge and tests:
[docs/WORKFLOW.md](../docs/WORKFLOW.md). Usable without any skill.
**Only the state on `dev` counts.**

## Files

| Path | Content |
|---|---|
| [BOARD.md](BOARD.md) | Overview of all open tickets |
| `NNN-slug/rd.md` | Requirements |
| `NNN-slug/eval.md` | Checks |
| `NNN-slug/LOCK.md` | Exists only while locked. Decides who works on the ticket |
| `NNN-slug/PROGRESS.md` | Only on the ticket branch, until merge |
| `archive/NNN-slug/` | `rd.md`, `eval.md`, `SUMMARY.md` after merge |
| [archive/INDEX.md](archive/INDEX.md) | List of all archived tickets |
| [_template/](_template/) | Templates for all files above |
| [_template/cleanup/](_template/cleanup/) | Fixed cleanup ticket, due every 5 merged tickets. See WORKFLOW.md, "Cleanup ticket" |

Backlog: `docs/TASKS.md` (MSpice), `docs/PLAN.md` (emu, studio). A ticket links
to it, for example `Task: SIL-00`.

## New ticket

1. Copy `rd.md` and `eval.md` from `_template/` to `tickets/NNN-slug/`. The slug
   is short kebab-case.
2. Use the next free number. Search the archive too. Numbers are never reused.
3. Add the board row in the same commit and push to `dev`. The number is
   assigned only after this push succeeded.
4. If the push is rejected, fetch again and renumber if the number is taken.

Ticket complete: status `ready` at once. Exceptions: an important decision is
open, or `Needs` is not fulfilled. Both are `blocked`. Information missing:
`draft`.

Tickets of other repositories: `MSpice#002`, `emu#001`, `studio#001`, `eda#001`.

## Header of `rd.md`

| Field | Meaning |
|---|---|
| `Status` | See below |
| `Difficulty` | `easy`, `medium`, `hard` or `expert`, with reason. Based on size, unclear points, risk of errors. No model names. Take only tickets you can handle |
| `Task` | Backlog ID or `none` |
| `Requested by` | Person who ordered the ticket |
| `Locked by` | Display only. `LOCK.md` decides |
| `Base` | Branch the work starts from. Default `dev` |
| `Branch` | Default `ticket/NNN-slug` |
| `Merge into` | Default `dev` |
| `Needs` | Concrete results that block this ticket, or `none` |
| `Related` | Hint only. Never blocks |
| `Decision` | File in `decisions/`, or `none` |
| `Version impact` | `X`, `Y`, `Z` or `none` |

## `eval.md`

Columns: `# | Req | Kind | Step | Pass when`. Every testable requirement has at
least one `positive` **and** one `negative` check. A ticket without both is not
`ready`. `## Required tests` names the tests to run in addition to all fast
tests. `all` or an empty section: run all tests.

## Status

| Status | Meaning |
|---|---|
| `draft` | Information missing. Do not start |
| `ready` | Complete. Can start when `Needs` is fulfilled and no lock exists |
| `in-progress` | Locked, someone works on it |
| `blocked` | Waits for a result or a decision. Reason on the board |
| `paused` | Stopped on purpose. Reason on the board |
| `failed` | Attempt failed. Reason in `PROGRESS.md` on the ticket branch |
| `done`, `dropped` | Only in the archive |

No `review`: the lock holder runs `eval.md` and merges.

## Avoid waiting

1. Only `Needs` blocks. It names a concrete result. `Related` is only a hint.
2. Same files, same topic or a preferred order do not block. Coordinate through
   `PROGRESS.md` and merge early.
3. No group dependencies such as "003-017". Break a cycle with a small shared
   ticket. If only an interface is needed, it gets its own ticket.
4. `Needs` is fulfilled when the result is in the `Base` of the waiting ticket.
   For a ticket in another repository, the `Merge into` branch of that ticket
   counts. Search the archive too.
5. Check after every merge and at every session start what can start. Set
   tickets whose `Needs` are now fulfilled from `blocked` to `ready`, unless a
   decision is still open. Every waiting ticket is on the board with its reason.

## Board

- Columns: `# | Title | Status | Difficulty | Locked by | Target | Needs`.
- Sections: "Can start now", "Waiting (and why)", "Stale locks", "Open
  decisions", "Test changes".
- Board differs from files: `LOCK.md` wins for locks, `rd.md` for the rest.
- Merge conflict in the ticket table: generate the table again from the files.
  Exception: lock conflicts, see WORKFLOW. Always keep "Test changes".

## Archive

- At merge: `rd.md`, `eval.md` and `SUMMARY.md` move to
  `archive/NNN-slug/`. Set `Status: done` and `Locked by: none`. Add a row to
  the index and remove the board row.
- Dropped ticket: same, with status `dropped`. `SUMMARY.md` gives the reason.
- Lasting knowledge goes into the normal docs. No large logs in the repository.
