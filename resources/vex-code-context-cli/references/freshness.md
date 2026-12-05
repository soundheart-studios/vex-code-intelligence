# vex reference: freshness

Load this when results appear stale, files changed, or a vex command fails.

## When a command fails

- Exit code `1` is a usage error (the message names the bad argument),
  `2` means no index, `4` a runtime error. With `--json` the output is
  `{"error": "<code>", "message": "..."}`. The message carries the fix;
  quote it to the user rather than working around it.
- `no_index` (exit 2): the project is not indexed yet. Run `vex init` in the
  repository, or pass `--root` naming one that is.
- An unknown `--root`: run `vex projects` and pass one of the roots it
  lists.
- `command not found: vex`: vex is not installed or not on PATH. Say so; do
  not guess at another binary.
- A repository whose index is missing or broken answers nothing, which looks
  exactly like a repository where the thing you asked about is absent. Do not
  report absence on the strength of a failing index, and do not quietly
  switch to another tool.

## Stale answers

- When the index is behind the working tree, the command exits `3` and its
  JSON carries a `freshness` block (`index_stale`, `index_age_s`,
  `reindex`). The answer is still printed, served from the index as it was.
- Right after editing files, add `--force-fresh` to `vex search`: vex brings
  the index up to date first, then answers.
- `vex sync --wait` is incremental and content-hash authoritative: only
  changed files are re-processed, and running it when nothing changed is a
  safe no-op. `vex index --force` rebuilds everything.
- If a vex result conflicts with the current files, stop using that result
  and run `vex sync --wait` immediately.
