# Contributing to mspice-emu

Thanks for taking the time. Issues, ideas and pull requests are all welcome.

## Before you start

- For larger changes, open an issue first so we can agree on the approach.
- Read the [design notes](https://github.com/H-Held/MSpice/blob/main/docs/design/2026-11-27-mspice-design.md) and the
  [plan](docs/PLAN.md).
- Outside contributors: pull request into `dev`. Team members with write access
  and their AIs: tickets and direct merge into `dev`, see
  [docs/WORKFLOW.md](docs/WORKFLOW.md). Only Henry updates `main`.

## Rules for every change

1. **Tests.** Every feature or fix comes with a positive test (valid input,
   expected result) and a negative test (invalid input, exact expected error).
   Commands: [docs/TESTING.md](docs/TESTING.md). Test manipulation is forbidden.
2. **No foreign material we may not redistribute.** Do not add vendor SDKs,
   ROM images that are not clearly redistributable, or files under
   restrictive vendor licences. Respect the licence of each folder.
3. **English** for code, comments, documentation and commit messages.
4. **Commit messages** follow `area: short summary` (for example
   `simavr: add timer1 PWM`), imperative mood, at most 72 characters in
   the first line.
5. **Caveman style** for new texts: short, complete, no filler. Exceptions:
   [docs/WORKFLOW.md](docs/WORKFLOW.md#caveman-style).

## Developer Certificate of Origin (DCO)

Every commit must be signed off:

```sh
git commit -s -m "bridge: add pwm message"
```

This adds a line `Signed-off-by: Your Name <you@example.com>`. With it you
confirm the [Developer Certificate of Origin 1.1](https://developercertificate.org/):
that you wrote the change or have the right to submit it under the project's
licence. Pull requests without sign-off cannot be merged.

## Reporting security issues

Use GitHub's private vulnerability reporting for this repository.
