# vex reference: change safety

Load this for implementation work, dependency questions, refactors, or review.

- Run `vex impact <symbol> --json` (direction `up` is the default) before
  changing a shared symbol; upstream results are callers and dependents that
  may break.
- Use `--direction down` only when you need to understand what the symbol
  uses.
- Treat confidence below `0.7` as a lead requiring receiver-type or source
  verification.
- After editing shared or multiple files, run `vex changes --json`. Review
  changed symbols and high-confidence affected callers, then run tests
  proportional to that blast radius. `vex changes --base main --json` also
  reports each changed symbol's shape (moved, body- or signature-edited,
  added, removed) and whether the change introduced each conditional;
  `vex changes --staged --json` reports what is staged for commit.
- Direct reads and tests are verification. vex narrows the work; it does not
  replace evidence from the implementation or runtime.
