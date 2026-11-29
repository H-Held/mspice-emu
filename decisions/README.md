# Decisions

Important questions to Henry. When to ask:
[docs/WORKFLOW.md](../docs/WORKFLOW.md#assume-or-ask-henry). Everything else:
assume, record, continue. **Only the state on `dev` counts.**

1. Copy [_template.md](_template.md) to `open/YYYY-MM-DD-NNN-slug.md`. `NNN` is
   the ticket number, or `000` without a ticket.
2. Write the question in full sentences. Be brief everywhere else.
3. Link the file in `rd.md` (`Decision`) and on the board. Set the ticket to
   `blocked` only if the whole ticket is affected. Push to `dev`.
4. Continue with everything that is not affected.

- **Henry's AI** discusses open files with Henry. It records only his explicit
  answer, moves the file to `closed/` and releases the affected tickets.
- Silence is not consent.
- Never edit or delete closed decisions. A new decision gets a new file and
  links the old one.
