# vex reference: host setup

Load this when installing, upgrading, or diagnosing agent wiring.

- This project is wired with `vex init --agent claude --via cli` (or
  `codex`, or `all`): no MCP server, and this skill teaches the `vex`
  commands. `vex init --agent claude --via mcp` switches back to MCP tools.
  Without `--via`, a re-run keeps the way the project is wired.
- Claude Code reads this skill under `.claude/skills/`; `vex init` also adds
  `Bash(vex search:*)` and the other read-only query commands to the
  `permissions.allow` list in `.claude/settings.json`, so they run without a
  prompt each time. Codex reads this skill under `.agents/skills/`.
- Every command runs bare `vex` from the repository, so `vex` must be on
  PATH. `vex doctor` checks the setup; each failing check names its fix.
- A sandboxed shell may refuse vex's state directory (`~/.vex`, or
  `VEX_HOME`) or the daemon's socket. vex falls back to running in-process
  when the daemon is unreachable; if the state directory is refused, the
  sandbox must allow it.
- vex owns only its named MCP entry, its fenced Codex block, its own allow
  rules and this skill directory. Other servers and settings survive every
  re-run.
- `vex init` also creates `.toolschema.json` at the repository root, or
  brings its `tools.vex` entry up to date, leaving every other tool's entry
  as it was. The indexer skips that file.
