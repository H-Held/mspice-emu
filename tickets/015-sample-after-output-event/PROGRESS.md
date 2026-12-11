# 015 - Progress

- 2026-12-11: new tests `bridge/tests/sample_after_event.rs` (scripted fake
  adapter, 4 tests). Before the fix 3 failed: the engine got `stopped`
  instead of `sample` (sample dropped).
- 2026-12-11: `endpoint.rs`: inner loop moved to `rest_at`; a `Sample` there
  is opened (`open_sample`, shared with the first sample) and sent after the
  events of that time. Field `event_time` keeps the event time; after the
  `value` the run collects the rest of that time and stops there with reason
  `event`, also when no further event follows.
- Bridge tests 87 passed, clippy 1.100 clean.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-11 | events sent before the sample in the same reply, `stopped` after the value | R2 order by time; the engine answers the sample before the step ends |
| 2026-12-11 | stop reason after a resumed run is `event` even with no event after the value | events of that time were already sent; `horizon` would be wrong |
