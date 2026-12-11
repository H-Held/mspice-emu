# Endpoint: reject `checkpoint` or implement it

- Ticket: 016
- Asked: 2026-12-11, DennisPockrandt (asked in chat, no file in `open/`)
- Status: closed

## Question

`Endpoint::new` accepts any capability list. With `checkpoint` offered and
agreed, `checkpoint` in `idle` gives `P0008`, although DRAFT allows it. Should
`Endpoint::new` reject `checkpoint` (A), or should the endpoint implement
`checkpoint`/`restore` per DRAFT (B)?

## Why it matters

`Endpoint::new` is a public function of the bridge crate; A changes its
signature to return a `Result`.

## Options

| Option | Consequences |
|---|---|
| A: `Endpoint::new` returns `Result` and rejects `checkpoint` (`EMU029`) | small fix; no adapter offers `checkpoint` today, so nothing changes on the wire |
| B: `checkpoint`/`restore` per DRAFT | needs state snapshots in every adapter; none has them |

## Recommendation

A.

## Blocked

Nothing.

## Can continue

emu#016 with variant A.

## Answer

Henry, 2026-12-11: A (written answer, relayed by Dennis). A clear rejection
is better than a half implementation.
