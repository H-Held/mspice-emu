# 013 - fetch.sh rejects a destination that ends in a slash

- Status: in-progress
- Difficulty: easy (one shell case, test)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 011)
- Locked by: DennisPockrandt
- Base: dev
- Branch: ticket/013-fetch-trailing-slash
- Merge into: dev
- Needs: none
- Related: 011 (finding E1)
- Decision: none
- Version impact: Z

## Goal

`scripts/fetch.sh` accepts `downloads/a/` (pattern `downloads/?*`), while
`fetch.ps1` rejects it with `FETCH003`. Without `downloads/a`: exit 1 with
`FETCH002: download failed` (wrong code). With `downloads/a` present: `mv`
fails ("same file"), the script still prints `downloaded`, exit 0, and only
`downloads/a/.part` is left.

## Requirements

- R1: `fetch.sh <url> <sha> <dest>` with `<dest>` ending in `/` fails with
  `FETCH003` and the same text as other invalid destinations, exit 1, nothing
  downloaded or written.
- R2: Valid destinations behave as before.

## Edge cases and errors

- `downloads/` alone: unchanged (already `FETCH003`).

## Affected areas

- `scripts/fetch.sh`; `tools/hygiene/tests/fetch.rs` (new case).

## Out of scope

- `fetch.ps1` (already correct), other scripts.

## Decisions and assumptions

- 2026-12-08: same behaviour as `fetch.ps1` is the target (assumed).
